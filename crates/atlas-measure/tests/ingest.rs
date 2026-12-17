// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The ingest over a module a compiler built here, whose arities and layouts this repository chose.
//! ps4-abi ABI-1 AC5, ported in ps4-abi ABI-13; names are the Python's.
//!
//! ⚠ No console binary is involved. atlas-testkit's `synthetic/tiny.c` declares the functions and
//! structures, and these tests assert the measured file says what that source says; atlas-testkit's
//! `sce` builds it with the pinned LLVM (decision-2). ⚠ Without it every test here fails, never
//! skips. orbdata's measured/ is held to what the store gives by atlas-cli's `measure --all
//! --check` (its store test, decision-22). The recorded tiny measurements atlas-choices reads are
//! held to this ingest at the end.
//!
//! ⚠ The reproducibility check is paired with a control: the same ingest over a second module built
//! from the same source with one argument more, where the measured floor has to move 3 to 4.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use atlas_format::validate::check_value;
use atlas_image::sce::SceImage;
use atlas_measure::ingest::{holes, ingest, render, Options};
use serde_json::Value;

const LIBRARY: &str = "libSceTiny";

// The NIDs of tiny.c's exports. A NID is fixed by the name alone; orbsdk's tools/nids/nid.py
// computes them.
const TWO_ARGS: &str = "Rq1xxsMuDjE"; // fnTwoArgs, 2 arguments, writes a struct with a 4-byte gap
const NO_GAP: &str = "A8cHHZjjV1k"; // fnNoGapArg, 1 argument, writes every byte of its struct
const THREE_ARGS: &str = "6RLHf-iTGKM"; // fnThreeArgs, 3 arguments — or 4 with -DTINY_FOURTH_ARG
const NO_ARGS: &str = "A0cpItARoDw"; // fnNoArgs, 0 arguments
const BUMPS: &str = "-rgrC7sMLYM"; // fnBumps, 0 arguments
const READS_EXTERNAL: &str = "PrU+N+Xx37k"; // fnReadsExternal, 0 arguments
const VARIADIC: &str = "lostWKnVOd0"; // fnVariadic, 1 fixed argument and an ellipsis it reads
const FIXED_TWO: &str = "sEpKCG269lY"; // fnFixedTwoNoVa, 2 arguments and no ellipsis
const FLAGS_GATE: &str = "kAasipRXjIc"; // fnFlagsGate, 3 arguments behind a flags check (ps4-abi ABI-30)

struct Measured {
    bytes: Vec<u8>,
    doc: Value,
}

struct Fixture {
    module: Vec<u8>,
    first: Measured,
    second: Measured,
    variant: Measured,
}

fn build_module(dir: &Path, extra: &[&str]) -> Result<PathBuf, String> {
    atlas_testkit::sce::build(dir, extra)
}

/// The firmware and the source path are passed because a module built here has neither, and the
/// ingest refuses to invent either.
fn run_ingest(module: &Path) -> Measured {
    let options = Options {
        library: LIBRARY.into(),
        firmware: Some(
            "n/a: built from tests/synthetic/tiny.c by tests/support/sce_module.rs".into(),
        ),
        source_path: Some("tests/synthetic/tiny.c".into()),
        ..Options::default()
    };
    let doc = ingest(module, &options).expect("the ingest runs over tiny.c's module");
    Measured {
        bytes: render(&doc).into_bytes(),
        doc,
    }
}

fn build_all() -> Result<Fixture, String> {
    let scratch = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let base_dir = scratch.join("base");
    let variant_dir = scratch.join("variant");
    let result = (|| {
        let base = build_module(&base_dir, &[])?;
        let variant = build_module(&variant_dir, &["-DTINY_FOURTH_ARG"])?;
        Ok(Fixture {
            module: std::fs::read(&base).map_err(|e| e.to_string())?,
            first: run_ingest(&base),
            second: run_ingest(&base),
            variant: run_ingest(&variant),
        })
    })();
    std::fs::remove_dir_all(&scratch).ok();
    result
}

/// The fixture. Always `Some`: a build failure fails the test that asked.
fn fixture() -> Option<&'static Fixture> {
    static FIXTURE: OnceLock<Result<Fixture, String>> = OnceLock::new();
    match FIXTURE.get_or_init(build_all) {
        Ok(f) => Some(f),
        Err(why) => panic!("tests/support/sce_module.rs could not build tiny.c:\n{why}"),
    }
}

fn floor(doc: &Value, nid: &str) -> Option<u64> {
    doc["functions"][nid]["arity"]["floor"]["value"].as_u64()
}

// --- reproducibility, and the control that it is not vacuous --------------------------------------

#[test]
fn test_two_runs_over_the_same_module_are_byte_identical() {
    let Some(f) = fixture() else { return };
    assert_eq!(f.first.bytes, f.second.bytes);
}

/// An absolute path is the commonest way a generated file stops being reproducible on another
/// machine, and the module this was measured from lives outside the repository.
#[test]
fn test_the_file_carries_no_absolute_path() {
    let Some(f) = fixture() else { return };
    let text = String::from_utf8_lossy(&f.first.bytes);
    for fragment in ["/Users/", "/home/", "/private/", "/tmp/", "/var/folders/"] {
        assert!(!text.contains(fragment), "{fragment} appears in the output");
    }
}

/// The sha256 of the input stands where a "generated at" would.
#[test]
fn test_the_file_carries_no_timestamp() {
    let Some(f) = fixture() else { return };
    let text = String::from_utf8_lossy(&f.first.bytes);
    let dated = text.as_bytes().windows(10).any(|w| {
        w[0..2] == *b"20"
            && w[2..4].iter().all(u8::is_ascii_digit)
            && w[4] == b'-'
            && w[5..7].iter().all(u8::is_ascii_digit)
            && w[7] == b'-'
            && w[8..10].iter().all(u8::is_ascii_digit)
    });
    assert!(!dated, "a date appears in the output");
}

// --- what the fixture's own source says -----------------------------------------------------------

#[test]
fn test_the_floors_are_the_argument_counts_tiny_c_declares() {
    let Some(f) = fixture() else { return };
    assert_eq!(Some(2), floor(&f.first.doc, TWO_ARGS));
    assert_eq!(Some(1), floor(&f.first.doc, NO_GAP));
    assert_eq!(Some(3), floor(&f.first.doc, THREE_ARGS));
}

/// ⚠ These take no argument and the run establishes nothing about them. The file must carry no
/// arity — not a floor of 0 — and must say in not_established that nothing was established.
#[test]
fn test_a_function_with_no_arguments_gets_no_arity_and_declares_the_silence() {
    let Some(f) = fixture() else { return };
    for nid in [NO_ARGS, BUMPS, READS_EXTERNAL] {
        let func = &f.first.doc["functions"][nid];
        assert!(func.get("arity").is_none(), "{nid}");
        assert!(func["not_established"].get("arity").is_some(), "{nid}");
    }
}

#[test]
fn test_every_export_of_the_library_is_in_the_file() {
    let Some(f) = fixture() else { return };
    let mut found: Vec<&str> = f.first.doc["functions"]
        .as_object()
        .expect("functions")
        .keys()
        .map(String::as_str)
        .collect();
    found.sort_unstable();
    let (double, int) = (
        atlas_shared::nid("fnMixedDouble"),
        atlas_shared::nid("fnMixedInt"),
    );
    let (seven, eight, six) = (
        atlas_shared::nid("fnSevenArgs"),
        atlas_shared::nid("fnEightArgs"),
        atlas_shared::nid("fnSixArgs"),
    );
    let flow: Vec<String> = [
        "sceTinyTakesPath",
        "sceTinyPassesSecond",
        "sceTinyPassesComputed",
        "sceTinyLogs",
        "sceTinySyscalls",
        "sceTinyErrnoWrapper",
        "sceTinyTakesMode",
        "sceTinyTakesBuffer",
        "sceTinyPassesField",
        "sceTinyPassesFieldComputed",
        "sceTinyStubRestores",
        "sceTinyStubMoved",
        "sceTinyStubClobbered",
        "sceTinyStubNotAStub",
        "sceKernelGetCompiledSdkVersion",
        "sceTinySdkGate",
        "sceTinySdkGateLoad",
        "sceTinySdkGatedCallee",
        "sceTinySdkViaCallee",
        "sceTinySdkOtherCallee",
        "sceTinySdkCmpRegister",
        "sceTinySdkNoBranch",
        "sceTinySdkUnreached",
        "sceTinyScales",
        "sceTinyScalesConstant",
        "__error",
        "sceTinyConvertsErrno",
        "sceTinyErrnoUnconverted",
        "sceTinyErrnoConstant",
        "sceTinyReadsPastWrite",
        "sceTinyStateSet",
        "sceTinyStateGet",
        "sceTinyLoneA",
        "sceTinyLoneB",
        "sceTinyTakesPair",
        "sceTinyKeepsAcross",
        "sceTinyKeepsAcrossTrap",
        "sceTinyKeepsUnused",
        "sceTinyKeepsUnusedTrap",
        "sceTinyIoctlPair",
        "sceTinyStoresPair",
    ]
    .map(atlas_shared::nid)
    .into();
    let mut expected = vec![
        TWO_ARGS,
        NO_GAP,
        THREE_ARGS,
        NO_ARGS,
        BUMPS,
        READS_EXTERNAL,
        VARIADIC,
        FIXED_TWO,
        FLAGS_GATE,
        double.as_str(),
        int.as_str(),
        seven.as_str(),
        eight.as_str(),
        six.as_str(),
    ];
    expected.extend(flow.iter().map(String::as_str));
    expected.sort_unstable();
    assert_eq!(expected, found);
}

