// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The synthetic module of the kernel interface scan (ATL-88.8, the plan's KT): kernel_calls.c built
//! by the pinned clang, in the PS4 and the PS5 layout, and read back by the readers that exist (the
//! image, its `.eh_frame` bounds, its call sites, `stub_number`, `stub_calls`): every planted case is
//! where kernel_calls.c says, so stages 2 and 3 can test against it. Every value is invented; no
//! console's byte is involved. Each check has its control: the same reading of a case built not to
//! have the property.

use atlas_image::callsites::{self, Class};
use atlas_image::image::Image;
use atlas_measure::wrappers::{stub_calls, stub_number, StubCall};
use atlas_shared::nid;
use atlas_testkit::sce::{build_kernel_calls, KERNEL_CALLS_EXPORTS, KERNEL_CALLS_IMPORTS};
use iced_x86::{Decoder, DecoderOptions, FlowControl, Instruction, Mnemonic, OpKind, Register};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Built {
    elf: Vec<u8>,
    image: Image,
}

const LAYOUTS: [(&str, bool); 2] = [("ps4", false), ("ps5", true)];

/// A directory of its own for each build: the tests of one binary run side by side.
fn scratch(tag: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    std::env::temp_dir().join(format!(
        "atlas-measure-kernel-calls-{tag}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}

fn build_bytes(tag: &str, ps5: bool) -> Vec<u8> {
    let path = build_kernel_calls(&scratch(tag), ps5).expect("kernel_calls.c builds");
    std::fs::read(path).expect("the built module reads")
}

fn built(ps5: bool) -> Built {
    let elf = build_bytes(if ps5 { "ps5" } else { "ps4" }, ps5);
    let image = Image::read(elf.clone()).expect("the image reads");
    Built { elf, image }
}

impl Built {
    fn sites(&self) -> callsites::Image<'_> {
        callsites::Image::parse(&self.elf).expect("the call sites read")
    }

    /// `.eh_frame`'s `[start, end)` of every function.
    fn functions(&self) -> Vec<(u64, u64)> {
        self.sites().functions()
    }

    fn export(&self, name: &str) -> u64 {
        self.image
            .export_address(&nid(name))
            .unwrap_or_else(|| panic!("{name} is exported"))
    }

    fn size(&self, start: u64) -> u64 {
        let (_, end) = self
            .functions()
            .into_iter()
            .find(|f| f.0 == start)
            .unwrap_or_else(|| panic!("{start:#x} is a function start"));
        end - start
    }

    /// The instructions of the function at `start`, over its `.eh_frame` bounds.
    fn code_at(&self, start: u64) -> Vec<Instruction> {
        let size = self.size(start) as usize;
        let bytes = self.image.bytes_from(start).expect("code bytes");
        Decoder::with_ip(64, &bytes[..size], start, DecoderOptions::NONE)
            .into_iter()
            .collect()
    }

    fn code(&self, name: &str) -> Vec<Instruction> {
        self.code_at(self.export(name))
    }

    /// The NUL-terminated text at `address`, and whether its segment is writable.
    fn text(&self, address: u64) -> (String, bool) {
        let module = self.image.module();
        let seg = module.segment_at(address).expect("in a segment");
        let bytes = module.bytes_from(address).expect("bytes");
        let end = bytes.iter().position(|&b| b == 0).expect("a NUL");
        (
            String::from_utf8(bytes[..end].to_vec()).expect("text"),
            seg.writable,
        )
    }

    /// The name of every import, by its NID.
    fn import_names(&self) -> BTreeMap<String, &'static str> {
        KERNEL_CALLS_IMPORTS
            .iter()
            .chain(&["gKernelCallsExternal"])
            .map(|n| (nid(n), *n))
            .collect()
    }
}

/// The `call` instructions of `code`, in order.
fn calls(code: &[Instruction]) -> Vec<&Instruction> {
    code.iter()
        .filter(|i| i.mnemonic() == Mnemonic::Call)
        .collect()
}

/// The last instruction before `at` in `code` that writes `reg` (by its full register) as its first
/// operand.
fn last_write(code: &[Instruction], at: u64, reg: Register) -> &Instruction {
    code.iter()
        .rfind(|i| {
            i.ip() < at
                && i.op_count() > 0
                && i.op0_kind() == OpKind::Register
                && i.op0_register().full_register() == reg
                && !matches!(
                    i.mnemonic(),
                    Mnemonic::Push | Mnemonic::Cmp | Mnemonic::Test
                )
        })
        .unwrap_or_else(|| panic!("{reg:?} is written before {at:#x}"))
}

/// The immediate `reg` is given before `at`: a `mov reg, imm`, or 0 by `xor reg, reg`.
fn constant(code: &[Instruction], at: u64, reg: Register) -> Option<u64> {
    let i = last_write(code, at, reg);
    match i.mnemonic() {
        Mnemonic::Mov if i.op1_kind() != OpKind::Register && i.op1_kind() != OpKind::Memory => {
            Some(i.immediate(1))
        }
        Mnemonic::Xor
            if i.op1_kind() == OpKind::Register && i.op1_register() == i.op0_register() =>
        {
            Some(0)
        }
        _ => None,
    }
}

/// The address a rip-relative operand of `i` names.
fn rip_target(i: &Instruction) -> Option<u64> {
    (i.memory_base() == Register::RIP).then(|| i.memory_displacement64())
}

#[test]
fn every_export_is_a_function_eh_frame_bounds_in_both_layouts() {
    for (layout, ps5) in LAYOUTS {
        let b = built(ps5);
        let starts: BTreeSet<u64> = b.functions().iter().map(|f| f.0).collect();
        for name in KERNEL_CALLS_EXPORTS {
            assert!(starts.contains(&b.export(name)), "{layout}: {name}");
        }
        assert_eq!(
            b.image.exports().len(),
            KERNEL_CALLS_EXPORTS.len(),
            "{layout}: each export at its own address"
        );
        // Control: the unexported stub is no export.
        assert_eq!(
            b.image.export_address(&nid("kernel_calls_stub_4")),
            None,
            "{layout}"
        );
    }
}

#[test]
fn the_build_is_the_same_twice() {
    for (layout, ps5) in LAYOUTS {
        assert_eq!(
            build_bytes(&format!("{layout}-a"), ps5),
            build_bytes(&format!("{layout}-b"), ps5),
            "{layout}"
        );
    }
    // Control: the comparison tells two builds apart where they differ.
    assert_ne!(
        build_bytes("other-ps4", false),
        build_bytes("other-ps5", true)
    );
}

/// The stub kernel_calls.c does not export: the callee of sceKernelCallsCallStub.
fn unexported_stub(b: &Built) -> u64 {
    calls(&b.code("sceKernelCallsCallStub"))[0].near_branch_target()
}

#[test]
fn the_two_planted_stubs_are_the_only_stubs() {
    for (layout, ps5) in LAYOUTS {
        let b = built(ps5);
        let stub_4 = unexported_stub(&b);
        let mut starts: BTreeSet<u64> = b.functions().iter().map(|f| f.0).collect();
        starts.extend(b.image.exports().keys());
        let stubs: BTreeMap<u64, u64> = starts
            .iter()
            .filter_map(|&s| Some((s, stub_number(b.image.module(), s)?)))
            .collect();
        assert_eq!(
            stubs,
            BTreeMap::from([(b.export("sceKernelCallsStub54"), 54), (stub_4, 4)]),
            "{layout}"
        );
        assert!(b.image.exports().get(&stub_4).is_none(), "{layout}");
        assert!(b.image.unexported(stub_4).is_some(), "{layout}");
        // Control: the stub's shape with an imm32 of 0x80000001 is a start, and no stub.
        let not = b.export("sceKernelCallsNotAStub");
        assert!(starts.contains(&not), "{layout}");
        let bytes = b.image.bytes_from(not).unwrap();
        assert_eq!(
            bytes[..12],
            [0x48, 0xc7, 0xc0, 0x01, 0x00, 0x00, 0x80, 0x49, 0x89, 0xca, 0x0f, 0x05],
            "{layout}"
        );
        assert_eq!(stub_number(b.image.module(), not), None, "{layout}");
    }
}

#[test]
fn the_stub_calls_read_as_planted() {
    use Register::{R8, R9, RCX, RDI, RDX, RSI};
    for (layout, ps5) in LAYOUTS {
        let b = built(ps5);
        let m = b.image.module();
        let read = |name: &str| {
            let at = b.export(name);
            stub_calls(m, at, b.size(at))
        };
        let at = |name: &str| calls(&b.code(name))[0].ip();
        assert_eq!(
            read("sceKernelCallsCallStub"),
            Some(vec![StubCall {
                at: at("sceKernelCallsCallStub"),
                stub: unexported_stub(&b),
                nr: 4,
                // Control: rsi, moved from rdx, is not among them.
                unchanged: vec![RDI, RDX, RCX, R8, R9],
            }]),
            "{layout}"
        );
        assert_eq!(
            read("sceKernelCallsCallStub54"),
            Some(vec![StubCall {
                at: at("sceKernelCallsCallStub54"),
                stub: b.export("sceKernelCallsStub54"),
                nr: 54,
                unchanged: vec![RDI, RSI, RDX, RCX, R8, R9],
            }]),
            "{layout}"
        );
        // Control: a direct call to no stub reads, and is no stub call.
        assert_eq!(read("sceKernelCallsCallNotAStub"), Some(vec![]), "{layout}");
        // A loop around the call is not read; its call is the stub's, and a branch goes back.
        assert_eq!(read("sceKernelCallsStubLoop"), None, "{layout}");
        let code = b.code("sceKernelCallsStubLoop");
        assert_eq!(calls(&code)[0].near_branch_target(), unexported_stub(&b));
        assert!(
            code.iter()
                .any(|i| i.flow_control() == FlowControl::ConditionalBranch
                    && i.near_branch_target() < i.ip()),
            "{layout}"
        );
    }
}

#[test]
fn the_inline_syscalls_follow_a_constant_and_a_load() {
    for (layout, ps5) in LAYOUTS {
        let b = built(ps5);
        let code = b.code("sceKernelCallsInline20");
        assert_eq!(code[1].mnemonic(), Mnemonic::Syscall, "{layout}");
        assert_eq!(constant(&code, code[1].ip(), Register::RAX), Some(20));
        assert_eq!(code[0].op0_register(), Register::EAX, "{layout}");
        // Control: the number read from memory.
        let code = b.code("sceKernelCallsInlineLoad");
        assert_eq!(code[1].mnemonic(), Mnemonic::Syscall, "{layout}");
        assert_eq!(constant(&code, code[1].ip(), Register::RAX), None);
        assert_eq!(code[0].op1_kind(), OpKind::Memory, "{layout}");
        // Neither is a stub: no `mov rax, imm32; mov r10, rcx` before the syscall.
        for name in ["sceKernelCallsInline20", "sceKernelCallsInlineLoad"] {
            assert_eq!(stub_number(b.image.module(), b.export(name)), None);
        }
    }
}

/// Every import site of each function, by name and class, in address order; the reads of
/// `gKernelCallsExternal` left out.
fn sites_by_function(b: &Built) -> BTreeMap<u64, Vec<(&'static str, Class)>> {
    let image = b.sites();
    let names = b.import_names();
    let all: BTreeSet<usize> = (0..image.imports.len()).collect();
    let mut out: BTreeMap<u64, Vec<(&'static str, Class)>> = BTreeMap::new();
    for site in image.sites(&all) {
        let name = names[&image.imports[site.import].nid];
        if name == "gKernelCallsExternal" {
            continue;
        }
        let (start, _) = site.function.expect("each site in a function");
        out.entry(start).or_default().push((name, site.class));
    }
    out
}

#[test]
fn each_function_calls_the_imports_planted_by_class() {
    use Class::*;
    let planted: &[(&str, &[(&str, Class)])] = &[
        ("sceKernelCallsOpenCopy", &[("open", Call)]),
        (
            "sceKernelCallsIoctlEither",
            &[("open", Call), ("open", Call), ("ioctl", Call)],
        ),
        ("sceKernelCallsIndirect", &[("ioctl", Indirect)]),
        ("sceKernelCallsSysctlStack", &[("sysctl", Call)]),
        ("sceKernelCallsSevenBranches", &[("open", Call)]),
        ("sceKernelCallsSixBranches", &[("open", Call)]),
        ("sceKernelCallsTenMarks", &[("open", Call)]),
        ("sceKernelCallsNineMarks", &[("open", Call)]),
        ("sceKernelCallsOpenLiteral", &[("open", Call)]),
        ("sceKernelCallsOpenPassed", &[("open", Call)]),
        ("sceKernelCallsOpenWritable", &[("open", Call)]),
        (
            "sceKernelCallsOpenStack",
            &[("snprintf", Call), ("open", Call)],
        ),
        ("sceKernelCallsOpenLoaded", &[("open", Call)]),
        (
            "sceKernelCallsOpenIoctl",
            &[("open", Call), ("ioctl", Call)],
        ),
        ("sceKernelCallsIoctlPassed", &[("ioctl", Call)]),
        ("sceKernelCallsIoctlGlobal", &[("ioctl", Call)]),
        (
            "sceKernelCallsIoctlLoop",
            &[("open", Call), ("ioctl", Call)],
        ),
        (
            "sceKernelCallsSwitch",
            &[
                ("open", Tail),
                ("sem_open", Call),
                ("sysctlbyname", Tail),
                ("mmap", Call),
                ("ioctl", Tail),
                ("snprintf", Tail),
            ],
        ),
        ("sceKernelCallsSysctlMerged", &[("sysctl", Call)]),
        ("sceKernelCallsSysctlCount", &[("sysctl", Call)]),
        ("sceKernelCallsSysctlWritable", &[("sysctl", Call)]),
        ("sceKernelCallsByName", &[("sysctlbyname", Call)]),
        ("sceKernelCallsByNameTail", &[("sysctlbyname", Tail)]),
        ("sceKernelCallsMmap", &[("mmap", Call)]),
        ("sceKernelCallsSemOpen", &[("sem_open", Call)]),
        ("sceKernelCallsCreateSema", &[("sceKernelCreateSema", Call)]),
        ("sceKernelCallsAddress", &[("sem_open", Ref)]),
    ];
    for (layout, ps5) in LAYOUTS {
        let b = built(ps5);
        let want: BTreeMap<u64, Vec<(&str, Class)>> = planted
            .iter()
            .map(|(f, s)| (b.export(f), s.to_vec()))
            .collect();
        // The whole map: a site in a function the table does not list (the stubs, the stub
        // calls: the control) would be one more key.
        assert_eq!(sites_by_function(&b), want, "{layout}");
    }
}

#[test]
fn every_import_is_listed_and_shm_unlink_is_named_by_a_data_word_alone() {
    for (layout, ps5) in LAYOUTS {
        let b = built(ps5);
        let image = b.sites();
        let names = b.import_names();
        // Every import from libkernel is one kernel_calls.c planted; the only others are the two
        // the PS4 layout adds of its own (module_start, module_stop, by name, of no library).
        let listed: BTreeSet<&str> = image
            .imports
            .iter()
            .filter(|i| i.library.as_deref() == Some("libkernel"))
            .map(|i| {
                names
                    .get(&i.nid)
                    .copied()
                    .unwrap_or_else(|| panic!("{layout}: an import {i:?}"))
            })
            .collect();
        let mut want: BTreeSet<&str> = KERNEL_CALLS_IMPORTS.iter().copied().collect();
        want.insert("gKernelCallsExternal");
        assert_eq!(listed, want, "{layout}");
        let others: BTreeSet<&str> = image
            .imports
            .iter()
            .filter(|i| i.library.as_deref() != Some("libkernel"))
            .map(|i| i.raw.as_str())
            .collect();
        let added = if ps5 {
            BTreeSet::new()
        } else {
            BTreeSet::from(["module_start", "module_stop"])
        };
        assert_eq!(others, added, "{layout}");
        let index = |n: &str| image.imports.iter().position(|i| i.nid == nid(n)).unwrap();
        let shm = index("shm_unlink");
        assert_eq!(image.imports[shm].data.len(), 1, "{layout}: one data word");
        assert!(
            image.sites(&BTreeSet::from([shm])).is_empty(),
            "{layout}: no site"
        );
        // Control: an import the code calls has sites.
        assert!(!image.sites(&BTreeSet::from([index("open")])).is_empty());
    }
}

#[test]
fn the_planted_strings_lie_where_the_cases_say() {
    for (layout, ps5) in LAYOUTS {
        let b = built(ps5);
        let lea = |name: &str, n: usize| {
            let leas: Vec<u64> = b
                .code(name)
                .iter()
                .filter(|i| i.mnemonic() == Mnemonic::Lea)
                .filter_map(rip_target)
                .collect();
            leas[n]
        };
        let dev0 = lea("sceKernelCallsOpenLiteral", 0);
        assert_eq!(b.text(dev0), ("/dev/tinydev0".into(), false), "{layout}");
        for name in [
            "sceKernelCallsOpenCopy",
            "sceKernelCallsIoctlEither",
            "sceKernelCallsSevenBranches",
            "sceKernelCallsSixBranches",
            "sceKernelCallsTenMarks",
            "sceKernelCallsNineMarks",
            "sceKernelCallsOpenIoctl",
            "sceKernelCallsIoctlLoop",
        ] {
            assert_eq!(
                lea(name, 0),
                dev0,
                "{layout}: {name}, one string at one address"
            );
        }
        assert_eq!(
            b.text(lea("sceKernelCallsIoctlEither", 1)),
            ("/dev/tinydev3".into(), false)
        );
        assert_eq!(
            b.text(lea("sceKernelCallsOpenStack", 0)),
            ("/dev/tinydev%d".into(), false)
        );
        assert_eq!(
            b.text(lea("sceKernelCallsByName", 0)),
            ("kern.tinyname".into(), false)
        );
        assert_eq!(
            b.text(lea("sceKernelCallsByNameTail", 0)),
            ("kern.tinytail".into(), false)
        );
        assert_eq!(
            b.text(lea("sceKernelCallsSemOpen", 0)),
            ("/tinysem".into(), false)
        );
        assert_eq!(
            b.text(lea("sceKernelCallsCreateSema", 0)),
            ("TinySema".into(), false)
        );
        // Control: the writable path is the same kind of text, in a writable segment.
        assert_eq!(
            b.text(lea("sceKernelCallsOpenWritable", 0)),
            ("/dev/tinydev2".into(), true),
            "{layout}"
        );
        // "/dev/tinydev1": in read-only data, named by a relocated data word, by no instruction.
        let module = b.image.module();
        let needle = b"/dev/tinydev1\0";
        let dev1 = module
            .segments
            .iter()
            .filter(|s| !s.writable)
            .find_map(|s| {
                s.data
                    .windows(needle.len())
                    .position(|w| w == needle)
                    .map(|p| s.vaddr + p as u64)
            })
            .expect("/dev/tinydev1 in read-only data");
        let words: Vec<u64> = module
            .relocations
            .iter()
            .filter(|r| {
                r.kind
                    == atlas_probe::module::RelocKind::Relative {
                        addend: dev1 as i64,
                    }
            })
            .map(|r| r.offset)
            .collect();
        assert_eq!(words.len(), 1, "{layout}: one data word");
        let referenced: BTreeSet<u64> = b
            .functions()
            .iter()
            .flat_map(|f| b.code_at(f.0))
            .filter_map(|i| rip_target(&i))
            .collect();
        assert!(!referenced.contains(&dev1), "{layout}");
        // Control: the same scan sees the references to "/dev/tinydev0".
        assert!(referenced.contains(&dev0), "{layout}");
    }
}

#[test]
fn the_constants_each_site_is_given_are_planted() {
    use Register::{R8, R9, RBP, RCX, RDI, RDX, RSI};
    for (layout, ps5) in LAYOUTS {
        let b = built(ps5);
        // (function, which call, register, the constant planted; None: none planted).
        let planted: &[(&str, usize, Register, Option<u64>)] = &[
            ("sceKernelCallsOpenLiteral", 0, RSI, Some(2)),
            ("sceKernelCallsOpenCopy", 0, RSI, Some(2)),
            ("sceKernelCallsOpenIoctl", 1, RSI, Some(0xc008_4401)),
            ("sceKernelCallsIoctlPassed", 0, RSI, Some(0xc008_4402)),
            ("sceKernelCallsIoctlGlobal", 0, RSI, Some(0x4004_4403)),
            ("sceKernelCallsIoctlEither", 2, RSI, Some(0xc008_4404)),
            ("sceKernelCallsIoctlLoop", 1, RSI, Some(0xc008_4405)),
            ("sceKernelCallsIndirect", 0, RSI, Some(0x2000_4406)),
            ("sceKernelCallsSysctlStack", 0, RSI, Some(2)),
            ("sceKernelCallsSysctlWritable", 0, RSI, Some(2)),
            ("sceKernelCallsMmap", 0, RDI, Some(0)),
            ("sceKernelCallsMmap", 0, RSI, Some(0x4000)),
            ("sceKernelCallsMmap", 0, RDX, Some(3)),
            ("sceKernelCallsMmap", 0, RCX, Some(0x1002)),
            ("sceKernelCallsMmap", 0, R8, Some(0xffff_ffff)),
            ("sceKernelCallsMmap", 0, R9, Some(0)),
            ("sceKernelCallsSemOpen", 0, RSI, Some(0x200)),
            ("sceKernelCallsCreateSema", 0, RDX, Some(1)),
            ("sceKernelCallsCreateSema", 0, RCX, Some(0)),
            ("sceKernelCallsCreateSema", 0, R8, Some(4)),
            // Controls: the count passed in, the fd loaded from a global, a path loaded.
            ("sceKernelCallsSysctlCount", 0, RSI, None),
            ("sceKernelCallsIoctlGlobal", 0, RDI, None),
            ("sceKernelCallsOpenLoaded", 0, RDI, None),
        ];
        for &(name, n, reg, want) in planted {
            let code = b.code(name);
            let at = calls(&code)[n].ip();
            assert_eq!(constant(&code, at, reg), want, "{layout}: {name} {reg:?}");
        }
        // The fd loaded from writable data; the path loaded through the argument.
        let code = b.code("sceKernelCallsIoctlGlobal");
        let load = last_write(&code, calls(&code)[0].ip(), RDI);
        assert!(b.text(rip_target(load).unwrap()).1, "{layout}: writable");
        let code = b.code("sceKernelCallsOpenLoaded");
        let load = last_write(&code, calls(&code)[0].ip(), RDI);
        assert_eq!((load.memory_base(), load.memory_displacement64()), (RDI, 8));
        // Entry: the passed path and fd reach the call unwritten. Control: the literal's is written.
        for (name, reg) in [
            ("sceKernelCallsOpenPassed", RDI),
            ("sceKernelCallsIoctlPassed", RDI),
            ("sceKernelCallsIndirect", RDI),
            ("sceKernelCallsCreateSema", RDI),
        ] {
            let code = b.code(name);
            let at = code
                .iter()
                .find(|i| i.mnemonic() == Mnemonic::Call)
                .unwrap()
                .ip();
            assert!(
                !code.iter().any(|i| i.ip() < at
                    && i.op_count() > 0
                    && i.op0_kind() == OpKind::Register
                    && i.op0_register().full_register() == reg),
                "{layout}: {name}"
            );
        }
        let code = b.code("sceKernelCallsOpenLiteral");
        assert_eq!(
            last_write(&code, calls(&code)[0].ip(), RDI).mnemonic(),
            Mnemonic::Lea
        );
        // The stack path: rdi is an address in the frame.
        let code = b.code("sceKernelCallsOpenStack");
        let site = calls(&code)[1].ip();
        let copy = last_write(&code, site, RDI);
        let made = last_write(&code, copy.ip(), copy.op1_register().full_register());
        assert_eq!(made.mnemonic(), Mnemonic::Lea, "{layout}");
        assert_eq!(made.memory_base(), RBP, "{layout}");
        // The fd of each ioctl that takes one from open: open's eax, copied.
        for (name, n) in [
            ("sceKernelCallsOpenIoctl", 1),
            ("sceKernelCallsIoctlEither", 2),
            ("sceKernelCallsIoctlLoop", 1),
        ] {
            let code = b.code(name);
            let site = calls(&code)[n].ip();
            let w = last_write(&code, site, RDI);
            assert_eq!(w.mnemonic(), Mnemonic::Mov, "{layout}: {name}");
            assert_eq!(w.op1_kind(), OpKind::Register, "{layout}: {name}");
        }
    }
}

#[test]
fn the_paths_to_each_site_are_planted() {
    for (layout, ps5) in LAYOUTS {
        let b = built(ps5);
        let forward = |name: &str| {
            let code = b.code(name);
            let site = calls(&code).last().unwrap().ip();
            code.iter()
                .filter(|i| i.ip() < site)
                .filter(|i| i.flow_control() == FlowControl::ConditionalBranch)
                .filter(|i| i.near_branch_target() > i.ip() && i.near_branch_target() < site)
                .count()
        };
        // Seven branches over one instruction: 128 paths; six (the control): 64.
        assert_eq!(forward("sceKernelCallsSevenBranches"), 7, "{layout}");
        assert_eq!(forward("sceKernelCallsSixBranches"), 6, "{layout}");
        // Ten branches each over a store of its own frame byte: 1024 states; nine (the control):
        // 512.
        let marks = |name: &str| {
            let code = b.code(name);
            let stored: BTreeSet<u64> = code
                .iter()
                .filter(|i| i.mnemonic() == Mnemonic::Mov && i.op0_kind() == OpKind::Memory)
                .filter(|i| i.memory_base() == Register::RSP && i.memory_size().size() == 1)
                .map(|i| i.memory_displacement64())
                .collect();
            (forward(name), stored.len())
        };
        assert_eq!(marks("sceKernelCallsTenMarks"), (10, 10), "{layout}");
        assert_eq!(marks("sceKernelCallsNineMarks"), (9, 9), "{layout}");
        // Two opens on two branches before the ioctl.
        let code = b.code("sceKernelCallsIoctlEither");
        let c = calls(&code);
        assert_eq!(c.len(), 3, "{layout}");
        assert!(
            code.iter()
                .any(|i| i.flow_control() == FlowControl::ConditionalBranch
                    && i.near_branch_target() > c[0].ip()
                    && i.near_branch_target() < c[1].ip()),
            "{layout}"
        );
        // The error branch after open leaves for past the ioctl. Control for the loop: its
        // branch goes back over the ioctl.
        let code = b.code("sceKernelCallsOpenIoctl");
        let ioctl = calls(&code)[1].ip();
        let away: Vec<&Instruction> = code
            .iter()
            .filter(|i| i.flow_control() == FlowControl::ConditionalBranch)
            .collect();
        assert_eq!(away.len(), 1, "{layout}");
        assert!(away[0].near_branch_target() > ioctl, "{layout}");
        let code = b.code("sceKernelCallsIoctlLoop");
        let ioctl = calls(&code)[1].ip();
        assert!(
            code.iter()
                .any(|i| i.flow_control() == FlowControl::ConditionalBranch
                    && i.ip() > ioctl
                    && i.near_branch_target() <= ioctl),
            "{layout}"
        );
        // The switch jumps through a table. Control: no other function jumps indirectly.
        for name in KERNEL_CALLS_EXPORTS {
            let indirect = b
                .code(name)
                .iter()
                .any(|i| i.flow_control() == FlowControl::IndirectBranch);
            assert_eq!(
                indirect,
                *name == "sceKernelCallsSwitch",
                "{layout}: {name}"
            );
        }
    }
}

#[test]
fn the_sysctl_mibs_are_planted() {
    for (layout, ps5) in LAYOUTS {
        let b = built(ps5);
        // Two dwords on the stack, then their address in rdi.
        let code = b.code("sceKernelCallsSysctlStack");
        let site = calls(&code)[0].ip();
        let stores: Vec<(i64, u64)> = code
            .iter()
            .filter(|i| i.ip() < site && i.mnemonic() == Mnemonic::Mov)
            .filter(|i| i.op0_kind() == OpKind::Memory && i.memory_base() == Register::RSP)
            .map(|i| {
                assert_eq!(i.memory_size().size(), 4, "{layout}: dwords");
                (i.memory_displacement64() as i64, i.immediate(1))
            })
            .collect();
        assert_eq!(stores, vec![(8, 1), (0xc, 14)], "{layout}");
        let rdi = last_write(&code, site, Register::RDI);
        assert_eq!(
            (
                rdi.mnemonic(),
                rdi.memory_base(),
                rdi.memory_displacement64()
            ),
            (Mnemonic::Lea, Register::RSP, 8),
            "{layout}"
        );
        // Control: the same MIB in C, which clang stores as one qword (so no dword is stored).
        for name in ["sceKernelCallsSysctlMerged", "sceKernelCallsSysctlCount"] {
            let code = b.code(name);
            let site = calls(&code)[0].ip();
            let stores: Vec<usize> = code
                .iter()
                .filter(|i| i.ip() < site && i.mnemonic() == Mnemonic::Mov)
                .filter(|i| i.op0_kind() == OpKind::Memory)
                .map(|i| i.memory_size().size())
                .collect();
            assert_eq!(stores, vec![8], "{layout}: {name}");
            let wide = last_write(&code, site, Register::RAX);
            assert_eq!(wide.immediate(1), 0xe_0000_0001, "{layout}: {name}");
        }
        // The writable MIB: {1, 6} in a writable segment.
        let code = b.code("sceKernelCallsSysctlWritable");
        let at = rip_target(last_write(&code, calls(&code)[0].ip(), Register::RDI)).unwrap();
        let module = b.image.module();
        assert!(module.segment_at(at).unwrap().writable, "{layout}");
        let bytes = module.bytes_from(at).unwrap();
        assert_eq!(bytes[..8], [1, 0, 0, 0, 6, 0, 0, 0], "{layout}");
    }
}
