// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The reading of the code behind the `reach` kind (atl-107.87), over functions assembled here:
//! what it says is reached through an argument, and for each way it could say something false,
//! that it does not, with the control where the same code with that taken away is read. The last
//! part shows what happens at the edge of each thing the reading assumes
//! (`reach::file::ASSUMES`). Every value is invented.

use std::collections::BTreeMap;

use atlas_format::reach::{Argument, Direction};
use atlas_measure::reach::file::arguments;
use atlas_measure::reach::walk::MAX_VARIANTS;
use atlas_measure::reach::{ceiling, Ceilings, Code, Reader};
use iced_x86::code_asm::*;
use serde_json::json;

/// Where the functions of a case start, and the PLT entry of their import.
const F: u64 = 0x1000;
const G: u64 = 0x4000;
const H: u64 = 0x5000;
const IMPORT: u64 = 0x9000;
/// The GOT slot of the same import.
const SLOT: u64 = 0x9100;

type Build<'a> = &'a dyn Fn(&mut CodeAssembler) -> Result<(), iced_x86::IcedError>;

fn assembled(at: u64, build: Build) -> Vec<u8> {
    let mut a = CodeAssembler::new(64).expect("an assembler");
    build(&mut a).expect("assembles");
    a.assemble(at).expect("encodes")
}

fn code(functions: &[(u64, Build)]) -> Code {
    let imported = ("AAAAAAAAAAA".to_string(), Some("libSceOther".to_string()));
    Code::given(
        functions.iter().map(|(at, b)| (*at, assembled(*at, *b))),
        BTreeMap::from([(IMPORT, imported.clone())]),
        BTreeMap::from([(SLOT, imported)]),
    )
}

/// What the function at [`F`] reaches through each argument.
fn read(functions: &[(u64, Build)]) -> BTreeMap<u8, Argument> {
    let code = code(functions);
    let summary = Reader::new(&code).read(F);
    let listed = arguments(&summary);
    listed.into_iter().map(|a| (a.arg, a)).collect()
}

/// An access as `(offset, width, steps)`.
type Seen = (i64, u64, Vec<u64>);

/// Each access of argument 0, and what was lost of it.
fn first(functions: &[(u64, Build)]) -> (Vec<Seen>, Vec<String>) {
    let code = code(functions);
    let summary = Reader::new(&code).read(F);
    let lost = summary.lost[0].iter().map(|w| w.to_string()).collect();
    let accesses = arguments(&summary)
        .into_iter()
        .filter(|a| a.arg == 0)
        .flat_map(|a| a.accesses)
        .map(|a| (a.offset, a.width, a.steps))
        .collect();
    (accesses, lost)
}

fn exact(offset: i64, width: u64) -> Seen {
    (offset, width, Vec::new())
}

const NOTHING: Vec<String> = Vec::new();

/// Accesses in the function and in the one it calls, counted from the export's argument, with the
/// calls on the way; a call twice at one offset is one access, by the first.
#[test]
fn an_access_is_counted_from_the_argument_through_every_call() {
    let f: Build = &|a| {
        a.push(rbx)?;
        a.mov(rbx, rdi)?;
        a.mov(eax, dword_ptr(rsi + 12))?;
        a.lea(rdi, rbx + 0x10)?;
        a.call(G)?;
        a.lea(rdi, rbx + 0x10)?;
        a.call(G)?;
        a.lea(rdi, rbx + 0x20)?;
        a.call(G)?;
        a.add(dword_ptr(rbx + 4), 1)?;
        a.pop(rbx)?;
        a.ret()
    };
    let g: Build = &|a| {
        a.mov(word_ptr(rdi + 2), ax)?;
        a.jmp(H)
    };
    let h: Build = &|a| {
        a.mov(qword_ptr(rdi + 8), rax)?;
        a.ret()
    };
    let read = read(&[(F, f), (G, g), (H, h)]);
    let calls = [0x100b, 0x1014, 0x101d];
    let jump = 0x4004;
    let seen: Vec<_> = read[&0]
        .accesses
        .iter()
        .map(|a| (a.offset, a.width, a.access, a.function, a.through.clone()))
        .collect();
    assert_eq!(
        seen,
        [
            (4, 4, Direction::Read, F, vec![]),
            (4, 4, Direction::Write, F, vec![]),
            (0x12, 2, Direction::Write, G, vec![calls[0]]),
            (0x18, 8, Direction::Write, H, vec![calls[0], jump]),
            (0x22, 2, Direction::Write, G, vec![calls[2]]),
            (0x28, 8, Direction::Write, H, vec![calls[2], jump]),
        ]
    );
    assert!(read[&0].is_whole(), "{:?}", read[&0].lost);
    assert_eq!(read[&1].accesses[0].offset, 12);
    assert_eq!(read.len(), 2);
}

/// One of two objects, or one of two places of one.
#[test]
fn a_join_of_two_objects_is_neither() {
    let of = |second: bool| {
        first(&[(F, &move |a| {
            a.lea(rax, rdi + 8)?;
            a.test(edx, edx)?;
            if second {
                a.cmove(rax, rsi)?;
            } else {
                a.cmove(rax, rdi)?;
            }
            a.mov(dword_ptr(rax), 1)?;
            a.ret()
        })])
    };
    assert_eq!(of(true), (vec![], vec!["unknown-pointer".to_string()]));
    // The control: the same pointer moved, a step apart.
    assert_eq!(of(false), (vec![(8, 4, vec![8])], NOTHING));
    // By two ways to one instruction, as by a conditional move.
    let ways = first(&[(F, &|a| {
        let mut other = a.create_label();
        a.test(edx, edx)?;
        a.je(other)?;
        a.mov(rdi, rsi)?;
        a.set_label(&mut other)?;
        a.mov(dword_ptr(rdi), 1)?;
        a.ret()
    })]);
    assert_eq!(ways, (vec![], vec!["unknown-pointer".to_string()]));
}

#[test]
fn a_pointer_changed_by_an_unknown_amount_reaches_nowhere_known() {
    let of = |scale: u32| {
        first(&[(F, &move |a| {
            a.mov(rax, qword_ptr(rdx))?;
            a.shl(rax, scale)?;
            a.add(rdi, rax)?;
            a.mov(dword_ptr(rdi + 4), 1)?;
            a.ret()
        })])
    };
    let any = first(&[(F, &|a| {
        a.add(rdi, qword_ptr(rdx))?;
        a.mov(dword_ptr(rdi + 4), 1)?;
        a.ret()
    })]);
    assert_eq!(any, (vec![], vec!["unknown-index".to_string()]));
    // The control: an index of elements of 16 bytes.
    assert_eq!(of(4), (vec![(4, 4, vec![16])], NOTHING));
    // An index masked in place is an amount too, and the pointer's own low bits cleared.
    let aligned = first(&[(F, &|a| {
        a.and(rdi, -16)?;
        a.mov(dword_ptr(rdi + 4), 1)?;
        a.ret()
    })]);
    assert_eq!(aligned, (vec![], vec!["unknown-pointer".to_string()]));
}

/// The pointer spilled to the stack, and the slot written again.
#[test]
fn a_spilled_pointer_overwritten_in_part_is_none() {
    let of = |at: i32, index: bool| {
        first(&[(F, &move |a| {
            a.sub(rsp, 0x28)?;
            a.mov(qword_ptr(rsp + 8), rdi)?;
            if index {
                a.mov(byte_ptr(rsp + rcx * 8 + at), 0)?;
            } else {
                a.mov(byte_ptr(rsp + at), 0)?;
            }
            a.mov(rax, qword_ptr(rsp + 8))?;
            a.mov(dword_ptr(rax + 4), 1)?;
            a.add(rsp, 0x28)?;
            a.ret()
        })])
        .0
    };
    assert_eq!(of(10, false), []);
    assert_eq!(of(15, false), []);
    assert_eq!(of(0x18, true), []);
    // The controls: the bytes beside it.
    assert_eq!(of(7, false), [exact(4, 4)]);
    assert_eq!(of(16, false), [exact(4, 4)]);
}

/// A slot of an aligned stack, written through the other base.
#[test]
fn a_write_from_the_frame_pointer_that_may_cover_an_aligned_slot_takes_it() {
    let of = |at: i32| {
        first(&[(F, &move |a| {
            a.push(rbp)?;
            a.mov(rbp, rsp)?;
            a.and(rsp, -32)?;
            a.sub(rsp, 0x40)?;
            a.mov(qword_ptr(rsp + 8), rdi)?;
            a.mov(dword_ptr(rbp + at), 0)?;
            a.mov(rax, qword_ptr(rsp + 8))?;
            a.mov(dword_ptr(rax + 4), 1)?;
            a.leave()?;
            a.ret()
        })])
    };
    // The aligned base is at most 31 bytes below: the slot from -0x57 to -0x38 of rbp, 8 bytes.
    assert_eq!(of(-0x40).0, []);
    assert_eq!(of(-0x31).0, []);
    assert_eq!(of(-0x30), (vec![exact(4, 4)], NOTHING));
}

/// A function on the way to its own call, straight or through another, whichever is read first.
#[test]
fn a_ring_of_calls_is_not_followed() {
    let to = |target: u64, field: i32| {
        move |a: &mut CodeAssembler| {
            a.mov(dword_ptr(rdi + field), 1)?;
            a.add(rdi, 8)?;
            a.call(target)?;
            a.ret()
        }
    };
    let recursion = vec!["recursion".to_string()];
    assert_eq!(
        first(&[(F, &to(F, 4))]),
        (vec![exact(4, 4)], recursion.clone())
    );
    let ring: [(u64, Build); 2] = [(F, &to(G, 4)), (G, &to(F, 16))];
    assert_eq!(first(&ring), (vec![exact(4, 4)], recursion));
    let code = code(&ring);
    let alone = arguments(&Reader::new(&code).read(G));
    let mut after = Reader::new(&code);
    after.read(F);
    assert_eq!(arguments(&after.read(G)), alone);
    // The control: the same two with no way back.
    let end: Build = &|a| {
        a.mov(dword_ptr(rdi + 16), 1)?;
        a.ret()
    };
    assert_eq!(
        first(&[(F, &to(G, 4)), (G, end)]),
        (vec![exact(4, 4), exact(24, 4)], NOTHING)
    );
}

