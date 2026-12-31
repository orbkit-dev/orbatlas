// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Whether a function passes a parameter on unchanged to a system call (atl-107.92), read from its
//! code. Of such a parameter the function shows nothing but that, so its meaning may be read at a
//! call of the function in another image ([`super::caller`]).
//!
//! `atlas_measure::reach`'s walk says what each register holds, where the code goes on and what it
//! calls. Asked on top of it: on every way through the function the parameter's register has to reach
//! a `syscall` instruction, or a call of or a jump to a system call stub, before anything reads or
//! changes it. One move is no reading: `mov r10, rcx`, which a system call's fourth argument needs.
//! From there on r10 holds the parameter too, and is held to the same. A system call keeps the
//! registers, so what runs after it, in this function or in one that is called or jumped to, still
//! finds the parameter and may not read it. All of a stub is read so, whatever it begins with, and so
//! is what sets errno: a jump through a register is followed where the code shows the address. One that
//! is not followed is refused while the parameter is in its own register, and wherever it may stay in
//! its function ([`super::ways`]): the cases of a switch find the parameter in r10. A target that
//! the image's list of functions does not have, as hand-written assembly without unwind information,
//! is read from its address on, by the same rules. A `ret` or a jump that finds something else than
//! the return address on the stack is refused. What is not followed is refused with its reason, never
//! guessed.

use std::collections::{BTreeMap, BTreeSet};

use atlas_choices::names::integer_index;
use atlas_image::image::Image;
use atlas_measure::reach::value::{Base, Value};
use atlas_measure::reach::{walk, Code, Reader, Target};
use atlas_measure::wrappers::{stub_number, ARGUMENT_REGISTERS};
use atlas_shared::types::TypeSizes;
use iced_x86::{FlowControl, InstructionInfoFactory, Mnemonic, OpAccess, OpKind, Register};

/// How many targets that are in no list are read for one question.
const UNLISTED: usize = 64;

/// The parameter that a system call takes in r10, for `syscall` itself writes rcx.
const IN_R10: u8 = 3;

/// The number of the register of parameter `index`, counted from 0, in `params`, the parameters of
/// a function as names/ lists them, by the rule of [`integer_index`]. None where it is in no integer
/// register, or an earlier one is passed in a way not known. One that has no type yet is taken for an
/// integer: the whole file is held again before it is saved.
pub(crate) fn register_of(
    params: Option<&[serde_json::Value]>,
    index: usize,
    sizes: &impl TypeSizes,
) -> Option<u8> {
    let ty = |at: usize| params.and_then(|p| p.get(at)?["type"].as_str());
    let types = || (0..=index).map(|at| ty(at).unwrap_or("uint64_t"));
    let mut registers = 0..ARGUMENT_REGISTERS.len();
    let register = registers.find(|r| integer_index(types(), *r, sizes) == Some(index));
    register.map(|r| r as u8)
}

/// What a register that the parameter was in holds: its own, and r10.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Holds {
    Parameter,
    /// What a call left there. A function that is called finds no argument in it.
    Leftover,
    Other,
}

/// What a function that is called or jumped to finds in the two registers.
fn arguments(holds: [Holds; 2]) -> [Holds; 2] {
    holds.map(|holds| match holds {
        Holds::Parameter => holds,
        Holds::Leftover | Holds::Other => Holds::Other,
    })
}

/// Why the parameter is not shown to be passed on.
enum Not {
    Shown(String),
    /// The code gives this address of a way or a call, and no list says what is there.
    Listed(u64),
}

impl From<String> for Not {
    fn from(why: String) -> Not {
        Not::Shown(why)
    }
}

/// Where the code at `at`, which begins no function of `functions`, may be read to: the next one's
/// start or the segment's end; for a place inside of one that one's end, if an instruction of it
/// begins there.
fn unlisted(image: &Image, functions: &[(u64, u64)], at: u64) -> Result<u64, String> {
    let segment = image.module().segment_at(at);
    let segment = segment
        .ok()
        .filter(|s| s.executable)
        .ok_or_else(|| format!("{at:#x}, where a way goes, is in no code of the image"))?;
    if image.plt().contains_key(&at) {
        return Err(format!("the import at {at:#x} is not followed"));
    }
    let mut end = segment.vaddr.saturating_add(segment.memsz);
    for (start, to) in functions {
        if *start > at {
            end = end.min(*start);
        }
        if *start < at && at < *to {
            let code = Code::of(image, &[(*start, *to)])?;
            if !Reader::new(&code).known(*start).body.contains_key(&at) {
                return Err(format!(
                    "{at:#x}, where a way goes, is inside the function {start:#x} and begins no \
                     instruction of it"
                ));
            }
            end = end.min(*to);
        }
    }
    Ok(end)
}

