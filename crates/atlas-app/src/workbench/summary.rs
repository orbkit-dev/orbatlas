// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-30: a function's summary card, above its C: facts already computed, nothing guessed, each
//! entry leading to the line of the C it is seen on or to the function it names.
//!
//! - the globals it writes and reads: measured/'s accesses from its instructions, each named as
//!   the C names it;
//! - the syscalls it reaches through a function measured/ says issues one (ABI-5), and the ioctls
//!   the C's comments decode (ABI-165);
//! - the strings its instructions load;
//! - the calls the compiler put `ud2` after, which may not return: the stack protector's
//!   `__stack_chk_fail` left out where the C folds it (ATL-24);
//! - who reaches it in its image: each function calling it, and each passing it by its address
//!   to another (ATL-25), read from the instructions of every function the image lists.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use atlas_decomp::effects::{self, Effects, Value};
use atlas_decomp::listing::{Jump, Naming};
use atlas_image::image::Image;

use super::global_names::callee_name;
use super::{Shown, Workbench};

/// What a section of the card lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Writes,
    Reads,
    Syscalls,
    Ioctls,
    Strings,
    NoReturn,
    Reached,
}

/// One entry: what it is, where it is seen, the line of the C it is on, and the function it leads
/// to, where it leads to one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub text: String,
    pub detail: String,
    pub line: Option<usize>,
    pub leads: Option<Jump>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub kind: Kind,
    pub title: String,
    pub entries: Vec<Entry>,
}

/// The card: its sections, an empty one left out, and whether a call site of its image calls it
/// directly (ATL-59.11).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    pub sections: Vec<Section>,
    pub direct: Option<atlas_api::DirectCalls>,
}

impl Summary {
    /// The section of `kind`, where it has one.
    pub fn section(&self, kind: Kind) -> Option<&Section> {
        self.sections.iter().find(|s| s.kind == kind)
    }
}

/// How a function of the image reaches another: it calls it at `at`, or passes it by its address
/// to the call at `at`, as argument `position`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reached {
    pub from: u64,
    pub at: u64,
    pub passed: Option<(Option<Jump>, usize)>,
}

/// Who reaches each function start of an image, from the instructions of every function it
/// lists: its exports and the starts `.eh_frame` lists.
#[derive(Debug, Default)]
pub struct Reach {
    pub by: BTreeMap<u64, Vec<Reached>>,
}

impl Reach {
    /// ATL-59.11: whether a call site of its image calls the function at `start` directly: one of
    /// the `linear` direct calls and jumps the image's code decoded linearly holds
    /// ([`crate::code::Code::direct_callers`]), or a call of a function it lists ([`Reach::by`]).
    /// `None` where the image lists no function (`linear` none) and no call reaches it: nothing
    /// then says it is not called.
    pub fn direct(&self, start: u64, linear: Option<usize>) -> Option<atlas_api::DirectCalls> {
        let by = self.by.get(&start).map(Vec::as_slice).unwrap_or(&[]);
        let called: BTreeSet<u64> = by
            .iter()
            .filter(|r| r.passed.is_none())
            .map(|r| r.at)
            .collect();
        let passed = by.iter().filter(|r| r.passed.is_some()).count();
        let sites = called.len().max(linear.unwrap_or(0));
        if sites > 0 {
            Some(atlas_api::DirectCalls::Called { sites })
        } else {
            linear.map(|_| atlas_api::DirectCalls::NotCalled { passed })
        }
    }

    pub fn of(image: &Image) -> Reach {
        let starts: BTreeSet<u64> = image
            .exports()
            .keys()
            .copied()
            .chain(image.unexported_starts())
            .collect();
        let mut by: BTreeMap<u64, Vec<Reached>> = BTreeMap::new();
        for &from in &starts {
            let Ok(e) = effects::of(image, from) else {
                continue;
            };
            for c in &e.calls {
                if let Some(Jump::Export { address, .. } | Jump::Function { address, .. }) = &c.jump
                {
                    by.entry(*address).or_default().push(Reached {
                        from,
                        at: c.at,
                        passed: None,
                    });
                }
                for (position, v) in c.args.iter().enumerate() {
                    if let Value::Address(a) = v {
                        if starts.contains(a) {
                            by.entry(*a).or_default().push(Reached {
                                from,
                                at: c.at,
                                passed: Some((c.jump.clone(), position)),
                            });
                        }
                    }
                }
            }
        }
        Reach { by }
    }
}

/// Where the function starting at `start` of `image` leads, as a call of it would.
fn jump_to(image: &Image, start: u64) -> Jump {
    match (image.exports().get(&start), image.unexported(start)) {
        (Some(nids), _) => Jump::Export {
            address: start,
            nids: nids.clone(),
        },
        (None, Some((end, callers))) => Jump::Function {
            address: start,
            end,
            callers,
        },
        (None, None) => Jump::Address(start),
    }
}

