// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What the `reach` kind's reading calls the copy of one object (atl-107.87), over functions
//! assembled here: the loads and stores a compiler makes of a structure's assignment, a string
//! instruction and a call of memcpy; and each run of code that looks like one and is none, beside
//! the control it differs from in one instruction. Every value is invented.

use std::collections::BTreeMap;

use atlas_format::reach::{By, Copied, Direction};
use atlas_measure::reach::file::arguments;
use atlas_measure::reach::{Code, Reader};
use iced_x86::code_asm::*;

const F: u64 = 0x1000;
const G: u64 = 0x4000;
const IMPORT: u64 = 0x9000;

type Build<'a> = &'a dyn Fn(&mut CodeAssembler) -> Result<(), iced_x86::IcedError>;

/// The copies of each argument of the function at [`F`], [`IMPORT`] being a call of `name`.
fn read(functions: &[(u64, Build)], name: &str) -> Vec<(u8, Copied)> {
    let import = (atlas_shared::nid(name), Some("libSceOther".to_string()));
    let code = Code::given(
        functions.iter().map(|(at, build)| {
            let mut a = CodeAssembler::new(64).expect("an assembler");
            build(&mut a).expect("assembles");
            (*at, a.assemble(*at).expect("encodes"))
        }),
        BTreeMap::from([(IMPORT, import)]),
        BTreeMap::new(),
    );
    arguments(&Reader::new(&code).read(F))
        .into_iter()
        .flat_map(|a| a.copies.into_iter().map(move |c| (a.arg, c)))
        .collect()
}

/// Each copy as its argument, its start, its bytes and how many instructions make it.
fn of(f: Build) -> Vec<(u8, i64, u64, usize)> {
    read(&[(F, f)], "memcpy")
        .into_iter()
        .map(|(arg, c)| (arg, c.offset, c.bytes, c.at.len()))
        .collect()
}

const NONE: [(u8, i64, u64, usize); 0] = [];

/// 0x28 bytes behind the first argument copied into the function's own object, in pieces of 32
/// and 8, in no order; and `between` the loads and the stores.
fn copied(between: Build) -> Vec<(u8, i64, u64, usize)> {
    of(&|a| {
        a.mov(rax, qword_ptr(rdi + 0x20))?;
        a.vmovups(ymm0, ymmword_ptr(rdi))?;
        between(a)?;
        a.mov(qword_ptr(rsp - 0x20), rax)?;
        a.vmovups(ymmword_ptr(rsp - 0x40), ymm0)?;
        a.ret()
    })
}

#[test]
fn the_pieces_of_one_object_are_its_copy() {
    assert_eq!(copied(&|_| Ok(())), [(0, 0, 0x28, 2)]);
    let one = read(
        &[(F, &|a| {
            a.movups(xmm0, xmmword_ptr(rdi + 8))?;
            a.movups(xmm1, xmmword_ptr(rdi + 0x18))?;
            a.movaps(xmmword_ptr(rsi + 0x10), xmm1)?;
            a.movaps(xmmword_ptr(rsi), xmm0)?;
            a.ret()
        })],
        "memcpy",
    );
    let copy = |access, offset, at: [u64; 2]| Copied {
        offset,
        bytes: 0x20,
        access,
        by: By::Moves,
        at: at.to_vec(),
        function: F,
        steps: vec![],
        through: vec![],
    };
    // From one argument to the other, each its own instructions by offset.
    assert_eq!(
        one,
        [
            (0, copy(Direction::Read, 8, [0x1000, 0x1004])),
            (1, copy(Direction::Write, 0, [0x100c, 0x1008])),
        ]
    );
}