/// A callee that writes one place for zero in esi and another for anything else.
fn by_mode(a: &mut CodeAssembler) -> Result<(), iced_x86::IcedError> {
    let mut other = a.create_label();
    a.sub(rsp, 0x18)?;
    a.mov(dword_ptr(rsp + 4), esi)?;
    a.xor(esi, esi)?;
    a.cmp(dword_ptr(rsp + 4), 0)?;
    a.jne(other)?;
    a.mov(dword_ptr(rdi + 0x20), 1)?;
    a.add(rsp, 0x18)?;
    a.ret()?;
    a.set_label(&mut other)?;
    a.mov(dword_ptr(rdi + 0x60), 1)?;
    a.add(rsp, 0x18)?;
    a.ret()
}

/// The callee reached with two different constants: each call reaches what its own decides.
#[test]
fn a_callee_is_read_for_the_constants_of_each_call() {
    let modes = |modes: &'static [Option<i32>]| {
        let f = move |a: &mut CodeAssembler| {
            a.push(rbx)?;
            a.mov(rbx, rdi)?;
            for mode in modes {
                a.mov(rdi, rbx)?;
                match mode {
                    Some(m) => a.mov(esi, *m)?,
                    None => a.mov(esi, dword_ptr(rdx))?,
                }
                a.call(G)?;
            }
            a.pop(rbx)?;
            a.ret()
        };
        let read = read(&[(F, &f), (G, &by_mode)]);
        let accesses = read[&0].accesses.iter();
        accesses
            .map(|a| (a.offset, a.through[0]))
            .collect::<Vec<_>>()
    };
    assert_eq!(modes(&[Some(0)]), [(0x20, 0x100c)]);
    assert_eq!(modes(&[Some(1)]), [(0x60, 0x100c)]);
    assert_eq!(modes(&[Some(1), Some(0)]), [(0x20, 0x1019), (0x60, 0x100c)]);
    // The control: for a mode the code does not say, both.
    assert_eq!(modes(&[None]), [(0x20, 0x1009), (0x60, 0x1009)]);
}

/// Every condition a compare of two numbers decides, held to the comparison itself.
#[test]
fn a_compare_of_two_numbers_is_decided_as_the_processor_does() {
    type Jump = fn(&mut CodeAssembler, CodeLabel) -> Result<(), iced_x86::IcedError>;
    type Holds = fn(i32, i32) -> bool;
    let jumps: [(Jump, Holds); 10] = [
        (|a, l| a.je(l), |x, y| x == y),
        (|a, l| a.jne(l), |x, y| x != y),
        (|a, l| a.jb(l), |x, y| (x as u32) < y as u32),
        (|a, l| a.jae(l), |x, y| x as u32 >= y as u32),
        (|a, l| a.jbe(l), |x, y| x as u32 <= y as u32),
        (|a, l| a.ja(l), |x, y| x as u32 > y as u32),
        (|a, l| a.jl(l), |x, y| x < y),
        (|a, l| a.jge(l), |x, y| x >= y),
        (|a, l| a.jle(l), |x, y| x <= y),
        (|a, l| a.jg(l), |x, y| x > y),
    ];
    for (n, (jump, holds)) in jumps.into_iter().enumerate() {
        for (x, y) in [(1, 1), (1, 2), (2, 1), (-1, 1), (1, -1), (i32::MIN, 1)] {
            let got = first(&[(F, &move |a| {
                let mut taken = a.create_label();
                a.mov(eax, x)?;
                a.cmp(eax, y)?;
                jump(a, taken)?;
                a.mov(byte_ptr(rdi), 1)?;
                a.ret()?;
                a.set_label(&mut taken)?;
                a.mov(byte_ptr(rdi + 1), 1)?;
                a.ret()
            })]);
            let want = i64::from(holds(x, y));
            assert_eq!(got.0, [exact(want, 1)], "jump {n} of {x} and {y}");
        }
    }
}

/// A call through a register: its target unread, and what a call leaves of the registers.
#[test]
fn an_indirect_call_is_named_and_leaves_no_volatile_register() {
    let of = |kept: bool| {
        first(&[(F, &move |a| {
            a.push(rbx)?;
            a.mov(rbx, rdi)?;
            a.mov(rsi, rdi)?;
            a.call(rax)?;
            a.mov(dword_ptr(if kept { rbx } else { rsi } + 4), 1)?;
            a.pop(rbx)?;
            a.ret()
        })])
    };
    let left = why(&["indirect-call", "unknown-pointer"]);
    assert_eq!(of(false), (vec![], left));
    assert_eq!(of(true), (vec![exact(4, 4)], why(&["indirect-call"])));
}

/// A system call leaves its results in rax and rdx and no volatile register as it was.
#[test]
fn a_system_call_leaves_no_volatile_register() {
    #[derive(Clone, Copy, PartialEq)]
    enum Enter {
        Syscall,
        Interrupt,
        Not,
    }
    let of = |enter: Enter, through: AsmRegister64| {
        first(&[(F, &move |a| {
            a.push(rbx)?;
            a.mov(through, rdi)?;
            a.xor(edi, edi)?;
            match enter {
                Enter::Syscall => a.syscall()?,
                Enter::Interrupt => a.int(0x44)?,
                Enter::Not => a.nop()?,
            }
            a.mov(dword_ptr(through + 4), 1)?;
            a.pop(rbx)?;
            a.ret()
        })])
    };
    for register in [rax, rcx, rdx, rsi, r8, r9, r10, r11] {
        for enter in [Enter::Syscall, Enter::Interrupt] {
            let (accesses, lost) = of(enter, register);
            assert_eq!(accesses, [], "{register:?}");
            // But what it held may be there still.
            assert!(lost.contains(&"unknown-pointer".to_string()));
        }
        assert_eq!(of(Enter::Not, register), (vec![exact(4, 4)], NOTHING));
    }
    for enter in [Enter::Syscall, Enter::Interrupt] {
        assert_eq!(of(enter, rbx), (vec![exact(4, 4)], NOTHING));
    }
    // The pointer given to the kernel is named.
    assert!(of(Enter::Syscall, rsi)
        .1
        .contains(&"system-call".to_string()));
}

/// Each other way a pointer leaves the reading is named; the control is the same without it.
#[test]
fn what_is_not_followed_is_named() {
    let lost = |f: Build| first(&[(F, f)]);
    let field = |a: &mut CodeAssembler| a.mov(dword_ptr(rdi + 4), 1);
    let cases: [(&str, Build); 7] = [
        ("stored", &|a| {
            field(a)?;
            a.mov(qword_ptr(rdx), rdi)?;
            a.ret()
        }),
        // To a slot whose address the function gives away.
        ("stored", &|a| {
            field(a)?;
            a.sub(rsp, 0x18)?;
            a.mov(qword_ptr(rsp + 8), rdi)?;
            a.lea(rdi, rsp + 8)?;
            a.call(IMPORT)?;
            a.add(rsp, 0x18)?;
            a.ret()
        }),
        ("stored", &|a| {
            field(a)?;
            a.movq(xmm0, rdi)?;
            a.ret()
        }),
        ("indirect-jump", &|a| {
            field(a)?;
            a.jmp(rax)
        }),
        // A jump to where no function starts.
        ("unread-code", &|a| {
            field(a)?;
            a.jmp(H + 1)
        }),
        ("repeat", &|a| {
            field(a)?;
            a.rep().stosb()?;
            a.ret()
        }),
        ("repeat", &|a| {
            field(a)?;
            a.mov(ecx, 64)?;
            a.repne().scasb()?;
            a.ret()
        }),
    ];
    for (why, f) in cases {
        assert_eq!(lost(f), (vec![exact(4, 4)], vec![why.to_string()]));
    }
    let control = lost(&|a| {
        field(a)?;
        a.ret()
    });
    assert_eq!(control, (vec![exact(4, 4)], NOTHING));
    // What a callee returns of what it was given is the pointer still.
    let returned = first(&[
        (F, &|a| {
            a.call(G)?;
            a.mov(dword_ptr(rax + 4), 1)?;
            a.ret()
        }),
        (G, &|a| {
            a.mov(rax, rdi)?;
            a.ret()
        }),
    ]);
    assert_eq!(returned, (vec![], vec!["unknown-pointer".to_string()]));
}

/// The pointer, or an address inside the object, given to an import is noted, through the calls to
/// it, and the argument is then not whole; neither is an access.
#[test]
fn a_pointer_handed_to_an_import_is_a_note_and_ends_the_whole() {
    let f = |handed: bool| {
        move |a: &mut CodeAssembler| {
            a.push(rbx)?;
            a.mov(rbx, rdi)?;
            a.call(G)?;
            // What a call returns in rdx may be the pointer too.
            a.xor(edx, edx)?;
            a.mov(rdi, rbx)?;
            if handed {
                a.call(IMPORT)?;
            }
            a.mov(dword_ptr(rbx + 4), 1)?;
            a.pop(rbx)?;
            a.ret()
        }
    };
    let g = |handed: bool| {
        move |a: &mut CodeAssembler| {
            a.lea(rsi, rdi + 8)?;
            a.xor(edi, edi)?;
            if handed {
                a.jmp(IMPORT)
            } else {
                a.ret()
            }
        }
    };
    let of = |first: bool, second: bool| {
        read(&[(F, &f(first)), (G, &g(second))])
            .remove(&0)
            .expect("listed")
    };
    let read = of(true, true);
    assert!(!read.is_whole() && read.lost.is_empty());
    assert_eq!(read.accesses.len(), 1);
    let named = |h: &atlas_format::reach::Handed| {
        h.nid == "AAAAAAAAAAA" && h.library.as_deref() == Some("libSceOther")
    };
    assert!(read.handed.iter().all(named));
    let handed = read.handed.iter();
    let handed: Vec<_> = handed
        .map(|h| (h.offset, h.parameter, h.at, h.function, h.through.clone()))
        .collect();
    assert_eq!(
        handed,
        [(0, 0, 0x100e, F, vec![]), (8, 1, 0x4006, G, vec![0x1004])]
    );
    // Each alone is enough, and the control: neither.
    assert_eq!(
        (of(true, false).handed.len(), of(true, false).is_whole()),
        (1, false)
    );
    assert_eq!(
        (of(false, true).handed.len(), of(false, true).is_whole()),
        (1, false)
    );
    assert!(of(false, false).is_whole());
    // Through the import's GOT slot, and through a word no import fills.
    let through = |slot: u64| {
        first_argument(&move |a| {
            a.lea(rdi, rdi + 8)?;
            let next = F + 4 + 6;
            let mut call = vec![0xff, 0x15];
            call.extend(((slot - next) as i32).to_le_bytes());
            a.db(&call)?;
            a.ret()
        })
        .expect("listed")
    };
    assert_eq!(through(SLOT).handed.len(), 1);
    assert!(through(SLOT).lost.is_empty());
    assert!(through(SLOT + 8).handed.is_empty());
    assert_eq!(through(SLOT + 8).lost, ["indirect-call".to_string()].into());
}

