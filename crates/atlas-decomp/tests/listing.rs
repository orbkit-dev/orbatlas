// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi's ABI-46: the code listing over tiny.c's module, whose calls, strings and syscalls this
//! repository chose (ps4-abi's tests/listing.rs, ATL-5.8). The measurement laid over the code (the
//! argument uses, the flows, the SDK gates) is written here by hand in measured/'s shape, as the
//! ingest records it: the ingest is atlas-measure's, and what it records is held there (ATL-5.7).
//! The errno template's recogniser is the measurement's too; the listing is given one here.
//!
//! Not moved: ps4-abi's module-cache lookups (found, missing, another sha256, a SELF in the cache)
//! are the store's (atlas-project, atlas-app), the ingest's use sites atlas-measure's, and Jump's
//! JSON shape was serve's.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use atlas_decomp::listing::{self, Decoded, Jump, Line, Mark, Naming, SpanKind};
use atlas_image::image::{self, Image};
use atlas_testkit::nid;
use serde_json::{json, Value};

/// tiny.c's module, built with `flags`.
fn build(_name: &str, flags: &[&str]) -> Vec<u8> {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let module = atlas_testkit::sce::build(&dir, flags).unwrap_or_else(|e| panic!("{e}"));
    let raw = std::fs::read(module).expect("tiny.oelf");
    let _ = std::fs::remove_dir_all(&dir);
    raw
}

fn raw() -> &'static Vec<u8> {
    static RAW: OnceLock<Vec<u8>> = OnceLock::new();
    RAW.get_or_init(|| build("listing", &[]))
}

/// tiny.c built with `.eh_frame_hdr`, which lists its hidden functions' starts (ps4-abi ABI-74).
fn unwound() -> &'static Vec<u8> {
    static RAW: OnceLock<Vec<u8>> = OnceLock::new();
    RAW.get_or_init(|| {
        build(
            "listing-unwound",
            &["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"],
        )
    })
}

fn image() -> Image {
    Image::read(raw().clone()).expect("tiny's image")
}

/// Where the image exports `name`.
fn address(image: &Image, name: &str) -> u64 {
    image
        .export_address(&nid(name))
        .unwrap_or_else(|| panic!("{name} is exported"))
}

/// A measurement of every export, as the ingest keys it: by NID, with its address.
fn measured(image: &Image) -> Value {
    let mut functions = serde_json::Map::new();
    for (at, nids) in image.exports() {
        for n in nids {
            functions.insert(n.clone(), json!({"address": format!("{at:#x}")}));
        }
    }
    json!({"functions": functions})
}

/// FreeBSD's table as far as the test needs it: munmap standard, 99 a compatibility entry.
type Tables = Vec<(String, BTreeMap<u64, atlas_external::freebsd::Syscall>)>;

fn table() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        let text = "73\tAUE_MUNMAP\tSTD\t{ int munmap(void *addr, size_t len); }\n\
                99\tAUE_ACCEPT\tCOMPAT|NOARGS { int accept(int s, caddr_t name, \\\n\
                \t\tint *anamelen); } accept accept_args int\n";
        vec![("a test table".into(), atlas_external::freebsd::parse(text))]
    })
}

/// The errno template's recogniser, as the test knows tiny.c's: sceTinyErrnoWrapper's failure path
/// calls the second function it calls. atlas-measure's recogniser reads it from the code.
fn errno_of_tiny(image: &Image, at: u64) -> Option<u64> {
    if at != address(image, "sceTinyErrnoWrapper") {
        return None;
    }
    let calls: Vec<u64> = image
        .decode(at, 64)
        .ok()?
        .iter()
        .filter(|i| i.is_call_near())
        .map(|i| i.near_branch_target())
        .collect();
    calls.get(1).copied()
}

fn naming() -> Naming<'static> {
    let exports = [
        "fnThreeArgs",
        "fnBumps",
        "sceTinyTakesPath",
        "sceTinyPassesSecond",
        "sceTinyLogs",
        "sceTinySyscalls",
        "sceTinyErrnoWrapper",
    ];
    Naming {
        image: image::Naming {
            names: exports.iter().map(|n| (nid(n), n.to_string())).collect(),
            ..Default::default()
        },
        syscalls: table(),
        args: vec![None, Some("path".into())],
        errno: Some(errno_of_tiny),
        tables: None,
    }
}

fn lines_in(measured: &Value, function: &str) -> Vec<Line> {
    listing::list(&image(), &nid(function), measured, &naming()).expect("lists")
}

fn lines(function: &str) -> Vec<Line> {
    lines_in(&measured(&image()), function)
}

