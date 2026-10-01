// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A read-modify-write through a trap region (ps4-abi ABI-101): x86jit re-traps one forever, so the sandbox
//! runs it against plain memory holding the value the probe answered, and reports the read, then the
//! write. Each family is checked against the same instruction run on memory that really holds that
//! value, and each check's control answers another value and sees the result move with it.

mod support;

use atlas_probe::{probe, Access, Arity, End, Module, ProbeConfig, Sandbox, Stop};
use iced_x86::code_asm::*;
use support::elf::{build, Seg};
use x86jit_core::Reg;

const TEXT: u64 = 0x40_1000;
const DATA: u64 = 0x40_3000;

/// The registers `setcc` leaves CF, ZF, SF, OF and PF in.
const FLAGS: [Reg; 5] = [Reg::Rdx, Reg::R8, Reg::R9, Reg::R10, Reg::Rbx];

/// `body` on `[rdi]`, then its flags into [`FLAGS`] and a return.
fn assemble(body: &dyn Fn(&mut CodeAssembler) -> Result<(), IcedError>) -> Vec<u8> {
    let mut a = CodeAssembler::new(64).unwrap();
    body(&mut a).unwrap();
    a.setb(dl).unwrap();
    a.sete(r8b).unwrap();
    a.sets(r9b).unwrap();
    a.seto(r10b).unwrap();
    a.setp(bl).unwrap();
    a.ret().unwrap();
    a.assemble(TEXT).unwrap()
}

fn module(code: Vec<u8>, data: u64) -> Module {
    Module::parse(&build(
        &[
            Seg::text(TEXT, code),
            Seg::data(DATA, data.to_le_bytes().to_vec(), 1),
        ],
        false,
    ))
    .unwrap()
}

/// What a run left: rax, rcx, the flags, and the operand's value after it (`None`: not written).
type Outcome = (u64, u64, [u64; 5], Option<u64>);

fn start(module: &Module, pointer: u64) -> Sandbox {
    let mut s = Sandbox::new(module, 1000).unwrap();
    s.enter(TEXT);
    s.set_reg(Reg::Rdi, pointer);
    s.set_reg(Reg::Rax, 7);
    s.set_reg(Reg::Rcx, 0x33);
    s
}

/// The instruction on memory really holding `value`.
fn on_memory(code: &[u8], value: u64) -> Outcome {
    let m = module(code.to_vec(), value);
    let mut s = start(&m, 0);
    let p = s.guest(DATA);
    s.set_reg(Reg::Rdi, p);
    assert_eq!(s.run(), Stop::Returned);
    let after = s.read_u64(p).unwrap();
    (
        s.reg(Reg::Rax),
        s.reg(Reg::Rcx),
        FLAGS.map(|r| s.reg(r)),
        (after != value).then_some(after),
    )
}