/// The import held to the measured ceiling `most`.
fn at_most(most: u64) -> Ceilings {
    let out = ceilings("AAAAAAAAAAA", most);
    assert_eq!(out.of(Some("libSceOther"), "AAAAAAAAAAA"), Some(most as u8));
    out
}

/// `most` as the measured ceiling of the import `nid`.
fn ceilings(nid: &str, most: u64) -> Ceilings {
    let (method, assumes) = (ceiling::METHOD, ceiling::ASSUMES);
    let mut out = Ceilings::default();
    let doc = json!({
        "image": {"firmware": "11.00"},
        "methods": {method: "how", assumes: "that"},
        "functions": {nid: {
            "variadic": {"value": false},
            "arity": {"ceiling": {"value": most, "method": method, "assumes": assumes,
                                  "callers": ["libSceCaller.sprx:fn_10:0x20"]}},
        }},
    });
    out.add("libSceOther", &doc, "11.00");
    out
}

/// Argument 0 of the function at [`F`], the import held to `most` or to nothing, and whether a call
/// was held to it.
fn held(functions: &[(u64, Build)], most: Option<u64>) -> (Argument, bool) {
    let code = code(functions).held_to(most.map(at_most).unwrap_or_default());
    let mut reader = Reader::new(&code);
    let read = arguments(&reader.read(F));
    let first = read.into_iter().find(|a| a.arg == 0).expect("listed");
    let met = reader.ceilings.get("libSceOther");
    let met = met.is_some_and(|nids| nids.get("AAAAAAAAAAA").map(|n| u64::from(*n)) == most);
    (first, met)
}

/// A register past an import's ceiling is no argument of it: what is left over there is handed to
/// nobody. The controls: the same pointer in the last register the import does take, and an import
/// with no ceiling, which may take all.
#[test]
fn an_import_takes_no_register_past_its_ceiling() {
    let registers = [rdi, rsi, rdx, rcx, r8, r9];
    for (n, register) in registers.into_iter().enumerate() {
        let n = n as u64;
        for exact in [true, false] {
            let f: Build = &|a| {
                a.push(rbx)?;
                a.mov(rbx, rdi)?;
                a.mov(dword_ptr(rbx + 4), 1)?;
                a.xor(edi, edi)?;
                a.mov(register, rbx)?;
                if !exact {
                    a.xor(register, 5)?;
                }
                a.call(IMPORT)?;
                a.pop(rbx)?;
                a.ret()
            };
            let of = |most| {
                let (read, met) = held(&[(F, f)], most);
                assert_eq!(met, most.is_some());
                let handed: Vec<u8> = read.handed.iter().map(|h| h.parameter).collect();
                (read.is_whole(), handed, read.lost.into_iter().collect())
            };
            let taken = match exact {
                true => (false, vec![n as u8], NOTHING),
                false => (false, vec![], vec!["unknown-pointer".to_string()]),
            };
            assert_eq!(of(Some(n)), (true, vec![], NOTHING), "{n}");
            if n < 5 {
                assert_eq!(of(Some(n + 1)), taken, "{n}");
            }
            assert_eq!(of(None), taken, "{n}");
        }
    }
}

/// The end of a function with a stack check: on one way to the call of `__stack_chk_fail` a register
/// still holds the pointer. That import takes no register, whatever ceiling it was measured to have.
/// The control: another import with the same ceiling keeps it, and the argument is not whole.
#[test]
fn the_failure_of_a_stack_check_is_handed_nothing() {
    let f: Build = &|a| {
        let mut fails = a.create_label();
        a.mov(dword_ptr(rsi + 4), 1)?;
        a.test(edi, edi)?;
        a.je(fails)?;
        a.xor(esi, esi)?;
        a.set_label(&mut fails)?;
        a.call(IMPORT)?;
        a.ud2()
    };
    let of = |nid: &str, most: Option<u64>| {
        let import = (nid.to_string(), Some("libSceOther".to_string()));
        let code = Code::given(
            [(F, assembled(F, f))],
            BTreeMap::from([(IMPORT, import)]),
            BTreeMap::new(),
        );
        let ceilings = most.map(|most| ceilings(nid, most)).unwrap_or_default();
        let code = code.held_to(ceilings);
        let mut reader = Reader::new(&code);
        let read = arguments(&reader.read(F));
        let second = read.into_iter().find(|a| a.arg == 1).expect("listed");
        let held = reader.ceilings.get("libSceOther");
        let held = held.and_then(|nids| nids.get(nid).copied());
        let lost: Vec<String> = second.lost.iter().cloned().collect();
        (second.is_whole(), lost, held)
    };
    for most in [Some(4), None] {
        let failure = of(ceiling::STACK_CHK_FAIL, most);
        assert_eq!(failure, (true, why(&[]), Some(0)), "{most:?}");
        let other = of("AAAAAAAAAAA", most);
        let measured = most.map(|most| most as u8);
        assert_eq!(other, (false, why(&["unknown-pointer"]), measured));
    }
}

/// Nor is what an import returns made from it, called or jumped to.
#[test]
fn what_an_import_returns_is_made_from_what_it_takes() {
    let of = |target: u64, most| {
        let f: Build = &|a| {
            a.push(rbx)?;
            a.mov(rbx, rdi)?;
            a.mov(byte_ptr(rbx + 1), 1)?;
            a.mov(rsi, rdi)?;
            a.xor(edi, edi)?;
            a.call(target)?;
            a.mov(dword_ptr(rax + 0x40), 1)?;
            a.pop(rbx)?;
            a.ret()
        };
        let (read, _) = held(&[(F, f), (G, &|a| a.jmp(IMPORT))], most);
        read.lost.contains("unknown-pointer")
    };
    for target in [IMPORT, G] {
        assert!(!of(target, Some(1)) && of(target, Some(2)) && of(target, None));
    }
}

/// What a call of code the image does not name returns may be made from the pointer it was given. The
/// control: it is given nothing of the pointer.
#[test]
fn what_code_not_named_returns_is_made_from_what_it_was_given() {
    let of = |given: bool| {
        let (_, lost) = first(&[(F, &move |a| {
            a.mov(byte_ptr(rdi + 1), 1)?;
            if !given {
                a.xor(edi, edi)?;
            }
            a.call(rsi)?;
            a.mov(dword_ptr(rax + 0x40), 1)?;
            a.ret()
        })]);
        lost
    };
    assert_eq!(why(&["indirect-call", "unknown-pointer"]), of(true));
    assert_eq!(why(&[]), of(false));
}

/// A ceiling is one of the registers an import takes, and says nothing else: a word written for the
/// call on the stack, a register a callee keeps, memory, and a function read here are as they were.
#[test]
fn a_ceiling_bounds_nothing_but_an_imports_registers() {
    let of = |build: Build, most| {
        let f: Build = &|a| {
            a.mov(byte_ptr(rdi + 1), 1)?;
            build(a)
        };
        // Takes a pointer in its second register.
        let g: Build = &|a| {
            a.mov(qword_ptr(rsi + 8), 1)?;
            a.ret()
        };
        held(&[(F, f), (G, g)], most).0
    };
    let on_the_stack: Build = &|a| {
        a.sub(rsp, 24)?;
        a.mov(qword_ptr(rsp), rdi)?;
        a.xor(edi, edi)?;
        a.call(IMPORT)?;
        a.add(rsp, 24)?;
        a.ret()
    };
    let kept: Build = &|a| {
        a.mov(rbx, rdi)?;
        a.xor(edi, edi)?;
        a.jmp(IMPORT)
    };
    let in_memory: Build = &|a| {
        a.mov(qword_ptr(rcx), rdi)?;
        a.xor(edi, edi)?;
        a.call(IMPORT)?;
        a.ret()
    };
    for (build, why) in [
        (on_the_stack, "stack"),
        (kept, "unread-code"),
        (in_memory, "stored"),
    ] {
        for most in [None, Some(0)] {
            assert_eq!(of(build, most).lost, [why.to_string()].into(), "{most:?}");
        }
    }
    let inside: Build = &|a| {
        a.mov(rsi, rdi)?;
        a.call(G)?;
        a.ret()
    };
    assert_eq!(of(inside, Some(0)).accesses.len(), 2);
}

/// Moved by an amount nothing bounds, or changed, and then given to an import.
#[test]
fn a_pointer_not_followed_to_an_import_is_lost() {
    let of = |change: Build| {
        first(&[(F, &move |a| {
            change(a)?;
            a.call(IMPORT)?;
            a.ret()
        })])
        .1
    };
    assert_eq!(of(&|a| a.add(rdi, qword_ptr(rcx))), ["unknown-index"]);
    assert_eq!(of(&|a| a.and(rdi, -16)), ["unknown-pointer"]);
    assert_eq!(of(&|a| a.add(rdi, 16)), NOTHING);
}

/// What an import, a callee read or one not read returns may be the pointer it was given.
#[test]
fn what_a_call_returns_is_made_from_what_it_was_given() {
    let of = |target: u64, given: bool, register: AsmRegister64| {
        let read = read(&[
            (F, &move |a| {
                a.push(rbx)?;
                a.mov(rbx, rdi)?;
                if !given {
                    a.xor(edi, edi)?;
                }
                a.mov(byte_ptr(rbx + 1), 1)?;
                a.call(target)?;
                a.mov(dword_ptr(register + 0x40), 1)?;
                a.pop(rbx)?;
                a.ret()
            }),
            // Ends in the import, and returns what it does.
            (G, &|a| a.jmp(IMPORT)),
            // In rdx.
            (H, &|a| {
                a.xor(eax, eax)?;
                a.mov(rdx, rdi)?;
                a.ret()
            }),
        ]);
        read[&0].lost.contains("unknown-pointer")
    };
    for register in [rax, rdx] {
        for target in [IMPORT, G] {
            assert!(of(target, true, register), "{target:#x}");
            assert!(!of(target, false, register), "{target:#x}");
        }
    }
    assert!(of(H, true, rdx) && !of(H, false, rdx));
    assert!(!of(H, true, rax));
}

/// Argument 0 of the function `f` alone, where it is listed.
fn first_argument(f: Build) -> Option<Argument> {
    read(&[(F, f)]).remove(&0)
}

