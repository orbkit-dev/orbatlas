//! View > Preview in browser (ATL-17): a local HTTP server over the project, serving the site as
//! `atlas-cli site` would write it from the names as they are now, each page asked of the project
//! through atlas-ui's [`Asker`] and written nowhere. std::net alone: bound to 127.0.0.1 on a port
//! the system picks, `Host` (and an `Origin` when one is sent) held to that address, GET only. A
//! page polls `/.preview/revision` and reloads itself when the project's revision moves.
//! docs/preview.md.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use atlas_app::program::Program;

use atlas_api::{Atlas, FunctionId, PreviewFile, Refusal, Revision};
use atlas_ui::cache::Asker;

/// The address it binds: the loopback only, on a port the system picks.
pub const BIND: &str = "127.0.0.1:0";
/// Where a page asks the project's revision.
pub const REVISION: &str = "/.preview/revision";
/// Where the window sends the browser for a function's page, with an opaque route key.
pub const GO: &str = "/.preview/go/";
/// How much of a request is read: a request line and its headers, never a body.
const MOST: usize = 16 * 1024;

/// What the server asks of the project.
pub trait Pages: Send + Sync {
    fn revision(&self) -> Revision;
    /// The site's file at `path` and the revision it was made at.
    fn page(&self, path: &str) -> (Revision, Result<PreviewFile, Refusal>);
    /// Where the site has `function`'s page.
    fn url(&self, function: &FunctionId) -> Result<String, Refusal>;
    /// The identity retained by the window for an opaque navigation route.
    fn function_at(&self, _path: &str) -> Option<FunctionId> {
        None
    }
}

/// The project as the window's worker answers it, replaced when the window opens another.
#[derive(Clone, Default)]
pub struct Project(Arc<Mutex<ProjectState>>);

#[derive(Default)]
struct ProjectState {
    asker: Option<Asker>,
    functions: BTreeMap<String, FunctionId>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Project {
    pub fn set(&self, asker: Asker) {
        lock(&self.0).asker = Some(asker);
    }

    fn go(&self, function: &FunctionId) -> String {
        let mut state = lock(&self.0);
        if let Some((path, _)) = state.functions.iter().find(|(_, f)| *f == function) {
            return path.clone();
        }
        let path = format!("{GO}{}", state.functions.len());
        state.functions.insert(path.clone(), function.clone());
        path
    }

    fn asker(&self) -> Result<Asker, Refusal> {
        lock(&self.0).asker.clone().ok_or_else(|| Refusal::Refused {
            field: None,
            why: "no project is open".into(),
        })
    }
}

impl Pages for Project {
    fn function_at(&self, path: &str) -> Option<FunctionId> {
        lock(&self.0).functions.get(path).cloned()
    }

    fn revision(&self) -> Revision {
        self.asker().map_or(Revision(0), |a| a.revision())
    }

    fn page(&self, path: &str) -> (Revision, Result<PreviewFile, Refusal>) {
        let path = path.to_string();
        let asked = self.asker().and_then(|a| {
            a.ask(move |a: &dyn Atlas| {
                let at = a.revision();
                (at, a.preview_page(at, &path))
            })
        });
        match asked {
            Ok(got) => got,
            Err(r) => (Revision(0), Err(r)),
        }
    }

    fn url(&self, function: &FunctionId) -> Result<String, Refusal> {
        let f = function.clone();
        self.asker()?
            .ask(move |a: &dyn Atlas| a.preview_url(a.revision(), &f))?
    }
}

/// A server started: where it listens.
pub struct Server {
    pub addr: SocketAddr,
}

impl Server {
    /// `http://127.0.0.1:<port>/`.
    pub fn base(&self) -> String {
        format!("http://{}/", self.addr)
    }
}

/// The server over `pages`, listening on [`BIND`] on a thread of its own until the process ends.
pub fn start(pages: Arc<dyn Pages>) -> Result<Server, String> {
    let listener = TcpListener::bind(BIND).map_err(|e| format!("{BIND}: {e}"))?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    std::thread::Builder::new()
        .name("preview".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let pages = pages.clone();
                let _ = std::thread::Builder::new()
                    .name("preview-request".into())
                    .spawn(move || serve(stream, addr.port(), pages.as_ref()));
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(Server { addr })
}

/// A response: its status, its headers beyond the ones every response has, its body.
#[derive(Debug, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        302 => "Found",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "Internal Server Error",
    }
}

