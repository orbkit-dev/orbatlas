// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-107.54: the C of a function depends on the image, the commands and the annotations, and
//! never on what the decomp process read before. Every check runs again against a control: the
//! same decomp behind a filter that drops the commands the fix rests on, where it must fail.
//! The image is written here by hand, its code beside its source.

use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;

use atlas_choices::annotations::{Register, Storage};
use atlas_decomp::decomp::{Annotated, Decomp, Decompiled, Decompiler, Rename};
use atlas_image::ghidra_image::BinaryImage;
use atlas_testkit::temp::TempDir;

const SHA: &str = "synthetic-read-state";

/// Address, name and code, assembled from the Intel syntax above each.
const CODE: &[(u64, &str, &str)] = &[
    // sub rsp,24; test edi,edi; je 1f; call left; jmp 2f; 1: call right; 2: mov eax,1; lea rdi,[rsp]; call sink; add rsp,24; ret
    (
        0x1000,
        "first",
        "4883ec1885ff7407e833000000eb05e86c000000b801000000488d3c24e89e0000004883c418c3",
    ),
    // mov [rip+0x400000],edi; ret
    (0x1040, "left", "893d00004000c3"),
    // mov [rip+0x400100],edi; ret
    (0x1080, "right", "893d00014000c3"),
    // sub rsp,8; movsd [rdi+8],xmm0; call shift; add rsp,8; ret
    (0x10c0, "sink", "4883ec08f20f114708e8320000004883c408c3"),
    // movq rax,xmm0; shr rax,3; mov [rdi],rax; ret
    (0x1100, "shift", "66480f7ec048c1e803488907c3"),
    // mov [rip+0x3ffe80],edi; ret
    (0x1140, "store", "893d80fe3f00c3"),
    // movzx eax,byte ptr [rip+0x3ffe3f]; shr eax,2; ret
    (0x1180, "load", "0fb6053ffe3f00c1e802c3"),
    // push rbx; mov rbx,rsi; call next; lea eax,[rax+rax*2]; test eax,eax; jns 2f; mov rdi,rbx;
    // call next; test eax,eax; je 1f; add eax,0x80020000; jmp 2f; 1: xor eax,eax;
    // 2: pop rbx; ret
    (
        0x11c0,
        "merged",
        "534889f3e8b70000008d044085c079154889dfe8a800000085c074070500000280eb0231c05bc3",
    ),
    // sub rsp,24; mov rdi,rsp; call left; add rsp,24; ret
    (0x1200, "slot", "4883ec184889e7e834feffff4883c418c3"),
    // sub rsp,8; call merged; imul eax,eax,3; add rsp,8; ret
    (0x1240, "outer", "4883ec08e877ffffff6bc0034883c408c3"),
    // mov eax,[rdi]; imul eax,eax,5; ret
    (0x1280, "next", "8b076bc005c3"),
    // sub rsp,8; movsd [rdi],xmm0; test esi,esi; je 1f; dec esi; call pong; 1: add rsp,8; ret
    (
        0x12c0,
        "ping",
        "4883ec08f20f110785f67407ffcee82d0000004883c408c3",
    ),
    // sub rsp,8; movq rax,xmm0; shr rax,3; mov [rdi+8],rax; call ping; add rsp,8; ret
    (
        0x1300,
        "pong",
        "4883ec0866480f7ec048c1e80348894708e8aaffffff4883c408c3",
    ),
    // first, with mov esi,3 and ping for sink
    (
        0x1340,
        "round",
        "4883ec1885ff7407e8f3fcffffeb05e82cfdffffbe03000000488d3c24e85effffff4883c418c3",
    ),
    // mov eax,[rip to what left writes]; shr eax,3; ret
    (0x1380, "eighth", "8b05c0fc3f00c1e803c3"),
    // mov eax,[rip to the same]; mov [rdi],eax; ret
    (0x13c0, "copy", "8b0580fc3f008907c3"),
];

const FIRST: u64 = 0x1000;
const SINK: u64 = 0x10c0;
const SHIFT: u64 = 0x1100;
const STORE: u64 = 0x1140;
const LOAD: u64 = 0x1180;
const MERGED: u64 = 0x11c0;
const SLOT: u64 = 0x1200;
const OUTER: u64 = 0x1240;
/// `ping` and `pong` call each other; `round` calls `ping`.
const PING: u64 = 0x12c0;
const PONG: u64 = 0x1300;
const ROUND: u64 = 0x1340;
const EIGHTH: u64 = 0x1380;
const COPY: u64 = 0x13c0;