fn show(lines: &[Line]) -> String {
    lines.iter().map(|l| l.text() + "\n").collect()
}

/// The instruction lines whose mnemonic is `m`.
fn with_mnemonic<'a>(lines: &'a [Line], m: &str) -> Vec<&'a Line> {
    lines
        .iter()
        .filter(|l| l.address.is_some() && l.of(SpanKind::Mnemonic).first() == Some(&m))
        .collect()
}

#[test]
fn a_call_to_an_export_is_named_and_one_to_a_hidden_function_stays_an_address() {
    let passes = lines("sceTinyPassesSecond");
    let calls = with_mnemonic(&passes, "call");
    let named: Vec<&&Line> = calls
        .iter()
        .filter(|l| l.of(SpanKind::Name) == ["sceTinyTakesPath"])
        .collect();
    assert_eq!(1, named.len(), "{}", show(&passes));
    assert!(
        matches!(&named[0].jump, Some(Jump::Export { nids, .. }) if nids == &[nid("sceTinyTakesPath")])
    );

    // The control: tiny_errno_callee is not exported, so nothing names it.
    let wrapper = lines("sceTinyErrnoWrapper");
    let first = with_mnemonic(&wrapper, "call")[0];
    assert!(first.of(SpanKind::Name).is_empty(), "{}", show(&wrapper));
    assert!(
        matches!(first.jump, Some(Jump::Address(_))),
        "{:?}",
        first.jump
    );
    assert!(first.of(SpanKind::Address).len() == 2, "{}", first.text());
}

/// ps4-abi ABI-74: with `.eh_frame` listing it, the call of the hidden tiny_errno_callee is labelled
/// `fn_<addr>` with the one site of the image that calls it, and its target lists as a function of
/// its own. The controls: the same call in an image without `.eh_frame_hdr` stays an address, and
/// an address inside the function, which is no start, is not labelled.
#[test]
fn a_call_to_an_unexported_function_start_is_labelled_with_its_callers() {
    let image = Image::read(unwound().clone()).expect("the image opens");
    let measured = measured(&image);
    let wrapper =
        listing::list(&image, &nid("sceTinyErrnoWrapper"), &measured, &naming()).expect("lists");
    let calls = with_mnemonic(&wrapper, "call");
    let Some(Jump::Function {
        address,
        end,
        callers,
    }) = calls[0].jump.clone()
    else {
        panic!("{:?}\n{}", calls[0].jump, show(&wrapper));
    };
    let label = format!("fn_{address:x}");
    assert_eq!(vec![label.as_str()], calls[0].of(SpanKind::Name));
    assert_eq!(1, callers, "{}", show(&wrapper));
    assert!(
        calls[0]
            .text()
            .contains("not exported · 1 site(s) of the image call it"),
        "{}",
        calls[0].text()
    );
    // tiny_errno_location, the other hidden callee, is labelled the same way.
    assert!(
        matches!(calls[1].jump, Some(Jump::Function { callers: 1, .. })),
        "{:?}",
        calls[1].jump
    );

    // Its own listing: labelled by its address, ending in a return.
    let own = listing::list_range(&image, address, end, &naming()).expect("lists");
    assert_eq!(format!("{label}:"), own[0].text(), "{}", show(&own));
    assert!(!with_mnemonic(&own, "ret").is_empty(), "{}", show(&own));
    assert_eq!(Some((end, 1)), image.unexported(address));

    // The controls: an address inside it is no function start, and an export is not unexported.
    assert_eq!(None, image.unexported(address + 1));
    let export = crate::address(&image, "sceTinyErrnoWrapper");
    assert_eq!(None, image.unexported(export));
    let bare = with_mnemonic(&lines("sceTinyErrnoWrapper"), "call")[0].clone();
    assert!(
        matches!(bare.jump, Some(Jump::Address(a)) if a == address),
        "{:?}",
        bare.jump
    );
    assert!(bare.of(SpanKind::Name).is_empty(), "{}", bare.text());
    assert!(!bare.text().contains("not exported"), "{}", bare.text());
}

#[test]
fn a_call_through_the_plt_is_named_by_its_import() {
    let three = lines("fnThreeArgs");
    let calls = with_mnemonic(&three, "call");
    assert!(
        calls
            .iter()
            .any(|l| l.of(SpanKind::Name) == ["sceTinyHelper"]
                && matches!(&l.jump, Some(Jump::Import { nid, .. }) if nid == "sceTinyHelper")),
        "{}",
        show(&three)
    );
    // The control: fnBumps reads module data, which is neither an export nor an import.
    let bumps = lines("fnBumps");
    assert!(
        bumps.iter().all(|l| l.of(SpanKind::Name).is_empty()),
        "{}",
        show(&bumps)
    );
}