#[test]
fn test_the_addresses_are_the_modules_own() {
    let Some(f) = fixture() else { return };
    let addresses: Vec<u64> = f.first.doc["functions"]
        .as_object()
        .expect("functions")
        .values()
        .map(|r| {
            let a = r["address"].as_str().expect("an address");
            u64::from_str_radix(a.trim_start_matches("0x"), 16).expect("hex")
        })
        .collect();
    let distinct: std::collections::BTreeSet<_> = addresses.iter().collect();
    assert_eq!(addresses.len(), distinct.len());
    assert!(addresses.iter().all(|&a| a < f.module.len() as u64));
}

// --- ps4-abi ABI-130: an argument used only in arithmetic, and the errno conversion -----------------------

/// sceTinyScales only computes with its argument and stores the result: floor 1, from a read as an
/// operand, the rule's method and assumes beside it. The control computes from a constant instead
/// and gets none.
#[test]
fn test_an_argument_used_only_in_arithmetic_has_a_floor() {
    let Some(f) = fixture() else { return };
    let func = |name: &str| &f.first.doc["functions"][atlas_shared::nid(name)];
    let scales = func("sceTinyScales");
    assert_eq!(Some(1), scales["arity"]["floor"]["value"].as_u64());
    let t = &scales["arity"]["floor"]["through_operands"];
    assert_eq!(0, t["other_floor"]);
    assert_eq!(0, t["arguments"][0]["argument"]);
    assert_eq!(32, t["arguments"][0]["bits"]);
    for key in ["method", "assumes"] {
        assert!(t[key].as_str().is_some_and(|s| s.contains("move")), "{key}");
    }
    let constant = func("sceTinyScalesConstant");
    assert!(constant
        .get("arity")
        .is_none_or(|a| a.get("floor").is_none()));
    assert!(constant["not_established"].get("arity").is_some());
}

// --- ps4-abi ABI-144: arguments kept in callee-saved registers across a call ------------------------------

/// sceTinyKeepsAcross moves both arguments into callee-saved registers, calls, then computes with
/// them: floor 2 from reads as an operand, each through the move that copied it. The control,
/// sceTinyKeepsUnused, moves its argument the same way and never reads the copy: no floor.
#[test]
fn test_an_argument_kept_across_a_call_and_then_used_has_a_floor() {
    let Some(f) = fixture() else { return };
    let func = |name: &str| &f.first.doc["functions"][atlas_shared::nid(name)];
    let keeps = func("sceTinyKeepsAcross");
    assert_eq!(
        Some(2),
        keeps["arity"]["floor"]["value"].as_u64(),
        "{keeps:#}"
    );
    let t = &keeps["arity"]["floor"]["through_operands"];
    let args = t["arguments"].as_array().expect("arguments");
    assert_eq!(2, args.len(), "{t:#}");
    for a in args {
        assert!(a["copied_at"].is_string(), "read through the copy: {a:#}");
    }
    let unused = func("sceTinyKeepsUnused");
    assert!(
        unused.get("arity").is_none_or(|a| a.get("floor").is_none()),
        "{unused:#}"
    );
    assert!(unused["not_established"].get("arity").is_some());
}

/// sceTinyKeepsAcrossTrap keeps both arguments across a call whose callee traps on the probe's
/// memory, then stores them where sceTinyTakesPair reads: the ordinary run ends inside the callee and
/// gives nothing; the run that answers that call reaches the stores and gives floor 2, the answered
/// call named in `planted` and its assumption in `assumes`. The control, sceTinyKeepsUnusedTrap, is
/// answered the same way and never uses its argument: no floor.
#[test]
fn test_a_call_whose_callee_ends_the_run_is_answered_and_the_floor_found_after_it() {
    let Some(f) = fixture() else { return };
    let func = |name: &str| &f.first.doc["functions"][atlas_shared::nid(name)];
    let keeps = func("sceTinyKeepsAcrossTrap");
    let floor = &keeps["arity"]["floor"];
    assert_eq!(Some(2), floor["value"].as_u64(), "{keeps:#}");
    assert!(floor["ordinary_run"].is_null(), "{floor:#}");
    let planted = floor["planted"].as_str().expect("planted");
    assert!(
        planted.contains("answered, returning 0 without running"),
        "{planted}"
    );
    let assumes = floor["assumes"].as_str().expect("assumes");
    assert!(assumes.contains("ABI-144"), "{assumes}");
    assert!(assumes.contains("callee-saved registers"), "{assumes}");
    let calls = floor["answered_calls"].as_array().expect("answered_calls");
    assert_eq!(1, calls.len(), "{floor:#}");
    let named = format!(
        "the call at {} to {} answered",
        calls[0]["at"].as_str().expect("at"),
        calls[0]["target"].as_str().expect("target")
    );
    assert!(planted.contains(&named), "{planted}");
    // The control: a floor from a plain run names no answered call.
    assert!(func("sceTinyKeepsAcross")["arity"]["floor"]
        .get("answered_calls")
        .is_none());
    let memory = floor["through_memory"]["arguments"]
        .as_array()
        .expect("through memory");
    assert_eq!(2, memory.len(), "{floor:#}");
    let unused = func("sceTinyKeepsUnusedTrap");
    assert!(
        unused.get("arity").is_none_or(|a| a.get("floor").is_none()),
        "{unused:#}"
    );
}

/// sceTinyIoctlPair stores its two arguments into a pair whose address reaches FreeBSD's ioctl with
/// the command _IOW(0x80, 2, 16): two fields of a 16-byte structure the kernel reads, at 0 and 8,
/// recorded apart from flows. The validator refuses a field moved outside the command's length.
/// The control, sceTinyStoresPair, stores the same pair where no ioctl reads it: none.
#[test]
fn test_an_argument_stored_into_what_an_ioctl_passes_is_a_field_of_its_structure() {
    let Some(f) = fixture() else { return };
    let nid = atlas_shared::nid("sceTinyIoctlPair");
    let func = &f.first.doc["functions"][&nid];
    let fields = func["ioctl_fields"]["fields"]
        .as_array()
        .expect("ioctl fields");
    let got: Vec<(u64, u64, u64)> = fields
        .iter()
        .map(|f| {
            (
                f["position"].as_u64().unwrap_or(99),
                f["offset"].as_u64().unwrap_or(99),
                f["size"].as_u64().unwrap_or(99),
            )
        })
        .collect();
    assert_eq!(vec![(0, 0, 16), (1, 8, 16)], got, "{fields:#?}");
    for field in fields {
        assert_eq!("_IOW(0x80, 2, 16)", field["decoded"]);
        assert_eq!("in", field["direction"]);
        assert_eq!("0x80108002", field["command"]);
    }
    assert!(func["ioctl_fields"]["run"].is_null());
    let ioctl_faults = |doc: &Value| {
        check_value(doc, false)
            .into_iter()
            .filter(|f| f.at.contains("ioctl_fields"))
            .count()
    };
    assert_eq!(0, ioctl_faults(&f.first.doc));
    let mut planted = f.first.doc.clone();
    planted["functions"][&nid]["ioctl_fields"]["fields"][1]["offset"] = 12.into();
    assert_eq!(1, ioctl_faults(&planted));
    let control = &f.first.doc["functions"][atlas_shared::nid("sceTinyStoresPair")];
    assert!(control.get("ioctl_fields").is_none(), "{control:#}");
}

/// sceTinyConvertsErrno returns 0x80020000 | errno read through __error: recorded as converting,
/// the generated doc block's ERRNO sentence follows. The controls: errno unconverted, a constant
/// 0x80020000, and the errno-wrapper template whose errno function is not __error.
#[test]
fn test_the_errno_conversion_is_recorded_and_its_controls_are_not() {
    let Some(f) = fixture() else { return };
    let func = |name: &str| &f.first.doc["functions"][atlas_shared::nid(name)];
    let converts = func("sceTinyConvertsErrno");
    let c = &converts["errno_conversion"];
    assert_eq!(atlas_shared::nid("__error"), c["errno_function_nid"]);
    assert_eq!("0x80020000 | errno", c["error"]);
    assert!(c["method"].is_string() && c["assumes"].is_string());
    assert!(atlas_external::freebsd_man::converts_errno(converts));
    for control in [
        "sceTinyErrnoUnconverted",
        "sceTinyErrnoConstant",
        "sceTinyErrnoWrapper",
        "sceTinyScales",
    ] {
        assert!(func(control).get("errno_conversion").is_none(), "{control}");
        assert!(
            !atlas_external::freebsd_man::converts_errno(func(control)),
            "{control}"
        );
    }
}

// --- the layout, and the hole that must not be called padding -------------------------------------

