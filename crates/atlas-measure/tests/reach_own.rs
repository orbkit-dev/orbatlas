// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What the `reach` kind's reading finds a library reading of its own copy of an argument
//! (atl-107.99), over functions assembled here: a structure copied to the frame, to an object a call
//! returned or to the image's data, and a field read there. For each way the bytes read could be
//! others than the argument's, that nothing is found, beside the control it differs from in one
//! thing. Every value is invented.

use std::collections::BTreeMap;

use atlas_format::reach::{By, OwnCopy};
use atlas_measure::reach::file::{add_own_copies, arguments};
use atlas_measure::reach::{ceiling, Ceilings, Code, GivenOut, Reader};
use iced_x86::code_asm::*;
use iced_x86::{Code as Op, IcedError, Instruction, MemoryOperand, Register};
use serde_json::json;

const F: u64 = 0x1000;
const G: u64 = 0x4000;
const H: u64 = 0x5000;
/// An import that takes any arguments.
const TAKE: u64 = 0x9000;
/// An import whose callers show that it takes one register.
const ONE: u64 = 0x9010;
const MEMCPY: u64 = 0x9020;
const STRNCPY: u64 = 0x9030;
const STRNLEN: u64 = 0x9040;
const WCSNCPY: u64 = 0x9050;
const WCSNCAT: u64 = 0x9060;
const MEMSET: u64 = 0x9070;
/// Variables of the image.
const V: u64 = 0x2_0000;
const W: u64 = 0x3_0000;
/// 16 bytes that nothing writes.
const CONSTANT: u64 = 0x4_0000;
/// Where the loader puts the address of an imported variable: the frames' guard, and another.
const GUARD: u64 = 0x5_0000;
const OTHER: u64 = 0x5_0008;

type Build<'a> = &'a dyn Fn(&mut CodeAssembler) -> Result<(), IcedError>;

/// The reads the function at [`F`] makes of its own copies, with the argument each is of, where it is
/// the one export.
fn found(functions: &[(u64, Build)]) -> Vec<(u8, OwnCopy)> {
    exported(functions, &[F])
}

/// [`found`], the image exporting `exports`.
fn exported(functions: &[(u64, Build)], exports: &[u64]) -> Vec<(u8, OwnCopy)> {
    let assembled = |(at, build): &(u64, Build)| {
        let mut a = CodeAssembler::new(64).expect("an assembler");
        build(&mut a).expect("assembles");
        (*at, a.assemble(*at).expect("encodes"))
    };
    let functions: Vec<(u64, Vec<u8>)> = functions.iter().map(assembled).collect();
    let import = |name: &str| (atlas_shared::nid(name), Some("libSceOther".to_string()));
    let (method, assumes) = (ceiling::METHOD, ceiling::ASSUMES);
    let one = atlas_shared::nid("sceOtherTakeOne");
    let mut ceilings = Ceilings::default();
    let doc = json!({
        "image": {"firmware": "11.00"},
        "methods": {method: "how", assumes: "that"},
        "functions": {one: {
            "variadic": {"value": false},
            "arity": {"ceiling": {"value": 1, "method": method, "assumes": assumes,
                                  "callers": ["libSceCaller.sprx:fn_10:0x20"]}},
        }},
    });
    ceilings.add("libSceOther", &doc, "11.00");
    let plt = BTreeMap::from([
        (TAKE, import("sceOtherTake")),
        (ONE, import("sceOtherTakeOne")),
        (MEMCPY, import("memcpy")),
        (STRNCPY, import("strncpy")),
        (STRNLEN, import("strnlen")),
        (WCSNCPY, import("wcsncpy")),
        (WCSNCAT, import("wcsncat")),
        (MEMSET, import("memset")),
    ]);
    let got = BTreeMap::from([
        (GUARD, import("__stack_chk_guard")),
        (OTHER, import("sceOtherVariable")),
    ]);
    let code = Code::given(functions, plt, got)
        .held_to(ceilings)
        .with_constant(CONSTANT, vec![1; 16]);
    let mut reader = Reader::new(&code);
    let mut read = arguments(&reader.read(F));
    let given_out = reader.given_out(exports.iter().copied());
    add_own_copies(&mut read, &reader.own_reads(F, &given_out));
    read.into_iter()
        .flat_map(|a| a.own_copy.into_iter().map(move |o| (a.arg, o)))
        .collect()
}

/// A read, short: the argument, the offset in it, the width.
type Short = (u8, i64, u64);
const NONE: [Short; 0] = [];

fn short(functions: &[(u64, Build)]) -> Vec<Short> {
    shortened(found(functions))
}

fn shortened(found: Vec<(u8, OwnCopy)>) -> Vec<Short> {
    let of = |(arg, o): (u8, OwnCopy)| (arg, o.offset, o.width);
    let mut out: Vec<Short> = found.into_iter().map(of).collect();
    out.dedup();
    out
}

/// Copies the 32 bytes `from` points to, to `to`.
fn copies(
    a: &mut CodeAssembler,
    to: AsmRegister64,
    at: i32,
    from: AsmRegister64,
) -> Result<(), IcedError> {
    a.movups(xmm0, xmmword_ptr(from))?;
    a.movups(xmmword_ptr(to + at), xmm0)?;
    a.movups(xmm0, xmmword_ptr(from + 0x10))?;
    a.movups(xmmword_ptr(to + at + 0x10), xmm0)
}

/// `op` of a register and the image's variable at `at`.
fn variable(a: &mut CodeAssembler, op: Op, r: Register, at: u64) -> Result<(), IcedError> {
    let place = MemoryOperand::with_base_displ(Register::RIP, at as i64);
    let stores = [Op::Mov_rm64_r64, Op::Mov_rm32_r32, Op::Movups_xmmm128_xmm];
    a.add_instruction(if stores.contains(&op) {
        Instruction::with2(op, place, r)?
    } else {
        Instruction::with2(op, r, place)?
    })
}

/// A function that copies its first argument to its frame, does `between`, and reads two fields of
/// the copy.
fn framed(a: &mut CodeAssembler, between: Build) -> Result<(), IcedError> {
    a.sub(rsp, 0x68)?;
    copies(a, rsp, 0x20, rdi)?;
    between(a)?;
    a.mov(rax, qword_ptr(rsp + 0x28))?;
    a.mov(ecx, dword_ptr(rsp + 0x34))?;
    a.add(rsp, 0x68)?;
    a.ret()
}

fn frame(between: Build) -> Vec<Short> {
    short(&[(F, &|a| framed(a, between))])
}

/// Both fields: at 8 and 0x14.
const BOTH: [Short; 2] = [(0, 8, 8), (0, 0x14, 4)];

/// A function that has [`TAKE`] return an object, whose address is out from then on, copies its
/// argument there from +0x20 on, does `between` and reads the same two fields of the copy. The
/// object is in rbx, its copy's start in r12.
fn held(a: &mut CodeAssembler, between: Build) -> Result<(), IcedError> {
    held_after(a, &|a| a.nop(), between)
}

/// [`held`], which does `before` just before it copies.
fn held_after(a: &mut CodeAssembler, before: Build, between: Build) -> Result<(), IcedError> {
    a.push(rbx)?;
    a.push(r12)?;
    a.push(r14)?;
    a.sub(rsp, 0x40)?;
    a.mov(r14, rdi)?;
    a.call(TAKE)?;
    a.mov(rbx, rax)?;
    a.mov(rdi, rbx)?;
    a.call(ONE)?;
    a.lea(r12, rbx + 0x20)?;
    before(a)?;
    copies(a, rbx, 0x20, r14)?;
    between(a)?;
    a.mov(rax, qword_ptr(rbx + 0x28))?;
    a.mov(ecx, dword_ptr(rbx + 0x34))?;
    a.add(rsp, 0x40)?;
    a.pop(r14)?;
    a.pop(r12)?;
    a.pop(rbx)?;
    a.ret()
}

fn object(between: Build, others: &[(u64, Build)]) -> Vec<Short> {
    let f: Build = &|a| held(a, between);
    short(&[&[(F, f)], others].concat())
}

/// The case the rule was made for, and what is said of it.
#[test]
fn a_field_read_from_the_copy_is_the_argument_s() {
    assert_eq!(frame(&|a| a.nop()), BOTH);
    assert_eq!(object(&|a| a.nop(), &[]), BOTH);
    let all = found(&[(F, &|a| framed(a, &|a| a.nop()))]);
    // The loads are 3 and 4 bytes long, the stores 5, `sub` before them 4 and `nop` after them 1.
    let first = &all[0].1;
    assert_eq!((first.at, first.function), (F + 0x16, F));
    assert_eq!(first.copied, [F + 4, F + 7]);
    assert_eq!(all[1].1.copied, [F + 0xc, F + 0x10]);
    assert!(first.through.is_empty());

    // Read by a function that is given the copy's address, and which stores nothing in it.
    let called = found(&[
        (F, &|a| {
            framed(a, &|a| {
                a.lea(rdi, rsp + 0x20)?;
                a.call(G)
            })
        }),
        (G, &|a| {
            a.movzx(eax, byte_ptr(rdi + 0x11))?;
            a.ret()
        }),
    ]);
    let [_, (0, inside), _] = &called[..] else {
        panic!("three reads: {called:?}")
    };
    assert_eq!((inside.offset, inside.width), (0x11, 1));
    assert_eq!((inside.function, inside.at), (G, G));
    assert_eq!(inside.through, [F + 0x1a]);

    // By memcpy of a constant count, and by a string instruction; none of an unknown count.
    let by = |copy: Build| {
        short(&[(F, &|a| {
            a.sub(rsp, 0x68)?;
            a.mov(rsi, rdi)?;
            a.lea(rdi, rsp + 0x20)?;
            copy(a)?;
            a.mov(ecx, dword_ptr(rsp + 0x34))?;
            a.add(rsp, 0x68)?;
            a.ret()
        })])
    };
    let one = [(0, 0x14, 4)];
    let import = |count: Build| {
        by(&|a| {
            count(a)?;
            a.call(MEMCPY)
        })
    };
    assert_eq!(import(&|a| a.mov(edx, 0x20)), one);
    assert_eq!(import(&|a| a.mov(edx, 0x18)), one);
    assert_eq!(import(&|a| a.mov(edx, 0x17)), NONE);
    assert_eq!(import(&|a| a.mov(rdx, rcx)), NONE);
    let string = |count: Build| {
        by(&|a| {
            count(a)?;
            a.rep().movsq()
        })
    };
    assert_eq!(string(&|a| a.mov(ecx, 4)), one);
    assert_eq!(string(&|a| a.mov(ecx, 2)), NONE);
    assert_eq!(string(&|a| a.mov(rcx, rdx)), NONE);
}