/// The one byte a store repeats, whatever makes it, and none where the bytes or the ways differ.
#[test]
fn a_store_of_one_repeated_byte_is_told_from_the_rest() {
    let fill = |f: Build| {
        let read = read(&[(F, f)]);
        let accesses = &read[&0].accesses;
        assert_eq!(accesses.len(), 1, "{accesses:?}");
        (accesses[0].width, accesses[0].fill)
    };
    let store = |make: Build| {
        fill(&|a| {
            make(a)?;
            a.mov(qword_ptr(rdi), rax)?;
            a.ret()
        })
    };
    assert_eq!(store(&|a| a.xor(eax, eax)), (8, Some(0)));
    assert_eq!(store(&|a| a.mov(rax, -1i64)), (8, Some(0xff)));
    assert_eq!(
        store(&|a| a.mov(rax, 0x0101_0101_0101_0101i64)),
        (8, Some(1))
    );
    assert_eq!(store(&|a| a.mov(eax, -1)), (8, None));
    assert_eq!(store(&|a| a.mov(rax, qword_ptr(rsi))), (8, None));
    let vector = |make: Build| {
        fill(&|a| {
            make(a)?;
            a.vmovups(ymmword_ptr(rdi), ymm1)?;
            a.ret()
        })
    };
    assert_eq!(vector(&|a| a.vxorps(ymm1, ymm1, ymm1)), (32, Some(0)));
    // A copy of the low half alone.
    assert_eq!(
        vector(&|a| {
            a.xorps(xmm0, xmm0)?;
            a.movaps(xmm1, xmm0)
        }),
        (32, None)
    );
    // The newer encoding clears the whole register whatever part it names, taking it from itself or
    // from another; the older, the control, leaves the upper half as it was.
    let clears: [Build; 5] = [
        &|a| a.vxorps(xmm1, xmm1, xmm1),
        &|a| a.vxorpd(xmm1, xmm1, xmm1),
        &|a| a.vpxor(xmm1, xmm1, xmm1),
        &|a| {
            a.xorps(xmm0, xmm0)?;
            a.vmovaps(xmm1, xmm0)
        },
        &|a| {
            a.vpxor(xmm0, xmm0, xmm0)?;
            a.vmovdqa(ymm1, ymm0)
        },
    ];
    for clear in clears {
        assert_eq!(vector(clear), (32, Some(0)));
    }
    let leaves: [Build; 3] = [
        &|a| a.xorps(xmm1, xmm1),
        &|a| {
            a.vxorps(xmm0, xmm0, xmm0)?;
            a.movaps(xmm1, xmm0)
        },
        &|a| {
            a.xorps(xmm0, xmm0)?;
            a.vmovaps(ymm1, ymm0)
        },
    ];
    for leave in leaves {
        assert_eq!(vector(leave), (32, None));
    }
    // Every bit set is so of the part named alone, for above it is 0. The compare of two floats is
    // one of every bit only by the predicate that is true of any two (15), not by "equal" (0).
    let sets: [(Build, Option<u8>); 6] = [
        (&|a| a.vpcmpeqd(ymm1, ymm1, ymm1), Some(0xff)),
        (&|a| a.vpcmpeqq(ymm1, ymm1, ymm1), Some(0xff)),
        (&|a| a.vcmpps(ymm1, ymm1, ymm1, 15), Some(0xff)),
        (&|a| a.vcmpps(ymm1, ymm1, ymm1, 0), None),
        (&|a| a.vpcmpeqd(xmm1, xmm1, xmm1), None),
        (&|a| a.vpcmpeqq(xmm1, xmm1, xmm1), None),
    ];
    for (set, fill) in sets {
        assert_eq!(vector(set), (32, fill));
    }
    assert_eq!(vector(&|a| a.vxorps(ymm1, ymm1, ymm2)), (32, None));
    // A repeated store of a constant count is one of all its bytes.
    let repeated = |byte: i32| {
        fill(&move |a| {
            a.mov(eax, byte)?;
            a.mov(ecx, 6)?;
            a.rep().stosd()?;
            a.ret()
        })
    };
    assert_eq!(repeated(0), (24, Some(0)));
    assert_eq!(repeated(0x0101), (24, None));
    // A byte is no repetition.
    assert_eq!(
        fill(&|a| {
            a.mov(byte_ptr(rdi), 0)?;
            a.ret()
        }),
        (1, None)
    );
    // Two calls that store other bytes at one instruction.
    let twice = |second: i32| {
        let f = move |a: &mut CodeAssembler| {
            a.push(rbx)?;
            a.mov(rbx, rdi)?;
            a.xor(esi, esi)?;
            a.call(G)?;
            a.mov(rdi, rbx)?;
            a.mov(esi, second)?;
            a.call(G)?;
            a.pop(rbx)?;
            a.ret()
        };
        let g: Build = &|a| {
            a.mov(dword_ptr(rdi), esi)?;
            a.ret()
        };
        read(&[(F, &f), (G, g)])[&0].accesses[0].fill
    };
    assert_eq!(twice(-1), None);
    assert_eq!(twice(0), Some(0));
}

/// A size that is no power of two, as a compiler scales an index by it: the register added to
/// itself is one value, and the step the whole size. The control adds another register, whose value
/// is another.
#[test]
fn an_index_added_to_itself_is_scaled() {
    let of = |scaled: Build| {
        first(&[(F, &|a| {
            a.mov(eax, dword_ptr(rdx))?;
            a.mov(ecx, dword_ptr(rdx + 4))?;
            scaled(a)?;
            a.shl(rax, 5)?;
            a.mov(dword_ptr(rdi + rax + 0x1c), 1)?;
            a.ret()
        })])
    };
    let steps = |n: u64| (vec![(0x1c, 4, vec![n])], NOTHING);
    assert_eq!(of(&|a| a.lea(rax, rax + rax * 2)), steps(96));
    assert_eq!(of(&|a| a.lea(rax, rax + rax * 4)), steps(160));
    assert_eq!(of(&|a| a.add(rax, rax)), steps(64));
    assert_eq!(of(&|a| a.lea(rax, rax + rcx * 2)), steps(32));
    assert_eq!(of(&|a| a.add(rax, rcx)), steps(32));
}

/// Elements of one of two sizes at one offset, by which the index is scaled.
#[test]
fn an_index_scaled_by_either_of_two_sizes_keeps_both() {
    let of = |second: i32| {
        first(&[(F, &move |a| {
            a.imul_3(rax, rsi, 120)?;
            a.imul_3(rcx, rsi, second)?;
            a.test(edx, edx)?;
            a.cmove(rax, rcx)?;
            a.mov(byte_ptr(rdi + rax + 5), 1)?;
            a.ret()
        })])
        .0
    };
    assert_eq!(of(128), [(5, 1, vec![120, 128])]);
    assert_eq!(of(240), [(5, 1, vec![120])]);
}

// --- the edge of each thing assumed ----------------------------------------------------------------

/// Assumed: a callee writes at or above the address it is given. One that writes below it
/// overwrites a slot the reading still holds to be the pointer, and the access is written. A slot
/// at or above an address the function takes is never held, whatever the callee does.
#[test]
fn assumed_a_callee_writes_only_inside_the_object_it_is_given() {
    let of = |given: i32| {
        first(&[
            (F, &move |a| {
                a.sub(rsp, 0x28)?;
                a.mov(qword_ptr(rsp + 8), rdi)?;
                a.lea(rdi, rsp + given)?;
                a.call(G)?;
                a.mov(rax, qword_ptr(rsp + 8))?;
                a.mov(dword_ptr(rax + 4), 1)?;
                a.add(rsp, 0x28)?;
                a.ret()
            }),
            (G, &|a| {
                a.mov(qword_ptr(rdi - 8), 0)?;
                a.ret()
            }),
        ])
        .0
    };
    assert_eq!(of(0x10), [exact(4, 4)]);
    assert_eq!(of(8), []);
    assert_eq!(of(0), []);
}

/// Assumed: only [`MAX_VARIANTS`] of the constants a function is given are told apart. The next is
/// read for any, so an access its constant excludes is written.
#[test]
fn assumed_a_function_is_read_for_so_many_constants() {
    let of = |calls: usize| {
        let f = move |a: &mut CodeAssembler| {
            a.push(rbx)?;
            a.mov(rbx, rdi)?;
            for n in 0..calls {
                a.mov(rdi, rbx)?;
                a.mov(esi, n as i32 + 1)?;
                a.call(G)?;
            }
            a.pop(rbx)?;
            a.ret()
        };
        first(&[(F, &f), (G, &by_mode)]).0
    };
    assert_eq!(of(MAX_VARIANTS), [exact(0x60, 4)]);
    assert_eq!(of(MAX_VARIANTS + 1), [exact(0x20, 4), exact(0x60, 4)]);
}

/// Assumed: an index computed in 32 bits does not wrap. The reading says a multiple of 24 where a
/// product past 32 bits would be none; in 64 bits nothing is assumed, and the reading is the same.
#[test]
fn assumed_an_index_does_not_wrap() {
    let narrow = first(&[(F, &|a| {
        a.imul_3(eax, esi, 24)?;
        a.mov(byte_ptr(rdi + rax), 1)?;
        a.ret()
    })]);
    let wide = first(&[(F, &|a| {
        a.imul_3(rax, rsi, 24)?;
        a.mov(byte_ptr(rdi + rax), 1)?;
        a.ret()
    })]);
    assert_eq!(narrow, (vec![(0, 1, vec![24])], NOTHING));
    assert_eq!(wide, narrow);
}

/// Assumed: an index into the stack stays in the object it started in. Read through one, a slot
/// below is the function's own still; written through one from no address taken, none is.
#[test]
fn assumed_a_pointer_into_the_stack_stays_in_its_object() {
    let of = |own: bool| {
        first(&[(F, &move |a| {
            a.sub(rsp, 0x48)?;
            a.mov(qword_ptr(rsp + 8), rdi)?;
            if own {
                a.lea(rdx, rsp + 0x10)?;
                a.lea(rdx, rdx + rcx * 8)?;
                a.mov(rdi, rdx)?;
                a.call(IMPORT)?;
            } else {
                a.mov(qword_ptr(rsp + rcx * 8 + 0x10), 0)?;
            }
            a.mov(rax, qword_ptr(rsp + 8))?;
            a.mov(dword_ptr(rax + 4), 1)?;
            a.add(rsp, 0x48)?;
            a.ret()
        })])
        .0
    };
    assert_eq!(of(true), [exact(4, 4)]);
    assert_eq!(of(false), []);
}

/// Assumed: a callee keeps rbx. One that does not is not noticed.
#[test]
fn assumed_a_callee_keeps_the_registers_it_must() {
    let f: Build = &|a| {
        a.push(rbx)?;
        a.mov(rbx, rdi)?;
        a.call(G)?;
        a.mov(dword_ptr(rbx + 4), 1)?;
        a.pop(rbx)?;
        a.ret()
    };
    let breaks: Build = &|a| {
        a.xor(ebx, ebx)?;
        a.ret()
    };
    assert_eq!(first(&[(F, f), (G, breaks)]).0, [exact(4, 4)]);
}

