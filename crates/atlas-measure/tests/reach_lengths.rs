// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The constant numbers the `reach` kind's reading finds handed on together with an argument
//! (atl-107.95), over functions assembled here: a pair `{pointer, number}` whose address goes to a
//! call; and for each way the number could go with another
//! pointer, or be another number by the time of the call, that none is found, beside the control
//! it differs from in one thing. Every value is invented.

use std::collections::BTreeMap;

use atlas_format::reach::Length;
use atlas_image::image::Image;
use atlas_measure::reach::file::arguments;
use atlas_measure::reach::{ceiling, Ceilings, Code, Reader};
use iced_x86::code_asm::*;
use iced_x86::{IcedError, Instruction, MemoryOperand, Register};
use serde_json::json;

const F: u64 = 0x1000;
const G: u64 = 0x4000;
const H: u64 = 0x5000;
const IMPORT: u64 = 0x9000;
/// Bytes at a function's end that are the image's constant data: a number, then 0. Any others
/// there are not said to be constant.
const DATA: [u8; 16] = [0x18, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

type Build<'a> = &'a dyn Fn(&mut CodeAssembler) -> Result<(), IcedError>;

/// The numbers handed on with each argument of the function at [`F`], [`IMPORT`] being a call of
/// `name`.
fn named(functions: &[(u64, Build)], name: &str) -> Vec<(u8, Length)> {
    held_to(functions, name, Ceilings::default())
}

/// [`named`], the import held to `ceilings`.
fn held_to(functions: &[(u64, Build)], name: &str, ceilings: Ceilings) -> Vec<(u8, Length)> {
    let import = (atlas_shared::nid(name), Some("libSceOther".to_string()));
    let assembled = |(at, build): &(u64, Build)| {
        let mut a = CodeAssembler::new(64).expect("an assembler");
        build(&mut a).expect("assembles");
        (*at, a.assemble(*at).expect("encodes"))
    };
    let functions: Vec<(u64, Vec<u8>)> = functions.iter().map(assembled).collect();
    let constant: Vec<u64> = functions
        .iter()
        .filter(|(_, bytes)| bytes.ends_with(&DATA))
        .map(|(at, bytes)| at + (bytes.len() - DATA.len()) as u64)
        .collect();
    let mut code = Code::given(
        functions,
        BTreeMap::from([(IMPORT, import)]),
        BTreeMap::new(),
    )
    .held_to(ceilings);
    for at in constant {
        code = code.with_constant(at, DATA.to_vec());
    }
    arguments(&Reader::new(&code).read(F))
        .into_iter()
        .flat_map(|a| a.lengths.into_iter().map(move |l| (a.arg, l)))
        .collect()
}

fn read(functions: &[(u64, Build)]) -> Vec<(u8, Length)> {
    named(functions, "sceOtherTake")
}

/// A number handed on, short: the argument, its offset, the number.
type Short = (u8, i64, u64);
const NONE: [Short; 0] = [];

fn short(found: Vec<(u8, Length)>) -> Vec<Short> {
    let of = |(arg, l): (u8, Length)| (arg, l.offset, l.bytes);
    found.into_iter().map(of).collect()
}

/// What is handed on by a function that reads its argument's first byte, stores `{rdi, 0x18}` in
/// its frame at `rsp + 0x20`, does `between`, and calls [`IMPORT`] with the pair's address in rsi.
fn pair(between: Build) -> Vec<Short> {
    last(read(&[(F, &|a| framed(a, between, IMPORT))]))
}

/// What the call of [`framed`] is given, and no call before it: that has the pair in rsi alone.
fn last(mut found: Vec<(u8, Length)>) -> Vec<Short> {
    found.retain(|(_, l)| l.parameter == 1);
    short(found)
}

fn framed(a: &mut CodeAssembler, between: Build, to: u64) -> Result<(), IcedError> {
    a.sub(rsp, 0x48)?;
    a.mov(rbx, rdi)?;
    a.cmp(byte_ptr(rdi), 0)?;
    a.mov(qword_ptr(rsp + 0x20), rdi)?;
    a.mov(qword_ptr(rsp + 0x28), 0x18)?;
    between(a)?;
    a.lea(rsi, rsp + 0x20)?;
    a.xor(edi, edi)?;
    a.call(to)?;
    a.add(rsp, 0x48)?;
    a.ret()
}

const PAIR: [Short; 1] = [(0, 0, 0x18)];

/// The case the rule was made for: an immediate or a constant of the image in the pair's second
/// half; and what is said of it.
#[test]
fn a_pair_of_the_pointer_and_a_constant_is_found() {
    assert_eq!(pair(&|a| a.nop()), PAIR);
    let [(0, length)] = &read(&[(F, &|a| framed(a, &|a| a.nop(), IMPORT))])[..] else {
        panic!("one number")
    };
    // sub 4, mov 3, cmp 3, mov 5: the store of the number is at +0xf.
    assert_eq!(length.parameter, 1);
    assert_eq!((&length.set[..], length.data), (&[F + 0xf][..], None));
    assert_eq!((length.function, &length.through[..]), (F, &[][..]));

    // As compilers fill a zeroed pair: 16 bytes of the image, moved whole; or by a register.
    let loaded = |vector: bool, changed: bool, data: [u8; 16]| {
        read(&[(F, &|a| {
            let mut constant = a.create_label();
            a.sub(rsp, 0x48)?;
            a.cmp(byte_ptr(rdi), 0)?;
            if vector {
                a.movaps(xmm0, xmmword_ptr(constant))?;
                if changed {
                    a.paddd(xmm0, xmm0)?;
                }
                a.movups(xmmword_ptr(rsp + 0x28), xmm0)?;
            } else {
                a.mov(rax, qword_ptr(constant))?;
                if changed {
                    a.add(rax, rax)?;
                }
                a.mov(qword_ptr(rsp + 0x28), rax)?;
            }
            a.mov(qword_ptr(rsp + 0x20), rdi)?;
            a.lea(r9, rsp + 0x20)?;
            a.call(IMPORT)?;
            a.add(rsp, 0x48)?;
            a.ret()?;
            a.set_label(&mut constant)?;
            a.db(&data)
        })])
    };
    for vector in [true, false] {
        let found = loaded(vector, false, DATA);
        assert_eq!(short(found.clone()), PAIR);
        let length = &found[0].1;
        assert_eq!(length.set, [F + 7, F + 0xe]);
        assert_eq!((length.parameter, length.data.is_some()), (5, true));
        // The same from where nothing says the bytes are constant.
        let mut elsewhere = DATA;
        elsewhere[15] = 1;
        assert_eq!(short(loaded(vector, false, elsewhere)), NONE);
        // Another number by the time it is stored.
        let changed = short(loaded(vector, true, DATA));
        assert!(!changed.contains(&PAIR[0]), "{changed:?}");
    }
}

/// Where the file `raw` holds the byte at `address`.
fn file_at(raw: &[u8], address: u64) -> usize {
    let word = |i: usize| u64::from_le_bytes(raw[i..i + 8].try_into().expect("8 bytes"));
    let phoff = word(0x20) as usize;
    (0..usize::from(raw[0x38]))
        .map(|i| phoff + i * 56)
        // PT_LOAD and PT_SCE_RELRO.
        .filter(|&p| matches!(raw[p..p + 4], [1, 0, 0, 0] | [0x10, 0, 0, 0x61]))
        .map(|p| (word(p + 8), word(p + 16), word(p + 32)))
        .find(|(_, vaddr, size)| (*vaddr..vaddr + size).contains(&address))
        .map(|(offset, vaddr, _)| (offset + address - vaddr) as usize)
        .expect("in the file")
}

/// A number read from the image is constant where nothing can write it: in a segment that is not
/// writable, and not in a word a relocation fills. The first value of a variable is no length, and
/// neither is what the file has in a word the loader writes. The control is the same number in the
/// same segment, in a word beside the relocated one.
#[test]
fn only_what_nothing_writes_is_a_constant_of_the_image() {
    let scratch = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let path = atlas_testkit::sce::build(&scratch, &[]).expect("tiny.c builds");
    let raw = std::fs::read(path).expect("the module");
    let image = Image::read(raw.clone()).expect("an image");
    let module = image.module();
    let filled: Vec<u64> = module.relocations.iter().map(|r| r.offset).collect();
    // What a function that loads the number at `word` hands on, the file having 0x18 there. It
    // takes the place of the module's first code.
    let start = module.segments[0].vaddr;
    let read_from = |word: u64| {
        let mut a = CodeAssembler::new(64).expect("an assembler");
        framed(
            &mut a,
            &|a| {
                let at = MemoryOperand::with_base_displ(Register::RIP, word as i64);
                let load = iced_x86::Code::Mov_r64_rm64;
                a.add_instruction(Instruction::with2(load, Register::RAX, at)?)?;
                a.mov(qword_ptr(rsp + 0x28), rax)
            },
            start,
        )
        .expect("assembles");
        let code = a.assemble(start).expect("encodes");
        let end = start + code.len() as u64;
        assert!(!(start..end).contains(&word));
        let mut raw = raw.clone();
        let to = file_at(&raw, start);
        raw[to..to + code.len()].copy_from_slice(&code);
        let to = file_at(&raw, word);
        raw[to..to + 8].copy_from_slice(&0x18u64.to_le_bytes());
        let image = Image::read(raw).expect("still an image");
        let code = Code::of(&image, &[(start, end)]).expect("its code");
        let found = arguments(&Reader::new(&code).read(start)).into_iter();
        let found = found.flat_map(|a| a.lengths.into_iter().map(move |l| (a.arg, l)));
        last(found.collect())
    };
    let words = |writable: bool| {
        let of = module.segments.iter();
        let of = of.filter(move |s| s.writable == writable && !s.executable);
        // Whole words of the file alone.
        of.flat_map(|s| (0..s.data.len() as u64 / 8).map(|n| s.vaddr + n * 8))
    };
    let relocated = words(false)
        .find(|w| filled.contains(w))
        .expect("a word a relocation fills");
    let beside = words(false)
        .find(|w| filled.iter().all(|f| f.abs_diff(*w) >= 8))
        .expect("one that none fills");
    let variable = words(true).rfind(|w| !filled.contains(w));
    let variable = variable.expect("a variable");
    assert_eq!(read_from(beside), PAIR);
    assert_eq!(read_from(relocated), NONE);
    assert_eq!(read_from(variable), NONE);
}

/// The pair's address is what the call must be given: not the address of something beside it, nor
/// that of an object the pair is a part of, nor an address of another pair.
#[test]
fn a_pair_whose_address_is_not_passed_on_is_none() {
    let passed = |lea: Build| {
        short(read(&[(F, &|a| {
            a.sub(rsp, 0x48)?;
            a.cmp(byte_ptr(rdi), 0)?;
            a.mov(qword_ptr(rsp + 0x20), rdi)?;
            a.mov(qword_ptr(rsp + 0x28), 0x18)?;
            a.xor(edi, edi)?;
            lea(a)?;
            a.call(IMPORT)?;
            a.add(rsp, 0x48)?;
            a.ret()
        })]))
    };
    assert_eq!(passed(&|a| a.lea(rsi, rsp + 0x20)), PAIR);
    assert_eq!(passed(&|a| a.lea(rsi, rsp + 0x28)), NONE);
    assert_eq!(passed(&|a| a.lea(rsi, rsp + 0x18)), NONE);
    assert_eq!(passed(&|a| a.xor(esi, esi)), NONE);
    // The low half of its address is no address.
    assert_eq!(
        passed(&|a| {
            a.lea(rsi, rsp + 0x20)?;
            a.mov(esi, esi)
        }),
        NONE
    );
    // In a register no call passes an argument in.
    assert_eq!(passed(&|a| a.lea(rbx, rsp + 0x20)), NONE);
    // A jump out of the function leaves its frame behind, and the pair in it.
    let below = |call: bool| {
        short(read(&[(F, &|a| {
            a.cmp(byte_ptr(rdi), 0)?;
            a.mov(qword_ptr(rsp - 0x20), rdi)?;
            a.mov(qword_ptr(rsp - 0x18), 0x18)?;
            a.lea(rsi, rsp - 0x20)?;
            a.xor(edi, edi)?;
            if call {
                a.call(IMPORT)?;
                a.ret()
            } else {
                a.jmp(IMPORT)
            }
        })]))
    };
    assert_eq!((below(true), below(false)), (PAIR.to_vec(), vec![]));
}

/// The number goes with the pointer that is in its own pair, and with no other; and with where that
/// points.
#[test]
fn the_number_is_of_its_own_pointer() {
    let of = |pointer: Build| {
        short(read(&[(F, &|a| {
            a.sub(rsp, 0x48)?;
            a.cmp(byte_ptr(rdi), 0)?;
            a.cmp(byte_ptr(rsi), 0)?;
            pointer(a)?;
            a.mov(qword_ptr(rsp + 0x28), 0x18)?;
            a.lea(rdi, rsp + 0x20)?;
            a.xor(esi, esi)?;
            a.call(IMPORT)?;
            a.add(rsp, 0x48)?;
            a.ret()
        })]))
    };
    assert_eq!(of(&|a| a.mov(qword_ptr(rsp + 0x20), rdi)), PAIR);
    assert_eq!(of(&|a| a.mov(qword_ptr(rsp + 0x20), rsi)), [(1, 0, 0x18)]);
    assert_eq!(
        of(&|a| {
            a.lea(rax, rdi + 8)?;
            a.mov(qword_ptr(rsp + 0x20), rax)
        }),
        [(0, 8, 0x18)]
    );
    // What the argument points at is another object.
    assert_eq!(
        of(&|a| {
            a.mov(rax, qword_ptr(rdi))?;
            a.mov(qword_ptr(rsp + 0x20), rax)
        }),
        NONE
    );
    // Half of the pointer.
    assert_eq!(of(&|a| a.mov(dword_ptr(rsp + 0x20), edi)), NONE);
    // The pointer elsewhere in the frame, not in the pair.
    assert_eq!(of(&|a| a.mov(qword_ptr(rsp + 0x38), rdi)), NONE);
}

/// Another store between the pair's own and the call takes it, in whole or in part, however it is
/// made; one that is beside it does not.
#[test]
fn a_pair_overwritten_before_the_call_is_none() {
    // Beside it, on both sides.
    assert_eq!(pair(&|a| a.mov(qword_ptr(rsp + 0x18), 1)), PAIR);
    assert_eq!(pair(&|a| a.mov(qword_ptr(rsp + 0x30), 1)), PAIR);
    // The number's low byte, its high half, the pointer's last byte, all of it.
    assert_eq!(pair(&|a| a.mov(byte_ptr(rsp + 0x28), 1)), NONE);
    assert_eq!(pair(&|a| a.mov(byte_ptr(rsp + 0x27), 1)), NONE);
    assert_eq!(pair(&|a| a.movups(xmmword_ptr(rsp + 0x20), xmm3)), NONE);
    assert_eq!(pair(&|a| a.mov(qword_ptr(rsp + 0x28), rdx)), NONE);
    // Another constant: that one, and not the first.
    assert_eq!(
        pair(&|a| a.mov(qword_ptr(rsp + 0x28), 0x20)),
        [(0, 0, 0x20)]
    );
    // Changed where it is.
    assert_eq!(pair(&|a| a.add(qword_ptr(rsp + 0x28), 8)), NONE);
}

/// On one way of two is as much as on every way: the ways must bring the same.
#[test]
fn ways_that_meet_must_agree() {
    let either = |on_one: Build| {
        pair(&|a| {
            let mut over = a.create_label();
            a.test(edx, edx)?;
            a.je(over)?;
            on_one(a)?;
            a.set_label(&mut over)?;
            a.nop()
        })
    };
    assert_eq!(either(&|a| a.nop()), PAIR);
    assert_eq!(either(&|a| a.mov(qword_ptr(rsp + 0x28), 0x20)), NONE);
    assert_eq!(either(&|a| a.mov(qword_ptr(rsp + 0x20), rdx)), NONE);
    // A conditional move's store of the same number is a store of either.
    let selected = |other: i32| {
        pair(&|a| {
            a.mov(eax, 0x18)?;
            a.mov(r10d, other)?;
            a.test(edx, edx)?;
            a.cmove(rax, r10)?;
            a.mov(qword_ptr(rsp + 0x28), rax)
        })
    };
    assert_eq!(selected(0x20), NONE);

    // The address that is given to the call may be 0 on one way: no pair is handed on there.
    let given = |on_one: Build| {
        short(read(&[(F, &|a| {
            let mut over = a.create_label();
            a.sub(rsp, 0x48)?;
            a.cmp(byte_ptr(rdi), 0)?;
            a.mov(qword_ptr(rsp + 0x20), rdi)?;
            a.mov(qword_ptr(rsp + 0x28), 0x18)?;
            a.lea(r9, rsp + 0x20)?;
            a.test(rdx, rdx)?;
            a.jne(over)?;
            on_one(a)?;
            a.set_label(&mut over)?;
            a.call(IMPORT)?;
            a.add(rsp, 0x48)?;
            a.ret()
        })]))
    };
    assert_eq!(given(&|a| a.xor(r9d, r9d)), PAIR);
    assert_eq!(given(&|a| a.mov(r9d, 8)), NONE);
    assert_eq!(given(&|a| a.lea(r9, rsp + 0x30)), NONE);
    assert_eq!(given(&|a| a.mov(r9, rdx)), NONE);
}

/// A store through a pointer that may be the pair's address, and a call that was given an address
/// at or below it, may write it; a store through the argument, and a call without one, may not.
#[test]
fn a_pair_another_may_write_is_none() {
    // The address of the pair, or of an object before it that may reach it, given to a call.
    let called = |lea: Build, to: u64| {
        let f: Build = &|a| {
            framed(
                a,
                &|a| {
                    lea(a)?;
                    a.xor(esi, esi)?;
                    a.xor(edx, edx)?;
                    a.call(to)?;
                    a.nop()
                },
                IMPORT,
            )
        };
        last(read(&[(F, f), (G, &|a| a.ret())]))
    };
    assert_eq!(called(&|a| a.xor(edi, edi), IMPORT), PAIR);
    assert_eq!(called(&|a| a.lea(rdi, rsp + 0x30), IMPORT), PAIR);
    for to in [IMPORT, G] {
        assert_eq!(called(&|a| a.lea(rdi, rsp + 0x20), to), NONE);
        assert_eq!(called(&|a| a.lea(rdi, rsp + 0x10), to), NONE);
        // One passed in the pair's place by way of memory.
        assert_eq!(
            called(
                &|a| {
                    a.lea(rax, rsp + 0x10)?;
                    a.mov(qword_ptr(rsp + 0x38), rax)?;
                    a.lea(rdi, rsp + 0x38)
                },
                to
            ),
            NONE
        );
    }
    // A pointer the function made of nothing known, once an address of the frame went out.
    let through = |out: Build| {
        pair(&|a| {
            out(a)?;
            a.mov(rax, qword_ptr(rbx + 0x40))?;
            a.mov(dword_ptr(rax), 1)
        })
    };
    assert_eq!(through(&|a| a.nop()), PAIR);
    assert_eq!(
        through(&|a| {
            a.lea(rcx, rsp + 0x20)?;
            a.mov(qword_ptr(rbx + 0x40), rcx)
        }),
        NONE
    );
    // Through the frame itself, at a place not known.
    assert_eq!(pair(&|a| a.mov(dword_ptr(rbx + rdx * 4), 1)), PAIR);
    assert_eq!(pair(&|a| a.mov(dword_ptr(rsp + rdx * 4), 1)), NONE);
}

/// An indirect call is one that may write what it can reach, and one the pair may go to.
#[test]
fn an_indirect_call_is_a_call() {
    let before = |lea: Build| {
        pair(&|a| {
            lea(a)?;
            a.call(qword_ptr(rbx + 0x10))
        })
    };
    assert_eq!(before(&|a| a.xor(edi, edi)), PAIR);
    assert_eq!(before(&|a| a.lea(rdi, rsp + 0x20)), NONE);
    let to = read(&[(F, &|a| {
        a.sub(rsp, 0x48)?;
        a.mov(rbx, qword_ptr(rdi))?;
        a.mov(qword_ptr(rsp + 0x20), rdi)?;
        a.mov(qword_ptr(rsp + 0x28), 0x18)?;
        a.lea(rsi, rsp + 0x20)?;
        a.call(qword_ptr(rbx + 0x10))?;
        a.add(rsp, 0x48)?;
        a.ret()
    })]);
    assert_eq!(short(to), PAIR);
}

/// A pair is handed to each call on its own: the number of the one is not that of the other.
#[test]
fn each_call_has_its_own_pair() {
    let found = read(&[(F, &|a| {
        a.sub(rsp, 0x48)?;
        a.mov(rbx, rdi)?;
        a.cmp(byte_ptr(rdi), 0)?;
        a.mov(qword_ptr(rsp + 0x20), rdi)?;
        a.mov(qword_ptr(rsp + 0x28), 0x18)?;
        a.lea(rsi, rsp + 0x20)?;
        a.call(IMPORT)?;
        a.mov(qword_ptr(rsp + 0x20), rbx)?;
        a.mov(qword_ptr(rsp + 0x28), 0x30)?;
        a.lea(rsi, rsp + 0x20)?;
        a.call(IMPORT)?;
        a.add(rsp, 0x48)?;
        a.ret()
    })]);
    let calls: Vec<(u64, u64)> = found.iter().map(|(_, l)| (l.bytes, l.at)).collect();
    assert_eq!(calls.len(), 2);
    assert_eq!((calls[0].0, calls[1].0), (0x18, 0x30));
    assert!(calls[0].1 < calls[1].1);
}

/// An address that a loop moves on is at no one offset, so the number that goes with it in every turn is
/// not listed as the first element's. The control is the same loop with the pointer left where it is.
#[test]
fn a_pointer_a_loop_moves_has_no_number() {
    let looped = |step: i32| {
        short(read(&[(F, &|a| {
            let mut again = a.create_label();
            a.sub(rsp, 0x48)?;
            a.mov(rbx, rdi)?;
            a.cmp(byte_ptr(rdi), 0)?;
            a.xor(ebp, ebp)?;
            a.set_label(&mut again)?;
            a.lea(rax, rbx + rbp)?;
            a.mov(qword_ptr(rsp + 0x20), rax)?;
            a.mov(qword_ptr(rsp + 0x28), 0x18)?;
            a.lea(rsi, rsp + 0x20)?;
            a.xor(edi, edi)?;
            a.call(IMPORT)?;
            a.add(rbp, step)?;
            a.cmp(rbp, 0x48)?;
            a.jne(again)?;
            a.add(rsp, 0x48)?;
            a.ret()
        })]))
    };
    assert_eq!(looped(0), PAIR);
    assert_eq!(looped(0x18), NONE);
}

/// A number in another argument register is not listed, whatever it is: a true length looks like the
/// rest. The two shapes a library has: the size given to an allocator while the pointer is only left
/// over in the register it came in, and an operation's code beside the pointer it works on. The
/// control is the same number in a pair.
#[test]
fn a_number_in_another_register_is_none() {
    let beside = |before: Build| {
        short(read(&[(F, &|a| {
            a.push(rbx)?;
            a.cmp(byte_ptr(rdi), 0)?;
            a.cmp(byte_ptr(rdx), 0)?;
            before(a)?;
            a.call(IMPORT)?;
            a.pop(rbx)?;
            a.ret()
        })]))
    };
    let allocated = beside(&|a| {
        a.mov(edi, 0x78)?;
        a.mov(rbx, rdx)
    });
    assert_eq!(allocated, NONE);
    assert_eq!(beside(&|a| a.mov(esi, 0x16)), NONE);
    // A register written for the function's own use between them changes nothing.
    let guarded = beside(&|a| {
        a.mov(rax, qword_ptr(rdx))?;
        a.mov(edi, 0x78)
    });
    assert_eq!(guarded, NONE);
    assert_eq!(
        pair(&|a| a.mov(qword_ptr(rsp + 0x28), 0x78)),
        [(0, 0, 0x78)]
    );
}

/// The number is all 8 bytes of the pair's second half, from 1 to 16 MiB.
#[test]
fn a_number_is_known_whole_and_no_longer_than_a_length() {
    // Nothing is left of the pair's own number: each of these stores another.
    let of = |number: Build| {
        pair(&|a| {
            a.mov(qword_ptr(rsp + 0x28), rdx)?;
            number(a)
        })
    };
    assert_eq!(of(&|a| a.nop()), NONE);
    assert_eq!(of(&|a| a.mov(qword_ptr(rsp + 0x28), 0x18)), PAIR);
    assert_eq!(of(&|a| a.mov(dword_ptr(rsp + 0x28), 0x18)), NONE);
    let register = |whole: bool| {
        of(&|a| {
            a.mov(eax, 0x18)?;
            if whole {
                a.mov(qword_ptr(rsp + 0x28), rax)
            } else {
                a.mov(dword_ptr(rsp + 0x28), eax)
            }
        })
    };
    assert_eq!((register(true), register(false)), (PAIR.to_vec(), vec![]));
    assert_eq!(
        of(&|a| {
            a.mov(dword_ptr(rsp + 0x28), 0x18)?;
            a.mov(dword_ptr(rsp + 0x2c), 3)
        }),
        NONE
    );
    let most = 1 << 24;
    let number = |n: i32| of(&|a| a.mov(qword_ptr(rsp + 0x28), n));
    assert_eq!(number(most), [(0, 0, 1 << 24)]);
    assert_eq!(number(most + 1), NONE);
    assert_eq!(number(0), NONE);
    assert_eq!(number(-1), NONE);
}

/// What a vector register holds is a constant only where every way loads the same, and not behind a
/// call.
#[test]
fn a_vector_register_holds_what_every_way_loads() {
    let stored = |between: &dyn Fn(&mut CodeAssembler, CodeLabel) -> Result<(), IcedError>| {
        last(read(&[(F, &|a| {
            let mut constant = a.create_label();
            framed(
                a,
                &|a| {
                    a.mov(qword_ptr(rsp + 0x28), rdx)?;
                    a.movaps(xmm0, xmmword_ptr(constant))?;
                    between(a, constant)?;
                    a.movups(xmmword_ptr(rsp + 0x28), xmm0)
                },
                IMPORT,
            )?;
            a.set_label(&mut constant)?;
            a.db(&DATA)
        })]))
    };
    assert_eq!(stored(&|a, _| a.nop()), PAIR);
    // Loaded anew on one way, from the same place: another instruction sets it there. Either way
    // may be the one read first.
    for first in [true, false] {
        let joined = stored(&|a, _| {
            let mut one = a.create_label();
            let mut met = a.create_label();
            a.test(edx, edx)?;
            a.je(one)?;
            if first {
                a.movaps(xmm0, xmm1)?;
            }
            a.jmp(met)?;
            a.set_label(&mut one)?;
            if !first {
                a.movaps(xmm0, xmm1)?;
            }
            a.nop()?;
            a.set_label(&mut met)?;
            a.nop()
        });
        assert_eq!(joined, NONE, "{first}");
    }
    let called = stored(&|a, _| {
        a.xor(edi, edi)?;
        a.xor(esi, esi)?;
        a.xor(edx, edx)?;
        a.call(G)
    });
    assert_eq!(called, NONE);
    // The control: the same call before the load.
    let loaded_after = stored(&|a, constant| {
        a.xor(edi, edi)?;
        a.xor(esi, esi)?;
        a.xor(edx, edx)?;
        a.call(G)?;
        a.movaps(xmm0, xmmword_ptr(constant))
    });
    assert_eq!(loaded_after, PAIR);
}

/// An address that went out on one way of two may be written through on both.
#[test]
fn an_address_out_on_one_way_is_out() {
    let through = |out: bool, first: bool| {
        pair(&|a| {
            let mut one = a.create_label();
            let mut met = a.create_label();
            a.lea(rcx, rsp + 0x20)?;
            a.test(edx, edx)?;
            a.je(one)?;
            if out && first {
                a.mov(qword_ptr(rbx + 0x40), rcx)?;
            }
            a.jmp(met)?;
            a.set_label(&mut one)?;
            if out && !first {
                a.mov(qword_ptr(rbx + 0x40), rcx)?;
            }
            a.nop()?;
            a.set_label(&mut met)?;
            a.mov(rax, qword_ptr(rbx + 0x40))?;
            a.mov(dword_ptr(rax), 1)
        })
    };
    for first in [true, false] {
        assert_eq!(through(false, first), PAIR);
        assert_eq!(through(true, first), NONE, "{first}");
    }
}

/// A string instruction of an unknown count goes on to the end, upward; behind `std` nothing is said.
#[test]
fn a_fill_of_an_unknown_count_takes_all_above_it() {
    let filled = |to: i32, down: bool, count: Option<u32>| {
        pair(&|a| {
            a.lea(rdi, rsp + to)?;
            a.xor(eax, eax)?;
            match count {
                Some(n) => a.mov(ecx, n)?,
                None => a.mov(ecx, dword_ptr(rbx))?,
            }
            if down {
                a.std()?;
            }
            a.rep().stosq()?;
            a.cld()
        })
    };
    assert_eq!(filled(0x10, false, Some(2)), PAIR);
    assert_eq!(filled(0x10, false, Some(3)), NONE);
    assert_eq!(filled(0x10, false, None), NONE);
    assert_eq!(filled(0x30, false, None), PAIR);
    assert_eq!(filled(0x30, true, None), NONE);
}

/// A pair's address in a register the import does not take is handed to nobody.
#[test]
fn a_pair_past_the_import_s_ceiling_is_none() {
    let held = |most: Option<u64>| {
        let (method, assumes) = (ceiling::METHOD, ceiling::ASSUMES);
        let nid = atlas_shared::nid("sceOtherTake");
        let mut ceilings = Ceilings::default();
        if let Some(most) = most {
            let doc = json!({
                "image": {"firmware": "11.00"},
                "methods": {method: "how", assumes: "that"},
                "functions": {nid: {
                    "variadic": {"value": false},
                    "arity": {"ceiling": {"value": most, "method": method, "assumes": assumes,
                                          "callers": ["libSceCaller.sprx:fn_10:0x20"]}},
                }},
            });
            ceilings.add("libSceOther", &doc, "11.00");
        }
        let f: Build = &|a| framed(a, &|a| a.nop(), IMPORT);
        last(held_to(&[(F, f)], "sceOtherTake", ceilings))
    };
    assert_eq!((held(None), held(Some(2))), (PAIR.to_vec(), PAIR.to_vec()));
    assert_eq!(held(Some(1)), NONE);
}

/// A callee's is its caller's where the caller's pointer goes in: counted from there, by the call,
/// and with the caller's own instruction where the number is the caller's.
#[test]
fn a_callee_s_number_is_counted_from_the_caller_s_argument() {
    let g: Build = &|a| framed(a, &|a| a.nop(), IMPORT);
    let by = |before: Build| {
        read(&[
            (F, &|a| {
                a.cmp(byte_ptr(rdi), 0)?;
                before(a)?;
                a.jmp(G)
            }),
            (G, g),
        ])
    };
    let [(0, whole)] = &by(&|a| a.nop())[..] else {
        panic!("one number")
    };
    assert_eq!((whole.offset, whole.function), (0, G));
    assert_eq!(whole.through, [F + 4]);
    // By a jump taken on a condition as well.
    let conditional = read(&[
        (F, &|a| {
            a.cmp(byte_ptr(rdi), 0)?;
            a.je(G)?;
            a.ret()
        }),
        (G, g),
    ]);
    assert_eq!(short(conditional), PAIR);
    let shifted = by(&|a| a.add(rdi, 0x10));
    assert_eq!(short(shifted), [(0, 0x10, 0x18)]);
    assert_eq!(short(by(&|a| a.mov(rdi, qword_ptr(rdi)))), NONE);

    // The number from the caller, put in the pair by the callee.
    let made: Build = &|a| {
        a.sub(rsp, 0x48)?;
        a.cmp(byte_ptr(rdi), 0)?;
        a.mov(qword_ptr(rsp + 0x20), rdi)?;
        a.mov(qword_ptr(rsp + 0x28), rsi)?;
        a.lea(rdi, rsp + 0x20)?;
        a.xor(esi, esi)?;
        a.call(H)?;
        a.add(rsp, 0x48)?;
        a.ret()
    };
    let given = |number: Build| {
        read(&[
            (F, &|a| {
                a.cmp(byte_ptr(rdi), 0)?;
                number(a)?;
                a.call(G)?;
                a.ret()
            }),
            (G, made),
            (H, &|a| a.ret()),
        ])
    };
    let found = given(&|a| a.mov(esi, 0x18));
    let [(0, pair)] = &found[..] else {
        panic!("one pair: {found:?}")
    };
    assert_eq!((pair.bytes, pair.function), (0x18, G));
    assert!(pair.set.contains(&(F + 3)), "{:x?}", pair.set);
    // The caller has no number either: it is its own caller's.
    assert_eq!(short(given(&|a| a.nop())), NONE);
}