/// struct WithGap is uint64 at 0, uint32 at 8, uint64 at 16, so four bytes at 12 are inside the
/// written extent and nothing touches them. ⚠ They ARE alignment padding by construction, and the
/// file still must not say so.
#[test]
fn test_the_gap_the_compiler_left_is_reported_as_a_hole() {
    let Some(f) = fixture() else { return };
    let s = &f.first.doc["structures"][format!("{LIBRARY}:{TWO_ARGS}:arg1")];
    assert_eq!(24, s["write_extent"]["bytes"]);
    let holes = s["holes"].as_array().expect("holes");
    assert_eq!(1, holes.len());
    assert_eq!(12, holes[0]["offset"]);
    assert_eq!(4, holes[0]["bytes"]);
    assert!(holes[0]["note"]
        .as_str()
        .expect("a note")
        .contains("may be padding, or a field this call had no value for"));
}

/// The control for the test above: struct WithoutGap has no gap, and neither may the measurement.
#[test]
fn test_a_structure_whose_every_byte_is_written_has_no_hole() {
    let Some(f) = fixture() else { return };
    let s = &f.first.doc["structures"][format!("{LIBRARY}:{NO_GAP}:arg0")];
    assert_eq!(24, s["write_extent"]["bytes"]);
    assert_eq!(Some(&Vec::new()), s["holes"].as_array());
}

/// ps4-abi ABI-151: sceTinyReadsPastWrite writes 8 bytes at +0 and reads 8 at +8, so its access extent (16)
/// lies past its write extent (8), both are recorded, and the file validates. The control is the
/// same record without its access extent, which the validator refuses; and fnNoGapArg, which only
/// writes, whose two extents are one number.
#[test]
fn a_read_past_the_writes_is_recorded_as_an_access_extent_apart() {
    let Some(f) = fixture() else { return };
    let key = format!(
        "{LIBRARY}:{}:arg0",
        atlas_shared::nid("sceTinyReadsPastWrite")
    );
    let s = &f.first.doc["structures"][&key];
    assert_eq!(8, s["write_extent"]["bytes"], "{s:#}");
    assert_eq!(16, s["access_extent"]["bytes"], "{s:#}");
    assert!(s["access_extent"]["assumes"]
        .as_str()
        .is_some_and(|a| a.contains("never asserted as a size")));
    assert!(check_value(&f.first.doc, true).is_empty());
    let mut stripped = f.first.doc.clone();
    stripped["structures"][&key]
        .as_object_mut()
        .expect("a record")
        .remove("access_extent");
    let faults = check_value(&stripped, true);
    assert!(
        faults
            .iter()
            .any(|x| x.code == "access-extent-missing" && x.at.contains(&key)),
        "{faults:#?}"
    );
    let only_writes = &f.first.doc["structures"][format!("{LIBRARY}:{NO_GAP}:arg0")];
    assert_eq!(
        only_writes["write_extent"]["bytes"],
        only_writes["access_extent"]["bytes"]
    );
}

/// ps4-abi ABI-152: tiny.c's module state. tiny_state is accessed by sceTinyStateSet (4 bytes written at +0,
/// 8 at +8) and sceTinyStateGet (4 read at +0 and +4): every offset and width is recorded with its
/// function, and the four accesses are one candidate range. The control: tiny_lone's two words, side
/// by side and each used by a function of its own, are two addresses and no range.
#[test]
fn a_global_structure_two_functions_access_is_one_candidate_and_strangers_are_not() {
    let Some(f) = fixture() else { return };
    let g = &f.first.doc["globals"];
    assert!(check_value(&f.first.doc, true).is_empty());
    let function = |name: &str| -> String {
        let nid = atlas_shared::nid(name);
        g["functions"]
            .as_object()
            .expect("functions")
            .iter()
            .find(|(_, v)| {
                v.as_array().is_some_and(|l| {
                    l.iter()
                        .any(|n| n.as_str() == Some(&format!("{LIBRARY}:{nid}")))
                })
            })
            .map(|(k, _)| k.clone())
            .unwrap_or_else(|| panic!("{name} is named: {g:#}"))
    };
    let seen = |fun: &str| -> Vec<(u64, Option<u64>, String)> {
        let mut out = Vec::new();
        for e in g["addresses"].as_array().expect("addresses") {
            let address = u64::from_str_radix(
                e["address"]
                    .as_str()
                    .expect("address")
                    .trim_start_matches("0x"),
                16,
            )
            .expect("hex");
            for a in e["accesses"].as_array().expect("accesses") {
                if a["function"] == fun {
                    out.push((
                        address,
                        a["width"].as_u64(),
                        a["access"].as_str().expect("access").to_string(),
                    ));
                }
            }
        }
        out.sort();
        out
    };
    let set = seen(&function("sceTinyStateSet"));
    let get = seen(&function("sceTinyStateGet"));
    assert_eq!(2, set.len(), "{set:?}");
    let base = set[0].0;
    assert_eq!(
        vec![
            (base, Some(4), "write".to_string()),
            (base + 8, Some(8), "write".to_string())
        ],
        set
    );
    assert_eq!(
        vec![
            (base, Some(4), "read".to_string()),
            (base + 4, Some(4), "read".to_string())
        ],
        get
    );
    let hex = |v: u64| format!("{v:#x}");
    let ranges = g["candidates"]["ranges"].as_array().expect("ranges");
    let state = ranges
        .iter()
        .find(|r| r["start"] == hex(base))
        .unwrap_or_else(|| panic!("tiny_state is a candidate: {ranges:#?}"));
    assert_eq!(hex(base + 16), state["end"]);
    assert_eq!(3, state["addresses"]);
    // The control: the two words are side by side, within the gap, and still no range.
    let a = seen(&function("sceTinyLoneA"));
    let b = seen(&function("sceTinyLoneB"));
    assert_eq!(1, a.len(), "{a:?}");
    assert_eq!(1, b.len(), "{b:?}");
    assert_eq!(a[0].0 + 4, b[0].0, "one array: the words are adjacent");
    assert!(
        !ranges
            .iter()
            .any(|r| r["start"] == hex(a[0].0) || r["end"] == hex(b[0].0 + 4)),
        "{ranges:#?}"
    );
    // fnBumps reaches gTinyCounter through a register (the GOT load the linker relaxed to an lea):
    // the read and the write through it are resolved, each naming how the register was known.
    let bumps = seen(&function("fnBumps"));
    let counter = bumps.iter().find(|a| a.2 == "address").expect("the lea").0;
    assert!(
        bumps
            .iter()
            .any(|a| a.0 == counter && a.1 == Some(4) && a.2.contains("write")),
        "{bumps:?}"
    );
    let through: Vec<&Value> = g["addresses"]
        .as_array()
        .expect("addresses")
        .iter()
        .flat_map(|e| e["accesses"].as_array().expect("accesses"))
        .filter(|a| a["function"] == function("fnBumps").as_str() && a["via"] != "rip")
        .collect();
    assert!(!through.is_empty(), "{bumps:?}");
    assert!(through
        .iter()
        .all(|a| a["lea"].is_string() || a["slot"].is_string()));
}

#[test]
fn test_an_access_is_recorded_as_an_access_with_its_width_and_direction() {
    let Some(f) = fixture() else { return };
    let s = &f.first.doc["structures"][format!("{LIBRARY}:{TWO_ARGS}:arg1")];
    let mut seen: Vec<(u64, u64, String)> = s["accesses"]
        .as_array()
        .expect("accesses")
        .iter()
        .map(|a| {
            (
                a["offset"].as_u64().expect("offset"),
                a["width"].as_u64().expect("width"),
                a["access"].as_str().expect("access").to_string(),
            )
        })
        .collect();
    seen.sort();
    seen.dedup();
    assert_eq!(
        vec![
            (0, 8, "write".to_string()),
            (8, 4, "write".to_string()),
            (16, 8, "write".to_string())
        ],
        seen
    );
}

/// ps4-abi decision-1: a type name is a choice and lives in names/. Nothing in measured/ may look like one.
#[test]
fn test_a_structure_is_keyed_by_where_it_was_observed_and_not_by_a_type_name() {
    let Some(f) = fixture() else { return };
    for (key, s) in f.first.doc["structures"].as_object().expect("structures") {
        let parts: Vec<&str> = key.split(':').collect();
        assert_eq!(3, parts.len(), "{key}");
        assert!(parts[0].chars().all(|c| c.is_ascii_alphanumeric()), "{key}");
        // decision-18: or what the function returns.
        if parts[2] == "ret" {
            assert_eq!(s["from"]["ret"], true, "{key}");
        } else {
            let arg = parts[2].strip_prefix("arg").expect("argN or ret");
            assert!(
                !arg.is_empty() && arg.chars().all(|c| c.is_ascii_digit()),
                "{key}"
            );
        }
        assert_eq!(s["from"]["function_nid"], parts[1]);
    }
}

// --- provenance -----------------------------------------------------------------------------------

#[test]
fn test_the_file_validates_against_the_schema() {
    let Some(f) = fixture() else { return };
    assert!(check_value(&f.first.doc, true).is_empty());
}

#[test]
fn test_the_image_sha256_is_the_digest_of_the_module_that_was_measured() {
    use sha2::{Digest, Sha256};
    let Some(f) = fixture() else { return };
    let digest = atlas_probe::report::hex_bytes(&Sha256::digest(&f.module));
    assert_eq!(digest, f.first.doc["image"]["sha256"]);
}