impl Response {
    fn text(status: u16, body: &str) -> Response {
        Response {
            status,
            headers: vec![("Content-Type".into(), "text/plain; charset=utf-8".into())],
            body: body.as_bytes().to_vec(),
        }
    }

    fn bytes(&self) -> Vec<u8> {
        let mut head = format!(
            "HTTP/1.1 {} {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\
             X-Content-Type-Options: nosniff\r\nConnection: close\r\n",
            self.status,
            reason(self.status),
            self.body.len()
        );
        for (k, v) in &self.headers {
            head.push_str(&format!("{k}: {v}\r\n"));
        }
        head.push_str("\r\n");
        let mut out = head.into_bytes();
        out.extend_from_slice(&self.body);
        out
    }
}

fn serve(mut stream: TcpStream, port: u16, pages: &dyn Pages) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let mut got = Vec::new();
    let mut buf = [0u8; 2048];
    while !got.windows(4).any(|w| w == b"\r\n\r\n") && got.len() < MOST {
        match stream.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => got.extend_from_slice(&buf[..n]),
        }
    }
    let response = answer(&String::from_utf8_lossy(&got), port, pages);
    let _ = stream.write_all(&response.bytes());
}

/// Whether `value` names this server: `127.0.0.1:<port>` or `localhost:<port>`, after `scheme`.
fn ours(value: &str, scheme: &str, port: u16) -> bool {
    [
        format!("{scheme}127.0.0.1:{port}"),
        format!("{scheme}localhost:{port}"),
    ]
    .iter()
    .any(|o| value.eq_ignore_ascii_case(o))
}