/// Bytes written since are the library's; those beside them are still the argument's.
#[test]
fn a_byte_written_since_is_lost_and_no_other() {
    let first = [(0, 8, 8)];
    let second = [(0, 0x14, 4)];
    assert_eq!(frame(&|a| a.mov(byte_ptr(rsp + 0x34), 0)), first);
    assert_eq!(frame(&|a| a.mov(byte_ptr(rsp + 0x37), 0)), first);
    assert_eq!(frame(&|a| a.mov(byte_ptr(rsp + 0x38), 0)), BOTH);
    assert_eq!(frame(&|a| a.mov(byte_ptr(rsp + 0x33), 0)), BOTH);
    assert_eq!(frame(&|a| a.and(byte_ptr(rsp + 0x28), 1)), second);
    assert_eq!(frame(&|a| a.movups(xmmword_ptr(rsp + 0x24), xmm1)), second);
    assert_eq!(frame(&|a| a.mov(qword_ptr(rsp + 0x28), rsi)), second);

    // Copied on with that byte changed: the others are the argument's in the second copy too.
    let twice = |change: Build| {
        short(&[(F, &|a| {
            a.sub(rsp, 0x68)?;
            copies(a, rsp, 0x20, rdi)?;
            change(a)?;
            copies(a, rsp, 0x40, rsp)?;
            a.movups(xmm1, xmmword_ptr(rsp + 0x20))?;
            a.movups(xmmword_ptr(rsp), xmm1)?;
            a.mov(eax, dword_ptr(rsp + 8))?;
            a.mov(ecx, dword_ptr(rsp + 0xc))?;
            a.add(rsp, 0x68)?;
            a.ret()
        })])
    };
    assert_eq!(twice(&|a| a.nop()), [(0, 8, 4), (0, 12, 4)]);
    assert_eq!(twice(&|a| a.mov(byte_ptr(rsp + 0x28), 0)), [(0, 12, 4)]);
}

/// The bytes are of the argument they were copied from, and of the place there.
#[test]
fn a_copy_is_of_its_own_argument_and_its_own_part() {
    let from = |copy: Build| {
        short(&[(F, &|a| {
            a.sub(rsp, 0x68)?;
            copies(a, rsp, 0x40, rdi)?;
            copy(a)?;
            a.mov(ecx, dword_ptr(rsp + 0x34))?;
            a.add(rsp, 0x68)?;
            a.ret()
        })])
    };
    assert_eq!(from(&|a| copies(a, rsp, 0x20, rdi)), [(0, 0x14, 4)]);
    assert_eq!(from(&|a| copies(a, rsp, 0x20, rsi)), [(1, 0x14, 4)]);
    // Another part, and one without the field.
    assert_eq!(
        from(&|a| {
            a.lea(rax, rdi + 0x40)?;
            copies(a, rsp, 0x20, rax)
        }),
        [(0, 0x54, 4)]
    );
    assert_eq!(
        from(&|a| {
            a.movups(xmm0, xmmword_ptr(rdi))?;
            a.movups(xmmword_ptr(rsp + 0x20), xmm0)
        }),
        NONE
    );
    // The field half copied, and its halves of two places.
    assert_eq!(
        from(&|a| {
            a.mov(eax, dword_ptr(rdi + 0x12))?;
            a.mov(dword_ptr(rsp + 0x32), eax)
        }),
        NONE
    );
    let halves = |second: i32| {
        from(&|a| {
            a.movzx(eax, word_ptr(rdi + 0x14))?;
            a.mov(word_ptr(rsp + 0x34), ax)?;
            a.movzx(eax, word_ptr(rdi + second))?;
            a.mov(word_ptr(rsp + 0x36), ax)
        })
    };
    assert_eq!(halves(0x16), [(0, 0x14, 4)]);
    assert_eq!(halves(0x18), NONE);
    // Extended: the bytes above the two loaded are none of the argument's.
    assert_eq!(
        from(&|a| {
            a.movzx(eax, word_ptr(rdi + 0x14))?;
            a.mov(dword_ptr(rsp + 0x34), eax)
        }),
        NONE
    );
    // What the argument points at is another object.
    assert_eq!(
        from(&|a| {
            a.mov(rax, qword_ptr(rdi))?;
            copies(a, rsp, 0x20, rax)
        }),
        NONE
    );
    // A value changed on the way.
    let changed = |change: Build| {
        from(&|a| {
            a.mov(eax, dword_ptr(rdi + 0x14))?;
            change(a)?;
            a.mov(dword_ptr(rsp + 0x34), eax)
        })
    };
    assert_eq!(changed(&|a| a.nop()), [(0, 0x14, 4)]);
    assert_eq!(changed(&|a| a.add(eax, 1)), NONE);
    assert_eq!(changed(&|a| a.mov(al, 1)), NONE);
}

/// An object of the same kind that this copy did not fill, or that it filled on one way of two.
#[test]
fn an_object_not_filled_on_every_way_shows_nothing() {
    let other = |from: i32| {
        short(&[(F, &|a| {
            a.sub(rsp, 0x68)?;
            copies(a, rsp, 0x20, rdi)?;
            a.mov(ecx, dword_ptr(rsp + from + 0x14))?;
            a.add(rsp, 0x68)?;
            a.ret()
        })])
    };
    assert_eq!(other(0x20), [(0, 0x14, 4)]);
    assert_eq!(other(0x40), NONE);

    let ways = |not: Build| {
        short(&[(F, &|a| {
            let (mut over, mut end) = (a.create_label(), a.create_label());
            a.sub(rsp, 0x68)?;
            a.test(edx, edx)?;
            a.je(over)?;
            copies(a, rsp, 0x20, rdi)?;
            a.jmp(end)?;
            a.set_label(&mut over)?;
            not(a)?;
            a.set_label(&mut end)?;
            a.mov(ecx, dword_ptr(rsp + 0x34))?;
            a.add(rsp, 0x68)?;
            a.ret()
        })])
    };
    let one = [(0, 0x14, 4)];
    assert_eq!(ways(&|a| copies(a, rsp, 0x20, rdi)), one);
    assert_eq!(
        ways(&|a| {
            a.mov(eax, dword_ptr(rdi + 0x14))?;
            a.mov(dword_ptr(rsp + 0x34), eax)
        }),
        one
    );
    // Written by something else, of another argument, and of another place.
    assert_eq!(ways(&|a| a.mov(dword_ptr(rsp + 0x34), 0)), NONE);
    assert_eq!(ways(&|a| copies(a, rsp, 0x20, rsi)), NONE);
    assert_eq!(ways(&|a| copies(a, rsp, 0x24, rdi)), NONE);

    // The address: the argument on one way and its copy on the other are the same bytes; the copy
    // and another object are not.
    let either = |other: Build| {
        short(&[(F, &|a| {
            a.sub(rsp, 0x68)?;
            copies(a, rsp, 0x20, rdi)?;
            other(a)?;
            a.lea(rax, rsp + 0x20)?;
            a.test(edx, edx)?;
            a.cmove(rax, rcx)?;
            a.mov(ecx, dword_ptr(rax + 0x14))?;
            a.add(rsp, 0x68)?;
            a.ret()
        })])
    };
    assert_eq!(either(&|a| a.mov(rcx, rdi)), one);
    assert_eq!(either(&|a| a.lea(rcx, rdi + 4)), NONE);
    assert_eq!(either(&|a| a.mov(rcx, rsi)), NONE);
    assert_eq!(either(&|a| a.lea(rcx, rsp + 0x40)), NONE);
    assert_eq!(either(&|a| a.nop()), NONE);
}

/// Assumed: a function does not read bytes of its own frame that it never wrote on that way. So a
/// copy made on one way of two is read on the other by none. It ends where anything on the other way
/// may have written the bytes, or has the frame's address; and it is said of no other object.
#[test]
fn bytes_of_its_frame_never_written_are_not_read() {
    let one = [(0, 0x14, 4)];
    let start: Build = &|a| {
        a.push(rbx)?;
        a.sub(rsp, 0x60)?;
        a.mov(rbx, rdi)
    };
    let ways = |before: Build, not: Build, others: &[(u64, Build)]| {
        let f: Build = &|a| {
            let (mut over, mut end) = (a.create_label(), a.create_label());
            start(a)?;
            before(a)?;
            a.test(ebx, ebx)?;
            a.je(over)?;
            copies(a, rsp, 0x20, rbx)?;
            a.jmp(end)?;
            a.set_label(&mut over)?;
            not(a)?;
            a.set_label(&mut end)?;
            a.mov(ecx, dword_ptr(rsp + 0x34))?;
            a.add(rsp, 0x60)?;
            a.pop(rbx)?;
            a.ret()
        };
        short(&[&[(F, f)], others].concat())
    };
    let nothing: Build = &|a| a.nop();
    assert_eq!(ways(nothing, nothing, &[]), one);
    // Something on that way writes there, or beside.
    let writes = |at: i32| ways(nothing, &move |a| a.mov(byte_ptr(rsp + at), 0), &[]);
    assert_eq!(
        (writes(0x33), writes(0x34), writes(0x37), writes(0x38)),
        (one.to_vec(), vec![], vec![], one.to_vec())
    );
    assert_eq!(
        ways(nothing, &|a| a.mov(byte_ptr(rsp + rax * 1), 0), &[]),
        NONE
    );
    // Before the ways part is on both.
    assert_eq!(
        ways(&|a| a.mov(byte_ptr(rsp + 0x34), 0), nothing, &[]),
        NONE
    );
    // A callee that is read and given the address may be one that writes there.
    let given = |at: i32| {
        ways(
            nothing,
            &move |a| {
                a.lea(rdi, rsp + at)?;
                a.call(G)
            },
            &[(G, &|a| {
                a.mov(byte_ptr(rdi), 0)?;
                a.ret()
            })],
        )
    };
    assert_eq!((given(0x34), given(0x38)), (vec![], one.to_vec()));
    // The address has gone out: to a call, on that way or before it, or to a variable.
    let call = |at: i32| {
        move |a: &mut CodeAssembler| {
            a.xor(edi, edi)?;
            if at > 0 {
                a.lea(rdi, rsp + at)?;
            }
            a.call(ONE)
        }
    };
    assert_eq!(ways(nothing, &call(0), &[]), one);
    assert_eq!(ways(nothing, &call(0x40), &[]), NONE);
    assert_eq!(ways(&call(0), nothing, &[]), one);
    assert_eq!(ways(&call(0x40), nothing, &[]), NONE);
    let stored: Build = &|a| {
        a.lea(rax, rsp + 0x40)?;
        variable(a, Op::Mov_rm64_r64, Register::RAX, V)
    };
    assert_eq!(ways(nothing, stored, &[]), NONE);

    // Another object's bytes are somebody's: of one a call returned, and of the image's data.
    let other = |both: bool| {
        short(&[(F, &|a| {
            let (mut over, mut end) = (a.create_label(), a.create_label());
            start(a)?;
            a.xor(edi, edi)?;
            a.call(ONE)?;
            a.test(ebx, ebx)?;
            a.je(over)?;
            copies(a, rax, 0, rbx)?;
            a.jmp(end)?;
            a.set_label(&mut over)?;
            if both {
                copies(a, rax, 0, rbx)?;
            }
            a.nop()?;
            a.set_label(&mut end)?;
            a.mov(ecx, dword_ptr(rax + 0x14))?;
            a.add(rsp, 0x60)?;
            a.pop(rbx)?;
            a.ret()
        })])
    };
    assert_eq!((other(true), other(false)), (one.to_vec(), vec![]));
    let image = |both: bool| {
        short(&[(F, &|a| {
            let mut over = a.create_label();
            a.movups(xmm0, xmmword_ptr(rdi + 0x10))?;
            if both {
                variable(a, Op::Movups_xmmm128_xmm, Register::XMM0, V)?;
            }
            a.test(edx, edx)?;
            a.je(over)?;
            variable(a, Op::Movups_xmmm128_xmm, Register::XMM0, V)?;
            a.set_label(&mut over)?;
            variable(a, Op::Mov_r32_rm32, Register::ECX, V + 4)?;
            a.ret()
        })])
    };
    assert_eq!((image(true), image(false)), (one.to_vec(), vec![]));
    // A caller's frame, that a callee fills on one way: the callee's code says nothing of what the
    // caller wrote there. And an argument on the stack is the caller's.
    let filled = |always: bool| {
        short(&[
            (F, &|a| {
                a.sub(rsp, 0x48)?;
                a.mov(rsi, rdi)?;
                a.mov(rdi, rsp)?;
                a.call(G)?;
                a.mov(ecx, dword_ptr(rsp + 0x14))?;
                a.add(rsp, 0x48)?;
                a.ret()
            }),
            (G, &|a| {
                let mut over = a.create_label();
                if !always {
                    a.test(edx, edx)?;
                    a.je(over)?;
                }
                copies(a, rdi, 0, rsi)?;
                a.set_label(&mut over)?;
                a.ret()
            }),
        ])
    };
    assert_eq!((filled(true), filled(false)), (one.to_vec(), vec![]));
    let above = |at: i32| {
        short(&[(F, &|a| {
            let mut over = a.create_label();
            a.test(edx, edx)?;
            a.je(over)?;
            a.movups(xmm0, xmmword_ptr(rdi + 0x10))?;
            a.movups(xmmword_ptr(rsp + at), xmm0)?;
            a.set_label(&mut over)?;
            a.mov(ecx, dword_ptr(rsp + at + 4))?;
            a.ret()
        })])
    };
    assert_eq!((above(-0x18), above(8)), (one.to_vec(), vec![]));
    // The aligned frame is the same one under another name.
    let aligned = |write: bool| {
        short(&[(F, &|a| {
            let mut over = a.create_label();
            a.push(rbp)?;
            a.mov(rbp, rsp)?;
            a.sub(rsp, 0x80)?;
            a.and(rsp, -32)?;
            if write {
                a.movups(xmmword_ptr(rsp + 0x60), xmm1)?;
            }
            a.test(edx, edx)?;
            a.je(over)?;
            a.movups(xmm0, xmmword_ptr(rdi + 0x10))?;
            a.movups(xmmword_ptr(rbp - 0x20), xmm0)?;
            a.set_label(&mut over)?;
            a.mov(ecx, dword_ptr(rbp - 0x1c))?;
            a.mov(rsp, rbp)?;
            a.pop(rbp)?;
            a.ret()
        })])
    };
    assert_eq!((aligned(false), aligned(true)), (one.to_vec(), vec![]));
}