#[test]
fn test_the_firmware_is_the_one_given_and_never_invented() {
    let Some(f) = fixture() else { return };
    assert!(f.first.doc["image"]["firmware"]
        .as_str()
        .expect("firmware")
        .contains("built from tests/synthetic/tiny.c"));
}

/// The schema's rule, checked against a real output rather than a hand-written example.
#[test]
fn test_every_number_in_the_file_carries_a_method() {
    let Some(f) = fixture() else { return };
    let has_method = |v: &Value| v["method"].as_str().is_some_and(|m| !m.trim().is_empty());
    for (nid, func) in f.first.doc["functions"].as_object().expect("functions") {
        for side in func["arity"]
            .as_object()
            .into_iter()
            .flat_map(|a| a.values())
        {
            assert!(has_method(side), "{nid}");
        }
        for key in ["widths", "classes"] {
            for row in func[key].as_array().into_iter().flatten() {
                assert!(has_method(row), "{nid}");
            }
        }
    }
    for (key, s) in f.first.doc["structures"].as_object().expect("structures") {
        if s.get("write_extent").is_some() {
            assert!(has_method(&s["write_extent"]), "{key}");
        }
        if s.get("access_extent").is_some() {
            assert!(has_method(&s["access_extent"]), "{key}");
        }
        for a in s["accesses"].as_array().expect("accesses") {
            assert!(has_method(a), "{key}");
        }
    }
}

#[test]
fn test_the_file_says_how_to_reproduce_it_and_names_the_tools() {
    let Some(f) = fixture() else { return };
    let tools = f.first.doc["tools"].as_array().expect("tools");
    let named = |name: &str| tools.iter().find(|t| t["name"] == name);
    let ours = named("orbatlas").expect("orbatlas is named");
    assert_eq!("orbatlas-probe/1", ours["report_schema"]);
    assert!(
        named("ps4-abi").is_none(),
        "decision-11: ps4-abi's name left the file"
    );
    assert!(named("x86jit").is_some());
    assert!(tools
        .iter()
        .all(|t| t["revision"].as_str().is_some_and(|r| !r.is_empty())));
}

/// ⚠ ps4-abi ABI-1 AC4. `--sce` is how the PlayStation loader's additions reach the measuring half: an
/// argument, never a constant in probe-core. The reproduce line is the command a stranger runs.
#[test]
fn test_platform_knowledge_reaches_sigprobe_as_an_argument() {
    let Some(f) = fixture() else { return };
    let commands: Vec<&str> = f.first.doc["reproduce"]
        .as_array()
        .expect("reproduce")
        .iter()
        .filter_map(|s| s["command"].as_str())
        .collect();
    let joined = commands.join(" ");
    assert!(joined.contains("loaded by atlas_image::sce::load_spec"));
    assert!(joined.contains("atlas-cli measure --image <image>"));
    assert!(joined.contains("--import-return"));
}

/// ps4-abi ABI-6 through the ingest: one function with an ellipsis it reads, one with two fixed arguments.
#[test]
fn test_the_variadic_verdict_is_what_the_source_declares() {
    let Some(f) = fixture() else { return };
    assert_eq!(
        true,
        f.first.doc["functions"][VARIADIC]["variadic"]["value"]
    );
    assert_eq!(
        false,
        f.first.doc["functions"][FIXED_TWO]["variadic"]["value"]
    );
}

/// ⚠ fnVariadic takes ONE fixed argument; a floor from a variadic function bounds nothing about it.
#[test]
fn test_a_variadic_functions_floor_is_not_its_fixed_parameter_count() {
    let Some(f) = fixture() else { return };
    assert_ne!(Some(1), floor(&f.first.doc, VARIADIC));
}

#[test]
fn test_every_function_carries_a_variadic_verdict_or_says_the_prologue_was_not_read() {
    let Some(f) = fixture() else { return };
    for (nid, func) in f.first.doc["functions"].as_object().expect("functions") {
        let ne = &func["not_established"];
        if func.get("variadic").is_some() {
            assert!(func["variadic"]["method"]
                .as_str()
                .expect("method")
                .contains("all eight of xmm0..xmm7"));
            assert!(ne.get("variadic_fixed_count").is_some(), "{nid}");
            assert!(ne.get("variadic_scope").is_some(), "{nid}");
        } else {
            assert!(ne.get("variadic").is_some(), "{nid}");
        }
    }
}

/// ⚠ ps4-abi ABI-6 AC3: zero or one variadic export is a measured fact per function, not absence of data.
#[test]
fn test_a_module_with_no_variadic_export_records_that_per_function() {
    let Some(f) = fixture() else { return };
    let functions = f.first.doc["functions"].as_object().expect("functions");
    let verdicts: Vec<bool> = functions
        .values()
        .filter_map(|func| func["variadic"]["value"].as_bool())
        .collect();
    assert_eq!(functions.len(), verdicts.len());
    assert_eq!(1, verdicts.iter().filter(|v| **v).count());
}

/// ps4-abi decision-1 from the other side. The NID database names every export, and not one name may be
/// written out.
#[test]
fn test_no_name_from_the_nid_database_reaches_the_measured_file() {
    let Some(f) = fixture() else { return };
    let text = String::from_utf8_lossy(&f.first.bytes);
    for name in [
        "fnTwoArgs",
        "fnNoGapArg",
        "fnThreeArgs",
        "fnNoArgs",
        "fnBumps",
        "fnReadsExternal",
        "fnVariadic",
        "fnFixedTwoNoVa",
        "fnFlagsGate",
        "fnMixedDouble",
        "fnMixedInt",
        "fnSevenArgs",
        "fnEightArgs",
        "fnSixArgs",
    ] {
        assert!(
            !text.contains(name),
            "{name} belongs in names/, not measured/"
        );
    }
}

// --- returns (ps4-abi ABI-18) -----------------------------------------------------------------------------

/// tiny.c's functions all return int32_t, and for these clang writes it to eax: each records a
/// 32-bit write by an instruction inside the function, before a ret inside its own st_size.
#[test]
fn test_a_computed_int32_return_is_a_32_bit_write_inside_the_function() {
    let Some(f) = fixture() else { return };
    for nid in [NO_ARGS, BUMPS, FIXED_TWO, NO_GAP] {
        let record = &f.first.doc["functions"][nid];
        let returns = record["returns"].as_array().expect(nid);
        assert_eq!(returns.len(), 1, "{nid}");
        let r = &returns[0];
        assert_eq!(
            (&r["by"], &r["bits"], &r["import_value"], &r["task"]),
            (
                &Value::from("instruction"),
                &Value::from(32),
                &Value::from(false),
                &Value::from("ABI-18")
            ),
            "{nid}"
        );
        let address = u64::from_str_radix(
            record["address"].as_str().unwrap().trim_start_matches("0x"),
            16,
        )
        .unwrap();
        let ret_at =
            u64::from_str_radix(r["ret_at"].as_str().unwrap().trim_start_matches("0x"), 16)
                .unwrap();
        assert!(ret_at > address, "{nid}");
        assert!(record["not_established"].get("returns").is_none(), "{nid}");
    }
}

/// ⚠ The counterexample, by construction: fnTwoArgs returns int32_t, `(int32_t)(uint64_t)p`, and the
/// pinned clang writes it as `mov rax, rdi` — a 64-bit write, legal because a caller of an int32_t
/// function reads eax only. So a width is the instruction's and never the return type's: 64 bits
/// written does not make a 64-bit return.
#[test]
fn test_an_int32_return_can_be_a_64_bit_write() {
    let Some(f) = fixture() else { return };
    let r = &f.first.doc["functions"][TWO_ARGS]["returns"][0];
    assert_eq!(r["by"], "instruction");
    assert_eq!(r["bits"], 64);
    assert_eq!(r["import_value"], false);
}

/// The control: fnReadsExternal returns an int32_t too, but one read through an imported global,
/// which the probe answers with the import's placeholder. The width is the same; the value is
/// another module's, and the record says so.
#[test]
fn test_a_return_read_through_an_import_is_marked_as_the_imports_value() {
    let Some(f) = fixture() else { return };
    let r = &f.first.doc["functions"][READS_EXTERNAL]["returns"][0];
    assert_eq!(r["by"], "instruction");
    assert_eq!(r["bits"], 32);
    assert_eq!(r["import_value"], true);
}

// --- the control on reproducibility ---------------------------------------------------------------

#[test]
fn test_one_more_argument_in_the_source_moves_the_measured_floor() {
    let Some(f) = fixture() else { return };
    assert_eq!(Some(3), floor(&f.first.doc, THREE_ARGS));
    assert_eq!(Some(4), floor(&f.variant.doc, THREE_ARGS));
}

#[test]
fn test_a_different_module_gets_a_different_sha256() {
    let Some(f) = fixture() else { return };
    assert_ne!(
        f.first.doc["image"]["sha256"],
        f.variant.doc["image"]["sha256"]
    );
}

/// And the ones that did not change must not move, or the ingest is reporting noise.
#[test]
fn test_the_functions_that_did_not_change_measure_the_same() {
    let Some(f) = fixture() else { return };
    for nid in [TWO_ARGS, NO_GAP] {
        assert_eq!(
            f.first.doc["functions"][nid].get("arity"),
            f.variant.doc["functions"][nid].get("arity"),
            "{nid}"
        );
    }
}

