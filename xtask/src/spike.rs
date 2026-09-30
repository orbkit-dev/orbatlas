//! `record-spike`: ATL-1's recording, read from ps4-abi's own serve and its pinned mandoc, and
//! translated into atlas-api's types. It holds Sony's code as decompiled C, so it is written under
//! `~/.cache/orbatlas-spike/` (atlas_fake::spike_dir) and never into this repository.
//!
//! serve runs in a scratch project: a copy of the checkout's data in a temporary directory, so the
//! commands it records (ATL-2.1, commands.rs) write the copy's names/ and annotations/ and never
//! the owner's. The checkout's own names/ and annotations/ are held unchanged by sha256.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use atlas_api::{
    Action, Call, CallAt, CallCard, Choice, CodeLine, CustomizeForm, FunctionC, FunctionId,
    LocalId, ManualPage, MenuItem, MenuKind, MergedValue, Open, PageId, Param, Refusal, Revision,
    Said, Signature, Source, SourceLine, Step, StepState, Steps, Storage, Subject, Token, TokenAt,
    TokenKind, TokenMenu, Versions,
};
use atlas_fake::Recording;
use serde_json::Value;

const LIBRARY: &str = "libSceRandom";
const NID: &str = "PI7jIZj4pcE";

pub const LIBRARY_RECORDED: &str = LIBRARY;
pub const NID_RECORDED: &str = NID;

/// Every function recorded whole (its C, menus, cards, forms, steps and views), the first the
/// spike's: sceKernelRename is the function view's (ATL-2.3), for its arity choice and the
/// FreeBSD page it carries.
/// ATL-2.4 adds what the spike's function calls: sceKernelGetCompiledSdkVersion, measured, which
/// reads a global, and libSceLibcInternal's memcpy, which nothing measures (read-only).
pub const FUNCTIONS: &[(&str, &str)] = &[
    (LIBRARY, NID),
    ("libkernel", "52NcYU9+lEo"),
    ("libkernel", "WB66evu8bsU"),
    ("libSceLibcInternal", "Q3VBxCXhUHs"),
];

/// A function's route, its NID percent-encoded.
pub fn route_of(f: &FunctionId, route: &str) -> String {
    format!(
        "/api/libraries/{}/functions/{}/{route}",
        f.library,
        pct(&f.function)
    )
}

/// The prefix of a function's raw answers beside the recording.
fn slug(f: &FunctionId) -> String {
    format!(
        "{}-{}",
        f.library,
        f.function
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect::<String>()
    )
}

pub fn run(args: &[String]) -> Result<(), String> {
    let mut repo = std::env::var_os("PS4ABI_REPO").map(PathBuf::from);
    let mut port: u16 = 7391;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--ps4-abi" => repo = it.next().map(PathBuf::from),
            "--port" => {
                port = it
                    .next()
                    .and_then(|p| p.parse().ok())
                    .ok_or("--port takes a number")?
            }
            other => return Err(format!("record-spike does not take {other}")),
        }
    }
    let repo = repo.ok_or("record-spike needs --ps4-abi <checkout> (or PS4ABI_REPO)")?;
    if port == 7373 {
        return Err("7373 is the owner's serve: record on another port".into());
    }
    let out = atlas_fake::spike_dir();
    std::fs::create_dir_all(out.join("raw")).map_err(|e| format!("{}: {e}", out.display()))?;

    let pins = std::fs::read_to_string(repo.join("pins.toml"))
        .map_err(|e| format!("{}: {e}", repo.join("pins.toml").display()))?;
    let page = unlink_page(&pins)?;

    let scratch = Scratch::of(&repo)?;
    let before = owner_files(&repo)?;
    let serve = Serve::start(&repo, &scratch.0, port)?;
    let recording = record(&serve, &out, &repo, page).and_then(|mut r| {
        let read = spike_reading(&r);
        crate::views::record_live(&serve, &out, LIBRARY, read, &mut r)?;
        crate::views::record_pages(&serve, &out, &scratch.0, &pins, LIBRARY, &mut r)?;
        crate::views::record_project(&serve, &out, &repo.display().to_string(), &mut r)?;
        r.commands = crate::commands::record(&serve, &out, &r)?;
        Ok(r)
    });
    drop(serve);
    if owner_files(&repo)? != before {
        return Err(format!(
            "{}'s names/ or annotations/ changed while recording: serve wrote the owner's files",
            repo.display()
        ));
    }
    if !scratch.0.join("names").is_dir() {
        return Err("the scratch project lost its names/".into());
    }
    drop(scratch);
    let recording = recording?;
    let path = atlas_fake::recording_path();
    let text = serde_json::to_string_pretty(&recording).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    let fake = atlas_fake::Fake::new(recording);
    let gaps = fake.gaps();
    println!(
        "record-spike: {} ({} menus, {} cards, {} forms, {} commands); {} gaps",
        path.display(),
        fake.recording().menus.len(),
        fake.recording().cards.len(),
        fake.recording().forms.len(),
        fake.recording().commands.len(),
        gaps.len()
    );
    for g in gaps {
        println!("  {g}");
    }
    Ok(())
}

