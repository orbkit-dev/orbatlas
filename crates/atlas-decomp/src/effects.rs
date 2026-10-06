// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What a function's instructions do with values (ATL-29, ATL-30): the value each call is given in
//! each argument register, the value each store to the image's data writes, the value each return
//! leaves in `rax`, and the strings the code loads. Read from the instructions alone, never from the
//! C, so a person's names do not move it.
//!
//! A value is followed back to the one instruction that wrote its register on every path to where
//! it is used: the last writer before it in address order, with no branch from outside that
//! stretch leading into it. A call writes every register it may clobber, so a value that crosses
//! a call is that call's result only in `rax`; a register written by anything else (a `cmov`, an
//! arithmetic) is no call's result. Where the paths do not agree, or the writer is not one this
//! reads, the value is [`Value::Unknown`]: nothing is guessed.

use std::collections::BTreeMap;

use atlas_image::image::{Image, Jump};
use iced_x86::{FlowControl, Instruction, InstructionInfoFactory, Mnemonic, OpKind, Register};

use crate::compiler::{rip, written};
use crate::listing::{decode_range, jump, string_at, INT_REGS, LIMIT};

/// A value at a point of the code, as the instruction that wrote it says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// The address of a string of the image (`lea r, [s]`): its address and its text.
    String {
        at: u64,
        text: String,
    },
    /// Another address of the image taken (`lea r, [a]`): a function's, or a datum's.
    Address(u64),
    /// An address in the frame (`lea r, [rbp-0x40]`): a buffer of the function's own.
    Frame(String),
    /// What the call at `call` returned in `rax`.
    Result {
        call: u64,
    },
    /// A word of the image's data read (`mov r, [g]`): its address and width in bytes.
    Global {
        at: u64,
        width: u64,
    },
    /// A constant.
    Constant(u64),
    Unknown,
}

/// A call, and what it is given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallSite {
    /// The call instruction.
    pub at: u64,
    /// Where it leads: an export, an import, an unexported start, or nothing known.
    pub jump: Option<Jump>,
    /// The value of each integer argument register (`rdi` … `r9`) at the call.
    pub args: Vec<Value>,
    /// ATL-45: for each argument, the instruction whose write of a register reaches it on every
    /// path, register copies followed back (the value's definition), and that register by its
    /// 64-bit name (`RAX`, `R15`); `None` where no one write does.
    pub origins: Vec<Option<(u64, String)>>,
    /// The compiler put `ud2` right after it: the call is not expected to return.
    pub noreturn: bool,
}

/// A store to the image's data: `mov [g], r` or `mov [g], imm`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    pub at: u64,
    pub global: u64,
    pub width: u64,
    pub value: Value,
}

/// ATL-45: an instruction touching the frame at `rbp` plus `displacement` (negative below it):
/// what it does there, and how many bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameUse {
    pub at: u64,
    pub displacement: i64,
    pub width: u64,
    pub access: FrameAccess,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameAccess {
    /// `mov [rbp-x], r` or `mov [rbp-x], imm`: the value written.
    Store(Value),
    /// Any other instruction reading or updating it in place.
    Load,
    /// `lea r, [rbp-x]`: its address taken.
    Address,
}

/// A return, and what it leaves in `rax`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Returned {
    pub at: u64,
    pub value: Value,
    /// The instruction that wrote `rax` last on every path to the return, where one did.
    pub written_at: Option<u64>,
}

/// What one function's instructions do with values.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Effects {
    pub start: u64,
    pub calls: Vec<CallSite>,
    pub stores: Vec<Stored>,
    pub returns: Vec<Returned>,
    /// Each string the code loads the address of: the instruction, the string's address and text.
    pub strings: Vec<(u64, u64, String)>,
    /// Each address of the image an instruction takes (`lea r, [rip+a]`): the instruction and the
    /// address (ATL-48), strings among them.
    pub taken: Vec<(u64, u64)>,
    /// ATL-45: each instruction touching the frame below or above `rbp`, in address order.
    pub frame: Vec<FrameUse>,
    /// ATL-45: whether the function sets up `rbp` as its frame first (`push rbp; mov rbp, rsp`),
    /// so that `rbp` plus `d` is the stack at its entry plus `d - 8`.
    pub framed: bool,
}

