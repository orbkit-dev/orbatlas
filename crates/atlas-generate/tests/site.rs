// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The public site (ps4-abi decision-34, ABI-135): that nothing ps4-abi decision-34 keeps out reaches it, planted in
//! every input the generator reads; that a FreeBSD reference links to man.freebsd.org at its section;
//! that every page carries the notice and the attribution; that every link is relative and resolves,
//! with nothing loaded from elsewhere; that a page's address is its identity alone; and that the
//! changelog lists only what both versions measured. Each check beside the control that fails it.
//! `ps4-abi site --check`'s planted-change control is probe-cli's stale test.

mod support;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;

use atlas_generate::reader::{self, Paths, Site};
use atlas_generate::{manuals, site};
use serde_json::{json, Value};

fn root() -> PathBuf {
    support::root().to_path_buf()
}

/// The pinned mandoc. ⚠ Missing, it fails: `pins::mandoc` names it and the render says so.
fn mandoc() -> PathBuf {
    let m = support::pinned().mandoc.clone();
    assert!(m.is_file(), "{}: run `cargo xtask bootstrap`", m.display());
    m
}

fn repository() -> Paths {
    let r = root();
    Paths {
        measured: r.join("measured"),
        names: r.join("names"),
        external: r.join("external/ps4libdoc"),
        freebsd_man: r.join(atlas_external::freebsd_doc::DIR),
        include: r.join("include"),
    }
}

/// The site of the committed trees, and its files, once.
fn committed() -> &'static (Site, BTreeMap<String, Vec<u8>>) {
    static SITE: OnceLock<(Site, BTreeMap<String, Vec<u8>>)> = OnceLock::new();
    SITE.get_or_init(|| {
        let site = reader::site(&repository(), support::pinned())
            .expect("the committed trees give a site");
        let forbidden = site::Forbidden::load(&site, &[]).expect("the FreeBSD pages it references");
        let files = site::build(&site, &mandoc(), Some(&forbidden))
            .expect("the committed trees publish nothing decision-34 keeps out");
        (site, files)
    })
}

fn text(files: &BTreeMap<String, Vec<u8>>, path: &str) -> String {
    String::from_utf8_lossy(&files[path]).into_owned()
}

fn html(files: &BTreeMap<String, Vec<u8>>) -> impl Iterator<Item = (&String, String)> {
    files
        .iter()
        .filter(|(p, _)| p.ends_with(".html"))
        .map(|(p, b)| (p, String::from_utf8_lossy(b).into_owned()))
}

// --- the pages the site has -----------------------------------------------------------------------

/// AC #1: the index, a page per library, one per declared function (its manual page inside the
/// frame), the headers and availability.json, and a search index.
#[test]
fn the_site_has_every_page_it_promises() {
    let (site, files) = committed();
    for path in [
        reader::INDEX,
        reader::CHANGELOG,
        reader::SEARCH,
        site::STYLE,
        site::SCRIPT,
        site::LOGO,
        site::FAVICON,
    ] {
        assert!(files.contains_key(path), "no {path}");
    }
    assert!(files.contains_key("include/orbis/availability.json"));
    assert!(files.contains_key("include/orbis/libkernel.h"));
    // ATL-18: the archive holds include/ whole, each file as include/ holds it.
    let held = atlas_generate::archive::read(&files[reader::ARCHIVE]).expect("the archive");
    let include = root().join("include");
    let mut on_disk = BTreeMap::new();
    for f in std::fs::read_dir(include.join("orbis"))
        .expect("include/orbis")
        .flatten()
    {
        let name = f.file_name().to_string_lossy().into_owned();
        on_disk.insert(
            format!("include/orbis/{name}"),
            std::fs::read(f.path()).expect("read"),
        );
    }
    on_disk.insert(
        "include/libc-report.md".to_string(),
        std::fs::read(include.join("libc-report.md")).expect("the libc report"),
    );
    assert_eq!(held, on_disk);
    let shown = site.index.archive.as_ref().expect("the archive shown");
    assert_eq!(shown.bytes, files[reader::ARCHIVE].len());
    assert_eq!(shown.sha256, atlas_testkit::sha256(&files[reader::ARCHIVE]));
    assert!(!site.libraries.is_empty() && !site.functions.is_empty());
    for l in &site.libraries {
        assert!(files.contains_key(&reader::library_url(&l.summary.library)));
    }
    let man = root().join(atlas_generate::manuals::DIR).join("man3");
    let on_disk = std::fs::read_dir(&man).map(|d| d.count()).unwrap_or(0);
    assert_eq!(
        on_disk,
        site.functions.len(),
        "a page per manual page in man/"
    );
    for f in &site.functions {
        let page = text(files, &f.url);
        assert!(
            page.contains("<div class=\"manual\">")
                && page.contains("id=\"HISTORY\"")
                && !page.contains("id=\"EVIDENCE\"")
                && page.contains("id=\"evidence\""),
            "{}: not its manual page in the frame",
            f.url
        );
        assert_eq!(
            files[&f.manual_url],
            f.manual.as_bytes(),
            "{}: its source",
            f.url
        );
    }
    let search: Vec<Value> =
        serde_json::from_slice(&files[reader::SEARCH]).expect("search.json is JSON");
    assert!(search.iter().any(|e| e["name"] == "sceKernelUsleep"));
}

/// ATL-18: every page's header links the headers' archive, relative to the page, with its size and
/// its sha256; the READ-ONLY badge is gone; the index says how to use it. The control: the same
/// page with no archive shown carries no link, so the link is the reader's data.
#[test]
fn every_page_links_the_headers_archive() {
    let (site, files) = committed();
    let a = site.index.archive.as_ref().expect("the archive shown");
    let mut pages = 0;
    for (path, page) in html(files) {
        let root = site::root_of(path);
        let link = format!("href=\"{root}{}\" download", reader::ARCHIVE);
        assert!(page.contains(&link), "{path}: no link to the archive");
        assert!(page.contains("Download the headers"), "{path}");
        assert!(
            page.contains(&format!("{} bytes", a.bytes)),
            "{path}: no size"
        );
        assert!(page.contains(&a.sha256), "{path}: no sha256");
        assert!(
            !page.contains("READ-ONLY") && !page.contains("class=\"badge\""),
            "{path}"
        );
        pages += 1;
    }
    assert!(pages > 100, "{pages}");
    assert!(
        !site::STYLE_CSS.contains("badge"),
        "the badge's style is left"
    );
    let index = text(files, reader::INDEX);
    assert!(
        index.contains(&format!("tar -xzf {}", reader::ARCHIVE)),
        "{index}"
    );
    assert!(index.contains("-I\"$PWD/include\""), "{index}");
    let mut without = site.clone();
    without.index.archive = None;
    let page = site::page(&without, &mandoc(), reader::CHANGELOG)
        .expect("the changelog")
        .expect("rendered");
    assert!(!String::from_utf8_lossy(&page).contains(reader::ARCHIVE));
}