/// The same loads with one thing about the stores, or between them, another.
#[test]
fn loads_that_are_no_copy_are_none() {
    // A register of the value, of the destination or of the source written between.
    assert_eq!(copied(&|a| a.xor(eax, eax)), NONE_BUT_32);
    assert_eq!(copied(&|a| a.vxorps(ymm0, ymm0, ymm1)), NONE);
    assert_eq!(copied(&|a| a.add(rcx, 1)), [(0, 0, 0x28, 2)]);
    // A call or a jump between them, and a jump to between them.
    assert_eq!(copied(&|a| a.call(IMPORT)), NONE);
    assert_eq!(
        copied(&|a| {
            let mut next = a.create_label();
            a.test(ecx, ecx)?;
            a.je(next)?;
            a.set_label(&mut next)?;
            a.nop()
        }),
        NONE
    );
    // No store at all, and one of part of the value.
    let stored = |stores: Build| {
        of(&|a| {
            a.movups(xmm0, xmmword_ptr(rdi))?;
            a.movups(xmm1, xmmword_ptr(rdi + 0x10))?;
            stores(a)?;
            a.ret()
        })
    };
    assert_eq!(
        stored(&|a| {
            a.movups(xmmword_ptr(rsi), xmm0)?;
            a.movups(xmmword_ptr(rsi + 0x10), xmm1)
        }),
        [(0, 0, 0x20, 2), (1, 0, 0x20, 2)]
    );
    assert_eq!(stored(&|_| Ok(())), NONE);
    assert_eq!(
        stored(&|a| {
            a.movlps(qword_ptr(rsi), xmm0)?;
            a.movlps(qword_ptr(rsi + 8), xmm1)
        }),
        NONE
    );
    // To two places: each piece is a copy of its own, and the two are none.
    let apart = stored(&|a| {
        a.movups(xmmword_ptr(rsi), xmm0)?;
        a.movups(xmmword_ptr(rsi + 0x20), xmm1)
    });
    assert_eq!(
        apart,
        [
            (0, 0, 0x10, 1),
            (0, 0x10, 0x10, 1),
            (1, 0, 0x10, 1),
            (1, 0x20, 0x10, 1)
        ]
    );
    // Its base moved between the stores: another place.
    let moved = stored(&|a| {
        a.movups(xmmword_ptr(rsi), xmm0)?;
        a.add(rsi, 8)?;
        a.movups(xmmword_ptr(rsi + 0x10), xmm1)
    });
    assert_eq!(moved.iter().filter(|c| c.2 == 0x20).count(), 0, "{moved:?}");
}

/// A jump from elsewhere to between the pieces, a value stored wider than it was loaded or by
/// another part of its register, and a place in a thread's segment: none is a piece of the copy.
#[test]
fn a_piece_is_moved_whole_from_one_place_to_one() {
    let of_32 = |f: Build| of(f).iter().filter(|c| c.2 > 0x10).count();
    let entered = |into: bool| {
        of_32(&move |a| {
            let mut between = a.create_label();
            a.test(ecx, ecx)?;
            a.je(between)?;
            a.movups(xmm0, xmmword_ptr(rdi))?;
            if into {
                a.set_label(&mut between)?;
            }
            a.movups(xmm1, xmmword_ptr(rdi + 0x10))?;
            a.movups(xmmword_ptr(rsp - 0x40), xmm0)?;
            a.movups(xmmword_ptr(rsp - 0x30), xmm1)?;
            if !into {
                a.set_label(&mut between)?;
                a.nop()?;
            }
            a.ret()
        })
    };
    assert_eq!((entered(false), entered(true)), (1, 0));
    let last = |piece: Build| {
        of_32(&|a| {
            a.movups(xmm0, xmmword_ptr(rdi))?;
            a.movups(xmmword_ptr(rsi), xmm0)?;
            piece(a)?;
            a.ret()
        })
    };
    // To one argument from the other, each with the copy.
    let second: Build = &|a| {
        a.movsd_2(xmm1, qword_ptr(rdi + 0x10))?;
        a.movsd_2(qword_ptr(rsi + 0x10), xmm1)
    };
    assert_eq!(last(second), 2);
    let wider: Build = &|a| {
        a.movsd_2(xmm1, qword_ptr(rdi + 0x10))?;
        a.movups(xmmword_ptr(rsi + 0x10), xmm1)
    };
    assert_eq!(last(wider), 0);
    let narrower: Build = &|a| {
        a.movups(xmm1, xmmword_ptr(rdi + 0x10))?;
        a.movsd_2(qword_ptr(rsi + 0x10), xmm1)
    };
    assert_eq!(last(narrower), 0);
    let threads: Build = &|a| {
        a.movups(xmm1, xmmword_ptr(rdi + 0x10))?;
        a.movups(xmmword_ptr(rsi + 0x10).fs(), xmm1)
    };
    assert_eq!(last(threads), 0);
    let byte = |loaded: AsmRegister8| {
        last(&move |a| {
            a.mov(loaded, byte_ptr(rdi + 0x10))?;
            a.mov(byte_ptr(rsi + 0x10), al)
        })
    };
    assert_eq!((byte(al), byte(ah)), (2, 0));
}