/// Assumed: a string instruction runs upwards, as the direction flag stands when a function begins.
/// Where the function turns it the other way, that is said.
#[test]
fn assumed_a_string_instruction_runs_upwards() {
    let of = |down: bool| {
        first(&[(F, &move |a| {
            if down {
                a.std()?;
            }
            a.mov(ecx, 2)?;
            a.rep().stosq()?;
            a.cld()?;
            a.ret()
        })])
    };
    assert_eq!(
        of(true),
        (vec![exact(0, 16)], vec!["instruction".to_string()])
    );
    assert_eq!(of(false), (vec![exact(0, 16)], NOTHING));
}

// --- nothing leaves without a word ------------------------------------------------------------------

fn why(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| w.to_string()).collect()
}

/// A pointer passed on the stack: to a callee that reads the slot, through a function between, to
/// one that takes the slot's address, to an import and to a call no one names.
#[test]
fn a_pointer_passed_on_the_stack_is_lost() {
    let store = |a: &mut CodeAssembler, at: i32| a.mov(qword_ptr(rsp + at), rdi);
    let of = |target: u64, at: i32, callee: Build| {
        let f = move |a: &mut CodeAssembler| {
            a.sub(rsp, 0x28)?;
            store(a, at)?;
            a.xor(edi, edi)?;
            a.call(target)?;
            a.add(rsp, 0x28)?;
            a.ret()
        };
        let past: Build = &|a| {
            a.mov(rax, qword_ptr(rsp + 8))?;
            a.mov(dword_ptr(rax), 1)?;
            a.ret()
        };
        first(&[(F, &f), (G, callee), (H, past)]).1
    };
    let reads: Build = &|a| {
        a.mov(rax, qword_ptr(rsp + 8))?;
        a.mov(dword_ptr(rax), 1)?;
        a.ret()
    };
    let takes: Build = &|a| {
        a.lea(rax, rsp + 8)?;
        a.mov(rax, qword_ptr(rax + rcx * 8))?;
        a.ret()
    };
    let gives: Build = &|a| {
        a.lea(rdi, rsp + 8)?;
        a.call(IMPORT)?;
        a.ret()
    };
    let jumps: Build = &|a| a.jmp(H);
    let imports: Build = &|a| a.jmp(IMPORT);
    let never: Build = &|a| {
        a.sub(rsp, 0x18)?;
        a.mov(qword_ptr(rsp + 8), rsi)?;
        a.mov(rax, qword_ptr(rsp + 8))?;
        a.add(rsp, 0x18)?;
        a.ret()
    };
    let stack = why(&["stack"]);
    for callee in [reads, takes, gives, jumps, imports] {
        assert_eq!(of(G, 0, callee), stack);
    }
    assert_eq!(of(IMPORT, 0, never), stack);
    assert_eq!(of(IMPORT, 8, never), stack);
    // The controls: a callee that reads its own slot alone, and one that reads the slot below.
    assert_eq!(of(G, 0, never), NOTHING);
    assert_eq!(of(G, 0x10, reads), NOTHING);
    // A slot written before an earlier call is the function's own, not an argument of the next.
    let kept = first(&[
        (F, &|a| {
            a.sub(rsp, 0x18)?;
            a.mov(qword_ptr(rsp + 8), rdi)?;
            a.xor(edi, edi)?;
            a.call(G)?;
            a.xor(eax, eax)?;
            a.xor(edx, edx)?;
            a.call(IMPORT)?;
            a.add(rsp, 0x18)?;
            a.ret()
        }),
        (G, never),
    ]);
    assert_eq!(kept.1, NOTHING);
    let unnamed = first(&[(F, &|a| {
        a.push(rdi)?;
        a.xor(edi, edi)?;
        a.call(rax)?;
        a.pop(rcx)?;
        a.ret()
    })]);
    assert_eq!(unnamed.1, why(&["indirect-call"]));
}

/// The stack pointer moved by an amount not known (alloca), and a call after it.
#[test]
fn a_slot_whose_place_is_not_known_keeps_what_it_was_made_from() {
    let of = |alloca: bool| {
        first(&[
            (F, &move |a| {
                a.push(rbp)?;
                a.mov(rbp, rsp)?;
                a.sub(rsp, 0x20)?;
                a.mov(qword_ptr(rbp - 8), rdi)?;
                if alloca {
                    a.sub(rsp, rsi)?;
                }
                a.xor(edi, edi)?;
                a.call(G)?;
                a.mov(rax, qword_ptr(rbp - 8))?;
                a.mov(dword_ptr(rax + 0x40), 1)?;
                a.leave()?;
                a.ret()
            }),
            (G, &|a| a.ret()),
        ])
    };
    assert_eq!(of(true), (vec![], why(&["unknown-pointer"])));
    assert_eq!(of(false), (vec![exact(0x40, 4)], NOTHING));
}

/// The stack aligned a second time, or on one of two ways, with the pointer in a slot counted from
/// the first.
#[test]
fn a_slot_of_an_alignment_that_is_gone_is_lost() {
    let again = |twice: bool| {
        first(&[(F, &move |a| {
            a.push(rbp)?;
            a.mov(rbp, rsp)?;
            a.and(rsp, -32)?;
            a.sub(rsp, 0x40)?;
            a.mov(qword_ptr(rsp + 8), rdi)?;
            if twice {
                a.and(rsp, -64)?;
            }
            a.mov(rax, qword_ptr(rsp + 8))?;
            a.mov(dword_ptr(rax + 4), 1)?;
            a.leave()?;
            a.ret()
        })])
    };
    assert_eq!(again(true).0, []);
    assert!(again(true).1.contains(&"stack".to_string()));
    assert_eq!(again(false), (vec![exact(4, 4)], NOTHING));
    let ways = |second: i32| {
        first(&[(F, &move |a| {
            let (mut other, mut both) = (a.create_label(), a.create_label());
            a.push(rbp)?;
            a.mov(rbp, rsp)?;
            a.test(edx, edx)?;
            a.je(other)?;
            a.and(rsp, -32)?;
            a.mov(qword_ptr(rsp - 8), rdi)?;
            a.jmp(both)?;
            a.set_label(&mut other)?;
            a.and(rsp, second)?;
            a.mov(qword_ptr(rsp - 8), rdi)?;
            a.set_label(&mut both)?;
            a.mov(rax, qword_ptr(rsp - 8))?;
            a.mov(dword_ptr(rax + 4), 1)?;
            a.leave()?;
            a.ret()
        })])
    };
    assert_eq!(ways(-64).0, []);
    assert!(ways(-64).1.contains(&"stack".to_string()));
    assert_eq!(ways(-32), (vec![exact(4, 4)], NOTHING));
}

/// A string instruction leaves its pointers past what it did.
#[test]
fn a_string_instruction_moves_its_pointers() {
    let after = |make: Build| {
        first(&[(F, &|a| {
            a.xor(eax, eax)?;
            make(a)?;
            a.mov(dword_ptr(rdi + 4), eax)?;
            a.ret()
        })])
    };
    let counted = |n: i32| {
        after(&move |a| {
            a.mov(ecx, n)?;
            a.rep().stosq()
        })
    };
    assert_eq!(counted(8), (vec![exact(0, 64), exact(68, 4)], NOTHING));
    // Of no turn, nothing is written and nothing moves.
    assert_eq!(counted(0), (vec![exact(4, 4)], NOTHING));
    assert_eq!(
        after(&|a| a.stosq()),
        (vec![exact(0, 8), exact(12, 4)], NOTHING)
    );
    let copied = after(&|a| {
        a.mov(ecx, 3)?;
        a.rep().movsd()
    });
    assert_eq!(copied, (vec![exact(0, 12), exact(16, 4)], NOTHING));
    // Of a count not known the write is lost, and so is what comes after.
    let unknown = after(&|a| a.rep().stosq());
    assert_eq!(unknown.0, []);
    assert!(unknown.1.contains(&"repeat".to_string()) && unknown.1.len() == 2);
}

/// A jump out of the function with its frame still there, and one with a register a callee keeps
/// not put back: to a part of the function, which finds the pointer where the reading of a function
/// does not look.
#[test]
fn a_jump_to_a_part_of_the_function_is_lost() {
    let of = |frame: bool, register: AsmRegister64| {
        first(&[
            (F, &move |a| {
                if frame {
                    a.push(rbx)?;
                }
                a.mov(register, rdi)?;
                a.xor(edi, edi)?;
                a.jmp(G)
            }),
            (G, &move |a| {
                a.mov(dword_ptr(register + 0x40), 1)?;
                a.ret()
            }),
        ])
    };
    assert_eq!(of(true, rbx).1, why(&["unread-code"]));
    assert_eq!(of(false, rbx).1, why(&["unread-code"]));
    // A register no convention keeps or passes is followed into it, with no frame left.
    for register in [rax, r10, r11] {
        assert_eq!(of(false, register), (vec![exact(0x40, 4)], NOTHING));
        assert_eq!(of(true, register).1, why(&["unread-code"]));
    }
    // And lost where that part goes on to code not read.
    let onward = |register: AsmRegister64| {
        first(&[
            (F, &move |a| {
                a.mov(register, rdi)?;
                a.xor(edi, edi)?;
                a.jmp(G)
            }),
            (G, &|a| a.jmp(H + 1)),
        ])
        .1
    };
    assert_eq!(onward(r11), why(&["unread-code"]));
    // The control: a tail jump, nothing of the function's left.
    assert_eq!(of(false, rsi), (vec![exact(0x40, 4)], NOTHING));
}

