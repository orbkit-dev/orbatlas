// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A libSceIme WRITTEN FOR THE TESTS (decision-22): a measured document of the shape the measuring
//! code writes, every number and address invented here, over which atlas-testkit's synthetic names
//! document (libSceIme.names.yaml) is consistent, and the ps4libdoc names a session reads beside it.
//! Nothing of orbdata's is read or copied: what the tests hold the session to is what this file
//! says, so a change of the data never moves them.
//!
//! What it measures, as the synthetic names document's notes say: sceImeParamInit (floor 1, a
//! pointer written for 96 bytes, three 32-byte clears and one 4-byte value store at 0); sceImeOpen
//! (floor 1, a pointer read and never written); sceImeGetPanelSize at 0x18a0 (floor 3, three 64-bit
//! pointers, 4 bytes written through each of the second and third); sceImeClose (no arity);
//! sceImeKeyboardOpen (floor 2, its second argument a 64-bit pointer); one function of six arguments
//! whose fifth is read for 2 bytes and never written (a layout with no extent); and [`OTHERS`], known
//! by a name or by none, measured with no arity. No ceiling is measured: every fixed list rests on a
//! floor alone (ps4-abi ABI-97), which `bounds::plant_exact` lays bounds over.

use std::path::{Path, PathBuf};

use atlas_shared::nid;
use serde_json::{json, Map, Value};

/// The library.
pub const LIBRARY: &str = "libSceIme";

/// sceImeGetPanelSize's NID, and its address.
pub const PANEL_SIZE: &str = "ziPDcIjO0Vk";
pub const PANEL_SIZE_AT: &str = "0x18a0";

/// The function of six arguments whose fifth has a layout with no extent.
pub const SIX: &str = "evjOsE18yuI";

/// The functions measured besides the named ones: each a name ps4libdoc knows (Some) or none, by
/// the name its NID is made from. "keyboard" names more than one; one name lacks the sce prefix.
pub const OTHERS: &[(&str, bool)] = &[
    ("sceImeUpdate", true),
    ("sceImeKeyboardClose", true),
    ("sceImeKeyboardSetMode", true),
    ("sceImeKeyboardGetInfo", true),
    ("sceImeSetCaret", true),
    ("sceImeSetText", true),
    ("InitializeImeModule", true),
    ("fixtureUnknownExportA", false),
    ("fixtureUnknownExportB", false),
    ("fixtureUnknownExportC", false),
];

/// How many functions the document measures.
pub fn functions() -> usize {
    6 + OTHERS.len()
}

/// How many layouts it measures.
pub const LAYOUTS: usize = 6;

const ASSUMES: &str = "the run followed one path through the function, so a register it never \
                       reached is silence and not absence (written for the tests)";
const FLOOR_METHOD: &str = "sigprobe run of the callee: the highest integer argument register \
                            seen in use, plus one (written for the tests)";
const USE_METHOD: &str = "sigprobe run of the callee: what a use showed the value being used as \
                          (written for the tests)";
const WIDTH_METHOD: &str = "sigprobe run of the callee: the width the use of the register showed \
                            (written for the tests)";
const VARIADIC_METHOD: &str = "prologue read with atlas-probe's disassembler: no `test al,al` \
                               and no spill of xmm0..xmm7 (written for the tests)";
const ACCESS_METHOD: &str = "sigprobe: one access through this pointer argument, aimed at a \
                             trapped region (written for the tests)";

/// The not_established block every record of the tests carries.
fn not_established() -> Value {
    json!({
        "ceiling": "no call site in the caller corpus reached it: nothing bounds the arity from \
                    above (written for the tests)",
        "float_ceiling": "no call site in the caller corpus was reached (written for the tests)",
        "stack_ceiling": "no call site in the caller corpus was reached (written for the tests)",
    })
}

