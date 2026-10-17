// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The syscall stubs of one image and the direct calls of them (ATL-88.10, the plan's K2b), over
//! kernel_calls.c (ATL-88.8) in both layouts: every planted stub found at its start, exported or
//! not, every planted stub call read with the registers it passes unchanged, and every function the
//! reading refuses listed with why. Each with its control. Every value is invented.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use atlas_image::callsites;
use atlas_image::image::Image;
use atlas_image::sce::SceImage;
use atlas_measure::kernel::stubs::{self, Start, Stub};
use atlas_measure::wrappers::NotRead;
use atlas_shared::nid;
use atlas_testkit::sce::build_kernel_calls;
use iced_x86::Register;

const LAYOUTS: [(&str, bool); 2] = [("ps4", false), ("ps5", true)];

struct Built {
    image: Image,
    starts: Vec<Start>,
}

fn built(ps5: bool) -> Built {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let out: PathBuf = std::env::temp_dir().join(format!(
        "atlas-measure-kernel-stubs-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let path = build_kernel_calls(&out, ps5).expect("kernel_calls.c builds");
    let elf = std::fs::read(&path).expect("the module reads");
    let _ = std::fs::remove_dir_all(&out);
    let functions = callsites::Image::parse(&elf)
        .expect("the call sites read")
        .functions();
    let sce = SceImage::parse(&elf).expect("the SCE tables read");
    let starts = stubs::starts(&functions, &sce.exports);
    Built {
        image: Image::read(elf).expect("the image reads"),
        starts,
    }
}

impl Built {
    fn export(&self, name: &str) -> u64 {
        self.image
            .export_address(&nid(name))
            .unwrap_or_else(|| panic!("{name} is exported"))
    }

    fn stubs(&self) -> Vec<Stub> {
        stubs::stubs(self.image.module(), &self.starts)
    }

    fn start(&self, address: u64) -> &Start {
        self.starts
            .iter()
            .find(|s| s.address == address)
            .unwrap_or_else(|| panic!("{address:#x} is a start"))
    }

    /// The stub kernel_calls.c does not export: the one stub at a start no export names.
    fn unexported_stub(&self) -> u64 {
        let found: Vec<u64> = self
            .stubs()
            .iter()
            .filter(|s| s.nids.is_empty())
            .map(|s| s.address)
            .collect();
        assert_eq!(found.len(), 1, "{found:x?}");
        found[0]
    }
}

#[test]
fn an_exported_stub_is_found_with_its_nid() {
    for (layout, ps5) in LAYOUTS {
        let b = built(ps5);
        let at = b.export("sceKernelCallsStub54");
        assert!(
            b.stubs().contains(&Stub {
                address: at,
                nids: vec![nid("sceKernelCallsStub54")],
                nr: 54,
            }),
            "{layout}: {:?}",
            b.stubs()
        );
    }
}

#[test]
fn an_unexported_stub_is_found_with_no_nid() {
    for (layout, ps5) in LAYOUTS {
        let b = built(ps5);
        let at = b.unexported_stub();
        assert!(b.image.unexported(at).is_some(), "{layout}");
        assert_eq!(
            b.stubs().len(),
            2,
            "{layout}: the two planted stubs, and no other"
        );
        assert!(b.stubs().contains(&Stub {
            address: at,
            nids: vec![],
            nr: 4,
        }));
    }
}

#[test]
fn control_an_imm32_of_0x80000000_is_no_stub() {
    for (layout, ps5) in LAYOUTS {
        let b = built(ps5);
        let not = b.export("sceKernelCallsNotAStub");
        assert_eq!(b.start(not).nids, vec![nid("sceKernelCallsNotAStub")]);
        assert!(
            !b.stubs().iter().any(|s| s.address == not),
            "{layout}: {:?}",
            b.stubs()
        );
    }
}

#[test]
fn a_direct_call_to_a_stub_is_listed_with_its_unchanged_registers() {
    use Register::{R8, R9, RCX, RDI, RDX, RSI};
    for (layout, ps5) in LAYOUTS {
        let b = built(ps5);
        let (read, _) = stubs::stub_calls(b.image.module(), &b.starts);
        let of = |name: &str| {
            let at = b.export(name);
            read.iter()
                .find(|f| f.start.address == at)
                .unwrap_or_else(|| panic!("{layout}: {name} is listed"))
        };
        let f = of("sceKernelCallsCallStub54");
        assert_eq!(f.start.nids, vec![nid("sceKernelCallsCallStub54")]);
        assert_eq!(f.calls.len(), 1);
        assert_eq!(
            (f.calls[0].stub, f.calls[0].nr),
            (b.export("sceKernelCallsStub54"), 54)
        );
        assert_eq!(f.calls[0].unchanged, vec![RDI, RSI, RDX, RCX, R8, R9]);
        let f = of("sceKernelCallsCallStub");
        assert_eq!((f.calls[0].stub, f.calls[0].nr), (b.unexported_stub(), 4));
        // Only the functions that call a stub: a direct call to no stub is in neither list.
        let not_a_stub = b.export("sceKernelCallsCallNotAStub");
        assert!(!read.iter().any(|f| f.start.address == not_a_stub));
        assert_eq!(read.len(), 2, "{layout}: {read:?}");
    }
}

#[test]
fn control_a_moved_argument_is_not_unchanged() {
    use Register::{R8, R9, RCX, RDI, RDX};
    for (layout, ps5) in LAYOUTS {
        let b = built(ps5);
        let (read, _) = stubs::stub_calls(b.image.module(), &b.starts);
        let at = b.export("sceKernelCallsCallStub");
        let f = read.iter().find(|f| f.start.address == at).expect("listed");
        // rsi, moved from rdx, is not among them.
        assert_eq!(
            f.calls[0].unchanged,
            vec![RDI, RDX, RCX, R8, R9],
            "{layout}"
        );
    }
}

#[test]
fn a_function_with_a_loop_is_not_read_as_backward_branch() {
    for (layout, ps5) in LAYOUTS {
        let b = built(ps5);
        let (read, not) = stubs::stub_calls(b.image.module(), &b.starts);
        let why = |name: &str| {
            let at = b.export(name);
            not.iter()
                .find(|(s, _)| s.address == at)
                .map(|(_, why)| *why)
        };
        assert_eq!(
            why("sceKernelCallsStubLoop"),
            Some(NotRead::BackwardBranch),
            "{layout}"
        );
        assert_eq!(
            why("sceKernelCallsSwitch"),
            Some(NotRead::IndirectJump),
            "{layout}"
        );
        // The control: a function with no loop and no jump table is read.
        assert_eq!(why("sceKernelCallsCallStub54"), None, "{layout}");
        // No function is in both lists.
        assert!(read
            .iter()
            .all(|f| !not.iter().any(|(s, _)| s.address == f.start.address)));
    }
}

#[test]
fn a_start_of_no_size_is_not_read_as_no_size() {
    let b = built(false);
    let at = b.export("sceKernelCallsCallStub54");
    let mut start = b.start(at).clone();
    start.size = None;
    let (read, not) = stubs::stub_calls(b.image.module(), &[start.clone()]);
    assert!(read.is_empty());
    assert_eq!(not, vec![(start, NotRead::NoSize)]);
    // The control: the same start with its size is read.
    let (read, not) = stubs::stub_calls(b.image.module(), &[b.start(at).clone()]);
    assert_eq!((read.len(), not.len()), (1, 0));
}

#[test]
fn starts_are_sorted_and_each_once() {
    for (layout, ps5) in LAYOUTS {
        let b = built(ps5);
        assert!(
            b.starts.windows(2).all(|w| w[0].address < w[1].address),
            "{layout}"
        );
        // Every export is a start with its NID, and every `.eh_frame` start is one.
        for name in atlas_testkit::sce::KERNEL_CALLS_EXPORTS {
            assert!(b.start(b.export(name)).nids.contains(&nid(name)), "{name}");
        }
        assert!(b.starts.iter().all(|s| s.size.is_some()), "{layout}");
        // The control: an export left out of the export table is still a start through
        // `.eh_frame`, with no NID; one left out of `.eh_frame` too is no start.
        let functions = vec![(0x10, 0x20), (0x10, 0x20), (0x30, 0x34)];
        let starts = stubs::starts(&functions, &[]);
        assert_eq!(
            starts,
            vec![
                Start {
                    address: 0x10,
                    size: Some(0x10),
                    nids: vec![]
                },
                Start {
                    address: 0x30,
                    size: Some(4),
                    nids: vec![]
                }
            ]
        );
    }
}

#[test]
fn both_layouts_give_the_same_stubs() {
    let shape = |b: &Built| {
        let mut s: Vec<(Vec<String>, u64)> =
            b.stubs().into_iter().map(|s| (s.nids, s.nr)).collect();
        s.sort();
        s
    };
    let (ps4, ps5) = (built(false), built(true));
    assert_eq!(shape(&ps4), shape(&ps5));
    assert_eq!(
        shape(&ps4),
        vec![(vec![], 4), (vec![nid("sceKernelCallsStub54")], 54)]
    );
}
