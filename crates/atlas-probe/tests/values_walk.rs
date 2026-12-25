// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-86: the paths the two cores read, walked over real code. Functions assembled here, so every
//! path and every value is known by construction; each case with its control.

use atlas_elftest::elf::{build, Seg};
use atlas_elftest::imports::TEXT;
use atlas_probe::values::compared::{Branch, End};
use atlas_probe::values::returned::NoConstant;
use atlas_probe::values::walk::{after_call, returns, Exit, Way};
use atlas_probe::values::{Cond, Gpr, Reg};
use atlas_probe::Module;
use iced_x86::code_asm::*;
use iced_x86::BlockEncoderOptions;

/// The code `body` assembles at TEXT, as a module, and the address of each label it was given.
fn assemble(
    labels: usize,
    body: impl FnOnce(&mut CodeAssembler, &mut [CodeLabel]),
) -> (Module, Vec<u64>, u64) {
    let mut a = CodeAssembler::new(64).unwrap();
    let mut l: Vec<CodeLabel> = (0..labels).map(|_| a.create_label()).collect();
    body(&mut a, &mut l);
    let result = a
        .assemble_options(TEXT, BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS)
        .unwrap();
    let at: Vec<u64> = l.iter().map(|l| result.label_ip(l).unwrap_or(0)).collect();
    let code = result.inner.code_buffer;
    let size = code.len() as u64;
    let module = Module::parse(&build(&[Seg::text(TEXT, code)], false)).unwrap();
    (module, at, size)
}

fn constant(at: u64, function: u64, set: u64, value: u64, signed: i64) -> Way {
    Way {
        at,
        function,
        exit: Exit::Constant {
            at: set,
            bits: 32,
            value,
            signed,
        },
    }
}

/// `test edi, edi; je 0f; mov eax, 1; ret; 0: xor eax, eax; ret`: two returns, each its constant.
/// The control: the first moves an argument, which is no constant.
#[test]
fn each_ret_has_the_constant_its_path_sets() {
    let f = |argument: bool| {
        assemble(5, |a, l| {
            a.test(edi, edi).unwrap();
            a.je(l[0]).unwrap();
            a.set_label(&mut l[1]).unwrap();
            if argument {
                a.mov(eax, esi).unwrap();
            } else {
                a.mov(eax, 1).unwrap();
            }
            a.set_label(&mut l[2]).unwrap();
            a.ret().unwrap();
            a.set_label(&mut l[0]).unwrap();
            a.xor(eax, eax).unwrap();
            a.set_label(&mut l[4]).unwrap();
            a.ret().unwrap();
        })
    };
    let (m, at, size) = f(false);
    let ways = returns(&m, TEXT, size, &|_| None).unwrap();
    assert_eq!(
        vec![
            constant(at[2], TEXT, at[1], 1, 1),
            constant(at[4], TEXT, at[0], 0, 0),
        ],
        ways
    );
    let (m, at, size) = f(true);
    let ways = returns(&m, TEXT, size, &|_| None).unwrap();
    assert_eq!(
        vec![
            Way {
                at: at[2],
                function: TEXT,
                exit: Exit::NoConstant(NoConstant::Entry)
            },
            constant(at[4], TEXT, at[0], 0, 0),
        ],
        ways
    );
}

