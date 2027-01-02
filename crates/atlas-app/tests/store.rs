// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The session on the console's own images in the owner's store (carried from ps4-abi's
//! abi-session tests at f6c51e4: code.rs, layouts.rs, pseudocode.rs and speed.rs): the code follows
//! the current library, libkernel's unexported callee is named and labelled, an access leads to the
//! code at its instruction, scePthreadMutexDestroy's C marks its callee as a guess, and libkernel's
//! list, C and layouts are read under 50 ms. Over what the reference at its HEAD measured of the
//! store's images (its measured/, and external/ from the pinned inputs), with names/ and annotations/
//! of each test's own, written here (decision-22: nothing a person names in the reference moves a
//! test). Each check keeps its control.
//!
//! ⚠ Ignored by `cargo test`: they read the store. `cargo xtask store-tests` runs them, in release,
//! with `$ORBATLAS_STORE` set (read only); without it they fail, never skip.

mod support;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use atlas_app::code::{c_text, Code};
use atlas_app::launch::{self, Inputs};
use atlas_app::workbench::{grouped, Followed, Shown, Workbench};
use atlas_app::{NamesPath, Part, Session, Sourced};
use atlas_decomp::decomp::Decomp as Ghidra;
use atlas_decomp::listing::{Jump, SpanKind};
use atlas_shared::nid;
use serde_json::json;

const BOUND: Duration = Duration::from_millis(50);

/// The reference at its HEAD (decision-22), read only.
fn root() -> PathBuf {
    support::root().to_path_buf()
}

/// The owner's store, `$ORBATLAS_STORE`, which must hold the console's PS4 modules at
/// `ps4/firmware`: the module cache is the store (ATL-66.2).
fn modules() -> PathBuf {
    let store = std::env::var_os("ORBATLAS_STORE")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .expect("this test reads the store: set ORBATLAS_STORE (cargo xtask store-tests)");
    let modules = store.join("ps4/firmware");
    assert!(
        modules.is_dir(),
        "{}: no console modules in the store",
        modules.display()
    );
    store
}

fn ghidra() -> Ghidra {
    let g = support::settings().decomp;
    assert!(
        g.binary.is_file(),
        "no {}: run `cargo xtask bootstrap`",
        g.binary.display()
    );
    g
}

/// A scratch directory of its own with names/ in it, removed when dropped.
struct Scratch(atlas_testkit::temp::TempDir);

impl Scratch {
    fn new(_name: &str) -> Scratch {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        std::fs::create_dir_all(dir.join("names")).expect("mkdir");
        Scratch(dir)
    }

    /// `names/<lib>.yaml` of the test's own, nothing named (decision-22: what a store test holds the
    /// session to is the store's images and what it writes itself, never a names file of the
    /// reference's, which a person's naming changes).
    fn names(&self, lib: &str) -> PathBuf {
        self.own_names(lib, "")
    }

    /// `names/<lib>.yaml` of the test's own: `functions`, entries as a names file writes them (the
    /// lines after `functions:`), and nothing else.
    fn own_names(&self, lib: &str, functions: &str) -> PathBuf {
        self.own_names_with(lib, functions, "")
    }

    /// As [`Scratch::own_names`], with `rest` (a names file's sections after its functions) after them.
    fn own_names_with(&self, lib: &str, functions: &str, rest: &str) -> PathBuf {
        let to = self.0.join(format!("names/{lib}.yaml"));
        let body = if functions.is_empty() {
            String::new()
        } else {
            format!("\nfunctions:\n{functions}")
        };
        let body = format!("{body}{rest}");
        std::fs::write(
            &to,
            format!(
                "schema: \"{}\"\nlibrary: \"{lib}\"\n{body}",
                atlas_choices::names::SCHEMA
            ),
        )
        .expect("write");
        to
    }

    /// A project of the test's own in this directory: the reference's measured/, external/,
    /// hardware/ and sets/ (what was measured of the store's images, and what the pinned inputs
    /// give), by links, beside its own names/ ([`Scratch::names`]); annotations/ none.
    fn project(&self) -> PathBuf {
        for d in ["measured", "external", "hardware", "sets"] {
            if root().join(d).is_dir() && !self.0.join(d).exists() {
                std::os::unix::fs::symlink(root().join(d), self.0.join(d)).expect("a link");
            }
        }
        self.0.clone()
    }
}

/// sceKernelMunmap's names entry, WRITTEN FOR THE TESTS: named, its return a sourced choice, its
/// parameters left to the measurement.
const MUNMAP: &str = "- function: \"sceKernelMunmap\"\n  returns: \"int32_t\"\n  sources:\n  \
     - {\"for\": [\"returns\"], \"kind\": \"measurement\", \"fact\": \"a 32-bit return, written \
     for the tests\"}\n";

/// sceKernelRename's names entry, WRITTEN FOR THE TESTS: two sourced pointers, its arity settled at
/// two by a reading at the call that hands them on (0x162e4).
const RENAME: &str = "- function: \"sceKernelRename\"\n  returns: \"int32_t\"\n  params:\n  \
     - {\"name\": \"from\", \"type\": \"const char *\", \"sources\": [{\"for\": [\"name\", \
     \"type\"], \"kind\": \"reading\", \"image\": \"libkernel.sprx\", \"at\": \"0x162e4\"}]}\n  \
     - {\"name\": \"to\", \"type\": \"const char *\", \"sources\": [{\"for\": [\"name\", \
     \"type\"], \"kind\": \"reading\", \"image\": \"libkernel.sprx\", \"at\": \"0x162e4\"}]}\n  \
     arity: {\"value\": 2, \"sources\": [{\"for\": [\"arity\"], \"kind\": \"reading\", \"image\": \
     \"libkernel\", \"at\": \"0x162e4\"}]}\n  sources:\n  - {\"for\": [\"returns\"], \"kind\": \
     \"reading\", \"image\": \"libkernel.sprx\", \"at\": \"0x162e4\"}\n";

/// sceKernelGetProcessTime's names entry, WRITTEN FOR THE TESTS: `int64_t (void)`, its prototype
/// ours, the return from a reading.
const PROCESS_TIME: &str = "- function: \"sceKernelGetProcessTime\"\n  returns: \"int64_t\"\n  \
     params: []\n  sources:\n  - {\"for\": [\"returns\"], \"kind\": \"reading\", \"image\": \
     \"libkernel.sprx\", \"at\": \"0x14da5\"}\n";

/// libkernel's names entries and its set clockid_t, WRITTEN FOR THE TESTS: FreeBSD's CLOCK_* of
/// sys/sys/time.h, bound to the type clockid_t, as a person makes the set (ATL-15).
const CLOCKID: &str = "\nconstants:\n- set: \"clockid_t\"\n  kind: \"enum\"\n  from: {\"tree\": \
     \"11\", \"header\": \"sys/sys/time.h\", \"prefix\": \"CLOCK_\"}\n\nbindings:\n- {\"set\": \
     \"clockid_t\", \"type\": \"clockid_t\", \"sources\": [{\"for\": [\"binding\"], \"kind\": \
     \"reading\", \"image\": \"libkernel.sprx\", \"at\": \"0x14d50\"}]}\n";

/// libkernel's annotations/ of the test's own under `dir`, for the store's image (its sha256 as
/// measured/ records it): each section of `sections` as given.
fn own_annotations(dir: &std::path::Path, sections: serde_json::Value) {
    let measured: serde_json::Value =
        support::ime::read_doc(&root().join("measured/ps4/libkernel"));
    let image = &measured["image"];
    let mut doc = atlas_choices::annotations::empty(
        "libkernel",
        image["source_path"].as_str().expect("a path"),
        image["sha256"].as_str().expect("a sha256"),
    );
    for (k, v) in sections.as_object().expect("sections") {
        doc.insert(k.clone(), v.clone());
    }
    let to = dir.join("annotations/ps4/11.00/libkernel.yaml");
    std::fs::create_dir_all(to.parent().expect("a parent")).expect("mkdir");
    std::fs::write(&to, atlas_choices::annotations::write(&doc, "")).expect("write");
}

/// A reading of libkernel.sprx at `at`, the source of the annotations the tests write.
fn read_at(at: &str, parts: &[&str]) -> serde_json::Value {
    json!([{"for": parts, "kind": "reading", "image": "libkernel.sprx", "at": at}])
}

/// libkernel's annotations/ of the test's own: sceKernelGetProcessTime's local at -0x28 named `ts`
/// (its function at 0x14d50).
fn process_time_annotations(s: &Scratch) {
    own_annotations(
        &s.0,
        json!({"locals": [{"function": "0x14d50", "stack": "-0x28", "name": "ts",
                           "sources": read_at("0x14d50", &["name"])}]}),
    );
}

/// libkernel's annotations/ of the test's own: SysctlMibCache, a name, its length and its MIB of
/// ten int32_t over 56 bytes, typing the two globals fn_16ff0 fills (ATL-59.21).
fn sysctl_annotations(dir: &std::path::Path) {
    let field = |name: &str, offset: u64, size: u64, ty: &str, at: &str| {
        json!({"name": name, "offset": offset, "size": size, "type": ty,
               "sources": read_at(at, &["name", "type"])})
    };
    let global = |at: &str, name: &str| {
        json!({"at": at, "name": name, "type": "SysctlMibCache",
               "sources": read_at(at, &["name", "type"])})
    };
    own_annotations(
        dir,
        json!({
            "structures": [{"id":"str_c0c9c39023bb5ff258c1938d51c3826c56d9aff5dd76636065035f455ce5857b", "name": "SysctlMibCache", "size": 56,
                "fields": [field("name", 0, 8, "const char*", "0x17018"),
                           field("len", 8, 4, "uint32_t", "0x1708e"),
                           field("mib", 12, 40, "int32_t[10]", "0x17062")],
                "sources": read_at("0x58038", &["structure"])}],
            "globals": [global("0x58040", "g_mib_first"), global("0x58078", "g_mib_second")],
        }),
    );
}

/// What the code views show of export `nid` of the current library.
fn select(wb: &mut Workbench, nid: &str) -> Shown {
    let lib = wb.session.library().to_string();
    wb.shown(&lib, nid).expect("listed")
}

/// libkernel over a scratch copy of names/libkernel.yaml, the code over the image in the store.
fn kernel_session(s: &Scratch) -> Session {
    let path = NamesPath::new(s.names("libkernel")).expect("a names path");
    Session::open(path, &root().join("measured/ps4/libkernel"))
        .and_then(|s2| s2.with_annotations(&s.0.join("annotations")))
        .expect("opens")
        .with_tools(support::tools().clone())
}

// --- code.rs ------------------------------------------------------------------------------------

/// ps4-abi ABI-64 with ps4-abi ABI-46: the code follows the current library, opening each one's own image. It opens
/// on libSceIme, and after a switch to libkernel sceKernelMunmap lists from libkernel's image, its
/// code at 0x149e0 with the errno template. The control: libSceIme's listing has neither.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn the_code_follows_the_current_library() {
    let s = Scratch::new("code-libs");
    let ime = s.names("libSceIme");
    s.names("libkernel");
    let path = NamesPath::new(ime).expect("a names path");
    let session = Session::open(path, &root().join("measured/ps4/libSceIme"))
        .expect("opens")
        .with_tools(support::tools().clone());
    let code = Code::open(&modules(), session.measured());
    let mut wb = Workbench::new(session).with_code(code);
    let first = wb.marks().rows[0].nid.clone();
    let at = select(&mut wb, &first);
    let ime = format!(
        "{:?}",
        wb.code_lines(&at)
            .expect("libSceIme's image is in the store")
    );
    assert!(
        !ime.contains("149e0") && !ime.contains("errno template"),
        "{ime}"
    );
    wb.open_library("libkernel").expect("opens");
    let at = select(&mut wb, &nid("sceKernelMunmap"));
    let kernel = format!(
        "{:?}",
        wb.code_lines(&at)
            .expect("libkernel's image is in the store")
    );
    assert!(
        kernel.contains("149e0") && kernel.contains("errno template"),
        "{kernel}"
    );
}

/// ps4-abi ABI-76 on the console's own libkernel: a label for 0x30db0 replaces fn_30db0 in the code and in
/// its findings' flow lines. The control: before the label, both show fn_30db0 and the address.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn a_label_on_libkernels_0x30db0_shows_in_the_code_and_the_findings() {
    let s = Scratch::new("code-klabel");
    let session = kernel_session(&s);
    let code = Code::open(&modules(), session.measured());
    let mut wb = Workbench::new(session).with_code(code);
    let destroy = nid("scePthreadMutexDestroy");
    let at = select(&mut wb, &destroy);
    let seen = |wb: &Workbench| {
        let code: Vec<String> = wb
            .code_lines(&at)
            .expect("libkernel's image is in the store")
            .iter()
            .map(|l| l.text())
            .collect();
        let findings: Vec<String> = wb
            .findings(&destroy)
            .iter()
            .map(|f| f.text.clone())
            .collect();
        (code.join("\n"), findings.join("\n"))
    };
    let (code, findings) = seen(&wb);
    assert!(code.contains("fn_30db0"), "{code}");
    assert!(findings.contains("→ 0x30db0#"), "{findings}");
    assert_eq!(
        Ok(true),
        wb.session.set_label(0x30db0, "mutex_destroy_common")
    );
    wb.session
        .type_label_source(0x30db0, &wb.session.label_reading(0x30db0))
        .expect("sourced");
    let (code, findings) = seen(&wb);
    assert!(
        code.contains("mutex_destroy_common") && !code.contains("fn_30db0"),
        "{code}"
    );
    assert!(
        findings.contains("→ mutex_destroy_common#") && !findings.contains("0x30db0#"),
        "{findings}"
    );
    assert!(wb.session.faults().is_empty(), "{:?}", wb.session.faults());
}

/// ps4-abi ABI-74 on the console's own libkernel: scePthreadMutexDestroy calls 0x30db0, which it does not
/// export, and the call is labelled fn_30db0 with its callers. The control: sceKernelMunmap's code,
/// which calls no unexported function start, labels none.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn libkernel_names_the_unexported_callee_of_scepthreadmutexdestroy() {
    let s = Scratch::new("code-kernel");
    let session = kernel_session(&s);
    let code = Code::open(&modules(), session.measured());
    let mut wb = Workbench::new(session).with_code(code);
    let mut listed = |name: &str| {
        let at = select(&mut wb, &nid(name));
        wb.code_lines(&at)
            .expect("libkernel's image is in the store")
    };
    let destroy = listed("scePthreadMutexDestroy");
    assert!(
        destroy.iter().any(|l| l.of(SpanKind::Name) == ["fn_30db0"]
            && matches!(l.jump, Some(Jump::Function { address: 0x30db0, callers, .. }) if callers > 0)),
        "{:#?}",
        destroy.iter().map(|l| l.text()).collect::<Vec<_>>()
    );
    let munmap = listed("sceKernelMunmap");
    assert!(
        munmap
            .iter()
            .all(|l| !matches!(l.jump, Some(Jump::Function { .. }))),
        "{:#?}",
        munmap.iter().map(|l| l.text()).collect::<Vec<_>>()
    );
}

// --- layouts.rs ---------------------------------------------------------------------------------

/// SceImeParam: 96 bytes, three 32-byte clears and one 4-byte value store at 0.
const PARAM: &str = "libSceIme:WmYDzdC4EHI:arg0";

/// An access leads to its function's code at its instruction. The control: the findings' access
/// line leads to the same place, and the function's listing holds that instruction, not as its
/// first line.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn an_access_leads_to_the_code_at_its_instruction() {
    let s = Scratch::new("layouts-code");
    std::fs::copy(
        atlas_testkit::synthetic("libSceIme.names.yaml"),
        s.0.join("names/libSceIme.yaml"),
    )
    .expect("copy");
    let path = NamesPath::new(s.0.join("names/libSceIme.yaml")).expect("a names path");
    let session = Session::open(path, &root().join("measured/ps4/libSceIme"))
        .expect("opens")
        .with_tools(support::tools().clone());
    let code = Code::open(&modules(), session.measured());
    let mut wb = Workbench::new(session).with_code(code);
    assert!(
        wb.session.structures().iter().any(|r| r.key == PARAM),
        "{PARAM} is measured"
    );
    let m = wb.layout_model(PARAM).expect("a layout");
    assert_eq!("4-byte write at +0, 0x5a7", m.accesses[0].describe(&m));
    assert!(m.accesses[1]
        .describe(&m)
        .starts_with("32-byte write of zero at +0, 0x599, a clear"));
    // The findings' access lines lead where the accesses do.
    let item = wb
        .layout_findings(PARAM)
        .into_iter()
        .find(|i| i.access == Some(0))
        .expect("the access's line");
    let go = m.accesses[0].go(&wb.session, &m);
    assert_eq!(Some(&go), item.go.as_ref());
    let atlas_app::layouts::Go::Code { library, nid, at } = &go else {
        panic!("{go:?}")
    };
    assert_eq!(
        ("libSceIme", "WmYDzdC4EHI", 0x5a7),
        (library.as_str(), nid.as_str(), *at)
    );
    let shown = wb.shown(library, nid).expect("its code");
    let lines = wb.code_lines(&shown).expect("the listing");
    let line = lines
        .iter()
        .position(|l| l.address == Some(*at))
        .expect("the instruction is listed");
    assert_ne!(
        0, line,
        "the line is the instruction's, not the function's first"
    );
}

// --- pseudocode.rs ------------------------------------------------------------------------------

const HEAD: &str = "Ghidra's reading of your own image, computed here, never saved (decision-25)";

/// The C of `at` as text, with the calls of line `cursor`.
fn shown(wb: &Workbench, at: &Shown, cursor: usize) -> String {
    c_text(wb.c(at), Some(cursor)).join("\n")
}

/// The index of the first C line holding `text`.
fn c_line(wb: &Workbench, at: &Shown, text: &str) -> usize {
    let pseudo = wb
        .c(at)
        .expect("the C was read")
        .unwrap_or_else(|e| panic!("{e}"));
    pseudo
        .lines
        .iter()
        .position(|l| l.text().contains(text))
        .unwrap_or_else(|| panic!("no line holds {text}: {}", shown(wb, at, 0)))
}

/// libkernel over a scratch copy of names/libkernel.yaml, with the code over the image in the
/// store, the pinned trees' syscalls, ps4libdoc's names and the decompiler `g`.
fn libkernel(s: &Scratch, g: Ghidra) -> Workbench {
    libkernel_with(s, g, false)
}

/// As [`libkernel`], with the pinned FreeBSD headers where `headers` is set, as the application
/// opens it (launch.rs).
fn libkernel_with(s: &Scratch, g: Ghidra, headers: bool) -> Workbench {
    s.names("libkernel");
    libkernel_as_copied(s, g, headers)
}

/// As [`libkernel_with`], over the scratch copy of names/libkernel.yaml as it is.
fn libkernel_as_copied(s: &Scratch, g: Ghidra, headers: bool) -> Workbench {
    let path = NamesPath::new(s.0.join("names/libkernel.yaml")).expect("a names path");
    let mut session = Session::open(path, &root().join("measured/ps4/libkernel"))
        .expect("opens")
        .with_tools(support::tools().clone())
        .with_external(&root().join("external/ps4libdoc"))
        .expect("external/ps4libdoc reads")
        .with_annotations(&s.0.join("annotations"))
        .expect("annotations/");
    if headers {
        session = session.with_freebsd_headers(support::settings().trees, support::settings().bin);
    }
    let mut code = Code::open(&modules(), session.measured()).with_ghidra(g);
    for tree in support::settings().trees {
        code = code.with_syscalls(&tree.label(), tree.syscalls().expect("the tree's table"));
    }
    let known = atlas_external::known::known_names("", "", &root().join("external/ps4libdoc"))
        .expect("known names");
    code = code.with_names(known.into_iter().map(|(n, k)| (n, k.name)).collect());
    Workbench::new(session).with_code(code)
}

/// Go to the place a follow answered, as the front end goes to it (ps4-abi ABI-136.15).
fn go(wb: &mut Workbench, place: &Followed) -> Shown {
    let Followed::Place {
        library, function, ..
    } = place
    else {
        panic!("not a function: {place:?}")
    };
    wb.shown(library, function).expect("the place shows")
}