/// Holds where the function at `start` passes the parameter in register `argument` on unchanged to
/// a system call, on every way through it; else why that is not shown. `functions` are the image's,
/// each with its end. A target that is not among them is added with the extent of [`unlisted`], and
/// the whole is read again, so that what is read does not depend on what was met first.
pub(crate) fn passes_on(
    image: &Image,
    functions: &[(u64, u64)],
    start: u64,
    argument: u8,
) -> Result<(), String> {
    let mut known = functions.to_vec();
    loop {
        match follow(image, &known, start, argument) {
            Ok(()) => return Ok(()),
            Err(Not::Shown(why)) => return Err(why),
            Err(Not::Listed(at)) => {
                if known.len() - functions.len() >= UNLISTED {
                    return Err(format!(
                        "more than {UNLISTED} places that are in no list of functions would be read"
                    ));
                }
                known.push((at, unlisted(image, functions, at)?));
            }
        }
    }
}

/// [`passes_on`] with the functions known so far.
fn follow(image: &Image, functions: &[(u64, u64)], start: u64, argument: u8) -> Result<(), Not> {
    let register = *ARGUMENT_REGISTERS
        .get(usize::from(argument))
        .ok_or_else(|| "the parameter is in no register".to_string())?;
    let name = format!("{register:?}").to_lowercase();
    let mut ends = functions.iter().filter(|f| f.0 == start).map(|f| f.1);
    let end = ends.next().filter(|end| ends.all(|other| other == *end));
    let end = end.ok_or_else(|| format!("where the function {start:#x} ends is not known"))?;
    let code = Code::of(image, functions)?;
    let mut reader = Reader::new(&code);
    let mut read = BTreeMap::from([(start, reader.known(start))]);
    let stub = |target: u64| stub_number(image.module(), target).is_some();
    let given = Value::exact(Base::Argument(argument), 0);
    // The jumps of each function that may lead to any instruction of it.
    let mut staying: BTreeMap<u64, BTreeSet<u64>> = BTreeMap::new();

    let mut info = InstructionInfoFactory::new();
    // Before each instruction, by the function it is read in, whether a system call was given the
    // parameter, and what the parameter's register and r10 hold.
    let registers = [register, Register::R10];
    // And whether the code gives the address, by a jump or a call.
    let mut seen: BTreeSet<(u64, u64, bool, [Holds; 2], bool)> = BTreeSet::new();
    let mut open = vec![(start, start, false, [Holds::Parameter, Holds::Other], false)];
    while let Some((function, at, passed, mut holds, given_there)) = open.pop() {
        if !seen.insert((function, at, passed, holds, given_there)) {
            continue;
        }
        let known = read
            .entry(function)
            .or_insert_with(|| reader.known(function));
        let (Some(i), Some(state)) = (known.body.get(&at), known.states.get(&at)) else {
            let found = arguments(holds);
            if passed && !found.contains(&Holds::Parameter) {
                continue;
            }
            // Another function finds the parameter in its registers. A stub makes the system call.
            let goes_on = passed || stub(at);
            if function != at && code.is_function(at) && goes_on {
                open.push((at, at, passed, found, true));
                continue;
            }
            if given_there && !code.is_function(at) && goes_on {
                return Err(Not::Listed(at));
            }
            if function == at && given_there {
                return Err(format!("the code at {at:#x} does not decode").into());
            }
            if passed {
                return Err(format!(
                    "a way leaves the function for {at:#x} with the parameter in {name}, and is not \
                     followed there"
                ).into());
            }
            return Err(if (start..end).contains(&at) {
                format!("the function {start:#x} is not decoded to its end")
            } else {
                format!(
                    "a way leaves the function for {at:#x}, which is no system call stub, before \
                     a system call is given {name}"
                )
            }
            .into());
        };
        // `mov r10, rcx`, by which a stub gives a system call its fourth argument.
        let copied = holds[0] == Holds::Parameter
            && i.mnemonic() == Mnemonic::Mov
            && i.op0_register() == Register::R10
            && i.op1_kind() == OpKind::Register
            && i.op1_register() == Register::RCX
            && register == Register::RCX;
        // An `int` is no system call that takes these registers.
        let system = i.mnemonic() == Mnemonic::Syscall;
        if system && !passed {
            let r10 = state.register(Register::R10.number()) == given;
            if argument == IN_R10 && !r10 {
                return Err(format!(
                    "the system call at {at:#x} is not given rcx, which it takes in r10"
                )
                .into());
            }
        }
        for (register, holds) in registers.iter().zip(&mut holds) {
            if *holds == Holds::Other || system || copied {
                continue;
            }
            let name = format!("{register:?}").to_lowercase();
            for used in info.info(i).used_registers() {
                if used.register().full_register() != *register {
                    continue;
                }
                if walk::reads(used.access()) {
                    return Err(format!("the instruction at {at:#x} reads {name}").into());
                }
                if walk::writes(used.access()) && !passed {
                    return Err(format!("the instruction at {at:#x} changes {name}").into());
                }
                // One that writes a part of it leaves the rest.
                if used.access() == OpAccess::Write && used.register().size() >= 4 {
                    *holds = Holds::Other;
                }
            }
        }
        if copied {
            holds[1] = Holds::Parameter;
        }
        if system && register == Register::RCX {
            holds[0] = Holds::Other;
        }
        // One in no list is a target like another: where it is read, the list has it.
        let target = match reader.target(i) {
            Some(Target::Function(to)) => Some(to),
            Some(Target::Outside) => Some(i.near_branch_target()),
            _ => None,
        };
        let to_stub = target.is_some_and(stub);
        // Where a jump through a register goes, as a stub's to what sets errno.
        let known_jump = (i.flow_control() == FlowControl::IndirectBranch
            && i.op0_kind() == OpKind::Register)
            .then(|| state.register(i.op0_register().full_register().number()))
            .and_then(|to| match to {
                Value::Known {
                    base: Base::Image,
                    offset,
                    steps,
                    ..
                } if steps.is_exact() => Some(offset as u64),
                _ => None,
            });
        let mut after = passed || system;
        if walk::is_call(i) {
            if !passed && !to_stub {
                return Err(format!(
                    "the call at {at:#x} is of no system call stub, and no system call was given \
                     {name} before it"
                )
                .into());
            }
            // Code that is not read takes no argument in r10.
            if let Some(to) = target {
                open.push((to, to, passed, arguments(holds), true));
            } else if holds[0] == Holds::Parameter {
                return Err(format!(
                    "the call at {at:#x} is not followed, and {name} still holds the parameter"
                )
                .into());
            }
            holds = holds.map(|holds| holds.max(Holds::Leftover));
            after = true;
        }
        if passed
            && holds[0] == Holds::Parameter
            && known_jump.is_none()
            && i.flow_control() == FlowControl::IndirectBranch
        {
            return Err(format!(
                "the jump at {at:#x} is not followed, and {name} still holds the parameter"
            )
            .into());
        }
        let unseen = i.flow_control() == FlowControl::IndirectBranch && known_jump.is_none();
        if unseen
            && staying
                .entry(function)
                .or_insert_with(|| super::ways::staying(&reader, known, function))
                .contains(&at)
        {
            return Err(format!(
                "the jump at {at:#x} is not followed, and may lead to any instruction of its function"
            )
            .into());
        }
        if !passed && i.flow_control() == FlowControl::IndirectBranch {
            return Err(format!("the jump at {at:#x} is not followed").into());
        }
        // Where the function was called from is what a `ret` finds, and what is jumped to with it.
        let at_return = !state.returns_elsewhere()
            && state.register(Register::RSP.number()) == Value::exact(Base::Frame, 0);
        if i.flow_control() == FlowControl::Return
            && passed
            && holds.contains(&Holds::Parameter)
            && !(at_return && i.mnemonic() == Mnemonic::Ret)
        {
            return Err(format!(
                "the return at {at:#x} may go elsewhere than to the caller, and a register still \
                 holds the parameter"
            )
            .into());
        }
        let next = walk::successors(i, state);
        if next.is_empty() && !passed && i.flow_control() != FlowControl::IndirectBranch {
            return Err(
                format!("a way ends at {at:#x} before a system call is given {name}").into(),
            );
        }
        let jumps = matches!(
            i.flow_control(),
            FlowControl::UnconditionalBranch | FlowControl::ConditionalBranch
        );
        for to in next.into_iter().chain(known_jump) {
            let given_there = known_jump.is_some() || jumps && to == i.near_branch_target();
            let leaves = !known.states.contains_key(&to) && (given_there || code.is_function(to));
            if leaves && holds.contains(&Holds::Parameter) && !at_return {
                return Err(format!(
                    "the way that leaves at {at:#x} has something else than the return address on \
                     the stack, and a register still holds the parameter"
                )
                .into());
            }
            open.push((function, to, after, holds, given_there));
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../tests/reading/passed.rs"]
mod tests;
