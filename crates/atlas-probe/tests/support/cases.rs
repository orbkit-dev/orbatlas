// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Functions whose signatures are facts by construction, each with its expected answer beside it.
//!
//! The expectations use this module's own types, not `atlas_probe`'s: an expected value that could
//! be produced by the tool under test would prove nothing. Each case exists because it is a way the
//! static prototype went wrong (`plan.md` §2), or a way a dynamic probe could.

use iced_x86::code_asm::*;

use atlas_elftest::elf::{build, Seg};

/// Where every fixture's function is placed.
pub const ADDR: u64 = 0x40_1000;

/// An argument's class, as the probe is expected to report it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// Used as an address: read, written or called through.
    Pointer,
    /// Used at a width narrower than its register, so an integer of that many bits.
    Int(u8),
    /// Arrived from a vector register, at this width where a use showed one.
    Float(Option<u8>),
    /// Seen, but nothing it did established a class. The width, where a use showed one.
    Unknown(Option<u8>),
}

/// One access through a pointer argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Field {
    pub arg: usize,
    pub offset: i64,
    pub width: u8,
    pub write: bool,
}

const fn r(arg: usize, offset: i64, width: u8) -> Field {
    Field {
        arg,
        offset,
        width,
        write: false,
    }
}

const fn w(arg: usize, offset: i64, width: u8) -> Field {
    Field {
        arg,
        offset,
        width,
        write: true,
    }
}

/// What the probe must answer.
#[derive(Debug, Clone, Copy)]
pub struct Expect {
    /// Integer-register arity, as a lower bound established by what was seen; `None` is unknown.
    pub arity: Option<usize>,
    /// Integer arguments that were themselves observed, by register index (`rdi` = 0). Arguments
    /// below the arity that are absent here are implied by position only.
    pub ints: &'static [(usize, Class)],
    /// Vector-register arguments observed, by register index (`xmm0` = 0).
    pub floats: &'static [(usize, Class)],
    /// Accesses through pointer arguments, in any order.
    pub fields: &'static [Field],
    /// `(arg, size, width)` for each `cmp [argreg], size` a static scan should report — a pattern,
    /// kept apart from `fields`.
    pub static_sizes: &'static [(usize, u64, u8)],
}

/// Supplied by the caller, not observed: how many arguments the kernel reads for a syscall
/// number. See ps4-abi decision-4 (sigprobe's decision-1) for why a syscall alone establishes nothing without it.
pub type KernelArity = &'static [(u64, usize)];

pub struct Fixture {
    pub name: &'static str,
    /// The failure this case guards against.
    pub why: &'static str,
    pub code: fn(&mut CodeAssembler) -> Result<(), IcedError>,
    pub kernel: KernelArity,
    pub expect: Expect,
}

impl Fixture {
    pub fn bytes(&self) -> Vec<u8> {
        let mut a = CodeAssembler::new(64).expect("64-bit assembler");
        (self.code)(&mut a).expect("fixture assembles");
        a.assemble(ADDR).expect("fixture assembles")
    }

    /// The function alone in an ELF with no section headers, at [`ADDR`].
    pub fn elf(&self) -> Vec<u8> {
        build(&[Seg::text(ADDR, self.bytes())], false)
    }
}

const NONE: Expect = Expect {
    arity: None,
    ints: &[],
    floats: &[],
    fields: &[],
    static_sizes: &[],
};

/// `sceKernelStat`'s shape: an entry block that is a call to a worker, and the worker a syscall.
fn stat_thunk(a: &mut CodeAssembler) -> Result<(), IcedError> {
    let mut worker = a.create_label();
    a.push(rbp)?;
    a.mov(rbp, rsp)?;
    a.call(worker)?;
    a.pop(rbp)?;
    a.ret()?;
    a.set_label(&mut worker)?;
    a.mov(eax, 188)?;
    a.mov(r10, rcx)?;
    a.syscall()?;
    a.ret()
}