/// Criteria 1 and 2 on the console's own libkernel: scePthreadMutexDestroy's C, whose prototype is
/// ours from the measurement alone, calls fn_30db0, marked as Ghidra's guess; following it opens
/// fn_30db0's C and back returns. The controls: a names/ entry for scePthreadMutexDestroy turns its
/// prototype into ours, from names/, and a label for 0x30db0 replaces fn_30db0 in the C.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn libkernel_s_scepthreadmutexdestroy_has_its_callee_marked_as_a_guess() {
    let s = Scratch::new("pseudocode-libkernel");
    let mut wb = libkernel(&s, ghidra());
    let destroy = nid("scePthreadMutexDestroy");
    let at = select(&mut wb, &destroy);
    let start = Instant::now();
    wb.decompile(&at).expect("the C");
    eprintln!(
        "libkernel: facts, decomp started, the image loaded and scePthreadMutexDestroy read in {:?}",
        start.elapsed()
    );
    let drawn = shown(&wb, &at, 0);
    assert!(drawn.contains(HEAD), "{drawn}");
    assert!(
        drawn.contains("◐ scePthreadMutexDestroy: prototype ours, from measured/ (decision-14)"),
        "{drawn}"
    );
    // ps4-abi ABI-131: nothing prototypes fn_30db0, so decomp recovered its parameter itself, and the C
    // says that is Ghidra's guess.
    assert!(drawn.contains("fn_30db0○(param_1)"), "{drawn}");
    assert!(
        drawn.contains("/* Ghidra's guess: decomp recovered the parameters of fn_30db0"),
        "{drawn}"
    );
    let call = c_line(&wb, &at, "fn_30db0(");
    let at_call = shown(&wb, &at, call);
    assert!(
        at_call.contains("▶ calls: ○ fn_30db0 Ghidra's guess ("),
        "{at_call}"
    );

    let k = wb.decompile(&at).expect("the C").lines[call]
        .calls
        .iter()
        .position(|c| c.name == "fn_30db0")
        .expect("the call");
    let place = wb.follow_c(&at, call, k).expect("follows");
    let entered_at = go(&mut wb, &place);
    assert!(
        matches!(entered_at, Shown::Unexported { start: 0x30db0, .. }),
        "{entered_at:?}"
    );
    wb.decompile(&entered_at).expect("the C");
    let entered = shown(&wb, &entered_at, 0);
    assert!(
        entered.contains("○ fn_30db0: prototype Ghidra's guess ("),
        "{entered}"
    );
    let back = wb.shown("libkernel", &destroy).expect("the place before");
    assert_eq!(at, back);

    // The controls: a names/ entry, and a label, each change the C.
    let session = &mut wb.session;
    session
        .name_function(&destroy, "scePthreadMutexDestroy")
        .expect("named");
    session.set_returns(&destroy, "int32_t").expect("returns");
    session.add_param(&destroy).expect("a parameter");
    session
        .set_param(&destroy, 0, Part::Name, "mutex")
        .expect("named");
    session
        .set_param(&destroy, 0, Part::Type, "void *")
        .expect("typed");
    let reading = |parts: &[&str]| {
        json!({"for": parts, "kind": "reading", "image": "libkernel.sprx", "at": "0x0",
               "note": "a source written for a test"})
    };
    session
        .set_source(&destroy, Sourced::Function, reading(&["returns"]))
        .expect("sourced");
    session
        .set_source(&destroy, Sourced::Param(0), reading(&["name", "type"]))
        .expect("sourced");
    assert_eq!(Ok(true), session.set_label(0x30db0, "mutex_destroy_common"));
    let reading = session.label_reading(0x30db0);
    session
        .type_label_source(0x30db0, &reading)
        .expect("sourced");
    // The edits make the C read before stale: it is not handed out until read again.
    assert!(wb.c(&at).is_none());
    wb.decompile(&at).expect("the C");
    let named = shown(&wb, &at, 0);
    assert!(
        named.contains("● scePthreadMutexDestroy: prototype ours, from names/"),
        "{named}"
    );
    assert!(named.contains("(void *mutex)"), "{named}");
    // Its prototype Ghidra's guess, its name the person's (ps4-abi decision-38).
    assert!(named.contains("mutex_destroy_common○✎(mutex)"), "{named}");
    assert!(!named.contains("fn_30db0"), "{named}");
}

// --- speed.rs -----------------------------------------------------------------------------------

/// libkernel opened with every input (launch::open): ps4libdoc's names, every pinned FreeBSD
/// tree's pages, syscalls and headers, FreeBSD's descriptions, the code over the image in the store
/// and Ghidra's decompiler. Its names file is the test's own, naming sceKernelMunmap ([`MUNMAP`]).
fn open(s: &Scratch) -> Workbench {
    let names = s.own_names("libkernel", MUNMAP);
    let inputs = Inputs::new(root(), modules(), support::settings());
    launch::open(&names, &root().join("measured/ps4/libkernel"), &inputs)
        .expect("opens with every input")
}

/// What a view of function `nid` reads: the list, grouped, the declaration, the findings, the
/// parameters and the code. Timed, with the code's text.
fn view(wb: &Workbench, nid: &str) -> (Duration, String) {
    let start = Instant::now();
    let marks = wb.marks();
    let entries = grouped(0..marks.rows.len(), |i| {
        (marks.rows[i].group, marks.rows[i].permille)
    });
    let declaration = wb.session.declaration(nid).map(|d| d.marked());
    let findings = wb.findings(nid);
    let params = wb.parameters(nid);
    let code = wb.code_lines(&Shown::Export(nid.to_string()));
    let took = start.elapsed();
    let text = format!(
        "{} rows · {declaration:?} · {} findings · {} params · {:?}",
        entries.len(),
        findings.len(),
        params.1.len(),
        code.map(|l| l.iter().map(|l| l.text()).collect::<Vec<_>>())
    );
    (took, text)
}

/// ps4-abi ABI-67: every view after the first is read under the bound, and none builds the marks again.
/// The control: the views timed read the whole — the list, the declaration, the code at 0x149e0 —
/// so the bound is met by the real work; and an edit builds the marks once more, so the cache is
/// not simply never rebuilt.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn libkernel_is_read_under_50_ms_and_the_marks_are_built_once_per_change() {
    let s = Scratch::new("speed");
    let mut wb = open(&s);
    let munmap = nid("sceKernelMunmap");
    let (cold, _) = view(&wb, &munmap);
    let built = wb.marks_built.get();
    let mut reads = Vec::new();
    let mut shown = String::new();
    for _ in 0..5 {
        let (took, text) = view(&wb, &munmap);
        reads.push(took);
        shown = text;
    }
    let worst = reads.iter().max().copied().unwrap_or_default();
    eprintln!("libkernel: first view {cold:?}, then {reads:?}");
    assert_eq!(built, wb.marks_built.get(), "a view built the marks again");
    assert!(
        worst < BOUND,
        "a view took {worst:?}, over {BOUND:?}: {reads:?}"
    );
    assert!(shown.contains("sceKernelMunmap("), "{shown}");
    assert!(shown.contains("149e0"), "{shown}");

    // An edit is a new revision: the marks are built once more, and then not again.
    let unnamed = wb
        .marks()
        .rows
        .iter()
        .find(|r| r.name.is_none() && r.known.is_some())
        .map(|r| (r.nid.clone(), r.known.clone().unwrap_or_default()))
        .expect("a function ps4libdoc names and names/ does not");
    wb.session
        .name_function(&unnamed.0, &unnamed.1)
        .expect("named");
    let (edited, _) = view(&wb, &munmap);
    view(&wb, &munmap);
    eprintln!("after an edit: {edited:?} (marks built again)");
    assert_eq!(built + 1, wb.marks_built.get());

    // ps4-abi ABI-70: with a second library open, libkernel's marks are read from their cache: still
    // under the bound.
    s.names("libSceIme");
    wb.open_library("libSceIme").expect("opens");
    wb.open_library("libkernel").expect("opens again");
    let built = wb.marks_built.get();
    let mut reads = Vec::new();
    for _ in 0..5 {
        let start = Instant::now();
        view(&wb, &munmap);
        reads.push(start.elapsed());
    }
    let worst = reads.iter().max().copied().unwrap_or_default();
    eprintln!("libkernel with libSceIme open: {reads:?}");
    assert_eq!(built, wb.marks_built.get(), "a view built the marks again");
    assert!(
        worst < BOUND,
        "a view took {worst:?}, over {BOUND:?}: {reads:?}"
    );
    assert_eq!(
        vec!["libSceIme".to_string(), "libkernel".to_string()],
        wb.session.libraries(),
        "both are open"
    );
}

/// ps4-abi ABI-82, criterion 3: scePthreadMutexDestroy's C, once read, is read again under the bound, and
/// no read asks decomp for anything. The control: the reads timed hold the C with fn_30db0 marked
/// as Ghidra's guess; and another function asks decomp once more, so the cache is not simply never
/// filled.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn libkernel_s_c_once_read_is_read_under_50_ms_and_decompiled_once() {
    let s = Scratch::new("speed-c");
    let mut wb = open(&s);
    let destroy = nid("scePthreadMutexDestroy");
    let at = select(&mut wb, &destroy);
    let asked = |wb: &Workbench| wb.code.as_ref().map_or(0, |c| c.decompiled_count());
    assert_eq!(0, asked(&wb));
    let start = Instant::now();
    wb.decompile(&at).expect("the C");
    let first = start.elapsed();
    assert_eq!(1, asked(&wb));
    let mut reads = Vec::new();
    let mut shown = String::new();
    for _ in 0..5 {
        let start = Instant::now();
        let c = c_text(wb.c(&at), Some(0));
        reads.push(start.elapsed());
        shown = c.join("\n");
    }
    let worst = reads.iter().max().copied().unwrap_or_default();
    eprintln!("libkernel's C: first opened and read in {first:?}, then reads {reads:?}");
    assert_eq!(1, asked(&wb), "a read asked decomp");
    assert!(
        worst < BOUND,
        "a read took {worst:?}, over {BOUND:?}: {reads:?}"
    );
    assert!(
        shown.contains("Ghidra's reading of your own image"),
        "{shown}"
    );
    assert!(shown.contains("fn_30db0○(param_1)"), "{shown}");

    // The control: another function is read once, when it is asked for.
    let rows = wb.marks().rows.clone();
    let i = rows.iter().position(|r| r.nid == destroy).expect("listed");
    let next = rows[(i + 1) % rows.len()].nid.clone();
    let other = select(&mut wb, &next);
    assert!(wb.c(&other).is_none());
    wb.decompile(&other).expect("the C");
    assert_eq!(2, asked(&wb));
    let _ = wb.c(&other);
    assert_eq!(2, asked(&wb));
}

/// ps4-abi ABI-68: the layouts of libkernel's 500-odd, read under the same bound once the list is built,
/// FreeBSD's proposal with them. The control: the reads timed hold the list's count, the grid and
/// the proposal under it; and an edit builds the list once more, so its cache is not simply never
/// rebuilt.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn the_layouts_are_read_under_50_ms_and_the_list_built_once_per_change() {
    let s = Scratch::new("speed-structures");
    let mut wb = open(&s);
    let rmtp = "libkernel:QvsZxomvUHs:arg1";
    assert!(
        wb.session.structures().iter().any(|r| r.key == rmtp),
        "measured"
    );
    let read = |wb: &Workbench| {
        let start = Instant::now();
        let layouts = wb.layouts();
        let rows = grouped(0..layouts.rows.len(), |i| {
            (layouts.rows[i].group, layouts.rows[i].permille)
        });
        let m = wb.layout_model(rmtp).expect("a layout");
        let grid = atlas_app::layouts::grid_text(&m, &wb.layout_grid(rmtp));
        let findings = wb.layout_findings(rmtp);
        (start.elapsed(), rows.len(), grid, findings.len())
    };
    let (cold, ..) = read(&wb);
    let built = wb.layouts_built.get();
    let mut reads = Vec::new();
    let mut last = None;
    for _ in 0..5 {
        let (took, rows, grid, findings) = read(&wb);
        reads.push(took);
        last = Some((rows, grid, findings));
    }
    let worst = reads.iter().max().copied().unwrap_or_default();
    eprintln!("libkernel's layouts: first read {cold:?}, then {reads:?}");
    assert_eq!(built, wb.layouts_built.get(), "a read built the list again");
    assert!(
        worst < BOUND,
        "a read took {worst:?}, over {BOUND:?}: {reads:?}"
    );
    let (rows, grid, findings) = last.expect("read");
    let total = wb.layouts().rows.len();
    assert!(total > 500, "{total}");
    assert_eq!(total, rows);
    assert!(grid.iter().any(|l| l.starts_with("+0000 ")), "{grid:?}");
    assert!(grid.iter().any(|l| l.contains("┊tv_sec")), "{grid:?}");
    assert!(findings > 0);

    wb.session
        .name_structure(rmtp, "SceKernelTimespec")
        .expect("named");
    read(&wb);
    read(&wb);
    assert_eq!(built + 1, wb.layouts_built.get());
}

/// ATL-55.6: libkernel's queue says what is left of each function by its steps' own path: for every
/// function listed, `left` is its steps not done, as `steps` answers them. Its cost is printed: the
/// list asked once its rows are built, and after an edit, which builds them again, against the
/// steps of one function (the ATL-38 window asks both). The control: a function with steps open
/// is listed, so the property is not held over empty lists.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn libkernel_s_queue_says_what_is_left_by_the_steps() {
    use atlas_api::Atlas;
    let own = Scratch::new("libkernel_s_queue_says_what_is_left_by_the_steps");
    let inputs = Inputs::new(own.project(), modules(), support::settings());
    let mut app = atlas_app::api::App::open(inputs, None, "libkernel", "reference")
        .unwrap_or_else(|e| panic!("{e}"));
    let q = atlas_api::ListQuery::of("libkernel");
    let list_of = |app: &atlas_app::api::App| {
        let start = Instant::now();
        let l = app
            .function_list(app.revision(), &q)
            .expect("libkernel's list");
        (start.elapsed(), l)
    };
    let (cold, _) = list_of(&app);
    let (warm, list) = list_of(&app);
    let rows: Vec<atlas_api::ListRow> = list.groups.into_iter().flat_map(|g| g.rows).collect();
    assert!(rows.len() > 1000, "{} rows", rows.len());
    assert!(
        rows.iter().any(|r| !r.left.is_empty()),
        "nothing is left of any"
    );
    let mut checked = 0;
    for r in rows.iter().step_by(rows.len() / 60) {
        let steps = app.steps(app.revision(), &r.function).expect("its steps");
        let open: Vec<(String, Option<usize>, atlas_api::StepState)> = steps
            .steps
            .iter()
            .filter(|s| s.state != atlas_api::StepState::Done)
            .map(|s| (s.kind.clone(), s.position, s.state))
            .collect();
        let left: Vec<(String, Option<usize>, atlas_api::StepState)> = r
            .left
            .iter()
            .map(|l| (l.kind.clone(), l.position, l.state))
            .collect();
        assert_eq!(open, left, "{}", r.name);
        checked += 1;
    }
    let unnamed = rows
        .iter()
        .find(|r| !r.named && r.name != r.function.function)
        .expect("a function to name")
        .clone();
    let against = app.revision();
    app.command(atlas_api::Command {
        against,
        edit: atlas_api::Edit::FunctionName {
            function: unnamed.function.clone(),
            name: unnamed.name.clone(),
        },
    })
    .unwrap_or_else(|r| panic!("{r}"));
    let start = Instant::now();
    app.steps(app.revision(), &unnamed.function)
        .expect("its steps");
    let steps = start.elapsed();
    let (edited, _) = list_of(&app);
    eprintln!(
        "libkernel's queue ({} rows, {checked} checked against their steps): first {cold:?}, \
         again {warm:?}, after an edit {edited:?}; one function's steps after it {steps:?}",
        rows.len()
    );
}

/// The helper every test here reads the store through fails, never skips, without the store.
#[test]
fn control_without_the_store_a_store_test_fails() {
    let unset = std::env::var_os("ORBATLAS_STORE").is_none();
    if unset {
        let r = std::panic::catch_unwind(modules);
        assert!(r.is_err(), "modules() passed with no ORBATLAS_STORE");
    } else {
        assert!(modules().is_dir());
    }
}

// --- summary.rs (ATL-31) ----------------------------------------------------------------------

/// The longest the reference's progress may take to be computed, on its own thread.
const PROGRESS_BOUND: Duration = Duration::from_secs(15);

/// The longest the progress query may take to answer, computing or not: it never computes.
const PROGRESS_ASKED: Duration = Duration::from_millis(100);

/// How much longer libkernel's function list may take after an edit with the progress computing
/// beside it than after one without: the list rebuilds the session's own marks either way, and
/// the two share the CPU only. Alone it is about 1.1 times; `cargo xtask store-tests` runs this
/// binary's tests at once, and on a loaded machine that made it 2.6 times.
const LIST_SLOWER_BY: f64 = 4.0;

/// The progress at the revision now, once nothing is computing, and how long that took.
fn settled(app: &atlas_app::api::App) -> (Duration, atlas_api::ProjectProgress) {
    use atlas_api::Atlas;
    let start = Instant::now();
    for _ in 0..10 {
        let p = app.progress(app.revision()).expect("the progress");
        if p.computing.is_empty() {
            return (start.elapsed(), p);
        }
        app.settle_progress();
    }
    panic!("the progress is still computing");
}

/// ATL-31: the reference holds no include/ (orbdata's outputs are orbabi's), and its progress is
/// computed from the session on a thread of its own: the query answers at once, and once computed
/// every library the newest root measures shows with no note, under the bound; asked again, no
/// library is computed again. After an edit of libkernel the progress answers at once and the
/// function list asked after it takes about what it takes with no progress asked (the control,
/// an edit before it), and libkernel alone is computed again. The controls: the libraries shown
/// have rows (the bound is met by the real work), the first answer says every library is
/// computing, and the edit's says libkernel is.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn the_references_progress_is_computed_from_the_session_without_include() {
    use atlas_api::Atlas;
    assert!(
        !root().join("include").exists(),
        "the reference holds include/: this test no longer shows what it should"
    );
    let store = Some(modules());
    let inputs = Inputs::new(root(), modules(), support::settings());
    let mut app = atlas_app::api::App::open(inputs, store, "libkernel", "reference")
        .unwrap_or_else(|e| panic!("{e}"));
    let start = Instant::now();
    let project = app.project(app.revision()).expect("the project");
    let asked = app.progress(app.revision()).expect("the progress");
    let answered = start.elapsed();
    let (computed_in, p) = settled(&app);
    let computed = app.progress_computed();
    eprintln!(
        "the reference's project and progress asked: {answered:?}; computed in {:?}, {} libraries",
        answered + computed_in,
        computed.len()
    );
    assert!(project.notes.is_empty(), "{:?}", project.notes);
    assert!(answered < PROGRESS_ASKED, "{answered:?}");
    assert!(asked.computing.len() > 10, "{asked:?}");
    assert!(p.notes.is_empty(), "{:?}", p.notes);
    let measured = atlas_format::layout::libraries(&root().join("measured/ps4"));
    assert!(measured.len() > 10, "{measured:?}");
    for library in &measured {
        assert!(
            p.libraries.iter().any(|l| &l.library == library),
            "{library}: no progress shown"
        );
    }
    let rows: u32 = p.libraries.iter().map(|l| l.entries).sum();
    assert!(rows > 1000, "{rows} rows shown");
    assert!(
        answered + computed_in < PROGRESS_BOUND,
        "the progress took {computed_in:?}, over {PROGRESS_BOUND:?}"
    );
    let again = Instant::now();
    assert_eq!(Ok(&p), app.progress(app.revision()).as_ref());
    eprintln!("asked again: {:?}", again.elapsed());
    assert_eq!(computed, app.progress_computed(), "computed again");

    // Edits of libkernel, not saved, each naming a function ps4libdoc names and names/ does not.
    let unnamed: Vec<_> = app
        .function_list(app.revision(), &atlas_api::ListQuery::of("libkernel"))
        .expect("libkernel's list")
        .groups
        .into_iter()
        .flat_map(|g| g.rows)
        .filter(|r| !r.named && r.name != r.function.function)
        .take(2)
        .collect();
    assert_eq!(2, unnamed.len(), "two functions to name");
    let name = |app: &mut atlas_app::api::App, row: &atlas_api::ListRow| {
        let against = app.revision();
        app.command(atlas_api::Command {
            against,
            edit: atlas_api::Edit::FunctionName {
                function: row.function.clone(),
                name: row.name.clone(),
            },
        })
        .unwrap_or_else(|r| panic!("{r}"));
    };
    let list_of = |app: &atlas_app::api::App| {
        let start = Instant::now();
        app.function_list(app.revision(), &atlas_api::ListQuery::of("libkernel"))
            .expect("libkernel's list, edited");
        start.elapsed()
    };
    // The control: the list after an edit, with no progress asked.
    name(&mut app, &unnamed[0]);
    let alone = list_of(&app);
    let (_, _) = settled(&app);
    let computed = app.progress_computed();
    // The progress asked first: it answers at once, libkernel computing; the function list asked
    // after it takes about what it took alone; libkernel alone is computed again.
    name(&mut app, &unnamed[1]);
    let start = Instant::now();
    let asked = app.progress(app.revision()).expect("the progress, edited");
    let progress_asked = start.elapsed();
    let list = list_of(&app);
    let (recomputed, _) = settled(&app);
    eprintln!(
        "after an edit of libkernel: progress answered {progress_asked:?}, the function list \
         {list:?} ({alone:?} with no progress asked), libkernel computed in {:?}",
        progress_asked + list + recomputed
    );
    assert_eq!(vec!["libkernel".to_string()], asked.computing);
    assert!(progress_asked < PROGRESS_ASKED, "{progress_asked:?}");
    assert!(
        list.as_secs_f64() < alone.as_secs_f64() * LIST_SLOWER_BY + 0.05,
        "the list took {list:?} with the progress computing, {alone:?} without"
    );
    assert_eq!(
        vec!["libkernel".to_string()],
        app.progress_computed()[computed.len()..].to_vec()
    );
}

// --- ghidra_facts.rs ------------------------------------------------------------------------------