#[test]
fn a_string_in_the_module_is_named_by_its_text_and_other_data_is_not() {
    let logs = lines("sceTinyLogs");
    let lea = with_mnemonic(&logs, "lea");
    assert_eq!(1, lea.len(), "{}", show(&logs));
    assert_eq!(vec!["\"tiny: nothing to open\""], lea[0].of(SpanKind::Name));
    assert!(
        with_mnemonic(&logs, "call")
            .iter()
            .any(|l| l.of(SpanKind::Name) == ["sceTinyLog"]),
        "{}",
        show(&logs)
    );
    // The control: fnBumps's rip-relative operand points at a counter, not text.
    let bumps = lines("fnBumps");
    assert!(!show(&bumps).contains('"'), "{}", show(&bumps));
}

#[test]
fn a_syscall_is_named_by_freebsd_marked_where_reused_and_left_a_number_where_no_table_has_it() {
    let calls = lines("sceTinySyscalls");
    let syscalls = with_mnemonic(&calls, "syscall");
    assert_eq!(3, syscalls.len(), "{}", show(&calls));
    assert_eq!(vec!["73"], syscalls[0].of(SpanKind::Immediate));
    assert_eq!(vec!["munmap"], syscalls[0].of(SpanKind::Name));
    assert!(!syscalls[0].text().contains('⚠'), "{}", syscalls[0].text());
    assert_eq!(vec!["accept"], syscalls[1].of(SpanKind::Name));
    assert!(
        syscalls[1].text().contains("⚠ a number Sony reused")
            && syscalls[1].text().contains("COMPAT"),
        "{}",
        syscalls[1].text()
    );
    // The control: 600 is in no table, so it stays a number.
    assert_eq!(vec!["600"], syscalls[2].of(SpanKind::Immediate));
    assert!(
        syscalls[2].of(SpanKind::Name).is_empty(),
        "{}",
        syscalls[2].text()
    );
    assert!(
        syscalls[2].text().contains("not in a test table"),
        "{}",
        syscalls[2].text()
    );
    // The same numbers, as the decompiler's facts read them from every function of the image.
    let numbers = listing::syscall_numbers(&image());
    assert!(
        [73, 99, 600].iter().all(|n| numbers.contains(n)),
        "{numbers:?}"
    );
}

/// The addresses of the first call, the first `cmp` and the first instruction `branch` of the
/// function at `at`.
fn gate_parts(image: &Image, at: u64, branch: &str) -> (u64, u64, u64) {
    let insns = image.decode(at, 64).expect("its instructions");
    let first = |f: &dyn Fn(&iced_x86::Instruction) -> bool| {
        insns
            .iter()
            .find(|i| f(i))
            .map(|i| i.ip())
            .unwrap_or_else(|| panic!("no such instruction at {at:#x}"))
    };
    let formatted = |i: &iced_x86::Instruction| format!("{:?}", i.mnemonic()).to_lowercase();
    (
        first(&|i| i.is_call_near()),
        first(&|i| formatted(i) == "cmp"),
        first(&|i| formatted(i) == branch),
    )
}

/// ps4-abi ABI-112: a gate's call, compare and branch are annotated where they are, in the function that
/// holds them, the record written as the ingest writes it; the control, a compare that is no gate,
/// carries none of it.
#[test]
fn an_sdk_gate_is_annotated_on_its_call_compare_and_branch() {
    let image = image();
    let mut measured = measured(&image);
    let gate = |holder: &str| {
        let at = address(&image, holder);
        let (call, cmp, jb) = gate_parts(&image, at, "jb");
        json!({"in": format!("{at:#x}"), "call": format!("{call:#x}"), "at": format!("{cmp:#x}"),
               "branch": format!("{jb:#x}"), "condition": "jb",
               "constant": "0x05000000", "threshold": "0x05000000"})
    };
    measured["functions"][nid("sceTinySdkGate")]["sdk_gates"] =
        json!({"gates": [gate("sceTinySdkGate")]});
    // A gate in a callee is recorded on its caller.
    measured["functions"][nid("sceTinySdkViaCallee")]["sdk_gates"] =
        json!({"gates": [gate("sceTinySdkGatedCallee")]});

    let lines = |f: &str| lines_in(&measured, f);
    let held = lines("sceTinySdkGate");
    let text = show(&held);
    let jb = with_mnemonic(&held, "jb");
    assert!(
        jb[0]
            .text()
            .contains("sdk < 0x05000000 (SDK 5.00, display only)"),
        "{text}"
    );
    let cmp = with_mnemonic(&held, "cmp");
    assert!(cmp[0].text().contains("compared with 0x05000000"), "{text}");
    assert!(
        with_mnemonic(&held, "call")[0]
            .text()
            .contains("the calling process's compiled SDK"),
        "{text}"
    );
    // The callee holding a caller's gate shows it too.
    let callee = show(&lines("sceTinySdkGatedCallee"));
    assert!(callee.contains("SDK gate: branch taken"), "{callee}");
    for other in ["sceTinySdkCmpRegister", "sceTinySdkNoBranch", "fnThreeArgs"] {
        let t = show(&lines(other));
        assert!(!t.contains("SDK gate"), "{other}: {t}");
    }
}

