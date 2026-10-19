// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A function's body (ATL-100.2, decision-31 points 2 and 4): what only an address makes different
//! is masked and nothing else, a target inside the function is kept, each outside reference says
//! what it names, a function that is only a jump says where to, and the floor is held. Byte streams
//! written here by hand, and the identity images (ATL-100.1) in both layouts; each check with its
//! control. Every value is invented.

#[path = "support/identity.rs"]
mod support;

use atlas_format::identity::Address;
use atlas_measure::identity::body::{self, Names};
use atlas_measure::identity::{NotRead, Target, MIN_BYTES, MIN_INSTRUCTIONS};
use atlas_shared::nid;
use support::{pair, LAYOUTS};

/// A branch target a function, every other data (every target data with `data`), and no import
/// slot but `slot`.
#[derive(Default)]
struct Plain {
    slot: Option<u64>,
    data: bool,
}

impl Names for Plain {
    fn target(&self, address: u64, memory: bool) -> (Target, Option<String>) {
        let target = if memory || self.data {
            Target::Data(Address(address))
        } else {
            Target::Function(Address(address))
        };
        (target, None)
    }
    fn import_slot(&self, address: u64) -> bool {
        self.slot == Some(address)
    }
}

const START: u64 = 0x1000;

fn shape(bytes: &[u8]) -> [u8; 32] {
    body::of_bytes(bytes, START, &Plain::default())
        .expect("the bytes decode")
        .shape
}

/// `prefix`, then `insn`, then a `ret`.
fn with(insn: &[u8]) -> Vec<u8> {
    let mut v = vec![0x55, 0x48, 0x89, 0xe5]; // push rbp; mov rbp, rsp
    v.extend_from_slice(insn);
    v.extend_from_slice(&[0x5d, 0xc3]); // pop rbp; ret
    v
}

/// Two calls whose rel32 alone differ (both out of the function) are one shape, and so are two
/// jumps whose rel8 alone differ; the control: two moves whose imm32 alone differ are two.
#[test]
fn a_branch_displacement_is_masked() {
    assert_eq!(
        shape(&with(&[0xe8, 0x10, 0x20, 0x00, 0x00])),
        shape(&with(&[0xe8, 0x70, 0x31, 0x00, 0x00]))
    );
    assert_eq!(shape(&with(&[0xeb, 0x40])), shape(&with(&[0xeb, 0x60])));
    assert_ne!(
        shape(&with(&[0xb8, 0x01, 0x00, 0x00, 0x00])),
        shape(&with(&[0xb8, 0x02, 0x00, 0x00, 0x00]))
    );
    // rel8 and rel32 to one place are two encodings, and two shapes.
    assert_ne!(
        shape(&with(&[0xeb, 0x40])),
        shape(&with(&[0xe9, 0x40, 0x00, 0x00, 0x00]))
    );
}

/// Two `lea rax, [rip+d]` whose disp32 alone differ are one shape, and so are two
/// `mov dword [rip+d], 1`, whose immediate follows the displacement; the controls: two
/// `lea rax, [rbx+d8]` whose displacement differs are two shapes, and two `mov dword [rip+d], imm`
/// whose immediate differs are two.
#[test]
fn a_rip_relative_displacement_is_masked() {
    assert_eq!(
        shape(&with(&[0x48, 0x8d, 0x05, 0x00, 0x10, 0x00, 0x00])),
        shape(&with(&[0x48, 0x8d, 0x05, 0x44, 0x23, 0x01, 0x00]))
    );
    assert_ne!(
        shape(&with(&[0x48, 0x8d, 0x43, 0x08])),
        shape(&with(&[0x48, 0x8d, 0x43, 0x10]))
    );
    let store = |disp: [u8; 4], imm: u8| {
        let mut v = vec![0xc7, 0x05];
        v.extend_from_slice(&disp);
        v.extend_from_slice(&[imm, 0, 0, 0]);
        shape(&with(&v))
    };
    assert_eq!(store([0, 0x10, 0, 0], 1), store([0x80, 0x22, 0, 0], 1));
    assert_ne!(store([0, 0x10, 0, 0], 1), store([0, 0x10, 0, 0], 2));
}

/// A `je` to offset 0x10 and one to 0x14 of the function are two shapes: an inside target is
/// kept. The control: the same function at another start, its inside target at the same offset,
/// is one shape; and an inside target is no reference.
#[test]
fn an_inside_target_is_kept() {
    // je +n; then nops to 0x18; ret.
    let jump = |rel: u8| {
        let mut v = vec![0x74, rel];
        v.resize(0x18, 0x90);
        v.push(0xc3);
        v
    };
    assert_ne!(shape(&jump(0x0e)), shape(&jump(0x12)));
    let plain = Plain::default();
    let here = body::of_bytes(&jump(0x0e), START, &plain).expect("decodes");
    let there = body::of_bytes(&jump(0x0e), START + 0x7340, &plain).expect("decodes");
    assert_eq!(here.shape, there.shape);
    assert!(here.references.is_empty(), "{:?}", here.references);
    // The same je with a target past the end is a reference.
    let out = body::of_bytes(&jump(0x40), START, &plain).expect("decodes");
    assert_eq!(out.references.len(), 1);
    assert_eq!(out.references[0].offset, 0);
    assert_eq!(
        out.references[0].target,
        Target::Function(Address(START + 0x42))
    );
}