/// `%XX` decoded; `None` where it is not UTF-8 or a `%` is not followed by two hex digits.
fn decoded(path: &str) -> Option<String> {
    let bytes = path.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = path.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// `text` percent-encoded but for the characters a path keeps as they are.
pub fn encoded(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// What makes a page reload itself when the project's revision is no longer `at`.
fn reloader(at: Revision) -> String {
    format!(
        "<script>(function(){{var at=\"{}\";setInterval(function(){{fetch(\"{REVISION}\",\
         {{cache:\"no-store\"}}).then(function(r){{return r.text()}}).then(function(t){{if(t!==at)\
         location.reload()}}).catch(function(){{}})}},1000)}})();</script>\n",
        at.0
    )
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The answer to `request` (its request line and headers) of a server on `port`.
pub fn answer(request: &str, port: u16, pages: &dyn Pages) -> Response {
    let mut lines = request.split("\r\n");
    let line = lines.next().unwrap_or("");
    let mut words = line.split(' ');
    let (Some(method), Some(target), Some(version)) = (words.next(), words.next(), words.next())
    else {
        return Response::text(400, "not an HTTP request");
    };
    if !version.starts_with("HTTP/1.") {
        return Response::text(400, "not HTTP/1");
    }
    let header = |name: &str| {
        lines.clone().find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim()
                .eq_ignore_ascii_case(name)
                .then(|| v.trim().to_string())
        })
    };
    // DNS rebinding and other sites' pages: only this address, by name, is answered.
    match header("host") {
        Some(host) if ours(&host, "", port) => {}
        _ => return Response::text(403, "the preview answers only 127.0.0.1"),
    }
    if let Some(origin) = header("origin") {
        if !ours(&origin, "http://", port) {
            return Response::text(403, "the preview answers only its own pages");
        }
    }
    if method != "GET" {
        let mut r = Response::text(405, "the preview answers GET only");
        r.headers.push(("Allow".into(), "GET".into()));
        return r;
    }
    let path = target.split(['?', '#']).next().unwrap_or("");
    let Some(path) = decoded(path) else {
        return Response::text(400, "the path does not decode");
    };
    if path.split('/').any(|s| s == "..") || !path.starts_with('/') {
        return Response::text(400, "no such path");
    }
    if path == "/" {
        return redirect("/index.html");
    }
    if path == REVISION {
        return Response::text(200, &pages.revision().0.to_string());
    }
    if path.starts_with(GO) {
        let Some(f) = pages.function_at(&path) else {
            return Response::text(404, "no such function route");
        };
        return match pages.url(&f) {
            Ok(url) => redirect(&format!(
                "/{}",
                url.split('/').map(encoded).collect::<Vec<_>>().join("/")
            )),
            Err(r) => refusal(Revision(0), &r),
        };
    }
    let (at, got) = pages.page(&path[1..]);
    match got {
        Ok(file) => {
            let mut body = file.body;
            if file.content_type.starts_with("text/html") {
                let mut page = String::from_utf8_lossy(&body).into_owned();
                let script = reloader(at);
                match page.rfind("</body>") {
                    Some(i) => page.insert_str(i, &script),
                    None => page.push_str(&script),
                }
                body = page.into_bytes();
            }
            Response {
                status: 200,
                headers: vec![("Content-Type".into(), file.content_type)],
                body,
            }
        }
        Err(r) => refusal(at, &r),
    }
}

fn redirect(to: &str) -> Response {
    Response {
        status: 302,
        headers: vec![("Location".into(), to.into())],
        body: Vec::new(),
    }
}

/// A refusal as a page that reloads itself when the project changes: the generator's own words.
fn refusal(at: Revision, r: &Refusal) -> Response {
    let status = if matches!(r, Refusal::NotFound { .. }) {
        404
    } else {
        500
    };
    let body = format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>not previewed · \
         orbatlas</title></head><body>\n<h1>Not previewed</h1>\n<pre>{}</pre>\n{}</body></html>\n",
        esc(&r.to_string()),
        reloader(at)
    );
    Response {
        status,
        headers: vec![("Content-Type".into(), "text/html; charset=utf-8".into())],
        body: body.into_bytes(),
    }
}

/// The window's previewer: the server, started the first time it is asked, over the project the
/// window asks now, and the browser opened at the function's page.
#[derive(Default)]
pub struct Browser {
    project: Project,
    server: Option<Server>,
}

/// `url` opened in the person's browser, by the platform's own opener.
fn open_in_browser(url: &str) -> Result<(), String> {
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(opener)
        .arg(url)
        .started()
        .map(|_| ())
        .map_err(|e| format!("{opener}: {e}"))
}

impl atlas_ui::Previewer for Browser {
    fn open(&mut self, asker: Option<&Asker>, f: Option<&FunctionId>) -> Result<String, String> {
        self.open_with(asker, f, open_in_browser)
    }
}