#[test]
fn the_errno_template_is_labelled_part_by_part_and_nothing_else_is() {
    let wrapper = lines("sceTinyErrnoWrapper");
    let text = show(&wrapper);
    assert!(text.contains(".errno_failure:"), "{text}");
    let js = with_mnemonic(&wrapper, "js");
    assert_eq!(vec![".errno_failure"], js[0].of(SpanKind::Name), "{text}");
    let lea = with_mnemonic(&wrapper, "lea");
    assert!(lea[0].text().contains("0x80020000 | errno"), "{text}");
    let calls = with_mnemonic(&wrapper, "call");
    assert!(
        calls[0].text().contains("every argument passed on"),
        "{text}"
    );
    assert!(calls[1].text().contains("returns &errno"), "{text}");
    // The controls: a function that is not the template carries none of it, and with no
    // recogniser the template itself carries none.
    for other in ["sceTinyPassesSecond", "fnThreeArgs", "sceTinySyscalls"] {
        let t = show(&lines(other));
        assert!(!t.contains("errno"), "{other}: {t}");
    }
    let blind = listing::list(
        &image(),
        &nid("sceTinyErrnoWrapper"),
        &measured(&image()),
        &Naming {
            errno: None,
            ..naming()
        },
    )
    .expect("lists");
    assert!(!show(&blind).contains("errno template"), "{}", show(&blind));
}

/// The argument registers under their names, where each argument went at a call, and the
/// instructions the run tied to an argument or to the return, laid over the code from a record
/// written as the ingest writes it (`arity`, `uses`, `flows`, `returns`, `structures`).
#[test]
fn argument_registers_flows_and_uses_are_laid_over_the_code() {
    let image = image();
    let mut measured = measured(&image);
    let passes = address(&image, "sceTinyPassesSecond");
    let call = image
        .decode(passes, 64)
        .expect("its instructions")
        .iter()
        .find(|i| i.is_call_near())
        .map(|i| i.ip())
        .expect("its call");
    let record = &mut measured["functions"][nid("sceTinyPassesSecond")];
    record["arity"] = json!({"floor": {"value": 2}});
    record["uses"] = json!({"sites": [{"at": format!("{call:#x}"), "register": "rsi",
                                        "how": "moved to a call"}]});
    record["flows"] = json!({"edges": [{"at": format!("{call:#x}"), "position": 1,
        "callee_position": 0, "to": "export", "nids": [nid("sceTinyTakesPath")], "moved": true}]});
    // fnThreeArgs's third argument written through, as a layout's accesses carry it.
    let three = address(&image, "fnThreeArgs");
    let store = image
        .decode(three, 64)
        .expect("its instructions")
        .iter()
        .find(|i| {
            // A store: a memory destination, as `mov dword ptr [rbx],eax` writes it.
            let t = format!("{i}");
            t.starts_with("mov") && t.split(',').next().is_some_and(|d| d.contains('['))
        })
        .map(|i| i.ip())
        .expect("the store through the third argument");
    measured["structures"] = json!({"fnThreeArgs.2": {"from": {"function_nid": nid("fnThreeArgs"),
        "arg": 2}, "accesses": [{"at": format!("{store:#x}"), "access": "write", "offset": 0,
                                 "width": 4}]}});
    let no_args = address(&image, "fnNoArgs");
    let ret_write = image
        .decode(no_args, 64)
        .expect("its instructions")
        .first()
        .map(|i| i.ip())
        .expect("an instruction");
    measured["functions"][nid("fnNoArgs")]["returns"] =
        json!([{"by": "instruction", "at": format!("{ret_write:#x}")}]);

    let lines = |f: &str| lines_in(&measured, f);
    let listed = lines("sceTinyPassesSecond");
    let text = show(&listed);
    assert!(text.contains("; rdi = arg0 · rsi = arg1/path"), "{text}");
    assert!(text.contains("arg1/path → sceTinyTakesPath#0"), "{text}");
    let call_line = with_mnemonic(&listed, "call")[0];
    assert!(
        call_line.marks.contains(&Mark::Use {
            register: "rsi".into(),
            how: "moved to a call".into()
        }),
        "{:?}",
        call_line.marks
    );
    assert!(
        lines("fnThreeArgs")
            .iter()
            .any(|l| l.marks.contains(&Mark::Use {
                register: "rdx".into(),
                how: "written through".into()
            })),
        "{}",
        show(&lines("fnThreeArgs"))
    );
    assert!(
        lines("fnNoArgs")
            .iter()
            .any(|l| l.marks.contains(&Mark::ReturnWritten)),
        "the return written is marked"
    );
    // The control: with no record and no argument names, nothing marks a use, no flow is drawn
    // and no register is named.
    let none = listing::list(
        &image,
        &nid("sceTinyPassesSecond"),
        &crate::measured(&image),
        &Naming {
            args: Vec::new(),
            ..naming()
        },
    )
    .expect("lists");
    assert!(
        none.iter()
            .all(|l| !l.marks.iter().any(|m| matches!(m, Mark::Use { .. }))),
        "{}",
        show(&none)
    );
    assert!(!show(&none).contains("rdi ="), "{}", show(&none));
    assert!(!show(&none).contains('→'), "{}", show(&none));
}