/// `mov eax, 5; test edi, edi; je 0f; mov eax, -1; 0: pop rbx; ret`: one `ret` two paths lead to,
/// one constant each. The control: without the second move only the first constant is returned.
#[test]
fn a_ret_two_paths_lead_to_has_both_constants() {
    let f = |second: bool| {
        assemble(4, |a, l| {
            a.push(rbx).unwrap();
            a.set_label(&mut l[1]).unwrap();
            a.mov(eax, 5).unwrap();
            a.test(edi, edi).unwrap();
            a.je(l[0]).unwrap();
            a.set_label(&mut l[2]).unwrap();
            if second {
                a.mov(eax, -1).unwrap();
            } else {
                a.nop().unwrap();
            }
            a.set_label(&mut l[0]).unwrap();
            a.pop(rbx).unwrap();
            a.set_label(&mut l[3]).unwrap();
            a.ret().unwrap();
        })
    };
    let (m, at, size) = f(true);
    let ways = returns(&m, TEXT, size, &|_| None).unwrap();
    assert_eq!(
        vec![
            constant(at[3], TEXT, at[1], 5, 5),
            constant(at[3], TEXT, at[2], 0xffff_ffff, -1),
        ],
        ways
    );
    let (m, at, size) = f(false);
    let ways = returns(&m, TEXT, size, &|_| None).unwrap();
    assert_eq!(vec![constant(at[3], TEXT, at[1], 5, 5)], ways);
}

/// A tail jump into a function where one starts is followed, and its `ret` is the function's way
/// out with what that code returns. The control: where no function starts there, the jump is a
/// way out not followed.
#[test]
fn a_tail_jump_is_followed_where_a_function_starts() {
    let (m, at, size) = assemble(5, |a, l| {
        a.test(edi, edi).unwrap();
        a.jne(l[0]).unwrap();
        a.set_label(&mut l[1]).unwrap();
        a.mov(eax, 3).unwrap();
        a.set_label(&mut l[2]).unwrap();
        a.ret().unwrap();
        a.set_label(&mut l[0]).unwrap();
        a.mov(eax, 7).unwrap();
        a.set_label(&mut l[4]).unwrap();
        a.ret().unwrap();
    });
    let g = at[0];
    let own = g - TEXT;
    let tail = size - own;
    let ways = returns(&m, TEXT, own, &|to| (to == g).then_some(tail)).unwrap();
    assert_eq!(
        vec![
            constant(at[2], TEXT, at[1], 3, 3),
            constant(at[4], g, at[0], 7, 7),
        ],
        ways
    );
    let ways = returns(&m, TEXT, own, &|_| None).unwrap();
    assert_eq!(
        vec![
            Way {
                at: TEXT + 2,
                function: TEXT,
                exit: Exit::JumpOut { to: g }
            },
            constant(at[2], TEXT, at[1], 3, 3),
        ],
        ways
    );
}

/// A call's value, and an indirect jump, are said: no path is dropped. The control: a constant set
/// after the call is returned.
#[test]
fn a_call_and_an_indirect_jump_are_said() {
    let f = |after: bool| {
        assemble(3, |a, l| {
            a.test(edi, edi).unwrap();
            a.je(l[0]).unwrap();
            a.set_label(&mut l[1]).unwrap();
            a.call(qword_ptr(0x40_2000)).unwrap();
            if after {
                a.mov(eax, 2).unwrap();
            }
            a.set_label(&mut l[2]).unwrap();
            a.ret().unwrap();
            a.set_label(&mut l[0]).unwrap();
            a.jmp(rsi).unwrap();
        })
    };
    let (m, at, size) = f(false);
    let ways = returns(&m, TEXT, size, &|_| None).unwrap();
    assert_eq!(
        vec![
            Way {
                at: at[2],
                function: TEXT,
                exit: Exit::NoConstant(NoConstant::Call { at: at[1] })
            },
            Way {
                at: at[0],
                function: TEXT,
                exit: Exit::IndirectJump
            },
        ],
        ways
    );
    let (m, at, size) = f(true);
    let ways = returns(&m, TEXT, size, &|_| None).unwrap();
    assert!(
        ways.contains(&constant(at[2], TEXT, at[2] - 5, 2, 2)),
        "{ways:#?}"
    );
}