/// decomp over `xml`: `commands` after the load, then each of `functions` decompiled and printed;
/// its output by function, every command accepted.
fn decomp_run(
    g: &Ghidra,
    dir: &std::path::Path,
    xml: &str,
    commands: &[String],
    functions: &[&str],
) -> std::collections::BTreeMap<String, String> {
    use std::io::Write;
    let path = dir.join("image.xml");
    // ATL-90: as the driver loads it, the types the commands give in its saved state.
    std::fs::write(&path, atlas_decomp::decomp::savefile(xml, commands)).expect("the XML");
    let mut script = atlas_decomp::decomp::load_commands(&path.display().to_string()).join("\n");
    script.push_str("\noption readonly on\n");
    for c in commands {
        script.push_str(c);
        script.push('\n');
    }
    for f in functions {
        script.push_str(&format!("lo fu {f}\ndecompile\nprint C\n"));
    }
    script.push_str("quit\n");
    let mut child = std::process::Command::new(&g.binary)
        .env("SLEIGHHOME", &g.sleighhome)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("decomp runs");
    // Written from a thread: decomp answers every command, and a full pipe would stop both sides.
    let mut stdin = child.stdin.take().expect("stdin");
    let writer = std::thread::spawn(move || stdin.write_all(script.as_bytes()));
    let out = child.wait_with_output().expect("decomp exits");
    writer.join().expect("the writer").expect("the script");
    assert!(out.status.success(), "decomp: {out:?}");
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(text.contains("successfully loaded"), "{text}");
    let refusals = [
        "Command parsing error",
        "Execution error",
        "ERROR:",
        "Parse ERROR",
        "Function ERROR",
        "Low-level ERROR",
        "Decoding ERROR",
        "Error in C syntax",
        "Error compiling pcode",
        "Unable to proceed",
        "Skipping ",
    ];
    let no: Vec<&str> = text
        .lines()
        .filter(|l| refusals.iter().any(|r| l.starts_with(r)) || l.contains("overlaps"))
        .collect();
    assert!(no.is_empty(), "decomp refused: {no:?}\n{text}");
    let mut c = std::collections::BTreeMap::new();
    for part in text.split("[decomp]> lo fu ").skip(1) {
        let name = part.lines().next().unwrap_or("").trim().to_string();
        let Some(printed) = part.split("[decomp]> print C").nth(1) else {
            continue;
        };
        let printed = printed.split("[decomp]>").next().unwrap_or("").trim();
        if functions.contains(&name.as_str()) {
            c.insert(name, printed.to_string());
        }
    }
    assert_eq!(functions.len(), c.len(), "{text}");
    c
}

/// The part of ps4-abi's `libkernel_facts_are_all_accepted_and_each_changes_the_output` that is the
/// generator's (atlas-decomp's port holds the rest): over atlas-app's [`Generated`], the console's
/// libkernel's sceKernelAvailableFlexibleMemorySize, which names/ does not declare, is declared from
/// the measurement alone (ps4-abi decision-14), and decomp prints it so. The control: with no measurement
/// or names sent it is Ghidra's guess, and the C says so.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn libkernels_flexible_memory_size_is_declared_from_the_measurement_alone() {
    use atlas_decomp::ghidra_facts::{facts, From, Library, Prototype};
    let raw = std::fs::read(modules().join("ps4/firmware/11.00/system/common/lib/libkernel.sprx"))
        .expect("libkernel of 11.00 in the store");
    // As the generator reads it: the image's measurement with the corpora's ceilings beside it.
    let measured =
        atlas_generate::generate::measured_for(&root().join("measured/ps4"), "libkernel")
            .unwrap_or_else(|e| panic!("{}", e.0));
    let names = atlas_choices::names::read(
        &std::fs::read_to_string(root().join("names/libkernel.yaml")).expect("names"),
    )
    .expect("names/libkernel.yaml reads");
    let known = atlas_external::known::known_names(
        "libkernel",
        measured["image"]["source_path"].as_str().unwrap_or(""),
        &root().join("external/ps4libdoc"),
    )
    .expect("known names")
    .into_iter()
    .map(|(n, k)| (n, k.name))
    .collect();
    let settings = support::settings();
    let tables: Vec<_> = settings
        .trees
        .iter()
        .map(|t| (t.label(), t.syscalls().expect("the tree's table")))
        .collect();
    let naming = atlas_decomp::listing::Naming {
        image: atlas_image::image::Naming {
            names: known,
            ..Default::default()
        },
        syscalls: &tables,
        ..Default::default()
    };
    let image = atlas_image::image::Image::read(raw).expect("libkernel");
    let written = atlas_image::ghidra_image::binary_image(&image, &naming);
    let pinned = settings.pinned();
    let families = pinned.families();
    let generated = atlas_app::generator::Generated;
    let lib = [Library {
        measured: &measured,
        names: &names,
    }];
    let f = facts(&image, &naming, &lib, &written, &generated, &families);
    let address_of = |f: &atlas_decomp::ghidra_facts::Facts, name: &str| {
        f.functions
            .iter()
            .find(|(_, v)| v.name == name)
            .map(|(a, _)| *a)
            .unwrap_or_else(|| panic!("{name} is no function of the XML"))
    };
    let flexible = "sceKernelAvailableFlexibleMemorySize";
    assert!(
        !names["functions"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|e| e["function"] == flexible),
        "names/ declares {flexible}: the test needs one it does not"
    );
    match &f.functions[&address_of(&f, flexible)].prototype {
        Prototype::Ours {
            from: From::Measured,
            line,
            ..
        } => assert_eq!(
            format!("parse line extern int32_t {flexible}(void *);"),
            *line
        ),
        other => panic!("{other:?}"),
    }
    let s = Scratch::new("flexible");
    let g = ghidra();
    let c = decomp_run(&g, &s.0, &written.xml, &f.commands, &[flexible]);
    assert!(
        c[flexible].contains(&format!("int32_t {flexible}(void *param_1)")),
        "{}",
        c[flexible]
    );
    assert!(c[flexible].contains("prototype: ours, from measured/ (decision-14)"));

    // The control: no measurement or names, and it is Ghidra's guess.
    let bare = facts(&image, &naming, &[], &written, &generated, &families);
    assert!(bare.functions[&address_of(&bare, flexible)].is_guess());
    let c2 = decomp_run(&g, &s.0, &written.xml, &bare.commands, &[flexible]);
    assert_ne!(c[flexible], c2[flexible]);
    assert!(
        c2[flexible].contains("prototype: Ghidra's guess"),
        "{}",
        c2[flexible]
    );
}

/// ATL-16 on the console's own libkernel: sceKernelGetProcessTime's canary reads libkernel's
/// exported object __stack_chk_guard (NID f7uOxY9mM1U), named by ps4libdoc and marked a global of
/// its address, where it read `iRam0000000000061410` before. The control: a person's name for the
/// NID in names/ wins over ps4libdoc's.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn libkernels_canary_reads_stack_chk_guard() {
    let s = Scratch::new("canary");
    let mut wb = libkernel(&s, ghidra());
    let at = select(&mut wb, &nid("sceKernelGetProcessTime"));
    let guard = |wb: &Workbench, name: &str| {
        let c = wb.decompile(&at).expect("the C");
        c.lines
            .iter()
            .flat_map(|l| &l.tokens)
            .find(|t| t.text == name)
            .map(|t| (t.global, t.said.as_ref().map(|s| s.words())))
    };
    let (global, said) = guard(&wb, "__stack_chk_guard")
        .unwrap_or_else(|| panic!("no __stack_chk_guard in {}", shown(&wb, &at, 0)));
    assert_eq!(Some(0x61410), global);
    assert!(said.is_some_and(|w| w.contains("ps4libdoc")));
    assert!(guard(&wb, "iRam0000000000061410").is_none());

    // The control: a person's name in names/ wins.
    let mut pick = serde_json::Map::new();
    pick.insert("kind".into(), "reading".into());
    pick.insert("image".into(), "libkernel.sprx".into());
    pick.insert("at".into(), "0x61410".into());
    wb.name_object(&at, ("f7uOxY9mM1U", None), "atlas_guard", None, None, &pick)
        .expect("named");
    let (global, said) = guard(&wb, "atlas_guard").expect("the person's name");
    assert_eq!(Some(0x61410), global);
    assert!(said.is_some_and(|w| w.contains("by a person")));
    assert!(guard(&wb, "__stack_chk_guard").is_none());
}

// --- ATL-22 -------------------------------------------------------------------------------------

/// ATL-22: sceKernelGetProcessTime, which names/ does not name and ps4libdoc does, has its name
/// step's proposal: ps4libdoc's name hashing to its NID, from libkernel's module table with the
/// firmware listing it; taken, the step is done. The control: sceKernelMunmap, named already, has
/// none. Over a names file of the test's own, naming sceKernelMunmap alone ([`MUNMAP`]).
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn sce_kernel_get_process_time_s_name_is_proposed_from_ps4libdoc() {
    let s = Scratch::new("take");
    let path = s.own_names("libkernel", MUNMAP);
    let inputs = Inputs::new(root(), modules(), support::settings());
    let mut wb = launch::open(&path, &root().join("measured/ps4/libkernel"), &inputs)
        .expect("opens with every input");
    let steps_of = |wb: &Workbench, n: &str| {
        let marks = wb.marks();
        atlas_app::steps::of(&wb.session, n, marks.function_progress(n), &wb.findings(n))
    };
    let time = nid("sceKernelGetProcessTime");
    let st = steps_of(&wb, &time);
    let take = st.steps[0].take.clone().expect("the name's proposal");
    assert_eq!(take.value, "sceKernelGetProcessTime");
    assert!(
        take.from
            .iter()
            .any(|x| x.contains("libkernel") && x.contains("firmware")),
        "{:?}",
        take.from
    );
    eprintln!(
        "sceKernelGetProcessTime: Take {} — {:?}",
        take.value, take.from
    );
    let munmap = nid("sceKernelMunmap");
    assert!(steps_of(&wb, &munmap).steps[0].take.is_none());
    wb.session.name_function(&time, &take.value).expect("named");
    let st = steps_of(&wb, &time);
    assert_eq!(st.steps[0].state, atlas_app::steps::State::Done);
    assert!(st.steps[0].take.is_none());
}

/// ATL-37, the owner's case: cmo1RIYva9o, named as ps4libdoc names it and nothing else, offers arg
/// 1's suggestion `attr` on its step; taken, arg 0 is added unnamed and arg 1 named, the entry
/// holding no parameter before. Arg 1, measured used as a pointer and passed only 0, is proposed no
/// constant set. The control: past its measured ceiling of 3 no parameter may be added, so no
/// Take is offered there.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn cmo1_riyva9o_s_arg_1_is_taken_into_an_entry_without_it_and_proposed_no_set() {
    let s = Scratch::new("take-missing");
    let mut wb = open(&s);
    let mutex = "cmo1RIYva9o";
    let steps_of = |wb: &Workbench| {
        let marks = wb.marks();
        atlas_app::steps::of(
            &wb.session,
            mutex,
            marks.function_progress(mutex),
            &wb.findings(mutex),
        )
    };
    // The case is an entry without the parameter: the data names no cmo1RIYva9o.
    assert!(wb.session.function_entry(mutex).is_none());
    let known = wb
        .session
        .known_name(mutex)
        .expect("ps4libdoc names it")
        .name
        .clone();
    wb.session.name_function(mutex, &known).expect("named");
    let i = wb.session.function_entry(mutex).expect("an entry");
    let st = steps_of(&wb);
    let arg = st
        .steps
        .iter()
        .find(|x| x.kind == atlas_app::steps::Kind::Param && x.position == Some(1))
        .expect("arg 1's step");
    let take = arg.take.clone().expect("arg 1's proposal");
    eprintln!("{known} arg 1: Take {} — {:?}", take.value, take.from);
    assert_eq!(take.value, "attr");
    assert_eq!(
        wb.session
            .take_suggestion(mutex, 1, 1)
            .expect("taken into the entry without it"),
        "attr"
    );
    let params = wb.session.names()["functions"][i]["params"].clone();
    assert_eq!(params.as_array().map_or(0, Vec::len), 2, "{params:#}");
    assert_eq!(params[1]["name"], "attr");
    assert!(params[0]["name"].is_null(), "{params:#}");
    let v = atlas_app::constants::arg_values(&wb.session, mutex, 1).expect("passed 0");
    assert!(v.proposals.is_empty(), "{:?}", v.proposals);
    // Control: past the ceiling.
    assert!(wb.session.params_missing(mutex, 3).is_err());
    assert!(steps_of(&wb)
        .steps
        .iter()
        .filter(|x| x.position.is_some_and(|p| p >= 3))
        .all(|x| x.take.is_none()));
}

/// ATL-23 on the console's own libkernel, with the pinned FreeBSD headers as the application opens
/// it: sceKernelGetProcessTime's C names `timespec`, the type clock_gettime's syscalls.master
/// prototype carries, and reads its field `tv_nsec`, at 8 of it. The type's card is FreeBSD's
/// layout, each field's type as decomp is told it beside the header's spelling, from the header's
/// file and line; `tv_nsec`'s type links to the kept typedef `int64_t`. The controls: without the
/// headers the same type is the named opaque type it is sent as, and a type nothing describes says
/// so.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn process_times_timespec_has_freebsds_layout_on_its_card() {
    use atlas_api::{Subject, TypeShape};
    let s = Scratch::new("timespec");
    let card_of = |wb: &Workbench, at: &Shown, name: &str| {
        atlas_app::api::code::type_card(name, |n| wb.type_described(at, n)).expect("a card")
    };
    let mut wb = libkernel_with(&s, ghidra(), true);
    let at = select(&mut wb, &nid("sceKernelGetProcessTime"));
    let p = wb.decompile(&at).expect("the C");
    let id = atlas_api::FunctionId::base("libkernel", nid("sceKernelGetProcessTime"));
    let c = atlas_app::api::code::function_c(&id, &p).expect("atlas-api's C");
    let subjects: Vec<&Subject> = c
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .filter_map(|t| t.subject.as_ref())
        .collect();
    let text = shown(&wb, &at, 0);
    assert!(
        subjects.contains(&&Subject::Type {
            name: "timespec".into()
        }),
        "{text}"
    );
    assert!(
        subjects.contains(&&Subject::Field {
            structure: "timespec".into(),
            offset: 8
        }),
        "{text}"
    );
    let ts = card_of(&wb, &at, "timespec");
    println!("timespec: {ts:#?}");
    assert_eq!(TypeShape::Structure, ts.shape);
    assert_eq!(Some(16), ts.size);
    let nsec = ts.field(8, "tv_nsec").expect("tv_nsec at 8");
    assert_eq!(("int64_t", 8), (nsec.ty.as_str(), nsec.size));
    assert_eq!(Some("int64_t"), nsec.link.as_deref());
    assert!(ts.field(0, "tv_sec").is_some());
    assert!(
        ts.from.contains("FreeBSD 11 @") && ts.from.contains("sys/sys/_timespec.h:"),
        "{}",
        ts.from
    );
    let long = card_of(&wb, &at, "int64_t");
    println!("int64_t: {long:#?}");
    assert_eq!((TypeShape::Typedef, Some(8)), (long.shape, long.size));

    // The controls: a name nothing describes, and the same type with no headers to lay it out.
    assert_eq!(
        TypeShape::Unknown,
        card_of(&wb, &at, "atlas_no_such_type").shape
    );
    let mut bare = libkernel(&s, ghidra());
    let at = select(&mut bare, &nid("sceKernelGetProcessTime"));
    assert_eq!(TypeShape::Opaque, card_of(&bare, &at, "timespec").shape);
}

// --- ATL-24 -------------------------------------------------------------------------------------

/// ATL-24 on the console's own libkernel: sceKernelGetProcessTime's stack protector, the guard
/// libkernel exports (__stack_chk_guard, NID f7uOxY9mM1U) stored at rbp-0x10, compared before the
/// return, __stack_chk_fail and ud2, is recognised from the instructions and folds the C to the call
/// of clock_gettime and its return under one line; the canary's local is labelled `canary
/// (compiler)`, and the measured access to the guard `stack protector`. The controls: a person's
/// name for the guard leaves the fold as it is (it is decided on the instructions, not the C's
/// names), and scePthreadMutexDestroy, which has no canary, folds nothing.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn process_times_stack_protector_folds_to_clock_gettime_and_its_return() {
    use atlas_decomp::compiler;
    let s = Scratch::new("canary-fold");
    let mut wb = libkernel(&s, ghidra());
    let at = select(&mut wb, &nid("sceKernelGetProcessTime"));
    let p = wb.decompile(&at).expect("the C");
    let folded = compiler::folded_text(&p);
    println!("{}", folded.join("\n"));
    let [fold] = p.folds.as_slice() else {
        panic!("no fold of\n{}", shown(&wb, &at, 0));
    };
    assert_eq!(
        "/* stack protector: canary at rbp-0x10 (compiler) */",
        fold.line.text().trim()
    );
    assert_eq!(compiler::CANARY, fold.role);
    // The body: the call of clock_gettime and its return, nothing else. A comment is left out
    // whole, however many lines it is wrapped over (what decomp says of the prototype is).
    let declaration =
        |l: &str| l.ends_with(';') && !l.contains(['=', '(']) && !l.starts_with("return");
    let mut in_comment = false;
    let body: Vec<&str> = folded
        .iter()
        .map(|l| l.trim())
        .skip_while(|l| *l != "{")
        .skip(1)
        .filter(|l| {
            let comment = in_comment || l.starts_with("/*");
            in_comment = comment && !l.ends_with("*/");
            !comment
        })
        .filter(|l| !l.is_empty() && *l != "}" && !declaration(l))
        .collect();
    assert_eq!(2, body.len(), "{body:?}");
    assert!(body[0].starts_with("clock_gettime("), "{body:?}");
    assert!(body[1].starts_with("return "), "{body:?}");
    for gone in [
        "__stack_chk_fail",
        "__stack_chk_guard",
        "invalidInstructionException",
    ] {
        assert!(!folded.iter().any(|l| l.contains(gone)), "{gone}");
    }
    // The canary's slot and the guard's measured access.
    let id = atlas_api::FunctionId::base("libkernel", nid("sceKernelGetProcessTime"));
    let c = atlas_app::api::code::function_c(&id, &p).expect("atlas-api's C");
    assert_eq!(
        Some(atlas_api::Storage::Stack {
            offset: "-0x18".into()
        }),
        c.folds[0].slot
    );
    let (line, token) = p
        .lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| {
            l.tokens
                .iter()
                .position(|t| t.text == "__stack_chk_guard")
                .map(|j| (i, j))
        })
        .expect("the guard's token");
    let g = wb
        .global_target(&at, line, token)
        .expect("the guard's proposal");
    let roles: Vec<Option<&str>> = g.accesses.iter().map(|a| a.role.as_deref()).collect();
    println!("{:?}", g.accesses);
    assert!(
        g.accesses
            .iter()
            .any(|a| a.name == "sceKernelGetProcessTime"
                && a.role.as_deref() == Some(compiler::STACK_PROTECTOR)),
        "{roles:?}"
    );

    // The controls: a person's name for the guard, and a function with no canary.
    let mut pick = serde_json::Map::new();
    pick.insert("kind".into(), "reading".into());
    pick.insert("image".into(), "libkernel.sprx".into());
    pick.insert("at".into(), "0x61410".into());
    wb.name_object(&at, ("f7uOxY9mM1U", None), "atlas_guard", None, None, &pick)
        .expect("named");
    let renamed = wb.decompile(&at).expect("the C");
    assert!(renamed
        .lines
        .iter()
        .any(|l| l.text().contains("atlas_guard")));
    assert_eq!(
        p.folds.len(),
        renamed.folds.len(),
        "the person's name moved the fold"
    );
    assert_eq!(p.folds[0].hidden, renamed.folds[0].hidden);
    let other = select(&mut wb, &nid("scePthreadMutexDestroy"));
    assert!(wb.decompile(&other).expect("the C").folds.is_empty());
}

/// ATL-24's regression of 2026-10-08: sceKernelGetProcessTime as the application opens it, over
/// a names entry of the test's own ([`PROCESS_TIME`]: `params: []`, its prototype ours), the pinned
/// FreeBSD headers (`timespec`) and annotations/ of the test's own (its local at -0x28 named `ts`). Told the local's
/// type and a person's name for it, decomp can tell no pointer reaches the canary's slot and keeps
/// the canary as a value of no storage, read at the function's entry; the protector still folds,
/// our prototype comment kept above the fold's line, the call of clock_gettime and its return
/// below. The control: without annotations/ the same C keeps the canary in its slot, so this test
/// reads the case the application shows.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn process_times_stack_protector_folds_with_its_names_and_annotations() {
    use atlas_decomp::compiler;
    use atlas_decomp::decomp::TokenKind;
    let canary = |p: &atlas_decomp::c::Pseudo| {
        p.lines
            .iter()
            .find(|l| l.text().contains("= __stack_chk_guard"))
            .and_then(|l| l.tokens.iter().find(|t| t.kind == TokenKind::Variable))
            .cloned()
            .expect("the canary's store")
    };
    let s = Scratch::new("canary-annotated");
    s.own_names_with("libkernel", PROCESS_TIME, CLOCKID);
    process_time_annotations(&s);
    let mut wb = libkernel_as_copied(&s, ghidra(), true);
    let at = select(&mut wb, &nid("sceKernelGetProcessTime"));
    let p = wb.decompile(&at).expect("the C");
    let folded = compiler::folded_text(&p);
    println!("{}", folded.join("\n"));
    let text: String = p.lines.iter().map(|l| l.text() + "\n").collect();
    assert!(
        text.contains("int64_t sceKernelGetProcessTime(void)"),
        "{text}"
    );
    assert!(text.contains("timespec ts;"), "{text}");
    assert_eq!(None, canary(&p).local, "the canary kept nowhere:\n{text}");
    let [fold] = p.folds.as_slice() else {
        panic!("no fold of\n{text}");
    };
    assert_eq!(compiler::CANARY, fold.role);
    let kept: Vec<&str> = folded
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    let line = kept
        .iter()
        .position(|l| *l == "/* stack protector: canary at rbp-0x10 (compiler) */")
        .unwrap_or_else(|| panic!("{kept:#?}"));
    assert_eq!("/* prototype: ours, from names/ */", kept[line - 1]);
    assert_eq!(
        "clock_gettime(CLOCK_PROCESS_CPUTIME_ID,&ts);",
        kept[line + 1]
    );
    assert_eq!(
        "return ts.tv_nsec / 1000 + ts.tv_sec * 1000000;",
        kept[line + 2]
    );
    assert_eq!("}", kept[line + 3]);
    for gone in [
        "__stack_chk_fail",
        "__stack_chk_guard",
        "invalidInstructionException",
        &canary(&p).text,
    ] {
        assert!(!folded.iter().any(|l| l.contains(gone)), "{gone}");
    }

    // The control: without annotations/, the canary is the slot's local.
    let bare = Scratch::new("canary-unannotated");
    bare.own_names_with("libkernel", PROCESS_TIME, CLOCKID);
    let mut wb = libkernel_as_copied(&bare, ghidra(), true);
    let at = select(&mut wb, &nid("sceKernelGetProcessTime"));
    let p = wb.decompile(&at).expect("the C");
    assert_eq!(
        Some(atlas_choices::annotations::Storage::Stack { offset: -0x18 }),
        canary(&p).local
    );
    assert_eq!(1, p.folds.len());
}