/// What is made from the pointer in a way with no rule stays made from it, whatever makes it.
#[test]
fn a_value_made_from_the_pointer_stays_made_from_it() {
    let used = |make: Build| {
        first(&[(F, &|a| {
            make(a)?;
            a.mov(dword_ptr(rax + 0x40), 1)?;
            a.ret()
        })])
    };
    let cases: [Build; 9] = [
        &|a| {
            a.mov(rax, rdi)?;
            a.shl(rax, 16)?;
            a.shr(rax, 16)
        },
        &|a| {
            a.mov(eax, edi)?;
            a.shr(rdi, 32)?;
            a.shl(rdi, 32)?;
            a.or(rax, rdi)
        },
        // Less a frame address, and added back to it.
        &|a| {
            a.lea(rax, rsp - 0x40)?;
            a.sub(rdi, rax)?;
            a.add(rax, rdi)
        },
        &|a| {
            a.mov(rax, rdi)?;
            a.bswap(rax)
        },
        &|a| {
            a.xor(eax, eax)?;
            a.xadd(rax, rdi)?;
            a.xchg(rax, rdi)
        },
        &|a| {
            a.mov(rax, rdi)?;
            a.mul(rcx)
        },
        // Its low byte written, and its low half alone.
        &|a| {
            a.mov(rax, rdi)?;
            a.mov(al, 0)
        },
        &|a| {
            a.mov(rax, rdi)?;
            a.mov(ax, 0)
        },
        &|a| {
            a.mov(eax, edi)?;
            a.cdqe()
        },
    ];
    for (n, make) in cases.into_iter().enumerate() {
        assert_eq!(used(make), (vec![], why(&["unknown-pointer"])), "case {n}");
    }
    // The controls: written whole, and taken from itself.
    assert_eq!(used(&|a| a.xor(eax, eax)).1, NOTHING);
    let own = used(&|a| {
        a.mov(rax, rdi)?;
        a.sbb(rax, rax)
    });
    assert_eq!(own.1, NOTHING);
    // An address of 32 bits.
    let narrow = first(&[(F, &|a| {
        a.mov(dword_ptr(edi + 4), 1)?;
        a.ret()
    })]);
    assert_eq!(narrow, (vec![], why(&["unknown-pointer"])));
}

/// A number stays one through a sign carried up, and is the index it was.
#[test]
fn a_number_s_sign_is_carried_up() {
    let of = |n: i32| {
        first(&[(F, &move |a| {
            a.mov(eax, n)?;
            a.cdqe()?;
            a.mov(dword_ptr(rdi + rax + 8), 1)?;
            a.ret()
        })])
    };
    assert_eq!(of(-8), (vec![exact(0, 4)], NOTHING));
    assert_eq!(of(8), (vec![exact(16, 4)], NOTHING));
}

/// Every place a pointer is put that is no slot of the function's own, by an operand the
/// instruction names or not; and an instruction with no rule that takes it.
#[test]
fn a_pointer_taken_anywhere_else_is_named() {
    let of = |f: Build| {
        first(&[(F, &|a| {
            f(a)?;
            a.ret()
        })])
        .1
    };
    let stored: [Build; 9] = [
        // From a register that is its address too.
        &|a| {
            a.mov(rbx, rdi)?;
            a.cmpxchg16b(xmmword_ptr(rbx))
        },
        &|a| {
            a.mov(rbx, rdi)?;
            a.cmpxchg16b(xmmword_ptr(rsi))
        },
        &|a| {
            a.mov(rax, rdi)?;
            a.stosq()
        },
        &|a| a.mov(dword_ptr(rsi), edi),
        &|a| a.xchg(qword_ptr(rsi), rdi),
        &|a| a.lock().xadd(qword_ptr(rsi), rdi),
        &|a| a.vpinsrq(xmm0, xmm0, rdi, 0),
        // To a thread's own memory.
        &|a| a.mov(qword_ptr(0x10).fs(), rdi),
        // From its slot, by a vector.
        &|a| {
            a.mov(qword_ptr(rsp - 8), rdi)?;
            a.movups(xmm0, xmmword_ptr(rsp - 16))
        },
    ];
    for (n, f) in stored.into_iter().enumerate() {
        assert!(
            of(f).contains(&"stored".to_string()),
            "case {n}: {:?}",
            of(f)
        );
    }
    assert_eq!(of(&|a| a.wrfsbase(rdi)), why(&["instruction"]));
    assert_eq!(of(&|a| a.invlpg(byte_ptr(rdi))), why(&["instruction"]));
    // The controls: a comparison and a hint take nothing.
    let nothing: [Build; 5] = [
        &|a| a.cmp(rdi, rsi),
        &|a| a.test(rdi, rdi),
        &|a| a.prefetcht0(byte_ptr(rdi)),
        &|a| a.clflush(byte_ptr(rdi)),
        &|a| a.mov(qword_ptr(rsi), rcx),
    ];
    for (n, f) in nothing.into_iter().enumerate() {
        assert_eq!(of(f), NOTHING, "control {n}");
        let accesses = first(&[(F, &|a| {
            f(a)?;
            a.ret()
        })]);
        assert_eq!(accesses.0, [], "control {n}");
    }
}

/// An address in a thread's segment is none of the argument's, but made from it.
#[test]
fn an_address_of_a_thread_is_not_the_argument() {
    let of = |thread: bool| {
        first(&[(F, &move |a| {
            let to = dword_ptr(rdi + 4);
            a.mov(if thread { to.fs() } else { to }, 1)?;
            a.ret()
        })])
    };
    assert_eq!(of(true), (vec![], why(&["unknown-pointer"])));
    assert_eq!(of(false), (vec![exact(4, 4)], NOTHING));
}

/// An argument that is an index into another's object is none that was followed.
#[test]
fn an_argument_used_as_an_index_is_not_followed() {
    let of = |index: bool| {
        read(&[(F, &move |a| {
            a.mov(qword_ptr(rdi + 8), 0)?;
            a.mov(eax, dword_ptr(rsi))?;
            if index {
                a.mov(qword_ptr(rdi + rsi * 8), 0)?;
            }
            a.ret()
        })])
    };
    let indexed = of(true);
    assert!(indexed[&0].is_whole());
    assert_eq!(indexed[&0].accesses[0].steps, [8]);
    assert_eq!(indexed[&1].lost, ["unknown-pointer".to_string()].into());
    assert!(of(false)[&1].is_whole());
}

/// The pointer put in its slot on one way of two, or a call through it.
#[test]
fn a_pointer_stored_on_one_way_or_called_is_named() {
    let of = |one: bool| {
        first(&[(F, &move |a| {
            let mut over = a.create_label();
            a.test(edx, edx)?;
            if one {
                a.je(over)?;
            }
            a.mov(qword_ptr(rsp - 8), rdi)?;
            a.set_label(&mut over)?;
            a.mov(rax, qword_ptr(rsp - 8))?;
            a.mov(dword_ptr(rax + 4), 1)?;
            a.ret()
        })])
    };
    assert_eq!(of(true), (vec![], why(&["unknown-pointer"])));
    assert_eq!(of(false), (vec![exact(4, 4)], NOTHING));
    let through = |pointer: bool, call: bool| {
        first(&[(F, &move |a| {
            if pointer {
                a.mov(rax, rdi)?;
            }
            a.xor(edi, edi)?;
            if call {
                a.call(rax)?;
                a.ret()
            } else {
                a.jmp(rax)
            }
        })])
        .1
    };
    assert_eq!(through(true, true), why(&["indirect-call"]));
    assert_eq!(through(true, false), why(&["indirect-jump"]));
    assert_eq!(through(false, true), NOTHING);
    assert_eq!(through(false, false), NOTHING);
}

/// An address of the stack made in a way not followed may be of any slot above the one it was
/// made from, so none there is the function's alone.
#[test]
fn a_stack_address_made_in_a_way_not_followed_is_one_taken() {
    let of = |frame: bool| {
        first(&[(F, &move |a| {
            a.sub(rsp, 0x18)?;
            a.mov(qword_ptr(rsp + 8), rdi)?;
            a.mov(rdi, rcx)?;
            if frame {
                a.xor(rdi, rsp)?;
            }
            a.call(IMPORT)?;
            a.mov(rax, qword_ptr(rsp + 8))?;
            a.mov(dword_ptr(rax + 4), 1)?;
            a.add(rsp, 0x18)?;
            a.ret()
        })])
    };
    // Written for the import's call, for all the code says.
    assert_eq!(of(false), (vec![exact(4, 4)], why(&["stack"])));
    let (accesses, lost) = of(true);
    assert_eq!(accesses, []);
    assert!(lost.contains(&"stored".to_string()));
}

/// A bit whose number is in a register lies any distance from the address.
#[test]
fn a_bit_by_a_register_is_at_no_known_offset() {
    let by = |register: bool| {
        first(&[(F, &move |a| {
            if register {
                a.bts(qword_ptr(rdi), rsi)?;
            } else {
                a.bts(qword_ptr(rdi), 3)?;
            }
            a.ret()
        })])
    };
    assert_eq!(by(true), (vec![], why(&["unknown-index"])));
    assert_eq!(by(false), (vec![exact(0, 8), exact(0, 8)], NOTHING));
}

/// What a callee lost is lost to its caller, and so is a pointer it was given made in a way not
/// followed, where the callee uses it.
#[test]
fn what_a_callee_lost_is_lost_to_its_caller() {
    let of = |give: Build, callee: Build| {
        first(&[
            (F, &|a| {
                give(a)?;
                a.call(G)?;
                a.ret()
            }),
            (G, callee),
        ])
        .1
    };
    let plain: Build = &|_| Ok(());
    let stores: Build = &|a| {
        a.mov(qword_ptr(rsi), rdi)?;
        a.ret()
    };
    let reads: Build = &|a| {
        a.mov(eax, dword_ptr(rdi + 4))?;
        a.ret()
    };
    let nothing: Build = &|a| a.ret();
    assert_eq!(of(plain, stores), why(&["stored"]));
    assert_eq!(of(plain, reads), NOTHING);
    let aligned: Build = &|a| a.and(rdi, -16);
    assert_eq!(of(aligned, reads), why(&["unknown-pointer"]));
    assert_eq!(of(aligned, nothing), NOTHING);
    let moved: Build = &|a| a.add(rdi, qword_ptr(rcx));
    assert_eq!(of(moved, reads), why(&["unknown-index"]));
    // And handed on by the callee, from an offset nothing bounds.
    assert_eq!(of(moved, &|a| a.jmp(IMPORT)), why(&["unknown-index"]));
}

/// Below the stack pointer nothing outlives a call; at or above it a slot does.
#[test]
fn a_call_leaves_nothing_below_the_stack_pointer() {
    let of = |at: i32, call: bool| {
        first(&[
            (F, &move |a| {
                a.sub(rsp, 0x18)?;
                a.mov(qword_ptr(rsp + at), rdi)?;
                if call {
                    a.call(G)?;
                }
                a.mov(rax, qword_ptr(rsp + at))?;
                a.mov(dword_ptr(rax + 4), 1)?;
                a.add(rsp, 0x18)?;
                a.ret()
            }),
            (G, &|a| a.ret()),
        ])
        .0
    };
    assert_eq!(of(-0x10, true), []);
    assert_eq!(of(-0x10, false), [exact(4, 4)]);
    assert_eq!(of(0, true), [exact(4, 4)]);
}