/// One function of NID `nid`: at `address`, `floor` integer arguments (none where `None`), each of
/// `pointers` used as a 64-bit pointer.
fn function(nid: &str, address: &str, floor: Option<u64>, pointers: &[u64]) -> Value {
    let mut r = json!({
        "nid": nid, "library": LIBRARY, "address": address,
        "assumptions": {"ceiling_from_first_call": null, "import_call_returns": "placeholder"},
        "variadic": {"value": false, "method": VARIADIC_METHOD, "task": "ABI-6"},
        "returns": [{"by": "instruction", "bits": 32, "at": address, "ret_at": address,
                     "import_value": false, "thread_value": false, "source_bits": null,
                     "assumes": "the run followed one path (written for the tests)",
                     "method": "sigprobe run of the callee: who last wrote rax at the ret \
                                (written for the tests)",
                     "task": "ABI-18"}],
        "not_established": not_established(),
    });
    if let Some(floor) = floor {
        r["arity"] = json!({"floor": {"value": floor,
            "source": format!("the callee itself at {address}"),
            "assumes": ASSUMES, "method": FLOOR_METHOD, "task": "ABI-1"}});
        r["classes"] = pointers
            .iter()
            .map(|p| {
                json!({"position": p, "class": "pointer", "method": USE_METHOD,
                            "task": "ABI-1"})
            })
            .collect();
        r["widths"] = pointers
            .iter()
            .map(|p| json!({"position": p, "bits": 64, "method": WIDTH_METHOD, "task": "ABI-1"}))
            .collect();
    }
    r
}

/// One access through a pointer argument.
fn access(offset: u64, width: u64, access: &str, zero: Option<bool>, at: &str) -> Value {
    json!({"offset": offset, "width": width, "access": access, "zero": zero,
           "evidence": "observed", "at": at, "method": ACCESS_METHOD, "task": "ABI-1"})
}

/// A layout of `arg` of `function`, from `accesses`: its write extent where anything is written,
/// its access extent always.
fn layout(function: &str, arg: u64, accesses: Vec<Value>) -> Value {
    let end = |only_writes: bool| {
        accesses
            .iter()
            .filter(|a| !only_writes || a["access"] == "write")
            .map(|a| a["offset"].as_u64().unwrap_or(0) + a["width"].as_u64().unwrap_or(0))
            .max()
    };
    let mut r = json!({
        "from": {"function_nid": function, "arg": arg},
        "accesses": accesses,
        "holes": [],
        "not_established": {"fields_complete": "an offset absent from accesses was not accessed \
                                                on the path this run took; it may still exist"},
    });
    if let Some(bytes) = end(false) {
        r["access_extent"] = json!({"bytes": bytes,
            "assumes": "the object begins at the pointer the function was given (written for \
                        the tests)",
            "method": "access extent of the accesses above (written for the tests)",
            "task": "ABI-151"});
    }
    match end(true) {
        Some(bytes) => {
            r["write_extent"] = json!({"bytes": bytes,
                "assumes": "the object begins at the pointer the function was given (written \
                            for the tests)",
                "method": "write extent of the accesses above (written for the tests)",
                "task": "ABI-1"});
        }
        None => {
            r["not_established"]["write_extent"] =
                json!("no write through this argument was seen (written for the tests)");
        }
    }
    r
}