// --- ATL-25 -------------------------------------------------------------------------------------

/// ATL-25 on the console's own libkernel: sceKernelGetDirectMemorySize passes fn_16ff0 to
/// pthread_once, `pthread_once((int4 *)0x61568,fn_16ff0)`. decomp's op takes the address 0x16ff0,
/// an unexported start, so its token is the call passed by that address: atlas-api's subject is
/// that call, whose target is fn_16ff0; its menu follows it, names it and copies it; following it
/// opens fn_16ff0's C; its card says it is passed, not called here. The controls: pthread_once's
/// token on the same line is a call, not passed, and the constant 0x61568, a datum (ATL-48), has
/// no Follow.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn fn_16ff0_passed_to_pthread_once_is_followed() {
    use atlas_app::workbench::{CardFrom, CodeView};
    let s = Scratch::new("passed");
    let mut wb = libkernel(&s, ghidra());
    let at = select(&mut wb, &nid("sceKernelGetDirectMemorySize"));
    let p = wb.decompile(&at).expect("the C");
    let line = c_line(&wb, &at, "pthread_once(");
    let l = &p.lines[line];
    println!("{}", shown(&wb, &at, line));
    let token = |text: &str| {
        l.tokens
            .iter()
            .position(|t| t.text == text)
            .unwrap_or_else(|| panic!("no {text} on {}", l.text()))
    };
    let passed = token("fn_16ff0");
    assert_eq!(Some(0x16ff0), l.tokens[passed].passed);
    let call = l.call_of(&l.tokens[passed]).expect("its call");
    assert_eq!(Some(0x16ff0), l.calls[call].passed);
    assert!(
        matches!(
            l.calls[call].jump,
            Some(Jump::Function {
                address: 0x16ff0,
                ..
            })
        ),
        "{:?}",
        l.calls[call].jump
    );

    // atlas-api's projection of this very C: its line, tokens and calls lie where the workbench's do.
    let id = atlas_api::FunctionId::base("libkernel", nid("sceKernelGetDirectMemorySize"));
    let c = atlas_app::api::code::function_c(&id, &p).expect("atlas-api's C");
    let api = &c.lines[line];
    assert_eq!(l.tokens.len(), api.tokens.len());
    assert_eq!(
        Some(atlas_api::Subject::Call { call }),
        api.tokens[passed].subject
    );
    assert!(api.calls[call].passed);
    // The projection names no destination of a call; the application does, over its own C (the
    // pinned headers told to decomp, so its lines are not this one's).
    let own = {
        use atlas_api::Atlas;
        let app = kernel_app(&s);
        app.function_c(app.revision(), &id).expect("its C")
    };
    let targets: Vec<_> = own
        .lines
        .iter()
        .flat_map(|l| l.tokens.iter().map(move |t| (l, t)))
        .filter(|(_, t)| t.text == "fn_16ff0")
        .map(|(l, t)| match t.subject {
            Some(atlas_api::Subject::Call { call }) => {
                let call = &l.calls[call];
                (call.passed, call.target.as_ref().map(|t| &*t.function))
            }
            ref other => panic!("fn_16ff0: {other:?}, no call"),
        })
        .collect();
    assert_eq!(vec![(true, Some("fn_16ff0"))], targets);

    let menu = wb
        .token_menu(&at, CodeView::C, line, passed)
        .expect("a menu");
    // ATL-39: the names proposed for it after Name it.
    let actions: Vec<&str> = menu
        .items
        .iter()
        .map(|i| i.action.as_str())
        .filter(|a| *a != "take")
        .collect();
    assert_eq!(vec!["card", "follow", "name", "copy"], actions, "{menu:?}");
    assert!(menu.items.iter().any(|i| i.action == "take"), "{menu:?}");
    assert!(menu.head.contains("passed by its address"), "{}", menu.head);
    let card = wb.card(&at, CardFrom::C { line, call }).expect("the card");
    assert!(card.passed && card.followable, "{card:?}");
    assert_eq!("fn_16ff0", card.function);
    let place = wb.follow_c(&at, line, call).expect("followed");
    let there = go(&mut wb, &place);
    let q = wb.decompile(&there).expect("fn_16ff0's C");
    assert_eq!(0x16ff0, q.address);

    // The controls: the call on the same line, and a constant.
    let once = token("pthread_once");
    assert_eq!(None, l.tokens[once].passed);
    let k = l.call_of(&l.tokens[once]).expect("pthread_once's call");
    assert_eq!(None, l.calls[k].passed);
    assert!(!api.calls[k].passed);
    let constant = token("0x61568");
    assert_eq!(
        Some(atlas_api::Subject::Global { address: 0x61568 }),
        api.tokens[constant].subject
    );
    let menu = wb
        .token_menu(&at, CodeView::C, line, constant)
        .expect("a menu");
    assert!(menu.items.iter().all(|i| i.action != "follow"), "{menu:?}");
}

// --- ATL-27 -------------------------------------------------------------------------------------

/// libkernel as the application opens it (the pinned headers and the first tree's pages), over a
/// scratch copy of names/libkernel.yaml that, with `bound`, binds O_* of FreeBSD 11's
/// sys/sys/fcntl.h to open's flags.
fn libkernel_reading(s: &Scratch, bound: bool) -> Workbench {
    let path = s.names("libkernel");
    if bound {
        let text = std::fs::read_to_string(&path).expect("names/libkernel.yaml");
        let mut doc = serde_json::Value::Object(atlas_choices::names::read(&text).expect("reads"));
        let reading = json!([{"for": ["binding"], "kind": "reading",
                              "image": "libkernel.sprx", "at": "0x16ff0"}]);
        let constants = doc["constants"].as_array().cloned().unwrap_or_default();
        let mut constants = constants;
        constants.push(json!({"set": "oflags", "kind": "flags",
            "from": {"tree": "11", "header": "sys/sys/fcntl.h", "prefix": "O_"}}));
        doc["constants"] = json!(constants);
        let mut bindings = doc["bindings"].as_array().cloned().unwrap_or_default();
        bindings.push(
            json!({"set": "oflags", "function": "open", "param": "flags",
                             "sources": reading}),
        );
        doc["bindings"] = json!(bindings);
        let text = atlas_choices::names::write(doc.as_object().expect("an object"), "");
        std::fs::write(&path, text).expect("the scratch names");
    }
    let tree = &support::settings().trees[0];
    let session = Session::open(
        NamesPath::new(path).expect("a names path"),
        &root().join("measured/ps4/libkernel"),
    )
    .expect("opens")
    .with_tools(support::tools().clone())
    .with_external(&root().join("external/ps4libdoc"))
    .expect("external/ps4libdoc reads")
    .with_annotations(&s.0.join("annotations"))
    .expect("annotations/")
    .with_freebsd_headers(support::settings().trees, support::settings().bin)
    .with_freebsd(tree.checkout().expect("the tree"), &tree.label())
    .expect("the pages");
    let mut code = Code::open(&modules(), session.measured()).with_ghidra(ghidra());
    for tree in support::settings().trees {
        code = code.with_syscalls(&tree.label(), tree.syscalls().expect("the tree's table"));
    }
    let known = atlas_external::known::known_names("", "", &root().join("external/ps4libdoc"))
        .expect("known names");
    code = code.with_names(known.into_iter().map(|(n, k)| (n, k.name)).collect());
    Workbench::new(session).with_code(code)
}

/// fn_16ff0's C, as text, and the C itself.
fn fn_16ff0(wb: &mut Workbench) -> (String, std::sync::Arc<atlas_app::code::Pseudo>) {
    let at = wb.shown("libkernel", "fn_16ff0").expect("fn_16ff0 shows");
    let p = wb.decompile(&at).expect("fn_16ff0's C");
    let text = p
        .lines
        .iter()
        .map(|l| l.text())
        .collect::<Vec<_>>()
        .join("\n");
    (text, p)
}

/// ATL-27 on the console's own libkernel: fn_16ff0 counts the dots of a sysctl name with
/// strchr(name, 0x2e) and opens a device with open(path, 2). strchr's `int c` is a character by
/// FreeBSD's page, so the C reads strchr(...,'.'), the token keeping 0x2e and its instruction for
/// the menu; with O_* of FreeBSD's sys/sys/fcntl.h bound to open's flags in a scratch names copy,
/// open(..., O_RDWR) (O_FSYNC and O_SYNC share a value, which decomp refuses unless told once).
/// The controls: unbound, open's 2 stays a number while strchr's character still reads; and
/// snprintf's 0x20 stays a number either way.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn fn_16ff0_reads_its_character_and_its_flags() {
    use atlas_app::workbench::CodeView;
    let s = Scratch::new("readings");
    let mut wb = libkernel_reading(&s, true);
    let (c, p) = fn_16ff0(&mut wb);
    println!("{c}");
    assert!(c.contains("strchr(") && c.contains(",'.')"), "{c}");
    assert!(!c.contains(",0x2e)"), "{c}");
    assert!(c.contains(",O_RDWR)"), "{c}");
    assert!(c.contains("snprintf((char *)asStack_48,0x20,"), "{c}");
    let line = p
        .lines
        .iter()
        .position(|l| l.text().contains(",'.')"))
        .expect("strchr's line");
    let token = p.lines[line]
        .tokens
        .iter()
        .position(|t| t.text == "'.'")
        .expect("the character");
    let t = &p.lines[line].tokens[token];
    assert_eq!("0x2e", t.reading.as_ref().expect("a reading").number);
    assert!(t.address.is_some(), "the token keeps its instruction");
    let at = wb.shown("libkernel", "fn_16ff0").expect("fn_16ff0 shows");
    let menu = wb
        .token_menu(&at, CodeView::C, line, token)
        .expect("a menu");
    assert!(
        menu.head.contains("'.' is 0x2e") && menu.head.contains("strchr"),
        "{}",
        menu.head
    );

    // The control: unbound, open's flags are a number.
    let s = Scratch::new("readings-unbound");
    let mut wb = libkernel_reading(&s, false);
    let (c, _) = fn_16ff0(&mut wb);
    assert!(c.contains("open((char *)asStack_48,2)"), "{c}");
    assert!(!c.contains("O_RDWR"), "{c}");
    assert!(c.contains(",'.')"), "{c}");
}

// --- ATL-28 -------------------------------------------------------------------------------------

/// ATL-28 on the console's own libkernel: fn_16ff0 reads the two sysctl names it passes to strchr
/// from pointers in initialised data, at 0x58040 and 0x58078, which nothing writes; each is shown
/// beside its token as the string its relocation points at, the comment's menu saying the value
/// and what it rests on. The controls: the int at 0x58048, which fn_16ff0 writes, and the int at
/// 0x5803c, which no relocation fills, show nothing.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn fn_16ff0_shows_the_sysctl_names_it_reads() {
    use atlas_app::workbench::CodeView;
    let s = Scratch::new("cells");
    let mut wb = libkernel_reading(&s, false);
    let (c, p) = fn_16ff0(&mut wb);
    println!("{c}");
    let shown = |cell: &str| -> Vec<String> {
        c.lines()
            .filter_map(|l| {
                let at = l.find(cell)?;
                let rest = &l[at + cell.len()..];
                rest.starts_with(" /* → ")
                    .then(|| rest[..rest.find(" */").expect("closed") + 3].to_string())
            })
            .collect()
    };
    for cell in ["pcRam0000000000058040", "pcRam0000000000058078"] {
        let s = shown(cell);
        assert!(!s.is_empty(), "{cell}: {c}");
        assert!(
            s.iter()
                .all(|x| x.starts_with(" /* → \"") && x.contains('.')),
            "{s:?}"
        );
    }
    let line = p
        .lines
        .iter()
        .position(|l| l.text().contains("strchr(pcRam0000000000058040 /* → "))
        .expect("strchr's line");
    let token = p.lines[line]
        .tokens
        .iter()
        .position(|t| t.text.starts_with(" /* → "))
        .expect("the comment");
    let at = wb.shown("libkernel", "fn_16ff0").expect("fn_16ff0 shows");
    let menu = wb
        .token_menu(&at, CodeView::C, line, token)
        .expect("a menu");
    assert!(
        menu.head.contains("the word at 0x58040") && menu.head.contains("filled by a relocation"),
        "{}",
        menu.head
    );
    // The controls.
    assert!(c.contains("Ram0000000000058048 ="), "{c}");
    assert!(!c.contains("Ram0000000000058048 /*"), "{c}");
    assert!(!c.contains("Ram000000000005803c /*"), "{c}");
}

// --- ATL-29 -------------------------------------------------------------------------------------

/// The first token of the C of `at` naming the global at `address`, as (line, token).
fn global_token(wb: &Workbench, at: &Shown, address: u64) -> (usize, usize) {
    let p = wb.decompile(at).expect("the C");
    p.lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| {
            l.tokens
                .iter()
                .position(|t| t.global == Some(address))
                .map(|j| (i, j))
        })
        .unwrap_or_else(|| panic!("no token of {address:#x}"))
}

/// The names proposed for the global at `address` of the C of `at`.
fn names_of(
    wb: &Workbench,
    at: &Shown,
    address: u64,
) -> Vec<atlas_app::workbench::global_names::NameProposal> {
    let (line, token) = global_token(wb, at, address);
    let names = wb
        .global_target(at, line, token)
        .expect("its proposal")
        .names;
    for n in &names {
        println!("{address:#x}: {} — {} ({:?})", n.name, n.fact, n.takes);
    }
    names
}

/// ATL-29 on the console's own libkernel: xRam61578, which sceKernelGetDirectMemorySize returns,
/// is proposed direct_memory_size from it; in fn_16ff0, which it passes to pthread_once,
/// iRam58038 is proposed dmem_fd, each of its three writes open's result on the path snprintf
/// writes from "/dev/dmem%d", and iRam61580/84/88, each written so once, dmem_fds, an array of 3
/// laid as a structure over [0x61580, 0x6158c). The controls: iRam5803c, written with the result
/// of fn_1c50 (no name), and xRam58048, written from the frame, are proposed nothing.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn libkernel_s_globals_are_named_from_what_fn_16ff0_does_with_them() {
    use atlas_app::workbench::global_names::Takes;
    let s = Scratch::new("global-names");
    let mut wb = libkernel(&s, ghidra());
    let at = select(&mut wb, &nid("sceKernelGetDirectMemorySize"));
    let [size] = names_of(&wb, &at, 0x61578).try_into().expect("one name");
    assert_eq!("direct_memory_size", size.name);
    assert!(
        size.fact
            .starts_with("sceKernelGetDirectMemorySize returns it"),
        "{}",
        size.fact
    );
    assert_eq!(
        Takes::Scalar {
            at: 0x61578,
            size: 8
        },
        size.takes
    );

    let p = wb.decompile(&at).expect("the C");
    let line = c_line(&wb, &at, "pthread_once(");
    let l = &p.lines[line];
    let passed = l
        .tokens
        .iter()
        .position(|t| t.text == "fn_16ff0")
        .expect("fn_16ff0 passed");
    let call = l.call_of(&l.tokens[passed]).expect("its call");
    let place = wb.follow_c(&at, line, call).expect("followed");
    let init = go(&mut wb, &place);
    let fd = names_of(&wb, &init, 0x58038);
    let fd = fd.iter().find(|n| n.name == "dmem_fd").expect("dmem_fd");
    assert!(
        fd.fact.starts_with("3 of its 3 writes store open's result")
            && fd.fact.contains("snprintf writes from \"/dev/dmem%d\""),
        "{}",
        fd.fact
    );
    for cell in [0x61580, 0x61584, 0x61588] {
        let names = names_of(&wb, &init, cell);
        assert!(names.iter().any(|n| n.name == "dmem_fd"), "{cell:#x}");
        let array = names
            .iter()
            .find(|n| n.name == "dmem_fds")
            .unwrap_or_else(|| panic!("{cell:#x}: no array"));
        assert!(array.fact.contains("an array of 3"), "{}", array.fact);
        assert_eq!(
            Takes::Structure {
                at: 0x61580,
                size: 12
            },
            array.takes
        );
    }
    // The controls.
    assert!(names_of(&wb, &init, 0x5803c).is_empty());
    assert!(names_of(&wb, &init, 0x58048).is_empty());
    // iRam58038 is no array: 0x5803c beside it is written with another function's result.
    assert!(names_of(&wb, &init, 0x58038)
        .iter()
        .all(|n| !matches!(n.takes, Takes::Structure { .. })));
}

// --- ATL-30 -------------------------------------------------------------------------------------

/// ATL-30 on the console's own libkernel: fn_16ff0's summary card lists the string "/dev/dmem%d",
/// the ioctl _IOR(0x80, 10, 8) its C decodes, exit among the calls that may not return, and
/// sceKernelGetDirectMemorySize passing it to pthread_once; the globals it writes, iRam58038
/// among them. The controls: __stack_chk_fail, whose call the C folds with the stack protector, is
/// left out of the calls that may not return, as the guard's reads are of the globals read; and
/// sceKernelGetDirectMemorySize's own card has no ioctl, no string and no call that may not return.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn fn_16ff0_s_card_lists_its_facts() {
    use atlas_app::workbench::summary::Kind;
    let s = Scratch::new("summary");
    let mut wb = libkernel(&s, ghidra());
    let at = select(&mut wb, &nid("sceKernelGetDirectMemorySize"));
    let own = wb.summary(&at).expect("its card");
    for kind in [Kind::Ioctls, Kind::Strings, Kind::NoReturn] {
        assert!(own.section(kind).is_none(), "{kind:?}: {own:#?}");
    }
    let p = wb.decompile(&at).expect("the C");
    let line = c_line(&wb, &at, "pthread_once(");
    let l = &p.lines[line];
    let passed = l
        .tokens
        .iter()
        .position(|t| t.text == "fn_16ff0")
        .expect("fn_16ff0 passed");
    let call = l.call_of(&l.tokens[passed]).expect("its call");
    let place = wb.follow_c(&at, line, call).expect("followed");
    let init = go(&mut wb, &place);
    let started = Instant::now();
    let card = wb.summary(&init).expect("fn_16ff0's card");
    println!("read in {:?}", started.elapsed());
    for s in &card.sections {
        println!("{}", s.title);
        for e in &s.entries {
            println!(
                "  {} — {} (line {:?}, {:?})",
                e.text, e.detail, e.line, e.leads
            );
        }
    }
    let texts = |kind: Kind| -> Vec<String> {
        card.section(kind)
            .map(|s| s.entries.iter().map(|e| e.text.clone()).collect())
            .unwrap_or_default()
    };
    assert!(texts(Kind::Strings).contains(&"\"/dev/dmem%d\"".to_string()));
    assert_eq!(vec!["_IOR(0x80, 10, 8)".to_string()], texts(Kind::Ioctls));
    assert_eq!(vec!["exit".to_string()], texts(Kind::NoReturn));
    assert!(
        texts(Kind::Reached)
            .contains(&"sceKernelGetDirectMemorySize passes it to pthread_once".to_string()),
        "{:?}",
        texts(Kind::Reached)
    );
    assert!(texts(Kind::Writes).iter().any(|t| t.contains("58038")));
    assert!(!texts(Kind::Reads)
        .iter()
        .any(|t| t.contains("__stack_chk_guard")));
    // Each entry leads somewhere: a line of the C, or the function it names.
    for e in card.sections.iter().flat_map(|s| &s.entries) {
        assert!(e.line.is_some() || e.leads.is_some(), "{e:?}");
    }
}

// --- ATL-38 ---------------------------------------------------------------------------------------

/// ATL-38: each of libkernel's functions assessed alone, what an edit of it shows before the whole
/// list is assessed again, is its entry of the whole library's, and in a fraction of the time the
/// whole takes. The control: the whole library holds the functions compared.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn each_of_libkernels_functions_assessed_alone_is_its_entry_of_the_library() {
    let s = Scratch::new("alone");
    let wb = open(&s);
    let faults = wb.session.faults();
    let start = Instant::now();
    let whole = atlas_app::marks::Marks::build(&wb.session);
    let built = start.elapsed();
    assert!(whole.rows.len() > 1000, "{} rows", whole.rows.len());
    let start = Instant::now();
    for r in &whole.rows {
        assert_eq!(
            whole.function_progress(&r.nid),
            wb.session.function_progress(&faults, &r.nid).as_ref(),
            "{}",
            r.nid
        );
    }
    let alone = start.elapsed() / whole.rows.len() as u32;
    eprintln!("libkernel assessed whole in {built:?}, a function alone in {alone:?}");
    assert!(alone * 10 < built, "alone {alone:?}, whole {built:?}");
}

// --- ATL-39 ---------------------------------------------------------------------------------------

/// The token of the C of `at` naming the function shown itself: a function's name no call is.
fn own_name(wb: &Workbench, at: &Shown) -> (usize, usize) {
    use atlas_decomp::decomp::TokenKind;
    let p = wb.decompile(at).expect("the C");
    p.lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| {
            l.tokens
                .iter()
                .position(|t| {
                    t.kind == TokenKind::Function && t.text == p.name && l.call_of(t).is_none()
                })
                .map(|j| (i, j))
        })
        .expect("its own name")
}