/// Code past the function's last instruction, or past what decodes, is not read.
#[test]
fn a_way_past_the_end_is_named() {
    let of = |last: Build| {
        first(&[
            (F, &|a| {
                a.mov(dword_ptr(rdi + 4), 1)?;
                last(a)
            }),
            (G, &|a| a.ret()),
        ])
    };
    let unread = (vec![exact(4, 4)], why(&["unread-code"]));
    assert_eq!(of(&|a| a.nop()), unread);
    // A branch whose other way is in the function.
    let branch = of(&|a| {
        let mut back = a.create_label();
        a.set_label(&mut back)?;
        a.dec(rsi)?;
        a.jne(back)
    });
    assert_eq!(branch, unread);
    // A call, and bytes that are no instruction after it.
    let call = |then: &'static [u8]| {
        of(&move |a| {
            a.push(rdi)?;
            a.xor(edi, edi)?;
            a.call(G)?;
            a.db(then)
        })
    };
    assert_eq!(call(&[0x06, 0x90]).1, why(&["unread-code"]));
    // The control: a call at the very end is of a function that does not return.
    let ends = first(&[
        (F, &|a| {
            a.mov(dword_ptr(rdi + 4), 1)?;
            a.xor(edi, edi)?;
            a.call(H)
        }),
        (H, &|a| a.ret()),
    ]);
    assert_eq!(ends, (vec![exact(4, 4)], NOTHING));
}

/// Part of a slot read, and a slot of 4 bytes read as 8.
#[test]
fn a_slot_read_in_part_is_no_pointer_but_made_from_one() {
    let of = |load: Build| {
        first(&[(F, &|a| {
            a.mov(qword_ptr(rsp - 8), rdi)?;
            load(a)?;
            a.mov(dword_ptr(rax + 4), 1)?;
            a.ret()
        })])
    };
    let lost = (vec![], why(&["unknown-pointer"]));
    assert_eq!(of(&|a| a.mov(eax, dword_ptr(rsp - 8))), lost);
    assert_eq!(of(&|a| a.mov(eax, dword_ptr(rsp - 4))), lost);
    assert_eq!(of(&|a| a.movzx(eax, word_ptr(rsp - 6))), lost);
    // By an index: any slot.
    assert_eq!(of(&|a| a.mov(rax, qword_ptr(rsp + rcx * 8 - 0x40))), lost);
    assert_eq!(
        of(&|a| {
            a.mov(dword_ptr(rsp - 16), 0)?;
            a.mov(rax, qword_ptr(rsp - 16))
        })
        .1,
        NOTHING
    );
    assert_eq!(
        of(&|a| a.mov(rax, qword_ptr(rsp - 8))),
        (vec![exact(4, 4)], NOTHING)
    );
    // Half of it written over: the other half is made from it still.
    let half = |both: bool| {
        of(&move |a| {
            a.mov(dword_ptr(rsp - 8), 0)?;
            if both {
                a.mov(dword_ptr(rsp - 4), 0)?;
            }
            a.mov(rax, qword_ptr(rsp - 8))
        })
    };
    assert_eq!(half(false), lost);
    assert_eq!(half(true).1, NOTHING);
    // A slot of 4 bytes: a number, and the 8 bytes there are none.
    let width = |wide: bool| {
        first(&[(F, &move |a| {
            a.mov(dword_ptr(rsp - 8), 16)?;
            if wide {
                a.mov(rax, qword_ptr(rsp - 8))?;
            } else {
                a.mov(eax, dword_ptr(rsp - 8))?;
            }
            a.mov(dword_ptr(rdi + rax), 1)?;
            a.ret()
        })])
    };
    assert_eq!(width(true), (vec![], why(&["unknown-index"])));
    assert_eq!(width(false), (vec![exact(16, 4)], NOTHING));
}

/// A branch is decided by the compare before it on every way, and by no older one.
#[test]
fn a_branch_is_decided_by_its_own_compare_alone() {
    // Two ways to one branch, with a compare of other numbers on each.
    let ways = |second: i32| {
        first(&[(F, &move |a| {
            let (mut other, mut both, mut taken) =
                (a.create_label(), a.create_label(), a.create_label());
            a.mov(eax, 1)?;
            a.test(edx, edx)?;
            a.je(other)?;
            a.cmp(eax, 1)?;
            a.jmp(both)?;
            a.set_label(&mut other)?;
            a.cmp(eax, second)?;
            a.set_label(&mut both)?;
            a.je(taken)?;
            a.mov(byte_ptr(rdi), 1)?;
            a.ret()?;
            a.set_label(&mut taken)?;
            a.mov(byte_ptr(rdi + 1), 1)?;
            a.ret()
        })])
        .0
    };
    assert_eq!(ways(2), [exact(0, 1), exact(1, 1)]);
    assert_eq!(ways(1), [exact(1, 1)]);
    // The flags changed after the compare.
    let changed = |again: bool| {
        first(&[(F, &move |a| {
            let mut taken = a.create_label();
            a.mov(eax, 1)?;
            a.cmp(eax, 1)?;
            if again {
                a.add(rdx, rcx)?;
            }
            a.je(taken)?;
            a.mov(byte_ptr(rdi), 1)?;
            a.ret()?;
            a.set_label(&mut taken)?;
            a.mov(byte_ptr(rdi + 1), 1)?;
            a.ret()
        })])
        .0
    };
    assert_eq!(changed(true), [exact(0, 1), exact(1, 1)]);
    assert_eq!(changed(false), [exact(1, 1)]);
}

/// A vector filled before a call holds nothing known after it.
#[test]
fn a_call_leaves_no_vector() {
    let fill = |call: bool| {
        let f = move |a: &mut CodeAssembler| {
            a.push(rbx)?;
            a.mov(rbx, rdi)?;
            a.xor(edi, edi)?;
            a.xorps(xmm0, xmm0)?;
            if call {
                a.call(G)?;
            }
            a.movups(xmmword_ptr(rbx), xmm0)?;
            a.pop(rbx)?;
            a.ret()
        };
        let read = read(&[(F, &f), (G, &|a| a.ret())]);
        read[&0].accesses[0].fill
    };
    assert_eq!(fill(true), None);
    assert_eq!(fill(false), Some(0));
}

/// A transaction goes on at the next instruction, or at its other way.
#[test]
fn both_ways_of_a_transaction_are_read() {
    let read = first(&[(F, &|a| {
        let mut other = a.create_label();
        a.xbegin(other)?;
        a.mov(byte_ptr(rdi), 1)?;
        a.xend()?;
        a.mov(byte_ptr(rdi + 1), 1)?;
        a.ret()?;
        a.set_label(&mut other)?;
        a.mov(byte_ptr(rdi + 2), 1)?;
        a.ret()
    })]);
    assert_eq!(read, (vec![exact(0, 1), exact(1, 1), exact(2, 1)], NOTHING));
}

/// A callee that ends in another returns what that one does.
#[test]
fn a_tail_jump_returns_what_its_target_does() {
    let of = |same: bool| {
        first(&[
            (F, &|a| {
                a.call(G)?;
                a.mov(dword_ptr(rax + 4), 1)?;
                a.ret()
            }),
            (G, &|a| a.jmp(H)),
            (H, &move |a| {
                if same {
                    a.mov(rax, rdi)?;
                } else {
                    a.xor(eax, eax)?;
                }
                a.ret()
            }),
        ])
        .1
    };
    assert_eq!(of(true), why(&["unknown-pointer"]));
    assert_eq!(of(false), NOTHING);
}

/// Slots of two ways that lie over one another, one written in part: what is beside it is made
/// from what either way put there.
#[test]
fn slots_of_two_ways_that_overlap_are_made_from_both() {
    let f: Build = &|a| {
        let (mut other, mut both) = (a.create_label(), a.create_label());
        a.test(edx, edx)?;
        a.je(other)?;
        a.mov(qword_ptr(rsp - 8), rdi)?;
        a.jmp(both)?;
        a.set_label(&mut other)?;
        a.mov(dword_ptr(rsp - 8), 0)?;
        a.mov(dword_ptr(rsp - 4), esi)?;
        a.set_label(&mut both)?;
        a.mov(dword_ptr(rsp - 8), 0)?;
        a.mov(eax, dword_ptr(rsp - 4))?;
        a.mov(byte_ptr(rax), 1)?;
        a.ret()
    };
    let read = read(&[(F, f)]);
    for n in [0, 1] {
        assert!(read[&n].lost.contains("unknown-pointer"), "{n}");
    }
}

/// A register pushed to align the stack passes nothing: rax, which no convention passes an
/// argument in. The control pushes one that does.
#[test]
fn a_register_pushed_to_align_the_stack_is_no_argument() {
    let of = |pushed: AsmRegister64| {
        first(&[
            (F, &|a| {
                a.mov(rax, rdi)?;
                a.mov(rcx, rdi)?;
                a.xor(edi, edi)?;
                a.call(G)?;
                a.ret()
            }),
            (G, &move |a| {
                a.push(pushed)?;
                a.xor(ecx, ecx)?;
                a.call(IMPORT)?;
                a.pop(rcx)?;
                a.ret()
            }),
        ])
        .1
    };
    assert_eq!(of(rax), NOTHING);
    assert_eq!(of(rcx), why(&["stack"]));
}

/// An instruction that writes no general register is one with no rule, whatever flags it sets,
/// unless it only compares. The x87 unit's sets some, and what it loads is in its own registers.
#[test]
fn a_pointer_loaded_into_the_x87_unit_is_named() {
    let of = |load: Build| {
        first(&[(F, &|a| {
            a.push(rdi)?;
            load(a)?;
            a.pop(rax)?;
            a.ret()
        })])
    };
    let integer = of(&|a| {
        a.fild(qword_ptr(rsp))?;
        a.fistp(qword_ptr(rsi))
    });
    let real = of(&|a| {
        a.fld(qword_ptr(rsp))?;
        a.fstp(qword_ptr(rsp - 32))
    });
    for (_, lost) in [integer, real] {
        assert_eq!(lost, why(&["instruction"]));
    }
    // The controls: each that only compares.
    let compares: [Build; 5] = [
        &|a| a.cmp(qword_ptr(rsp), 0),
        &|a| a.test(rdi, rdi),
        &|a| a.bt(qword_ptr(rsp), 3),
        &|a| a.ptest(xmm0, xmmword_ptr(rsp)),
        &|a| a.ucomisd(xmm0, qword_ptr(rsp)),
    ];
    for compare in compares {
        assert_eq!(of(compare).1, NOTHING);
    }
}