// --- malformed input is a result, not a panic -----------------------------------------------------

/// Every truncation of a real SCE module either parses or is refused; none panics. This tool is
/// pointed at binaries nobody documented.
#[test]
fn every_truncation_of_the_module_is_refused_or_read_and_never_panics() {
    let Some(f) = fixture() else { return };
    let step = (f.module.len() / 97).max(1);
    let mut refused = 0;
    for len in (0..f.module.len()).step_by(step) {
        if SceImage::parse(&f.module[..len]).is_err() {
            refused += 1;
        }
    }
    assert!(refused > 0, "a truncated module was refused at least once");
    assert!(SceImage::parse(&f.module).is_ok());
}

#[test]
fn garbage_is_not_an_sce_image() {
    assert!(SceImage::parse(b"").is_err());
    assert!(SceImage::parse(b"\x7fELF").is_err());
    assert!(SceImage::parse(&[0x7f; 4096]).is_err());
}

// --- holes, without a module ----------------------------------------------------------------------

#[test]
fn holes_are_what_no_access_reached_and_a_read_counts() {
    // Writes at 0..8 and 16..24, a read at 8..10: the hole is 10..16, not 8..16.
    assert_eq!(vec![(10, 6)], holes(&[(0, 8), (16, 8), (8, 2)], 24));
    assert_eq!(Vec::<(u64, u64)>::new(), holes(&[(0, 24)], 24));
    assert_eq!(vec![(0, 4), (8, 4)], holes(&[(4, 4)], 12));
}

/// ps4-abi ABI-30: fnFlagsGate refuses a flags word with high bits before touching its other arguments, so
/// the ordinary run, whose planted values have high bits, establishes only the flags word, read as
/// an operand (ps4-abi ABI-130). The run that plants 0 in the first argument reaches all three, and the
/// floor says it came from there.
#[test]
fn a_floor_the_ordinary_run_misses_comes_from_the_path_that_reaches_it() {
    let f = fixture().expect("built");
    let nid = atlas_shared::nid("fnFlagsGate");
    let floor = &f.first.doc["functions"][&nid]["arity"]["floor"];
    assert_eq!(floor["value"], 3, "{floor}");
    assert_eq!(floor["planted"], "arg0=0, imports return 0");
    assert_eq!(floor["ordinary_run"], 1, "{floor}");
    // The control: the ordinary run alone, on the same module, establishes the flags word alone.
    let module =
        atlas_probe::Module::parse_with(&f.module, &atlas_image::sce::load_spec()).expect("parses");
    let image = SceImage::parse(&f.module).expect("an SCE image");
    let export = image
        .exports
        .iter()
        .find(|e| e.nid == nid)
        .expect("exported");
    let sig = atlas_probe::probe(
        &module,
        export.address,
        &atlas_probe::ProbeConfig::default(),
    )
    .expect("probes");
    assert_eq!(sig.arity, atlas_probe::Arity::AtLeast(1));
    // And a function the ordinary run already bounds keeps its floor without a planted note.
    let two = &f.first.doc["functions"][TWO_ARGS]["arity"]["floor"];
    assert_eq!(two["value"], 2);
    assert!(two.get("planted").is_none());
}

/// ps4-abi ABI-38: fnMixedDouble takes a double between two integers. The double arrives in xmm0 and only
/// feeds arithmetic, and the record gives it a float floor of 1 beside an integer floor of 2 — rdi
/// and rsi, since the double takes no integer register. fnMixedInt, the same function with an
/// integer in its place, is the control: no float floor, three integer arguments, and the absence
/// stated as what a path does not show.
#[test]
fn a_double_among_integers_gets_a_float_floor_and_its_integer_twin_none() {
    let f = fixture().expect("built");
    let functions = &f.first.doc["functions"];
    let double = &functions[atlas_shared::nid("fnMixedDouble")];
    assert_eq!(double["float_arity"]["floor"]["value"], 1, "{double}");
    assert_eq!(double["float_arity"]["floor"]["task"], "ABI-38");
    assert_eq!(double["arity"]["floor"]["value"], 2, "{double}");
    assert!(double["not_established"].get("float_arguments").is_none());
    let int = &functions[atlas_shared::nid("fnMixedInt")];
    assert!(int.get("float_arity").is_none(), "{int}");
    assert_eq!(int["arity"]["floor"]["value"], 3, "{int}");
    assert!(int["not_established"]["float_arguments"]
        .as_str()
        .is_some_and(|s| s.contains("only a ceiling from its callers")));
}

/// ps4-abi ABI-31: seven and eight integer arguments put one and two eightbytes on the stack, and the
/// records count them in eightbytes, apart from the integer registers. The controls: six arguments put nothing there, and
/// fnVariadic, whose va_arg walks the same area, gets no stack floor although its run read it.
#[test]
fn stack_arguments_get_a_floor_in_eightbytes_and_a_variadic_read_does_not() {
    let f = fixture().expect("built");
    let functions = &f.first.doc["functions"];
    for (name, slots) in [("fnSevenArgs", 1), ("fnEightArgs", 2)] {
        let r = &functions[atlas_shared::nid(name)];
        assert_eq!(r["stack_arity"]["floor"]["value"], slots, "{name}: {r}");
        assert_eq!(r["stack_arity"]["floor"]["task"], "ABI-31");
    }
    let six = &functions[atlas_shared::nid("fnSixArgs")];
    assert!(six.get("stack_arity").is_none(), "{six}");
    assert!(six["not_established"]["stack_arity"].is_string());
    let nid = atlas_shared::nid("fnVariadic");
    let variadic = &functions[&nid];
    assert!(variadic.get("stack_arity").is_none(), "{variadic}");
    assert!(variadic["not_established"]["stack_arity"]
        .as_str()
        .is_some_and(|s| s.contains("va_arg")));
    // The control's premise: with a count of eight planted, va_arg walks past the register save
    // area and reads above the return address.
    let module =
        atlas_probe::Module::parse_with(&f.module, &atlas_image::sce::load_spec()).expect("parses");
    let image = SceImage::parse(&f.module).expect("an SCE image");
    let export = image
        .exports
        .iter()
        .find(|e| e.nid == nid)
        .expect("exported");
    let mut config = atlas_probe::ProbeConfig::default();
    config.plant[0] = Some(8);
    let sig = atlas_probe::probe(&module, export.address, &config).expect("probes");
    assert!(
        !sig.stack_reads.is_empty(),
        "fnVariadic read no stack argument slot"
    );
}

// --- ps4-abi ABI-53: where an argument goes -----------------------------------------------------------------