impl Effects {
    /// The call at `at`, where one is.
    pub fn call(&self, at: u64) -> Option<&CallSite> {
        self.calls.iter().find(|c| c.at == at)
    }
}

/// The function's instructions, and every branch into them by its target's index.
struct Body {
    insns: Vec<Instruction>,
    into: BTreeMap<usize, Vec<usize>>,
    info: InstructionInfoFactory,
}

impl Body {
    fn of(image: &Image, start: u64) -> Result<Body, String> {
        let insns = match image.unexported(start) {
            Some((end, _)) => decode_range(image, start, end)?,
            None => image.decode(start, LIMIT)?,
        };
        Ok(Body::from(insns))
    }

    fn from(insns: Vec<Instruction>) -> Body {
        let index: BTreeMap<u64, usize> =
            insns.iter().enumerate().map(|(i, x)| (x.ip(), i)).collect();
        let mut into: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (i, insn) in insns.iter().enumerate() {
            let branches = matches!(
                insn.flow_control(),
                FlowControl::ConditionalBranch | FlowControl::UnconditionalBranch
            );
            if let Some(t) = branches
                .then(|| crate::listing::direct_target(insn))
                .flatten()
                .and_then(|t| index.get(&t))
            {
                into.entry(*t).or_default().push(i);
            }
        }
        Body {
            insns,
            into,
            info: InstructionInfoFactory::new(),
        }
    }

    /// The index of the instruction whose write of `r` reaches instruction `at` on every path: the
    /// last writer before it, where every branch into the stretch between them comes from inside
    /// it and every instruction of it is reached. `None` where there is no such writer.
    fn reaching(&mut self, at: usize, r: Register) -> Option<usize> {
        let mut d = at;
        let found = loop {
            d = d.checked_sub(1)?;
            let x = self.insns[d];
            if written(&mut self.info, &x).contains(&r) {
                break d;
            }
        };
        for k in found + 1..=at {
            let sources = self.into.get(&k);
            if sources.is_some_and(|s| s.iter().any(|&s| s < found || s >= at)) {
                return None;
            }
            // An instruction no fall-through reaches is reached only by a branch into it.
            let falls = matches!(
                self.insns[k - 1].flow_control(),
                FlowControl::Next | FlowControl::ConditionalBranch | FlowControl::Call
            ) && self.insns[k - 1].mnemonic() != Mnemonic::Ud2;
            if !falls && sources.is_none() {
                return None;
            }
        }
        Some(found)
    }

    /// The value of `r` at instruction `at`, followed through at most a few register copies.
    fn value(
        &mut self,
        image: &Image,
        at: usize,
        r: Register,
        depth: usize,
    ) -> (Value, Option<usize>) {
        let Some(d) = self.reaching(at, r) else {
            return (Value::Unknown, None);
        };
        let x = self.insns[d];
        let value = match x.mnemonic() {
            Mnemonic::Call => {
                if r == Register::RAX {
                    Value::Result { call: x.ip() }
                } else {
                    Value::Unknown
                }
            }
            _ if x.op_count() < 2
                || x.op0_kind() != OpKind::Register
                || x.op0_register().full_register() != r =>
            {
                Value::Unknown
            }
            Mnemonic::Lea => match rip(&x) {
                Some(a) => match string_at(image, a) {
                    Some(text) => Value::String { at: a, text },
                    None => Value::Address(a),
                },
                None if x.memory_base() == Register::RBP && x.memory_index() == Register::None => {
                    Value::Frame(frame(x.memory_displacement64() as i64))
                }
                None => Value::Unknown,
            },
            Mnemonic::Mov => match x.op1_kind() {
                OpKind::Register if depth < 4 => {
                    return self.value(image, d, x.op1_register().full_register(), depth + 1);
                }
                OpKind::Memory => match rip(&x) {
                    Some(a) => Value::Global {
                        at: a,
                        width: x.memory_size().size() as u64,
                    },
                    None => Value::Unknown,
                },
                OpKind::Immediate8
                | OpKind::Immediate16
                | OpKind::Immediate32
                | OpKind::Immediate64
                | OpKind::Immediate8to32
                | OpKind::Immediate8to64
                | OpKind::Immediate32to64 => Value::Constant(x.immediate(1)),
                _ => Value::Unknown,
            },
            Mnemonic::Xor
                if x.op1_kind() == OpKind::Register && x.op1_register().full_register() == r =>
            {
                Value::Constant(0)
            }
            _ => Value::Unknown,
        };
        (value, Some(d))
    }
}