/// ps4-abi ABI-141: a function's page lists the evidence the manual page's facts leave out, each
/// sentence of the reader's, in its own collapsible section; ATL-34: the manual page's EVIDENCE lists
/// each too, and the site renders the page without it. The control: the sections above EVIDENCE
/// carry none of it, so it is the reader's data the site shows, and a page without evidence would
/// show an empty list.
#[test]
fn a_function_page_shows_the_evidence_its_manual_page_leaves_out() {
    let (site, files) = committed();
    let mut shown = 0;
    for f in &site.functions {
        assert!(!f.evidence.is_empty(), "{}: no evidence", f.url);
        let page = text(files, &f.url);
        let at = page
            .find("<details class=\"evidence\" id=\"evidence\">")
            .unwrap_or_else(|| panic!("{}: no evidence section", f.url));
        let section = &page[at..page[at..].find("</details>").map_or(page.len(), |e| at + e)];
        for sentence in &f.evidence {
            assert!(
                section.contains(&format!("<li>{}</li>", site::esc(sentence))),
                "{}: {sentence:?} not in its evidence",
                f.url
            );
            let words: String = sentence
                .split_whitespace()
                .take(6)
                .collect::<Vec<_>>()
                .join(" ");
            let evidence = &f.manual[f.manual.find("\n.Sh EVIDENCE\n").expect("EVIDENCE")..];
            for line in manuals::text_lines(sentence) {
                assert!(
                    evidence.contains(&line),
                    "{}: {line:?} not in EVIDENCE",
                    f.url
                );
            }
            if words.contains("--") || words.contains("NID") {
                continue;
            }
            assert!(
                !manuals::without_evidence(&f.manual).contains(&words),
                "{}: the manual page carries {words:?}",
                f.url
            );
            shown += 1;
        }
    }
    assert!(shown > site.functions.len(), "{shown} sentences shown");

    let mut bare = site.functions[0].clone();
    bare.evidence.clear();
    let mut one = site.clone();
    one.functions = vec![bare];
    let files = site::render(&one, &mandoc()).expect("renders");
    let page = text(&files, &one.functions[0].url);
    assert!(page.contains("<ul>\n\n</ul>\n</details>"), "{page}");
}

// --- what never leaves ----------------------------------------------------------------------------

/// A scratch copy of one library's inputs: its measurement and corpora, its names file as `edit`
/// changes it, and include/orbis with `plant` appended to its header.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn scratch(
    name: &str,
    edit: &dyn Fn(&mut serde_json::Map<String, Value>),
    plant: &str,
) -> (Scratch, Paths) {
    let dir = std::env::temp_dir().join(format!("ps4-abi-site-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let r = root();
    let lib = "libSceIme";
    std::fs::create_dir_all(dir.join("measured")).expect("mkdir");
    std::fs::copy(
        r.join(format!("measured/{lib}.json")),
        dir.join(format!("measured/{lib}.json")),
    )
    .expect("copy the measurement");
    for corpus in std::fs::read_dir(r.join("measured/callers"))
        .expect("callers")
        .flatten()
    {
        let from = corpus.path().join(format!("{lib}.json"));
        if from.is_file() {
            let to = dir.join("measured/callers").join(corpus.file_name());
            std::fs::create_dir_all(&to).expect("mkdir");
            std::fs::copy(&from, to.join(format!("{lib}.json"))).expect("copy a corpus");
        }
    }
    let names_text = std::fs::read_to_string(r.join(format!("names/{lib}.yaml"))).expect("names");
    let mut doc = atlas_choices::names::read(&names_text).expect("the names file reads");
    edit(&mut doc);
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    std::fs::write(
        dir.join(format!("names/{lib}.yaml")),
        atlas_choices::names::write(&doc, &atlas_choices::names::preamble(&names_text)),
    )
    .expect("write names");
    std::fs::create_dir_all(dir.join("include/orbis")).expect("mkdir");
    for f in std::fs::read_dir(r.join("include/orbis"))
        .expect("include")
        .flatten()
    {
        let mut bytes = std::fs::read(f.path()).expect("read");
        if f.file_name() == *format!("{lib}.h").as_str() {
            bytes.extend_from_slice(plant.as_bytes());
        }
        std::fs::write(dir.join("include/orbis").join(f.file_name()), bytes).expect("copy");
    }
    std::fs::copy(
        r.join("include/libc-report.md"),
        dir.join("include/libc-report.md"),
    )
    .expect("copy the libc report");
    let paths = Paths {
        measured: dir.join("measured"),
        names: dir.join("names"),
        include: dir.join("include"),
        ..repository()
    };
    (Scratch(dir), paths)
}

fn entry<'d>(doc: &'d mut serde_json::Map<String, Value>, name: &str) -> &'d mut Value {
    doc.get_mut("functions")
        .and_then(Value::as_array_mut)
        .and_then(|fs| fs.iter_mut().find(|f| f["function"] == name))
        .unwrap_or_else(|| panic!("no {name}"))
}

/// Twelve words of the DESCRIPTION of FreeBSD's munmap(2), as the pinned tree has it.
fn freebsd_sentence() -> String {
    let docs = atlas_external::freebsd_doc::Docs::load(
        &support::pinned().trees,
        &root().join(atlas_external::freebsd_doc::DIR),
    )
    .expect("the pinned trees");
    let page = docs
        .trees
        .iter()
        .flat_map(|t| atlas_external::freebsd_doc::page_paths(t, "munmap", "2"))
        .next()
        .expect("munmap(2) in a pinned tree");
    let text = std::fs::read_to_string(page).expect("munmap.2");
    let rendered = atlas_external::mdoc::render(&site::prose(&text))
        .text(200)
        .join(" ");
    let at = rendered.find("DESCRIPTION").expect("a DESCRIPTION");
    rendered[at + "DESCRIPTION".len()..]
        .split_whitespace()
        .take(12)
        .collect::<Vec<_>>()
        .join(" ")
}

const LISTING: &str = "149e0  push  rbp";
const GHIDRA: &str = "undefined8 FUN_00101a20(long param_1) { uVar1 = 0; }";
const BYTES: &str = "48 89 e5 41 57 41 56 53";
const HOST: &str = "/Users/planted/ps4-abi-store/ps4/firmware/11.00/libSceIme.sprx";
const KLOG: &str = "10:27:20.219 <118>run.begin hello 54457e6a32da688b";
const HEADER_HOST: &str = "\n/* /home/planted/.cache/ps4-abi-modules/11.00 */\n";