/// The reading of the function recorded at its own address, which the commands recorded cite:
/// what an edit of a layout or of module state is offered first.
fn spike_reading(r: &Recording) -> SourceLine {
    let address = r.c.first().map_or(0, |c| c.address);
    let image = r
        .forms
        .first()
        .and_then(|f| match &f.source.pick {
            Source::Reading { image, .. } => Some(image.clone()),
            _ => None,
        })
        .unwrap_or_else(|| format!("{LIBRARY}.sprx"));
    let at = format!("{address:#x}");
    SourceLine {
        label: format!("reading {image} {at}"),
        pick: Source::Reading { image, at },
    }
}

/// What serve reads of the checkout, copied into the scratch project.
const PROJECT: &[&str] = &[
    "pins.toml",
    "measured",
    "names",
    "annotations",
    "external",
    "sets",
    "include",
    "man",
    "hardware",
];

/// The scratch project serve runs in, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn of(repo: &Path) -> Result<Scratch, String> {
        let dir = std::env::temp_dir().join(format!("orbatlas-serve-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let scratch = Scratch(dir);
        for item in PROJECT {
            let from = repo.join(item);
            if !from.exists() {
                continue;
            }
            // A clone on APFS, a copy elsewhere: real files either way, never links.
            let cloned = Command::new("cp")
                .arg("-cR")
                .arg(&from)
                .arg(&scratch.0)
                .status()
                .is_ok_and(|s| s.success());
            if !cloned {
                let st = Command::new("cp")
                    .arg("-R")
                    .arg(&from)
                    .arg(&scratch.0)
                    .status()
                    .map_err(|e| format!("cp {}: {e}", from.display()))?;
                if !st.success() {
                    return Err(format!("cp {} failed", from.display()));
                }
            }
        }
        Ok(scratch)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Every file of the owner's names/ and annotations/ with its sha256.
fn owner_files(repo: &Path) -> Result<Vec<(PathBuf, String)>, String> {
    let mut files = Vec::new();
    for dir in ["names", "annotations"] {
        let root = repo.join(dir);
        if !root.exists() {
            continue;
        }
        let out = Command::new("find")
            .arg(&root)
            .args(["-type", "f", "-exec", "shasum", "-a", "256", "{}", "+"])
            .output()
            .map_err(|e| format!("shasum: {e}"))?;
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            if let Some((sha, path)) = line.split_once("  ") {
                files.push((PathBuf::from(path), sha.to_string()));
            }
        }
    }
    files.sort();
    Ok(files)
}

/// A `ps4-abi serve` of the checkout's own build, run in `project`, stopped when dropped.
pub struct Serve {
    child: Child,
    port: u16,
}

impl Serve {
    fn start(repo: &Path, project: &Path, port: u16) -> Result<Serve, String> {
        let bin = repo.join("target/release/ps4-abi");
        let child = Command::new(&bin)
            .args(["serve", "--port", &port.to_string()])
            .current_dir(project)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("{}: {e} (build ps4-abi first)", bin.display()))?;
        let serve = Serve { child, port };
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(60) {
            if let Ok((200, _)) = serve.get("/api/health") {
                return Ok(serve);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        Err(format!("ps4-abi serve did not answer on port {port}"))
    }

    /// GET over HTTP/1.0: the status and the body.
    pub fn get(&self, path: &str) -> Result<(u16, String), String> {
        self.request("GET", path, None)
    }

    /// POST of a JSON body (serve's guard wants the type): the status and the body.
    pub fn post(&self, path: &str, body: &Value) -> Result<(u16, String), String> {
        self.request("POST", path, Some(body.to_string()))
    }

    fn request(
        &self,
        method: &str,
        path: &str,
        body: Option<String>,
    ) -> Result<(u16, String), String> {
        let mut s = TcpStream::connect(("127.0.0.1", self.port)).map_err(|e| e.to_string())?;
        let body = body.unwrap_or_default();
        let typed = if method == "GET" {
            String::new()
        } else {
            format!(
                "Content-Type: application/json\r\nContent-Length: {}\r\n",
                body.len()
            )
        };
        write!(
            s,
            "{method} {path} HTTP/1.0\r\nHost: 127.0.0.1:{}\r\n{typed}Connection: close\r\n\r\n{body}",
            self.port
        )
        .map_err(|e| e.to_string())?;
        let mut raw = Vec::new();
        s.read_to_end(&mut raw).map_err(|e| e.to_string())?;
        let raw = String::from_utf8(raw).map_err(|e| e.to_string())?;
        let (head, body) = raw.split_once("\r\n\r\n").ok_or("no header")?;
        let status = head
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse().ok())
            .ok_or("no status")?;
        let chunked = head.lines().any(|l| {
            l.to_ascii_lowercase()
                .starts_with("transfer-encoding: chunked")
        });
        Ok((status, if chunked { dechunk(body) } else { body.into() }))
    }

    /// The JSON of a function route of `f`, kept raw beside the recording.
    fn json(
        &self,
        out: &Path,
        f: &FunctionId,
        route: &str,
        raw_name: &str,
    ) -> Result<Value, String> {
        match self.answer(out, f, route, raw_name)? {
            Ok(v) => Ok(v),
            Err(r) => Err(format!("{route}: {r}")),
        }
    }

    /// As [`Serve::json`], with serve's 404 and 422 kept as the refusal they are.
    fn answer(
        &self,
        out: &Path,
        f: &FunctionId,
        route: &str,
        raw_name: &str,
    ) -> Result<Result<Value, Refusal>, String> {
        let path = route_of(f, route);
        let (status, body) = self.get(&path)?;
        std::fs::write(
            out.join("raw").join(format!("{}-{raw_name}.json", slug(f))),
            &body,
        )
        .map_err(|e| e.to_string())?;
        let v: Value = serde_json::from_str(&body).map_err(|e| format!("{path}: {e}"))?;
        let why = v["refused"].as_str().unwrap_or_default().to_string();
        match status {
            200 => Ok(Ok(v)),
            404 => Ok(Err(Refusal::NotFound { why })),
            422 => Ok(Err(Refusal::Refused { field: None, why })),
            _ => Err(format!("{path}: {status} {body}")),
        }
    }
}

impl Serve {
    /// The pick the source form offers first for a line of annotations/ (`target`, as serve's
    /// token answer names it): the reading of the image shown at the line's address.
    pub fn reading_pick(&self, f: &FunctionId, target: &Value) -> Result<Source, String> {
        let path = route_of(
            f,
            &format!("annotation-source-form?target={}", pct(&target.to_string())),
        );
        let (status, body) = self.get(&path)?;
        if status != 200 {
            return Err(format!("{path}: {status} {body}"));
        }
        let form: Value = serde_json::from_str(&body).map_err(|e| format!("{path}: {e}"))?;
        let kind = form["kinds"]
            .as_array()
            .and_then(|k| k.iter().find(|k| k["kind"] == "reading"))
            .ok_or_else(|| format!("{path}: the form offers no reading"))?;
        let level = &kind["level"];
        let picked = level["picked"].as_u64().unwrap_or(0) as usize;
        let set = &level["choices"][picked]["set"];
        match (set["image"].as_str(), set["at"].as_str()) {
            (Some(image), Some(at)) => Ok(Source::Reading {
                image: image.into(),
                at: at.into(),
            }),
            _ => Err(format!(
                "{path}: the reading picked names no image and address"
            )),
        }
    }
}

impl Drop for Serve {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn dechunk(body: &str) -> String {
    let mut out = String::new();
    let mut rest = body;
    while let Some((size, tail)) = rest.split_once("\r\n") {
        let Ok(n) = usize::from_str_radix(size.trim(), 16) else {
            break;
        };
        if n == 0 || tail.len() < n {
            break;
        }
        out.push_str(&tail[..n]);
        rest = tail[n..].trim_start_matches("\r\n");
    }
    out
}

fn record(serve: &Serve, out: &Path, repo: &Path, page: ManualPage) -> Result<Recording, String> {
    let mut r = Recording {
        revision: Some(Revision(1)),
        pages: vec![page],
        ..Recording::default()
    };
    for (library, nid) in FUNCTIONS {
        let function = FunctionId {
            library: (*library).into(),
            function: (*nid).into(),
        };
        record_function(serve, out, &function, &mut r)?;
    }
    r.function_views = crate::function_views::record(serve, out, &r)?;
    let (code, (forms, checks)) = crate::code_views::record(serve, out, &r)?;
    r.code_views = code;
    r.function_views.source_forms.extend(forms);
    r.function_views.checks.extend(checks);
    let commit = Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .current_dir(repo)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    let names: Vec<String> = r
        .functions
        .iter()
        .map(|(f, n)| format!("{} {} ({n})", f.library, f.function))
        .collect();
    r.recorded_from = format!(
        "ps4-abi serve at {commit}: {}, the store's images; {}",
        names.join(", "),
        r.pages[0].from
    );
    Ok(r)
}

/// One function whole: its C, every call's card, every token's menu, every local's form, its
/// steps and its library's versions.
fn record_function(
    serve: &Serve,
    out: &Path,
    function: &FunctionId,
    r: &mut Recording,
) -> Result<(), String> {
    let c = serve.json(out, function, "c", "c")?;
    let mut c = function_c(function, &c)?;
    // A library nothing measures: its code is read-only, under serve's banner.
    if let Ok(u) = serve.answer(out, function, "unmeasured", "unmeasured")? {
        c.banner = u["banner"].as_str().map(String::from);
    }
    for (i, line) in c.lines.iter().enumerate() {
        for k in 0..line.calls.len() {
            let v = serve.answer(
                out,
                function,
                &format!("card?view=c&line={i}&call={k}"),
                &format!("card-{i}-{k}"),
            )?;
            let at = CallAt {
                function: function.clone(),
                line: i,
                call: k,
            };
            let answer = match v {
                Ok(v) => Ok(card(&v)?),
                Err(r) => Err(r),
            };
            r.cards.push((at, answer));
        }
        for (j, t) in line.tokens.iter().enumerate() {
            if t.text.trim().is_empty() {
                continue;
            }
            let v = serve.answer(
                out,
                function,
                &format!("token?view=c&line={i}&token={j}&expect={}", pct(&t.text)),
                &format!("token-{i}-{j}"),
            )?;
            let (m, form) = match v {
                Ok(v) => {
                    let (m, form) =
                        menu(function, &v, |target| serve.reading_pick(function, target))?;
                    (Ok(m), form)
                }
                Err(r) => (Err(r), None),
            };
            r.menus.push((
                TokenAt {
                    function: function.clone(),
                    line: i,
                    token: j,
                },
                m,
            ));
            if let Some(form) = form {
                if !r
                    .forms
                    .iter()
                    .any(|f: &CustomizeForm| f.local == form.local)
                {
                    r.forms.push(form);
                }
            }
        }
    }
    if let Ok(v) = serve.answer(out, function, "steps", "steps")? {
        r.steps.push(steps(function, &v)?);
    }
    if c.banner.is_none() && !r.versions.iter().any(|v| v.library == function.library) {
        let path = format!(
            "/api/libraries/{}/versions?nid={}",
            function.library,
            pct(&function.function)
        );
        let (status, body) = serve.get(&path)?;
        if status != 200 {
            return Err(format!("{path}: {status} {body}"));
        }
        std::fs::write(
            out.join("raw")
                .join(format!("{}-versions.json", slug(function))),
            &body,
        )
        .map_err(|e| e.to_string())?;
        let v: Value = serde_json::from_str(&body).map_err(|e| format!("{path}: {e}"))?;
        r.versions.push(versions(&function.library, &v)?);
    }
    r.functions.push((function.clone(), c.name.clone()));
    r.c.push(c);
    Ok(())
}

pub fn pct(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn text(v: &Value, key: &str) -> Result<String, String> {
    v[key]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| format!("no {key} in {v}"))
}

fn said(v: &Value) -> Option<Said> {
    Some(Said {
        kind: v["kind"].as_str()?.into(),
        mark: v["mark"].as_str()?.into(),
        words: v["words"].as_str()?.into(),
    })
}

pub fn storage(v: &Value) -> Option<Storage> {
    if let Some(offset) = v["stack"].as_str() {
        return Some(Storage::Stack {
            offset: offset.into(),
        });
    }
    Some(Storage::Register {
        register: v["register"].as_str()?.into(),
        at: v["at"].as_str()?.into(),
    })
}

fn token_kind(k: &str) -> Result<TokenKind, String> {
    Ok(match k {
        "type" => TokenKind::Type,
        "function" => TokenKind::Function,
        "keyword" => TokenKind::Keyword,
        "constant" => TokenKind::Constant,
        "comment" => TokenKind::Comment,
        "variable" => TokenKind::Variable,
        "parameter" => TokenKind::Parameter,
        "global" => TokenKind::Global,
        "operator" => TokenKind::Operator,
        "syntax" | "plain" => TokenKind::Syntax,
        other => {
            return Err(format!(
                "a token kind serve has and atlas-api lacks: {other}"
            ))
        }
    })
}

pub fn function_c(function: &FunctionId, v: &Value) -> Result<FunctionC, String> {
    let mut lines = Vec::new();
    for l in v["lines"].as_array().ok_or("no lines")? {
        let calls: Vec<Call> = l["calls"]
            .as_array()
            .ok_or("no calls")?
            .iter()
            .map(|c| {
                let j = &c["jump"];
                Ok(Call {
                    name: text(c, "name")?,
                    said: said(&c["said"]),
                    target: match (j["library"].as_str(), j["nid"].as_str()) {
                        (Some(library), Some(nid)) => Some(FunctionId {
                            library: library.into(),
                            function: nid.into(),
                        }),
                        _ => None,
                    },
                })
            })
            .collect::<Result<_, String>>()?;
        let mut tokens = Vec::new();
        for t in l["tokens"].as_array().ok_or("no tokens")? {
            let kind = token_kind(t["kind"].as_str().ok_or("no kind")?)?;
            let text = text(t, "text")?;
            // A call's token is the call of the same name, as serve's page finds it.
            let subject = if let Some(s) = storage(&t["local"]) {
                Some(Subject::Local { storage: s })
            } else if let Some(a) = t["global"].as_u64() {
                Some(Subject::Global { address: a })
            } else if kind == TokenKind::Function {
                calls
                    .iter()
                    .position(|c| c.name == text)
                    .map(|call| Subject::Call { call })
            } else {
                None
            };
            tokens.push(Token {
                text,
                kind,
                said: said(&t["said"]),
                subject,
                value: t["value"].as_u64().map(|v| v as usize),
            });
        }
        lines.push(CodeLine { tokens, calls });
    }
    Ok(FunctionC {
        function: function.clone(),
        name: text(v, "name")?,
        address: v["address"].as_u64().ok_or("no address")?,
        said: said(&v["said"]),
        lines,
        banner: None,
        values: v["values"]
            .as_array()
            .map(|vs| {
                vs.iter()
                    .map(|x| MergedValue {
                        variable: x["variable"].as_str().unwrap_or_default().into(),
                        storage: storage(&x["storage"]),
                        writes: x["writes"]
                            .as_array()
                            .map(|w| {
                                w.iter()
                                    .filter_map(|w| w.as_str().map(String::from))
                                    .collect()
                            })
                            .unwrap_or_default(),
                        line: x["line"].as_u64().unwrap_or(0) as usize,
                    })
                    .collect()
            })
            .unwrap_or_default(),
        warnings: v["warnings"]
            .as_array()
            .map(|w| {
                w.iter()
                    .filter_map(|w| w.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default(),
    })
}

pub fn card(v: &Value) -> Result<CallCard, String> {
    let signature = if v["signature"].is_null() {
        None
    } else {
        let s = &v["signature"];
        Some(Signature {
            returns: text(s, "returns")?,
            params: s["params"]
                .as_array()
                .ok_or("no params")?
                .iter()
                .map(|p| Param {
                    ty: p[0].as_str().unwrap_or_default().into(),
                    name: p[1].as_str().unwrap_or_default().into(),
                })
                .collect(),
            variadic: s["variadic"].as_bool().unwrap_or(false),
        })
    };
    Ok(CallCard {
        callee: FunctionId {
            library: text(v, "library")?,
            function: text(v, "function")?,
        },
        name: text(v, "name")?,
        state: text(v, "state")?,
        said: said(&v["said"]),
        signature,
        doc: v["doc"].as_str().map(String::from),
        from: v["from"].as_str().unwrap_or_default().into(),
        follow: v["follow"].as_str().unwrap_or_default().into(),
        followable: v["followable"].as_bool().unwrap_or(false),
    })
}

fn action(a: &str) -> Result<Action, String> {
    Ok(match a {
        "customize" => Action::Customize,
        "value" => Action::Value,
        "uses" => Action::Uses,
        "copy" => Action::Copy,
        "card" => Action::Card,
        "follow" => Action::Follow,
        "name" => Action::Name,
        "global" => Action::Global,
        other => return Err(format!("an action serve has and atlas-api lacks: {other}")),
    })
}

/// `undefined1 [16]` as the element type and the count.
fn array_of(ty: &str) -> (String, Option<u32>) {
    if let Some((element, n)) = ty.trim().strip_suffix(']').and_then(|t| t.rsplit_once('[')) {
        if let Ok(n) = n.trim().parse() {
            return (element.trim().into(), Some(n));
        }
    }
    (ty.trim().into(), None)
}

pub fn menu(
    function: &FunctionId,
    v: &Value,
    pick: impl Fn(&Value) -> Result<Source, String>,
) -> Result<(TokenMenu, Option<CustomizeForm>), String> {
    let kind = match v["kind"].as_str().ok_or("no kind")? {
        "local" => MenuKind::Local,
        "call" => MenuKind::Call,
        "global" => MenuKind::Global,
        "constant" => MenuKind::Constant,
        "none" => MenuKind::None,
        other => {
            return Err(format!(
                "a menu kind serve has and atlas-api lacks: {other}"
            ))
        }
    };
    let items = v["items"]
        .as_array()
        .ok_or("no items")?
        .iter()
        .map(|i| {
            Ok(MenuItem {
                action: action(i["action"].as_str().ok_or("no action")?)?,
                label: text(i, "label")?,
                detail: i["detail"].as_str().unwrap_or_default().into(),
            })
        })
        .collect::<Result<_, String>>()?;
    let l = &v["local"];
    let form = if l.is_null() {
        None
    } else {
        let (ty, array) = array_of(&text(l, "ty")?);
        Some(CustomizeForm {
            local: LocalId {
                function: function.clone(),
                storage: storage(&l["storage"]).ok_or("a local with no storage")?,
            },
            name: text(l, "name")?,
            ty,
            array,
            types: l["types"]
                .as_array()
                .map(|t| {
                    t.iter()
                        .filter_map(|t| t.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default(),
            uses: l["uses"]
                .as_array()
                .map(|u| {
                    u.iter()
                        .filter_map(|u| u.as_u64().map(|u| u as usize))
                        .collect()
                })
                .unwrap_or_default(),
            source: SourceLine {
                label: l["source"]["cited"]["label"]
                    .as_str()
                    .unwrap_or("no source offered")
                    .into(),
                pick: pick(&l["source"]["target"])?,
            },
        })
    };
    Ok((
        TokenMenu {
            kind,
            head: text(v, "head")?,
            items,
        },
        form,
    ))
}

/// serve's version bar: platforms are names, firmwares and arms `{firmware|arm, text}`.
fn versions(library: &str, v: &Value) -> Result<Versions, String> {
    let choices = |key: &str, id: &str| -> Vec<Choice> {
        v[key]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|c| match c {
                        Value::String(s) => Some(Choice {
                            id: s.clone(),
                            text: s.to_uppercase(),
                        }),
                        c => Some(Choice {
                            id: c[id].as_str().or(c["id"].as_str())?.into(),
                            text: c["text"].as_str()?.into(),
                        }),
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    Ok(Versions {
        library: library.into(),
        bar: text(v, "bar")?,
        platforms: choices("platforms", "platform"),
        firmwares: choices("firmwares", "firmware"),
        arms: choices("arms", "arm"),
    })
}

pub fn steps(function: &FunctionId, v: &Value) -> Result<Steps, String> {
    let steps = v["steps"]
        .as_array()
        .ok_or("no steps")?
        .iter()
        .map(|s| {
            Ok(Step {
                label: text(s, "label")?,
                text: text(s, "text")?,
                state: match s["state"].as_str().ok_or("no state")? {
                    "done" => StepState::Done,
                    "current" => StepState::Current,
                    "todo" => StepState::Todo,
                    "waiting" => StepState::Waiting,
                    "unsourced" => StepState::Unsourced,
                    other => return Err(format!("a step state atlas-api lacks: {other}")),
                },
                why: s["why"].as_str().unwrap_or_default().into(),
                kind: s["kind"].as_str().unwrap_or_default().into(),
                position: s["position"].as_u64().map(|p| p as usize),
                form: s["form"].as_bool().unwrap_or(false),
                open: s["open"]
                    .as_array()
                    .map(|o| {
                        o.iter()
                            .map(|o| Open {
                                what: o["what"].as_str().unwrap_or_default().into(),
                                methods: o["methods"].as_str().unwrap_or_default().into(),
                                person: o["person"].as_bool().unwrap_or(false),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                notes: s["notes"]
                    .as_array()
                    .map(|n| {
                        n.iter()
                            .filter_map(|n| n.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default(),
            })
        })
        .collect::<Result<_, String>>()?;
    Ok(Steps {
        function: function.clone(),
        steps,
        done: v["done"].as_u64().unwrap_or(0) as usize,
        total: v["total"].as_u64().unwrap_or(0) as usize,
        name: v["name"].as_str().unwrap_or_default().into(),
        group: v["group"].as_str().unwrap_or_default().into(),
        percent: v["percent"].as_f64().unwrap_or(0.0).round() as u32,
        current: v["current"].as_u64().map(|c| c as usize),
    })
}

/// The value of `key` in the `[section]` of a pins.toml.
pub fn pin(pins: &str, section: &str, key: &str) -> Option<String> {
    let mut inside = false;
    for line in pins.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            inside = line == format!("[{section}]");
        } else if inside {
            if let Some((k, v)) = line.split_once('=') {
                if k.trim() == key {
                    return Some(v.trim().trim_matches('"').into());
                }
            }
        }
    }
    None
}

/// unlink(2) of ps4-abi's pinned FreeBSD 11 tree, by its pinned mandoc, as Markdown.
///
/// mandoc's Markdown output draws `.Xr` as plain text, so each `.Xr name section` is given to it
/// as `.Lk man:name.section name(section)`, which it renders as a Markdown link.
fn unlink_page(pins: &str) -> Result<ManualPage, String> {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let commit = pin(pins, "freebsd.11", "commit").ok_or("pins.toml has no [freebsd.11] commit")?;
    let version = pin(pins, "mandoc", "version").ok_or("pins.toml has no [mandoc] version")?;
    let tree = home.join(format!(".cache/ps4-abi-freebsd-{}", &commit[..12]));
    let file = "lib/libc/sys/unlink.2";
    let mdoc = std::fs::read_to_string(tree.join(file)).map_err(|e| {
        format!(
            "{}: {e} (ps4-abi's scripts/fetch-freebsd.sh)",
            tree.join(file).display()
        )
    })?;
    let mandoc = home.join(format!(".cache/ps4-abi-mandoc/{version}/bin/mandoc"));
    let markdown = crate::views::markdown_of(&mandoc, &mdoc).map_err(|e| format!("{file}: {e}"))?;
    Ok(ManualPage {
        page: PageId {
            name: "unlink".into(),
            section: "2".into(),
        },
        from: format!(
            "FreeBSD 11 @ {} {file}, mandoc {version} -T markdown",
            &commit[..12]
        ),
        markdown,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_array_type_splits_into_its_element_and_count() {
        assert_eq!(array_of("undefined1 [16]"), ("undefined1".into(), Some(16)));
        // Control: a type that is no array keeps its text and no count.
        assert_eq!(array_of("int32_t"), ("int32_t".into(), None));
    }

    #[test]
    fn a_pin_is_read_from_its_own_section_only() {
        let pins = "[a]\nversion = \"1\"\n[mandoc]\nversion = \"1.14.6\"\n";
        assert_eq!(pin(pins, "mandoc", "version").as_deref(), Some("1.14.6"));
        assert_eq!(pin(pins, "b", "version"), None);
    }

    #[test]
    fn a_chunked_body_is_joined() {
        assert_eq!(dechunk("3\r\nabc\r\n2\r\nde\r\n0\r\n\r\n"), "abcde");
    }
}