/// sceTinyPassesSecond's second argument reaches sceTinyTakesPath's first whole: a moved internal
/// edge, its callee named by the export at the call's target. The control: sceTinyPassesComputed
/// passes a value computed from both, and nothing from its second argument arrives there.
#[test]
fn an_argument_passed_on_unchanged_is_a_flow_and_a_computed_one_is_not() {
    let Some(f) = fixture() else { return };
    let nid = atlas_shared::nid;
    let edges = |name: &str| {
        f.first.doc["functions"][nid(name)]["flows"]["edges"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    };
    let passed = edges("sceTinyPassesSecond");
    let edge = passed
        .iter()
        .find(|e| e["position"] == 1)
        .unwrap_or_else(|| panic!("no edge from argument 1: {passed:?}"));
    assert_eq!("internal", edge["to"]);
    assert_eq!(0, edge["callee_position"]);
    assert_eq!(true, edge["moved"]);
    assert_eq!(serde_json::json!([nid("sceTinyTakesPath")]), edge["nids"]);
    // Its second argument is still in rsi at the call, untouched: an unmoved edge, which shows only
    // that the callee could read it. Nothing from it arrives at the parameter the path goes to.
    let computed = edges("sceTinyPassesComputed");
    let arrives =
        |e: &Value| e["position"] == 1 && (e["moved"] == true || e["callee_position"] == 0);
    assert!(!computed.iter().any(arrives), "{computed:?}");
    assert_eq!(check_value(&f.first.doc, true), Vec::new());
}

// --- ps4-abi ABI-77: where a field's contents go ------------------------------------------------------------

/// sceTinyPassesField's o->mode (+4) reaches sceTinyTakesMode's first parameter and is logged under
/// "mode", and o->path (+8) reaches sceTinyTakesBuffer's: each recorded on the layout, with the load
/// it came from. The control: sceTinyPassesFieldComputed passes and logs values computed from the
/// same fields, and nothing from any field arrives.
#[test]
fn a_field_passed_on_is_a_field_flow_and_a_computed_one_is_not() {
    let Some(f) = fixture() else { return };
    let nid = atlas_shared::nid;
    let layout =
        |name: &str| f.first.doc["structures"][format!("{LIBRARY}:{}:arg0", nid(name))].clone();
    let passes = layout("sceTinyPassesField");
    let edges = passes["field_flows"]["edges"]
        .as_array()
        .cloned()
        .unwrap_or_else(|| panic!("no field_flows: {passes:#}"));
    let mode = edges
        .iter()
        .find(|e| e["offset"] == 4 && e["to"] == "internal")
        .unwrap_or_else(|| panic!("o->mode reaches no internal callee: {edges:?}"));
    assert_eq!(serde_json::json!([nid("sceTinyTakesMode")]), mode["nids"]);
    assert_eq!(0, mode["callee_position"]);
    assert_eq!(4, mode["width"]);
    assert_eq!(32, mode["bits"]);
    // The load is an access of the layout, at the same instruction.
    let read_at = mode["read_at"].as_str().expect("read_at");
    assert!(passes["accesses"]
        .as_array()
        .expect("accesses")
        .iter()
        .any(|a| a["offset"] == 4 && a["access"] == "read" && a["at"] == read_at));
    let path = edges
        .iter()
        .find(|e| e["offset"] == 8)
        .unwrap_or_else(|| panic!("o->path reaches nothing: {edges:?}"));
    assert_eq!("internal", path["to"]);
    assert_eq!(serde_json::json!([nid("sceTinyTakesBuffer")]), path["nids"]);
    assert_eq!(8, path["width"]);
    assert_eq!(64, path["bits"]);
    // The callee the path reaches is a pointer by its own measurement, which is what the TUI reads
    // beside the edge for a `void *`.
    assert!(
        f.first.doc["functions"][nid("sceTinyTakesBuffer")]["classes"]
            .as_array()
            .is_some_and(|c| c
                .iter()
                .any(|c| c["position"] == 0 && c["class"] == "pointer"))
    );
    // The extent the write of o->done gives, which fields are named in.
    assert_eq!(24, passes["write_extent"]["bytes"]);
    let logs = passes["field_logs"]["logs"]
        .as_array()
        .cloned()
        .unwrap_or_else(|| panic!("no field_logs: {passes:#}"));
    assert!(
        logs.iter().any(|l| l["offset"] == 4
            && l["word"] == "mode"
            && l["string"] == "tiny: open failed, mode=%d"
            && l["string_position"] == 0
            && l["value_position"] == 1),
        "{logs:?}"
    );

    let computed = layout("sceTinyPassesFieldComputed");
    assert!(
        computed["accesses"]
            .as_array()
            .is_some_and(|a| a.len() >= 2),
        "the control reads both fields: {computed:#}"
    );
    assert!(computed.get("field_flows").is_none(), "{computed:#}");
    assert!(computed.get("field_logs").is_none(), "{computed:#}");
    assert_eq!(check_value(&f.first.doc, true), Vec::new());
}

// --- SDK gates (ps4-abi ABI-112, decision-29 §5) -----------------------------------------------------------

/// tiny.c's gates: the two forms are read with their threshold, their arms are run apart and
/// differ where tiny.c makes them differ, and the record's own run is the newest arm's. Each control
/// takes one part of the pattern away and gives no gate at all.
#[test]
fn sdk_gates_are_read_and_each_arm_is_run_apart() {
    let Some(f) = fixture() else { return };
    let record = |name: &str| &f.first.doc["functions"][atlas_shared::nid(name)];
    for name in [
        "sceTinySdkGate",
        "sceTinySdkGateLoad",
        "sceTinySdkViaCallee",
    ] {
        let r = record(name);
        let g = &r["sdk_gates"];
        assert_eq!("ABI-112", g["task"], "{name}: {r:#}");
        let gates = g["gates"].as_array().expect("gates");
        assert_eq!(1, gates.len(), "{name}: {gates:?}");
        assert_eq!("0x05000000", gates[0]["threshold"], "{name}");
        assert_eq!(
            atlas_shared::nid("sceKernelGetCompiledSdkVersion"),
            gates[0]["callee_nid"],
            "{name}"
        );
        let arms = g["arms"].as_array().expect("arms");
        assert_eq!(2, arms.len(), "{name}: {arms:?}");
        assert_eq!(
            serde_json::json!({"from": null, "below": "0x05000000"}),
            arms[0]["sdk"],
            "{name}"
        );
        assert_eq!(
            serde_json::json!({"from": "0x05000000", "below": null}),
            arms[1]["sdk"],
            "{name}"
        );
        assert_eq!(serde_json::json!([592]), arms[0]["syscalls"], "{name}");
        assert_eq!(serde_json::json!([659]), arms[1]["syscalls"], "{name}");
        // The newest arm reads the second argument, the lower one no argument at all.
        assert_eq!(serde_json::json!(2), arms[1]["floor"], "{name}");
        assert_eq!(Value::Null, arms[0]["floor"], "{name}");
        assert_eq!(g["declared"], arms[1]["sdk"], "{name}");
        assert_eq!(
            "0x05000000", r["assumptions"]["compiled_sdk_version"],
            "{name}"
        );
        // The record's own facts are the declared arm's: 659 reached, and not 592.
        let own: Vec<u64> = r["syscalls"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s["nr"].as_u64())
            .collect();
        assert_eq!(vec![659], own, "{name}: {r:#}");
    }
    let direct = &record("sceTinySdkGate")["sdk_gates"];
    // The floor is measured on the upper arm only: missing coverage, not a difference (owner,
    // 2026-09-27; gates::measured_differ).
    assert!(direct["arms"][0]["floor"].is_null() && !direct["arms"][1]["floor"].is_null());
    assert_eq!(
        serde_json::json!(["syscalls", "stub_calls"]),
        direct["differs"]
    );
    assert_eq!("jb", direct["gates"][0]["condition"]);
    assert_eq!(
        serde_json::json!([{"at": direct["gates"][0]["substituted"][0]["at"], "value": "0x00000000"}]),
        direct["gates"][0]["substituted"]
    );
    assert_eq!(serde_json::json!([592]), direct["arms"][0]["stub_calls"]);
    assert_eq!(serde_json::json!([659]), direct["arms"][1]["stub_calls"]);
    let load = &record("sceTinySdkGateLoad")["sdk_gates"]["gates"][0];
    assert_eq!(
        ("jbe", "0x04ffffff"),
        (
            load["condition"].as_str().expect("a condition"),
            load["constant"].as_str().expect("a constant")
        )
    );
    // The gate of a callee lies in the callee, and the caller's own code calls no stub.
    let via = &record("sceTinySdkViaCallee")["sdk_gates"];
    assert_ne!(
        record("sceTinySdkViaCallee")["address"],
        via["gates"][0]["in"]
    );
    assert_eq!(serde_json::json!(["syscalls"]), via["differs"]);
    for control in [
        "sceTinySdkOtherCallee",
        "sceTinySdkCmpRegister",
        "sceTinySdkNoBranch",
    ] {
        let r = record(control);
        assert!(r.get("sdk_gates").is_none(), "{control}: {r:#}");
        assert!(
            r["assumptions"].get("compiled_sdk_version").is_none(),
            "{control}"
        );
    }
    assert_eq!(check_value(&f.first.doc, true), Vec::new());
}

/// tiny.c built with -DTINY_SDK_REACH and an `.eh_frame_hdr` (ATL-60.1), measured.
fn reach_fixture() -> &'static Value {
    static REACH: OnceLock<Result<Value, String>> = OnceLock::new();
    let built = REACH.get_or_init(|| {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let built = atlas_testkit::sce::build_exporting(
            &dir,
            &[
                "-DTINY_SDK_REACH",
                "-fasynchronous-unwind-tables",
                "-Wl,--eh-frame-hdr",
            ],
            &[
                "sceTinySdkTailJump",
                "sceTinySdkCallJump",
                "sceTinySdkDeep",
                "sceTinySdkDeepest",
                "sceTinySdkPassThrough",
                "sceTinySdkTooDeep",
                "sceTinySdkJumpInto",
                "sceTinySdkIndirect",
            ],
        )
        .map(|module| run_ingest(&module).doc);
        std::fs::remove_dir_all(&dir).ok();
        built
    });
    match built {
        Ok(doc) => doc,
        Err(why) => panic!("atlas-testkit could not build tiny.c with -DTINY_SDK_REACH:\n{why}"),
    }
}