/// The first assumption of a call, and its edge: a call of code not read does not write a copy it is given no
/// address of, though the address is in a variable of the image; one it is given the address of, or
/// one before it or inside it, it may. An address behind the copy's last byte is no such address.
#[test]
fn a_call_ends_the_copy_it_is_given_the_address_of() {
    let out = |a: &mut CodeAssembler| variable(a, Op::Mov_rm64_r64, Register::RBX, V);
    let passed = |given: Build| {
        object(
            &|a| {
                out(a)?;
                given(a)?;
                a.call(ONE)
            },
            &[],
        )
    };
    assert_eq!(passed(&|a| a.xor(edi, edi)), BOTH);
    assert_eq!(passed(&|a| a.mov(rdi, rbx)), NONE);
    assert_eq!(passed(&|a| a.mov(rdi, r12)), NONE);
    assert_eq!(passed(&|a| a.lea(rdi, rbx + 0x3f)), NONE);
    assert_eq!(passed(&|a| a.lea(rdi, rbx + 0x40)), BOTH);
    // At an index nobody knows.
    assert_eq!(passed(&|a| a.lea(rdi, rbx + r14 * 1)), NONE);
    // An address found in memory may be the copy's; half of one is none.
    let load = |a: &mut CodeAssembler| variable(a, Op::Mov_r64_rm64, Register::RDI, W);
    assert_eq!(passed(&load), NONE);
    let half = |a: &mut CodeAssembler| variable(a, Op::Mov_r32_rm32, Register::EDI, W);
    assert_eq!(passed(&half), BOTH);
    // So may what another call returned.
    assert_eq!(
        passed(&|a| {
            a.xor(edi, edi)?;
            a.call(ONE)?;
            a.mov(rdi, rax)
        }),
        NONE
    );
    // In an object whose address it is given.
    let within = |of: i32| {
        passed(&|a| {
            a.mov(qword_ptr(rsp + 0x10), rbx)?;
            a.lea(rdi, rsp + of)
        })
    };
    assert_eq!(within(0x10), NONE);
    assert_eq!(within(0x8), NONE);
    assert_eq!(within(0x18), BOTH);

    // Put there by a vector register, as compilers build two words at once; and one of a constant.
    let by_vector = |address: bool| {
        passed(&|a| {
            if address {
                a.movq(xmm1, rbx)?;
                a.punpcklqdq(xmm1, xmm1)?;
            } else {
                a.xorps(xmm1, xmm1)?;
            }
            a.movups(xmmword_ptr(rsp + 0x10), xmm1)?;
            a.lea(rdi, rsp + 0x10)
        })
    };
    assert_eq!((by_vector(false), by_vector(true)), (BOTH.to_vec(), vec![]));
    // Or by a register that is not followed.
    let by_mmx = passed(&|a| {
        a.movq(mm0, rbx)?;
        a.movq(mmword_ptr(rsp + 0x10), mm0)?;
        a.lea(rdi, rsp + 0x10)
    });
    assert_eq!(by_mmx, NONE);
    // Two words of a variable at once, which may be addresses.
    let two = |at: u64| {
        passed(&move |a| {
            variable(a, Op::Movups_xmm_xmmm128, Register::XMM1, at)?;
            a.movups(xmmword_ptr(rsp + 0x10), xmm1)?;
            a.lea(rdi, rsp + 0x10)
        })
    };
    assert_eq!((two(CONSTANT), two(W)), (BOTH.to_vec(), vec![]));
    // An address found in memory, in an object it is given.
    let found_within = |half: bool| {
        passed(&|a| {
            if half {
                variable(a, Op::Mov_r32_rm32, Register::EAX, W)?;
            } else {
                variable(a, Op::Mov_r64_rm64, Register::RAX, W)?;
            }
            a.mov(qword_ptr(rsp + 0x10), rax)?;
            a.lea(rdi, rsp + 0x10)
        })
    };
    assert_eq!(
        (found_within(true), found_within(false)),
        (BOTH.to_vec(), vec![])
    );
    // A variable that may hold the address, and constant data, which does not.
    let global = |at: u64| passed(&move |a| variable(a, Op::Lea_r64_m, Register::RDI, at));
    assert_eq!((global(CONSTANT), global(V)), (BOTH.to_vec(), vec![]));
    // An unknown number of bytes on, it is of the same data: the end of a constant string.
    let within = |at: u64| {
        passed(&move |a| {
            variable(a, Op::Lea_r64_m, Register::RDI, at)?;
            a.movzx(eax, byte_ptr(rdi))?;
            a.add(rdi, rax)
        })
    };
    assert_eq!((within(CONSTANT), within(V)), (BOTH.to_vec(), vec![]));

    // The number a frame ends with is nobody's address; what another import's variable holds may be
    // one. The import's own address is not.
    let imported = |slot: u64, holds: bool| {
        passed(&move |a| {
            variable(a, Op::Mov_r64_rm64, Register::RDI, slot)?;
            if holds {
                a.mov(rdi, qword_ptr(rdi))?;
            }
            Ok(())
        })
    };
    assert_eq!(
        (imported(GUARD, true), imported(OTHER, true)),
        (BOTH.to_vec(), vec![])
    );
    assert_eq!(imported(OTHER, false), BOTH);

    // The same of a copy in the frame, whose address is given first and left in a variable.
    let kept = |given: Build| {
        frame(&|a| {
            a.lea(rax, rsp + 0x20)?;
            given(a)?;
            a.call(ONE)
        })
    };
    assert_eq!(kept(&|a| a.xor(edi, edi)), BOTH);
    assert_eq!(kept(&|a| a.mov(rdi, rax)), NONE);
    assert_eq!(kept(&|a| a.mov(rdi, rsp)), NONE);
    assert_eq!(kept(&|a| a.lea(rdi, rsp + 0x40)), BOTH);
}