/// The instruction on a probe region, its read answered with `value`. Also what it reported: one
/// read, then at most one write, of `size` bytes.
fn on_probe(code: &[u8], value: u64, size: u8) -> Outcome {
    let m = module(code.to_vec(), 0);
    let p = Sandbox::probe_pointer(0);
    let mut s = start(&m, p);
    let (mut reads, mut written) = (0, None);
    loop {
        match s.run() {
            Stop::ProbeRead { addr, size: n } => {
                assert_eq!((addr, n, reads, written), (p, size, 0, None));
                reads += 1;
                s.complete_read(value);
            }
            Stop::ProbeWrite {
                addr,
                size: n,
                value,
            } => {
                assert_eq!((addr, n, reads, written), (p, size, 1, None));
                written = Some(value);
                s.complete_write();
            }
            Stop::Returned => break,
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(reads, 1);
    let mask = if size == 8 {
        u64::MAX
    } else {
        (1 << (size * 8)) - 1
    };
    // A write of the value that was there is not told apart from none on memory.
    let written = written.filter(|&w| w != value & mask);
    (
        s.reg(Reg::Rax),
        s.reg(Reg::Rcx),
        FLAGS.map(|r| s.reg(r)),
        written,
    )
}

fn family(name: &str, size: u8, body: &dyn Fn(&mut CodeAssembler) -> Result<(), IcedError>) {
    let code = assemble(body);
    for value in [7u64, 5] {
        assert_eq!(
            on_memory(&code, value),
            on_probe(&code, value, size),
            "{name} with {value}"
        );
    }
    // The control: the answered value reaches the result. Answer 5 where memory holds 7.
    assert_ne!(
        on_memory(&code, 7),
        on_probe(&code, 5, size),
        "{name}: the answer made no difference"
    );
}

#[test]
fn lock_xadd_runs_as_its_read_then_its_write() {
    family("lock xadd", 4, &|a| a.lock().xadd(dword_ptr(rdi), ecx));
}

#[test]
fn xchg_runs_as_its_read_then_its_write() {
    family("xchg", 8, &|a| a.xchg(qword_ptr(rdi), rcx));
}

/// Taken when rax (7) equals the operand: rcx is stored. Not taken otherwise: rax gets the operand,
/// and nothing is written.
#[test]
fn lock_cmpxchg_runs_both_ways() {
    family("lock cmpxchg", 4, &|a| {
        a.lock().cmpxchg(dword_ptr(rdi), ecx)
    });
}

#[test]
fn lock_add_inc_and_bts_run_with_their_flags() {
    family("lock add", 4, &|a| {
        a.lock().add(dword_ptr(rdi), 0x7fff_fffc)
    });
    family("lock inc", 8, &|a| a.lock().inc(qword_ptr(rdi)));
    family("lock bts", 2, &|a| a.lock().bts(word_ptr(rdi), 1));
    family("lock sub byte", 1, &|a| a.lock().sub(byte_ptr(rdi), cl));
}

/// Without a lock prefix x86jit takes another path, a load and a store: the load re-trapped after
/// the store was acknowledged.
#[test]
fn a_plain_read_modify_write_runs_as_its_read_then_its_write() {
    family("add", 4, &|a| a.add(dword_ptr(rdi), ecx));
    family("neg", 8, &|a| a.neg(qword_ptr(rdi)));
    family("shl", 2, &|a| a.shl(word_ptr(rdi), 3));
}

/// Through the probe: the run returns, and the access is a read and a write of four bytes at
/// offset 0. It used to loop until the budget with only the write recorded. The control is the
/// same function with a budget too small to finish, which does end by the budget.
#[test]
fn a_probed_lock_xadd_returns_with_its_read_and_its_write() {
    let code = {
        let mut a = CodeAssembler::new(64).unwrap();
        a.mov(eax, 1).unwrap();
        a.lock().xadd(dword_ptr(rdi), eax).unwrap();
        a.ret().unwrap();
        a.assemble(TEXT).unwrap()
    };
    let m = module(code, 0);
    let sig = probe(&m, TEXT, &ProbeConfig::default()).unwrap();
    assert_eq!(sig.end, End::Returned, "{sig:#?}");
    assert_eq!(sig.arity, Arity::AtLeast(1));
    let got: Vec<_> = sig
        .fields
        .iter()
        .map(|f| (f.arg, f.offset, f.width, f.access, f.zero))
        .collect();
    assert_eq!(
        got,
        [
            (0, 0, 4, Access::Read, None),
            (0, 0, 4, Access::Write, Some(false))
        ]
    );
    let short = ProbeConfig {
        budget: 1,
        ..ProbeConfig::default()
    };
    assert_eq!(probe(&m, TEXT, &short).unwrap().end, End::Budget);
}

/// An operand the sandbox cannot move — its address comes from the register the instruction
/// writes — ends the run as what it is, never as a budget. The control: the same exchange with
/// another register is run.
#[test]
fn a_read_modify_write_it_cannot_run_is_its_own_end() {
    let run = |body: &dyn Fn(&mut CodeAssembler) -> Result<(), IcedError>| {
        let mut a = CodeAssembler::new(64).unwrap();
        a.mov(rax, qword_ptr(rdi)).unwrap();
        body(&mut a).unwrap();
        a.ret().unwrap();
        let m = module(a.assemble(TEXT).unwrap(), 0);
        probe(&m, TEXT, &ProbeConfig::default()).unwrap()
    };
    let stuck = run(&|a| a.xchg(qword_ptr(rdi), rdi));
    assert_eq!(stuck.end, End::ReadModifyWrite { addr: TEXT + 3 });
    assert_eq!(
        atlas_probe::to_json(&stuck, &atlas_probe::Inputs::default())["end"]["kind"],
        "read_modify_write"
    );
    assert_eq!(run(&|a| a.xchg(qword_ptr(rdi), rsi)).end, End::Returned);
}

/// ps4-abi ABI-111: a register the instruction reads as a value is never the one moved. `add [rdi], rdi`
/// adds the pointer itself, so moving rdi to the scratch would add the scratch's address and record
/// that sum as the write: the run ends as a read-modify-write it cannot run. Where the address has a
/// second register no operand reads, that one is moved, and the write is the answer plus the real
/// rdi. The control: `add [rdi], rsi`, with rdi only the address, runs.
#[test]
fn a_register_the_instruction_reads_is_never_moved() {
    let p = Sandbox::probe_pointer(0);
    let run = |body: &dyn Fn(&mut CodeAssembler) -> Result<(), IcedError>| {
        let mut a = CodeAssembler::new(64).unwrap();
        body(&mut a).unwrap();
        a.ret().unwrap();
        let m = module(a.assemble(TEXT).unwrap(), 0);
        let mut s = Sandbox::new(&m, 1000).unwrap();
        s.enter(TEXT);
        s.set_reg(Reg::Rdi, p);
        s.set_reg(Reg::Rsi, 0);
        let mut written = None;
        loop {
            match s.run() {
                Stop::ProbeRead { .. } => s.complete_read(5),
                Stop::ProbeWrite { value, .. } => {
                    written = Some(value);
                    s.complete_write();
                }
                other => return (other, written),
            }
        }
    };
    assert_eq!(
        (Stop::ReadModifyWrite { addr: TEXT }, None),
        run(&|a| a.add(qword_ptr(rdi), rdi))
    );
    assert_eq!(
        (Stop::Returned, Some(5u64.wrapping_add(p))),
        run(&|a| a.add(qword_ptr(rdi + rsi), rdi))
    );
    assert_eq!(
        (Stop::Returned, Some(5)),
        run(&|a| a.add(qword_ptr(rdi), rsi))
    );
}