/// ATL-60.1: a gate is read in every function the export's code reaches through direct calls and
/// tail jumps, at most six calls deep, each with how it is reached, and its arms are run as a
/// gate's own. The controls: one call deeper than the bound, and a jump that lands where no
/// function starts, and a call through a register give no gate, though the run reaches the same
/// one. A function whose own gates cannot be read (an indirect jump) is passed through.
#[test]
fn sdk_gates_are_read_through_tail_jumps_and_deeper_calls() {
    let doc = reach_fixture();
    let record = |name: &str| &doc["functions"][atlas_shared::nid(name)];
    let gated = record("sceTinySdkGatedCallee")["address"].clone();
    for (name, how, depth) in [
        ("sceTinySdkGatedCallee", "own", 0),
        ("sceTinySdkViaCallee", "call", 1),
        ("sceTinySdkTailJump", "tail_jump", 0),
        ("sceTinySdkCallJump", "tail_jump", 1),
        ("sceTinySdkDeep", "call", 2),
        ("sceTinySdkDeepest", "call", 6),
        ("sceTinySdkPassThrough", "call", 2),
    ] {
        let r = record(name);
        let g = &r["sdk_gates"];
        let gates = g["gates"].as_array().expect("gates");
        assert_eq!(1, gates.len(), "{name}: {r:#}");
        assert_eq!(gated, gates[0]["in"], "{name}");
        assert_eq!("0x05000000", gates[0]["threshold"], "{name}");
        assert_eq!(serde_json::json!(how), gates[0]["reached"]["how"], "{name}");
        assert_eq!(
            serde_json::json!(depth),
            gates[0]["reached"]["depth"],
            "{name}"
        );
        assert_eq!(
            how == "own",
            gates[0]["reached"]["from"].is_null(),
            "{name}"
        );
        // Each arm run apart, as at a gate of the export's own code: the run reaches the gate,
        // and the arms differ in the stub each side calls.
        let arms = g["arms"].as_array().expect("arms");
        assert_eq!(2, arms.len(), "{name}");
        assert_eq!(serde_json::json!([592]), arms[0]["syscalls"], "{name}");
        assert_eq!(serde_json::json!([659]), arms[1]["syscalls"], "{name}");
        assert_eq!(
            "0x05000000", r["assumptions"]["compiled_sdk_version"],
            "{name}"
        );
    }
    // The call that went into the gate's function, named by its address.
    let deep = &record("sceTinySdkDeep")["sdk_gates"]["gates"][0]["reached"]["from"];
    assert!(deep.as_str().is_some_and(|a| a.starts_with("0x")), "{deep}");
    // Read from the code, not from the ordinary run: a gate that run never reaches is read, and
    // its arms are run; the path of ps4-abi ABI-30 that plants 0 reaches it, so the floors differ.
    let unreached = &record("sceTinySdkUnreached")["sdk_gates"];
    assert_eq!("call", unreached["gates"][0]["reached"]["how"]);
    assert_eq!(serde_json::json!(["floor"]), unreached["differs"]);
    for control in [
        "sceTinySdkTooDeep",
        "sceTinySdkJumpInto",
        "sceTinySdkIndirect",
    ] {
        let r = record(control);
        assert!(r.get("sdk_gates").is_none(), "{control}: {r:#}");
        // The run went through the gate all the same: it reached the 659 stub's syscall.
        let own: Vec<u64> = r["syscalls"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s["nr"].as_u64())
            .collect();
        assert!(!own.is_empty(), "{control}: {r:#}");
    }
    assert_eq!(check_value(doc, true), Vec::new());
}

// --- stub calls (ps4-abi ABI-85, decision-27) --------------------------------------------------------------

/// tiny.c's four stub callers, read into `stub_calls`: the exact shape gives its three registers,
/// and each control takes away what it tests. A moved argument, an intervening write and another
/// stub each change the fact; a callee that is not the stub's exact shape gives no fact at all.
#[test]
fn stub_calls_are_read_with_their_unchanged_registers_and_each_control_changes_them() {
    let Some(f) = fixture() else { return };
    let calls = |name: &str| -> Option<(u64, Vec<String>, Value)> {
        let s = &f.first.doc["functions"][atlas_shared::nid(name)]["stub_calls"];
        if s.is_null() {
            return None;
        }
        assert_eq!("ABI-85", s["task"], "{name}");
        let calls = s["calls"].as_array().expect("calls");
        assert_eq!(1, calls.len(), "{name}: {calls:?}");
        let c = &calls[0];
        let unchanged = c["unchanged"]
            .as_array()
            .expect("unchanged")
            .iter()
            .map(|r| r.as_str().expect("a register").to_string())
            .collect();
        Some((
            c["nr"].as_u64().expect("nr"),
            unchanged,
            c["stub_nid"].clone(),
        ))
    };
    let regs = |r: &[&str]| r.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(
        Some((592, regs(&["rdi", "rsi", "rdx"]), Value::Null)),
        calls("sceTinyStubRestores"),
        "the stub is hidden, so it has no NID"
    );
    assert_eq!(
        Some((592, regs(&["rdi", "rdx"]), Value::Null)),
        calls("sceTinyStubMoved")
    );
    assert_eq!(
        Some((659, regs(&["rdi", "rsi"]), Value::Null)),
        calls("sceTinyStubClobbered")
    );
    assert_eq!(None, calls("sceTinyStubNotAStub"));
    assert_eq!(check_value(&f.first.doc, true), Vec::new());
}

// --- atlas-choices' recorded measurements (ATL-5.6) ------------------------------------------------

/// atlas-choices' tests read two measurements regenerated by `cargo xtask record` over
/// tiny.c built with `-DTINY_VERSIONS` (9.00, exporting sceTinyGrows) and `-DTINY_VERSIONS
/// -DTINY_VERSIONS_NEWER` (11.00, and sceTinyAddedLater), cut to the functions and layouts they need (and written as JSON by the cut, not by `render`).
/// This ingest over the same builds, cut the same way, is the same document but for the revision.
/// The control: each build's measurement, cut to the other's keys, is not the other's recording.
#[test]
fn the_recorded_measurements_are_what_this_ingest_gives() {
    recorded_measurements(false);
}

#[test]
#[ignore = "writes synthetic recordings: cargo xtask record"]
fn record_synthetic_measurements() {
    assert_eq!(
        std::env::var("ORBATLAS_RECORD").as_deref(),
        Ok("synthetic-measurements")
    );
    recorded_measurements(true);
}

fn recorded_measurements(write: bool) {
    let recorded = [
        (
            "9.00",
            &["-DTINY_VERSIONS"][..],
            &["sceTinyGrows"][..],
            include_str!("../../atlas-choices/tests/recorded/tiny-9.00.json"),
        ),
        (
            "11.00",
            &["-DTINY_VERSIONS", "-DTINY_VERSIONS_NEWER"][..],
            &["sceTinyGrows", "sceTinyAddedLater"][..],
            include_str!("../../atlas-choices/tests/recorded/tiny-11.00.json"),
        ),
    ];
    let scratch = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let measure = |firmware: &str, flags: &[&str], also: &[&str]| -> Value {
        let module = atlas_testkit::sce::build_exporting(&scratch.join(firmware), flags, also)
            .unwrap_or_else(|e| panic!("tiny.c {flags:?}: {e}"));
        let options = Options {
            library: LIBRARY.into(),
            firmware: Some(firmware.into()),
            source_path: Some("tests/synthetic/tiny.c".into()),
            ..Options::default()
        };
        ingest(&module, &options).expect("the ingest runs")
    };
    let cut = |mut doc: Value, like: &Value| -> Value {
        let top = like.as_object().expect("an object");
        doc.as_object_mut()
            .expect("an object")
            .retain(|k, _| top.contains_key(k));
        for key in ["functions", "structures"] {
            let keep = like[key].as_object().expect(key);
            doc[key]
                .as_object_mut()
                .expect(key)
                .retain(|k, _| keep.contains_key(k));
        }
        // Only the measuring tool's digest and note may differ; the executor pin must match.
        doc["tools"][0] = like["tools"][0].clone();
        doc
    };
    let mut docs = Vec::new();
    for (firmware, flags, also, text) in recorded {
        // Accept the historical schema spelling as well (decision-11).
        let want: Value =
            serde_json::from_str(&atlas_testkit::rename::renamed(text)).expect("recorded JSON");
        let doc = measure(firmware, flags, also);
        let want = if write {
            let tools = doc["tools"].clone();
            let mut projected = cut(doc.clone(), &want);
            projected["tools"] = tools;
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
                "../atlas-choices/tests/recorded/tiny-{firmware}.json"
            ));
            let mut text = Vec::new();
            let formatter = serde_json::ser::PrettyFormatter::with_indent(b" ");
            let mut serializer = serde_json::Serializer::with_formatter(&mut text, formatter);
            serde::Serialize::serialize(&projected, &mut serializer)
                .expect("serialize measurement");
            std::fs::write(path, text).expect("write synthetic measurement");
            projected
        } else {
            assert!(
                cut(doc.clone(), &want) == want,
                "{firmware}: not the recorded measurement"
            );
            // Provenance is checked too: a missing executor revision must fail equality.
            let mut without_executor = doc.clone();
            without_executor["tools"][1]["revision"] = Value::Null;
            assert_ne!(cut(without_executor, &want), want);
            want
        };
        docs.push((doc, want));
    }
    let (older, newer) = (&docs[0], &docs[1]);
    assert!(cut(older.0.clone(), &newer.1) != newer.1);
    assert!(cut(newer.0.clone(), &older.1) != older.1);
    let _ = std::fs::remove_dir_all(&scratch);
}