/// Assumed: a pointer the export's caller passes, or puts in what it passes, is of no object the
/// library holds, so a call given one leaves the copy. It is not used of an object whose address the
/// library is seen to hand out, of no pointer found further on, and of no store.
#[test]
fn a_pointer_of_the_caller_s_is_of_no_object_the_library_holds() {
    let passed = |before: Build, given: Build| {
        let f: Build = &|a| {
            held_after(a, before, &|a| {
                given(a)?;
                a.call(ONE)
            })
        };
        let mut all = short(&[(F, f)]);
        // What `copied` reads itself.
        all.retain(|read| *read != (0, 0x18, 8));
        all
    };
    let nothing: Build = &|a| a.nop();
    let argument: Build = &|a| a.mov(rdi, r14);
    let within: Build = &|a| a.mov(rdi, qword_ptr(r14));
    let copied: Build = &|a| a.mov(rdi, qword_ptr(r12 + 0x18));
    for given in [argument, within, copied] {
        assert_eq!(passed(nothing, given), BOTH);
        // The library puts the object's address where its caller reads it.
        assert_eq!(passed(&|a| a.mov(qword_ptr(r14 + 0x40), rbx), given), NONE);
        assert_eq!(
            passed(
                &|a| {
                    a.mov(rax, qword_ptr(r14 + 0x48))?;
                    a.mov(qword_ptr(rax), r12)
                },
                given
            ),
            NONE
        );
        // An address behind the copy, and half of one, are none of the copy.
        assert_eq!(
            passed(
                &|a| {
                    a.lea(rax, rbx + 0x40)?;
                    a.mov(qword_ptr(r14 + 0x40), rax)
                },
                given
            ),
            BOTH
        );
        assert_eq!(passed(&|a| a.mov(dword_ptr(r14 + 0x40), 1), given), BOTH);
    }
    // So does a copy of the caller's structure, for the caller's pointers in it: given by its address,
    // and passed whole on the stack.
    let hands_out: Build = &|a| a.mov(qword_ptr(r14 + 0x80), rbx);
    let of_the_caller = |before: Build, whole: bool| {
        let f: Build = &|a| {
            held_after(a, before, &|a| {
                let at = if whole { 0 } else { 0x10 };
                a.movups(xmm1, xmmword_ptr(r14 + 0x60))?;
                a.movups(xmmword_ptr(rsp + at), xmm1)?;
                for r in [edi, esi, edx, ecx, r8d, r9d] {
                    a.xor(r, r)?;
                }
                if whole {
                    a.call(TAKE)
                } else {
                    a.lea(rdi, rsp + at)?;
                    a.call(ONE)
                }
            })
        };
        short(&[(F, f)])
    };
    for whole in [false, true] {
        assert_eq!(of_the_caller(nothing, whole), BOTH);
        assert_eq!(of_the_caller(hands_out, whole), NONE);
    }
    // What the caller's pointer points at is not what it passes.
    assert_eq!(
        passed(nothing, &|a| {
            a.mov(rax, qword_ptr(r14))?;
            a.mov(rdi, qword_ptr(rax))
        }),
        NONE
    );
    // A store through one ends the copy as before.
    let store = |a: &mut CodeAssembler| {
        a.mov(rax, qword_ptr(r14))?;
        a.mov(byte_ptr(rax), 0)
    };
    assert_eq!(passed(&store, argument), BOTH);
    assert_eq!(object(&store, &[]), NONE);

    // The export returns the object: at the next call its caller has it.
    let returned = |object: bool| {
        short(&[(F, &|a| {
            a.push(rbx)?;
            a.push(r14)?;
            a.sub(rsp, 8)?;
            a.mov(r14, rdi)?;
            a.xor(edi, edi)?;
            a.call(TAKE)?;
            a.mov(rbx, rax)?;
            copies(a, rbx, 0, r14)?;
            a.mov(rdi, r14)?;
            a.call(ONE)?;
            a.mov(ecx, dword_ptr(rbx + 0x14))?;
            a.xor(eax, eax)?;
            if object {
                a.mov(rax, rbx)?;
            }
            a.add(rsp, 8)?;
            a.pop(r14)?;
            a.pop(rbx)?;
            a.ret()
        })])
    };
    assert_eq!(
        (returned(false), returned(true)),
        (vec![(0, 0x14, 4)], vec![])
    );

    // Of the image's data another export may hand it out.
    let f: Build = &|a| {
        a.push(rbx)?;
        a.mov(rbx, rdi)?;
        a.movups(xmm0, xmmword_ptr(rdi + 0x10))?;
        variable(a, Op::Movups_xmmm128_xmm, Register::XMM0, V + 0x10)?;
        a.call(ONE)?;
        variable(a, Op::Mov_r32_rm32, Register::ECX, V + 0x14)?;
        a.pop(rbx)?;
        a.ret()
    };
    let beside = |at: u64, stores: bool, exports: &[u64]| {
        let g: Build = &move |a| {
            variable(a, Op::Lea_r64_m, Register::RAX, at)?;
            if stores {
                a.mov(qword_ptr(rdi), rax)?;
                a.xor(eax, eax)?;
            }
            a.ret()
        };
        shortened(exported(&[(F, f), (G, g)], exports))
    };
    let one = [(0, 0x14, 4)];
    for stores in [false, true] {
        assert_eq!(beside(V, stores, &[F, G]), NONE);
        // Behind the copy, where an address of it may be; and a function that is no export.
        assert_eq!(beside(V + 0x20, stores, &[F, G]), NONE);
        assert_eq!(beside(V, stores, &[F]), one);
    }

    // What is in a variable it hands out is not known, whether the library put an address there that it
    // loaded, the object's own, or none.
    let keeps = |address: Build, given: Build, exports: &[u64]| {
        let f: Build = &|a| {
            held(a, &|a| {
                address(a)?;
                given(a)?;
                a.call(ONE)
            })
        };
        let g: Build = &|a| {
            variable(a, Op::Lea_r64_m, Register::RAX, V)?;
            a.ret()
        };
        shortened(exported(&[(F, f), (G, g)], exports))
    };
    let loaded: Build = &|a| {
        variable(a, Op::Mov_r64_rm64, Register::RAX, W)?;
        variable(a, Op::Mov_rm64_r64, Register::RAX, V)
    };
    let object_s: Build = &|a| variable(a, Op::Mov_rm64_r64, Register::RBX, V);
    let the_variable: Build = &|a| variable(a, Op::Lea_r64_m, Register::RDI, V);
    for address in [nothing, loaded, object_s] {
        assert_eq!(keeps(address, argument, &[F, G]), NONE);
        assert_eq!(keeps(address, argument, &[F]), BOTH);
        assert_eq!(keeps(address, the_variable, &[F]), NONE);
    }
}

/// What a function called in a loop reads is what is there on every turn, and not on the first alone.
/// The control: nothing is written between the turns.
#[test]
fn a_callee_s_reads_are_those_of_every_turn() {
    let read = |writes: bool| {
        let f: Build = &|a| {
            let mut turn = a.create_label();
            a.push(rbx)?;
            a.sub(rsp, 0x30)?;
            a.mov(ebx, esi)?;
            copies(a, rsp, 0, rdi)?;
            a.set_label(&mut turn)?;
            a.mov(rdi, rsp)?;
            a.call(G)?;
            if writes {
                a.mov(dword_ptr(rsp + 0x14), 1)?;
            }
            a.dec(ebx)?;
            a.jne(turn)?;
            a.add(rsp, 0x30)?;
            a.pop(rbx)?;
            a.ret()
        };
        let g: Build = &|a| {
            a.mov(eax, dword_ptr(rdi + 0x10))?;
            a.add(eax, dword_ptr(rdi + 0x14))?;
            a.ret()
        };
        short(&[(F, f), (G, g)])
    };
    assert_eq!(read(true), [(0, 0x10, 4)]);
    assert_eq!(read(false), [(0, 0x10, 4), (0, 0x14, 4)]);
}

/// An object made here, kept in a variable and loaded from it again, is filled: where an export hands
/// the variable out, the next call given the caller's pointer may have written it.
#[test]
fn an_object_loaded_back_from_a_variable_handed_out_is_the_caller_s_too() {
    let f: Build = &|a| {
        a.push(r14)?;
        a.mov(r14, rdi)?;
        a.xor(edi, edi)?;
        a.call(TAKE)?;
        variable(a, Op::Mov_rm64_r64, Register::RAX, V)?;
        a.mov(edi, 1)?;
        a.call(ONE)?;
        variable(a, Op::Mov_r64_rm64, Register::RDI, V)?;
        a.mov(rsi, r14)?;
        a.call(H)?;
        a.pop(r14)?;
        a.ret()
    };
    let fill: Build = &|a| {
        a.push(rbx)?;
        a.mov(rbx, rdi)?;
        copies(a, rbx, 0, rsi)?;
        a.mov(rdi, rsi)?;
        a.call(ONE)?;
        a.mov(ecx, dword_ptr(rbx + 0x14))?;
        a.pop(rbx)?;
        a.ret()
    };
    let g: Build = &|a| {
        variable(a, Op::Lea_r64_m, Register::RAX, V)?;
        a.ret()
    };
    let read = |exports: &[u64]| shortened(exported(&[(F, f), (G, g), (H, fill)], exports));
    assert_eq!(read(&[F, G]), NONE);
    assert_eq!(read(&[F]), [(0, 0x14, 4)]);
}

/// The limits of what is seen handed out: an export that gives a variable's address to a function of
/// its caller's, and one that returns the pointer a variable holds to an object another export made.
/// The control returns the variable's address itself.
#[test]
fn what_a_callback_is_given_and_a_getter_returns_is_not_seen_handed_out() {
    let the_variable: Build = &|a| variable(a, Op::Lea_r64_m, Register::RAX, V);
    let an_object: Build = &|a| {
        a.xor(edi, edi)?;
        a.call(TAKE)?;
        variable(a, Op::Mov_rm64_r64, Register::RAX, V)
    };
    let read = |made: Build, g: Build| {
        let f: Build = &|a| {
            a.push(r14)?;
            a.push(rbx)?;
            a.sub(rsp, 8)?;
            a.mov(r14, rdi)?;
            made(a)?;
            a.mov(rbx, rax)?;
            copies(a, rbx, 0, r14)?;
            a.mov(rdi, r14)?;
            a.call(ONE)?;
            a.mov(ecx, dword_ptr(rbx + 0x14))?;
            a.add(rsp, 8)?;
            a.pop(rbx)?;
            a.pop(r14)?;
            a.ret()
        };
        shortened(exported(&[(F, f), (G, g)], &[F, G]))
    };
    let one = [(0, 0x14, 4)];
    let callback: Build = &|a| {
        a.mov(rax, rdi)?;
        variable(a, Op::Lea_r64_m, Register::RDI, V)?;
        a.sub(rsp, 8)?;
        a.call(rax)?;
        a.xor(eax, eax)?;
        a.add(rsp, 8)?;
        a.ret()
    };
    assert_eq!(read(the_variable, callback), one);
    let address: Build = &|a| {
        variable(a, Op::Lea_r64_m, Register::RAX, V)?;
        a.ret()
    };
    assert_eq!(read(the_variable, address), NONE);
    let getter: Build = &|a| {
        variable(a, Op::Mov_r64_rm64, Register::RAX, V)?;
        a.ret()
    };
    assert_eq!(read(an_object, getter), one);
}

/// A call given a variable by the library itself is given whatever address is in it, also where the
/// copy is in another variable before it.
#[test]
fn a_variable_the_library_gives_is_given_with_what_is_in_it() {
    let given = |put: Build| {
        short(&[(F, &|a| {
            a.sub(rsp, 8)?;
            put(a)?;
            a.movups(xmm0, xmmword_ptr(rdi + 0x10))?;
            variable(a, Op::Movups_xmmm128_xmm, Register::XMM0, V + 0x10)?;
            variable(a, Op::Lea_r64_m, Register::RDI, V + 0x20)?;
            a.call(ONE)?;
            variable(a, Op::Mov_r32_rm32, Register::ECX, V + 0x14)?;
            a.add(rsp, 8)?;
            a.ret()
        })])
    };
    let put = |at: u64| {
        move |a: &mut CodeAssembler| {
            variable(a, Op::Mov_r64_rm64, Register::RAX, W)?;
            variable(a, Op::Mov_rm64_r64, Register::RAX, at)
        }
    };
    assert_eq!(given(&put(V + 0x20)), NONE);
    // In a variable that the call is not given.
    assert_eq!(given(&put(V + 8)), [(0, 0x14, 4)]);
}

/// What an export returns or stores hands out the objects it is shown to be an address of, and no
/// other that it is only made from.
#[test]
fn an_export_hands_out_what_it_returns_an_address_of() {
    let f: Build = &|a| {
        a.push(rbx)?;
        a.movups(xmm0, xmmword_ptr(rdi + 0x10))?;
        variable(a, Op::Movups_xmmm128_xmm, Register::XMM0, V + 0x10)?;
        a.call(ONE)?;
        variable(a, Op::Mov_r32_rm32, Register::ECX, V + 0x14)?;
        a.pop(rbx)?;
        a.ret()
    };
    let inner: Build = &|a| {
        variable(a, Op::Lea_r64_m, Register::RAX, V)?;
        a.ret()
    };
    let beside = |g: Build| shortened(exported(&[(F, f), (G, g), (H, inner)], &[F, G]));
    let one = [(0, 0x14, 4)];
    let address = |a: &mut CodeAssembler| variable(a, Op::Lea_r64_m, Register::RAX, V);
    // Made into another address of it; its lower half is none.
    let made = |change: Build| {
        beside(&|a| {
            address(a)?;
            change(a)?;
            a.ret()
        })
    };
    assert_eq!(made(&|a| a.and(rax, -16)), NONE);
    assert_eq!(made(&|a| a.and(eax, -16)), one);
    // As the second word of a structure of two. Where a call left rdx on one of two ways, what the
    // other has in it is no word that is returned.
    let second = |called: bool| {
        made(&|a| {
            let mut out = a.create_label();
            a.mov(rdx, rax)?;
            a.test(edi, edi)?;
            a.je(out)?;
            if called {
                a.sub(rsp, 8)?;
                a.call(ONE)?;
                a.add(rsp, 8)?;
            }
            a.set_label(&mut out)?;
            a.mov(eax, 1)
        })
    };
    assert_eq!(second(false), NONE);
    assert_eq!(second(true), one);
    // An error's number on one way, and on the other what a call given the address returned, or a
    // number made from the address; with the address on a third way it is handed out.
    let ways = |other: Build| {
        beside(&|a| {
            let (mut out, mut third) = (a.create_label(), a.create_label());
            a.push(rbx)?;
            a.mov(ebx, edi)?;
            address(a)?;
            a.mov(rdi, rax)?;
            a.call(ONE)?;
            a.test(eax, eax)?;
            a.jne(out)?;
            a.test(ebx, ebx)?;
            a.jne(third)?;
            address(a)?;
            a.shr(eax, 4)?;
            a.jmp(out)?;
            a.set_label(&mut third)?;
            other(a)?;
            a.set_label(&mut out)?;
            a.pop(rbx)?;
            a.ret()
        })
    };
    assert_eq!(ways(&|a| a.mov(eax, 1)), one);
    assert_eq!(
        ways(&|a| {
            address(a)?;
            a.and(rax, -16)
        }),
        NONE
    );
    // By a function that is given nothing and holds nothing of an argument.
    let through = |load: Build| {
        beside(&|a| {
            a.sub(rsp, 0x18)?;
            a.mov(qword_ptr(rsp + 8), rdi)?;
            for r in [edi, esi, edx, ecx, r8d, r9d] {
                a.xor(r, r)?;
            }
            a.call(H)?;
            load(a)?;
            a.mov(rcx, qword_ptr(rsp + 8))?;
            a.mov(qword_ptr(rcx), rax)?;
            a.xor(eax, eax)?;
            a.add(rsp, 0x18)?;
            a.ret()
        })
    };
    assert_eq!(through(&|a| a.nop()), NONE);
    assert_eq!(through(&|a| a.xor(eax, eax)), one);
}