/// ps4-abi ABI-136.22: the code of a library nothing measures is listed by its own export table. The
/// control: a NID it does not export is refused, naming it.
#[test]
fn an_export_nothing_measures_is_listed_by_the_images_own_table() {
    let listed =
        listing::list_export(&image(), &nid("sceTinyPassesSecond"), &naming()).expect("lists");
    assert_eq!(
        "sceTinyPassesSecond:",
        listed[0].text(),
        "{}",
        show(&listed)
    );
    assert!(!with_mnemonic(&listed, "call").is_empty());
    let why = listing::list_export(&image(), "nothing", &naming()).expect_err("refused");
    assert!(why.contains("nothing"), "{why}");
}

/// ATL-59.16: each instruction's notes come apart from its text: `note_at` is the span they start
/// at, before it the instruction alone, and each note's text is its own. The control: an
/// instruction the tool says nothing of has no note, and a comment line is all note.
#[test]
fn an_instruction_s_notes_come_apart_from_its_text() {
    let mut measured = measured(&image());
    let image = image();
    let call = image
        .decode(address(&image, "sceTinyErrnoWrapper"), 64)
        .expect("its instructions")
        .iter()
        .find(|i| i.is_call_near())
        .map(|i| i.ip())
        .expect("its call");
    let record = &mut measured["functions"][nid("sceTinyErrnoWrapper")];
    record["arity"] = json!({"floor": {"value": 1}});
    record["flows"] = json!({"edges": [{"at": format!("{call:#x}"), "position": 0,
        "callee_position": 0, "to": "import", "nid": nid("sceTinyTakesPath"), "moved": false}]});
    let listed = lines_in(&measured, "sceTinyErrnoWrapper");
    // Where an argument went at the call, the line under it: one note too.
    let flow = listed
        .iter()
        .find(|l| l.text().contains("→ sceTinyTakesPath#0"))
        .expect("the flow's line");
    assert_eq!(flow.note_at, Some(0));
    assert_eq!(
        flow.notes,
        vec!["arg0 → sceTinyTakesPath#0 (unmoved)".to_string()]
    );
    let lea = with_mnemonic(&listed, "lea")[0];
    let at = lea.note_at.expect("the lea's note");
    let before: String = lea.spans[..at].iter().map(|s| s.text.as_str()).collect();
    assert!(!before.contains(';') && before.contains("lea"), "{before}");
    assert_eq!(vec!["errno template: 0x80020000 | errno"], lea.notes);
    // The text as it was: the instruction, then each note set off by `  ; `.
    assert_eq!(lea.text(), format!("{before}  ; {}", lea.notes[0]));
    // Control: `push rbp` has nothing said of it.
    let push = with_mnemonic(&listed, "push")[0];
    assert_eq!((push.note_at, push.notes.is_empty()), (None, true));
    // A comment line, the argument registers under their names, is one note from its start.
    let regs = listed
        .iter()
        .find(|l| l.address.is_none() && l.text().starts_with("; rdi"))
        .expect("the registers' line");
    assert_eq!(regs.note_at, Some(0));
    assert_eq!(regs.notes, vec!["rdi = arg0 · rsi = arg1/path".to_string()]);
}