/// ATL-66.3: a PS5 module is measured with PS5's loader (atlas-image's `Platform::Ps5`), into a file
/// that says `image.platform: "ps5"` and validates; tiny.c's code gives the floors it gives as a PS4
/// module, and a function that reaches a syscall says the kernel's arity is not established, since
/// PS5 has no syscall table (decision-20). The controls: the PS4 module's file names no platform
/// (absent means PS4) and has no such entry; the PS5 module filed as PS4's is refused, and PS5 with
/// FreeBSD's table is refused.
#[test]
fn a_ps5_image_is_measured_with_its_own_loader_and_borrows_nothing_of_ps4() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let module = atlas_testkit::sce::build_ps5(&dir, &[]).unwrap_or_else(|e| panic!("{e}"));
    let options = Options {
        library: LIBRARY.into(),
        firmware: Some("n/a".into()),
        source_path: Some("tests/synthetic/tiny.c".into()),
        ..Options::default()
    };
    let five = ingest(&module, &options).unwrap_or_else(|e| panic!("{e}"));
    let ps4 = build_module(&dir.join("ps4"), &[]).unwrap_or_else(|e| panic!("{e}"));
    let four = ingest(&ps4, &options).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(five["image"]["platform"], "ps5");
    assert!(
        four["image"].get("platform").is_none(),
        "{:#}",
        four["image"]
    );
    assert_eq!(check_value(&five, true), vec![]);
    let floor = |doc: &Value, nid: &str| doc["functions"][nid]["arity"]["floor"]["value"].clone();
    for nid in [TWO_ARGS, NO_GAP, THREE_ARGS, NO_ARGS, FIXED_TWO] {
        assert_eq!(floor(&five, nid), floor(&four, nid), "{nid}");
    }
    assert!(five["reproduce"][0]["command"]
        .as_str()
        .is_some_and(|c| c.contains("Platform::Ps5's load_spec")));
    let syscalls = atlas_shared::nid("sceTinySyscalls");
    let open = &five["functions"][&syscalls]["not_established"]["kernel_arity"];
    assert!(
        open.as_str()
            .is_some_and(|s| s.contains("PS5 has no syscall table")),
        "{open}"
    );
    assert!(four["functions"][&syscalls]["not_established"]
        .get("kernel_arity")
        .is_none());
    // Filed as PS4's, the PS5 image is refused; filed as PS5's, measured.
    let filed = |p| Options {
        platform: Some(p),
        ..options.clone()
    };
    let why = ingest(&module, &filed(atlas_image::sce::Platform::Ps4))
        .expect_err("refused")
        .to_string();
    assert!(
        why.contains("laid out for ps5, measured here as ps4's"),
        "{why}"
    );
    assert!(ingest(&module, &filed(atlas_image::sce::Platform::Ps5)).is_ok());
    let why = ingest(&ps4, &filed(atlas_image::sce::Platform::Ps5))
        .expect_err("refused")
        .to_string();
    assert!(
        why.contains("laid out for ps4, measured here as ps5's"),
        "{why}"
    );
    // FreeBSD's table is PS4's: a PS5 measurement given it is refused, PS4's takes it.
    let table = atlas_measure::ingest::KernelTable {
        arity: [(73, 2)].into_iter().collect(),
        commit: "c".into(),
        sha256: "s".into(),
        ..Default::default()
    };
    let with_table = Options {
        kernel_table: Some(table),
        ..options.clone()
    };
    let why = ingest(&module, &with_table)
        .expect_err("refused")
        .to_string();
    assert!(
        why.contains("measured with no kernel syscall table"),
        "{why}"
    );
    assert!(ingest(&ps4, &with_table).is_ok());
    std::fs::remove_dir_all(&dir).ok();
}

/// ATL-68: an export of a PS5 module whose code is a syscall stub records the number the stub puts
/// in rax at its NID, a number only, with how it was read; the file validates, and the number is
/// the one its run reached. The controls: mov eax in place of mov rax, and the stub after a nop,
/// record none, nor does a function that makes syscalls through no stub of its own
/// (sceTinySyscalls); the same exports built as a PS4 module record none (PS4's files keep their
/// bytes).
#[test]
fn a_ps5_exports_syscall_stub_records_its_number_at_its_nid() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let stubs = [
        "sceTinySyscallStub",
        "sceTinySyscallMovEax",
        "sceTinySyscallLate",
    ];
    let flags = ["-DTINY_SYSCALL_STUBS"];
    let options = Options {
        library: LIBRARY.into(),
        firmware: Some("n/a".into()),
        source_path: Some("tests/synthetic/tiny.c".into()),
        ..Options::default()
    };
    let five = atlas_testkit::sce::build_ps5_exporting(&dir.join("ps5"), &flags, &stubs)
        .unwrap_or_else(|e| panic!("{e}"));
    let five = ingest(&five, &options).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(check_value(&five, true), vec![]);
    let record = |doc: &Value, name: &str| doc["functions"][atlas_shared::nid(name)].clone();
    let stub = record(&five, "sceTinySyscallStub");
    let read = &stub["syscall_stub"];
    assert_eq!(read["nr"], 0x14, "{stub:#}");
    assert_eq!(read["task"], "ATL-68");
    assert!(read["method"].is_string() && read["assumes"].is_string());
    let keys: Vec<&String> = read.as_object().expect("an object").keys().collect();
    assert_eq!(keys, ["assumes", "method", "nr", "task"], "a number only");
    assert_eq!(stub["syscalls"][0]["nr"], 0x14, "the run reached the same");
    for control in [
        "sceTinySyscallMovEax",
        "sceTinySyscallLate",
        "sceTinySyscalls",
    ] {
        let r = record(&five, control);
        assert!(r.is_object(), "{control} is measured");
        assert!(r.get("syscall_stub").is_none(), "{control}: {r:#}");
    }
    let four = atlas_testkit::sce::build_exporting(&dir.join("ps4"), &flags, &stubs)
        .unwrap_or_else(|e| panic!("{e}"));
    let four = ingest(&four, &options).unwrap_or_else(|e| panic!("{e}"));
    let on_ps4 = record(&four, "sceTinySyscallStub");
    assert_eq!(on_ps4["syscalls"][0]["nr"], 0x14);
    assert!(on_ps4.get("syscall_stub").is_none(), "{on_ps4:#}");
    std::fs::remove_dir_all(&dir).ok();
}

/// decision-18: sceTinyScales leaves rax holding `&tiny_scaled`, an lea, at its return, so the
/// run sees it hand out a pointer into module state (the run cannot tell a void function's
/// scratch from a return value, ABI-18), and the file holds a return layout of it,
/// `<library>:<nid>:ret`, from every function's accesses to that range (sceTinyScales' and
/// sceTinyScalesConstant's writes) by their offset from the returned pointer, and validates.
/// The controls: __error returns `&tiny_errno_slot`, a lone address and no candidate range, and
/// sceTinyErrnoConstant a number: neither has a return layout.
#[test]
fn what_a_function_hands_out_is_a_return_layout() {
    let Some(f) = fixture() else { return };
    let doc = &f.first.doc;
    let key = format!("{LIBRARY}:{}:ret", atlas_shared::nid("sceTinyScales"));
    let layout = &doc["structures"][&key];
    assert_eq!(layout["from"]["ret"], true, "{key}: {layout:#}");
    assert!(layout["from"].get("arg").is_none(), "{layout:#}");
    let handed = &layout["handed_out"];
    let address = handed["address"].as_str().expect("an address");
    assert_eq!(
        handed["range"]["start"].as_str(),
        Some(address),
        "{handed:#}"
    );
    let accesses = layout["accesses"].as_array().expect("accesses");
    assert!(
        accesses
            .iter()
            .any(|a| a["offset"] == 0 && a["access"] == "write" && a["width"] == 4),
        "tiny_scaled[0] is written, 4 bytes at +0: {layout:#}"
    );
    assert_eq!(
        4,
        accesses.len(),
        "two functions write both words: {layout:#}"
    );
    assert_eq!(8, layout["write_extent"]["bytes"], "{layout:#}");
    assert_eq!(8, layout["access_extent"]["bytes"], "{layout:#}");
    assert!(accesses.iter().all(|a| a["zero"].is_null()), "{layout:#}");
    assert!(
        check_value(doc, true).is_empty(),
        "{:?}",
        check_value(doc, true)
    );
    for control in ["__error", "sceTinyErrnoConstant"] {
        let key = format!("{LIBRARY}:{}:ret", atlas_shared::nid(control));
        assert!(doc["structures"].get(&key).is_none(), "{control}");
    }
    let rets = doc["structures"]
        .as_object()
        .expect("structures")
        .keys()
        .filter(|k| k.ends_with(":ret"))
        .count();
    assert_eq!(1, rets, "only sceTinyScales hands module state out");
}

/// ATL-59.24: every data object the library exports is recorded by its NID, with its address and
/// the size the symbol table gives (tiny.c built exporting gTinyCounter, an int32_t), and the file
/// validates. The controls: no function is listed among them, and the module that exports no
/// object has no record.
#[test]
fn an_exported_object_is_recorded_with_its_size() {
    let Some(f) = fixture() else { return };
    assert!(
        f.first.doc.get("objects").is_none(),
        "control: tiny.c alone exports none"
    );
    let scratch = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let module = atlas_testkit::sce::build_exporting(&scratch, &[], &["gTinyCounter"])
        .expect("tiny.c exporting gTinyCounter");
    let measured = run_ingest(&module);
    std::fs::remove_dir_all(&scratch).ok();
    let doc = &measured.doc;
    let objects = doc["objects"].as_object().expect("an object is exported");
    assert!(!objects.is_empty());
    for (nid, o) in objects {
        assert!(doc["functions"].get(nid).is_none(), "{nid} is a function");
        assert!(o["address"].as_str().is_some_and(|a| a.starts_with("0x")));
    }
    let flags = &doc["objects"][atlas_shared::nid("gTinyCounter")];
    assert_eq!(4, flags["size"]["bytes"], "{flags:#}");
    assert!(
        check_value(doc, true).is_empty(),
        "{:?}",
        check_value(doc, true)
    );
}