pub fn all() -> Vec<Fixture> {
    vec![
        Fixture {
            name: "one_arg",
            why: "arity counting: one",
            code: |a| {
                a.mov(eax, dword_ptr(rdi))?;
                a.ret()
            },
            kernel: &[],
            expect: Expect {
                arity: Some(1),
                ints: &[(0, Class::Pointer)],
                floats: &[],
                fields: const { &[r(0, 0, 4)] },
                static_sizes: &[],
            },
        },
        Fixture {
            name: "two_args",
            why: "arity counting: two",
            code: |a| {
                a.mov(rax, qword_ptr(rdi + 8))?;
                a.mov(qword_ptr(rsi), rax)?;
                a.ret()
            },
            kernel: &[],
            expect: Expect {
                arity: Some(2),
                ints: &[(0, Class::Pointer), (1, Class::Pointer)],
                floats: &[],
                fields: const { &[r(0, 8, 8), w(1, 0, 8)] },
                static_sizes: &[],
            },
        },
        Fixture {
            name: "three_args",
            why: "arity counting: three, the third a 32-bit value stored through the first",
            code: |a| {
                a.mov(dword_ptr(rdi + 4), edx)?;
                a.mov(rax, qword_ptr(rsi))?;
                a.ret()
            },
            kernel: &[],
            expect: Expect {
                arity: Some(3),
                ints: &[(0, Class::Pointer), (1, Class::Pointer), (2, Class::Int(32))],
                floats: &[],
                fields: const { &[w(0, 4, 4), r(1, 0, 8)] },
                static_sizes: &[],
            },
        },
        Fixture {
            name: "six_args",
            why: "arity counting: all six integer registers",
            code: |a| {
                a.mov(qword_ptr(rdi), rsi)?;
                a.mov(qword_ptr(rdi + 8), rdx)?;
                a.mov(qword_ptr(rdi + 16), rcx)?;
                a.mov(qword_ptr(rdi + 24), r8)?;
                a.mov(qword_ptr(rdi + 32), r9)?;
                a.ret()
            },
            kernel: &[],
            expect: Expect {
                arity: Some(6),
                ints: &[
                    (0, Class::Pointer),
                    (1, Class::Unknown(Some(64))),
                    (2, Class::Unknown(Some(64))),
                    (3, Class::Unknown(Some(64))),
                    (4, Class::Unknown(Some(64))),
                    (5, Class::Unknown(Some(64))),
                ],
                floats: &[],
                fields: const { &[w(0, 0, 8), w(0, 8, 8), w(0, 16, 8), w(0, 24, 8), w(0, 32, 8)] },
                static_sizes: &[],
            },
        },
        Fixture {
            name: "stat_thunk",
            why: "sceKernelStat: the prototype followed the call into the worker and answered 4; \
                  mov r10, rcx is wrapper boilerplate and moves the fourth register whatever the arity",
            code: stat_thunk,
            kernel: &[(188, 2)],
            expect: Expect {
                arity: Some(2),
                ints: &[(0, Class::Unknown(None)), (1, Class::Unknown(None))],
                floats: &[],
                fields: &[],
                static_sizes: &[],
            },
        },
        Fixture {
            name: "stat_thunk_no_kernel_table",
            why: "the same wrapper with no kernel arity supplied: every register reaches the syscall \
                  whether or not it is a parameter, so nothing is established",
            code: stat_thunk,
            kernel: &[],
            expect: NONE,
        },
        Fixture {
            name: "moved_before_call",
            why: "sceKernelDebugOutText: arg0 moved to rdx and rdi overwritten before calling a \
                  vendor syscall stub; the move is a read, observable with no kernel table, while \
                  arg1 passes through untouched and stays unobserved",
            code: |a| {
                let mut stub = a.create_label();
                a.push(rbp)?;
                a.mov(rbp, rsp)?;
                a.mov(rdx, rdi)?;
                a.mov(edi, 7)?;
                a.call(stub)?;
                a.pop(rbp)?;
                a.ret()?;
                a.set_label(&mut stub)?;
                a.mov(rax, 601i64)?;
                a.mov(r10, rcx)?;
                a.syscall()?;
                a.ret()
            },
            kernel: &[],
            expect: Expect {
                arity: Some(1),
                ints: &[(0, Class::Unknown(None))],
                floats: &[],
                fields: &[],
                static_sizes: &[],
            },
        },
        Fixture {
            name: "shim_shift",
            why: "a generic syscall(2)-style shim shifts every register whatever the arity; only \
                  the move the function made before calling it counts, not the shim's",
            code: |a| {
                let mut shim = a.create_label();
                let mut inner = a.create_label();
                a.sub(rsp, 8)?;
                a.mov(rsi, rdi)?;
                a.mov(edi, 42)?;
                a.call(shim)?;
                a.add(rsp, 8)?;
                a.ret()?;
                a.set_label(&mut shim)?;
                a.mov(rax, rdi)?;
                a.mov(rdi, rsi)?;
                a.mov(rsi, rdx)?;
                a.mov(rdx, rcx)?;
                a.mov(r10, r8)?;
                a.mov(r8, r9)?;
                // A call from inside the shim: its snapshot would see the shifted registers.
                a.call(inner)?;
                a.syscall()?;
                a.ret()?;
                a.set_label(&mut inner)?;
                a.ret()
            },
            kernel: &[],
            expect: Expect {
                arity: Some(1),
                ints: &[(0, Class::Unknown(None))],
                floats: &[],
                fields: &[],
                static_sizes: &[],
            },
        },
        Fixture {
            name: "truncated_before_call",
            why: "an argument zero-extended in place before a call: read, at 32 bits",
            code: |a| {
                let mut callee = a.create_label();
                a.sub(rsp, 8)?;
                a.mov(esi, esi)?;
                a.call(callee)?;
                a.add(rsp, 8)?;
                a.ret()?;
                a.set_label(&mut callee)?;
                a.ret()
            },
            kernel: &[],
            expect: Expect {
                arity: Some(2),
                ints: &[(1, Class::Int(32))],
                floats: &[],
                fields: &[],
                static_sizes: &[],
            },
        },
        Fixture {
            name: "read_after_branch",
            why: "sceKernelDebugOutText: the second argument is read only after a branch, so a scan \
                  bounded to the entry block answered 1",
            code: |a| {
                let mut done = a.create_label();
                a.test(rdi, rdi)?;
                a.je(done)?;
                a.mov(al, byte_ptr(rsi))?;
                a.set_label(&mut done)?;
                a.ret()
            },
            kernel: &[],
            expect: Expect {
                arity: Some(2),
                ints: &[(0, Class::Unknown(None)), (1, Class::Pointer)],
                floats: &[],
                fields: const { &[r(1, 0, 1)] },
                static_sizes: &[],
            },
        },
        Fixture {
            name: "scratch_reuse",
            why: "sceKernelOpen: after the arguments are consumed, rdx, rcx, r8 and r9 are scratch, \
                  and a linear scan counted them as parameters and answered 6",
            code: |a| {
                a.mov(rax, qword_ptr(rdi))?;
                a.mov(qword_ptr(rsi), rax)?;
                a.xor(edx, edx)?;
                a.mov(ecx, 5)?;
                a.mov(r8d, 7)?;
                a.mov(r9, rcx)?;
                a.mov(qword_ptr(rsi + 8), rdx)?;
                a.mov(qword_ptr(rsi + 16), r9)?;
                a.mov(qword_ptr(rsi + 24), r8)?;
                a.ret()
            },
            kernel: &[],
            expect: Expect {
                arity: Some(2),
                ints: &[(0, Class::Pointer), (1, Class::Pointer)],
                floats: &[],
                fields: const { &[r(0, 0, 8), w(1, 0, 8), w(1, 8, 8), w(1, 16, 8), w(1, 24, 8)] },
                static_sizes: &[],
            },
        },
        Fixture {
            name: "edi",
            why: "a 32-bit use of the first register",
            code: |a| {
                a.mov(dword_ptr(rsi), edi)?;
                a.ret()
            },
            kernel: &[],
            expect: Expect {
                arity: Some(2),
                ints: &[(0, Class::Int(32)), (1, Class::Pointer)],
                floats: &[],
                fields: const { &[w(1, 0, 4)] },
                static_sizes: &[],
            },
        },
        Fixture {
            name: "rdi",
            why: "a 64-bit use of the first register; whole, so pointer or integer is not established",
            code: |a| {
                a.mov(qword_ptr(rsi), rdi)?;
                a.ret()
            },
            kernel: &[],
            expect: Expect {
                arity: Some(2),
                ints: &[(0, Class::Unknown(Some(64))), (1, Class::Pointer)],
                floats: &[],
                fields: const { &[w(1, 0, 8)] },
                static_sizes: &[],
            },
        },
        Fixture {
            name: "struct_reads",
            why: "layout: a pointer argument read at several offsets and widths",
            code: |a| {
                a.mov(eax, dword_ptr(rdi))?;
                a.mov(rcx, qword_ptr(rdi + 8))?;
                a.movzx(edx, word_ptr(rdi + 0x18))?;
                a.ret()
            },
            kernel: &[],
            expect: Expect {
                arity: Some(1),
                ints: &[(0, Class::Pointer)],
                floats: &[],
                fields: const { &[r(0, 0, 4), r(0, 8, 8), r(0, 0x18, 2)] },
                static_sizes: &[],
            },
        },
        Fixture {
            name: "out_param",
            why: "layout: an out-parameter written through, whose highest write bounds its size",
            code: |a| {
                a.mov(qword_ptr(rdi), 0)?;
                a.mov(dword_ptr(rdi + 8), 1)?;
                a.mov(byte_ptr(rdi + 0xc), 2)?;
                a.ret()
            },
            kernel: &[],
            expect: Expect {
                arity: Some(1),
                ints: &[(0, Class::Pointer)],
                floats: &[],
                fields: const { &[w(0, 0, 8), w(0, 8, 4), w(0, 0xc, 1)] },
                static_sizes: &[],
            },
        },
        Fixture {
            name: "size_prefixed",
            why: "a struct whose first field is its size, checked on entry: the probe reads 0 there, \
                  so the check fails and only that read is observed; the size is a static pattern",
            code: |a| {
                let mut bad = a.create_label();
                a.cmp(dword_ptr(rdi), 0x28)?;
                a.jne(bad)?;
                a.mov(rax, qword_ptr(rdi + 8))?;
                a.mov(qword_ptr(rdi + 0x20), rax)?;
                a.xor(eax, eax)?;
                a.ret()?;
                a.set_label(&mut bad)?;
                a.mov(eax, 22)?;
                a.ret()
            },
            kernel: &[],
            expect: Expect {
                arity: Some(1),
                ints: &[(0, Class::Pointer)],
                floats: &[],
                fields: const { &[r(0, 0, 4)] },
                static_sizes: &[(0, 0x28, 4)],
            },
        },
        Fixture {
            name: "wide_accesses",
            why: "x86jit delivers a 32-byte store as four 8-byte traps; reporting each as a field \
                  gave sceKernelGetModuleInfoFromAddr 53 fields of width 8 for 32-byte vmovups",
            code: |a| {
                a.vxorps(ymm0, ymm0, ymm0)?;
                a.vmovups(ymmword_ptr(rdi + 0x40), ymm0)?;
                a.vmovups(ymmword_ptr(rdi + 0x20), ymm0)?;
                a.movups(xmmword_ptr(rdi + 0x10), xmm0)?;
                a.mov(qword_ptr(rdi), 0)?;
                a.vmovups(ymm1, ymmword_ptr(rdi + 0x80))?;
                a.ret()
            },
            kernel: &[],
            expect: Expect {
                arity: Some(1),
                ints: &[(0, Class::Pointer)],
                floats: &[],
                fields: const { &[w(0, 0x40, 32), w(0, 0x20, 32), w(0, 0x10, 16), w(0, 0, 8), r(0, 0x80, 32)] },
                static_sizes: &[],
            },
        },
        Fixture {
            name: "double_in_xmm0",
            why: "a float argument, stored whole",
            code: |a| {
                a.movsd_2(qword_ptr(rdi), xmm0)?;
                a.ret()
            },
            kernel: &[],
            expect: Expect {
                arity: Some(1),
                ints: &[(0, Class::Pointer)],
                floats: &[(0, Class::Float(Some(64)))],
                fields: const { &[w(0, 0, 8)] },
                static_sizes: &[],
            },
        },
        Fixture {
            name: "float_in_xmm0",
            why: "a float argument at 32 bits",
            code: |a| {
                a.movss(dword_ptr(rdi), xmm0)?;
                a.ret()
            },
            kernel: &[],
            expect: Expect {
                arity: Some(1),
                ints: &[(0, Class::Pointer)],
                floats: &[(0, Class::Float(Some(32)))],
                fields: const { &[w(0, 0, 4)] },
                static_sizes: &[],
            },
        },
        Fixture {
            name: "double_used_not_stored",
            why: "a float argument that only feeds arithmetic never reaches memory, so a probe that \
                  waited for its planted value to be stored saw nothing (ABI-38)",
            code: |a| {
                a.addsd(xmm0, xmm0)?;
                a.cvttsd2si(eax, xmm0)?;
                a.ret()
            },
            kernel: &[],
            expect: Expect {
                arity: None,
                ints: &[],
                floats: &[(0, Class::Float(None))],
                fields: &[],
                static_sizes: &[],
            },
        },
        Fixture {
            name: "zeroed_xmm0_is_no_argument",
            why: "xorps xmm0, xmm0 names xmm0 as a source but reads nothing; only xmm1 carries a \
                  value in (ABI-38)",
            code: |a| {
                a.xorps(xmm0, xmm0)?;
                a.addsd(xmm0, xmm1)?;
                a.cvttsd2si(eax, xmm0)?;
                a.ret()
            },
            kernel: &[],
            expect: Expect {
                arity: None,
                ints: &[],
                floats: &[(1, Class::Float(None))],
                fields: &[],
                static_sizes: &[],
            },
        },
        Fixture {
            name: "all_ones_idiom_is_no_argument",
            why: "vpcmpeqd xmm0, xmm0, xmm0 sets all ones whatever xmm0 held; libkernel's sigfillset \
                  opens with it, and a probe that counted it as a read gave sigfillset a float \
                  argument (ABI-38)",
            code: |a| {
                a.vpcmpeqd(xmm0, xmm0, xmm0)?;
                a.vmovdqu(xmmword_ptr(rdi), xmm0)?;
                a.ret()
            },
            kernel: &[],
            expect: Expect {
                arity: Some(1),
                ints: &[(0, Class::Pointer)],
                floats: &[],
                fields: const { &[w(0, 0, 16)] },
                static_sizes: &[],
            },
        },
        Fixture {
            name: "scalar_convert_is_no_argument",
            why: "cvtsi2sd and vcvtsi2sd keep the upper bits of a vector register without reading \
                  the value in it; a probe that counted that as a read found float arguments in \
                  integer code (ABI-38). The integers they convert are read, and are arguments \
                  (ABI-130)",
            code: |a| {
                a.cvtsi2sd(xmm0, rdi)?;
                a.vcvtsi2sd(xmm1, xmm1, rsi)?;
                a.addsd(xmm0, xmm1)?;
                a.cvttsd2si(eax, xmm0)?;
                a.ret()
            },
            kernel: &[],
            expect: Expect {
                arity: Some(2),
                ints: &[(0, Class::Unknown(None)), (1, Class::Unknown(None))],
                floats: &[],
                fields: &[],
                static_sizes: &[],
            },
        },
        Fixture {
            name: "callback",
            why: "a pointer called through rather than read",
            code: |a| {
                a.sub(rsp, 8)?;
                a.call(rdi)?;
                a.add(rsp, 8)?;
                a.ret()
            },
            kernel: &[],
            expect: Expect {
                arity: Some(1),
                ints: &[(0, Class::Pointer)],
                floats: &[],
                fields: &[],
                static_sizes: &[],
            },
        },
        Fixture {
            name: "identity",
            why: "an argument observed only by coming back in rax",
            code: |a| {
                a.mov(rax, rdi)?;
                a.ret()
            },
            kernel: &[],
            expect: Expect {
                arity: Some(1),
                ints: &[(0, Class::Unknown(Some(64)))],
                floats: &[],
                fields: &[],
                static_sizes: &[],
            },
        },
        Fixture {
            name: "reveals_nothing",
            why: "no argument register read, neither a syscall nor a memory access, and the result \
                  is no argument: the honest answer is unknown, and that is a pass",
            code: |a| {
                a.mov(eax, 42)?;
                a.add(eax, 1)?;
                a.ret()
            },
            kernel: &[],
            expect: NONE,
        },
        Fixture {
            name: "sum_of_two",
            why: "two arguments added in an address computation, the planted values lost in the \
                  sum: this case once expected unknown, and a read is a use whatever follows (ABI-130)",
            code: |a| {
                a.lea(eax, dword_ptr(rdi + rsi))?;
                a.ret()
            },
            kernel: &[],
            expect: Expect {
                arity: Some(2),
                ints: &[(0, Class::Unknown(None)), (1, Class::Unknown(None))],
                ..NONE
            },
        },
        Fixture {
            name: "arithmetic_only",
            why: "sceKernelUsleep: the first argument divided into a timespec on the stack; the \
                  planted value reaches no compare, address or call whole, and the floor was lost \
                  (ABI-130)",
            code: |a| usleep_arithmetic(a, false),
            kernel: &[],
            expect: Expect {
                arity: Some(1),
                ints: &[(0, Class::Int(32))],
                ..NONE
            },
        },
        Fixture {
            name: "arithmetic_on_a_constant",
            why: "the control: the same arithmetic on a constant written into edi first reads no \
                  argument (ABI-130)",
            code: |a| usleep_arithmetic(a, true),
            kernel: &[],
            expect: NONE,
        },
        Fixture {
            name: "copy_then_read",
            why: "rcx copied to r10 and the copy multiplied: a move is a use once its copy is read \
                  (ABI-130)",
            code: |a| {
                a.mov(r10, rcx)?;
                a.imul_3(r10, r10, 3)?;
                a.mov(eax, r10d)?;
                a.ret()
            },
            kernel: &[],
            expect: Expect {
                arity: Some(4),
                ints: &[(3, Class::Unknown(None))],
                ..NONE
            },
        },
        Fixture {
            name: "copy_never_read",
            why: "the control: a syscall wrapper's mov r10, rcx moves the fourth register whatever \
                  the arity; a copy nobody reads is no use, nor are pushes that save registers \
                  (ABI-130)",
            code: |a| {
                a.push(rdi)?;
                a.push(rsi)?;
                a.mov(r10, rcx)?;
                a.pop(rsi)?;
                a.pop(rdi)?;
                a.xor(eax, eax)?;
                a.ret()
            },
            kernel: &[],
            expect: NONE,
        },
    ]
}

/// sceKernelUsleep's arithmetic (libkernel 0x14bfd, firmware 11.00): the quotient of edi by 1000000
/// and the remainder times 1000 stored to the stack. With `constant`, edi is written first.
fn usleep_arithmetic(a: &mut CodeAssembler, constant: bool) -> Result<(), IcedError> {
    a.sub(rsp, 0x18)?;
    if constant {
        a.mov(edi, 1_234_567)?;
    }
    a.mov(eax, edi)?;
    a.imul_3(rax, rax, 0x431b_de83)?;
    a.shr(rax, 0x32)?;
    a.imul_3(ecx, eax, 1_000_000)?;
    a.sub(edi, ecx)?;
    a.imul_3(ecx, edi, 1000)?;
    a.mov(qword_ptr(rsp + 8), rcx)?;
    a.mov(qword_ptr(rsp), rax)?;
    a.xor(eax, eax)?;
    a.add(rsp, 0x18)?;
    a.ret()
}