/// A register only compared holds what it held: an address found in memory, of which half was looked
/// at, is still one.
#[test]
fn an_address_half_of_which_is_compared_is_one_still() {
    let given = |between: Build| {
        object(
            &|a| {
                variable(a, Op::Mov_r64_rm64, Register::RDI, W)?;
                between(a)?;
                a.call(ONE)
            },
            &[],
        )
    };
    assert_eq!(given(&|a| a.test(edi, edi)), NONE);
    assert_eq!(given(&|a| a.cmp(di, 1)), NONE);
    assert_eq!(given(&|a| a.mov(edi, edi)), BOTH);
}

/// A context copied on holds what was in it: any address, where it is of an object another call made,
/// and each address as far as it was known.
#[test]
fn a_context_copied_on_holds_what_was_in_it() {
    // Copies 16 bytes from `from` to the frame, then gives those to a call.
    let copied = |from: Build| {
        let before: Build = &|a| {
            a.xor(edi, edi)?;
            a.call(TAKE)?;
            from(a)?;
            a.lea(rdi, rsp + 0x20)?;
            a.mov(edx, 0x10)?;
            a.call(MEMCPY)
        };
        let f: Build = &|a| {
            held_after(a, before, &|a| {
                a.lea(rdi, rsp + 0x20)?;
                a.call(ONE)
            })
        };
        short(&[(F, f)])
    };
    assert_eq!(copied(&|a| a.mov(rsi, rax)), NONE);
    assert_eq!(
        copied(&|a| variable(a, Op::Lea_r64_m, Register::RSI, CONSTANT)),
        BOTH
    );
    // An address behind the copy in the object, alone and beside one that may be of any object.
    let beside = |other: bool| {
        copied(&|a| {
            a.lea(rcx, rbx + 0x40)?;
            a.mov(qword_ptr(rsp + 0x10), rcx)?;
            if !other {
                a.xor(eax, eax)?;
            }
            a.mov(qword_ptr(rsp + 0x18), rax)?;
            a.lea(rsi, rsp + 0x10)
        })
    };
    assert_eq!(
        (beside(true), beside(false)),
        (NONE.to_vec(), BOTH.to_vec())
    );
}

/// What a call was given it may have put in any object it was given, and a function of the library
/// that is not followed whatever it found.
#[test]
fn a_call_may_link_the_objects_it_is_given() {
    // Given a context with the object's address and another object's; then that one.
    let linked = |links: bool, other: Build, again: Build| {
        let before: Build = &|a| {
            other(a)?;
            a.mov(qword_ptr(rsp + 0x10), rax)?;
            a.mov(qword_ptr(rsp + 0x18), rbx)?;
            if !links {
                a.mov(qword_ptr(rsp + 0x18), 0)?;
            }
            a.lea(rdi, rsp + 0x10)?;
            a.call(ONE)
        };
        let f: Build = &|a| {
            held_after(a, before, &|a| {
                again(a)?;
                a.call(ONE)
            })
        };
        short(&[(F, f)])
    };
    let argument: Build = &|a| a.mov(rax, r14);
    let argument_again: Build = &|a| a.mov(rdi, r14);
    assert_eq!(linked(true, argument, argument_again), NONE);
    assert_eq!(linked(false, argument, argument_again), BOTH);
    let frame: Build = &|a| a.lea(rax, rsp + 0x28);
    let frame_again: Build = &|a| a.lea(rdi, rsp + 0x28);
    assert_eq!(linked(true, frame, frame_again), NONE);
    // The object itself an earlier call was given: that this one puts it there is assumed not to be.
    assert_eq!(linked(false, frame, frame_again), BOTH);

    // Of two variables of the image: the second, behind the copy in the first, holds its address.
    let variables = |links: bool| {
        short(&[(F, &|a| {
            a.push(rbx)?;
            a.mov(rbx, rdi)?;
            variable(a, Op::Lea_r64_m, Register::RDI, V)?;
            if !links {
                a.xor(edi, edi)?;
            }
            variable(a, Op::Lea_r64_m, Register::RSI, V + 0x40)?;
            for r in [edx, ecx, r8d, r9d] {
                a.xor(r, r)?;
            }
            a.call(TAKE)?;
            a.movups(xmm0, xmmword_ptr(rbx + 0x10))?;
            variable(a, Op::Movups_xmmm128_xmm, Register::XMM0, V + 0x10)?;
            variable(a, Op::Lea_r64_m, Register::RDI, V + 0x40)?;
            a.call(ONE)?;
            variable(a, Op::Mov_r32_rm32, Register::ECX, V + 0x14)?;
            a.pop(rbx)?;
            a.ret()
        })])
    };
    assert_eq!(variables(true), NONE);
    assert_eq!(variables(false), [(0, 0x14, 4)]);

    // The function jumps through a register, and the frame is out, or given to it.
    let found = |again: Build| {
        let before: Build = &|a| {
            a.mov(qword_ptr(rsp + 0x10), 0)?;
            a.mov(qword_ptr(rsp + 0x18), 0)?;
            a.lea(rdi, rsp + 0x10)?;
            a.call(ONE)?;
            a.xor(edi, edi)?;
            a.call(G)
        };
        let f: Build = &|a| {
            held_after(a, before, &|a| {
                again(a)?;
                a.call(ONE)
            })
        };
        let g: Build = &|a| a.jmp(rax);
        short(&[(F, f), (G, g)])
    };
    assert_eq!(found(&|a| a.lea(rdi, rsp + 0x10)), NONE);
    assert_eq!(found(&|a| a.xor(edi, edi)), BOTH);
}