/// AC #2: every forbidden kind, planted in the inputs the generator reads — a names file's prose,
/// which the manual page carries, and a header offered to download — is refused, each named. The
/// control is the same generator without the filter: every planted text is in its files.
#[test]
fn nothing_decision_34_keeps_out_reaches_the_site() {
    let freebsd = freebsd_sentence();
    // A reading of the image backs a doc (ps4-abi decision-24): the planted prose is sourced like any other.
    let reading = |parts: &[&str]| json!({"for": parts, "kind": "reading", "image": "libSceIme.sprx", "at": "0x1000"});
    let edit = |doc: &mut serde_json::Map<String, Value>| {
        let open = entry(doc, "sceImeOpen");
        open["doc"] = json!(LISTING);
        open["returns_doc"] = json!(BYTES);
        open["see_also"] = json!(["munmap(2)"]);
        open["sources"]
            .as_array_mut()
            .expect("sources")
            .push(reading(&["doc", "returns_doc"]));
        let panel = entry(doc, "sceImeGetPanelSize");
        panel["doc"] = json!(GHIDRA);
        panel["returns_doc"] = json!(freebsd.clone());
        panel["sources"]
            .as_array_mut()
            .expect("sources")
            .push(reading(&["doc", "returns_doc"]));
        let close = entry(doc, "sceImeClose");
        close["doc"] = json!(KLOG);
        close["errors"] = json!([{"code": "EINVAL", "text": HOST}]);
        close["sources"]
            .as_array_mut()
            .expect("sources")
            .push(reading(&["doc", "errors"]));
    };
    let (_scratch, paths) = scratch("leak", &edit, HEADER_HOST);
    let site =
        reader::site(&paths, support::pinned()).expect("the planted inputs are still a site");
    let forbidden = site::Forbidden::load(&site, &[]).expect("forbidden");
    assert!(
        !forbidden.freebsd.is_empty(),
        "munmap(2) is referenced, so its text is held"
    );

    let refused = site::build(&site, &mandoc(), Some(&forbidden)).expect_err("refused");
    for (kind, file) in [
        (site::DISASSEMBLY, "libSceIme/sceImeOpen.html"),
        (site::INSTRUCTION_BYTES, "libSceIme/sceImeOpen.html"),
        (site::GHIDRA_C, "libSceIme/sceImeGetPanelSize.html"),
        (site::FREEBSD_TEXT, "libSceIme/sceImeGetPanelSize.html"),
        (site::RAW_KLOG, "libSceIme/sceImeClose.html"),
        (site::HOST_PATH, "libSceIme/sceImeClose.html"),
        (site::HOST_PATH, "include/orbis/libSceIme.h"),
        // ATL-18: and the archive of include/ that holds it.
        (
            site::HOST_PATH,
            "orbis-headers.tar.gz:include/orbis/libSceIme.h",
        ),
        (site::RAW_KLOG, "man/man3/sceImeClose.3"),
    ] {
        assert!(
            refused.contains(&format!("  {file}: {kind}: ")),
            "{kind} in {file} not refused:\n{refused}"
        );
    }

    // The control: without the filter, every planted text is published.
    let files = site::build(&site, &mandoc(), None).expect("unfiltered");
    let everything: String = files
        .iter()
        .map(|(p, b)| {
            let t = String::from_utf8_lossy(b).into_owned();
            if p.ends_with(".html") {
                site::visible(&t)
            } else {
                t
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let flat = everything.split_whitespace().collect::<Vec<_>>().join(" ");
    let held = atlas_generate::archive::read(&files[reader::ARCHIVE]).expect("the archive");
    assert!(
        String::from_utf8_lossy(&held["include/orbis/libSceIme.h"]).contains(HEADER_HOST.trim()),
        "control: the archive holds the planted header"
    );
    for planted in [
        LISTING,
        GHIDRA,
        BYTES,
        HOST,
        KLOG,
        HEADER_HOST.trim(),
        &freebsd,
    ] {
        let planted = planted.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            flat.contains(&planted),
            "control: {planted:?} is not published unfiltered"
        );
    }
}

/// Each detector against legitimate text the site does carry: a method that describes instructions
/// in prose, a caller label, a digest, a console path, a firmware's time of a run, FreeBSD's name.
#[test]
fn what_the_site_legitimately_says_is_no_leak() {
    let forbidden = site::Forbidden::new(vec!["/Users/someone".into()], &[]);
    let fine = "the errno-wrapper template: push rbp; mov rbp,rsp; test eax,eax; js to a call of \
                the errno function, lea ecx,[rax-0x7ffe0000]. libSceHttp.sprx:fn_19e30:0x19e89 at \
                0x149e0. sha256 b3e13917da66a8d0c3 /system/common/lib/libkernel.sprx ended at \
                16:18:12.921 with done. FreeBSD's munmap(2), 1024 and 2048 bytes. undefined behaviour";
    let files: BTreeMap<String, Vec<u8>> =
        [("a.html".to_string(), fine.as_bytes().to_vec())].into();
    assert_eq!(Vec::<site::Leak>::new(), site::leaks(&files, &forbidden));
    // The control: the same file with a listing line in it.
    let planted: BTreeMap<String, Vec<u8>> = [(
        "a.html".to_string(),
        format!("{fine}   149e0  mov  rbp, rsp").into_bytes(),
    )]
    .into();
    let found = site::leaks(&planted, &forbidden);
    assert_eq!(1, found.len(), "{found:?}");
    assert_eq!(site::DISASSEMBLY, found[0].kind);
}

// --- FreeBSD, the notice, the links ---------------------------------------------------------------

/// Every FreeBSD reference of `files`: each `<a class="Xr">` whose target is not a page here, as
/// (its text, its target).
fn xr_links(page: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for part in page.split("<a class=\"Xr\" href=\"").skip(1) {
        let Some((href, rest)) = part.split_once("\">") else {
            continue;
        };
        let text = rest.split("</a>").next().unwrap_or("");
        out.push((text.to_string(), href.replace("&amp;", "&")));
    }
    out
}

/// What is wrong with a page's FreeBSD references: one that links anywhere but FreeBSD's page on
/// man.freebsd.org at the section it names.
fn freebsd_faults(path: &str, page: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (text, href) in xr_links(page) {
        if !href.contains("://") {
            continue;
        }
        let Some((name, section)) = text.strip_suffix(')').and_then(|t| t.split_once('(')) else {
            out.push(format!("{path}: {text}: not name(section)"));
            continue;
        };
        if href != reader::freebsd_url(name, section) {
            out.push(format!("{path}: {text} links {href}"));
        }
    }
    out
}

/// AC #3: FreeBSD references link to man.freebsd.org at the matching section. (No FreeBSD text is
/// copied: the leak test above.) The control plants a reference at the wrong section.
#[test]
fn a_freebsd_reference_links_to_its_page_at_its_section() {
    let (_, files) = committed();
    let mut seen = 0;
    for (path, page) in html(files) {
        seen += xr_links(&page)
            .iter()
            .filter(|(_, h)| h.contains("://"))
            .count();
        assert_eq!(Vec::<String>::new(), freebsd_faults(path, &page));
    }
    assert!(seen > 10, "too few FreeBSD references: {seen}");
    let planted = "<a class=\"Xr\" href=\"https://man.freebsd.org/cgi/man.cgi?query=munmap&amp;sektion=3\">munmap(2)</a>";
    assert_eq!(1, freebsd_faults("x.html", planted).len());
}

const NOTICE: &str = "not affiliated with or endorsed by Sony Interactive Entertainment";

fn notice_faults(path: &str, page: &str) -> Vec<String> {
    let mut out = Vec::new();
    for needed in [
        NOTICE,
        "https://github.com/idc/ps4libdoc",
        "man.freebsd.org",
        "BSD licence",
    ] {
        if !page.contains(needed) {
            out.push(format!("{path}: no {needed:?}"));
        }
    }
    // ATL-50: OrbKit's own logo (the header's mark, the favicon) is the one image a page shows;
    // ps4-abi ABI-135 keeps any other, a PlayStation logo above all, off the site.
    let mut rest = page.to_string();
    for own in [site::LOGO, site::FAVICON] {
        rest = rest.replace(own, "own-mark");
    }
    for part in rest.split("<img").skip(1) {
        let tag = part.split('>').next().unwrap_or("");
        if !tag.contains("src=\"") || !tag.contains("own-mark\"") {
            out.push(format!("{path}: <img{tag}>"));
        }
    }
    for banned in ["<svg class=\"logo", "logo."] {
        if rest.contains(banned) {
            out.push(format!("{path}: {banned}"));
        }
    }
    out
}

/// AC #4: every page carries the notice and the attribution for ps4libdoc and FreeBSD, and no
/// image but OrbKit's logo (ATL-50). The control strips the notice from one page and plants an
/// image in another.
#[test]
fn every_page_carries_the_notice_and_the_attribution() {
    let (_, files) = committed();
    for (path, page) in html(files) {
        assert_eq!(Vec::<String>::new(), notice_faults(path, &page));
    }
    let index = text(files, reader::INDEX);
    assert_eq!(1, notice_faults("i", &index.replace(NOTICE, "")).len());
    assert_eq!(
        2,
        notice_faults(
            "i",
            &index.replace("<main>", "<main><img src=\"logo.png\">")
        )
        .len()
    );
}

/// Every attribute value `attr="…"` of `page`.
fn attrs<'p>(page: &'p str, attr: &str) -> Vec<&'p str> {
    page.split(&format!(" {attr}=\""))
        .skip(1)
        .filter_map(|p| p.split('"').next())
        .collect()
}