/// Bytes that do not decode give no body; the control: the same bytes with the invalid one taken
/// out do.
#[test]
fn an_extent_that_does_not_decode_is_not_read() {
    let plain = Plain::default();
    assert_eq!(
        body::of_bytes(&[0x55, 0x0f, 0x0b, 0x06, 0xc3], START, &plain),
        Err(NotRead::Undecodable)
    );
    assert!(body::of_bytes(&[0x55, 0x0f, 0x0b, 0xc3], START, &plain).is_ok());
    assert_eq!(
        body::of_bytes(&[], START, &plain),
        Err(NotRead::Undecodable)
    );
}

/// A `jmp [rip+d]` through an import slot is only a jump; the controls: the same `jmp` through
/// memory that is no slot, `jmp rax`, a `jmp` to an address no function, export or import is at,
/// and a `jmp` followed by anything are not.
#[test]
fn only_a_jump_is_one_jmp_out() {
    let slot_jmp = [0xff, 0x25, 0xfa, 0x0f, 0x00, 0x00]; // jmp [rip+0xffa] → START + 0x1000
    let slot = START + 6 + 0xffa;
    let read = |bytes: &[u8], slot: Option<u64>| {
        body::of_bytes(bytes, START, &Plain { slot, data: false })
            .expect("decodes")
            .jump_only
    };
    assert_eq!(
        read(&slot_jmp, Some(slot)),
        Some(Target::Data(Address(slot)))
    );
    assert_eq!(read(&slot_jmp, None), None);
    assert_eq!(read(&[0xff, 0xe0], Some(slot)), None);
    assert_eq!(
        read(&[0xe9, 0x00, 0x10, 0x00, 0x00], None),
        Some(Target::Function(Address(START + 5 + 0x1000)))
    );
    // A jmp to an address the image names nothing at goes nowhere known: not only a jump.
    let to_data = body::of_bytes(
        &[0xe9, 0x00, 0x10, 0x00, 0x00],
        START,
        &Plain {
            slot: None,
            data: true,
        },
    )
    .expect("decodes");
    assert_eq!(to_data.jump_only, None);
    assert_eq!(read(&[0xe9, 0x00, 0x10, 0x00, 0x00, 0xcc], None), None);
}

/// Each outside reference of the identity images says what it names, at the offset of its
/// instruction: an import through its PLT entry (identity_measure's strlen), through its GOT data
/// word (identity_external's variable), a read-only string by its text and the import it is passed
/// to (identity_greet), a writable global (identity_count), a function nothing exports
/// (identity_outer's helper), an export by its NID (identity_via's callee). The control:
/// identity_mix, whose every branch stays inside it, has none.
#[test]
fn each_reference_says_what_it_names() {
    for (layout, ps5) in LAYOUTS {
        let (a, _) = pair(ps5);
        let import = |name: &str| Target::Import {
            nid: nid(name),
            library: Some("libkernel".to_string()),
        };
        let targets = |name: &str| -> Vec<Target> {
            a.body(name)
                .references
                .iter()
                .map(|r| r.target.clone())
                .collect()
        };
        assert_eq!(
            targets("identity_measure"),
            vec![import("strlen"), import("strlen")],
            "{layout}"
        );
        assert_eq!(
            targets("identity_external"),
            vec![import("gIdentityExternal")],
            "{layout}"
        );
        let greet = targets("identity_greet");
        assert!(
            matches!(&greet[..], [s @ Target::String(_), i] if a.body("identity_greet").text(s) == Some("identity says hello") && *i == import("identity_show")),
            "{layout}: {greet:?}"
        );
        let count = targets("identity_count");
        assert!(
            count.len() == 2 && count.iter().all(|t| matches!(t, Target::Data(_))),
            "{layout}: {count:?}"
        );
        assert_eq!(count[0], count[1], "{layout}: one global");
        assert_eq!(
            targets("identity_outer"),
            vec![Target::Function(Address(a.at("identity_helper"))); 2],
            "{layout}"
        );
        let callee = Target::Export {
            nids: vec![nid("identity_callee")],
            address: Address(a.at("identity_callee")),
        };
        assert_eq!(
            targets("identity_via"),
            vec![callee.clone(), callee],
            "{layout}"
        );
        assert_eq!(targets("identity_mix"), Vec::new(), "{layout}");
        // The offsets are the instructions'.
        let measure = a.body("identity_measure");
        let mut offsets: Vec<u32> = measure.references.iter().map(|r| r.offset).collect();
        offsets.dedup();
        assert_eq!(offsets.len(), 2, "{layout}: two calls");
        assert!(offsets.iter().all(|o| u64::from(*o) < measure.len()));
    }
}