/// A caller that calls again while the result is 1 (`0: call; cmp eax, 1; je 0b`), and checks
/// another value on each way of a branch: every compare on either way is read, with its jump;
/// the loop back ends at the call. The control: a register that never held the result is not
/// compared.
#[test]
fn the_compares_after_a_call_are_read_on_every_way() {
    let (m, at, size) = assemble(7, |a, l| {
        a.push(rbx).unwrap();
        a.set_label(&mut l[0]).unwrap();
        a.call(qword_ptr(0x40_2000)).unwrap();
        a.set_label(&mut l[1]).unwrap();
        a.cmp(eax, 1).unwrap();
        a.set_label(&mut l[2]).unwrap();
        a.je(l[0]).unwrap();
        a.test(eax, eax).unwrap();
        a.js(l[3]).unwrap();
        a.set_label(&mut l[4]).unwrap();
        a.cmp(eax, 3).unwrap();
        a.mov(ecx, edx).unwrap();
        a.cmp(ecx, 9).unwrap();
        a.pop(rbx).unwrap();
        a.ret().unwrap();
        a.set_label(&mut l[3]).unwrap();
        a.cmp(eax, -22).unwrap();
        a.set_label(&mut l[6]).unwrap();
        a.jne(l[4]).unwrap();
        a.xor(eax, eax).unwrap();
        a.pop(rbx).unwrap();
        a.ret().unwrap();
    });
    let read = after_call(&m, TEXT, size, at[0]).unwrap();
    assert!(read.complete);
    let values: Vec<i64> = read.compared.iter().map(|c| c.signed).collect();
    assert!(values.contains(&1) && values.contains(&0), "{read:#?}");
    assert!(values.contains(&3) && values.contains(&-22), "{read:#?}");
    assert!(!values.contains(&9), "ecx never held the result: {read:#?}");
    let one = read.compared.iter().find(|c| c.signed == 1).unwrap();
    assert_eq!(at[1], one.at);
    assert_eq!(Reg::r32(Gpr::Rax), one.reg);
    assert_eq!(
        Some(Branch {
            at: at[2],
            cond: Cond::E,
            target: at[0]
        }),
        one.jcc
    );
    let minus = read.compared.iter().find(|c| c.signed == -22).unwrap();
    assert_eq!(at[3], minus.at);
    assert_eq!(Some(at[6]), minus.jcc.map(|j| j.at));
    assert!(read.ends.contains(&End::Call { at: at[0] }), "{read:#?}");
    assert!(read
        .ends
        .iter()
        .any(|e| matches!(e, End::Returned { .. } | End::Overwritten { .. })));
    // The control: no call at that address, no reading.
    assert_eq!(None, after_call(&m, TEXT, size, at[0] + 1));
}

/// A `syscall` leaves the kernel's answer in `rax`, never the number moved there before it; `setz
/// al` and `pop rax` write it as the form does not follow. The control: the number with no
/// syscall after it is returned.
#[test]
fn an_instruction_the_form_does_not_follow_takes_rax() {
    for with in [true, false] {
        let (m, at, size) = assemble(2, |a, l| {
            a.set_label(&mut l[0]).unwrap();
            a.mov(eax, 20).unwrap();
            if with {
                a.set_label(&mut l[1]).unwrap();
                a.syscall().unwrap();
            }
            a.ret().unwrap();
        });
        let ways = returns(&m, TEXT, size, &|_| None).unwrap();
        let exit = ways[0].exit;
        if with {
            assert_eq!(Exit::NoConstant(NoConstant::Other { at: at[1] }), exit);
        } else {
            assert_eq!(
                Exit::Constant {
                    at: at[0],
                    bits: 32,
                    value: 20,
                    signed: 20
                },
                exit
            );
        }
    }
}

/// The trap a case puts in the code: `int n`, or `int3`.
#[derive(Clone, Copy, Debug)]
enum Trap {
    Int(u32),
    Int3,
}

fn trap(a: &mut CodeAssembler, t: Trap) {
    match t {
        Trap::Int(n) => a.int(n).unwrap(),
        Trap::Int3 => a.int3().unwrap(),
    }
}

