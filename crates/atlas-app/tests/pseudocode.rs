// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-82, ABI-131, doc-5 §3.3, decision-25: a function's C, Ghidra's reading of the user's own
//! image, with what each prototype, type and call rests on. Each check has its control: a function
//! with a names/ entry is "ours", one without "Ghidra's guess"; nothing is decompiled until the C is
//! asked for; a missing or failing decompiler is a sentence. ⚠ A missing decomp, tiny's toolchain or
//! libkernel is a failure, never a skip.

mod support;

use std::path::{Path, PathBuf};

use atlas_app::code::{c_text, Code};
use atlas_app::workbench::{Followed, Shown, Workbench};
use atlas_app::{NamesPath, Session};
use atlas_decomp::decomp::Decomp as Ghidra;
use atlas_shared::nid;

fn ghidra() -> Ghidra {
    let g = support::settings().decomp;
    assert!(
        g.binary.is_file(),
        "no {}: run `cargo xtask bootstrap`",
        g.binary.display()
    );
    g
}

/// A scratch directory of its own, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!(
            "ps4-abi-session-pseudocode-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("names")).expect("mkdir");
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn source() -> &'static str {
    r#"[{"for": ["name", "type"], "kind": "reading", "image": "libSceTiny.sprx", "at": "0x0", "note": "a source written for a test"}]"#
}

/// tiny's names document: sceTinyTakesPath declared, every other function not.
fn tiny_names() -> String {
    format!(
        "schema: \"ps4-abi-names/1\"\nlibrary: \"libSceTiny\"\n\nfunctions:\n\
         - function: \"sceTinyTakesPath\"\n  returns: \"int32_t\"\n  params:\n  \
         - {{\"name\": \"path\", \"type\": \"const char *\", \"sources\": {s}}}\n  sources:\n  \
         - {{\"for\": [\"returns\"], \"kind\": \"reading\", \"image\": \"libSceTiny.sprx\", \
         \"at\": \"0x0\", \"note\": \"a source written for a test\"}}\n",
        s = source()
    )
}

/// The workbench over tiny.c's module, placed in a module cache under `dir`, with the decompiler
/// `g`.
fn tiny(dir: &Path, g: Ghidra) -> Workbench {
    let flags = ["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"];
    let module = support::sce_module::build(&dir.join("build"), &flags).expect("tiny.c builds");
    let cache = dir.join("ps4/firmware");
    let placed = cache.join("1.00/system/common/lib/libSceTiny.sprx");
    std::fs::create_dir_all(placed.parent().expect("a parent")).expect("mkdir");
    std::fs::copy(&module, &placed).expect("placed");
    let options = atlas_measure::ingest::Options {
        library: "libSceTiny".into(),
        firmware: Some("1.00".into()),
        source_path: Some("/system/common/lib/libSceTiny.sprx".into()),
        ..Default::default()
    };
    let mut measured = atlas_measure::ingest::ingest(&placed, &options).expect("ingests");
    // tiny has no callers, so nothing bounds sceTinyTakesPath's arguments from above; tiny.c gives
    // them by construction, so its one-parameter list is exact rather than pending (ps4-abi ABI-97).
    let r = &mut measured["functions"][nid("sceTinyTakesPath")];
    let bound = |v: u64| {
        serde_json::json!({"value": v, "callers": ["tiny.c"], "source": "tiny.c, by construction",
                           "assumes": "tiny.c declares it", "method": "written by the test",
                           "task": "ABI-97"})
    };
    r["arity"]["ceiling"] = bound(1);
    r["float_arity"] = serde_json::json!({"ceiling": bound(0)});
    r["stack_arity"] = serde_json::json!({"ceiling": bound(0)});
    let path = NamesPath::new(dir.join("names/libSceTiny.yaml")).expect("a names path");
    let text = tiny_names();
    let session = Session::from_parts(path, measured, Some(&text))
        .expect("opens")
        .with_tools(support::tools().clone());
    let code = Code::open(&cache, session.measured()).with_ghidra(g);
    Workbench::new(session).with_code(code)
}

/// What the code views show of export `nid` of libSceTiny.
fn select(wb: &mut Workbench, nid: &str) -> Shown {
    wb.shown("libSceTiny", nid).expect("listed")
}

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

fn decompiled(wb: &Workbench) -> usize {
    wb.code.as_ref().expect("code").decompiled_count()
}

const HEAD: &str = "Ghidra's reading of your own image, computed here, never saved (decision-25)";