/// `url` from the page at `from`, as a path under the site's root.
fn resolve(from: &str, url: &str) -> String {
    let mut parts: Vec<&str> = from.split('/').collect();
    parts.pop();
    for seg in url.split('/') {
        match seg {
            ".." => {
                parts.pop();
            }
            "." | "" => {}
            s => parts.push(s),
        }
    }
    parts.join("/")
}

/// What stops `files` working from a plain static bucket: a link that is not relative, one that
/// resolves to no file, anything loaded from elsewhere, a link elsewhere but to FreeBSD's pages or
/// ps4libdoc.
fn link_faults(files: &BTreeMap<String, Vec<u8>>) -> Vec<String> {
    let mut out = Vec::new();
    for (path, page) in html(files) {
        for tag in ["<link ", "<script "] {
            for part in page.split(tag).skip(1) {
                let head = part.split('>').next().unwrap_or("");
                if head.contains("://") || head.contains("=\"/") {
                    out.push(format!("{path}: loads from elsewhere: {tag}{head}>"));
                }
            }
        }
        for src in attrs(&page, "src") {
            if src.contains("://") || src.starts_with('/') {
                out.push(format!("{path}: src {src}"));
            } else if !files.contains_key(&resolve(path, src)) {
                // ATL-50: the header's logo, as a link's target, is a file of the site.
                out.push(format!("{path}: src {src} leads nowhere"));
            }
        }
        for href in attrs(&page, "href") {
            let href = href.replace("&amp;", "&");
            if href.starts_with('#') {
                continue;
            }
            if href.contains("://") {
                let allowed = href.starts_with(reader::FREEBSD_MAN)
                    || href == "https://man.freebsd.org/"
                    || href == "https://github.com/idc/ps4libdoc";
                if !allowed {
                    out.push(format!("{path}: links elsewhere: {href}"));
                }
                continue;
            }
            if href.starts_with('/') {
                out.push(format!("{path}: not relative: {href}"));
                continue;
            }
            let target = resolve(path, href.split('#').next().unwrap_or(""));
            if !files.contains_key(&target) {
                out.push(format!("{path}: {href} leads nowhere"));
            }
        }
    }
    for asset in [site::STYLE, site::SCRIPT] {
        let t = String::from_utf8_lossy(&files[asset]).into_owned();
        if t.contains("://") || t.contains("@import") {
            out.push(format!("{asset}: reaches elsewhere"));
        }
    }
    out
}

/// AC #5: relative links only, each to a file of the site; nothing loaded from elsewhere; the
/// templates are the crate's. The control plants an absolute link, a dead one, a script from
/// elsewhere and an image the site lacks.
#[test]
fn the_site_works_from_a_plain_static_bucket() {
    let (_, files) = committed();
    assert_eq!(Vec::<String>::new(), link_faults(files));
    assert_eq!(site::STYLE_CSS.as_bytes(), files[site::STYLE].as_slice());
    assert_eq!(site::SEARCH_JS.as_bytes(), files[site::SCRIPT].as_slice());
    assert_eq!(site::LOGO_SVG, files[site::LOGO].as_slice());
    assert_eq!(site::FAVICON_PNG, files[site::FAVICON].as_slice());
    let mut planted = files.clone();
    let index = text(files, reader::INDEX).replace(
        "<main>",
        "<main><a href=\"/abs.html\">a</a><a href=\"nosuch.html\">b</a><script src=\"https://cdn.example/x.js\"></script><img src=\"nologo.svg\">",
    );
    planted.insert(reader::INDEX.into(), index.into_bytes());
    let found = link_faults(&planted);
    assert_eq!(5, found.len(), "{found:#?}");
}

// --- addresses ------------------------------------------------------------------------------------