/// The measured document.
pub fn measured() -> Value {
    let init = nid("sceImeParamInit");
    let open = nid("sceImeOpen");
    let mut functions = Map::new();
    let mut add = |r: Value| {
        functions.insert(r["nid"].as_str().expect("a nid").to_string(), r);
    };
    add(function(&init, "0x590", Some(1), &[0]));
    add(function(&open, "0x7a0", Some(1), &[0]));
    add(function(PANEL_SIZE, PANEL_SIZE_AT, Some(3), &[0, 1, 2]));
    add(function(&nid("sceImeClose"), "0x2010", None, &[]));
    add(function(
        &nid("sceImeKeyboardOpen"),
        "0x4fd0",
        Some(2),
        &[1],
    ));
    add(function(SIX, "0x4330", Some(6), &[0, 1, 3, 4]));
    for (i, (name, _)) in OTHERS.iter().enumerate() {
        add(function(
            &nid(name),
            &format!("{:#x}", 0x6000 + 0x40 * i),
            None,
            &[],
        ));
    }
    let mut structures = Map::new();
    structures.insert(
        format!("{LIBRARY}:{init}:arg0"),
        layout(
            &init,
            0,
            vec![
                access(0, 4, "write", Some(false), "0x5a7"),
                access(0, 32, "write", Some(true), "0x599"),
                access(32, 32, "write", Some(true), "0x5a2"),
                access(64, 32, "write", Some(true), "0x59d"),
            ],
        ),
    );
    structures.insert(
        format!("{LIBRARY}:{open}:arg0"),
        layout(&open, 0, vec![access(0, 4, "read", None, "0x7b4")]),
    );
    structures.insert(
        format!("{LIBRARY}:{PANEL_SIZE}:arg0"),
        layout(
            PANEL_SIZE,
            0,
            vec![
                access(4, 4, "read", None, "0x18d4"),
                access(32, 4, "read", None, "0x18e6"),
            ],
        ),
    );
    for (arg, at) in [(1, "0x19eb"), (2, "0x19c5")] {
        structures.insert(
            format!("{LIBRARY}:{PANEL_SIZE}:arg{arg}"),
            layout(
                PANEL_SIZE,
                arg,
                vec![access(0, 4, "write", Some(false), at)],
            ),
        );
    }
    structures.insert(
        format!("{LIBRARY}:{SIX}:arg4"),
        layout(SIX, 4, vec![access(0, 2, "read", None, "0x4606")]),
    );
    assert_eq!(LAYOUTS, structures.len());
    json!({
        "schema": "orbatlas/1",
        "library": LIBRARY,
        "module": LIBRARY,
        "image": {"firmware": "11.00", "name": "libSceIme.sprx",
                  "sha256": "1e".repeat(32),
                  "source_path": "/system/common/lib/libSceIme.sprx"},
        "tools": [{"name": "orbatlas", "revision": format!("sha256:{}", "0".repeat(64)),
                   "note": "a measurement written by hand for the tests, never under measured/"}],
        "pins": [],
        "functions": functions,
        "structures": structures,
    })
}

/// The names ps4libdoc knows of this library: the named functions' and [`OTHERS`]'s that are
/// known.
pub fn known() -> Vec<&'static str> {
    let mut out = vec![
        "sceImeParamInit",
        "sceImeOpen",
        "sceImeGetPanelSize",
        "sceImeClose",
        "sceImeKeyboardOpen",
    ];
    out.extend(OTHERS.iter().filter(|(_, k)| *k).map(|(n, _)| *n));
    out
}

/// `external/ps4libdoc` under `dir` as a session reads it, knowing `names` (its known-names.json
/// only, no module table), written for the tests; its directory.
pub fn ps4libdoc(dir: &Path, names: &[&str]) -> PathBuf {
    let out = dir.join("external/ps4libdoc");
    // Its module tables' directories, empty: no table lists an export.
    for sub in ["system", "system_ex"] {
        std::fs::create_dir_all(out.join(sub)).expect("mkdir");
    }
    let names: Map<String, Value> = names
        .iter()
        .map(|n| (nid(n), Value::String(n.to_string())))
        .collect();
    let doc = json!({"schema": atlas_external::ps4libdoc::SCHEMA,
                     "source": "none: written for the tests", "path": "none",
                     "names": names});
    std::fs::write(
        out.join("known-names.json"),
        serde_json::to_string_pretty(&doc).expect("JSON"),
    )
    .expect("written");
    out
}