/// The function at `start`, by its name: an export's, a label, or `fn_<address>`.
fn named(image: &Image, naming: &Naming, start: u64) -> String {
    callee_name(Some(&jump_to(image, start)), naming).unwrap_or_else(|| {
        match image.exports().get(&start).and_then(|n| n.first()) {
            Some(nid) => nid.clone(),
            None => naming.unexported(start),
        }
    })
}

/// `0x1, 0x2` for at most four addresses, and how many more.
fn addresses(list: &[u64]) -> String {
    let mut words: Vec<String> = list.iter().take(4).map(|a| format!("{a:#x}")).collect();
    if list.len() > 4 {
        words.push(format!("{} more", list.len() - 4));
    }
    words.join(", ")
}

impl Workbench {
    /// The summary card of the function shown (see the module).
    pub fn summary(&self, shown: &Shown) -> Result<Summary, String> {
        let p = self.decompile(shown)?;
        let start = p.address;
        let code = self.code.as_ref().ok_or(Self::NO_CODE)?;
        let measured = match shown {
            Shown::Unmeasured(u) => &u.image,
            _ => self.session.shown_measured()?,
        };
        // The line of the C an instruction is printed on, by its ops or its tokens, else the
        // line printing the next op after it (decomp prints an op of some instructions only).
        let line_of = |at: u64| {
            p.lines
                .iter()
                .position(|l| {
                    l.addresses.contains(&at) || l.tokens.iter().any(|t| t.address == Some(at))
                })
                .or_else(|| {
                    p.lines
                        .iter()
                        .enumerate()
                        .flat_map(|(i, l)| l.addresses.iter().map(move |a| (*a, i)))
                        .filter(|(a, _)| *a >= at)
                        .min()
                        .map(|(_, i)| i)
                })
        };
        // The stack protector's instructions, where the C folds it (ATL-24).
        let folded: BTreeSet<u64> = if p.folds.is_empty() {
            BTreeSet::new()
        } else {
            code.stack_protector(&self.session, measured, start)
                .map(|sp| sp.instructions)
                .unwrap_or_default()
        };
        let mut sections = Vec::new();

        // The globals, by measured/'s accesses from its instructions.
        let mut by_global: BTreeMap<u64, Vec<&crate::globals::Access>> = BTreeMap::new();
        let accesses = self.session.accesses_in(measured, 0, u64::MAX);
        for a in accesses
            .iter()
            .filter(|a| a.function == start && !folded.contains(&a.at))
        {
            by_global.entry(a.address).or_default().push(a);
        }
        let global_name = |address: u64| {
            p.lines
                .iter()
                .flat_map(|l| &l.tokens)
                .find(|t| t.global == Some(address))
                .map(|t| t.text.clone())
                .unwrap_or_else(|| format!("{address:#x}"))
        };
        let mut writes = Vec::new();
        let mut reads = Vec::new();
        for (address, list) in &by_global {
            let ats = |kinds: &[&str]| -> Vec<u64> {
                list.iter()
                    .filter(|a| kinds.contains(&a.access.as_str()))
                    .map(|a| a.at)
                    .collect()
            };
            let (written, read, taken) = (
                ats(&["write", "read-write"]),
                ats(&["read", "read-write"]),
                ats(&["address"]),
            );
            let name = global_name(*address);
            // The first line of the C naming it, else the line of its first access.
            let named_on = p
                .lines
                .iter()
                .position(|l| l.tokens.iter().any(|t| t.global == Some(*address)));
            if !written.is_empty() {
                writes.push(Entry {
                    text: name.clone(),
                    detail: format!("{address:#x}, written at {}", addresses(&written)),
                    line: named_on.or_else(|| line_of(written[0])),
                    leads: None,
                });
            }
            if !read.is_empty() || !taken.is_empty() {
                let mut detail = format!("{address:#x}");
                if !read.is_empty() {
                    detail.push_str(&format!(", read at {}", addresses(&read)));
                }
                if !taken.is_empty() {
                    detail.push_str(&format!(", its address taken at {}", addresses(&taken)));
                }
                reads.push(Entry {
                    text: name,
                    detail,
                    line: named_on
                        .or_else(|| read.first().or(taken.first()).and_then(|a| line_of(*a))),
                    leads: None,
                });
            }
        }
        let section = |kind, title: &str, entries: Vec<Entry>, out: &mut Vec<Section>| {
            if !entries.is_empty() {
                out.push(Section {
                    kind,
                    title: title.into(),
                    entries,
                });
            }
        };
        section(
            Kind::Writes,
            "globals written (measured/)",
            writes,
            &mut sections,
        );
        section(
            Kind::Reads,
            "globals read (measured/)",
            reads,
            &mut sections,
        );

        // What its instructions say: the syscalls, the strings, the calls that may not return,
        // and who reaches it.
        let image_key = crate::code::image_key(measured);
        let linear = code.direct_callers(&self.session, measured, start);
        let (syscalls, strings, noreturn, reached, direct) =
            code.instructions(&self.session, measured, |image, naming| {
                let e: Effects = effects::of(image, start)?;
                let mut syscalls = Vec::new();
                for c in &e.calls {
                    let Some(Jump::Export { nids, .. }) = &c.jump else {
                        continue;
                    };
                    let Some(w) = nids.iter().find_map(|n| {
                        let w = &measured["functions"][n]["wrapper"];
                        (w["one_syscall"] == true).then_some(w)
                    }) else {
                        continue;
                    };
                    let Some(nr) = w["syscall"].as_u64() else {
                        continue;
                    };
                    let callee =
                        callee_name(c.jump.as_ref(), naming).unwrap_or_else(|| nids[0].clone());
                    let (name, _) = naming.syscall(nr);
                    let how = if w["value"] == true {
                        "a thin wrapper (ABI-5)"
                    } else {
                        "it reaches one syscall, and is no thin wrapper (ABI-5)"
                    };
                    syscalls.push(Entry {
                        text: match name {
                            Some(n) => format!("{callee}: syscall {nr} ({n})"),
                            None => format!("{callee}: syscall {nr}"),
                        },
                        detail: format!("called at {:#x}; {how}", c.at),
                        line: line_of(c.at),
                        leads: c.jump.clone(),
                    });
                }
                let mut seen = BTreeSet::new();
                let strings: Vec<Entry> = e
                    .strings
                    .iter()
                    .filter(|(_, at, _)| seen.insert(*at))
                    .map(|(insn, at, text)| Entry {
                        text: format!("\"{text}\""),
                        detail: format!("{at:#x}, loaded at {insn:#x}"),
                        line: line_of(*insn),
                        leads: None,
                    })
                    .collect();
                let noreturn: Vec<Entry> = e
                    .calls
                    .iter()
                    .filter(|c| c.noreturn && !folded.contains(&c.at))
                    .map(|c| Entry {
                        text: callee_name(c.jump.as_ref(), naming)
                            .unwrap_or_else(|| format!("the call at {:#x}", c.at)),
                        detail: format!(
                            "called at {:#x}, ud2 after it: the compiler does not expect it to \
                             return",
                            c.at
                        ),
                        line: line_of(c.at),
                        leads: c.jump.clone(),
                    })
                    .collect();
                let reach = self.reach(&image_key, image);
                let direct = reach.direct(start, linear);
                let reached: Vec<Entry> = reach
                    .by
                    .get(&start)
                    .into_iter()
                    .flatten()
                    .map(|r| {
                        let from = named(image, naming, r.from);
                        let (text, detail) = match &r.passed {
                            None => (format!("{from} calls it"), format!("at {:#x}", r.at)),
                            Some((to, position)) => {
                                let to = callee_name(to.as_ref(), naming)
                                    .unwrap_or_else(|| "a call".into());
                                (
                                    format!("{from} passes it to {to}"),
                                    format!(
                                        "by its address, argument {} of the call at {:#x}",
                                        position + 1,
                                        r.at
                                    ),
                                )
                            }
                        };
                        Entry {
                            text,
                            detail,
                            line: None,
                            leads: Some(jump_to(image, r.from)),
                        }
                    })
                    .collect();
                Ok((syscalls, strings, noreturn, reached, direct))
            })?;
        section(
            Kind::Syscalls,
            "syscalls (measured/, ABI-5)",
            syscalls,
            &mut sections,
        );
        // The ioctls the C decodes in its comments (ABI-165): `_IOR(0x80, 10, 8): …`.
        let ioctls: Vec<Entry> = p
            .lines
            .iter()
            .enumerate()
            .flat_map(|(i, l)| l.tokens.iter().map(move |t| (i, t)))
            .filter_map(|(i, t)| {
                let inner = t.text.trim().strip_prefix("/* ")?.strip_suffix(" */")?;
                let (command, what) = inner.split_once(": ")?;
                command.starts_with("_IO").then(|| Entry {
                    text: command.to_string(),
                    detail: what.to_string(),
                    line: Some(i),
                    leads: None,
                })
            })
            .collect();
        section(
            Kind::Ioctls,
            "ioctls (FreeBSD's ioccom.h, ABI-165)",
            ioctls,
            &mut sections,
        );
        section(Kind::Strings, "strings", strings, &mut sections);
        section(
            Kind::NoReturn,
            "may not return: it calls",
            noreturn,
            &mut sections,
        );
        section(
            Kind::Reached,
            "reached by (this image)",
            reached,
            &mut sections,
        );
        Ok(Summary { sections, direct })
    }

    /// Who reaches each function start of the image `key` names, read once per image.
    pub(crate) fn reach(&self, key: &str, image: &Image) -> Arc<Reach> {
        self.reach
            .borrow_mut()
            .entry(key.to_string())
            .or_insert_with(|| Arc::new(Reach::of(image)))
            .clone()
    }
}