/// A reading of libkernel's image at `at`, as the Name dialog's source form picks it.
fn reading_at(at: u64) -> atlas_app::workbench::SourceWith {
    let mut pick = serde_json::Map::new();
    pick.insert("kind".into(), json!("reading"));
    pick.insert("image".into(), json!("libkernel.sprx"));
    pick.insert("at".into(), json!(format!("{at:#x}")));
    atlas_app::workbench::SourceWith::Pick(pick)
}

/// ATL-39 on the console's own libkernel: fn_16ff0's own name in its C offers Name it and the
/// names its facts propose, direct_memory_size_init (sceKernelGetDirectMemorySize runs it once by
/// pthread_once) and open_dmem (it opens "/dev/dmem%d"); renamed from its own C, its C and
/// sceKernelGetDirectMemorySize's name it, the time each takes printed. fn_30db0, which
/// scePthreadMutexDestroy calls, given a prototype, is told to decomp: the caller's card shows it,
/// a person's. The list's internal view holds both. The controls: before, the card is Ghidra's
/// guess and the C names fn_16ff0; a constant's menu offers no Name it.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn libkernel_s_internal_functions_are_named_and_typed() {
    use atlas_app::workbench::{CardFrom, CodeView, Target};
    let s = Scratch::new("internal");
    let mut wb = libkernel(&s, ghidra());
    let size = select(&mut wb, &nid("sceKernelGetDirectMemorySize"));
    wb.decompile(&size).expect("the C");
    let init = wb.shown("libkernel", "fn_16ff0").expect("fn_16ff0 shows");
    let (line, token) = own_name(&wb, &init);
    let menu = wb
        .token_menu(&init, CodeView::C, line, token)
        .expect("a menu");
    println!("{menu:#?}");
    let labels: Vec<&str> = menu.items.iter().map(|i| i.label.as_str()).collect();
    assert!(labels.contains(&"Name it"), "{labels:?}");
    assert!(
        labels.contains(&"Take direct_memory_size_init"),
        "{labels:?}"
    );
    assert!(labels.contains(&"Take open_dmem"), "{labels:?}");
    let started = Instant::now();
    let i = wb.internal(&init).expect("its Name dialog");
    println!(
        "the Name dialog read in {:?}: {}",
        started.elapsed(),
        i.measured
    );
    for n in &i.names {
        println!("  {} — {}", n.name, n.fact);
    }
    assert!(i.measured.contains("no ceiling"), "{}", i.measured);
    // One once-routine, many exports running it: one name, the others counted.
    let inits: Vec<_> = i
        .names
        .iter()
        .filter(|n| n.name.ends_with("_init"))
        .collect();
    assert_eq!(1, inits.len(), "{inits:?}");
    assert!(
        inits[0].fact.contains("other exports do too"),
        "{}",
        inits[0].fact
    );

    // Renamed from its own C: what an edit costs, its C and its caller's read again.
    let started = Instant::now();
    wb.commit_annotation(
        &init,
        Target::Label { address: 0x16ff0 },
        "dmem_init",
        &reading_at(0x16ff0),
    )
    .expect("named");
    let edited = started.elapsed();
    let own = wb.decompile(&init).expect("its C again");
    let own_c = started.elapsed();
    let caller = wb.decompile(&size).expect("the caller's C again");
    let both = started.elapsed();
    println!("rename: the edit {edited:?}, its own C at {own_c:?}, its caller's at {both:?}");
    assert_eq!("dmem_init", own.name);
    let text = caller
        .lines
        .iter()
        .map(|l| l.text())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        text.contains("dmem_init") && !text.contains("fn_16ff0"),
        "{text}"
    );

    // fn_30db0 typed: its caller's card shows the prototype; before, Ghidra's guess.
    let destroy = select(&mut wb, &nid("scePthreadMutexDestroy"));
    let card = |wb: &mut Workbench| {
        let p = wb.decompile(&destroy).expect("the C");
        let (line, call) = p
            .lines
            .iter()
            .enumerate()
            .find_map(|(i, l)| {
                l.calls
                    .iter()
                    .position(|k| {
                        matches!(
                            k.jump,
                            Some(Jump::Function {
                                address: 0x30db0,
                                ..
                            })
                        )
                    })
                    .map(|k| (i, k))
            })
            .expect("the call of fn_30db0");
        wb.card(&destroy, CardFrom::C { line, call })
            .expect("its card")
    };
    let before = card(&mut wb);
    assert!(before.signature.is_none(), "{before:?}");
    let common = wb.shown("libkernel", "fn_30db0").expect("fn_30db0 shows");
    wb.commit_annotation(
        &common,
        Target::Label { address: 0x30db0 },
        "mutex_destroy_common",
        &reading_at(0x30db0),
    )
    .expect("named");
    let atlas_app::workbench::SourceWith::Pick(pick) = reading_at(0x30db0) else {
        unreachable!()
    };
    let started = Instant::now();
    wb.type_unexported(
        &common,
        0x30db0,
        Some(atlas_choices::annotations::Prototype {
            returns: "int32_t".into(),
            params: vec![("void *".into(), "mutex".into())],
        }),
        &pick,
    )
    .expect("typed");
    let after = card(&mut wb);
    println!(
        "typed: the caller's C and card in {:?}: {after:?}",
        started.elapsed()
    );
    assert_eq!("not exported, typed by a person", after.state);
    let sig = after.signature.expect("the prototype told");
    assert_eq!(
        Some(vec![("void *".to_string(), Some("mutex".to_string()))]),
        sig.params
    );
    let p = wb.decompile(&destroy).expect("the C");
    let text = p
        .lines
        .iter()
        .map(|l| l.text())
        .collect::<Vec<_>>()
        .join("\n");
    println!("{text}");
    assert!(text.contains("mutex_destroy_common("), "{text}");

    // The list's internal view.
    let started = Instant::now();
    let rows = wb.internal_rows().expect("the internal list");
    println!(
        "{} internal functions listed in {:?}",
        rows.len(),
        started.elapsed()
    );
    let named: Vec<_> = rows.iter().filter(|r| r.name.is_some()).collect();
    assert_eq!(2, named.len(), "{named:?}");
    assert!(rows.iter().any(|r| r.address == 0x30db0 && r.callers > 0));

    // The control: a constant's menu offers no Name it.
    let p = wb.decompile(&size).expect("the C");
    let (cl, ct) = p
        .lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| {
            l.tokens
                .iter()
                .position(|t| t.kind == atlas_decomp::decomp::TokenKind::Constant)
                .map(|j| (i, j))
        })
        .expect("a constant");
    let m = wb.token_menu(&size, CodeView::C, cl, ct).expect("a menu");
    assert!(m.items.iter().all(|i| i.action != "name"), "{m:?}");
}

// --- ATL-40 -------------------------------------------------------------------------------------

/// ATL-40 on the console's own libkernel: fn_16ff0 reads two sysctl MIB caches, at 0x58040 and
/// 0x58078. SysctlMibCache laid over the first (0x38 bytes: the name's pointer at +0, the count at
/// +8, the MIB at +0xc) and its variable named trcmem_total; the second is proposed an instance of
/// SysctlMibCache from what fn_16ff0 does with it, and placed as trcmem_avail, the time it takes
/// printed. The C shows `trcmem_avail.name` with what it points at after `.name`, and
/// `trcmem_total.name` too. The control: before the second is placed, the C names it by its address.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn fn_16ff0_s_second_mib_cache_is_placed_as_a_second_sysctl_mib_cache() {
    use atlas_app::workbench::global_names::Takes;
    use atlas_app::workbench::Target;
    let s = Scratch::new("instances");
    let mut wb = libkernel_reading(&s, false);
    let (before, _) = fn_16ff0(&mut wb);
    assert!(before.contains("pcRam0000000000058078"), "{before}");
    let at = wb.shown("libkernel", "fn_16ff0").expect("fn_16ff0 shows");
    let lay = |wb: &mut Workbench, target: Target, text: &str| {
        wb.commit_annotation(&at, target, text, &reading_at(0x17018))
            .unwrap_or_else(|e| panic!("{text}: {e:?}"));
    };
    lay(
        &mut wb,
        Target::Global {
            at: 0x58040,
            size: 0x38,
        },
        "SysctlMibCache",
    );
    for (offset, size, name) in [(0, 8, "name"), (8, 4, "count"), (0xc, 0x2c, "mib")] {
        let field = Target::GlobalField {
            at: 0x58040,
            offset,
            size,
            part: Part::Name,
        };
        lay(&mut wb, field, name);
    }
    let pick = |at: u64| match reading_at(at) {
        atlas_app::workbench::SourceWith::Pick(p) => p,
        _ => unreachable!(),
    };
    wb.place_instance(
        &at,
        0x58040,
        "SysctlMibCache",
        "trcmem_total",
        1,
        &pick(0x17018),
    )
    .expect("trcmem_total");

    let names = names_of(&wb, &at, 0x58078);
    let proposed = names
        .iter()
        .find(|n| matches!(n.takes, Takes::Instance { .. }))
        .expect("an instance proposed");
    assert_eq!(
        Takes::Instance {
            at: 0x58078,
            structure: "SysctlMibCache".into(),
            count: 1
        },
        proposed.takes
    );
    assert!(
        proposed.fact.starts_with("an instance of SysctlMibCache?")
            && proposed.fact.contains("trcmem_total"),
        "{}",
        proposed.fact
    );
    let started = Instant::now();
    wb.place_instance(
        &at,
        0x58078,
        "SysctlMibCache",
        "trcmem_avail",
        1,
        &pick(proposed.at),
    )
    .expect("trcmem_avail");
    let placed = started.elapsed();
    let started = Instant::now();
    let (c, _) = fn_16ff0(&mut wb);
    println!(
        "ATL-40: 0x58078 placed in {placed:?}, fn_16ff0's C read again in {:?}",
        started.elapsed()
    );
    println!("{c}");
    for variable in ["trcmem_total", "trcmem_avail"] {
        assert!(
            c.contains(&format!("{variable}.name /* → \"")),
            "{variable}: {c}"
        );
    }
    assert!(!c.contains("pcRam0000000000058078"), "{c}");
}

// --- ATL-42 -------------------------------------------------------------------------------------

/// ATL-42 on the console's own libkernel: SysctlMibCache laid over 0x58040 with its name field
/// alone (`const char *name` at offset 0), the variable g_trcmem_total. Its field table shows the
/// gap after the name; the C names the gap's bytes `field_0x8` and an address inside it as one into
/// the variable, `(char *)&var + 0xc`. The gap proposes the length from its accesses (at 0x8, 4
/// bytes) and the MIB from the address fn_16ff0 passes to sysctlnametomib's `int *mibp`: `int
/// [11]` over the 0x2c bytes to the end. Taken, each one edit, the time printed: the C reads
/// `sysctlnametomib(…, g_trcmem_total.mib, …)` and `g_trcmem_total.len`, and the layout is the
/// code's: name at 0, len at 0x8, mib[11] at 0xc, 0x38 bytes. The controls: before, no `.mib`;
/// a field across the name's 8-byte read refused at its field.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn sysctl_mib_cache_gets_its_length_and_its_mib_from_its_gap() {
    use atlas_app::workbench::structures::Change;
    use atlas_app::workbench::Target;
    let s = Scratch::new("structures");
    let mut wb = libkernel_reading(&s, false);
    let at = wb.shown("libkernel", "fn_16ff0").expect("fn_16ff0 shows");
    let lay = |wb: &mut Workbench, target: Target, text: &str| {
        wb.commit_annotation(&at, target, text, &reading_at(0x17018))
            .unwrap_or_else(|e| panic!("{text}: {e:?}"));
    };
    lay(
        &mut wb,
        Target::Global {
            at: 0x58040,
            size: 0x38,
        },
        "SysctlMibCache",
    );
    lay(
        &mut wb,
        Target::GlobalField {
            at: 0x58040,
            offset: 0,
            size: 8,
            part: Part::Name,
        },
        "name",
    );
    lay(
        &mut wb,
        Target::GlobalField {
            at: 0x58040,
            offset: 0,
            size: 8,
            part: Part::Type,
        },
        "const char *",
    );
    let pick = |at: u64| match reading_at(at) {
        atlas_app::workbench::SourceWith::Pick(p) => p,
        _ => unreachable!(),
    };
    wb.place_instance(
        &at,
        0x58040,
        "SysctlMibCache",
        "g_trcmem_total",
        1,
        &pick(0x17018),
    )
    .expect("g_trcmem_total");
    let (before, _) = fn_16ff0(&mut wb);
    println!("{before}");
    assert!(!before.contains("g_trcmem_total.mib"), "{before}");
    assert!(!before.contains("unnamed8"), "{before}");
    assert!(
        before.contains("g_trcmem_total.field_0x8")
            || before.contains("(char *)&g_trcmem_total + 0x"),
        "{before}"
    );

    let v = wb
        .image_structure(&at, "SysctlMibCache")
        .expect("the structure");
    for r in &v.rows {
        println!(
            "+{:#x} {} B {:?} {:?}: {} access(es)",
            r.offset,
            r.size,
            r.name,
            r.ty,
            r.accesses.len()
        );
        for p in &r.proposals {
            println!(
                "  propose +{:#x} {} B {} {:?}: {}",
                p.offset, p.size, p.name, p.ty, p.fact
            );
        }
    }
    let gap = v
        .rows
        .iter()
        .find(|r| r.offset == 8 && r.name.is_none())
        .expect("the gap after name");
    assert_eq!(0x30, gap.size);
    let len = gap
        .proposals
        .iter()
        .find(|p| p.offset == 8)
        .expect("+0x8 proposed");
    assert_eq!(4, len.size, "{len:?}");
    let mib = gap
        .proposals
        .iter()
        .find(|p| p.offset == 0xc && p.ty.is_some())
        .expect("+0xc typed from sysctlnametomib");
    assert_eq!(
        (0x2c, "mib", Some("int [11]")),
        (mib.size, mib.name.as_str(), mib.ty.as_deref())
    );
    assert!(mib.fact.contains("sysctlnametomib"), "{}", mib.fact);

    // The control: a field across the name's 8-byte read, refused at its field.
    let refused = wb
        .restructure(
            &at,
            "SysctlMibCache",
            Change::Field {
                offset: 4,
                size: 8,
                name: "across".into(),
                ty: None,
                pick: pick(0x17018),
            },
        )
        .expect_err("across the name");
    assert_eq!(Some("+0x4".to_string()), refused.field, "{refused:?}");

    // ATL-44: a field's size follows its type, as the check sizes it: the name's pointer 8, the
    // MIB's int [11] 44, the structure its 0x38. A type that does not fit the gap, int [12] (48
    // bytes from +0xc, past 0x38), is refused at its field. The control: a type this tool cannot
    // size gives none.
    let size = |t: &str| wb.field_type_size(t).expect("a size asked");
    assert_eq!(Some(8), size("const char *"));
    assert_eq!(Some(4), size("int"));
    assert_eq!(Some(0x2c), size("int [11]"));
    assert_eq!(Some(0x38), size("SysctlMibCache"));
    assert_eq!(None, size("NoSuchType"));
    let too_big = size("int [12]").expect("int [12] is sized");
    let refused = wb
        .restructure(
            &at,
            "SysctlMibCache",
            Change::Field {
                offset: 0xc,
                size: too_big,
                name: "mib".into(),
                ty: Some("int [12]".into()),
                pick: pick(mib.at),
            },
        )
        .expect_err("int [12] does not fit");
    assert_eq!(Some("+0xc".to_string()), refused.field, "{refused:?}");

    let take = |offset: u64, size: u64, name: &str, ty: &str, at_: u64| Change::Field {
        offset,
        size,
        name: name.into(),
        ty: Some(ty.into()),
        pick: pick(at_),
    };
    let started = Instant::now();
    wb.restructure(
        &at,
        "SysctlMibCache",
        take(0xc, mib.size, "mib", "int [11]", mib.at),
    )
    .expect("the MIB");
    wb.restructure(&at, "SysctlMibCache", take(8, 4, "len", "int", len.at))
        .expect("the length");
    let edits = started.elapsed();
    let started = Instant::now();
    let (c, _) = fn_16ff0(&mut wb);
    println!(
        "ATL-42: two fields taken in {edits:?}, fn_16ff0's C read again in {:?}",
        started.elapsed()
    );
    println!("{c}");
    let call = c
        .lines()
        .find(|l| l.contains("sysctlnametomib"))
        .expect("the call of sysctlnametomib");
    assert!(call.contains("g_trcmem_total.mib"), "{call}");
    assert!(c.contains("g_trcmem_total.len"), "{c}");
    assert!(!c.contains("(char *)&g_trcmem_total"), "{c}");
    let v = wb
        .image_structure(&at, "SysctlMibCache")
        .expect("the structure");
    assert_eq!(
        vec![
            (0, 8, "name", "const char *"),
            (8, 4, "len", "int"),
            (0xc, 0x2c, "mib", "int [11]")
        ],
        v.rows
            .iter()
            .map(|r| (
                r.offset,
                r.size,
                r.name.as_deref().unwrap_or("gap"),
                r.ty.as_deref().unwrap_or("")
            ))
            .collect::<Vec<_>>()
    );
    assert_eq!(0x38, v.size);
    assert!(v.faults.is_empty(), "{:?}", v.faults);
}

// --- ATL-48 -------------------------------------------------------------------------------------

/// ATL-48 on the console's own libkernel: sceKernelGetDirectMemorySize's
/// `pthread_once((pthread_once_t *)0x61568,dmem_init)`, fn_16ff0 named dmem_init first as the
/// owner has it. The constant is the global at 0x61568, from the `lea` that gives it to
/// pthread_once; its menu offers Name it… and Take dmem_init_once, whose fact says what it is
/// passed as. Taken, decomp is told the symbol and prints `&dmem_init_once`; the type its
/// parameter points to, pthread_once_t, is then proposed, and taken: `pthread_once(&dmem_init_once,
/// dmem_init)`. The controls: before the label the name proposed is fn_16ff0_once, and no type is
/// proposed before a name.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn libkernels_once_word_is_named_from_pthread_once() {
    use atlas_app::workbench::global_names::Takes;
    use atlas_app::workbench::{CodeView, Target};
    let s = Scratch::new("once-word");
    let mut wb = libkernel_reading(&s, false);
    let size = select(&mut wb, &nid("sceKernelGetDirectMemorySize"));
    let line_of = |wb: &Workbench| {
        let p = wb.decompile(&size).expect("the C");
        let i = p
            .lines
            .iter()
            .position(|l| l.text().contains("pthread_once("))
            .expect("pthread_once's line");
        (p.clone(), i)
    };
    let (p, line) = line_of(&wb);
    println!("before: {}", p.lines[line].text());
    let token = p.lines[line]
        .tokens
        .iter()
        .position(|t| t.text == "0x61568")
        .expect("the constant");
    assert_eq!(Some(0x61568), p.lines[line].tokens[token].global);
    let unlabelled = wb.global_target(&size, line, token).expect("its proposal");
    assert!(
        unlabelled.names.iter().any(|n| n.name == "fn_16ff0_once"),
        "{:?}",
        unlabelled.names
    );

    wb.commit_annotation(
        &size,
        Target::Label { address: 0x16ff0 },
        "dmem_init",
        &reading_at(0x16ff0),
    )
    .expect("labelled");
    let (p, line) = line_of(&wb);
    let text = p.lines[line].text();
    println!("labelled: {text}");
    let token = p.lines[line]
        .tokens
        .iter()
        .position(|t| t.text == "0x61568")
        .expect("the constant");
    let menu = wb
        .token_menu(&size, CodeView::C, line, token)
        .expect("a menu");
    let labels: Vec<&str> = menu.items.iter().map(|i| i.label.as_str()).collect();
    assert!(labels.contains(&"Name it…"), "{labels:?}");
    assert!(labels.contains(&"Take dmem_init_once"), "{labels:?}");
    // No type before a name: a type is given to a named scalar.
    assert!(
        labels.iter().all(|l| !l.starts_with("Take the type")),
        "{labels:?}"
    );
    let g = wb.global_target(&size, line, token).expect("its proposal");
    let once = g
        .names
        .iter()
        .find(|n| n.name == "dmem_init_once")
        .expect("dmem_init_once");
    assert!(
        once.fact
            .contains("passed to pthread_once as its argument 1")
            && once.fact.contains("the once control of dmem_init"),
        "{}",
        once.fact
    );
    let Takes::Scalar {
        at: 0x61568,
        size: bytes,
    } = once.takes
    else {
        panic!("{:?}", once.takes)
    };

    wb.commit_annotation(
        &size,
        Target::GlobalScalar {
            at: 0x61568,
            size: bytes,
            part: Part::Name,
        },
        "dmem_init_once",
        &reading_at(once.at),
    )
    .expect("named");
    let (p, line) = line_of(&wb);
    let text = p.lines[line].text();
    println!("named: {text}");
    assert!(
        text.contains("&dmem_init_once"),
        "{text}\n{:?}",
        p.annotations
    );
    let token = p.lines[line]
        .tokens
        .iter()
        .position(|t| t.text == "dmem_init_once")
        .expect("the name");
    assert_eq!(Some(0x61568), p.lines[line].tokens[token].global);
    let g = wb.global_target(&size, line, token).expect("its proposal");
    for n in &g.names {
        println!("  {} — {} ({:?})", n.name, n.fact, n.takes);
    }
    let ty = g
        .names
        .iter()
        .find(|n| matches!(n.takes, Takes::ScalarType { .. }))
        .expect("a type proposed");
    let menu = wb
        .token_menu(&size, CodeView::C, line, token)
        .expect("a menu");
    assert!(
        menu.items
            .iter()
            .any(|i| i.label == "Take the type pthread_once_t"),
        "{menu:#?}"
    );
    assert_eq!("pthread_once_t", ty.name);
    let Takes::ScalarType {
        at: 0x61568,
        size: bytes,
    } = ty.takes
    else {
        panic!("{:?}", ty.takes)
    };
    wb.commit_annotation(
        &size,
        Target::GlobalScalar {
            at: 0x61568,
            size: bytes,
            part: Part::Type,
        },
        "pthread_once_t",
        &reading_at(ty.at),
    )
    .expect("typed");
    let (p, line) = line_of(&wb);
    let text = p.lines[line].text();
    println!("typed: {text}");
    // Typed, decomp prints it as pthread_once is declared to take it: no cast.
    assert!(
        text.contains("pthread_once(&dmem_init_once,dmem_init)"),
        "{text}\n{:?}",
        p.annotations
    );
}