/// An address an object still holds is not forgotten, wherever it was put and whatever was done with
/// the object since: a call given that object ends the copy.
#[test]
fn an_address_an_object_still_holds_is_not_forgotten() {
    let context: Build = &|a| a.lea(rdi, rsp + 0x10);
    let nothing: Build = &|a| a.xor(edi, edi);
    // Given twice, the copy made between the two calls.
    let twice_with = |put: Build, after: Build, second: Build| {
        let before: Build = &|a| {
            put(a)?;
            context(a)?;
            a.call(ONE)?;
            after(a)
        };
        let f: Build = &|a| {
            held_after(a, before, &|a| {
                second(a)?;
                a.call(ONE)
            })
        };
        short(&[(F, f)])
    };
    let twice = |put: Build, second: Build| twice_with(put, &|a| a.nop(), second);
    let whole: Build = &|a| a.mov(qword_ptr(rsp + 0x10), rbx);
    let behind: Build = &|a| {
        a.lea(rax, rbx + 0x40)?;
        a.mov(qword_ptr(rsp + 0x10), rax)
    };
    assert_eq!(twice(whole, context), NONE);
    assert_eq!(twice(whole, nothing), BOTH);
    assert_eq!(twice(behind, context), BOTH);
    // What the first call was given it may have put anywhere in the context.
    let moved: Build = &|a| a.lea(rdi, rsp + 0x18);
    assert_eq!(twice(whole, moved), NONE);
    assert_eq!(twice(behind, moved), BOTH);
    // Of two addresses of the object there the least counts, and one found in memory is of it too.
    // The first call may have put them anywhere, so writing over where they were does not help.
    let far: Build = &|a| a.lea(rdi, rsp + 0x28);
    let wiped: Build = &|a| {
        a.mov(qword_ptr(rsp + 0x10), 0)?;
        a.mov(qword_ptr(rsp + 0x20), 0)
    };
    let two = |first: i32, second: i32| {
        let put: Build = &|a| {
            a.lea(rax, rbx + first)?;
            a.mov(qword_ptr(rsp + 0x10), rax)?;
            a.lea(rax, rbx + second)?;
            a.mov(qword_ptr(rsp + 0x20), rax)
        };
        twice_with(put, wiped, far)
    };
    assert_eq!((two(0, 0x40), two(0x40, 0)), (vec![], vec![]));
    assert_eq!(two(0x40, 0x48), BOTH);
    let and_found: Build = &|a| {
        behind(a)?;
        variable(a, Op::Mov_r64_rm64, Register::RAX, W)?;
        a.mov(qword_ptr(rsp + 0x20), rax)
    };
    assert_eq!(twice_with(and_found, wiped, far), NONE);

    // Stored by a pointer that is not known, it may be in any frame that is out and in the object.
    let with_frame = |out: bool, pointer: Build, at: Option<i32>, given: Build| {
        let before: Build = &|a| {
            if out {
                context(a)?;
                a.call(ONE)?;
            }
            pointer(a)?;
            match at {
                Some(at) => a.lea(rax, rbx + at)?,
                None => a.xor(eax, eax)?,
            }
            a.mov(qword_ptr(rcx), rax)
        };
        let f: Build = &|a| {
            held_after(a, before, &|a| {
                given(a)?;
                // The caller's pointers are in it still, and a call may take it.
                variable(a, Op::Movups_xmm_xmmm128, Register::XMM0, CONSTANT)?;
                a.call(ONE)
            })
        };
        short(&[(F, f)])
    };
    let by_pointer =
        |pointer: Build, at: Option<i32>, given: Build| with_frame(true, pointer, at, given);
    let unknown: Build = &|a| variable(a, Op::Mov_r64_rm64, Register::RCX, W);
    let callers: Build = &|a| a.mov(rcx, qword_ptr(r14));
    let own_end: Build = &|a| a.lea(rdi, rbx + 0x48);
    for given in [context, own_end] {
        assert_eq!(by_pointer(unknown, Some(0), given), NONE);
        assert_eq!(by_pointer(unknown, Some(0x40), given), BOTH);
        assert_eq!(by_pointer(unknown, None, given), BOTH);
    }
    // One of the caller's is not of the object.
    assert_eq!(with_frame(false, callers, Some(0), own_end), BOTH);
    assert_eq!(with_frame(false, unknown, Some(0), own_end), NONE);
    // Nothing is stored in constant data, by a pointer that may be of it or not.
    let constant: Build = &|a| variable(a, Op::Lea_r64_m, Register::RDI, CONSTANT);
    let one_of_two: Build = &|a| {
        let mut past = a.create_label();
        variable(a, Op::Lea_r64_m, Register::RCX, CONSTANT)?;
        a.cmp(dword_ptr(r14), 0)?;
        a.je(past)?;
        a.lea(rcx, rsp + 0x10)?;
        a.set_label(&mut past)?;
        a.nop()
    };
    assert_eq!(by_pointer(one_of_two, Some(0), constant), BOTH);
    assert_eq!(by_pointer(one_of_two, Some(0), context), NONE);

    let once = |put: Build| {
        object(
            &|a| {
                put(a)?;
                a.lea(rdi, rsp + 0x10)?;
                a.call(ONE)
            },
            &[],
        )
    };
    // Two stored at once, and one or both of them written over.
    let halves = |both: bool| {
        once(&move |a| {
            a.movq(xmm1, rbx)?;
            a.punpcklqdq(xmm1, xmm1)?;
            a.movups(xmmword_ptr(rsp + 0x10), xmm1)?;
            if both {
                a.mov(qword_ptr(rsp + 0x10), 0)?;
            }
            a.mov(qword_ptr(rsp + 0x18), 0)
        })
    };
    assert_eq!((halves(true), halves(false)), (BOTH.to_vec(), vec![]));
    // Stored on one way of two.
    let one_way = |address: bool, jumps: bool, written: bool| {
        once(&move |a| {
            let mut past = a.create_label();
            if written {
                a.mov(qword_ptr(rsp + 0x10), 0)?;
            }
            a.xor(ecx, ecx)?;
            if address {
                a.mov(rcx, rbx)?;
            }
            a.cmp(dword_ptr(r14), 0)?;
            if jumps {
                let (mut there, mut end) = (past, a.create_label());
                a.je(there)?;
                a.jmp(end)?;
                a.set_label(&mut there)?;
                a.mov(qword_ptr(rsp + 0x10), rcx)?;
                a.set_label(&mut end)?;
            } else {
                a.je(past)?;
                a.mov(qword_ptr(rsp + 0x10), rcx)?;
                a.set_label(&mut past)?;
            }
            a.nop()
        })
    };
    for jumps in [false, true] {
        for written in [false, true] {
            assert_eq!(one_way(false, jumps, written), BOTH);
            assert_eq!(one_way(true, jumps, written), NONE);
        }
    }

    // Half written over further round a loop, which may be left before.
    let round = |address: bool| {
        once(&move |a| {
            let (mut again, mut end) = (a.create_label(), a.create_label());
            a.xor(ecx, ecx)?;
            if address {
                a.mov(rcx, rbx)?;
            }
            a.mov(qword_ptr(rsp + 0x10), rcx)?;
            a.set_label(&mut again)?;
            a.cmp(dword_ptr(r14), 0)?;
            a.je(end)?;
            a.mov(dword_ptr(rsp + 0x10), 0)?;
            a.jmp(again)?;
            a.set_label(&mut end)?;
            a.nop()
        })
    };
    assert_eq!((round(false), round(true)), (BOTH.to_vec(), vec![]));

    // Copied there by memcpy, out of an object that a call returned.
    let from_object = |source: Option<u64>| {
        let before: Build = &|a| {
            a.xor(edi, edi)?;
            a.call(ONE)?;
            a.mov(qword_ptr(rax), rbx)?;
            a.mov(rsi, rax)?;
            if let Some(at) = source {
                variable(a, Op::Lea_r64_m, Register::RSI, at)?;
            }
            a.lea(rdi, rsp + 0x10)?;
            a.mov(edx, 0x10)?;
            a.call(MEMCPY)
        };
        let f: Build = &|a| {
            held_after(a, before, &|a| {
                context(a)?;
                a.call(ONE)
            })
        };
        short(&[(F, f)])
    };
    assert_eq!(
        (from_object(Some(CONSTANT)), from_object(None)),
        (BOTH.to_vec(), vec![])
    );
    // A variable may hold any.
    assert_eq!(from_object(Some(W)), NONE);
    // In the object the copy is in, behind it: its own address, one behind the copy, one found in
    // memory, and one at a place that is not known.
    let own = |put: Build| {
        object(
            &|a| {
                put(a)?;
                a.lea(rdi, rbx + 0x48)?;
                a.call(ONE)
            },
            &[],
        )
    };
    assert_eq!(own(&|a| a.mov(qword_ptr(rbx + 0x40), rbx)), BOTH);
    assert_eq!(own(&|a| a.mov(qword_ptr(rbx + 0x48), rbx)), NONE);
    assert_eq!(own(&|a| a.mov(qword_ptr(rbx + 0x50), r12)), NONE);
    let stores_behind: Build = &|a| {
        a.lea(rax, rbx + 0x40)?;
        a.mov(qword_ptr(rbx + 0x50), rax)
    };
    assert_eq!(own(stores_behind), BOTH);
    let found: Build = &|a| {
        variable(a, Op::Mov_r64_rm64, Register::RAX, W)?;
        a.mov(qword_ptr(rbx + 0x50), rax)
    };
    assert_eq!(own(found), NONE);
    let at_an_index = |address: bool| {
        once(&move |a| {
            a.mov(ecx, dword_ptr(r14))?;
            a.xor(eax, eax)?;
            if address {
                a.mov(rax, rbx)?;
            }
            a.and(ecx, 1)?;
            a.mov(qword_ptr(rsp + rcx * 8 + 0x10), rax)
        })
    };
    assert_eq!(
        (at_an_index(false), at_an_index(true)),
        (BOTH.to_vec(), vec![])
    );
    let from_frame = |count: i32| {
        object(
            &move |a| {
                a.mov(qword_ptr(rsp + 0x10), 0)?;
                a.mov(qword_ptr(rsp + 0x18), rbx)?;
                a.lea(rsi, rsp + 0x10)?;
                a.lea(rdi, rsp + 0x20)?;
                a.mov(edx, count)?;
                a.call(MEMCPY)?;
                a.lea(rdi, rsp + 0x20)?;
                a.call(ONE)
            },
            &[],
        )
    };
    assert_eq!((from_frame(8), from_frame(0x10)), (BOTH.to_vec(), vec![]));
}

/// memset is the function of that name, as memcpy is: it writes the bytes it is given and no address.
/// Another import may put what it is given, or what is left in the registers, into the object.
#[test]
fn memset_puts_no_address_anywhere() {
    let filled = |to: u64, put: Build, count: i32| {
        object(
            &|a| {
                put(a)?;
                a.lea(rdi, rsp + 0x10)?;
                a.xor(esi, esi)?;
                a.mov(edx, count)?;
                a.mov(r8, rbx)?;
                a.call(to)?;
                a.lea(rdi, rsp + 0x10)?;
                a.call(ONE)
            },
            &[],
        )
    };
    let nothing: Build = &|a| a.nop();
    assert_eq!(filled(MEMSET, nothing, 0x10), BOTH);
    let behind: Build = &|a| a.lea(rcx, rbx + 0x40);
    assert_eq!(filled(WCSNCAT, behind, 0x10), NONE);
    // An address it writes over is there no more, one behind the bytes is.
    let second: Build = &|a| a.mov(qword_ptr(rsp + 0x18), rbx);
    assert_eq!(filled(MEMSET, second, 0x10), BOTH);
    assert_eq!(filled(MEMSET, second, 8), NONE);
    // Nor is the number it writes an address it reads from.
    let from = |to: u64| {
        short(&[(F, &|a| {
            a.sub(rsp, 0x68)?;
            a.mov(rsi, rdi)?;
            a.lea(rdi, rsp + 0x20)?;
            a.mov(edx, 0x20)?;
            a.call(to)?;
            a.mov(rax, qword_ptr(rsp + 0x28))?;
            a.add(rsp, 0x68)?;
            a.ret()
        })])
    };
    assert_eq!((from(MEMCPY), from(MEMSET)), (vec![(0, 8, 8)], vec![]));
    // It writes the copy as any store does.
    let over = |at: i32, count: Option<i32>| {
        object(
            &|a| {
                a.lea(rdi, r12 + at)?;
                a.xor(esi, esi)?;
                match count {
                    Some(n) => a.mov(edx, n)?,
                    None => a.mov(edx, dword_ptr(r14))?,
                }
                a.call(MEMSET)
            },
            &[],
        )
    };
    assert_eq!(over(0, Some(8)), BOTH);
    assert_eq!(over(0, Some(9)), [(0, 0x14, 4)]);
    assert_eq!(over(0x14, Some(1)), [(0, 8, 8)]);
    assert_eq!(over(0x18, None), BOTH);
    assert_eq!(over(0, None), NONE);
}

/// The second assumption is of the bytes behind the copy as it was made: its last bytes are of the
/// object still where the library wrote its own there.
#[test]
fn a_copy_ends_where_it_did_when_it_was_made() {
    let given = |at: i32| {
        object(
            &move |a| {
                a.mov(qword_ptr(r12 + 0x18), 0)?;
                a.lea(rdi, r12 + at)?;
                a.call(ONE)
            },
            &[],
        )
    };
    assert_eq!(given(0x20), BOTH);
    assert_eq!(given(0x1f), NONE);
    assert_eq!(given(0x18), NONE);
}

/// A function that is read writes the copy by an address two ways merged, as the same store made
/// here does.
#[test]
fn a_callee_writes_by_an_address_two_ways_merged() {
    let merged = |of_the_copy: bool, write: bool| {
        let f: Build = &|a| {
            framed(a, &|a| {
                let mut past = a.create_label();
                a.lea(rax, rsp + if of_the_copy { 0x20 } else { 0 })?;
                a.cmp(dword_ptr(rdi), 0)?;
                variable(a, Op::Mov_r64_rm64, Register::RDI, W)?;
                a.je(past)?;
                a.mov(rdi, rax)?;
                a.set_label(&mut past)?;
                a.call(G)
            })
        };
        let g: Build = &|a| {
            if write {
                a.mov(qword_ptr(rdi + 8), rsi)?;
            }
            a.ret()
        };
        short(&[(F, f), (G, g)])
    };
    assert_eq!(merged(true, true), NONE);
    assert_eq!(merged(true, false), BOTH);
}

/// A register saved and taken back is no field the library reads, by whatever instructions.
#[test]
fn a_saved_register_is_no_copy() {
    let saved = |here: Build, g: Build| {
        let f: Build = &|a| {
            a.push(rbx)?;
            a.sub(rsp, 0x20)?;
            a.movups(xmm0, xmmword_ptr(rdi))?;
            a.mov(rbx, qword_ptr(rdi + 0x10))?;
            a.movups(xmmword_ptr(rsp), xmm0)?;
            a.mov(qword_ptr(rsp + 0x10), rbx)?;
            here(a)?;
            a.call(G)?;
            a.add(rsp, 0x20)?;
            a.pop(rbx)?;
            a.ret()
        };
        short(&[(F, f), (G, g)])
    };
    let nothing: Build = &|a| a.nop();
    let returns: Build = &|a| a.ret();
    let pushes: Build = &|a| {
        a.push(rbx)?;
        a.xor(ebx, ebx)?;
        a.pop(rbx)?;
        a.ret()
    };
    let moves: Build = &|a| {
        a.sub(rsp, 0x18)?;
        a.mov(qword_ptr(rsp + 8), rbx)?;
        a.xor(ebx, ebx)?;
        a.mov(rbx, qword_ptr(rsp + 8))?;
        a.add(rsp, 0x18)?;
        a.ret()
    };
    assert_eq!(saved(nothing, pushes), NONE);
    assert_eq!(saved(nothing, moves), NONE);
    let here: Build = &|a| {
        a.push(rbx)?;
        a.xor(ebx, ebx)?;
        a.pop(rbx)
    };
    assert_eq!(saved(here, returns), NONE);
    // The copy is one: what reads it is shown.
    let reads: Build = &|a| a.mov(eax, dword_ptr(rsp + 0x10));
    assert_eq!(saved(reads, pushes), [(0, 0x10, 4)]);
}