/// What breaks the address scheme: a page not at `<library>/<function>.html`, `<library>/index.html`,
/// or a file the site lacks at the address.
fn url_faults(site: &Site, files: &BTreeMap<String, Vec<u8>>) -> Vec<String> {
    let mut out = Vec::new();
    for f in &site.functions {
        if f.url != format!("{}/{}.html", f.library, f.name) {
            out.push(format!("{}: not {}/{}.html", f.url, f.library, f.name));
        }
        if !files.contains_key(&f.url) {
            out.push(format!("{}: no such file", f.url));
        }
    }
    for l in &site.libraries {
        let url = format!("{}/index.html", l.summary.library);
        if l.summary.url != url || !files.contains_key(&url) {
            out.push(format!("{}: not {url}", l.summary.url));
        }
    }
    out
}

/// The owner's criterion: a page's address is a function of its identity alone, so orbsdk's pages
/// can link to it. The same (library, function) gives the same address whatever the data says —
/// here the scratch site, whose names the leak test changed — and the control, a page given another
/// address, is caught.
#[test]
fn a_page_is_at_an_address_its_identity_alone_decides() {
    assert_eq!(
        "libkernel/sceKernelUsleep.html",
        reader::function_url("libkernel", "sceKernelUsleep")
    );
    assert_eq!("libkernel/index.html", reader::library_url("libkernel"));
    assert_eq!("changelog/index.html", reader::CHANGELOG);
    assert_eq!(
        "man/man3/sceKernelUsleep.3",
        reader::manual_url("sceKernelUsleep")
    );
    let (site, files) = committed();
    assert_eq!(Vec::<String>::new(), url_faults(site, files));

    // Other data, the same addresses.
    let edit = |doc: &mut serde_json::Map<String, Value>| {
        entry(doc, "sceImeClose")["note"] = json!("changed");
    };
    let (_scratch, paths) = scratch("urls", &edit, "");
    let other = reader::site(&paths, support::pinned()).expect("a site");
    let ours: Vec<&str> = site
        .functions
        .iter()
        .filter(|f| f.library == "libSceIme")
        .map(|f| f.url.as_str())
        .collect();
    let theirs: Vec<&str> = other.functions.iter().map(|f| f.url.as_str()).collect();
    assert_eq!(ours, theirs);

    let mut moved = site.clone();
    moved.functions[0].url = format!(
        "{}/{}-2.html",
        moved.functions[0].library, moved.functions[0].name
    );
    assert_eq!(2, url_faults(&moved, files).len());
}

// --- the changelog --------------------------------------------------------------------------------

/// AC #6: with one firmware the changelog says there is nothing to compare between firmwares.
#[test]
fn with_one_firmware_there_is_nothing_to_compare() {
    let (site, files) = committed();
    assert_eq!(vec!["11.00".to_string()], site.changelog.firmwares);
    assert!(!site.changelog.comparable());
    assert!(site
        .changelog
        .libraries
        .iter()
        .all(|l| l.firmwares.is_empty()));
    assert!(text(files, reader::CHANGELOG).contains(
        "Only firmware 11.00 is measured: there is nothing to compare between firmwares."
    ));
}