// --- ATL-45 -------------------------------------------------------------------------------------

/// fn_16ff0 (dmem_init) with its two MIB caches placed as trcmem_total and trcmem_avail, as ATL-40
/// places them, its C read.
fn dmem_init_placed(s: &Scratch) -> (Workbench, Shown) {
    use atlas_app::workbench::Target;
    let mut wb = libkernel_reading(s, false);
    let at = wb.shown("libkernel", "fn_16ff0").expect("fn_16ff0 shows");
    let lay = |wb: &mut Workbench, target: Target, text: &str| {
        wb.commit_annotation(&at, target, text, &reading_at(0x17018))
            .unwrap_or_else(|e| panic!("{text}: {e:?}"));
    };
    lay(
        &mut wb,
        Target::Global {
            at: 0x58040,
            size: 0x38,
        },
        "SysctlMibCache",
    );
    for (offset, size, name) in [(0, 8, "name"), (8, 4, "count"), (0xc, 0x2c, "mib")] {
        let field = Target::GlobalField {
            at: 0x58040,
            offset,
            size,
            part: Part::Name,
        };
        lay(&mut wb, field, name);
    }
    for (address, name) in [(0x58040, "trcmem_total"), (0x58078, "trcmem_avail")] {
        wb.place_instance(&at, address, "SysctlMibCache", name, 1, &split_pick())
            .expect(name);
    }
    (wb, at)
}

fn split_pick() -> serde_json::Map<String, serde_json::Value> {
    match reading_at(0x16ff0) {
        atlas_app::workbench::SourceWith::Pick(p) => p,
        _ => unreachable!(),
    }
}

/// ATL-45 on the console's own libkernel, dmem_init (fn_16ff0). The local passed to
/// sysctlnametomib lists its definitions from the instructions: trcmem_total.name loaded at 0x17018
/// and used as sysctlnametomib's first argument at 0x17070, trcmem_avail.name at 0x17094 used at
/// 0x170ff, and _getprogname()'s results, the one at 0x170d2 given to fprintf. asStack_48 lists its
/// ranges: a size_t (sysctlnametomib's size_t *), a char [32] (snprintf's buffer of 0x20) and a
/// uint64_t (ioctl's _IOR, 8 bytes). Split in one edit (the sysctl names as sysctl_name, the
/// programme names as progname, the ranges mib_len, dmem_path, dmem_info), the C declares progname
/// (decomp's split), shows sysctl_name where decomp keeps the value in no register (display only),
/// and each range by its name and declaration (display only); every line keeps its instructions.
/// The control: before, the C has none of them.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn dmem_init_s_merged_local_and_its_slot_are_split() {
    use atlas_choices::annotations::{Register, Storage};
    let s = Scratch::new("split");
    let (mut wb, at) = dmem_init_placed(&s);
    let p = wb.decompile(&at).expect("the C");
    let before: String = p.lines.iter().map(|l| l.text() + "\n").collect();
    println!("{before}");
    for name in [
        "sysctl_name",
        "progname =",
        "mib_len",
        "dmem_path",
        "dmem_info",
    ] {
        assert!(!before.contains(name), "the control: {name}");
    }
    // The local passed as sysctlnametomib's first argument.
    let storage = p
        .lines
        .iter()
        .find_map(|l| {
            let call = l.tokens.iter().position(|t| t.text == "sysctlnametomib")?;
            l.tokens[call..].iter().find_map(|t| t.local)
        })
        .expect("sysctlnametomib's first argument is a local");
    let started = Instant::now();
    let (panel, _) = wb.split_panel(&at, storage).expect("its panel");
    println!(
        "ATL-45: the panel of {} read in {:?}",
        panel.variable,
        started.elapsed()
    );
    for d in &panel.definitions {
        println!(
            "  {:#x} <- {} ({}, key {:?}, decomp {})",
            d.at, d.what, d.register, d.key, d.decomp
        );
        for u in &d.uses {
            println!("      -> {:#x} {}", u.at, u.what);
        }
    }
    let def = |at: u64| {
        panel
            .definitions
            .iter()
            .find(|d| d.at == at)
            .unwrap_or_else(|| panic!("no definition at {at:#x}: {panel:#?}"))
    };
    let used = |d: &atlas_decomp::split::Definition, at: u64, what: &str| {
        d.uses.iter().any(|u| u.at == at && u.what == what)
    };
    let total = def(0x17018);
    assert_eq!(
        ("R15", "trcmem_total.name"),
        (total.register.as_str(), total.what.as_str())
    );
    assert!(used(total, 0x17070, "sysctlnametomib arg0"), "{total:?}");
    assert!(!total.decomp, "decomp keeps it in no register: {total:?}");
    let avail = def(0x17094);
    assert_eq!("trcmem_avail.name", avail.what);
    assert!(used(avail, 0x170ff, "sysctlnametomib arg0"), "{avail:?}");
    let progname = def(0x170d2);
    assert_eq!("_getprogname()", progname.what);
    assert!(used(progname, 0x170ea, "fprintf arg2"), "{progname:?}");
    assert!(progname.decomp, "{progname:?}");

    let slot = Storage::Stack { offset: -0x48 };
    let (ranges, _) = wb.split_panel(&at, slot).expect("asStack_48's panel");
    for r in &ranges.ranges {
        println!("  {:#x}..{:#x} {:?}", r.from, r.to, r.inferred);
    }
    let types: Vec<&str> = ranges
        .ranges
        .iter()
        .map(|r| r.inferred.as_ref().map_or("", |(t, _)| t.as_str()))
        .collect();
    assert_eq!(
        vec!["size_t", "char [32]", "uint64_t"],
        types,
        "{ranges:#?}"
    );

    // The split, one edit.
    let mut parts = Vec::new();
    let mut keys = Vec::new();
    for d in &panel.definitions {
        let Some(k) = d.key else { continue };
        let name = match d.what.as_str() {
            "trcmem_total.name" | "trcmem_avail.name" => "sysctl_name",
            "_getprogname()" => "progname",
            _ => continue,
        };
        if keys.contains(&k) {
            continue;
        }
        keys.push(k);
        parts.push(atlas_app::annotations::SplitPart {
            storage: k,
            range: None,
            name: name.into(),
            ty: Some("const char *".into()),
        });
    }
    for (r, (name, ty)) in ranges.ranges.iter().zip([
        ("mib_len", "size_t"),
        ("dmem_path", "char [32]"),
        ("dmem_info", "uint64_t"),
    ]) {
        parts.push(atlas_app::annotations::SplitPart {
            storage: slot,
            range: Some((r.from, r.to)),
            name: name.into(),
            ty: Some(ty.into()),
        });
    }
    let started = Instant::now();
    let said = wb.split_local(&at, &parts, &split_pick()).expect("split");
    let p2 = wb.decompile(&at).expect("the C after");
    println!(
        "ATL-45: {said}; the C read again in {:?}",
        started.elapsed()
    );
    let after: String = p2.lines.iter().map(|l| l.text() + "\n").collect();
    println!("{after}");
    for a in &p2.annotations {
        println!("  {a}");
    }
    assert!(after.contains("progname = _getprogname()"), "{after}");
    assert!(after.contains("sysctlnametomib(sysctl_name,"), "{after}");
    assert!(after.contains(",&mib_len)"), "{after}");
    assert!(after.contains("(caddr_t)&dmem_info"), "{after}");
    assert!(after.contains("size_t mib_len;"), "{after}");
    assert!(after.contains("char dmem_path [32];"), "{after}");
    assert!(after.contains("snprintf((char *)dmem_path,0x20"), "{after}");
    assert!(
        after.contains("ioctl(") && after.contains("dmem_info"),
        "{after}"
    );
    assert_eq!(
        1,
        after.matches("progname;").count(),
        "declared once: {after}"
    );
    let shown = |name: &str| {
        p2.lines
            .iter()
            .flat_map(|l| &l.tokens)
            .filter(|t| t.text == name && t.address.is_some())
            .all(|t| t.display.is_some())
    };
    assert!(shown("sysctl_name") && shown("dmem_path"), "display only");
    // The token menu says so.
    let (line, token) = p2
        .lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| {
            l.tokens
                .iter()
                .position(|t| t.text == "dmem_path" && t.address.is_some())
                .map(|j| (i, j))
        })
        .expect("dmem_path used");
    let menu = wb
        .token_menu(&at, atlas_app::workbench::CodeView::C, line, token)
        .expect("its menu");
    assert!(menu.head.contains("display only"), "{}", menu.head);
    let refused = menu
        .items
        .iter()
        .find(|i| i.action == "split_here")
        .expect("Split here");
    assert!(
        refused.detail.contains("union type (ATL-46)"),
        "{}",
        refused.detail
    );
    // The line -> address map is the same.
    let addresses = |p: &atlas_app::code::Pseudo| -> Vec<Vec<u64>> {
        p.lines
            .iter()
            .filter(|l| !l.addresses.is_empty())
            .map(|l| l.addresses.clone())
            .collect()
    };
    assert_eq!(addresses(&p), addresses(&p2));
    let _ = Register::named("R15");
}

// --- ATL-55.4: the after-preview on libkernel ----------------------------------------------------

/// ATL-55.4: on the console's own libkernel, the after-preview of each step's proposal of the
/// first functions that have one is the result its edit makes once applied, and what a result and
/// a preview cost is said (a timing reported, not held to a bound). The control: at least one
/// preview changes the header, so the comparison is of results an edit changed.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn libkernel_s_after_previews_are_the_results_their_edits_make() {
    use atlas_api::{Atlas, Command, DiffKind, Edit};
    let store = Some(modules());
    let own = Scratch::new("libkernel_s_after_previews_are_the_results_their_edits_make");
    let inputs = Inputs::new(own.project(), modules(), support::settings());
    let mut app = atlas_app::api::App::open(inputs, store, "libkernel", "reference")
        .unwrap_or_else(|e| panic!("{e}"));
    let functions: Vec<_> = app
        .functions()
        .into_iter()
        .map(|(f, _)| f)
        .filter(|f| f.library == "libkernel")
        .collect();
    let (mut results, mut previews, mut changed) = (Vec::new(), Vec::new(), false);
    let mut taken = 0;
    for f in functions {
        if taken >= 12 {
            break;
        }
        let at = app.revision();
        let Ok(steps) = app.steps(at, &f) else {
            continue;
        };
        for take in steps.steps.iter().filter_map(|s| s.take.clone()) {
            let since = Instant::now();
            let before = app.result(at, &f).expect("a result");
            results.push(since.elapsed());
            let since = Instant::now();
            let preview = app.preview_edit(at, &take.edit).expect("a preview");
            previews.push(since.elapsed());
            assert_eq!(app.revision(), at, "a preview bumped the revision");
            changed |= preview.header.iter().any(|l| l.kind != DiffKind::Same);
            let against = app.revision();
            app.command(Command {
                against,
                edit: take.edit.clone(),
            })
            .unwrap_or_else(|r| {
                panic!(
                    "{}: the proposal {:?} is refused: {r}",
                    f.function, take.value
                )
            });
            let after = app.result(app.revision(), &f).expect("a result after");
            // ATL-56.1: the trial says what the check says now, and is checked when applied.
            let mut tried = preview.after.clone();
            assert!(tried.written.when_applied);
            tried.written = after.written.clone();
            assert_eq!(
                tried, after,
                "{}: the preview is not the result",
                f.function
            );
            let against = app.revision();
            app.command(Command {
                against,
                edit: Edit::Undo,
            })
            .expect("undone");
            assert_eq!(app.result(app.revision(), &f).expect("result"), before);
            taken += 1;
        }
    }
    let mean = |d: &[Duration]| d.iter().sum::<Duration>() / d.len().max(1) as u32;
    let most = |d: &[Duration]| d.iter().max().copied().unwrap_or_default();
    eprintln!(
        "libkernel: {taken} proposals; result {:?} mean, {:?} most; after-preview {:?} mean, {:?} most",
        mean(&results),
        most(&results),
        mean(&previews),
        most(&previews)
    );
    assert!(taken >= 3, "{taken} proposals on libkernel");
    assert!(changed, "no preview changed the header");
}

// --- ATL-55.7 -------------------------------------------------------------------------------------

/// ATL-55.7: on the console's own libkernel, the code view's preview of a local's pending name:
/// the trial of each of a few functions' first local, as Rename or retype asks it on every new
/// value, its C printing the name tried and the C shown left as it was; what a first trial, a
/// second value and the same value again cost is said (a timing reported, not held to a bound).
/// The control: the same value again is answered from the trials kept, faster than the first.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn libkernel_s_pending_local_names_are_tried_for_the_preview() {
    use atlas_api::{Atlas, Subject, TrialAsk};
    let store = Some(modules());
    let own = Scratch::new("libkernel_s_pending_local_names_are_tried_for_the_preview");
    let inputs = Inputs::new(own.project(), modules(), support::settings());
    let app = atlas_app::api::App::open(inputs, store, "libkernel", "reference")
        .unwrap_or_else(|e| panic!("{e}"));
    let functions: Vec<_> = app
        .functions()
        .into_iter()
        .map(|(f, _)| f)
        .filter(|f| f.library == "libkernel")
        .collect();
    let (mut first, mut second, mut again) = (Vec::new(), Vec::new(), Vec::new());
    for f in functions {
        if first.len() >= 6 {
            break;
        }
        let at = app.revision();
        let Ok(c) = app.function_c(at, &f) else {
            continue;
        };
        let Some(storage) = c
            .lines
            .iter()
            .flat_map(|l| &l.tokens)
            .find_map(|t| match &t.subject {
                Some(Subject::Local { storage }) => Some(storage.clone()),
                _ => None,
            })
        else {
            continue;
        };
        let Ok(form) = app.customize_form(
            at,
            &atlas_api::LocalId {
                function: f.clone(),
                storage: storage.clone(),
            },
        ) else {
            continue;
        };
        let ask = |name: &str| TrialAsk::Local {
            local: form.local.clone(),
            name: name.into(),
            ty: form.ty.clone(),
        };
        let since = Instant::now();
        let Ok(tried) = app.trial(at, &ask("atlas_tried")) else {
            continue;
        };
        first.push(since.elapsed());
        assert!(
            tried
                .iter()
                .flat_map(|l| &l.tokens)
                .any(|t| t.text == "atlas_tried"),
            "{}: the trial does not print the name tried",
            f.function
        );
        let since = Instant::now();
        app.trial(at, &ask("atlas_tried_again"))
            .expect("a second value");
        second.push(since.elapsed());
        let since = Instant::now();
        app.trial(at, &ask("atlas_tried")).expect("the same value");
        again.push(since.elapsed());
        let shown = app.function_c(at, &f).expect("the C");
        assert!(
            !shown
                .lines
                .iter()
                .flat_map(|l| &l.tokens)
                .any(|t| t.text == "atlas_tried"),
            "{}: the trial was kept",
            f.function
        );
        assert_eq!(app.revision(), at, "a trial bumped the revision");
    }
    let mean = |d: &[Duration]| d.iter().sum::<Duration>() / d.len().max(1) as u32;
    let most = |d: &[Duration]| d.iter().max().copied().unwrap_or_default();
    eprintln!(
        "libkernel: {} locals tried; a first value {:?} mean, {:?} most; another value {:?} mean, {:?} most; the same again {:?} mean",
        first.len(),
        mean(&first),
        most(&first),
        mean(&second),
        most(&second),
        mean(&again),
    );
    assert!(
        first.len() >= 3,
        "{} locals tried on libkernel",
        first.len()
    );
    assert!(mean(&again) < mean(&first), "the same value is tried again");
}

// --- ATL-59.21 ------------------------------------------------------------------------------------

/// ATL-59.21: on the console's own libkernel, Module state proposes padding for the bytes of
/// SysctlMibCache no field claims: its MIB is `int32_t [10]`, so +0x34 to +0x38 is a gap no
/// access through either instance touches, which rounds the structure up to its 56 bytes; the
/// proposal is `uint8_t [4]` under its mechanical name, its source the measurement. What the
/// table costs is said. The control: no gap the code touches is proposed padding.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn libkernel_s_sysctl_mib_cache_is_proposed_its_padding() {
    use atlas_api::{Atlas, Edit, Source, StructureAt, StructureChange};
    let own = Scratch::new("libkernel_s_sysctl_mib_cache_is_proposed_its_padding");
    sysctl_annotations(&own.0);
    let inputs = Inputs::new(own.project(), modules(), support::settings());
    let app = atlas_app::api::App::open(inputs, None, "libkernel", "reference")
        .unwrap_or_else(|e| panic!("{e}"));
    let at = app.revision();
    let function = app
        .functions()
        .into_iter()
        .map(|(f, _)| f)
        .find(|f| f.library == "libkernel")
        .expect("a function of libkernel");
    let of = StructureAt {
        function,
        name: "SysctlMibCache".into(),
    };
    let start = Instant::now();
    let s = app.image_structure(at, &of).expect("SysctlMibCache");
    let cold = start.elapsed();
    let start = Instant::now();
    app.image_structure(at, &of).expect("again");
    eprintln!(
        "libkernel's SysctlMibCache: its table {cold:?} first, {:?} again",
        start.elapsed()
    );
    assert_eq!(56, s.size);
    let padding: Vec<_> = s
        .rows
        .iter()
        .flat_map(|r| &r.proposals)
        .filter(|p| p.padding.is_some())
        .collect();
    assert_eq!(1, padding.len(), "{:#?}", s.rows);
    let p = padding[0];
    assert_eq!(
        (0x34, 4, "pad_34", Some("uint8_t [4]"), Some(8)),
        (
            p.offset,
            p.size,
            p.name.as_str(),
            p.ty.as_deref(),
            p.padding
        )
    );
    assert!(matches!(
        &p.edit,
        Edit::Restructure {
            change: StructureChange::Field {
                source: Source::Measurement { .. },
                ..
            },
            ..
        }
    ));
    for r in s.rows.iter().filter(|r| !r.accesses.is_empty()) {
        assert!(
            r.proposals.iter().all(|p| p.padding.is_none()),
            "+{:#x}",
            r.offset
        );
    }
}

/// libkernel, opened as the desktop opens it.
fn kernel_app(own: &Scratch) -> atlas_app::api::App {
    let store = Some(modules());
    let inputs = Inputs::new(own.project(), modules(), support::settings());
    atlas_app::api::App::open(inputs, store, "libkernel", "reference")
        .unwrap_or_else(|e| panic!("{e}"))
}