/// What is lost of the first two arguments.
fn both(f: Build) -> [Vec<String>; 2] {
    let code = code(&[(F, f)]);
    let summary = Reader::new(&code).read(F);
    [0, 1].map(|n| summary.lost[n].iter().map(|w| w.to_string()).collect())
}

/// A return to another place than the caller is a jump to code not read, with all that is alive.
#[test]
fn a_return_that_is_a_jump_is_named() {
    let pushed = both(&|a| {
        a.push(rsi)?;
        a.ret()
    });
    let written = both(&|a| {
        a.mov(qword_ptr(rsp), rsi)?;
        a.ret()
    });
    // Changed where it stands, it is no slot that holds a value.
    let moved = both(&|a| {
        a.add(qword_ptr(rsp), 8)?;
        a.ret()
    });
    let on_one_way = both(&|a| {
        let mut out = a.create_label();
        a.test(edx, edx)?;
        a.je(out)?;
        a.mov(qword_ptr(rsp), rsi)?;
        a.set_label(&mut out)?;
        a.ret()
    });
    // At an index from the return address on: an array of the caller's begins there or before.
    let indexed = both(&|a| {
        a.mov(qword_ptr(rsp + rcx * 8), 0)?;
        a.ret()
    });
    for lost in [pushed, written, moved, on_one_way, indexed] {
        assert_eq!(lost, [why(&["indirect-jump"]), why(&["indirect-jump"])]);
    }
    // The controls: the stack pointer where it was, and a write beside the return address, on
    // either side of it.
    let kept = both(&|a| {
        a.push(rsi)?;
        a.pop(rsi)?;
        a.mov(dword_ptr(rsp - 4), 1)?;
        a.mov(dword_ptr(rsp + 8), 1)?;
        a.ret()
    });
    assert_eq!(kept, [NOTHING, NOTHING]);
    // Nor one of no known length to a buffer below it, which stays in the buffer.
    let filled = both(&|a| {
        a.mov(r8, rdi)?;
        a.lea(rdi, rsp - 0x40)?;
        a.xor(eax, eax)?;
        a.rep().stosb()?;
        a.ret()
    });
    assert_eq!(filled, [NOTHING, NOTHING]);
    // What the code jumped to returns may be anything it finds.
    let returned = first(&[
        (F, &|a| {
            a.call(G)?;
            a.mov(dword_ptr(rax + 4), 1)?;
            a.ret()
        }),
        (G, &|a| {
            a.push(rsi)?;
            a.ret()
        }),
    ]);
    assert_eq!(returned.1, why(&["indirect-jump", "unknown-pointer"]));
}

/// A caller finds its own argument passed on the stack read by such a return's code too.
#[test]
fn a_return_that_is_a_jump_finds_the_stack_of_its_caller() {
    let of = |jumps: bool| {
        first(&[
            (F, &|a| {
                a.push(rdi)?;
                a.xor(edi, edi)?;
                a.call(G)?;
                a.pop(rax)?;
                a.ret()
            }),
            (G, &move |a| {
                a.push(rsi)?;
                if !jumps {
                    a.pop(rcx)?;
                }
                a.ret()
            }),
        ])
        .1
    };
    assert_eq!((of(true), of(false)), (why(&["stack"]), NOTHING));
}

/// A register no convention has a callee keep, used after a call as it left it: hand-written code
/// knows what its helper leaves. It may be what stood there, or anything the callee was given.
#[test]
fn a_register_used_as_a_call_left_it_is_named() {
    let of = |used: AsmRegister64, again: bool| {
        first(&[
            (F, &move |a| {
                a.push(rbx)?;
                a.mov(rbx, rdi)?;
                a.call(G)?;
                if again {
                    a.mov(used, rbx)?;
                }
                a.mov(dword_ptr(used + 4), 1)?;
                a.pop(rbx)?;
                a.ret()
            }),
            (G, &|a| {
                a.mov(r11, rdi)?;
                a.ret()
            }),
        ])
    };
    for used in [rdi, r11] {
        assert_eq!(of(used, false), (vec![], why(&["unknown-pointer"])));
        // The control: written since the call.
        assert_eq!(of(used, true), (vec![exact(4, 4)], NOTHING));
    }
    // Left by what the callee calls, or jumps to for good. The control overwrites it.
    for (jumps, keeps) in [(false, true), (true, true), (false, false), (true, false)] {
        let lost = first(&[
            (F, &|a| {
                a.push(rdi)?;
                a.call(G)?;
                a.mov(dword_ptr(r11 + 4), 1)?;
                a.pop(rax)?;
                a.ret()
            }),
            (G, &move |a| {
                if jumps {
                    return a.jmp(H);
                }
                a.call(H)?;
                a.ret()
            }),
            (H, &move |a| {
                a.mov(r11, rdi)?;
                if !keeps {
                    a.xor(r11d, r11d)?;
                }
                a.ret()
            }),
        ])
        .1;
        let expected = if keeps {
            why(&["unknown-pointer"])
        } else {
            NOTHING
        };
        assert_eq!(lost, expected, "{jumps} {keeps}");
    }
    // Of code not read it may be what stood there.
    let import = |after: Build| {
        first(&[(F, &|a| {
            a.push(rdi)?;
            a.mov(r11, rdi)?;
            a.mov(rcx, rdi)?;
            a.call(IMPORT)?;
            after(a)?;
            a.pop(rax)?;
            a.ret()
        })])
        .1
    };
    let named = |lost: Vec<String>| lost.contains(&"unknown-pointer".to_string());
    assert!(named(import(&|a| a.mov(dword_ptr(r11), 1))));
    // Written in part, the rest is as it was; the part alone is what was written.
    assert!(named(import(&|a| {
        a.mov(r11b, 5)?;
        a.mov(dword_ptr(r11), 1)
    })));
    assert!(!named(import(&|a| {
        a.mov(r11b, 5)?;
        a.cmp(r11b, 5)
    })));
    // The second byte is not the first, and a write that may not be made leaves it.
    assert!(named(import(&|a| {
        a.mov(ch, 5)?;
        a.cmp(cl, 5)
    })));
    assert!(named(import(&|a| {
        a.cmove(r11, rbx)?;
        a.mov(dword_ptr(r11), 1)
    })));
    // Written on one of two ways, whichever is read first.
    for (written_first, part) in [(true, true), (true, false), (false, true), (false, false)] {
        let ways: Build = &|a| {
            let (mut other, mut both) = (a.create_label(), a.create_label());
            let write = |a: &mut CodeAssembler| match part {
                true => a.mov(r11b, 5),
                false => a.xor(r11d, r11d),
            };
            a.test(ebx, ebx)?;
            a.jne(other)?;
            if written_first {
                write(a)?;
            }
            a.nop()?;
            a.set_label(&mut both)?;
            a.cmp(r11b, 5)?;
            a.pop(rax)?;
            a.ret()?;
            a.set_label(&mut other)?;
            if !written_first {
                write(a)?;
            }
            a.jmp(both)
        };
        assert!(named(import(ways)), "{written_first} {part}");
    }
    // Through another function that reads it.
    let on = |reads: bool| {
        first(&[
            (F, &|a| {
                a.call(G)?;
                a.call(H)?;
                a.ret()
            }),
            (G, &|a| a.ret()),
            (H, &move |a| {
                if reads {
                    a.mov(dword_ptr(rdi + 4), 1)?;
                }
                a.ret()
            }),
        ])
        .1
    };
    assert_eq!((on(true), on(false)), (why(&["unknown-pointer"]), NOTHING));
}

/// The onward jump of a function called is its caller's too, however many jumps away.
#[test]
fn an_argument_on_the_stack_is_found_two_jumps_on() {
    let of = |leaves: bool| {
        first(&[
            (F, &|a| {
                a.push(rdi)?;
                a.xor(edi, edi)?;
                a.call(G)?;
                a.pop(rax)?;
                a.ret()
            }),
            (G, &|a| a.jmp(H)),
            (H, &move |a| if leaves { a.jmp(IMPORT) } else { a.ret() }),
        ])
        .1
    };
    assert_eq!((of(true), of(false)), (why(&["stack"]), NOTHING));
}

/// `bsf` of zero leaves its destination as it was, so the pointer may still be in it.
#[test]
fn a_register_written_perhaps_may_hold_what_it_held() {
    let of = |surely: bool| {
        first(&[(F, &move |a| {
            a.mov(rax, rdi)?;
            if surely {
                a.popcnt(rax, rsi)?;
            } else {
                a.bsf(rax, rsi)?;
            }
            a.mov(dword_ptr(rax + 0x40), 1)?;
            a.ret()
        })])
    };
    assert_eq!(of(false), (vec![], why(&["unknown-pointer"])));
    assert_eq!(of(true), (vec![], NOTHING));
}

/// The stack pointer itself stored: its slots are no longer the function's alone.
#[test]
fn the_stack_pointer_stored_is_a_frame_address_taken() {
    let of = |stored: AsmRegister64| {
        first(&[
            (F, &move |a| {
                a.push(rdi)?;
                a.mov(qword_ptr(rsi), stored)?;
                a.call(G)?;
                a.pop(rax)?;
                a.mov(dword_ptr(rax + 4), 1)?;
                a.ret()
            }),
            (G, &|a| a.ret()),
        ])
    };
    assert_eq!(of(rsp), (vec![], why(&["stored"])));
    assert_eq!(of(rdx), (vec![exact(4, 4)], NOTHING));
}

/// A system call's fourth argument is in r10, where no call passes one.
#[test]
fn a_pointer_only_a_system_call_takes_is_named() {
    let of = |to: AsmRegister64| {
        first(&[(F, &move |a| {
            a.mov(to, rdi)?;
            a.xor(edi, edi)?;
            a.syscall()?;
            a.ret()
        })])
        .1
    };
    assert_eq!((of(r10), of(r11)), (why(&["system-call"]), NOTHING));
}

/// Where the stack pointer is not known, a callee that reads its stack may read any slot.
#[test]
fn a_slot_is_lost_to_a_callee_that_reads_an_unknown_place_of_the_stack() {
    let of = |reads: bool| {
        first(&[
            (F, &|a| {
                a.push(rbp)?;
                a.mov(rbp, rsp)?;
                a.sub(rsp, 0x20)?;
                a.mov(qword_ptr(rbp - 8), rdi)?;
                a.xor(edi, edi)?;
                a.sub(rsp, rcx)?;
                a.call(G)?;
                a.leave()?;
                a.ret()
            }),
            (G, &move |a| {
                if reads {
                    a.mov(eax, dword_ptr(rsp + 8))?;
                }
                a.ret()
            }),
        ])
        .1
    };
    assert_eq!((of(true), of(false)), (why(&["stack"]), NOTHING));
}