/// Assumed: strncpy and wcsncpy take the three arguments of the C standard's prototype. What is in the next
/// register is not handed to it; what is in the third is. Of a function no rule names, however well
/// known, the copy ends.
#[test]
fn strncpy_and_wcsncpy_take_three_arguments() {
    let passed = |to: u64, fourth: bool| {
        object(
            &|a| {
                a.xor(edi, edi)?;
                a.xor(esi, esi)?;
                a.xor(edx, edx)?;
                if fourth {
                    a.mov(rcx, r12)?;
                } else {
                    a.mov(rdx, r12)?;
                }
                a.call(to)
            },
            &[],
        )
    };
    for named in [STRNCPY, WCSNCPY] {
        assert_eq!(passed(named, true), BOTH);
        assert_eq!(passed(named, false), NONE);
    }
    for other in [STRNLEN, WCSNCAT] {
        assert_eq!(passed(other, true), NONE);
    }
    // The lower of it and what was measured.
    let ceilings = |name: &str, measured: Option<u64>| {
        let mut out = Ceilings::default();
        if let Some(value) = measured {
            let nid = atlas_shared::nid(name);
            let (method, assumes) = (ceiling::METHOD, ceiling::ASSUMES);
            let doc = json!({
                "image": {"firmware": "11.00"},
                "methods": {method: "how", assumes: "that"},
                "functions": {nid: {
                    "variadic": {"value": false},
                    "arity": {"ceiling": {"value": value, "method": method, "assumes": assumes,
                                          "callers": ["libSceCaller.sprx:fn_10:0x20"]}},
                }},
            });
            out.add("libSceOther", &doc, "11.00");
        }
        out.of(Some("libSceOther"), &atlas_shared::nid(name))
    };
    for name in ["strncpy", "wcsncpy"] {
        let of = |measured| ceilings(name, measured);
        assert_eq!(
            (of(None), of(Some(5)), of(Some(2))),
            (Some(3), Some(3), Some(2))
        );
    }
    assert_eq!(ceilings("wcsncat", None), None);
}

/// A function that is read writes where it writes, whatever way it has the address by.
#[test]
fn a_read_callee_that_writes_the_copy_ends_it() {
    let called = |given: Build, g: Build| {
        object(
            &|a| {
                variable(a, Op::Mov_rm64_r64, Register::RBX, V)?;
                given(a)?;
                a.call(G)
            },
            &[(G, g)],
        )
    };
    let nothing: Build = &|a| a.xor(edi, edi);
    // The edge of the first assumption: through the variable.
    let through = |write: bool| {
        called(nothing, &move |a| {
            variable(a, Op::Mov_r64_rm64, Register::RAX, V)?;
            if write {
                a.mov(byte_ptr(rax + 0x28), 0)?;
            } else {
                a.cmp(byte_ptr(rax + 0x28), 0)?;
            }
            a.ret()
        })
    };
    assert_eq!((through(false), through(true)), (BOTH.to_vec(), vec![]));
    // Given the address: it stores nothing there, or it does.
    let given: Build = &|a| a.mov(rdi, r12);
    let at = |place: i32| {
        called(given, &move |a| {
            a.mov(byte_ptr(rdi + place), 0)?;
            a.ret()
        })
    };
    assert_eq!(at(0), BOTH);
    assert_eq!(at(8), [(0, 0x14, 4)]);
    assert_eq!(at(0x20), BOTH);
    // It hands the address on to code not read.
    let on = |to: u64| {
        called(given, &move |a| {
            a.sub(rsp, 8)?;
            if to == ONE {
                a.xor(edi, edi)?;
            }
            a.call(ONE)?;
            a.add(rsp, 8)?;
            a.ret()
        })
    };
    assert_eq!((on(ONE), on(TAKE)), (BOTH.to_vec(), vec![]));
}

/// The second assumption and its edge: a store to a variable by its own address writes that
/// variable; one through a pointer that is not known writes any object but a frame whose address
/// has not gone out.
#[test]
fn a_store_through_an_unknown_pointer_ends_the_copy() {
    let store = |a: &mut CodeAssembler| variable(a, Op::Mov_rm64_r64, Register::RSI, W);
    let unknown = |a: &mut CodeAssembler| {
        variable(a, Op::Mov_r64_rm64, Register::RAX, W)?;
        a.mov(byte_ptr(rax), 0)
    };
    assert_eq!(object(&store, &[]), BOTH);
    assert_eq!(object(&unknown, &[]), NONE);
    assert_eq!(frame(&store), BOTH);
    assert_eq!(frame(&unknown), BOTH);
    // The export's caller's pointer, or one from its structure.
    assert_eq!(object(&|a| a.mov(byte_ptr(r14), 0), &[]), NONE);
    assert_eq!(frame(&|a| a.mov(byte_ptr(rsi), 0)), BOTH);
    // The frame's address out before the copy was made.
    let gone = |out: bool| {
        short(&[(F, &|a| {
            a.push(rbx)?;
            a.sub(rsp, 0x60)?;
            a.mov(rbx, rdi)?;
            a.xor(edi, edi)?;
            if out {
                a.lea(rdi, rsp + 0x20)?;
            }
            a.call(ONE)?;
            copies(a, rsp, 0x20, rbx)?;
            unknown(a)?;
            a.mov(ecx, dword_ptr(rsp + 0x34))?;
            a.add(rsp, 0x60)?;
            a.pop(rbx)?;
            a.ret()
        })])
    };
    assert_eq!((gone(false), gone(true)), (vec![(0, 0x14, 4)], vec![]));
    // Through the thread's own base, and at an index nobody knows in the frame.
    assert_eq!(object(&|a| a.mov(byte_ptr(rax).fs(), 0), &[]), NONE);
    assert_eq!(frame(&|a| a.mov(byte_ptr(rsp + rsi * 1), 0)), NONE);
}

/// A copy in the image's own data is an object like another.
#[test]
fn a_copy_in_the_image_s_data_is_held_to_the_same_rules() {
    let data = |between: Build| {
        short(&[(F, &|a| {
            a.sub(rsp, 8)?;
            a.movups(xmm0, xmmword_ptr(rdi + 0x10))?;
            variable(a, Op::Movups_xmmm128_xmm, Register::XMM0, V + 0x10)?;
            between(a)?;
            variable(a, Op::Mov_r64_rm64, Register::RDX, V + 0x10)?;
            a.add(rsp, 8)?;
            a.ret()
        })])
    };
    let one = [(0, 0x10, 8)];
    let to = |at: u64| data(&move |a| variable(a, Op::Mov_rm64_r64, Register::RSI, at));
    assert_eq!((to(V + 8), to(V + 0x18)), (one.to_vec(), one.to_vec()));
    assert_eq!((to(V + 9), to(V + 0x17)), (vec![], vec![]));
    // An element of a table there, by an index nobody knows.
    assert_eq!(
        data(&|a| {
            variable(a, Op::Lea_r64_m, Register::RAX, W)?;
            a.mov(byte_ptr(rax + rsi * 1), 0)
        }),
        NONE
    );
    assert_eq!(data(&|a| a.mov(byte_ptr(rsi), 0)), NONE);
    let call = |at: u64| {
        data(&move |a| {
            variable(a, Op::Lea_r64_m, Register::RDI, at)?;
            a.call(ONE)
        })
    };
    assert_eq!((call(V), call(V + 0x20)), (vec![], one.to_vec()));
}

/// Code whose ways are not all known shows nothing, and a call of it ends every copy but one in a
/// frame whose address has not gone out.
#[test]
fn a_function_not_followed_ends_the_copy() {
    let ends = |g: Build| {
        let call: Build = &|a| {
            a.xor(edi, edi)?;
            a.call(G)
        };
        let frame = short(&[(F, &|a| framed(a, call)), (G, g)]);
        assert_eq!(frame, BOTH, "a frame's own");
        object(call, &[(G, g)])
    };
    assert_eq!(ends(&|a| a.ret()), BOTH);
    let jump: Build = &|a| {
        a.sub(rsp, 8)?;
        a.jmp(rax)
    };
    assert_eq!(ends(jump), NONE);
    assert_eq!(ends(&|a| a.jmp(rax)), NONE);
    let returns = |what: Build| {
        ends(&|a| {
            what(a)?;
            a.ret()
        })
    };
    assert_eq!(returns(&|a| a.cld()), BOTH);
    assert_eq!(returns(&|a| a.std()), NONE);
    assert_eq!(returns(&|a| a.push(rax)), NONE);
    assert_eq!(
        returns(&|a| {
            a.push(rax)?;
            a.popfq()
        }),
        NONE
    );
    assert_eq!(ends(&|a| a.jmp(0x7000u64)), NONE);
    // One that calls itself, whichever way it goes.
    let calls = |to: u64| {
        ends(&move |a| {
            let mut over = a.create_label();
            a.test(edx, edx)?;
            a.je(over)?;
            a.call(to)?;
            a.set_label(&mut over)?;
            a.ret()
        })
    };
    assert_eq!((calls(ONE), calls(G)), (BOTH.to_vec(), vec![]));
    // In the function itself.
    assert_eq!(frame(&|a| a.cld()), BOTH);
    assert_eq!(frame(&|a| a.std()), NONE);
    let leaves = |jump: bool| {
        frame(&move |a| {
            let mut over = a.create_label();
            a.test(edx, edx)?;
            a.je(over)?;
            if jump {
                a.jmp(rax)?;
            }
            a.set_label(&mut over)?;
            a.nop()
        })
    };
    assert_eq!((leaves(false), leaves(true)), (BOTH.to_vec(), vec![]));
}