/// Two stores by one index are at one distance only where it is scaled alike.
#[test]
fn an_index_scaled_by_another_number_is_another_place() {
    let stored = |second: AsmMemoryOperand| {
        of(&move |a| {
            a.movups(xmm0, xmmword_ptr(rdi))?;
            a.movups(xmm1, xmmword_ptr(rdi + 0x10))?;
            a.movups(xmmword_ptr(rsp + rcx * 8 - 0x100), xmm0)?;
            a.movups(second, xmm1)?;
            a.ret()
        })
        .into_iter()
        .map(|(_, offset, bytes, _)| (offset, bytes))
        .collect::<Vec<_>>()
    };
    assert_eq!(stored(xmmword_ptr(rsp + rcx * 8 - 0xf0)), [(0, 0x20)]);
    assert_eq!(
        stored(xmmword_ptr(rsp + rcx * 4 - 0xf0)),
        [(0, 0x10), (0x10, 0x10)]
    );
}

/// The wide piece alone, where the narrow one's value is another.
const NONE_BUT_32: [(u8, i64, u64, usize); 1] = [(0, 0, 0x20, 1)];

/// Pieces of `(offset, bytes)` moved through one register each.
fn pieces(list: &'static [(i32, u32)]) -> Vec<(u8, i64, u64, usize)> {
    of(&|a| {
        for (offset, bytes) in list {
            match bytes {
                4 => {
                    a.mov(eax, dword_ptr(rdi + *offset))?;
                    a.mov(dword_ptr(rsp + *offset - 0x100), eax)?;
                }
                8 => {
                    a.mov(rax, qword_ptr(rdi + *offset))?;
                    a.mov(qword_ptr(rsp + *offset - 0x100), rax)?;
                }
                _ => {
                    a.movups(xmm0, xmmword_ptr(rdi + *offset))?;
                    a.movups(xmmword_ptr(rsp + *offset - 0x100), xmm0)?;
                }
            }
        }
        a.ret()
    })
}

#[test]
fn a_copy_has_no_gap_and_is_wider_than_its_fields() {
    assert_eq!(pieces(&[(0, 16), (16, 8), (24, 4)]), [(0, 0, 28, 3)]);
    // A tail read over the piece before it hides no gap.
    assert_eq!(pieces(&[(0, 16), (12, 16)]), [(0, 0, 28, 2)]);
    // A gap, wherever it is, and one start that is not the pointer's.
    assert_eq!(pieces(&[(0, 16), (24, 8)]), NONE);
    assert_eq!(pieces(&[(0, 16), (17, 8)]), NONE);
    assert_eq!(pieces(&[(0, 16), (16, 16), (40, 8)]), NONE);
    assert_eq!(pieces(&[(8, 16), (24, 8)]), [(0, 8, 24, 2)]);
    // Fields moved one after the other are fields.
    assert_eq!(pieces(&[(0, 8), (8, 8), (16, 4)]), NONE);
    // The same piece moved twice is one.
    assert_eq!(pieces(&[(0, 16), (0, 16), (16, 8)]), [(0, 0, 24, 2)]);
}

/// A constant count, and of more than one element; the same without one says nothing.
#[test]
fn a_string_instruction_of_a_constant_count_is_a_copy() {
    let repeated = |count: Build| {
        read(
            &[(F, &|a| {
                count(a)?;
                a.rep().movsq()?;
                a.ret()
            })],
            "memcpy",
        )
        .into_iter()
        .map(|(arg, c)| (arg, c.offset, c.bytes, c.by, c.access))
        .collect::<Vec<_>>()
    };
    assert_eq!(
        repeated(&|a| a.mov(ecx, 12)),
        [
            (0, 0, 96, By::String, Direction::Write),
            (1, 0, 96, By::String, Direction::Read),
        ]
    );
    assert_eq!(repeated(&|a| a.mov(ecx, 1)), []);
    assert_eq!(repeated(&|a| a.mov(ecx, dword_ptr(rdx))), []);
    // Filled is not copied.
    assert_eq!(
        of(&|a| {
            a.mov(ecx, 12)?;
            a.rep().stosq()?;
            a.ret()
        }),
        NONE
    );
}

/// The import by its name's NID, for a constant count of bytes; its pointer is handed as before.
#[test]
fn a_call_of_memcpy_with_a_constant_size_is_a_copy() {
    let called = |size: Build, name: &str| {
        let f: Build = &|a| {
            a.lea(rdi, rdi + 8)?;
            size(a)?;
            a.cmp(dword_ptr(rsi), 0)?;
            a.jmp(IMPORT)
        };
        read(&[(F, f)], name)
            .into_iter()
            .map(|(arg, c)| (arg, c.offset, c.bytes, c.by, c.access))
            .collect::<Vec<_>>()
    };
    let constant: Build = &|a| a.mov(edx, 0x88);
    assert_eq!(
        called(constant, "memcpy"),
        [
            (0, 8, 0x88, By::Import, Direction::Write),
            (1, 0, 0x88, By::Import, Direction::Read),
        ]
    );
    assert_eq!(called(constant, "memmove").len(), 2);
    assert_eq!(called(constant, "memcmp"), []);
    assert_eq!(called(&|a| a.mov(edx, dword_ptr(rsi + 4)), "memcpy"), []);
    assert_eq!(called(&|a| a.xor(edx, edx), "memcpy"), []);
}