/// AC #6: an older root that measured one fact otherwise and left another unmeasured lists the first
/// and not the second: only what both sides measured is a difference. The control is the changed
/// fact, which is listed.
#[test]
fn the_changelog_lists_only_what_both_versions_measured() {
    let dir = std::env::temp_dir().join(format!("ps4-abi-site-changelog-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let _cleanup = Scratch(dir.clone());
    let lib = "libSceIme";
    let text = std::fs::read_to_string(root().join(format!("measured/{lib}.json"))).expect("read");
    let newest: Value = serde_json::from_str(&text).expect("json");
    let (changed, dropped) = {
        let mut with: Vec<(&String, &Value)> = newest["functions"]
            .as_object()
            .expect("functions")
            .iter()
            .filter(|(_, r)| {
                r["arity"]["floor"]["value"].is_u64() && r["variadic"]["value"].is_boolean()
            })
            .collect();
        with.sort_by_key(|(n, _)| (*n).clone());
        assert!(with.len() >= 2, "two functions with a floor and a verdict");
        (with[0].0.clone(), with[1].0.clone())
    };
    let mut older = newest.clone();
    older["image"]["firmware"] = json!("9.00");
    let floor = older["functions"][&changed]["arity"]["floor"]["value"]
        .as_u64()
        .expect("floor");
    older["functions"][&changed]["arity"]["floor"]["value"] = json!(floor + 1);
    // Not measured in the older version: the fact absent (a null where the model holds a boolean
    // is a record that does not read, and generates nothing, ATL-7.5).
    older["functions"][&dropped]
        .as_object_mut()
        .expect("a record")
        .remove("variadic");
    older["functions"][&dropped]["arity"]["floor"] = Value::Null;
    std::fs::create_dir_all(dir.join("measured/firmware/9.00")).expect("mkdir");
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    std::fs::write(dir.join(format!("measured/{lib}.json")), &text).expect("write");
    std::fs::write(
        dir.join(format!("measured/firmware/9.00/{lib}.json")),
        serde_json::to_string_pretty(&older).expect("json"),
    )
    .expect("write");
    let roots = atlas_generate::roots::of_platform(
        &dir.join("measured"),
        atlas_format::conventions::REFERENCE,
    )
    .expect("two roots");
    assert_eq!(2, roots.len());
    let changes = reader::library_changes(
        &roots,
        &dir.join("names"),
        &root().join("external/ps4libdoc"),
        lib,
        &BTreeMap::new(),
    )
    .expect("changes")
    .expect("measured");
    let nids: Vec<&str> = changes.firmwares.iter().map(|f| f.nid.as_str()).collect();
    assert_eq!(vec![changed.as_str()], nids, "{changes:#?}");
    let what: Vec<&str> = changes.firmwares[0]
        .changes
        .iter()
        .map(|c| c.what.as_str())
        .collect();
    assert_eq!(1, what.len(), "{what:?}");
    assert!(what[0].starts_with("arity floor"), "{what:?}");
}

/// ps4-abi decision-38: annotations/ describes Sony's code from the inside, so the site never reads it. A
/// canary name in an annotations file beside names/ reaches no file of the site, and neither the
/// reader nor the site's generator names the directory. The control: the same canary written into
/// names/, as a function's doc, is published, so the search would find it.
#[test]
fn the_site_never_reads_annotations() {
    const CANARY: &str = "zz_annotation_canary";
    for source in [
        include_str!("../src/site.rs"),
        include_str!("../src/reader.rs"),
    ] {
        assert!(
            !source.contains("annotations"),
            "the site's code names annotations/"
        );
    }
    let published = |edit: &dyn Fn(&mut serde_json::Map<String, Value>)| {
        let (scratch, paths) = scratch("annotations", edit, "");
        let m: Value = serde_json::from_str(
            &std::fs::read_to_string(scratch.0.join("measured/libSceIme.json")).expect("measured"),
        )
        .expect("JSON");
        let mut doc = atlas_choices::annotations::empty(
            "libSceIme",
            m["image"]["source_path"].as_str().expect("a path"),
            m["image"]["sha256"].as_str().expect("a sha256"),
        );
        let reading = json!([{"for": ["name"], "kind": "reading", "image": "libSceIme.sprx", "at": "0x7ab0"}]);
        doc.insert(
            "functions".into(),
            json!([{"address": "0x7ab0", "name": CANARY, "sources": reading}]),
        );
        doc.insert(
            "locals".into(),
            json!([{"function": "0x7ab0", "stack": "-0x40", "name": format!("{CANARY}_local"), "sources": reading}]),
        );
        let file = scratch.0.join("annotations/ps4/11.00/libSceIme.yaml");
        std::fs::create_dir_all(file.parent().expect("a parent")).expect("mkdir");
        std::fs::write(&file, atlas_choices::annotations::write(&doc, "")).expect("write");
        let site = reader::site(&paths, support::pinned()).expect("a site");
        let files = site::build(&site, &mandoc(), None).expect("built");
        files
            .values()
            .any(|b| String::from_utf8_lossy(b).contains(CANARY))
    };
    assert!(
        !published(&|_| {}),
        "a name of annotations/ reached the site"
    );
    let control = |doc: &mut serde_json::Map<String, Value>| {
        let open = entry(doc, "sceImeOpen");
        open["doc"] = json!(format!("Opens it, {CANARY}."));
        open["sources"].as_array_mut().expect("sources").push(
            json!({"for": ["doc"], "kind": "reading", "image": "libSceIme.sprx", "at": "0x1000"}),
        );
    };
    assert!(
        published(&control),
        "control: the canary in names/ is published"
    );
}

// --- linked by libc (ps4-abi ABI-145) ---------------------------------------------------------------------

/// Every link into the libc report whose anchor the report lacks.
fn libc_anchor_faults(files: &BTreeMap<String, Vec<u8>>) -> Vec<String> {
    let report = text(files, reader::LIBC_REPORT);
    let mut out = Vec::new();
    for (path, page) in html(files) {
        for href in attrs(&page, "href") {
            let Some((file, anchor)) = href.split_once('#') else {
                continue;
            };
            if resolve(path, file) == reader::LIBC_REPORT
                && !report.contains(&format!("id=\"{anchor}\""))
            {
                out.push(format!("{path}: {href} has no entry"));
            }
        }
    }
    out
}

/// AC #3: a library's page lists its exports linked by libc in their own section, each linking to
/// its entry in the libc report, out of the counts of the naming queue. The control takes one entry
/// out of the report and the link to it is caught.
#[test]
fn every_export_linked_by_libc_links_to_its_libc_report_entry() {
    let (site, files) = committed();
    let page = site
        .libraries
        .iter()
        .find(|l| l.summary.library == "libkernel")
        .expect("libkernel is measured");
    let linked = page
        .groups
        .iter()
        .find(|g| g.group == atlas_generate::progress::Group::Linked.word())
        .expect("a linked-by-libc section");
    assert!(!linked.rows.is_empty(), "libkernel links libc's names");
    for r in &linked.rows {
        assert_eq!(
            Some(reader::libc_url("libkernel", &r.name)),
            r.url,
            "{}",
            r.name
        );
        assert!(
            r.next.starts_with("linked by libc: FreeBSD 11"),
            "{}",
            r.next
        );
    }
    let queued: usize = page
        .groups
        .iter()
        // Neither linked by libc nor, ps4-abi ABI-154, only a system image's.
        .filter(|g| {
            g.group != linked.group && g.group != atlas_generate::progress::Group::System.word()
        })
        .map(|g| g.rows.len())
        .sum();
    assert_eq!(queued, page.summary.entries);
    let html = text(files, &reader::library_url("libkernel"));
    assert!(
        html.contains("linked by libc"),
        "the section is on the page"
    );
    assert_eq!(Vec::<String>::new(), libc_anchor_faults(files));

    let mut planted = files.clone();
    let first = &linked.rows[0].name;
    let anchor = atlas_generate::libc_report::anchor("libkernel", first);
    let report =
        text(files, reader::LIBC_REPORT).replace(&format!("id=\"{anchor}\""), "id=\"taken-out\"");
    planted.insert(reader::LIBC_REPORT.into(), report.into_bytes());
    let found = libc_anchor_faults(&planted);
    assert!(
        found.iter().any(|f| f.contains(&format!("#{anchor} "))),
        "{found:#?}"
    );
}

// --- ATL-34: the evidence leaves the headers, nothing of it is lost --------------------------------

/// Each fact the header's comment above a declaration carried before ATL-34 (its versions' lines,
/// its first line and every sentence) that `listed` lacks.
fn lost(old: &[String], listed: &[String]) -> Vec<String> {
    old.iter()
        .filter(|fact| !listed.contains(fact))
        .cloned()
        .collect()
}

/// What the header carried above function `nid` of `library` before ATL-34, a fact each: its
/// versions' lines and its provenance comment's first line and sentences, from the generator's own
/// code over the reference, as `generate` reads it.
fn old_comment(library: &str, nid: &str) -> Vec<String> {
    let paths = repository();
    let roots =
        atlas_generate::roots::of_platform(&paths.measured, atlas_format::conventions::REFERENCE)
            .expect("roots");
    let m = atlas_generate::generate::measured_roots(
        &roots,
        Some(&paths.external),
        &[library.to_string()],
    )
    .expect("measured")
    .remove(0);
    let n = atlas_generate::generate::named(
        &paths.names,
        library,
        &m.measured,
        &m.older,
        Some(&paths.external),
    )
    .expect("named");
    let p = atlas_generate::generate::function_provenance_of(
        &m.measured,
        &n.names_doc,
        nid,
        &n.known,
        &n.shown,
        &m.shown,
    )
    .expect("the provenance");
    let mut out: Vec<String> = atlas_generate::roots::version_lines(&m.measured["functions"][nid])
        .iter()
        .map(|l| {
            l.trim_start_matches("/*")
                .trim_end_matches("*/")
                .trim()
                .to_string()
        })
        .collect();
    out.push(p.head.trim_start_matches("/*").trim().to_string());
    out.extend(p.sentences);
    out
}

/// AC #3: every fact the header's comment carried before ATL-34 is in the declaration's EVIDENCE on
/// the site (and so in the manual page's, which
/// `a_function_page_shows_the_evidence_its_manual_page_leaves_out` holds to the site's), for every
/// function with a page. The control: the evidence with one sentence taken away is caught.
#[test]
fn every_fact_the_old_comment_carried_is_in_the_evidence() {
    let (site, files) = committed();
    let mut facts = 0;
    for f in &site.functions {
        let old = old_comment(&f.library, &f.nid);
        assert_eq!(Vec::<String>::new(), lost(&old, &f.evidence), "{}", f.url);
        let page = text(files, &f.url);
        for fact in &old {
            assert!(
                page.contains(&format!("<li>{}</li>", site::esc(fact))),
                "{}: {fact:?}",
                f.url
            );
        }
        facts += old.len();
    }
    assert!(facts > 10 * site.functions.len(), "{facts}");
    // The control.
    let f = site
        .functions
        .iter()
        .find(|f| f.name == "sceKernelFstat")
        .expect("sceKernelFstat's page");
    let old = old_comment(&f.library, &f.nid);
    let mut less = f.evidence.clone();
    let gone = less
        .iter()
        .position(|s| s.starts_with("thin wrapper: YES"))
        .expect("its wrapper verdict");
    let taken = less.remove(gone);
    assert_eq!(vec![taken], lost(&old, &less));
}

/// Every `/* evidence: orbkit.dev/<path>#<id> */` of a text, as (path, id).
fn evidence_links(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| {
            let url = l.strip_prefix("/* evidence: ")?.strip_suffix(" */")?;
            let (path, id) = url
                .strip_prefix(&format!("{}/", reader::SITE))?
                .split_once('#')?;
            Some((path.to_string(), id.to_string()))
        })
        .collect()
}

/// The links of `links` the site's `files` do not resolve: no such page, or no such id on it.
fn dead(files: &BTreeMap<String, Vec<u8>>, links: &[(String, String)]) -> Vec<String> {
    links
        .iter()
        .filter(|(path, id)| {
            !files
                .get(path)
                .is_some_and(|b| String::from_utf8_lossy(b).contains(&format!("id=\"{id}\"")))
        })
        .map(|(path, id)| format!("{path}#{id}"))
        .collect()
}

/// AC #2: each declaration and each structure of every header links its evidence on the site, and
/// every link resolves to a page holding that id: a function's page's EVIDENCE, a structure's on its
/// type's page (ATL-35). The control: a link to a page the site does not have is caught.
#[test]
fn every_evidence_link_of_every_header_resolves_on_the_site() {
    let (_, files) = committed();
    let mut links = Vec::new();
    for (path, bytes) in files.iter().filter(|(p, _)| p.ends_with(".h")) {
        let text = String::from_utf8_lossy(bytes);
        let found = evidence_links(&text);
        // Each declaration ends with `);` (its C++ twin too), and each is under a link.
        let declared = text
            .lines()
            .filter(|l| l.ends_with(");") && !l.starts_with(' ') && !l.starts_with('_'))
            .count();
        assert!(
            found.len() * 2 >= declared && (declared == 0) == found.is_empty()
                || path.ends_with(".names.h"),
            "{path}: {} links, {declared} declarations",
            found.len()
        );
        links.extend(found);
    }
    assert!(links.len() > 100, "{}", links.len());
    assert!(
        links
            .iter()
            .any(|(p, id)| p.starts_with("types/") && id == "evidence"),
        "no structure's link"
    );
    assert_eq!(Vec::<String>::new(), dead(files, &links));
    let planted = vec![(
        "libkernel/sceKernelNoSuch.html".to_string(),
        "evidence".to_string(),
    )];
    assert_eq!(
        vec!["libkernel/sceKernelNoSuch.html#evidence"],
        dead(files, &planted)
    );
}

/// AC #4: on each library's page the functions are listed the most known first (ready, named and
/// typed, named, measured only, nothing), by name within each, each with its state; the side
/// list of its pages the same. The control: a ready flag planted on a function moves it up to the
/// ready ones.
#[test]
fn a_librarys_functions_are_listed_the_most_known_first() {
    let (site, files) = committed();
    let order = |rows: &[reader::RowView]| -> Vec<(atlas_generate::progress::Known, String)> {
        rows.iter().map(|r| (r.known, r.name.clone())).collect()
    };
    let mut kinds = std::collections::BTreeSet::new();
    for l in &site.libraries {
        let shown = order(&l.functions);
        let mut sorted = shown.clone();
        sorted.sort();
        assert_eq!(sorted, shown, "{}", l.summary.library);
        kinds.extend(shown.iter().map(|(k, _)| *k));
        let page = text(files, &reader::library_url(&l.summary.library));
        let mut at = 0;
        for r in &l.functions {
            let row = format!("<tr id=\"{}\">", site::esc(&r.key));
            let here = page[at..].find(&row).unwrap_or_else(|| panic!("{}", r.key)) + at;
            assert!(page[here..].starts_with(&row));
            let end = here + page[here..].find("</tr>").expect("its end");
            assert!(
                page[here..end].contains(&format!("{}</span>", r.known.word())),
                "{}: no state",
                r.key
            );
            at = end;
        }
        let pages: Vec<_> = l
            .pages
            .iter()
            .map(|p| {
                (
                    p.known.unwrap_or(atlas_generate::progress::Known::Nothing),
                    p.known.is_none(),
                    p.name.clone(),
                )
            })
            .collect();
        let mut sorted = pages.clone();
        sorted.sort();
        assert_eq!(sorted, pages, "{}: its pages", l.summary.library);
    }
    assert!(kinds.len() >= 3, "{kinds:?}");

    // The control, over libSceIme: a function named and not ready, marked ready.
    let ime = |s: &Site| {
        s.libraries
            .iter()
            .find(|l| l.summary.library == "libSceIme")
            .expect("libSceIme's page")
            .functions
            .clone()
    };
    let before = ime(site);
    let ready = before
        .iter()
        .filter(|r| r.known == atlas_generate::progress::Known::Ready)
        .count();
    let last = before
        .iter()
        .rposition(|r| {
            matches!(
                r.known,
                atlas_generate::progress::Known::Named | atlas_generate::progress::Known::Typed
            )
        })
        .expect("a named function not ready");
    assert!(last > ready, "{last} > {ready}");
    let name = before[last].name.clone();
    let (_s, paths) = scratch(
        "ready",
        &|doc| {
            entry(doc, &name)["ready"] = json!(true);
        },
        "",
    );
    let after = ime(&reader::site(&paths, support::pinned()).expect("a site"));
    let at = after.iter().position(|r| r.name == name).expect("listed");
    assert_eq!(atlas_generate::progress::Known::Ready, after[at].known);
    assert!(at <= ready, "{name} at {at}, {ready} ready before it");
}

/// AC #5: the index's LIBRARIES table keeps each library's name on one line, its state on the next,
/// and scrolls on a narrow screen. The control: the stylesheet without the rule leaves the name to
/// break anywhere, as `td.name` does.
#[test]
fn the_index_keeps_each_librarys_name_on_one_line() {
    let (site, files) = committed();
    let index = text(files, reader::INDEX);
    for l in &site.index.libraries {
        let row = format!(
            "<tr id=\"{}\"><td class=\"name library\">",
            site::esc(&l.library)
        );
        let at = index.find(&row).unwrap_or_else(|| panic!("{}", l.library));
        let cell = &index[at..at + index[at..].find("</td>").expect("its end")];
        assert!(cell.contains("<div class=\"faint\">"), "{cell}");
    }
    assert!(index.contains("<div class=\"table-wrap\"><table class=\"rows\">"));
    let rule = "table.rows td.name.library { white-space: nowrap; overflow-wrap: normal; }";
    assert!(site::STYLE_CSS.contains(rule));
    assert!(site::STYLE_CSS.contains(".table-wrap { overflow-x: auto;"));
    let without = site::STYLE_CSS.replace(rule, "");
    assert!(!without.contains("td.name.library { white-space: nowrap"));
    assert!(
        without.contains("table.rows td.name { color: var(--strong); overflow-wrap: anywhere; }")
    );
}

// --- the type pages (ATL-35) ----------------------------------------------------------------------

fn type_of<'s>(site: &'s Site, name: &str) -> &'s atlas_generate::type_pages::TypePage {
    site.types
        .iter()
        .find(|t| t.name == name)
        .unwrap_or_else(|| panic!("no page of {name}"))
}