/// ATL-59.15: a register above the count a person settled, which the run saw reach a call
/// unmoved and saw no use of in the function, is passed along, at the function's own call before
/// a callee's instruction the run followed into. The controls: a register the function uses
/// itself is not, nor one that reached the call moved, nor any at or below the count settled.
#[test]
fn a_register_handed_on_untouched_above_the_count_settled_is_passed_along() {
    let image = image();
    let wrapper = address(&image, "sceTinyErrnoWrapper");
    let call = image
        .decode(wrapper, 64)
        .expect("its instructions")
        .iter()
        .find(|i| i.is_call_near())
        .map(|i| i.ip())
        .expect("its call");
    let edge = |position: u64, at: u64, moved: bool| {
        json!({"position": position, "callee_position": position, "at": format!("{at:#x}"),
               "to": "import", "nid": nid("sceTinyTakesPath"), "moved": moved})
    };
    let measure = |edges: Vec<Value>| {
        let mut measured = measured(&image);
        let record = &mut measured["functions"][nid("sceTinyErrnoWrapper")];
        record["arity"] = json!({"floor": {"value": 1}, "ceiling": {"value": 3}});
        record["uses"] = json!({"sites": [
            {"at": format!("{call:#x}"), "register": "rdi", "how": "reached a syscall"},
            {"at": format!("{call:#x}"), "register": "rdx", "how": "read as an operand"}]});
        record["flows"] = json!({ "edges": edges });
        measured
    };
    let passed = |measured: &Value, settled: usize| {
        listing::passed_along(
            &image,
            measured,
            &nid("sceTinyErrnoWrapper"),
            &naming(),
            settled,
        )
    };
    // rsi reaches the call unmoved, and first by address somewhere no instruction of the function
    // starts (inside `mov rbp, rsp`), as a callee's instruction would be.
    let measured = measure(vec![
        edge(0, call, false),
        edge(1, call - 2, false),
        edge(1, call, false),
        edge(2, call, false),
    ]);
    let found = passed(&measured, 1);
    assert_eq!(
        found,
        vec![listing::Passed {
            position: 1,
            settled: 1,
            at: call,
            callee: "sceTinyTakesPath".into(),
            callee_position: 1,
        }],
        "rsi passed along at the function's own call, rdx used by it"
    );
    // Controls: settled at the ceiling, nothing is above it; rsi moved on its way, it is no
    // value handed on untouched.
    assert!(passed(&measured, 3).is_empty());
    assert!(passed(&measure(vec![edge(1, call, true)]), 1).is_empty());
    // And without the use of its own, rdx is passed along too.
    let mut no_use = measure(vec![edge(1, call, false), edge(2, call, false)]);
    no_use["functions"][nid("sceTinyErrnoWrapper")]["uses"] = json!({"sites": []});
    let positions: Vec<usize> = passed(&no_use, 1).iter().map(|p| p.position).collect();
    assert_eq!(positions, vec![1, 2]);
    // atl-107.82: a floor only FreeBSD's table gives is no argument's use. The control: the same
    // floor corroborated holds, and nothing above it is left.
    let above_a_table = |by: Option<&str>| -> Vec<usize> {
        let mut m = no_use.clone();
        m["functions"][nid("sceTinyErrnoWrapper")]["arity"]["floor"] = json!({
            "value": 3, "kernel_table": {"own_floor": 1, "syscalls": [
                {"nr": 544, "arguments": [0, 1, 2], "corroborated_by": by}]}});
        passed(&m, 1).iter().map(|p| p.position).collect()
    };
    assert_eq!(above_a_table(None), vec![1, 2]);
    assert!(above_a_table(Some("AAAAAAAAAAA")).is_empty());
}

/// ATL-84: the bytes of a function's range are the image's from its start, cut at its end, as
/// `bytes_from` reads them, borrowed rather than copied to the segment's end for each function;
/// past the segment they stop where it does. The control: another start's bytes are not them.
#[test]
fn a_ranges_bytes_are_the_images_from_its_start_cut_at_its_end() {
    let image = Image::read(unwound().clone()).expect("the image opens");
    let starts: Vec<u64> = image.unexported_starts().collect();
    assert!(!starts.is_empty(), "tiny lists hidden functions");
    for start in &starts {
        let (end, _) = image.unexported(*start).expect("a start");
        let from = image.bytes_from(*start).expect("its bytes");
        let len = usize::try_from(end - start)
            .expect("a length")
            .min(from.len());
        let range = listing::range_bytes(&image, *start, end).expect("its range");
        assert_eq!(&from[..len], &range[..], "{start:#x}..{end:#x}");
    }
    // Past its segment's end, the range stops where the segment does.
    let start = starts[0];
    let all = image.bytes_from(start).expect("its bytes");
    let past = listing::range_bytes(&image, start, u64::MAX).expect("its range");
    assert_eq!(all.as_slice(), &past[..]);
    // The control: another start's bytes differ.
    let other = crate::address(&image, "sceTinyErrnoWrapper");
    let (end, _) = image.unexported(start).expect("a start");
    let theirs = listing::range_bytes(&image, other, other + (end - start)).expect("its range");
    let ours = listing::range_bytes(&image, start, end).expect("its range");
    assert_ne!(ours, theirs);
}