/// A copy moved to another address is the same shape as what it copies (identity_b's
/// identity_mix after its padding, and its identity_measure), and so is a copy whose references
/// name other things (identity_measure_other calls another import); the control: a body of other
/// instructions (identity_helper_other's constant) is another shape.
#[test]
fn a_moved_copy_is_the_same_shape() {
    for (layout, ps5) in LAYOUTS {
        let (a, b) = pair(ps5);
        assert_ne!(
            a.at("identity_mix"),
            b.at("identity_mix"),
            "{layout}: moved"
        );
        for name in ["identity_mix", "identity_measure", "identity_outer"] {
            assert_eq!(a.body(name).shape, b.body(name).shape, "{layout} {name}");
        }
        assert_eq!(
            a.body("identity_measure").shape,
            b.body("identity_measure_other").shape,
            "{layout}"
        );
        assert_ne!(
            b.body("identity_measure").references,
            b.body("identity_measure_other").references,
            "{layout}"
        );
        assert_ne!(
            a.body("identity_helper").shape,
            b.body("identity_helper_other").shape,
            "{layout}"
        );
    }
}

/// The images' jump-only functions say where they go: to a function nothing exports, to an
/// export, to an import's PLT entry, through an import's GOT slot (decision-29). The controls: a
/// `jmp` through a register, and a call followed by a return, are not only a jump; nor is any
/// function of more than one instruction.
#[test]
fn an_export_that_only_jumps_says_where() {
    for (layout, ps5) in LAYOUTS {
        let (a, _) = pair(ps5);
        let show = Target::Import {
            nid: nid("identity_show"),
            library: Some("libkernel".to_string()),
        };
        let only = |name: &str| a.body(name).jump_only.clone();
        assert_eq!(
            only("identity_jumps_internal"),
            Some(Target::Function(Address(a.at("identity_helper")))),
            "{layout}"
        );
        assert_eq!(
            only("identity_jumps_export"),
            Some(Target::Export {
                nids: vec![nid("identity_mix")],
                address: Address(a.at("identity_mix"))
            }),
            "{layout}"
        );
        assert_eq!(only("identity_jumps_plt"), Some(show.clone()), "{layout}");
        assert_eq!(only("identity_jumps_slot"), Some(show), "{layout}");
        assert_eq!(only("identity_jumps_register"), None, "{layout}");
        assert_eq!(only("identity_calls"), None, "{layout}");
        let jumping: Vec<u64> = a
            .code
            .bodies
            .values()
            .filter(|b| b.jump_only.is_some())
            .map(|b| b.start)
            .collect();
        assert_eq!(jumping.len(), 4, "{layout}: {jumping:x?}");
    }
}

/// The floor is 16 bytes and 4 instructions: identity_floor16 (16 bytes, 4) is at it; the
/// controls: identity_floor15 (15 bytes) and identity_floor3 (3 instructions, 18 bytes) are
/// under it, as is identity_zero.
#[test]
fn the_floor_is_sixteen_bytes_and_four_instructions() {
    assert_eq!((MIN_BYTES, MIN_INSTRUCTIONS), (16, 4));
    for (layout, ps5) in LAYOUTS {
        let (a, _) = pair(ps5);
        let at = |name: &str| {
            let b = a.body(name);
            (b.len(), b.instructions, b.under_floor())
        };
        assert_eq!(at("identity_floor16"), (16, 4, false), "{layout}");
        assert_eq!(at("identity_floor15"), (15, 4, true), "{layout}");
        assert_eq!(at("identity_floor3"), (18, 3, true), "{layout}");
        assert!(a.body("identity_zero").under_floor(), "{layout}");
        assert!(!a.body("identity_mix").under_floor(), "{layout}");
    }
}

/// Every extent of the images reads but the PLT's, and every export has one; the control: the
/// PLT, where lld gives it an extent, is the PLT and no body.
#[test]
fn every_extent_reads_but_the_plt() {
    for (layout, ps5) in LAYOUTS {
        let (a, b) = pair(ps5);
        for image in [&a, &b] {
            let code = &image.code;
            assert!(
                code.not_read.values().all(|w| *w == NotRead::Plt),
                "{layout} {}: {:?}",
                code.name,
                code.not_read
            );
            assert_eq!(code.no_extent_exports, Vec::<u64>::new(), "{layout}");
            assert_eq!(
                code.functions,
                code.bodies.len() + code.not_read.len(),
                "{layout}"
            );
            for name in image
                .functions
                .keys()
                .filter(|n| n.starts_with("identity_"))
            {
                assert!(
                    code.bodies.contains_key(&image.at(name)),
                    "{layout} {}: {name}",
                    code.name
                );
            }
        }
        assert_eq!(
            a.code.exports.len(),
            atlas_testkit::sce::IDENTITY_A_EXPORTS.len(),
            "{layout}"
        );
    }
}