/// An element whose index is not known is copied from an offset and any multiple of its size; by a
/// call or a string instruction, which have one piece, that is not said.
#[test]
fn a_copy_of_an_element_has_its_steps() {
    let element = |indexed: bool, copy: Build| {
        let f: Build = &|a| {
            a.mov(eax, dword_ptr(rdx))?;
            a.shl(rax, 5)?;
            if indexed {
                a.add(rsi, rax)?;
            }
            copy(a)
        };
        let read = read(&[(F, f)], "memcpy");
        let all = read.into_iter();
        all.map(|(arg, c)| (arg, c.offset, c.bytes, c.at.len(), c.steps))
            .collect::<Vec<_>>()
    };
    let moves: Build = &|a| {
        a.movups(xmm0, xmmword_ptr(rsi))?;
        a.movups(xmm1, xmmword_ptr(rsi + 0x10))?;
        a.movups(xmmword_ptr(rsp - 0x40), xmm0)?;
        a.movups(xmmword_ptr(rsp - 0x30), xmm1)?;
        a.ret()
    };
    assert_eq!(element(false, moves), [(1, 0, 0x20, 2, vec![])]);
    assert_eq!(element(true, moves), [(1, 0, 0x20, 2, vec![32])]);
    let count = |indexed, copy| element(indexed, copy).len();
    let import: Build = &|a| {
        a.xor(edi, edi)?;
        a.cmp(byte_ptr(rsi), 0)?;
        a.mov(edx, 0x20)?;
        a.jmp(IMPORT)
    };
    assert_eq!((count(false, import), count(true, import)), (1, 0));
    let string: Build = &|a| {
        a.lea(rdi, rsp - 0x40)?;
        a.mov(ecx, 4)?;
        a.rep().movsq()?;
        a.ret()
    };
    assert_eq!((count(false, string), count(true, string)), (1, 0));
}

/// A callee's copy is the caller's, from where the caller's pointer stands, by the call; of an
/// element whose index is not known it is nobody's.
#[test]
fn a_callee_s_copy_is_counted_from_the_caller_s_argument() {
    let g: Build = &|a| {
        a.cmp(byte_ptr(rsi), 0)?;
        a.movups(xmm0, xmmword_ptr(rdi))?;
        a.mov(rax, qword_ptr(rdi + 0x10))?;
        a.movups(xmmword_ptr(rsp - 0x20), xmm0)?;
        a.mov(qword_ptr(rsp - 0x10), rax)?;
        a.ret()
    };
    let by = |before: Build| {
        read(
            &[
                (F, &|a| {
                    before(a)?;
                    a.call(G)?;
                    a.ret()
                }),
                (G, g),
            ],
            "memcpy",
        )
    };
    let [(0, copy)] = &by(&|a| a.lea(rdi, rdi + 0x30))[..] else {
        panic!("another copy")
    };
    assert_eq!((copy.offset, copy.bytes, copy.function), (0x30, 0x18, G));
    assert_eq!(copy.through, [0x1004]);
    // And only of the argument that is passed in its place.
    let second = by(&|a| {
        a.mov(rax, rdi)?;
        a.mov(rdi, rsi)?;
        a.mov(rsi, rax)
    });
    assert_eq!(second.iter().map(|c| c.0).collect::<Vec<_>>(), [1]);
    let element = by(&|a| {
        a.mov(eax, esi)?;
        a.shl(rax, 5)?;
        a.add(rdi, rax)
    });
    // Of an element the way is the call's too, and where it is is said by its steps.
    let [(0, copy)] = &element[..] else {
        panic!("another copy: {element:?}")
    };
    assert_eq!(
        (copy.offset, copy.bytes, &copy.steps[..]),
        (0, 0x18, &[32][..])
    );
    assert_eq!(copy.function, G);
    // Any byte of it is no element.
    let any = by(&|a| {
        a.mov(eax, esi)?;
        a.add(rdi, rax)
    });
    assert_eq!(any, []);
}