/// A write that is made on one way, or perhaps, or nobody knows how far.
#[test]
fn a_write_that_may_be_made_ends_the_copy() {
    let first = [(0, 8, 8)];
    let on_one = |write: Build| {
        frame(&|a| {
            let mut over = a.create_label();
            a.test(edx, edx)?;
            a.je(over)?;
            write(a)?;
            a.set_label(&mut over)?;
            a.nop()
        })
    };
    assert_eq!(on_one(&|a| a.nop()), BOTH);
    assert_eq!(on_one(&|a| a.mov(dword_ptr(rsp + 0x34), 0)), first);
    assert_eq!(frame(&|a| a.cmpxchg(dword_ptr(rsp + 0x34), ecx)), first);
    // Its place one of two.
    let either = |second: i32| {
        object(
            &|a| {
                a.lea(rax, rbx + 0x40)?;
                a.lea(rcx, rbx + second)?;
                a.test(edx, edx)?;
                a.cmove(rax, rcx)?;
                a.mov(dword_ptr(rax), 0)
            },
            &[],
        )
    };
    assert_eq!(
        (either(0x48), either(0x34)),
        (BOTH.to_vec(), first.to_vec())
    );
    // A fill of an unknown count, from behind the copy and from before it.
    let fill = |from: i32| {
        frame(&|a| {
            a.lea(rdi, rsp + from)?;
            a.mov(rcx, rsi)?;
            a.xor(eax, eax)?;
            a.rep().stosb()
        })
    };
    assert_eq!((fill(0x40), fill(0x30)), (BOTH.to_vec(), first.to_vec()));
    assert_eq!(fill(0x18), NONE);
    // A function jumped to on a condition, which writes the copy or does not.
    let tail = |write: bool| {
        short(&[
            (F, &|a| {
                held(a, &|a| {
                    a.mov(rdi, r12)?;
                    a.call(G)
                })
            }),
            (G, &|a| {
                a.test(esi, esi)?;
                a.je(H)?;
                a.ret()
            }),
            (H, &|a| {
                if write {
                    a.mov(dword_ptr(rdi + 0x14), 0)?;
                }
                a.ret()
            }),
        ])
    };
    assert_eq!((tail(false), tail(true)), (BOTH.to_vec(), first.to_vec()));
    // The aligned frame is the same one under another name.
    let aligned = |write: bool| {
        short(&[(F, &|a| {
            a.push(rbp)?;
            a.mov(rbp, rsp)?;
            a.sub(rsp, 0x80)?;
            a.movups(xmm0, xmmword_ptr(rdi + 0x10))?;
            a.movups(xmmword_ptr(rbp - 0x20), xmm0)?;
            a.and(rsp, -32)?;
            if write {
                a.movups(xmmword_ptr(rsp + 0x60), xmm1)?;
            }
            a.mov(ecx, dword_ptr(rbp - 0x1c))?;
            a.mov(rsp, rbp)?;
            a.pop(rbp)?;
            a.ret()
        })])
    };
    assert_eq!(
        (aligned(false), aligned(true)),
        (vec![(0, 0x14, 4)], vec![])
    );
}

/// Functions that call each other in a ring are not followed, and past the most readings, or the
/// deepest call, nothing is said.
#[test]
fn a_reading_that_reaches_a_limit_shows_nothing() {
    let call: Build = &|a| {
        a.xor(edi, edi)?;
        a.call(G)
    };
    let g = |again: bool| {
        object(
            &|a| {
                a.mov(rdi, r12)?;
                call(a)
            },
            &[(G, &|a| {
                a.sub(rsp, 8)?;
                if again {
                    a.call(G)?;
                }
                a.add(rsp, 8)?;
                a.ret()
            })],
        )
    };
    assert_eq!(g(false), BOTH);
    assert_eq!(g(true), NONE);
    // The function read, called again from inside.
    assert_eq!(object(&|a| a.call(F), &[]), NONE);

    let chain = |length: u64| {
        let link = |n: u64| {
            move |a: &mut CodeAssembler| {
                a.sub(rsp, 8)?;
                if n + 1 < length {
                    a.call(G + 0x20 * (n + 1))?;
                }
                a.add(rsp, 8)?;
                a.ret()
            }
        };
        let links: Vec<_> = (0..length).map(|n| (G + 0x20 * n, link(n))).collect();
        let mut all: Vec<(u64, Build)> = links.iter().map(|(at, l)| (*at, l as Build)).collect();
        let f: Build = &|a| {
            held(a, &|a| {
                a.mov(rdi, r12)?;
                a.call(G)
            })
        };
        all.push((F, f));
        short(&all)
    };
    assert_eq!(chain(40), BOTH);
    assert_eq!(chain(60), NONE);
}

/// What a call is passed on the stack is passed, by address or whole.
#[test]
fn an_argument_on_the_stack_is_one() {
    let on_the_stack = |registers: bool, push: Build| {
        object(
            &|a| {
                push(a)?;
                if registers {
                    for r in [edi, esi, edx, ecx, r8d, r9d] {
                        a.xor(r, r)?;
                    }
                } else {
                    a.xor(edi, edi)?;
                }
                a.call(TAKE)
            },
            &[],
        )
    };
    assert_eq!(on_the_stack(true, &|a| a.mov(qword_ptr(rsp), 0)), BOTH);
    assert_eq!(on_the_stack(true, &|a| a.mov(qword_ptr(rsp), r12)), NONE);
    assert_eq!(
        on_the_stack(true, &|a| {
            a.mov(qword_ptr(rsp), 0)?;
            a.mov(qword_ptr(rsp + 8), r12)
        }),
        NONE
    );
    // Above bytes nobody wrote for the call it is a local variable.
    assert_eq!(
        on_the_stack(true, &|a| {
            a.mov(qword_ptr(rsp), 0)?;
            a.mov(qword_ptr(rsp + 0x30), r12)
        }),
        BOTH
    );
    // The copy itself, where a structure passed whole begins: the callee's from then on.
    let whole = |at: i32| {
        short(&[(F, &|a| {
            a.sub(rsp, 0x48)?;
            copies(a, rsp, at, rdi)?;
            a.xor(edi, edi)?;
            a.call(TAKE)?;
            a.mov(ecx, dword_ptr(rsp + at + 0x14))?;
            a.add(rsp, 0x48)?;
            a.ret()
        })])
    };
    assert_eq!((whole(0x10), whole(0)), (vec![(0, 0x14, 4)], vec![]));
}

/// A register an earlier call left as it is, on any way, is no argument of the next, as for the
/// measured ceilings; one set since is, and so is one of the function's own caller.
#[test]
fn a_register_left_by_an_earlier_call_is_no_argument() {
    let second = |between: Build| {
        object(
            &|a| {
                a.xor(edi, edi)?;
                a.lea(rsi, rbx + 0x40)?;
                a.call(TAKE)?;
                a.xor(edi, edi)?;
                between(a)?;
                a.call(TAKE)
            },
            &[],
        )
    };
    assert_eq!(second(&|a| a.nop()), BOTH);
    assert_eq!(second(&|a| a.mov(rsi, r12)), NONE);
    // Past the import's ceiling a register set is none either.
    let past = |to: u64| {
        object(
            &|a| {
                a.xor(edi, edi)?;
                a.mov(rsi, r12)?;
                a.call(to)
            },
            &[],
        )
    };
    assert_eq!((past(ONE), past(TAKE)), (BOTH.to_vec(), vec![]));
}

/// Only a read as wide as a field, that is no piece of another copy, is one of a field.
#[test]
fn a_read_that_is_none_of_a_field_is_not_listed() {
    let reads = |read: Build| {
        short(&[(F, &|a| {
            a.sub(rsp, 0x68)?;
            copies(a, rsp, 0x20, rdi)?;
            read(a)?;
            a.add(rsp, 0x68)?;
            a.ret()
        })])
    };
    assert_eq!(reads(&|a| a.cmp(byte_ptr(rsp + 0x22), 1)), [(0, 2, 1)]);
    assert_eq!(reads(&|a| a.movups(xmm1, xmmword_ptr(rsp + 0x20))), NONE);
    // Changed where it is, a part of a field perhaps.
    assert_eq!(reads(&|a| a.or(byte_ptr(rsp + 0x22), 1)), NONE);
    // A value kept in the frame for a while is no copy of a structure.
    let kept = |from: i32| {
        reads(&move |a| {
            a.mov(rax, qword_ptr(rdi + from))?;
            a.mov(qword_ptr(rsp + 8), rax)?;
            a.mov(ecx, dword_ptr(rsp + 8))
        })
    };
    assert_eq!((kept(8), kept(0x40)), (vec![(0, 8, 4)], vec![]));
    // The copy copied on: 16 bytes and 8, one object's.
    let on = |bytes: i32| {
        reads(&move |a| {
            a.movups(xmm1, xmmword_ptr(rsp + 0x20))?;
            a.mov(rax, qword_ptr(rsp + 0x30))?;
            a.movups(xmmword_ptr(rsp), xmm1)?;
            a.mov(qword_ptr(rsp + bytes), rax)
        })
    };
    assert_eq!((on(0x10), on(0x18)), (vec![], vec![(0, 0x10, 8)]));
}

/// A copy the frame's own function gives a callee to fill: by the callee's code, whichever object
/// it is.
#[test]
fn a_callee_fills_the_copy() {
    let filled = |from: AsmRegister64| {
        short(&[
            (F, &|a| {
                a.sub(rsp, 0x48)?;
                a.cmp(byte_ptr(rdi), 0)?;
                a.cmp(byte_ptr(rsi), 0)?;
                a.mov(rdx, rsi)?;
                a.mov(rsi, rdi)?;
                a.mov(rdi, rsp)?;
                a.call(G)?;
                a.mov(ecx, dword_ptr(rsp + 0x14))?;
                a.add(rsp, 0x48)?;
                a.ret()
            }),
            (G, &|a| {
                copies(a, rdi, 0, from)?;
                a.ret()
            }),
        ])
    };
    assert_eq!(filled(rsi), [(0, 0x14, 4)]);
    assert_eq!(filled(rdx), [(1, 0x14, 4)]);
}

/// The file lists an argument of which nothing but its copy is read: handed to memcpy alone it has
/// no access.
#[test]
fn an_argument_only_copied_by_an_import_is_known_by_its_copy() {
    let mut a = CodeAssembler::new(64).expect("an assembler");
    let build = |a: &mut CodeAssembler| {
        a.sub(rsp, 0x68)?;
        a.mov(rsi, rdi)?;
        a.lea(rdi, rsp + 0x20)?;
        a.mov(edx, 0x20)?;
        a.call(MEMCPY)?;
        a.mov(ecx, dword_ptr(rsp + 0x34))?;
        a.add(rsp, 0x68)?;
        a.ret()
    };
    build(&mut a).expect("assembles");
    let import = (atlas_shared::nid("memcpy"), None);
    let code = Code::given(
        [(F, a.assemble(F).expect("encodes"))],
        BTreeMap::from([(MEMCPY, import)]),
        BTreeMap::new(),
    );
    let mut reader = Reader::new(&code);
    let mut read = arguments(&reader.read(F));
    add_own_copies(&mut read, &reader.own_reads(F, &GivenOut::new()));
    let argument = &read[0];
    assert_eq!(argument.arg, 0);
    assert!(read[1..].iter().all(|a| a.own_copy.is_empty()));
    assert!(argument.accesses.is_empty());
    assert_eq!(argument.copies[0].by, By::Import);
    assert_eq!(argument.own_copy[0].offset, 0x14);
    assert_eq!(argument.own_copy[0].copied.len(), 1);
}

/// A value the code only keeps in its frame for a while is no copy of a structure, though it is the
/// argument's: half of it is no field for that. The control is the same beside a copy of the whole.
#[test]
fn a_value_kept_in_the_frame_is_no_copy() {
    let kept = |copied: Option<AsmRegister64>| {
        short(&[(F, &|a| {
            a.sub(rsp, 0x48)?;
            a.mov(eax, esi)?;
            a.shl(rax, 5)?;
            a.add(rax, rdi)?;
            if let Some(from) = copied {
                copies(a, rsp, 0x20, from)?;
            }
            a.mov(rax, qword_ptr(rdi + 8))?;
            a.mov(qword_ptr(rsp + 8), rax)?;
            a.mov(ecx, dword_ptr(rsp + 0xc))?;
            a.add(rsp, 0x48)?;
            a.ret()
        })])
    };
    assert_eq!((kept(Some(rdi)), kept(None)), (vec![(0, 0xc, 4)], vec![]));
    // A copy of an element, whichever it is, is none of the bytes at an exact offset.
    assert_eq!(kept(Some(rax)), []);
}