/// Criteria 1 and 2 on tiny.c. sceTinyPassesSecond's C has its own prototype marked as Ghidra's
/// guess, and its call of sceTinyTakesPath as ours, from names/. Following that call opens
/// sceTinyTakesPath's C, whose prototype is ours; back returns to the call. Following the call of a
/// hidden function opens its C as `fn_<addr>`, Ghidra's guess; back returns. The controls: the
/// function with a names/ entry says "ours" and the ones without say "Ghidra's guess"; and until the
/// C is asked for nothing is decompiled, however the listing is read.
#[test]
fn a_tiny_function_s_c_marks_its_guesses_and_its_calls_are_followed() {
    let s = Scratch::new("tiny");
    let mut wb = tiny(&s.0, ghidra());
    let passes = nid("sceTinyPassesSecond");
    let takes = nid("sceTinyTakesPath");
    let at = select(&mut wb, &passes);

    // The control: the listing, read, asks decomp for nothing, and the C is not read.
    assert!(!wb.code_lines(&at).expect("lists").is_empty());
    assert!(wb.c(&at).is_none());
    assert_eq!(0, decompiled(&wb));

    wb.decompile(&at).expect("the C");
    assert_eq!(1, decompiled(&wb));
    let drawn = shown(&wb, &at, 0);
    assert!(drawn.contains(HEAD), "{drawn}");
    assert!(
        drawn.contains(&format!("○ {passes}: prototype Ghidra's guess (")),
        "{drawn}"
    );
    assert!(drawn.contains("sceTinyTakesPath●(param_2)"), "{drawn}");
    // A type decomp read is marked, where the prototype is its guess.
    assert!(drawn.contains(&format!("int4○ {passes}○(")), "{drawn}");

    let call = c_line(&wb, &at, "sceTinyTakesPath");
    let at_call = shown(&wb, &at, call);
    assert!(
        at_call.contains("▶ calls: ● sceTinyTakesPath ours, from names/ ⏎"),
        "{at_call}"
    );

    // Criterion 2: the call leads into sceTinyTakesPath's C, and the place before shows again. Since
    // ps4-abi ABI-136.15 following answers the place; the front end goes there.
    let lib = wb.session.library().to_string();
    let place = wb.follow_c(&at, call, 0).expect("follows");
    let there = go(&mut wb, &place);
    assert_eq!(Shown::Export(takes.clone()), there);
    wb.decompile(&there).expect("the C");
    let followed = shown(&wb, &there, 0);
    assert!(
        followed.contains("● sceTinyTakesPath: prototype ours, from names/"),
        "{followed}"
    );
    assert!(
        followed.contains("int32_t sceTinyTakesPath●(char *path)"),
        "{followed}"
    );
    assert!(!followed.contains("prototype Ghidra's guess"), "{followed}");
    let back = wb.shown(&lib, &passes).expect("the place before");
    assert_eq!(Shown::Export(passes.clone()), back);
    assert!(shown(&wb, &back, 0).contains(&format!("○ {passes}: prototype Ghidra's guess (")));
    // Both were read once: the way back is read from the cache.
    assert_eq!(2, decompiled(&wb));

    // A hidden function, called by sceTinyErrnoWrapper: entered from the C, and left.
    let wrapper = nid("sceTinyErrnoWrapper");
    let at = select(&mut wb, &wrapper);
    let pseudo = wb.decompile(&at).expect("the C");
    let (call, k, hidden) = pseudo
        .lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| {
            l.calls.iter().enumerate().find_map(|(k, c)| match c.jump {
                Some(atlas_decomp::listing::Jump::Function { address, .. }) => {
                    Some((i, k, address))
                }
                _ => None,
            })
        })
        .expect("a call of a hidden function");
    let label = format!("fn_{hidden:x}");
    assert!(
        shown(&wb, &at, call).contains(&format!("▶ calls: ○ {label} Ghidra's guess (")),
        "{}",
        shown(&wb, &at, call)
    );
    let place = wb.follow_c(&at, call, k).expect("follows");
    let entered_at = go(&mut wb, &place);
    assert!(
        matches!(entered_at, Shown::Unexported { start, .. } if start == hidden),
        "{entered_at:?}"
    );
    wb.decompile(&entered_at).expect("the C");
    let entered = shown(&wb, &entered_at, 0);
    assert!(
        entered.contains(&format!("○ {label}: prototype Ghidra's guess (")),
        "{entered}"
    );
    let back = wb.shown(&lib, &wrapper).expect("the place before");
    assert_eq!(Shown::Export(wrapper), back);
}

/// Go to the place a follow answered, as the front end goes to its URL (ps4-abi ABI-136.15).
fn go(wb: &mut Workbench, place: &Followed) -> Shown {
    let Followed::Place {
        library, function, ..
    } = place
    else {
        panic!("not a function: {place:?}")
    };
    wb.shown(library, function).expect("the place shows")
}

/// A decompiler that is not built, and one that dies, are each a sentence in place of the C, and the
/// rest goes on. The control: tiny's own image, which the pinned build reads (above).
#[test]
fn a_missing_or_failing_decompiler_is_said() {
    let s = Scratch::new("failing");
    let passes = nid("sceTinyPassesSecond");

    let mut wb = tiny(&s.0, Ghidra::at(&s.0.join("nothing")));
    let at = select(&mut wb, &passes);
    assert!(wb.decompile(&at).is_err());
    let missing = shown(&wb, &at, 0);
    assert!(missing.contains("no C:"), "{missing}");
    assert!(missing.contains("run `cargo xtask bootstrap`"), "{missing}");
    let refused = wb.follow_c(&at, 1, 0).expect_err("no C");
    assert!(refused.contains("bootstrap"), "{refused}");
    assert_eq!(0, decompiled(&wb));

    let fake = s.0.join("fake");
    std::fs::create_dir_all(fake.join("bin")).expect("mkdir");
    let script = fake.join("bin/decomp");
    std::fs::write(
        &script,
        "#!/bin/sh\necho the decompiler fell over >&2\nexit 3\n",
    )
    .expect("write");
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    let mut wb = tiny(&s.0, Ghidra::at(&fake));
    let at = select(&mut wb, &passes);
    assert!(wb.decompile(&at).is_err());
    let died = shown(&wb, &at, 0);
    assert!(died.contains("no C:"), "{died}");
    assert!(
        died.contains("decomp died (exit status 3)") && died.contains("fell over"),
        "{died}"
    );
    // The listing is still there.
    assert!(wb
        .code_lines(&at)
        .expect("lists")
        .iter()
        .any(|l| l.text().contains("ret")));
}