/// A job run to its end, and how long it ran.
fn run_job(
    app: &mut atlas_app::api::App,
    job: atlas_api::Job,
) -> (atlas_api::JobId, atlas_api::JobState, Duration) {
    use atlas_api::{Atlas, StartJob};
    let against = app.revision();
    let since = Instant::now();
    let started = app
        .start_job(StartJob { against, job })
        .unwrap_or_else(|r| panic!("{r}"));
    loop {
        let p = started.watch.progress();
        if p.state.ended() {
            return (started.id, p.state, since.elapsed());
        }
        assert!(since.elapsed() < Duration::from_secs(1800), "still running");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// ATL-59.10–59.12 on libkernel, timed (reported, not held to a bound): the summary's facts
/// with whether a call site calls each function directly; every function that touches each global
/// of its module state, each access one Module state's range lists; Find over the whole library,
/// cold (every function's C read by the job's own decomp) and warm (the C it read kept: none read
/// again). The controls: a second search reads no C, and a function the search read is shown at
/// once.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn libkernel_s_cross_references() {
    use atlas_api::{Atlas, FindAsk, Job, JobState};
    let own = Scratch::new("cross-references");
    let mut app = kernel_app(&own);
    let at = app.revision();
    let functions: Vec<_> = app
        .functions()
        .into_iter()
        .map(|(f, _)| f)
        .filter(|f| f.library == "libkernel")
        .collect();
    // The summaries: the first answer builds the image's reach, the rest read it.
    let (mut cold, mut warm, mut said) = (Vec::new(), Vec::new(), 0usize);
    for f in functions.iter().take(12) {
        let since = Instant::now();
        let Ok(s) = app.summary(at, f) else { continue };
        cold.push(since.elapsed());
        let since = Instant::now();
        app.summary(at, f).expect("again");
        warm.push(since.elapsed());
        if s.direct.is_some() {
            said += 1;
        }
    }
    assert!(
        said > 0,
        "no summary says whether its function is called directly"
    );
    eprintln!(
        "summary: first {:.1} ms, then mean {:.1} ms cold, {:.2} ms warm, over {} functions",
        cold[0].as_secs_f64() * 1e3,
        cold[1..].iter().map(Duration::as_secs_f64).sum::<f64>() * 1e3 / (cold.len() - 1) as f64,
        warm.iter().map(Duration::as_secs_f64).sum::<f64>() * 1e3 / warm.len() as f64,
        cold.len()
    );
    // ATL-59.10: every global of its module state.
    let ranges = app.module_state(at, "libkernel").expect("its module state");
    let since = Instant::now();
    let (mut listed, mut slowest) = (0usize, Duration::ZERO);
    for r in &ranges {
        let one = Instant::now();
        let t = app
            .touches(at, "libkernel", r.start)
            .unwrap_or_else(|e| panic!("{e}"));
        slowest = slowest.max(one.elapsed());
        let d = app
            .range_detail(at, "libkernel", t.start, t.end)
            .expect("its range");
        for x in t.functions.iter().flat_map(|f| &f.touches) {
            assert!(d.accesses.iter().any(|a| a.at == x.at), "{x:?}");
        }
        listed += t.functions.len();
    }
    eprintln!(
        "touches: {} globals in {:.1} ms, slowest {:.1} ms, {listed} functions listed",
        ranges.len(),
        since.elapsed().as_secs_f64() * 1e3,
        slowest.as_secs_f64() * 1e3
    );
    // ATL-59.12: cold, then warm.
    let ask = FindAsk {
        library: "libkernel".into(),
        text: "sceKernelGetCompiledSdkVersion".into(),
    };
    let (id, state, took) = run_job(
        &mut app,
        Job::Find {
            library: ask.library.clone(),
            text: ask.text.clone(),
        },
    );
    assert!(matches!(state, JobState::Succeeded { .. }), "{state:?}");
    let since = Instant::now();
    let applied = app.finish_job(id).unwrap_or_else(|r| panic!("{r}"));
    let finish = since.elapsed();
    let found = app.library_find(at, &ask).unwrap_or_else(|r| panic!("{r}"));
    eprintln!(
        "find cold: {:.1} s ({} searched, {} unread, {} matches in {} functions), finished in \
         {:.1} ms: {}",
        took.as_secs_f64(),
        found.searched,
        found.unread.len(),
        found.count(),
        found.functions.len(),
        finish.as_secs_f64() * 1e3,
        applied.message
    );
    assert!(
        !found.functions.is_empty(),
        "nothing calls it in libkernel?"
    );
    // A function the search read and the session had not: shown at once.
    let read_now = found
        .functions
        .iter()
        .map(|f| f.function.clone())
        .find(|f| !functions.iter().take(12).any(|g| g == f))
        .expect("a function the search read");
    let since = Instant::now();
    app.function_c(at, &read_now).expect("its C");
    let shown = since.elapsed();
    eprintln!(
        "its C after the search: {:.1} ms",
        shown.as_secs_f64() * 1e3
    );
    let (id, _, took) = run_job(
        &mut app,
        Job::Find {
            library: "libkernel".into(),
            text: "__stack_chk_fail".into(),
        },
    );
    let applied = app.finish_job(id).unwrap_or_else(|r| panic!("{r}"));
    eprintln!(
        "find warm: {:.2} s: {}",
        took.as_secs_f64(),
        applied.message
    );
    assert!(
        applied
            .message
            .ends_with("the C of 0 more function(s) kept"),
        "{}",
        applied.message
    );
}

/// ATL-59.15: sceKernelRename, settled at two arguments, hands rdx on to rename untouched at
/// 0x162e4 (the measured flows), and its own code never uses it: rdx is passed along, not an
/// argument. The control: with no count settled, no register is said to be no argument. Over a names entry
/// of the test's own ([`RENAME`]).
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn scekernelrename_passes_rdx_along_and_it_is_no_argument() {
    let rename = "52NcYU9+lEo";
    let s = Scratch::new("passed-along");
    s.own_names("libkernel", RENAME);
    let mut wb = libkernel_as_copied(&s, ghidra(), false);
    let shown = select(&mut wb, rename);
    let passed = wb.passed_along(&shown).expect("read");
    assert_eq!(passed.len(), 1, "{passed:?}");
    let p = &passed[0];
    assert_eq!((p.position, p.settled, p.at), (2, 2, 0x162e4), "{p:?}");
    // Control: its count not settled, as names/ without its arity says.
    let names = s.0.join("names/libkernel.yaml");
    let text = std::fs::read_to_string(&names).expect("names/");
    let unsettled: String = text
        .lines()
        .filter(|l| !(l.starts_with("  arity:") && l.contains("\"at\": \"0x162e4\"")))
        .map(|l| format!("{l}\n"))
        .collect();
    assert_ne!(text.len(), unsettled.len(), "the arity line is not there");
    std::fs::write(&names, unsettled).expect("write");
    let mut wb = libkernel_as_copied(&s, ghidra(), false);
    let shown = select(&mut wb, rename);
    assert!(wb.passed_along(&shown).expect("read").is_empty());
}

/// ATL-59.23, decision-19, on the console's libkernel: its set clockid_t, FreeBSD's CLOCK_*, is
/// written in libkernel.h after the prototypes by including `<sys/time.h>`, its names not copied,
/// and the header's asserts still hold compiled against the pinned tree. The set's view shows the
/// same line, by the generator's own code. Its cost is printed: the set's view and the header,
/// first and again. The control: a library with no set, libSceRandom, has no constants section.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn libkernel_s_constants_reach_its_header() {
    use atlas_api::Atlas;
    let own = Scratch::new("constants-header");
    own.own_names_with("libkernel", "", CLOCKID);
    let open = |library: &str| {
        let inputs = Inputs::new(own.project(), modules(), support::settings());
        atlas_app::api::App::open(inputs, None, library, "reference")
            .unwrap_or_else(|e| panic!("{e}"))
    };
    let app = open("libkernel");
    let set = |app: &atlas_app::api::App| {
        let start = Instant::now();
        let s = app
            .constant_set(app.revision(), "libkernel", "clockid_t")
            .expect("libkernel's clockid_t");
        (start.elapsed(), s)
    };
    let (cold, _) = set(&app);
    let (warm, s) = set(&app);
    assert_eq!(s.include.as_deref(), Some("<sys/time.h>"));
    assert!(
        s.header.iter().any(|l| l == "#include <sys/time.h>"),
        "{:?}",
        s.header
    );
    let header = |app: &atlas_app::api::App| {
        let start = Instant::now();
        let h = app
            .header(app.revision(), "libkernel")
            .expect("libkernel's header");
        (start.elapsed(), h)
    };
    let (first, _) = header(&app);
    let (again, h) = header(&app);
    eprintln!(
        "libkernel's clockid_t: its view {cold:?} first, {warm:?} again; the header {first:?} \
         first, {again:?} again"
    );
    let text = &h
        .files
        .iter()
        .find(|f| f.name == "libkernel.h")
        .expect("libkernel.h")
        .text;
    let section = text.find("/* --- constants").expect("a constants section");
    assert!(text[section..].contains("#include <sys/time.h>\n"));
    assert!(!text.contains("#define CLOCK_"));
    assert!(
        matches!(h.asserts, atlas_api::Asserts::Hold { .. }),
        "{:?}",
        h.asserts
    );
    let random = open("libSceRandom");
    let h = random
        .header(random.revision(), "libSceRandom")
        .expect("libSceRandom's header");
    assert!(
        h.files.iter().all(|f| !f.text.contains("--- constants")),
        "control"
    );
}

// --- ATL-59.20, decision-18 -----------------------------------------------------------------------

/// decision-18 on the console's own libkernel, measured here from the store (callee side, a few
/// seconds) since the reference's measured/ predates return layouts: get_module_info_list
/// (wwyXc68wvnA) hands out 0x58208, inside the candidate range 0x581f0..0x58238, so the file holds
/// `libkernel:wwyXc68wvnA:ret` and validates; Module state says so of that range. Moving it is
/// refused while nothing is laid at 0x58208 (the control), and with a structure laid there it is
/// offered under that structure's name, the function named by the name its NID hashes from. Named
/// over the layout, it is opaque: the image's code reads past its writes, so no size is measured,
/// the rule an argument's layout is held to.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn libkernel_s_get_module_info_list_hands_out_a_return_layout() {
    use atlas_app::workbench::Target;
    let s = Scratch::new("returned");
    own_annotations(&s.0, serde_json::json!({}));
    let image = modules().join("ps4/firmware/11.00/system/common/lib/libkernel.sprx");
    let options = atlas_measure::ingest::Options {
        library: "libkernel".into(),
        firmware: Some("11.00".into()),
        source_path: Some("/system/common/lib/libkernel.sprx".into()),
        ..Default::default()
    };
    let started = Instant::now();
    let doc = atlas_measure::ingest::ingest(&image, &options).expect("libkernel measures");
    eprintln!(
        "libkernel measured, callee side, in {:?}",
        started.elapsed()
    );
    assert!(atlas_format::validate::check_value(&doc, true).is_empty());
    let key = "libkernel:wwyXc68wvnA:ret";
    assert_eq!(doc["structures"][key]["handed_out"]["address"], "0x58208");
    std::fs::create_dir_all(s.0.join("measured")).expect("mkdir");
    let measured = s.0.join("measured/ps4/libkernel");
    support::ime::write_doc(&measured, &doc);

    let path = NamesPath::new(s.names("libkernel")).expect("a names path");
    let session = Session::open(path, &measured)
        .expect("opens")
        .with_tools(support::tools().clone())
        .with_external(&root().join("external/ps4libdoc"))
        .expect("external/ps4libdoc reads")
        .with_annotations(&s.0.join("annotations"))
        .expect("annotations/");
    let code = Code::open(&modules(), session.measured()).with_ghidra(ghidra());
    let mut wb = Workbench::new(session).with_code(code);
    let started = Instant::now();
    let ranges = wb.session.module_ranges();
    let listed = started.elapsed();
    let started = Instant::now();
    let _ = wb.session.returned_of(0x581f0, 0x58238);
    eprintln!(
        "libkernel: {} ranges listed in {listed:?}, a range's move asked in {:?}",
        ranges.len(),
        started.elapsed()
    );
    assert!(ranges.iter().any(|r| r.start == 0x581f0 && r.api));
    let returned = wb
        .session
        .returned_of(0x581f0, 0x58238)
        .expect("the range is handed out");
    assert_eq!(
        (key, 0x58208, None, false),
        (
            returned.layout.as_str(),
            returned.address,
            returned.structure.as_deref(),
            returned.unnamed
        )
    );
    let refused = wb.session.moving(key).expect_err("nothing is laid there");
    assert!(
        refused.contains("no structure of the image is laid"),
        "{refused}"
    );

    let at = wb.shown("libkernel", "wwyXc68wvnA").expect("it shows");
    wb.commit_annotation(
        &at,
        Target::Global {
            at: 0x58208,
            size: 0x30,
        },
        "ModuleInfoList",
        &reading_at(0x58208),
    )
    .unwrap_or_else(|e| panic!("laid: {e:?}"));
    let moving = wb.session.moving(key).expect("it moves");
    assert_eq!("ModuleInfoList", moving.name);
    assert_eq!(
        Some("get_module_info_list"),
        moving.function_name.as_deref()
    );
    wb.session
        .name_structure(key, &moving.name)
        .expect("named over the layout");
    let i = wb.session.structure_entry(key).expect("bound");
    assert_eq!(
        Some(&json!(true)),
        wb.session.names()["structures"][i].get("opaque")
    );
}

/// ATL-66.2: each dump of the store, read as `store add-firmware` reads a dump before it copies it,
/// says the platform and the firmware it is filed under: PS4 11.00 and PS5 7.00 by the rows of the
/// firmware table. The control: against a table without those rows the platform is still read, the
/// firmware is not, and a note says what the images carry.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn each_dump_of_the_store_reads_as_the_platform_and_firmware_it_is_filed_under() {
    use atlas_app::commands::store::{read_dump, read_dump_in};
    let store = modules();
    for (platform, firmware) in [("ps4", "11.00"), ("ps5", "7.00")] {
        let dump = store.join(platform).join("firmware").join(firmware);
        assert!(dump.is_dir(), "{}: not in the store", dump.display());
        let (keep, _) = atlas_project::Store::select(&dump, false).expect("selected");
        let read = read_dump(&dump, &keep).expect("read");
        eprintln!("{platform} {firmware}: {:?}", read.notes);
        assert_eq!(platform, read.platform, "{}", dump.display());
        assert_eq!(Some(firmware), read.firmware.as_deref(), "{:?}", read.notes);
        let bare = read_dump_in(&[], &dump, &keep).expect("read");
        assert_eq!((platform, None), (bare.platform.as_str(), bare.firmware));
        assert!(
            bare.notes
                .iter()
                .any(|n| n.contains("which no row of the firmware table")),
            "{:?}",
            bare.notes
        );
    }
}

/// ATL-66.5 on the owner's store (read only): a new project made for PS5 7.00 lists the store's PS5
/// libraries as not measured yet, libkernel among them, every image of ps5/firmware/7.00 read by the
/// PS5 reader, and nothing of the person's configuration read or written (the home is the test's).
/// The control: a PS4 11.00 project over the same store lists PS4's, which are not PS5's.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn a_new_ps5_project_lists_the_store_s_ps5_libraries_as_not_measured_yet() {
    use atlas_api::{NewProject, Projects};
    let store = std::env::var_os("ORBATLAS_STORE")
        .map(PathBuf::from)
        .expect("this test reads the store: set ORBATLAS_STORE (cargo xtask store-tests)");
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    std::fs::create_dir_all(&dir).expect("mkdir");
    let locator = atlas_app::commands::Locator {
        home: Some(dir.join("home")),
        store_var: None,
    };
    let mut projects =
        atlas_app::projects::AppProjects::new(locator, Ok(support::settings()), &dir);
    let made = |projects: &mut atlas_app::projects::AppProjects, root: &str, p: &str, f: &str| {
        let t = Instant::now();
        let a = projects
            .create(&NewProject {
                root: root.into(),
                store: Some(store.display().to_string()),
                platform: p.into(),
                firmware: Some(f.into()),
            })
            .unwrap_or_else(|r| panic!("{r}"));
        let p = a.project(a.revision()).unwrap_or_else(|r| panic!("{r}"));
        println!("{root}: made and answered in {:?}", t.elapsed());
        let t = Instant::now();
        a.project(a.revision()).expect("again");
        println!("{root}: project again in {:?}", t.elapsed());
        p
    };
    let five = made(&mut projects, "five", "ps5", "7.00");
    assert_eq!(
        (five.platform.as_str(), five.firmware.as_deref()),
        ("ps5", Some("7.00"))
    );
    assert!(five.libraries.is_empty());
    assert!(
        five.unmeasured.contains(&"libkernel".to_string()),
        "{} libraries: {:?}",
        five.unmeasured.len(),
        five.unmeasured
    );
    println!("PS5 7.00: {} libraries in the store", five.unmeasured.len());
    let four = made(&mut projects, "four", "ps4", "11.00");
    assert!(!four.unmeasured.is_empty());
    assert_ne!(four.unmeasured, five.unmeasured, "PS5's are PS4's");
    std::fs::remove_dir_all(&dir).ok();
}

/// ATL-66.5 on the owner's store (read only) and a scratch copy of the reference: one project
/// holds PS4 11.00 and, joined, PS5 7.00. The session switches to PS5 and back; on PS5 the store's
/// PS5 libraries are listed, libkernel among them, nothing measured; on PS4 a libkernel function's
/// side on PS5 is the store's PS5 images' (exported there, not measured yet), and the queue is
/// narrowed by where each NID is exported. The control: before PS5 joins, there is no PS5 to
/// select and every function is on PS4 alone. PS5 joins unmeasured whatever the reference holds of
/// it: its measured/ps5 and names/ps5 are not copied.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn one_project_holds_ps4_and_ps5_and_switches_between_them() {
    use atlas_api::{
        Atlas, Configure, ListQuery, OnPlatforms, OtherIs, ProjectChange, Select, Selection,
    };
    let store = modules();
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let project = dir.join("project");
    std::fs::create_dir_all(&project).expect("mkdir");
    for d in [
        "annotations",
        "external",
        "hardware",
        "measured",
        "names",
        "sets",
    ] {
        let status = std::process::Command::new("cp")
            .arg("-R")
            .arg(root().join(d))
            .arg(&project)
            .status()
            .expect("cp");
        assert!(status.success(), "{d} not copied");
    }
    // PS5 joins unmeasured: what the reference measures and names of it is taken out of the copy.
    for d in ["measured/ps5", "names/ps5"] {
        std::fs::remove_dir_all(project.join(d)).ok();
        assert!(!project.join(d).exists(), "{d} left");
    }
    let mut p = atlas_project::Project::create(
        &project,
        atlas_project::Tool {
            commit: "0".repeat(40),
            measuring_digest: atlas_app::commands::project::running().measuring_digest,
        },
    )
    .expect("a project");
    p.file.store.needs = vec!["ps4/firmware/11.00".into()];
    p.save().expect("saved");
    let locator = atlas_app::commands::Locator {
        home: Some(dir.join("home")),
        store_var: Some(store.into_os_string()),
    };
    let mut a = atlas_app::commands::project::open(
        &project,
        Some("libkernel"),
        &locator,
        Ok(support::settings()),
    )
    .unwrap_or_else(|e| panic!("{e}"))
    .app;
    let select = |a: &mut atlas_app::api::App, platform: &str| {
        let against = a.revision();
        let t = Instant::now();
        let r = a.select(Select {
            against,
            selection: Selection {
                platform: platform.into(),
            },
        });
        println!("select {platform}: {:?}", t.elapsed());
        r
    };
    let list = |a: &atlas_app::api::App, on: Option<OnPlatforms>| {
        let t = Instant::now();
        let q = ListQuery {
            on: on.clone(),
            ..ListQuery::of("libkernel")
        };
        let n: usize = a
            .function_list(a.revision(), &q)
            .unwrap_or_else(|r| panic!("{r}"))
            .groups
            .iter()
            .map(|g| g.rows.len())
            .sum();
        println!("function_list {on:?}: {n} rows in {:?}", t.elapsed());
        n
    };
    // Control: PS5 not joined yet.
    assert!(select(&mut a, "ps5").is_err());
    let every = list(&a, None);
    assert_eq!(list(&a, Some(OnPlatforms::Both)), every);
    // PS5 7.00 joins.
    let against = a.revision();
    a.configure(Configure {
        against,
        change: ProjectChange::Firmware {
            platform: "ps5".into(),
            firmware: "7.00".into(),
        },
    })
    .unwrap_or_else(|r| panic!("{r}"));
    let t = Instant::now();
    let p = a.project(a.revision()).expect("project");
    println!("project: {:?}", t.elapsed());
    assert_eq!(p.platforms.len(), 2, "{:?}", p.platforms);
    // Where each libkernel NID is: PS4's cold, then warm.
    let both = list(&a, Some(OnPlatforms::Both));
    let alone = list(
        &a,
        Some(OnPlatforms::Only {
            platform: "ps4".into(),
        }),
    );
    list(&a, Some(OnPlatforms::Both));
    assert!(both > 1000, "{both} of libkernel's functions on both");
    assert_eq!(both + alone, every);
    let f = a
        .functions()
        .into_iter()
        .map(|(f, _)| f)
        .find(|f| {
            a.other_sides(a.revision(), f)
                .is_ok_and(|s| s.iter().any(|x| x.is == OtherIs::NotMeasured))
        })
        .expect("a libkernel function exported on PS5");
    let t = Instant::now();
    a.other_sides(a.revision(), &f).expect("sides");
    println!("other_sides warm: {:?}", t.elapsed());
    // On PS5: its libraries of the store, nothing measured.
    select(&mut a, "ps5").unwrap_or_else(|r| panic!("{r}"));
    let t = Instant::now();
    let p = a.project(a.revision()).expect("project");
    println!("project on PS5 cold: {:?}", t.elapsed());
    assert_eq!(
        (p.platform.as_str(), p.firmware.as_deref()),
        ("ps5", Some("7.00"))
    );
    assert!(p.libraries.is_empty());
    assert!(p.unmeasured.contains(&"libkernel".to_string()));
    assert!(a.functions().is_empty());
    // And back.
    select(&mut a, "ps4").unwrap_or_else(|r| panic!("{r}"));
    assert!(!a.functions().is_empty(), "PS4's functions are not back");
    assert_eq!(a.project(a.revision()).expect("project").platform, "ps4");
    std::fs::remove_dir_all(&dir).ok();
}

// --- ATL-90: constants by their names -----------------------------------------------------------

/// libSceImeDialog's names entries and a set of its status, WRITTEN FOR THE TESTS (invented names,
/// decision-22): sceImeDialogGetStatus returns the set, sceImeDialogTerm an int32_t.
fn ime_dialog_names(set: bool) -> (&'static str, String) {
    let reading = |at: &str| {
        format!(
            "[{{\"for\": [\"returns\"], \"kind\": \"reading\", \"image\": \"libSceImeDialog.sprx\", \
             \"at\": \"{at}\"}}]"
        )
    };
    let returns = if set { "TestDialogStatus" } else { "int32_t" };
    let functions = format!(
        "- function: \"sceImeDialogGetStatus\"\n  returns: \"{returns}\"\n  params: []\n  sources: \
         {}\n- function: \"sceImeDialogTerm\"\n  returns: \"int32_t\"\n  params: []\n  sources: {}\n",
        reading("0x2370"),
        reading("0x2700")
    );
    let rest = if set {
        "\nconstants:\n- set: \"TestDialogStatus\"\n  kind: \"enum\"\n  base: \"int32_t\"\n  values:\n  \
         - {\"value\": 0, \"name\": \"TEST_DIALOG_NONE\"}\n  - {\"value\": 1, \"name\": \
         \"TEST_DIALOG_RUNNING\"}\n  - {\"value\": 2, \"name\": \"TEST_DIALOG_FINISHED\"}\n"
    } else {
        ""
    };
    (Box::leak(functions.into_boxed_str()), rest.to_string())
}

/// The C of `function` of libSceImeDialog, as the application reads it over the test's own names,
/// timed cold (the image opened, decomp started, the store's assemblies read) and warm.
fn ime_dialog_c(s: &Scratch, set: bool, function: &str) -> (String, Duration, Duration) {
    let (functions, rest) = ime_dialog_names(set);
    let names = s.own_names_with("libSceImeDialog", functions, &rest);
    let inputs = Inputs::new(s.project(), modules(), support::settings());
    let mut wb = launch::open(
        &names,
        &root().join("measured/ps4/libSceImeDialog"),
        &inputs,
    )
    .expect("opens");
    let at = wb.shown("libSceImeDialog", &nid(function)).expect("listed");
    let start = Instant::now();
    wb.decompile(&at).expect("the C");
    let cold = start.elapsed();
    let start = Instant::now();
    wb.decompile(&at).expect("the C");
    let warm = start.elapsed();
    (shown(&wb, &at, 0), cold, warm)
}