impl Body {
    /// The instruction at index `d` as a value's definition (ATL-45): its address, and the
    /// register it writes by its 64-bit name (a call's, `RAX`).
    fn origin(&self, d: usize) -> (u64, String) {
        let x = self.insns[d];
        let register = if x.flow_control() == FlowControl::Call {
            Register::RAX
        } else {
            x.op0_register().full_register()
        };
        (x.ip(), format!("{register:?}"))
    }
}

/// What instruction `i` does at `rbp` plus a displacement, where it touches the frame there
/// (ATL-45): its address taken, a store of a register or a constant, or a read.
fn frame_use(body: &mut Body, image: &Image, i: usize) -> Option<FrameUse> {
    let x = body.insns[i];
    let memory = (0..x.op_count()).any(|k| x.op_kind(k) == OpKind::Memory);
    if !memory || x.memory_base() != Register::RBP || x.memory_index() != Register::None {
        return None;
    }
    let displacement = x.memory_displacement64() as i64;
    let width = x.memory_size().size() as u64;
    let access = if x.mnemonic() == Mnemonic::Lea {
        FrameAccess::Address
    } else if x.mnemonic() == Mnemonic::Mov && x.op0_kind() == OpKind::Memory {
        FrameAccess::Store(match x.op1_kind() {
            OpKind::Register => body.value(image, i, x.op1_register().full_register(), 0).0,
            OpKind::Immediate8
            | OpKind::Immediate16
            | OpKind::Immediate32
            | OpKind::Immediate8to32
            | OpKind::Immediate8to64
            | OpKind::Immediate32to64 => Value::Constant(x.immediate(1)),
            _ => Value::Unknown,
        })
    } else {
        FrameAccess::Load
    };
    Some(FrameUse {
        at: x.ip(),
        displacement,
        width,
        access,
    })
}

/// `rbp-0x40`, as the listing writes a frame slot.
fn frame(displacement: i64) -> String {
    if displacement < 0 {
        format!("rbp-{:#x}", displacement.unsigned_abs())
    } else {
        format!("rbp+{displacement:#x}")
    }
}

/// The register an argument position is passed in.
fn arg_register(position: usize) -> Register {
    match INT_REGS[position] {
        "rdi" => Register::RDI,
        "rsi" => Register::RSI,
        "rdx" => Register::RDX,
        "rcx" => Register::RCX,
        "r8" => Register::R8,
        _ => Register::R9,
    }
}