impl Browser {
    fn open_with(
        &mut self,
        asker: Option<&Asker>,
        f: Option<&FunctionId>,
        open: impl FnOnce(&str) -> Result<(), String>,
    ) -> Result<String, String> {
        let asker = asker.ok_or("the project is asked on the window's own thread")?;
        self.project.set(asker.clone());
        if self.server.is_none() {
            self.server = Some(start(Arc::new(self.project.clone()))?);
        }
        let base = self.server.as_ref().map(Server::base).unwrap_or_default();
        let url = match f {
            Some(f) => format!("{base}{}", &self.project.go(f)[1..]),
            None => format!("{base}index.html"),
        };
        open(&url)?;
        Ok(format!("previewing in the browser at {base}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_fake::Fake;

    /// tiny's recording asked through a worker, as the window asks it.
    fn project() -> (atlas_ui::cache::Cached, Project) {
        let cached = atlas_ui::cache::Cached::background(
            Box::new(Fake::tiny()),
            None,
            Duration::from_millis(8),
        );
        let p = Project::default();
        p.set(cached.asker().expect("a worker"));
        (cached, p)
    }

    fn get(path: &str, host: &str) -> String {
        format!("GET {path} HTTP/1.1\r\nHost: {host}\r\n\r\n")
    }

    const PAGE: &str = "/libSceTiny/sceTinyTakesPath.html";

    /// The browser keeps the whole identity. The fake has no alternate recording;
    /// dropping the image redirects to its recorded base page.
    #[test]
    fn browser_retains_an_alternate_image_until_the_backend_with_base_control() {
        let (cached, project) = project();
        let asker = cached.asker().expect("a worker");
        let mut browser = Browser {
            project: project.clone(),
            server: Some(Server {
                addr: "127.0.0.1:7999".parse().unwrap(),
            }),
        };
        let alternate = FunctionId::in_image("libSceTiny", "MJ0kZzetO8g", "alternate.sprx");
        let mut opened = Vec::new();
        browser
            .open_with(Some(&asker), Some(&alternate), |url| {
                opened.push(url.to_string());
                Ok(())
            })
            .unwrap();
        assert_eq!(
            project.function_at("/.preview/go/0"),
            Some(alternate.clone())
        );
        let response = answer(&get("/.preview/go/0", "127.0.0.1:7999"), 7999, &project);
        assert_ne!(response.status, 302);
        opened.clear();

        let base = FunctionId::base(&alternate.library, &alternate.function);
        browser
            .open_with(Some(&asker), Some(&base), |url| {
                opened.push(url.to_string());
                Ok(())
            })
            .expect("base preview opens");
        assert_eq!(opened, ["http://127.0.0.1:7999/.preview/go/1"]);
        let path = opened[0].strip_prefix("http://127.0.0.1:7999").unwrap();
        let response = answer(&get(path, "127.0.0.1:7999"), 7999, &project);
        assert_eq!(response.status, 302);
        assert!(response.headers.contains(&("Location".into(), PAGE.into())));
    }

    /// A page of the site is served with what reloads it; the control, the same request with
    /// another Host, is refused and asks nothing.
    #[test]
    fn a_request_with_another_host_is_refused() {
        let (_c, p) = project();
        let ok = answer(&get(PAGE, "127.0.0.1:7999"), 7999, &p);
        assert_eq!(ok.status, 200);
        let body = String::from_utf8(ok.body).expect("text");
        assert!(body.contains("sceTinyTakesPath"));
        assert!(body.contains(REVISION), "no reload");
        assert_eq!(answer(&get(PAGE, "localhost:7999"), 7999, &p).status, 200);
        for host in ["evil.example:7999", "127.0.0.1:8000", "127.0.0.1"] {
            assert_eq!(answer(&get(PAGE, host), 7999, &p).status, 403, "{host}");
        }
        let none = format!("GET {PAGE} HTTP/1.1\r\n\r\n");
        assert_eq!(answer(&none, 7999, &p).status, 403);
    }

    /// GET only, and an Origin of another site is refused; the control, our own Origin, is
    /// answered.
    #[test]
    fn only_get_and_only_our_origin() {
        let (_c, p) = project();
        let post = format!("POST {PAGE} HTTP/1.1\r\nHost: 127.0.0.1:7999\r\n\r\n");
        assert_eq!(answer(&post, 7999, &p).status, 405);
        let foreign =
            format!("GET {REVISION} HTTP/1.1\r\nHost: 127.0.0.1:7999\r\nOrigin: http://evil.example\r\n\r\n");
        assert_eq!(answer(&foreign, 7999, &p).status, 403);
        let own = format!(
            "GET {REVISION} HTTP/1.1\r\nHost: 127.0.0.1:7999\r\nOrigin: http://127.0.0.1:7999\r\n\r\n"
        );
        let r = answer(&own, 7999, &p);
        assert_eq!(r.status, 200);
        assert_eq!(r.body, b"1".to_vec());
        let up = "GET /../etc/passwd HTTP/1.1\r\nHost: 127.0.0.1:7999\r\n\r\n";
        assert_eq!(answer(up, 7999, &p).status, 400);
    }

    /// A function's address leads to its page; a path the site has none at is not found.
    #[test]
    fn go_leads_to_the_function_s_page() {
        let (_c, p) = project();
        let function = FunctionId::base("libSceTiny", "MJ0kZzetO8g");
        let go = p.go(&function);
        assert_eq!(p.go(&function), go, "the route is reused");
        let r = answer(&get(&go, "127.0.0.1:1"), 1, &p);
        assert_eq!(r.status, 302);
        assert!(r
            .headers
            .contains(&("Location".to_string(), PAGE.to_string())));
        assert_eq!(
            answer(&get("/nothing.html", "127.0.0.1:1"), 1, &p).status,
            404
        );
        // Control: an unregistered key cannot be decoded into a function identity.
        let unregistered = format!("{GO}libSceTiny/MJ0kZzetO8g");
        assert_eq!(
            answer(&get(&unregistered, "127.0.0.1:1"), 1, &p).status,
            404
        );
        // The server clones the registered identity, including an alternate image.
        let alternate = FunctionId::in_image(
            &function.library,
            &function.function,
            "other/alternate.sprx",
        );
        let go = p.go(&alternate);
        assert_eq!(p.function_at(&go), Some(alternate.clone()));
        let refused = answer(&get(&go, "127.0.0.1:1"), 1, &p);
        assert!(String::from_utf8(refused.body)
            .unwrap()
            .contains("alternate image not yet supported"));
    }

    /// The site's files as given, by path, at revision 7.
    struct Files(Vec<(&'static str, &'static str, Vec<u8>)>);

    impl Pages for Files {
        fn revision(&self) -> Revision {
            Revision(7)
        }
        fn page(&self, path: &str) -> (Revision, Result<PreviewFile, Refusal>) {
            let found = self
                .0
                .iter()
                .find(|(p, _, _)| *p == path)
                .map(|(p, t, b)| PreviewFile {
                    path: p.to_string(),
                    content_type: t.to_string(),
                    body: b.clone(),
                });
            (
                Revision(7),
                found.ok_or(Refusal::NotFound { why: path.into() }),
            )
        }
        fn url(&self, _: &FunctionId) -> Result<String, Refusal> {
            Err(Refusal::NotFound { why: "none".into() })
        }
    }

    /// ATL-18: the headers' archive is served byte for byte as application/gzip, bytes that are
    /// not UTF-8 among them; the control, an HTML page, is the one given what reloads it.
    #[test]
    fn the_archive_is_served_byte_for_byte() {
        let gz = vec![0x1f, 0x8b, 8, 0, 0xff, 0xfe, 0x80, b'<', b'/'];
        let files = Files(vec![
            ("orbis-headers.tar.gz", "application/gzip", gz.clone()),
            (
                "index.html",
                "text/html; charset=utf-8",
                b"<body></body>".to_vec(),
            ),
        ]);
        let r = answer(&get("/orbis-headers.tar.gz", "127.0.0.1:1"), 1, &files);
        assert_eq!(r.status, 200);
        assert_eq!(r.body, gz);
        assert!(r
            .headers
            .contains(&("Content-Type".to_string(), "application/gzip".to_string())));
        let page = answer(&get("/index.html", "127.0.0.1:1"), 1, &files);
        assert!(String::from_utf8_lossy(&page.body).contains(REVISION));
    }

    /// Over a socket: the server binds the loopback, answers its own address and refuses
    /// another Host.
    #[test]
    fn the_server_binds_the_loopback_only() {
        let (_c, p) = project();
        let s = start(Arc::new(p)).expect("started");
        assert!(s.addr.ip().is_loopback());
        assert_ne!(s.addr.port(), 7373);
        let ask = |host: &str| {
            let mut c = TcpStream::connect(s.addr).expect("connects");
            c.write_all(get(REVISION, host).as_bytes()).expect("writes");
            let mut got = String::new();
            c.read_to_string(&mut got).expect("reads");
            got
        };
        assert!(ask(&s.addr.to_string()).starts_with("HTTP/1.1 200"));
        assert!(ask("evil.example").starts_with("HTTP/1.1 403"));
    }
}