/// ATL-90 on the console's own libSceImeDialog: sceImeDialogTerm's error code reads by the name
/// the store's shell assemblies give it, whatever that name is (read here from the store, never
/// written in a test), and a set of the test's own, told decomp as an enum of its base's size,
/// names what sceImeDialogGetStatus returns with no cast to the base. The controls: the
/// assemblies' table names the code (so the name is not the test's), and without the set the
/// numbers stay.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn libsceimedialog_reads_its_error_code_and_its_status_by_their_names() {
    let table = atlas_choices::error_codes::ErrorCodes::read(&modules().join("ps4/firmware/11.00"));
    let code = table
        .get(0x80bc_0107)
        .expect("the store's assemblies name 0x80bc0107");
    assert!(
        code.from.starts_with("Sce.Vsh.Common.ErrorCode in "),
        "{}",
        code.from
    );

    let s = Scratch::new("ime-dialog-named");
    let (term, cold, warm) = ime_dialog_c(&s, false, "sceImeDialogTerm");
    eprintln!("sceImeDialogTerm: the C cold in {cold:?}, warm in {warm:?}");
    assert!(term.contains(&format!("= {};", code.name)), "{term}");
    assert!(!term.contains("0x80bc0107"), "{term}");

    let (status, ..) = ime_dialog_c(&s, true, "sceImeDialogGetStatus");
    assert!(
        status.contains("TestDialogStatus sceImeDialogGetStatus"),
        "{status}"
    );
    assert!(status.contains("= TEST_DIALOG_FINISHED;"), "{status}");
    assert!(status.contains("return TVar"), "{status}");
    assert!(!status.contains("TEST_DIALOG_FINISHED|"), "{status}");
    let (plain, ..) = ime_dialog_c(&s, false, "sceImeDialogGetStatus");
    assert!(!plain.contains("TEST_DIALOG"), "{plain}");
}

/// atl-107.93: every assembly of the system that holds metadata is read, and a field of a type has
/// one number there, once the types around a type are told apart. The control is the same without
/// them. Integers of every width are among them.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn every_constant_of_the_systems_assemblies_is_read_under_one_name() {
    use atlas_choices::{cil, error_codes::LIBRARY_DIRS};
    for firmware in ["ps4/firmware/11.00", "ps5/firmware/13.60"] {
        let (mut files, mut constants, mut alike) = (0, 0, [0, 0]);
        let mut widths = std::collections::BTreeSet::new();
        for dir in LIBRARY_DIRS {
            let entries = std::fs::read_dir(modules().join(firmware).join(dir));
            for entry in entries.into_iter().flatten().flatten() {
                let path = entry.path();
                if !path.to_string_lossy().ends_with(".dll.sprx") {
                    continue;
                }
                let read = cil::constants(&std::fs::read(&path).expect("a file"));
                let read = read.unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                files += 1;
                constants += read.len();
                let mut numbers = [(); 2].map(|()| std::collections::BTreeMap::new());
                for c in &read {
                    widths.insert((c.integer.bytes, c.integer.signed));
                    for (i, ty) in [c.path(), c.full_type()].into_iter().enumerate() {
                        let first = numbers[i].entry((ty, &c.name)).or_insert(c.value);
                        alike[i] += usize::from(*first != c.value);
                    }
                }
            }
        }
        eprintln!("{firmware}: {files} assemblies, {constants} constants, {alike:?} alike");
        assert!(files > 100 && constants > 10_000, "{firmware}");
        assert_eq!(alike[0], 0, "{firmware}");
        assert!(alike[1] > 0, "{firmware}");
        assert_eq!(
            widths.into_iter().collect::<Vec<_>>(),
            [1, 2, 4, 8].map(|n| [(n, false), (n, true)]).concat()
        );
    }
}

/// ATL-102: on-demand sites agree with measured counts; an absent number has no importer.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn syscall_importers_match_the_measured_counts() {
    let locator = atlas_app::commands::Locator {
        home: None,
        store_var: Some(modules().into_os_string()),
    };
    for platform in ["ps4", "ps5"] {
        let (lines, faults) = atlas_app::commands::kernel::report(&root(), platform, 612, &locator)
            .expect("the measured syscall report reads");
        assert!(faults.is_empty(), "{platform}: {faults:?}");
        assert!(
            lines.iter().any(|l| l.starts_with("importer ")),
            "{platform}: {lines:?}"
        );
        assert!(
            lines.iter().any(|l| l.contains("  site ")),
            "{platform}: {lines:?}"
        );
        let (control, faults) =
            atlas_app::commands::kernel::report(&root(), platform, u64::MAX, &locator)
                .expect("an absent number reads");
        assert!(faults.is_empty());
        assert_eq!(control.len(), 1);
    }
}

/// ATL-46: the address-taken slot is one union in decomp, with the path used by snprintf/open
/// and the counter used by the counting loop. The control is the same function before typing.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn dmem_init_s_stack_slot_reads_as_union_members() {
    use atlas_app::workbench::{structures::Change, Target};
    use atlas_choices::annotations::Storage;
    let s = Scratch::new("slot-union");
    let (mut wb, at) = dmem_init_placed(&s);
    let plain = wb.decompile(&at).expect("the C");
    let before = plain
        .lines
        .iter()
        .map(|l| l.text() + "\n")
        .collect::<String>();
    assert!(!before.contains("asStack_48.path") && !before.contains("asStack_48.count"));
    wb.commit_annotation(
        &at,
        Target::Structure { size: 32 },
        "DmemScratch",
        &reading_at(0x16ff0),
    )
    .expect("a type");
    wb.restructure(&at, "DmemScratch", Change::Kind { union: true })
        .expect("union");
    for (name, ty, size) in [
        ("count", "size_t", 8),
        ("path", "char [32]", 32),
        ("size", "uint64_t", 8),
    ] {
        wb.restructure(
            &at,
            "DmemScratch",
            Change::Member {
                old_name: None,
                name: name.into(),
                size,
                ty: Some(ty.into()),
                pick: split_pick(),
            },
        )
        .expect("member");
    }
    let storage = Storage::Stack { offset: -0x48 };
    for (part, text) in [
        (Part::Name, "asStack_48"),
        (Part::Type, "union DmemScratch"),
    ] {
        wb.commit_annotation(
            &at,
            Target::Local {
                function: 0x16ff0,
                storage,
                part,
            },
            text,
            &reading_at(0x16ff0),
        )
        .expect("typed local");
    }
    let after = wb.decompile(&at).expect("the C after");
    let lines = after.lines.iter().map(|l| l.text()).collect::<Vec<_>>();
    for call in ["snprintf(", "open("] {
        assert!(
            lines
                .iter()
                .any(|l| l.contains(call) && l.contains("asStack_48.path")),
            "{lines:#?}"
        );
    }
    assert!(
        lines.windows(3).any(|w| w[0].contains(" += 1;")
            && w[1].contains("asStack_48.count =")
            && w[2].contains("strchr(")),
        "{lines:#?}"
    );
    assert_eq!(
        1,
        lines
            .iter()
            .filter(|l| l.trim() == "DmemScratch asStack_48;")
            .count()
    );
}

/// Header's cold and cached costs on libkernel. The control opens another library and never
/// receives libkernel's declarations. Report timings, with no machine-specific bound.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn libkernel_header_evidence_cost() {
    use atlas_api::Atlas;
    let own = Scratch::new("libkernel_header_evidence_cost");
    own.own_names("libkernel", &format!("{MUNMAP}{RENAME}"));
    own.names("libSceRandom");
    let app = kernel_app(&own);
    let start = Instant::now();
    let header = app
        .header(app.revision(), "libkernel")
        .expect("libkernel header");
    let cold = start.elapsed();
    let start = Instant::now();
    let again = app
        .header(app.revision(), "libkernel")
        .expect("cached header");
    let warm = start.elapsed();
    let start = Instant::now();
    for _ in 0..1000 {
        std::hint::black_box(
            app.header(app.revision(), "libkernel")
                .expect("cached header"),
        );
    }
    let average = start.elapsed() / 1000;
    eprintln!("libkernel Header: cached average over 1000 calls {average:?}");

    assert!(!header.declarations.is_empty());
    assert_eq!(header, again);
    for (first, cached) in header.declarations.iter().zip(&again.declarations) {
        assert!(std::sync::Arc::ptr_eq(&first.evidence, &cached.evidence));
        assert!(!std::sync::Arc::ptr_eq(
            &first.evidence,
            &std::sync::Arc::new((*first.evidence).clone())
        ));
    }
    let other = app
        .header(app.revision(), "libSceRandom")
        .expect("other header");
    assert_ne!(header.library, other.library);
    assert_ne!(header.files, other.files);
    eprintln!(
        "libkernel Header: cold {cold:?}, cached {warm:?}, {} declarations",
        header.declarations.len()
    );
    let recorded = serde_json::to_value(&header).expect("header facts serialize");
    assert!(
        recorded["declarations"]
            .as_array()
            .expect("declarations")
            .iter()
            .any(|d| d["evidence"].as_array().is_some_and(|e| !e.is_empty())),
        "no declaration carries evidence"
    );
}

/// ATL-59.8: pending global, split and individual value names on libkernel. Timings are reported,
/// never held to a bound; the unchanged C is the control, and Apply must produce the trial's C.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn libkernel_s_pending_global_split_and_value_names_are_tried() {
    use atlas_api::{Atlas, Command, Edit, FunctionId, LocalId, Source, Storage, TrialAsk};
    let own = Scratch::new("pending-global-split-value");
    std::fs::create_dir_all(own.0.join("annotations")).expect("annotations");
    let inputs = Inputs::new(own.project(), modules(), support::settings());
    let mut app = atlas_app::api::App::open(inputs, Some(modules()), "libkernel", "reference")
        .unwrap_or_else(|e| panic!("{e}"));
    let direct = FunctionId::base("libkernel", nid("sceKernelGetDirectMemorySize"));
    let init = FunctionId::base("libkernel", "fn_16ff0");
    let source = Source::Reading {
        corpus: None,
        image: "libkernel.sprx".into(),
        at: "0x16ff0".into(),
    };
    let global = Edit::Batch {
        edits: vec![Edit::GlobalVariable {
            function: direct.clone(),
            at: 0x61578,
            size: 8,
            name: "atlas_pending_global".into(),
            ty: None,
            source: source.clone(),
            structure: None,
        }],
    };
    let at = app.revision();
    let panel = app
        .split_panel(
            at,
            &LocalId {
                function: init.clone(),
                storage: Storage::Stack {
                    offset: "-0x48".into(),
                },
            },
        )
        .expect("slot ranges");
    assert!(panel.ranges.len() >= 2, "the slot has several lifetimes");
    let split = Edit::SplitLocal {
        function: init.clone(),
        source: source.clone(),
        parts: panel
            .ranges
            .iter()
            .enumerate()
            .map(|(i, r)| atlas_api::SplitPart {
                storage: panel.local.storage.clone(),
                range: Some((r.from, r.to)),
                name: format!("atlas_pending_slot_{i}"),
                ty: r.inferred.as_ref().map(|(t, _)| t.clone()),
            })
            .collect(),
    };
    let c = app.function_c(at, &init).expect("init C");
    let value = c
        .values
        .iter()
        .find(|v| v.storage.is_some())
        .expect("a merged value");
    let value = Edit::Value {
        function: init.clone(),
        storage: value.storage.clone().unwrap(),
        name: "atlas_pending_value".into(),
        source,
    };
    for (kind, function, edit, name) in [
        ("global", direct, global, "atlas_pending_global"),
        ("split", init.clone(), split, "atlas_pending_slot_0"),
        ("value", init, value, "atlas_pending_value"),
    ] {
        let at = app.revision();
        let since = Instant::now();
        let before = app.function_c(at, &function).expect("before");
        let read = since.elapsed();
        let history = app.history(at).expect("history");
        let unsaved = app.unsaved(at).expect("unsaved");
        let ask = TrialAsk::Edits {
            function: function.clone(),
            edit: Box::new(edit.clone()),
        };
        let since = Instant::now();
        let tried = app.trial(at, &ask).expect("trial");
        let first = since.elapsed();
        let since = Instant::now();
        assert_eq!(app.trial(at, &ask).expect("same trial"), tried);
        let again = since.elapsed();
        assert!(
            tried.iter().flat_map(|l| &l.tokens).any(|t| t.text == name),
            "{kind}: the pending name is absent"
        );
        assert!(
            !before
                .lines
                .iter()
                .flat_map(|l| &l.tokens)
                .any(|t| t.text == name),
            "control already named"
        );
        assert_eq!(app.function_c(at, &function).expect("unchanged"), before);
        assert_eq!(app.revision(), at);
        assert_eq!(app.history(at).expect("history"), history);
        assert_eq!(app.unsaved(at).expect("unsaved"), unsaved);
        eprintln!(
            "ATL-59.8 libkernel {kind}: C {read:?}, first trial {first:?}, same again {again:?}"
        );
        app.command(Command { against: at, edit }).expect("apply");
        assert_eq!(
            app.function_c(app.revision(), &function)
                .expect("applied")
                .lines,
            tried
        );
        app.command(Command {
            against: app.revision(),
            edit: Edit::Undo,
        })
        .expect("undo");
        let undone = app.function_c(app.revision(), &function).expect("undone");
        assert!(
            !undone
                .lines
                .iter()
                .flat_map(|l| &l.tokens)
                .any(|t| t.text == name),
            "Undo kept the pending name"
        );
        assert_eq!(
            app.unsaved(app.revision()).expect("undo restored edits"),
            unsaved
        );
    }
}

/// Queue conflicts on libkernel's measurement, with names written here. Removing the short
/// list removes the fault; report the cold and cached query costs without a machine bound.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn libkernel_queue_conflict_facts_cost() {
    use atlas_api::{ArgumentBound, ArgumentClass, Atlas, ListQuery};
    let own = Scratch::new("libkernel_queue_conflict_facts_cost");
    own.own_names("libkernel", &format!("{MUNMAP}  params: []\n"));
    let app = kernel_app(&own);
    let query = ListQuery::of("libkernel");
    let start = Instant::now();
    let list = app.function_list(app.revision(), &query).expect("queue");
    let cold = start.elapsed();
    let start = Instant::now();
    let again = app
        .function_list(app.revision(), &query)
        .expect("cached queue");
    let warm = start.elapsed();
    assert_eq!(list, again);
    let row = list
        .groups
        .iter()
        .flat_map(|g| &g.rows)
        .find(|r| r.function.function == nid("sceKernelMunmap"))
        .expect("munmap");
    let conflict = row.conflict.as_ref().expect("short list conflict");
    assert_eq!(conflict.code, "fewer-than-the-floor");
    let facts = conflict.arguments.as_ref().expect("typed counts");
    assert_eq!(
        (facts.class, facts.entered, facts.bound),
        (ArgumentClass::Integer, 0, ArgumentBound::Minimum)
    );
    assert!(facts.measured > 0);
    own.own_names("libkernel", MUNMAP);
    let control = kernel_app(&own);
    let list = control
        .function_list(control.revision(), &query)
        .expect("control queue");
    let row = list
        .groups
        .iter()
        .flat_map(|g| &g.rows)
        .find(|r| r.function.function == nid("sceKernelMunmap"))
        .unwrap();
    assert!(row.conflict.is_none());
    eprintln!(
        "libkernel queue conflict facts: cold {cold:?}, cached {warm:?}, {} rows",
        list.groups.iter().map(|g| g.rows.len()).sum::<usize>()
    );
}

/// The saved reasons in committed reference annotations are checked only after decompiling
/// their exact platform, firmware and image. The store and reference stay read only; the control plants
/// an orphan in a private copy and asks the identical Atlas::reading path to diagnose it.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn reference_variable_reading_reasons_still_mean_the_current_c() {
    use atlas_api::{Atlas, ReadingOpenStatus};
    use atlas_app::api::App;
    use atlas_testkit::reference;
    let store = modules(); // Required even when the reference currently has no variable reasons.
    let mut failures = Vec::new();
    let mut unverified = 0;
    let mut control = None;
    let files = reference::files(&reference::listed("annotations"));
    for (path, bytes) in files {
        if !path.ends_with(".yaml") {
            continue;
        }
        let doc = atlas_choices::annotations::read(std::str::from_utf8(&bytes).unwrap()).unwrap();
        let functions: std::collections::BTreeSet<_> = doc
            .get("reading_open")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .filter(|e| e["item"].as_str().is_some_and(atlas_api::can_leave))
            .filter_map(|e| {
                e["function"]
                    .as_str()
                    .and_then(atlas_format::conventions::address)
            })
            .collect();
        if functions.is_empty() {
            continue;
        }
        let parts: Vec<_> = path.split('/').collect();
        assert_eq!(parts.len(), 4, "annotation platform/firmware/file: {path}");
        let (platform, firmware) = (parts[1], parts[2]);
        let mut inputs = Inputs::new(root(), &store, support::settings());
        inputs.platform = Some(platform.into());
        inputs.firmware = Some(firmware.into());
        let app = App::opened(
            inputs.clone(),
            Some(store.clone()),
            None,
            "reference reading reasons",
        )
        .unwrap();
        let libraries = doc
            .get("library")
            .and_then(serde_json::Value::as_str)
            .map(|s| vec![s.to_string()])
            .unwrap_or_else(|| {
                atlas_format::layout::libraries(&root().join("measured").join(platform))
            });
        let image = doc["image"]["path"]
            .as_str()
            .and_then(|path| path.rsplit('/').next())
            .expect("an exact annotation image, measured by its filename");
        for address in functions {
            let mut answer = None;
            let mut unavailable = Vec::new();
            for library in &libraries {
                let result = app
                    .call_sites_at(app.revision(), library, Some(image), address)
                    .and_then(|sites| {
                        app.reading(app.revision(), &sites.function)
                            .map(|read| (sites.function, read))
                    });
                match result {
                    Ok(found) => {
                        answer = Some(found);
                        break;
                    }
                    Err(why) => unavailable.push(format!("{library}: {why:?}")),
                }
            }
            let Some((id, read)) = answer else {
                failures.push(format!(
                    "{path} {address:#x}: C unavailable: {}",
                    unavailable.join("; ")
                ));
                continue;
            };
            assert_eq!(
                read.address, address,
                "{path}: a reason must name a function start"
            );
            for entry in doc["reading_open"].as_array().unwrap().iter().filter(|e| {
                e["function"]
                    .as_str()
                    .and_then(atlas_format::conventions::address)
                    == Some(address)
                    && e["item"]
                        .as_str()
                        .is_some_and(|s| s.starts_with("variable:"))
            }) {
                assert!(
                    // Under its own key, or followed to its variable's name of now.
                    read.items.iter().any(|i| {
                        Some(i.key.as_str()) == entry["item"].as_str()
                            || i.left_open.as_deref() == entry["reason"].as_str()
                    }),
                    "{path}: the exact annotation document was not retained by reading"
                );
            }
            for item in &read.items {
                if let Some(stale) = &item.stale {
                    // Saved before fingerprints: next_function returns the function for it.
                    if stale.status == ReadingOpenStatus::Unverified {
                        unverified += 1;
                        continue;
                    }
                    failures.push(format!(
                        "{path} {address:#x} {}: {}",
                        item.key,
                        stale.status.words()
                    ));
                }
            }
            if control.is_none() {
                control = Some((path.clone(), doc.clone(), inputs.clone(), id, read.address));
            }
        }
    }
    // Straight to stderr: a passing test's println! is captured, and this count is to be read.
    std::io::Write::write_all(
        &mut std::io::stderr(),
        format!("{unverified} variable reasons without a fingerprint, still to be saved again\n")
            .as_bytes(),
    )
    .unwrap();
    // The audit may have no reasons yet. In that case the synthetic completeness tests exercise
    // both sides; a nonempty corpus always has this additional planted-copy control.
    if let Some((path, mut doc, mut inputs, id, address)) = control {
        let scratch = atlas_testkit::temp::TempDir::new().unwrap();
        for dir in ["measured", "names", "external", "hardware", "sets"] {
            if root().join(dir).exists() {
                std::os::unix::fs::symlink(root().join(dir), scratch.join(dir)).unwrap();
            }
        }
        // Copy every annotation file, keeping imports and other image context intact.
        for (rel, bytes) in reference::files(&reference::listed("annotations")) {
            let to = scratch.join(rel);
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::write(to, bytes).unwrap();
        }
        let key = "variable:atlas_planted_orphan_control";
        doc.get_mut("reading_open").unwrap().as_array_mut().unwrap().push(json!({
            "function":format!("{address:#x}"), "item":key, "reason":"Synthetic orphan control",
            "sources":[{"for":["reason"],"kind":"reading","image":id.image,"at":format!("{address:#x}")}]
        }));
        std::fs::write(
            scratch.join(path),
            atlas_choices::annotations::write(&doc, ""),
        )
        .unwrap();
        inputs.root = scratch.to_path_buf();
        let planted = App::opened(inputs, Some(store), None, "planted orphan control").unwrap();
        let read = planted.reading(planted.revision(), &id).unwrap();
        assert!(
            read.items.iter().any(|i| i.key == key
                && i.stale
                    .as_ref()
                    .is_some_and(|s| s.status == ReadingOpenStatus::Orphan)),
            "control: the shared reading path did not diagnose the planted orphan"
        );
    }
    assert!(
        failures.is_empty(),
        "orphan and moved reading_open reasons:\n{}",
        failures.join("\n")
    );
}