/// A project of the test's own at `dir`: names/libSceIme.yaml the synthetic names document,
/// measured/ps4/libSceIme [`measured`], and external/ps4libdoc knowing [`known`].
pub fn project(dir: &Path) {
    for sub in ["names", "measured"] {
        std::fs::create_dir_all(dir.join(sub)).expect("mkdir");
    }
    std::fs::copy(
        atlas_testkit::synthetic("libSceIme.names.yaml"),
        dir.join("names/libSceIme.yaml"),
    )
    .expect("copy");
    write_measured(&dir.join("measured/ps4/libSceIme"));
    ps4libdoc(dir, &known());
}

/// [`measured`] written as its files into the library's directory `dir` (decision-26).
pub fn write_measured(dir: &Path) {
    write_doc(dir, &measured());
}

/// `doc`, a library's measurement, written as its kinds' files into `dir`, at a digest no code
/// makes: a measurement written by hand for the tests.
pub fn write_doc(dir: &Path, doc: &Value) {
    atlas_format::layout::write(
        dir,
        doc,
        atlas_format::layout::Family::Library,
        &atlas_format::layout::unmeasured,
        None,
    )
    .unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
}

/// Every file of the library's directory `dir`, by name, with its bytes: what a test holds
/// untouched.
pub fn dir_bytes(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<(String, Vec<u8>)> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .flatten()
        .map(|e| {
            let bytes = std::fs::read(e.path()).expect("read");
            (e.file_name().to_string_lossy().into_owned(), bytes)
        })
        .collect();
    out.sort();
    out
}