#[test]
fn bounded_range_reuses_listing_and_stops_before_a_split_instruction() {
    let image = image();
    let start = address(&image, "fnThreeArgs");
    let whole = listing::list_export(&image, &nid("fnThreeArgs"), &Naming::default()).unwrap();
    let addresses: Vec<_> = whole.iter().filter_map(|line| line.address).collect();
    let end = addresses.last().unwrap() + 1; // the final ret is one byte
    let short = listing::list_range_prefix(&image, start, end, &Naming::default(), 2).unwrap();
    assert_eq!(
        short.iter().filter_map(|l| l.address).collect::<Vec<_>>(),
        addresses[..2]
    );
    let empty = listing::list_range_prefix(&image, start, end, &Naming::default(), 0).unwrap();
    assert!(
        !empty.iter().any(|line| line.address.is_some()),
        "control removes the instruction budget"
    );
    let pair = addresses.windows(2).find(|p| p[1] > p[0] + 1).unwrap();
    let split = pair[1] - 1;
    assert!(listing::list_range(&image, start, split, &Naming::default()).is_err());
    let prefix = listing::list_range_prefix(&image, start, split, &Naming::default(), 200).unwrap();
    assert!(prefix
        .iter()
        .filter_map(|line| line.address)
        .all(|at| at < pair[0]));
    let repaired =
        listing::list_range_prefix(&image, start, pair[1], &Naming::default(), 200).unwrap();
    assert!(
        repaired.iter().any(|line| line.address == Some(pair[0])),
        "control restores the complete instruction bytes"
    );
}

/// A line's instruction alone, as its spans say it before the notes.
fn printed(line: &Line) -> String {
    line.spans[..line.note_at.unwrap_or(line.spans.len())]
        .iter()
        .skip(1)
        .map(|s| s.text.as_str())
        .collect()
}

/// Every instruction of `lines` starts one in `code` with the same text, and nothing else does.
fn same(image: &Image, naming: &Naming, lines: &[Line], code: &Decoded) -> Vec<String> {
    let listed: Vec<_> = lines.iter().filter(|l| l.address.is_some()).collect();
    let (first, last) = code.bounds().expect("instructions");
    let starts: Vec<_> = (first..=last).filter(|&at| code.starts(at)).collect();
    assert_eq!(
        starts,
        listed.iter().filter_map(|l| l.address).collect::<Vec<_>>()
    );
    assert!(!code.starts(last + 1) && code.text(image, naming, last + 1).is_none());
    listed
        .iter()
        .map(|line| {
            let text = code.text(image, naming, line.address.unwrap()).unwrap();
            assert_eq!(text, printed(line));
            text
        })
        .collect()
}

#[test]
fn a_decoded_listing_says_each_instruction_as_the_listing_prints_it_with_other_names_as_control() {
    let image = Image::read(unwound().clone()).expect("tiny's image");
    let mut names = naming();
    let mut texts = Vec::new();
    for (start, end) in image
        .unexported_starts()
        .map(|s| (s, image.unexported(s).unwrap().0))
        .collect::<Vec<_>>()
    {
        names.image.labels.insert(start, format!("own_{start:x}"));
        let whole = listing::list_range(&image, start, end, &names).unwrap();
        let code = Decoded::range(&image, start, end).unwrap();
        texts.extend(same(&image, &names, &whole, &code));
        let short = listing::list_range_prefix(&image, start, end, &names, 3).unwrap();
        let code = Decoded::range_prefix(&image, start, end, 3).unwrap();
        texts.extend(same(&image, &names, &short, &code));
    }
    for nids in image.exports().values() {
        let lines = listing::list_export(&image, &nids[0], &names).unwrap();
        let code = Decoded::export(&image, &nids[0]).unwrap();
        texts.extend(same(&image, &names, &lines, &code));
    }
    // What is compared holds a name of each kind: a label, an import or export, a local label and
    // the errno template's own.
    for kind in ["own_", ".L", ".errno_failure"] {
        assert!(texts.iter().any(|t| t.contains(kind)), "{kind}");
    }
    let mut named = names.image.names.values();
    assert!(named.any(|n| texts.iter().any(|t| t.contains(n))));
    assert!(Decoded::export(&image, "no such NID").is_err());
    // The control: under other names an instruction reads otherwise.
    let (at, own) = image
        .exports()
        .values()
        .find_map(|nids| {
            let lines = listing::list_export(&image, &nids[0], &names).unwrap();
            let line = lines.iter().find(|l| printed(l).contains("own_"))?;
            Some((line.address.unwrap(), nids[0].clone()))
        })
        .expect("an export calls an unexported function");
    let code = Decoded::export(&image, &own).unwrap();
    assert_ne!(
        code.text(&image, &names, at),
        code.text(&image, &naming(), at)
    );
}