/// The prototype given to `merged` where a test gives it one.
const PROTOTYPE: &str = "parse line extern int4 merged(int4 *a, int4 *b);";

/// A prototype and a datum told by their size alone, which decomp types by what it reads.
const SIZED: &[&str] = &[
    "parse line extern void shift(xunknown8 value, xunknown8 *into);",
    "map addr r0x401046 xunknown4 state",
];

/// Patterns of the shell's `case` for the commands a control drops.
const UNLOCKING: &str = "'prototype unlock'";
const REMOVING_NAMES: &str = "'remove '*";
const REMOVING_GLOBALS: &str = "'remove '*Ram*";
/// The prototype given again: every one after the first.
const PROTOTYPE_AGAIN: &str = "'parse line extern '*merged*";

/// The pinned decomp behind a filter that turns each command matching `pattern` into a comment,
/// but for the first `kept` of them.
fn without(pattern: &str, kept: usize) -> (Decomp, TempDir) {
    let dir = TempDir::new().unwrap();
    let mut decomp = pinned();
    let wrapper = dir.join("decomp");
    let binary = decomp.binary.to_string_lossy().replace('\'', "'\\''");
    std::fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\nn=0\nwhile IFS= read -r line; do\n\
             case \"$line\" in\n\
             {pattern}) n=$((n+1)); [ $n -gt {kept} ] && line='# dropped';;\n\
             esac\nprintf '%s\\n' \"$line\"\ndone | '{binary}'\n"
        ),
    )
    .unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    decomp.binary = wrapper;
    (decomp, dir)
}

fn pinned() -> Decomp {
    Decomp::at(&atlas_testkit::pins::ghidra().unwrap())
}

fn open(decomp: Decomp, renames: &[(u64, Vec<Rename>)], told: &[&str]) -> Decompiler {
    let mut xml = String::from("<binaryimage arch=\"x86:LE:64:default:gcc\">\n");
    for (at, name, code) in CODE {
        xml.push_str(&format!(
            "<bytechunk space=\"ram\" offset=\"{at:#x}\" readonly=\"true\">{code}</bytechunk>\n\
             <symbol space=\"ram\" offset=\"{at:#x}\" name=\"{name}\"/>\n"
        ));
    }
    xml.push_str("</binaryimage>");
    let mut recover: BTreeSet<String> = CODE.iter().map(|(_, n, _)| n.to_string()).collect();
    recover.retain(|n| !told.iter().any(|c| c.contains(&format!("{n}("))));
    let mut d = Decompiler::new(decomp);
    d.open_annotated(
        SHA,
        BinaryImage {
            xml,
            extern_base: 0x2000,
            data_imports: BTreeMap::new(),
            unapplied: Vec::new(),
        },
        told.iter().map(|c| c.to_string()).collect(),
        recover,
        Annotated {
            renames: renames.iter().cloned().collect(),
            laid: Vec::new(),
        },
    );
    d
}

fn read(d: &mut Decompiler, at: u64) -> Arc<Decompiled> {
    d.decompile(SHA, at).unwrap_or_else(|e| panic!("{e}"))
}

/// `at` read first in a process of its own, and read after `before` in another.
fn first_and_after(
    decomp: &Decomp,
    renames: &[(u64, Vec<Rename>)],
    told: &[&str],
    before: &[u64],
    at: u64,
) -> (Arc<Decompiled>, Arc<Decompiled>) {
    let first = read(&mut open(decomp.clone(), renames, told), at);
    let mut warm = open(decomp.clone(), renames, told);
    read(&mut warm, before[0]);
    let pid = warm.pid(SHA);
    for b in &before[1..] {
        read(&mut warm, *b);
    }
    warm.forget(SHA, at);
    let after = read(&mut warm, at);
    assert!(pid.is_some());
    assert_eq!(pid, warm.pid(SHA), "no reading costs a new process");
    (first, after)
}

/// The whole answer, the C first: what a failure shows.
fn same(a: &Decompiled, b: &Decompiled) {
    assert_eq!(a.c, b.c);
    assert_eq!(a.locals, b.locals);
    assert!(
        a == b,
        "the tokens, the values or what became of the names differ"
    );
}

fn register(name: &str, at: u64) -> Storage {
    Storage::Register {
        register: Register::named(name).unwrap(),
        at,
    }
}

fn rename(storage: Storage, name: &str, ty: Option<&str>) -> Rename {
    Rename {
        storage,
        name: name.into(),
        ty: ty.map(str::to_string),
        array: None,
    }
}