/// The measurement in the library's directory `dir`, its files assembled.
pub fn read_doc(dir: &Path) -> Value {
    atlas_format::layout::read_library(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
}

/// A second library WRITTEN FOR THE TESTS, which no names file names: libSceKeyboard's
/// measurement, three functions ps4libdoc knows by [`KEYBOARD`] (the first one pointer written for
/// 8 bytes), and where `console`, a console's run of it beside, measured/ps4/hardware/libSceKeyboard.json,
/// which finds that layout 16 bytes exactly. Written under `dir`'s measured/, and its names added
/// to `dir`'s external/ps4libdoc beside [`known`].
pub fn keyboard(dir: &Path, console: bool) {
    let mut functions = Map::new();
    for (i, name) in KEYBOARD.iter().enumerate() {
        let mut r = function(
            &nid(name),
            &format!("{:#x}", 0x100 + 0x40 * i),
            Some(1),
            &[0],
        );
        r["library"] = json!("libSceKeyboard");
        if i == 2 {
            declarable(&mut r);
        }
        functions.insert(nid(name), r);
    }
    let first = nid(KEYBOARD[0]);
    let key = format!("libSceKeyboard:{first}:arg0");
    let mut structures = Map::new();
    structures.insert(
        key.clone(),
        layout(&first, 0, vec![access(0, 8, "write", Some(false), "0x110")]),
    );
    let doc = json!({
        "schema": "orbatlas/1", "library": "libSceKeyboard", "module": "libSceKeyboard",
        "image": {"firmware": "11.00", "name": "libSceKeyboard.sprx", "sha256": "2f".repeat(32),
                  "source_path": "/system/common/lib/libSceKeyboard.sprx"},
        "tools": [{"name": "orbatlas", "revision": format!("sha256:{}", "0".repeat(64)),
                   "note": "a measurement written by hand for the tests, never under measured/"}],
        "pins": [], "functions": functions, "structures": structures,
    });
    let measured = dir.join("measured/ps4");
    std::fs::create_dir_all(measured.join("hardware")).expect("mkdir");
    write_doc(&measured.join("libSceKeyboard"), &doc);
    if console {
        let hardware = json!({"library": "libSceKeyboard",
            "runs": {"2026-01-01-test": {"harness": {"commit": "abc"}, "firmware": "11.00"}},
            "structures": {key: {"from": {"function_nid": first, "arg": 0},
                "size": {"bytes": 16, "method": "console, two fills: written for the tests",
                         "assumes": "a test", "task": "ABI-8", "runs": ["2026-01-01-test"]},
                "written": [[0, 16]]}},
            "read_floors": {}});
        std::fs::write(
            measured.join("hardware/libSceKeyboard.json"),
            serde_json::to_string_pretty(&hardware).expect("JSON"),
        )
        .expect("written");
    }
    let mut names = known();
    names.extend(KEYBOARD);
    ps4libdoc(dir, &names);
}

/// `r` made to meet every condition of ps4-abi decision-14, so a header declares it from its
/// measurement alone: floor 2 equal to ceiling 2, a pointer then an integer, not variadic, float and
/// stack ceilings 0, and callers reading the return at 32 bits, as the callee writes it.
fn declarable(r: &mut Value) {
    let fact = |value: u64, task: &str| {
        json!({"value": value, "callers": ["some.sprx:fn_10:0x20"], "source": "a test",
               "assumes": "a test", "method": "written for the tests", "task": task})
    };
    r["arity"]["floor"]["value"] = json!(2);
    r["arity"]["ceiling"] = fact(2, "ABI-7");
    r["float_arity"] = json!({"ceiling": fact(0, "ABI-38")});
    r["stack_arity"] = json!({"ceiling": fact(0, "ABI-31")});
    r["classes"] = json!([
        {"position": 0, "class": "pointer", "method": USE_METHOD, "task": "ABI-1"},
        {"position": 1, "class": "int", "method": USE_METHOD, "task": "ABI-1"},
    ]);
    r["return_use"] = json!({"reads": {"32": 5}, "widest_read": 32, "address": 0, "sites": 5,
                             "source": "5 call sites", "task": "ABI-28"});
}

/// The functions of [`keyboard`]'s library, by the names ps4libdoc knows.
pub const KEYBOARD: &[&str] = &["sceKeyboardOpen", "sceKeyboardClose", "sceKeyboardRead"];

/// A libkernel WRITTEN FOR THE TESTS under `dir`: sceKernelMunmap measured as a thin wrapper over
/// syscall 73 (ps4-abi ABI-5), floor 2 and a 32-bit return, and named, unsourced parts none, in
/// names/libkernel.yaml.
pub fn kernel_munmap(dir: &Path) {
    let munmap = nid("sceKernelMunmap");
    let mut r = function(&munmap, "0x10", Some(2), &[0]);
    r["library"] = json!("libkernel");
    r["wrapper"] = json!({"value": true, "syscall": 73,
        "method": "the body read: a syscall and a ret (written for the tests)", "task": "ABI-5"});
    let doc = json!({
        "schema": "orbatlas/1", "library": "libkernel", "module": "libkernel",
        "image": {"firmware": "11.00", "name": "libkernel.sprx", "sha256": "3a".repeat(32),
                  "source_path": "/system/common/lib/libkernel.sprx"},
        "tools": [{"name": "orbatlas", "revision": format!("sha256:{}", "0".repeat(64)),
                   "note": "a measurement written by hand for the tests, never under measured/"}],
        "pins": [], "functions": {munmap: r}, "structures": {},
    });
    for sub in ["names", "measured"] {
        std::fs::create_dir_all(dir.join(sub)).expect("mkdir");
    }
    write_doc(&dir.join("measured/ps4/libkernel"), &doc);
    std::fs::write(
        dir.join("names/libkernel.yaml"),
        format!(
            "schema: \"{}\"\nlibrary: \"libkernel\"\n\nfunctions:\n- function: \"sceKernelMunmap\"\n  returns: \"int32_t\"\n  sources:\n  - {{\"for\": [\"returns\"], \"kind\": \"measurement\", \"fact\": \"a 32-bit return, written for the tests\"}}\n",
            atlas_choices::names::SCHEMA
        ),
    )
    .expect("written");
}