/// ATL-35 AC #1-#3: sceKernelFstat's prototype links struct stat, whose page lays out its fields
/// in order with their offsets, sizes and types as the pinned clang lays FreeBSD 11's header out,
/// says so, and links each field's type that has a page; a names/ structure's page says it is
/// measured, with its asserts and evidence; every type has a page in the index. The control: a
/// prototype's type with no page is not linked.
#[test]
fn sce_kernel_fstat_links_struct_stat_with_its_fields() {
    let (site, files) = committed();
    let f = site
        .functions
        .iter()
        .find(|f| f.name == "sceKernelFstat")
        .expect("sceKernelFstat's page");
    let stat_link = atlas_generate::type_pages::TypeLink {
        name: "stat".into(),
        url: "types/stat.html".into(),
    };
    assert!(f.types.contains(&stat_link), "{:?}", f.types);
    let page = text(files, &f.url);
    assert!(
        page.contains("<a class=\"type\" href=\"../types/stat.html\">stat</a>"),
        "the SYNOPSIS links struct stat"
    );
    assert!(
        !page.contains("href=\"../types/sb.html\""),
        "a parameter's name is no type"
    );

    let stat = type_of(site, "stat");
    assert_eq!(
        ("struct stat", "structure", true, false),
        (
            stat.title.as_str(),
            stat.kind.as_str(),
            stat.described,
            stat.measured
        )
    );
    assert!(
        stat.source.starts_with("FreeBSD 11 sys/sys/stat.h:")
            && stat
                .source
                .ends_with(", laid out by the pinned clang; not measured on the console."),
        "{}",
        stat.source
    );
    let offsets: Vec<u64> = stat.fields.iter().map(|f| f.offset).collect();
    let mut sorted = offsets.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, offsets, "fields in the order of their offsets");
    let dev = &stat.fields[0];
    assert_eq!(("st_dev", 0, 4), (dev.name.as_str(), dev.offset, dev.size));
    let atim = stat
        .fields
        .iter()
        .find(|f| f.name == "st_atim")
        .expect("st_atim");
    assert_eq!("struct timespec", atim.ty);
    assert_eq!(
        Some("types/timespec.html"),
        atim.link.as_ref().map(|l| l.url.as_str())
    );
    assert!(stat
        .size
        .is_some_and(|s| s >= stat.fields.last().map_or(0, |f| f.offset + f.size)));
    assert!(stat.used_by.iter().any(|u| u.what == "sceKernelFstat"));
    let html = text(files, &stat.url);
    assert!(html.contains("<tr id=\"st_dev\">") && html.contains("not measured on the console"));
    assert!(type_of(site, "timespec").described);

    // A names/ structure: measured, asserted, with its evidence where its header links.
    let named = site
        .types
        .iter()
        .find(|t| t.measured)
        .expect("a names/ structure's page");
    assert!(
        named.source.starts_with("Measured: names/"),
        "{}",
        named.source
    );
    assert!(!named.asserts.is_empty() && !named.evidence.is_empty());
    assert!(text(files, &named.url).contains("id=\"evidence\""));

    // Every type in the index, and every type's page.
    let index = text(files, atlas_generate::type_pages::INDEX);
    for t in &site.types {
        assert!(files.contains_key(&t.url), "{}", t.url);
        assert!(index.contains(&format!("<tr id=\"{}\">", site::esc(&t.name))));
    }

    // The control: a function whose prototype names no type with a page links none.
    let plain = site
        .functions
        .iter()
        .find(|f| f.types.is_empty())
        .expect("a function of int and pointers to char alone");
    assert!(!text(files, &plain.url).contains("class=\"type\""));
}