/// The reported fault: the value merged from two calls' XMM0 and passed on in it is `xVar1` or
/// `uVar1` by whether `sink` was recovered before or after `shift`, which it calls, was.
#[test]
fn a_callee_is_recovered_the_same_whatever_was_read_before() {
    let (first, after) = first_and_after(&pinned(), &[], &[], &[SINK], FIRST);
    assert!(first.c.contains("xunknown8 xVar1;"), "{}", first.c);
    same(&first, &after);
    // And a function read after a caller recovered it.
    let (sink, sink_after) = first_and_after(&pinned(), &[], &[], &[FIRST], SINK);
    same(&sink, &sink_after);

    let (control, _dir) = without(UNLOCKING, 0);
    let (first, after) = first_and_after(&control, &[], &[], &[SINK], FIRST);
    assert!(first.c.contains("xunknown8 xVar1;"), "{}", first.c);
    assert!(after.c.contains("uint8 uVar1;"), "{}", after.c);
    let (sink, sink_after) = first_and_after(&control, &[], &[], &[FIRST], SINK);
    assert_ne!(sink.c, sink_after.c);
}

#[test]
fn a_datum_is_named_by_the_function_read_and_not_by_the_first_to_touch_it() {
    let (first, after) = first_and_after(&pinned(), &[], &[], &[STORE], LOAD);
    assert!(first.c.contains("uRam0000000000400fc6"), "{}", first.c);
    same(&first, &after);

    let (control, _dir) = without(REMOVING_GLOBALS, 0);
    let (first, after) = first_and_after(&control, &[], &[], &[STORE], LOAD);
    assert!(first.c.contains("uRam0000000000400fc6"), "{}", first.c);
    assert!(after.c.contains("xRam0000000000400fc6"), "{}", after.c);
}

/// `slot` is read twice for its first C, over `left` recovered in between.
#[test]
fn a_mapped_local_is_declared_once() {
    let names = [(
        SLOT,
        vec![rename(
            Storage::Stack { offset: -24 },
            "kept",
            Some("uint4"),
        )],
    )];
    let declared = |d: &Decompiled| d.c.lines().filter(|l| l.trim() == "uint4 kept;").count();
    let (first, after) = first_and_after(&pinned(), &names, &[], &[FIRST, SLOT], SLOT);
    assert_eq!(1, declared(&first), "{}", first.c);
    assert_eq!(1, first.locals.iter().filter(|l| l.name == "kept").count());
    same(&first, &after);

    let (control, _dir) = without(REMOVING_NAMES, 0);
    let twice = read(&mut open(control, &names, &[]), SLOT);
    assert_eq!(2, declared(&twice), "{}", twice.c);
}

/// Every way a person's name is given: `rename`, `isolate`, `retype`, a `type varnode` split and a
/// parameter, of a function whose prototype decomp makes and of one we give.
#[test]
fn a_function_with_names_reads_again_as_it_did_first() {
    let bare = read(&mut open(pinned(), &[], &[]), MERGED);
    let split = bare
        .values
        .iter()
        .filter_map(|v| v.storage)
        .find(|s| bare.locals.iter().all(|l| l.storage != Some(*s)))
        .unwrap_or_else(|| panic!("{:?}", bare.values));
    let local = vec![
        rename(register("RAX", 0x11c4), "status", Some("uint4")),
        rename(split, "raised", None),
    ];
    let parameter = vec![rename(register("RSI", 0x11bf), "count", Some("uint4 *"))];
    let both = [local.clone(), parameter.clone()].concat();
    for told in [&[][..], &[PROTOTYPE]] {
        for names in [&local, &parameter, &both] {
            let all = [(MERGED, names.clone())];
            let (first, after) = first_and_after(&pinned(), &all, told, &[MERGED, OUTER], MERGED);
            assert_eq!(names.len(), first.renamed.len(), "{:?}", first.unapplied);
            same(&first, &after);
            // Nor does its caller's C change with them.
            let (first, after) = first_and_after(&pinned(), &all, told, &[MERGED], OUTER);
            same(&first, &after);
        }
    }

    let differs = |pattern: &str, kept: usize, names: &[Rename], told: &[&str]| {
        let (control, _dir) = without(pattern, kept);
        let all = [(MERGED, names.to_vec())];
        let (first, after) = first_and_after(&control, &all, told, &[MERGED], MERGED);
        assert!(first != after, "{pattern} {names:?}: {}", after.c);
    };
    differs(REMOVING_NAMES, 0, &local, &[]);
    // Its prototype left locked, and the parameter in it.
    differs(&format!("{UNLOCKING}|{REMOVING_NAMES}"), 0, &parameter, &[]);
    // Not given its prototype again, the function is seen not to be as it was, and the process goes.
    let all = [(MERGED, parameter)];
    let mut kept = open(pinned(), &all, &[PROTOTYPE]);
    read(&mut kept, MERGED);
    assert!(kept.pid(SHA).is_some());
    let (control, _dir) = without(PROTOTYPE_AGAIN, 1);
    let mut gone = open(control, &all, &[PROTOTYPE]);
    read(&mut gone, MERGED);
    assert_eq!(None, gone.pid(SHA));
}