/// ATL-96: the walk takes its successors from `form::flow` (ATL-98): `mov eax, 7; int 41h; ret`
/// returns 7, the path going on past the `int n`. The control: past `int3` no path reaches the
/// `ret`, so the function has no way out.
#[test]
fn a_return_is_read_past_int_n_and_not_past_int3() {
    let f = |t: Trap| {
        assemble(2, |a, l| {
            a.set_label(&mut l[0]).unwrap();
            a.mov(eax, 7).unwrap();
            trap(a, t);
            a.set_label(&mut l[1]).unwrap();
            a.ret().unwrap();
        })
    };
    for n in [0x41, 0x44, 0x45] {
        let (m, at, size) = f(Trap::Int(n));
        let ways = returns(&m, TEXT, size, &|_| None).unwrap();
        assert_eq!(vec![constant(at[1], TEXT, at[0], 7, 7)], ways, "int {n:#x}");
    }
    let (m, _, size) = f(Trap::Int3);
    assert_eq!(Some(vec![]), returns(&m, TEXT, size, &|_| None));
}

/// ATL-96: after a call, `int 45h; cmp eax, 1; ret` reads the compare, the path going on past the
/// `int n`. The control: past `int3` the path ends, holding the result, with nothing compared (the
/// walk's own rule before went on past it).
#[test]
fn a_compare_after_a_call_is_read_past_int_n_and_not_past_int3() {
    let f = |t: Trap| {
        assemble(1, |a, l| {
            a.set_label(&mut l[0]).unwrap();
            a.call(qword_ptr(0x40_2000)).unwrap();
            trap(a, t);
            a.cmp(eax, 1).unwrap();
            a.ret().unwrap();
        })
    };
    let (m, at, size) = f(Trap::Int(0x45));
    let read = after_call(&m, TEXT, size, at[0]).unwrap();
    assert_eq!(
        vec![1],
        read.compared.iter().map(|c| c.signed).collect::<Vec<_>>()
    );
    assert!(matches!(read.ends[..], [End::Returned { .. }]), "{read:#?}");
    let (m, at, size) = f(Trap::Int3);
    let read = after_call(&m, TEXT, size, at[0]).unwrap();
    assert!(read.compared.is_empty(), "{read:#?}");
    assert_eq!(vec![End::PathEnds], read.ends);
}

/// atl-107.58: after a call, `movzx eax, byte [rbx]` and `movsx eax, byte [rbx]` overwrite its
/// result, so the character compared next is not a value of it; a copy made before the load is
/// followed on. The control: the same code with a register not the result's loaded.
#[test]
fn an_extending_load_after_a_call_overwrites_its_result() {
    type Load = fn(&mut CodeAssembler);
    let read = |load: Load| {
        let (m, at, size) = assemble(1, |a, l| {
            a.set_label(&mut l[0]).unwrap();
            a.call(qword_ptr(0x40_2000)).unwrap();
            a.mov(ebp, eax).unwrap();
            load(a);
            a.cmp(eax, 0x2f).unwrap();
            a.cmp(ebp, 3).unwrap();
            a.ret().unwrap();
        });
        let read = after_call(&m, TEXT, size, at[0]).unwrap();
        read.compared.iter().map(|c| c.signed).collect::<Vec<_>>()
    };
    let loads: [Load; 4] = [
        |a| a.movzx(eax, byte_ptr(rbx)).unwrap(),
        |a| a.movsx(eax, byte_ptr(rbx)).unwrap(),
        |a| a.movsxd(rax, dword_ptr(rbx)).unwrap(),
        |a| a.mov(eax, dword_ptr(rbx)).unwrap(),
    ];
    for load in loads {
        assert_eq!(vec![3], read(load));
    }
    assert_eq!(
        vec![0x2f, 3],
        read(|a| a.movzx(edx, byte_ptr(rbx)).unwrap())
    );
}