/// Which jumps get a local label, against text written out here: [`Decoded`] and the listing share
/// the rule, so comparing them with each other says nothing of it. The code is the first loop of
/// tiny.c's sceTinyLocalLoops, whose last instruction jumps back to its first.
#[test]
fn a_loop_is_labelled_in_a_whole_listing_and_not_in_a_prefix_or_from_its_own_start() {
    let flags = [
        "-DTINY_LOCAL_LOOPS",
        "-fasynchronous-unwind-tables",
        "-Wl,--eh-frame-hdr",
    ];
    let own = "sceTinyLocalLoops";
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let path = atlas_testkit::sce::build_exporting(&dir, &flags, &[own]).expect("tiny builds");
    let image = Image::read(std::fs::read(path).expect("tiny.oelf")).expect("tiny's image");
    let start = address(&image, own);
    // Five instructions of 14 bytes come before the loop, whose last starts 26 bytes in.
    let (head, js, end) = (start + 14, start + 40, start + 42);
    let written = |above: &str, target: &str| -> Vec<String> {
        let code = [
            (0, "movzx  r8d, byte ptr [rsi-1]"),
            (5, "inc    rsi"),
            (8, "mov    eax, r8d"),
            (11, "and    eax, 0x7f"),
            (14, "shl    rax, cl"),
            (17, "or     rdx, rax"),
            (20, "add    ecx, 7"),
            (23, "test   r8b, r8b"),
        ];
        let mut out: Vec<_> = (!above.is_empty())
            .then(|| above.to_string())
            .into_iter()
            .collect();
        out.extend(code.map(|(at, text)| format!("{:>8x}  {text}", head + at)));
        out.push(format!("{js:>8x}  js     {target}"));
        out
    };
    // The loop's lines, any label's included, without the notes.
    let shown = |lines: &[Line]| -> Vec<String> {
        let text = |l: &Line| -> String {
            let upto = l.note_at.unwrap_or(l.spans.len());
            l.spans[..upto].iter().map(|s| s.text.as_str()).collect()
        };
        let last = lines.iter().position(|l| l.address == Some(js));
        let lines = &lines[..=last.expect("the jump back")];
        let before = lines
            .iter()
            .rposition(|l| l.address.is_some_and(|at| at < head));
        let from = before.map_or(0, |i| i + 1);
        lines[from..].iter().map(text).collect()
    };
    let names = Naming::default();
    let label = format!(".L{head:x}");
    let plain = format!("{head:#x}");

    // The control: a whole listing labels the loop's head, and the jump says the label.
    let whole = listing::list_export(&image, &nid(own), &names).unwrap();
    assert_eq!(shown(&whole), written(&format!("{label}:"), &label));
    let code = Decoded::export(&image, &nid(own)).unwrap();
    let said = |code: &Decoded| code.text(&image, &names, js).unwrap();
    assert_eq!(said(&code), format!("js     {label}"));

    // The same instructions as a bounded prefix.
    let prefix = listing::list_range_prefix(&image, start, end, &names, 14).unwrap();
    assert_eq!(shown(&prefix), written("", &plain));
    let code = Decoded::range_prefix(&image, start, end, 14).unwrap();
    assert_eq!(said(&code), format!("js     {plain}"));

    // Listed from the loop's head, the jump leads to the listing's own start: the title alone
    // stands above it.
    let from = listing::list_range(&image, head, end, &names).unwrap();
    assert_eq!(shown(&from), written(&format!("fn_{head:x}:"), &plain));
    let code = Decoded::range(&image, head, end).unwrap();
    assert_eq!(said(&code), format!("js     {plain}"));
}