/// ATL-35 AC #2: a type nothing describes gets a page that says so, and no layout and no size.
/// The control: a parameter typed with a FreeBSD structure, beside it, is laid out.
#[test]
fn a_type_nothing_describes_gets_no_layout() {
    use atlas_generate::type_pages::{pages, Use};
    let used = |ty: &str| {
        (
            ty.to_string(),
            Use {
                what: "scePlanted".into(),
                url: "libkernel/scePlanted.html".into(),
            },
        )
    };
    let planted = pages(
        &[],
        &[used("SceAtlasNothing *"), used("struct timeval *")],
        &BTreeMap::new(),
        support::pinned(),
    );
    let mut site = committed().0.clone();
    site.types = planted;
    let none = type_of(&site, "SceAtlasNothing");
    assert_eq!(
        (false, "not described", None, true),
        (
            none.described,
            none.kind.as_str(),
            none.size,
            none.fields.is_empty()
        )
    );
    assert!(
        none.source.starts_with("Nothing describes SceAtlasNothing"),
        "{}",
        none.source
    );
    assert!(none.used_by.iter().any(|u| u.what == "scePlanted"));
    let render = |url: &str| {
        String::from_utf8(
            site::page(&site, &mandoc(), url)
                .expect("its page")
                .expect("rendered"),
        )
        .expect("UTF-8")
    };
    let html = render(&none.url);
    assert!(html.contains("Nothing describes SceAtlasNothing"));
    assert!(!html.contains("id=\"fields\""), "no layout");

    let timeval = type_of(&site, "timeval");
    assert!(timeval.described && !timeval.fields.is_empty() && timeval.size.is_some());
    assert!(render(&timeval.url).contains("id=\"fields\""));
}