/// What the function starting at `start` of `image` does with values: see [`Effects`].
pub fn of(image: &Image, start: u64) -> Result<Effects, String> {
    let mut body = Body::of(image, start)?;
    let mut out = Effects {
        start,
        ..Effects::default()
    };
    let none = std::collections::BTreeSet::new();
    out.framed = matches!(
        body.insns.get(..2),
        Some([push, mov]) if push.mnemonic() == Mnemonic::Push
            && push.op0_register() == Register::RBP
            && mov.mnemonic() == Mnemonic::Mov
            && mov.op0_register() == Register::RBP
            && mov.op1_register() == Register::RSP
    );
    for i in 0..body.insns.len() {
        let x = body.insns[i];
        if let Some(a) = (x.mnemonic() == Mnemonic::Lea).then(|| rip(&x)).flatten() {
            if let Some(text) = string_at(image, a) {
                out.strings.push((x.ip(), a, text));
            }
            out.taken.push((x.ip(), a));
        }
        match x.flow_control() {
            FlowControl::Call | FlowControl::IndirectCall => {
                let (mut args, mut origins) = (Vec::new(), Vec::new());
                for p in 0..INT_REGS.len() {
                    let (v, d) = body.value(image, i, arg_register(p), 0);
                    args.push(v);
                    origins.push(d.map(|d| body.origin(d)));
                }
                out.calls.push(CallSite {
                    at: x.ip(),
                    jump: jump(image, &x, &none, &mut |_| {}),
                    args,
                    origins,
                    noreturn: body
                        .insns
                        .get(i + 1)
                        .is_some_and(|n| n.mnemonic() == Mnemonic::Ud2),
                });
            }
            FlowControl::Return => {
                let (value, d) = body.value(image, i, Register::RAX, 0);
                out.returns.push(Returned {
                    at: x.ip(),
                    value,
                    written_at: d.map(|d| body.insns[d].ip()),
                });
            }
            _ => {}
        }
        // ATL-45: the frame at rbp, touched.
        if let Some(u) = frame_use(&mut body, image, i) {
            out.frame.push(u);
        }
        // A store to the image's data, of a register or a constant.
        if x.mnemonic() == Mnemonic::Mov && x.op0_kind() == OpKind::Memory && x.op_count() == 2 {
            if let Some(g) = rip(&x) {
                let width = x.memory_size().size() as u64;
                let value = match x.op1_kind() {
                    OpKind::Register => body.value(image, i, x.op1_register().full_register(), 0).0,
                    OpKind::Immediate8
                    | OpKind::Immediate16
                    | OpKind::Immediate32
                    | OpKind::Immediate8to32
                    | OpKind::Immediate8to64
                    | OpKind::Immediate32to64 => Value::Constant(x.immediate(1)),
                    _ => Value::Unknown,
                };
                out.stores.push(Stored {
                    at: x.ip(),
                    global: g,
                    width,
                    value,
                });
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(bytes: &[u8]) -> Body {
        let mut d = iced_x86::Decoder::with_ip(64, bytes, 0x1000, iced_x86::DecoderOptions::NONE);
        let mut insns = Vec::new();
        while d.can_decode() {
            insns.push(d.decode());
        }
        Body::from(insns)
    }

    /// The writer of `rax` at the store (`mov [rip], eax`, the fifth instruction).
    fn writer(bytes: &[u8]) -> Option<usize> {
        body(bytes).reaching(4, Register::RAX)
    }

    /// A value is followed back to the one instruction that wrote it on every path: the call,
    /// across a compare and a branch past nothing. The controls: a write on one path only (the
    /// branch skips the `xor`) leaves no single writer, and a branch from before the call into
    /// the stretch leaves none either.
    #[test]
    fn a_value_is_the_one_write_that_reaches_it_on_every_path() {
        // call +0; test edi, edi; je +2; nop; nop; mov [rip], eax; ret
        let both = [
            0xe8, 0, 0, 0, 0, 0x85, 0xff, 0x74, 0x02, 0x90, 0x90, 0x89, 0x05, 0, 0, 0, 0, 0xc3,
        ];
        assert_eq!(Some(0), body(&both).reaching(5, Register::RAX));
        // The same with `xor eax, eax` on the path the branch skips.
        let one = [
            0xe8, 0, 0, 0, 0, 0x85, 0xff, 0x74, 0x02, 0x31, 0xc0, 0x89, 0x05, 0, 0, 0, 0, 0xc3,
        ];
        assert_eq!(None, writer(&one));
        // test edi, edi; je +5 (into the stretch, past the call); call +0; mov [rip], eax; ret
        let around = [
            0x85, 0xff, 0x74, 0x05, 0xe8, 0, 0, 0, 0, 0x89, 0x05, 0, 0, 0, 0, 0xc3,
        ];
        assert_eq!(None, body(&around).reaching(3, Register::RAX));
        // The control's control: with the branch landing on the call, the call reaches.
        let onto = [
            0x85, 0xff, 0x74, 0x00, 0xe8, 0, 0, 0, 0, 0x89, 0x05, 0, 0, 0, 0, 0xc3,
        ];
        assert_eq!(Some(2), body(&onto).reaching(3, Register::RAX));
    }
}