/// A callee that copies at an index of its own, given an element: the copy is at the steps of both,
/// and none where those are any byte. One it makes by an instruction or a call is of no element.
#[test]
fn a_callee_s_copy_of_an_element_is_at_the_steps_of_both() {
    // G, given the address `by` of its caller's index, makes `copy`.
    let given = |by: i32, copy: Build| {
        let f: Build = &move |a| {
            a.mov(eax, dword_ptr(rdx))?;
            a.imul_3(rax, rax, by)?;
            a.add(rdi, rax)?;
            a.call(G)?;
            a.ret()
        };
        let read = read(&[(F, f), (G, copy)], "memcpy");
        let of_g = read
            .into_iter()
            .filter(|(arg, c)| (*arg, c.function) == (0, G));
        of_g.map(|(_, c)| (c.bytes, c.steps)).collect::<Vec<_>>()
    };
    let indexed: Build = &|a| {
        a.mov(ecx, dword_ptr(rsi))?;
        a.movups(xmm0, xmmword_ptr(rdi + rcx * 8))?;
        a.movups(xmmword_ptr(rsp - 0x20), xmm0)?;
        a.ret()
    };
    assert_eq!(given(0, indexed), [(0x10, vec![8])]);
    assert_eq!(given(48, indexed), [(0x10, vec![8])]);
    assert_eq!(given(3, indexed), []);
    let import: Build = &|a| {
        a.mov(rsi, rdi)?;
        a.xor(edi, edi)?;
        a.cmp(byte_ptr(rsi), 0)?;
        a.mov(edx, 0x20)?;
        a.jmp(IMPORT)
    };
    let string: Build = &|a| {
        a.mov(rsi, rdi)?;
        a.lea(rdi, rsp - 0x40)?;
        a.mov(ecx, 4)?;
        a.rep().movsq()?;
        a.ret()
    };
    for copy in [import, string] {
        assert_eq!(given(0, copy), [(0x20, vec![])]);
        assert_eq!(given(48, copy), []);
    }
}

/// The pieces of an element's copy are at one index: the same registers, as they stood. The
/// controls load the second piece by another index of the same step, or by the first one after it
/// went on, or leave a gap: each is a copy of its own.
#[test]
fn the_pieces_of_an_element_s_copy_are_at_one_index() {
    let of_two = |between: Build, second: AsmMemoryOperand| {
        let f: Build = &|a| {
            a.mov(eax, dword_ptr(rdx))?;
            a.mov(ecx, dword_ptr(rdx + 4))?;
            a.shl(rax, 5)?;
            a.shl(rcx, 5)?;
            a.movups(xmm0, xmmword_ptr(rsi + rax + 8))?;
            between(a)?;
            a.movups(xmm1, second)?;
            a.movups(xmmword_ptr(rsp - 0x40), xmm0)?;
            a.movups(xmmword_ptr(rsp - 0x30), xmm1)?;
            a.ret()
        };
        let read = read(&[(F, f)], "memcpy");
        let all = read.into_iter().map(|(_, c)| (c.offset, c.bytes, c.steps));
        all.collect::<Vec<_>>()
    };
    let same = xmmword_ptr(rsi + rax + 0x18);
    let two = |second| vec![(8, 0x10, vec![32]), (second, 0x10, vec![32])];
    assert_eq!(of_two(&|_| Ok(()), same), [(8, 0x20, vec![32])]);
    assert_eq!(
        of_two(&|_| Ok(()), xmmword_ptr(rsi + rcx + 0x18)),
        two(0x18)
    );
    assert_eq!(of_two(&|a| a.add(rax, 32), same).len(), 2);
    let gap = xmmword_ptr(rsi + rax + 0x20);
    assert_eq!(of_two(&|_| Ok(()), gap), two(0x20));
}

/// Copied to an element, the stores are its pieces.
#[test]
fn a_copy_to_an_element_has_its_steps() {
    let f: Build = &|a| {
        a.mov(eax, dword_ptr(rdx))?;
        a.shl(rax, 5)?;
        a.movups(xmm0, xmmword_ptr(rsp - 0x40))?;
        a.movups(xmm1, xmmword_ptr(rsp - 0x30))?;
        a.movups(xmmword_ptr(rdi + rax), xmm0)?;
        a.movups(xmmword_ptr(rdi + rax + 0x10), xmm1)?;
        a.ret()
    };
    let [(0, copy)] = &read(&[(F, f)], "memcpy")[..] else {
        panic!("another copy")
    };
    assert_eq!(
        (copy.access, copy.offset, copy.bytes, &copy.steps[..]),
        (Direction::Write, 0, 0x20, &[32][..])
    );
}