/// Two locals of one name cannot be told apart to be taken back: the C stands, and the process
/// goes. The control: with names of their own, the process stays.
#[test]
fn an_answer_stands_when_its_names_cannot_be_taken_back() {
    let names = |second: &str| {
        [(
            MERGED,
            vec![
                rename(register("RAX", 0x11c4), "same", None),
                rename(register("RAX", 0x11d3), second, None),
            ],
        )]
    };
    let mut d = open(pinned(), &names("same"), &[]);
    let first = read(&mut d, MERGED);
    assert_eq!(None, d.pid(SHA));
    assert!(first.c.contains("same"), "{}", first.c);
    d.forget(SHA, MERGED);
    same(&first, &read(&mut d, MERGED));

    let mut d = open(pinned(), &names("other"), &[]);
    read(&mut d, MERGED);
    assert!(d.pid(SHA).is_some());
}

/// decomp gives a type to what it was told only the size of, and keeps it for the next function.
/// A name it was told stays: nothing of the image's data is taken for decomp's own.
#[test]
fn what_is_told_by_size_alone_is_typed_by_each_function_for_itself() {
    for (before, at, dropped, first_dropped) in [
        (SHIFT, SINK, "'parse line extern '*shift*", 1),
        (EIGHTH, COPY, "'retype state '*", 0),
    ] {
        let (first, after) = first_and_after(&pinned(), &[], SIZED, &[before], at);
        same(&first, &after);
        assert!(at == SINK || first.c.contains("= state;"), "{}", first.c);

        let (control, _dir) = without(dropped, first_dropped);
        let (first, after) = first_and_after(&control, &[], SIZED, &[before], at);
        assert_ne!(first.c, after.c);
    }
}

/// Two functions that call each other are each recovered the same, whichever is read first.
#[test]
fn a_recursive_group_is_recovered_the_same_from_either_end() {
    let orders: [&[u64]; 4] = [&[PING], &[PONG], &[PING, PONG], &[PONG, PING]];
    for before in orders {
        for at in [ROUND, PING, PONG] {
            let (first, after) = first_and_after(&pinned(), &[], &[], before, at);
            same(&first, &after);
        }
    }
    let (control, _dir) = without(UNLOCKING, 0);
    let (first, after) = first_and_after(&control, &[], &[], &[PING], ROUND);
    assert!(first.c.contains(" xVar1;"), "{}", first.c);
    assert!(after.c.contains(" uVar1;"), "{}", after.c);
}

/// Every function has the C it has when read first after any two others, and after all of them in
/// orders that reach each callee through different callers.
#[test]
fn no_order_of_reading_changes_any_c() {
    let names = [
        (
            MERGED,
            vec![
                rename(register("RAX", 0x11c4), "status", None),
                rename(register("RSI", 0x11bf), "count", None),
            ],
        ),
        (
            SLOT,
            vec![rename(
                Storage::Stack { offset: -24 },
                "kept",
                Some("uint4"),
            )],
        ),
    ];
    let all: Vec<u64> = CODE.iter().map(|(at, _, _)| *at).collect();
    for told in [&[][..], &[PROTOTYPE], SIZED] {
        let alone: BTreeMap<u64, Arc<Decompiled>> = all
            .iter()
            .map(|at| (*at, read(&mut open(pinned(), &names, told), *at)))
            .collect();
        let again = |d: &mut Decompiler, at: u64, said: &str| {
            d.forget(SHA, at);
            assert_eq!(alone[&at].c, read(d, at).c, "{at:#x} {said}");
            assert!(alone[&at] == read(d, at), "{at:#x} {said}");
        };
        let mut one = open(pinned(), &names, told);
        for a in &all {
            for b in &all {
                again(&mut one, *a, "");
                again(&mut one, *b, &format!("after {a:#x}"));
            }
        }
        // Each is prime to the 16 functions, so every one is read in each order.
        for step in [1, 3, 5, 7, 9, 11] {
            let mut one = open(pinned(), &names, told);
            for i in 0..2 * all.len() {
                again(
                    &mut one,
                    all[i * step % all.len()],
                    &format!("in steps of {step}"),
                );
            }
        }
    }
}
