// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! atl-107.76: the jump tables of a function as its instructions read them, where each ends, and
//! whether what decomp read of the function is wrong.
//! decomp finds the end of a table by a compare it recognises; where it does not recognise the one
//! that is there (`movzx edx, dl; cmp dl, 0xe; ja`), it reads as many entries as the index's width
//! allows, the next function's table among them, and the C shows other functions' code as cases.
//!
//! A reading is wrong by what it holds and nothing else ([`Tables::wrong`]): code from outside the
//! function, or an address that begins no instruction of it. A function read right has no table of
//! it read here. What is read of one that is not is what decomp is told instead ([`crate::decomp`]):
//!
//! - the table's address and its entries' form: `lea b, [table]`, a 32-bit entry added to the
//!   table's address (`movsxd r, [b+i*4]; add r, b; jmp r`), or a 64-bit address (`jmp [b+i*8]`, or
//!   loaded and jumped through);
//! - its end ([`End`]): the unsigned compare of the index that every path to the jump takes, or the
//!   mask or shift that made the index, which is the most it can be and no measured end; the lowest
//!   of them. No entry is taken past the first that leads to no instruction of the function, nor out
//!   of the next table of the function, and where that ends it the end is said not to be known.
//!
//! A function's own code is its extent, what it branches into, and an extent its table alone leads
//! to: one that nothing else of the image calls, jumps into or holds the address of (a cold part). An
//! extent is `.eh_frame`'s for a function the image does not export; an export's ends where the next
//! function starts.
//!
//! The assembly listing takes its functions' ends from the same tables ([`Tables::listed`],
//! atl-107.86).
//!
//! Nothing is read when an image is opened: each part of this is read when it is first asked for, and
//! kept as long as the image is.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use atlas_image::image::Image;
use iced_x86::{
    ConditionCode, Decoder, DecoderOptions, FlowControl, Instruction, InstructionInfoFactory,
    Mnemonic, OpKind, Register,
};

use crate::compiler::{rip, written};
use crate::listing::{direct_target, range_bytes, LIMIT};

/// The most entries a table is read to: decomp's own limit (`jumptablemax`).
const MOST: usize = 1024;
/// How many entries an index of one byte reaches: how far a table is read where its compare is missed.
const WIDEST: usize = 256;
/// How far past its last entry decomp follows a table it was told, at the least, for an address it has
/// not met (`trialNorm`'s tolerance).
const AFTER: usize = 10;
/// How many instructions before the jump the index is followed.
const BACK: usize = 96;

/// What ends a table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// The compare at this address, on every path to the jump.
    Compare(u64),
    /// The mask, or the shift of a narrower value, at this address: the index is no higher, and every
    /// entry up to there is the function's. The table may be shorter.
    Mask(u64),
    /// No instruction read here: the entries shown are those before the first that leads to no
    /// instruction of the function, before the next table read, or as many as decomp reads.
    Extent,
}

/// What a listing takes from a function's jumps ([`Tables::listed`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listed {
    /// Whether a jump of it goes through a table that is read, to code of the function.
    pub cases: bool,
    /// The function's end, as `.eh_frame` gives it, where a jump of it leads to code the branches may
    /// not: through a table read, or one that is not.
    pub end: Option<u64>,
    /// What is said of a jump, by its address.
    pub said: BTreeMap<u64, String>,
    /// The tables that lie among the function's instructions, in order.
    pub data: Vec<Data>,
}

/// A table that is read and lies where code does: none of its bytes is an instruction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Data {
    pub from: u64,
    /// The end of the last entry read.
    pub to: u64,
    pub entries: usize,
    /// Whether the table may go on past `to`: its end is not known.
    pub open: bool,
    /// Where it may, the first address from `to` on that code or a table of the function leads to.
    pub next: Option<u64>,
}

/// An indirect jump through a table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    /// The table's address.
    pub at: u64,
    /// The bytes of an entry.
    pub width: u64,
    pub end: End,
    /// Where each entry leads, in order.
    pub targets: Vec<u64>,
    /// Where the words after the last entry lead, were they entries too, as far as an index of one
    /// byte reaches, and last the word before the table: what a table read too far takes in.
    pub beyond: Vec<u64>,
    /// The first of the next few words that leads to an instruction no entry leads to, and to no
    /// padding: the index it would have, and where it leads.
    pub after: Option<(usize, u64)>,
    /// Whether the first entry leads to the start of another function: a call through a table of
    /// functions, the last thing the function does, and no `switch`.
    pub calls: bool,
}

/// What of a reading is not the function's.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wrong {
    /// The functions whose code it holds, by their starts, and addresses no function holds.
    pub foreign: BTreeSet<u64>,
    /// The addresses in the function that begin no instruction of it.
    pub broken: BTreeSet<u64>,
    /// How many instructions both are.
    pub count: usize,
}

impl Wrong {
    pub fn is_empty(&self) -> bool {
        self.foreign.is_empty() && self.broken.is_empty()
    }

    /// Whether less is wrong than in `other`, and nothing that is right there.
    pub fn less_than(&self, other: &Wrong) -> bool {
        self.foreign.is_subset(&other.foreign)
            && self.broken.is_subset(&other.broken)
            && self.count < other.count
    }
}

/// The tables of one image, read when they are asked for.
pub struct Tables {
    image: Arc<Image>,
    /// Where `.eh_frame` ends each function it lists, by its start.
    ends: BTreeMap<u64, u64>,
    /// Each function's extent, by its start.
    extents: OnceLock<BTreeMap<u64, u64>>,
    /// Each word of the image that holds an address of it, and the address.
    words: OnceLock<BTreeMap<u64, u64>>,
    /// Which functions lead where, read once some reading left its function.
    whole: OnceLock<Whole>,
    /// The indirect jumps of the extents asked for, by their starts.
    bodies: Mutex<BTreeMap<u64, Arc<Indirect>>>,
    /// The tables of the functions asked for, by the extents that are the function.
    read: Mutex<BTreeMap<BTreeSet<u64>, Jumps>>,
    /// Where a table begins in an executable segment and in no function `.eh_frame` lists, and the
    /// first function that jumps through it.
    strays: OnceLock<BTreeMap<u64, u64>>,
}

impl std::fmt::Debug for Tables {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tables").finish_non_exhaustive()
    }
}

/// Each indirect jump through a register or an indexed word, and its table; `None` where none is read.
pub type Jumps = Arc<Vec<(u64, Option<Table>)>>;

/// What every function of an image leads to.
#[derive(Default)]
struct Whole {
    /// The extents one leads into by a branch, by a jump to one address, or by running on past its
    /// last call.
    leads: BTreeMap<u64, BTreeSet<u64>>,
    /// The extents that branch into one.
    from: BTreeMap<u64, BTreeSet<u64>>,
    /// Two extents one of which branches into the middle of the other: of one function.
    joined: BTreeMap<u64, BTreeSet<u64>>,
    /// The starts something names as a function: an export, an import's stub, a call's target, or an
    /// address an instruction makes or a word holds. A cold part is none.
    functions: BTreeSet<u64>,
}

/// The indirect jumps of one extent.
#[derive(Default)]
struct Indirect {
    /// The extents a jump leads to one address in.
    to: BTreeSet<u64>,
    /// The others, by their addresses; `None` where no table is read.
    tables: Vec<(u64, Option<Found>)>,
    /// Those of `tables` that lead out of the function.
    out: BTreeSet<u64>,
}

impl Indirect {
    /// Where the tables begin that a jump goes through.
    fn at(&self) -> BTreeSet<u64> {
        self.tables
            .iter()
            .filter_map(|(_, f)| Some(f.as_ref()?.at))
            .collect()
    }
}

/// A table before its end and its entries' meaning are settled.
struct Found {
    at: u64,
    wide: bool,
    /// The highest index and what says it.
    last: Option<(u64, End)>,
}

impl Found {
    fn width(&self) -> u64 {
        if self.wide {
            8
        } else {
            4
        }
    }

    /// The most entries it has.
    fn count(&self) -> usize {
        let last = self.last.map_or(u64::MAX, |(last, _)| last);
        last.min(MOST as u64 - 1) as usize + 1
    }
}

impl Tables {
    /// The tables of `image`, none of them read yet; `functions` are what `.eh_frame` lists, an
    /// export's too, whose end `image` does not keep.
    pub fn new(image: Arc<Image>, functions: &[(u64, u64)]) -> Tables {
        let mut ends = BTreeMap::new();
        for (start, end) in functions {
            let least = ends.entry(*start).or_insert(*end);
            *least = (*least).min(*end);
        }
        Tables {
            image,
            ends,
            extents: OnceLock::new(),
            words: OnceLock::new(),
            whole: OnceLock::new(),
            bodies: Mutex::default(),
            read: Mutex::default(),
            strays: OnceLock::new(),
        }
    }

    /// The image they are of.
    pub fn image(&self) -> &Image {
        &self.image
    }

    /// What was read so far: the functions whose tables were, and whether the whole image was gone
    /// through.
    pub fn asked(&self) -> (usize, bool) {
        (lock(&self.read).len(), self.whole.get().is_some())
    }

    fn words(&self) -> &BTreeMap<u64, u64> {
        self.words.get_or_init(|| {
            let written = atlas_image::ghidra_image::binary_image(&self.image, &Default::default());
            crate::cells::relocated(&self.image, &written)
        })
    }

    fn extents(&self) -> &BTreeMap<u64, u64> {
        self.extents.get_or_init(|| {
            let image = &self.image;
            let mut starts: BTreeMap<u64, Option<u64>> = BTreeMap::new();
            starts.extend(image.plt().keys().map(|s| (*s, None)));
            starts.extend(
                image
                    .unexported_starts()
                    .map(|s| (s, image.unexported(s).map(|(end, _)| end))),
            );
            starts.extend(image.exports().keys().map(|s| (*s, None)));
            let next: Vec<u64> = starts.keys().skip(1).copied().collect();
            let mut out = BTreeMap::new();
            for ((start, end), next) in starts.iter().zip(next.iter().map(Some).chain([None])) {
                let Ok(seg) = image.module().segment_at(*start) else {
                    continue;
                };
                let held = seg.vaddr + seg.data.len() as u64;
                let end = end.unwrap_or(held).min(held);
                out.insert(*start, next.map_or(end, |n| end.min(*n)));
            }
            out
        })
    }

    /// Every function decoded once, and nothing of its tables.
    fn whole(&self) -> &Whole {
        self.whole.get_or_init(|| {
            let mut out = Whole::default();
            for (&start, &end) in self.extents() {
                let Ok(bytes) = range_bytes(&self.image, start, end) else {
                    continue;
                };
                let mut last = FlowControl::Next;
                for insn in &mut Decoder::with_ip(64, &bytes, start, DecoderOptions::NONE) {
                    if !matches!(insn.mnemonic(), Mnemonic::Nop | Mnemonic::Int3) {
                        last = insn.flow_control();
                    }
                    match insn.flow_control() {
                        FlowControl::Call => out.functions.extend(direct_target(&insn)),
                        FlowControl::ConditionalBranch | FlowControl::UnconditionalBranch => {
                            let to = direct_target(&insn).and_then(|t| Some((t, self.holding(t)?)));
                            if let Some((t, owner)) = to.filter(|(_, owner)| *owner != start) {
                                out.leads.entry(start).or_default().insert(owner);
                                out.from.entry(owner).or_default().insert(start);
                                if t != owner {
                                    out.joined.entry(start).or_default().insert(owner);
                                    out.joined.entry(owner).or_default().insert(start);
                                }
                            }
                        }
                        _ if insn.mnemonic() == Mnemonic::Lea => out.functions.extend(rip(&insn)),
                        _ => {}
                    }
                }
                // Past the padding to where the next function is aligned.
                let next = self.extents().range(end..).next().map(|(next, _)| *next);
                if let Some(next) = next.filter(|n| last == FlowControl::Call && n - end < 16) {
                    out.leads.entry(start).or_default().insert(next);
                }
            }
            out.functions.extend(self.words().values());
            out.functions.extend(self.image.exports().keys());
            out.functions.extend(self.image.plt().keys());
            out
        })
    }

    /// The start of the extent that holds `address`.
    fn holding(&self, address: u64) -> Option<u64> {
        let (start, end) = self.extents().range(..=address).next_back()?;
        (address < *end).then_some(*start)
    }

    /// The start of the function that holds `address`, or `address` where none does.
    pub fn holder(&self, address: u64) -> u64 {
        self.holding(address).unwrap_or(address)
    }

    /// The extents that are the function at `start`, as far as a reading that holds `seen` needs them:
    /// those of [`Tables::function`], and where one of its jumps is not read, the cold parts
    /// ([`Tables::part`]) `seen` enters at their starts, with what those reach: the jump may be why. A
    /// table read too far leads into the middle of a function.
    fn own(&self, start: u64, seen: &BTreeSet<u64>) -> BTreeSet<u64> {
        let start = self.holder(start);
        let end = self.extents().get(&start).copied().unwrap_or(start);
        if seen.iter().all(|a| (start..end).contains(a)) {
            return BTreeSet::from([start]);
        }
        let mut own = self.function(start);
        if self.unread(&own) {
            while let Some(part) = seen.iter().find_map(|s| self.part(*s, &own)) {
                own.extend(self.reached(part));
            }
        }
        own
    }

    /// The extents the function at `start` reaches by its branches, and its cold parts the entries of its
    /// tables lead to, with what those reach.
    fn function(&self, start: u64) -> BTreeSet<u64> {
        let mut own = self.reached([start]);
        loop {
            let jumps = self.tables_of(&own);
            let to = jumps.iter().filter_map(|(_, t)| t.as_ref());
            let part = to
                .filter(|t| !t.calls)
                .flat_map(|t| &t.targets)
                .find_map(|t| self.part(*t, &own));
            let Some(part) = part else { return own };
            own.extend(self.reached(part));
        }
    }

    /// Whether some jump of the extents `own` is read neither as a table nor as one out of them.
    fn unread(&self, own: &BTreeSet<u64>) -> bool {
        let out = |at: &u64| own.iter().any(|s| self.indirect(*s).out.contains(at));
        let jumps = self.tables_of(own);
        let unread = jumps.iter().any(|(at, t)| t.is_none() && !out(at));
        unread
    }

    /// `starts` and every extent they lead to but through a table.
    fn reached(&self, starts: impl IntoIterator<Item = u64>) -> BTreeSet<u64> {
        let leads = &self.whole().leads;
        let mut todo: Vec<u64> = starts.into_iter().collect();
        let mut seen: BTreeSet<u64> = todo.iter().copied().collect();
        while let Some(s) = todo.pop() {
            let one = self.indirect(s);
            for t in leads.get(&s).into_iter().flatten().chain(&one.to) {
                if seen.insert(*t) {
                    todo.push(*t);
                }
            }
        }
        seen
    }

    /// The indirect jumps of the extent at `start`.
    fn indirect(&self, start: u64) -> Arc<Indirect> {
        let known = |bodies: &BTreeMap<u64, Arc<Indirect>>| bodies.get(&start).cloned();
        if let Some(i) = known(&lock(&self.bodies)) {
            return i;
        }
        let end = self.extents().get(&start).copied().unwrap_or(start);
        let mut out = Indirect::default();
        if let Ok(bytes) = range_bytes(&self.image, start, end) {
            let mut body = Body::of(&bytes, start);
            let mut left = body.through.clone();
            // Where one jump leads can be what says where another's address comes from.
            loop {
                let before = left.len();
                left.retain(|i| {
                    let Some(leads) = body.jump(*i) else {
                        return true;
                    };
                    let mut to = BTreeSet::new();
                    match leads {
                        Leads::Out => {
                            out.tables.push((body.insns[*i].ip(), None));
                            out.out.insert(body.insns[*i].ip());
                        }
                        Leads::To(t) => out.to.extend(self.holding(t)),
                        Leads::Table(f) => {
                            to.extend(self.entries(&f).take_while(|t| self.holding(*t).is_some()));
                            out.tables.push((body.insns[*i].ip(), Some(f)));
                        }
                    }
                    body.to.insert(*i, to);
                    false
                });
                if left.is_empty() || left.len() == before {
                    break;
                }
            }
            out.tables
                .extend(left.iter().map(|i| (body.insns[*i].ip(), None)));
            out.tables.sort_by_key(|(at, _)| *at);
        }
        let out = Arc::new(out);
        lock(&self.bodies).insert(start, Arc::clone(&out));
        out
    }

    /// The extent at `start` and those joined to it, where the function whose code is `own` may have
    /// them as cold parts: nothing names one a function, and nothing outside them branches into them.
    fn part(&self, start: u64, own: &BTreeSet<u64>) -> Option<BTreeSet<u64>> {
        if own.contains(&start) || !self.extents().contains_key(&start) {
            return None;
        }
        let whole = self.whole();
        let (mut part, mut todo) = (BTreeSet::from([start]), vec![start]);
        while let Some(s) = todo.pop() {
            for t in whole.joined.get(&s).into_iter().flatten() {
                if !own.contains(t) && part.insert(*t) {
                    todo.push(*t);
                }
            }
        }
        let from = |s: &u64| whole.from.get(s).into_iter().flatten();
        part.iter()
            .all(|s| {
                !whole.functions.contains(s) && from(s).all(|f| own.contains(f) || part.contains(f))
            })
            .then_some(part)
    }

    /// What of `seen`, the addresses of the instructions a reading of the function at `start` holds,
    /// is not the function's. Nothing where no function is known at `start`.
    pub fn wrong(&self, start: u64, seen: &BTreeSet<u64>) -> Wrong {
        if self.holding(start).is_none() {
            return Wrong::default();
        }
        let holders: BTreeSet<u64> = seen.iter().map(|a| self.holder(*a)).collect();
        let own = self.own(start, seen);
        let mut broken = BTreeSet::new();
        for s in own.intersection(&holders) {
            let code = self.instructions(*s);
            let end = self.extents().get(s).copied().unwrap_or(*s);
            broken.extend(seen.range(*s..end).filter(|a| !code.contains(a)));
        }
        let foreign: BTreeSet<u64> = holders.difference(&own).copied().collect();
        let of_others = seen.iter().filter(|a| foreign.contains(&self.holder(**a)));
        Wrong {
            count: of_others.count() + broken.len(),
            foreign,
            broken,
        }
    }

    /// The function's own instructions `seen` holds that `now` does not: those its branches and tables
    /// lead to, so none that only what `seen` holds wrongly led to. Where a jump of it is not read, any of
    /// its code.
    pub fn lost(&self, start: u64, seen: &BTreeSet<u64>, now: &BTreeSet<u64>) -> BTreeSet<u64> {
        let start = self.holder(start);
        let own = self.function(start);
        let mut led = BTreeSet::new();
        if self.unread(&own) {
            led.extend(own.iter().flat_map(|s| self.instructions(*s)));
        } else {
            led = self.led(start, &own);
        }
        seen.difference(now)
            .filter(|a| led.contains(a))
            .copied()
            .collect()
    }

    /// The instructions of the extents `own` that paths from `start` lead to.
    fn led(&self, start: u64, own: &BTreeSet<u64>) -> BTreeSet<u64> {
        let mut code: BTreeMap<u64, Instruction> = BTreeMap::new();
        for s in own {
            let end = self.extents().get(s).copied().unwrap_or(*s);
            let bytes = range_bytes(&self.image, *s, end).unwrap_or_default();
            let mut decoder = Decoder::with_ip(64, &bytes, *s, DecoderOptions::NONE);
            code.extend(decoder.iter().map(|x| (x.ip(), x)));
        }
        let jumps = self.tables_of(own);
        let mut out = BTreeSet::new();
        let mut todo = vec![start];
        // A jump to one address, by its extent.
        todo.extend(own.iter().flat_map(|s| self.indirect(*s).to.clone()));
        while let Some(at) = todo.pop() {
            let Some(x) = code.get(&at).filter(|_| out.insert(at)) else {
                continue;
            };
            if falls_through(x) {
                todo.push(x.next_ip());
            }
            if x.flow_control() != FlowControl::Call {
                todo.extend(direct_target(x));
            }
            if x.flow_control() == FlowControl::IndirectBranch {
                let table = jumps.iter().find(|(j, _)| *j == at);
                todo.extend(
                    table
                        .and_then(|(_, t)| t.as_ref())
                        .iter()
                        .flat_map(|t| &t.targets),
                );
            }
        }
        out
    }

    /// The indirect jumps of the function at `start`, whose reading holds `seen`, and of the code it
    /// runs on into.
    pub fn jumps(&self, start: u64, seen: &BTreeSet<u64>) -> Jumps {
        self.tables_of(&self.own(start, seen))
    }

    /// The indirect jumps of the extents `own`, one function.
    fn tables_of(&self, own: &BTreeSet<u64>) -> Jumps {
        if let Some(known) = lock(&self.read).get(own) {
            return Arc::clone(known);
        }
        let jumps = Arc::new(self.read(own));
        lock(&self.read).insert(own.clone(), Arc::clone(&jumps));
        jumps
    }

    /// What a listing of the function at `start` takes from its jumps (atl-107.86), by the tables its C
    /// is told of: whether one of them is a `switch` whose table is read, where the function ends, the
    /// tables that lie in it, and what is said of each jump that is not known to its end.
    /// Where `.eh_frame` gives the function no end no table is read: its extent runs to the next start
    /// that is known, which can be most of the image, and nothing found there would be listed.
    pub fn listed(&self, start: u64) -> Listed {
        let start = self.holder(start);
        let Some(end) = self.end(start) else {
            return self.unended(start);
        };
        let mut out = Listed::default();
        let indirect = self.indirect(start);
        if indirect.tables.is_empty() {
            return out;
        }
        for (at, table) in self.tables_of(&self.function(start)).iter() {
            if !(start..end).contains(at) {
                continue;
            }
            match table {
                None if indirect.out.contains(at) => {}
                None => {
                    out.end = Some(end);
                    let said = "where this jump leads is not read";
                    out.said.insert(*at, said.to_string());
                }
                Some(t) if t.calls => {}
                Some(t) => {
                    out.cases = true;
                    out.end = Some(end);
                    let own = |to: &&u64| (start..end).contains(*to);
                    let n = t.targets.iter().filter(own).count();
                    let others = t.targets.len() - n;
                    let mut said = Vec::new();
                    if t.end == End::Extent {
                        said.push(format!("the end of the jump's table is not known: {n} of its words lead into the function's code"));
                    }
                    if others > 0 {
                        said.push(format!("{others} of the table's words lead to code outside the function's extent, which is not listed here"));
                    }
                    if !said.is_empty() {
                        out.said.insert(*at, said.join("; "));
                    }
                }
            }
        }
        out.data = self.within(start);
        out
    }

    /// Where `.eh_frame` ends the function at `start`, no farther than the next one's start.
    fn end(&self, start: u64) -> Option<u64> {
        let end = *self.ends.get(&start)?;
        Some(end.min(*self.extents().get(&start)?))
    }

    /// [`Tables::listed`] of a function whose end the image does not say: the instructions its branches
    /// give it, and what is said of each jump of theirs that is no import's.
    fn unended(&self, start: u64) -> Listed {
        let mut out = Listed::default();
        let code = self.image.decode(start, LIMIT).unwrap_or_default();
        let jumps = |x: &Instruction| x.flow_control() == FlowControl::IndirectBranch && through(x);
        let Some(end) = code.last().filter(|_| code.iter().any(jumps)) else {
            return out;
        };
        let bytes = range_bytes(&self.image, start, end.next_ip()).unwrap_or_default();
        let mut body = Body::of(&bytes, start);
        for i in body.through.clone() {
            if !matches!(body.jump(i), Some(Leads::Out | Leads::To(_))) {
                let said = "the image does not say where the function ends, so where this jump leads is not read: cases can be missing here";
                out.said.insert(body.insns[i].ip(), said.to_string());
            }
        }
        out
    }

    /// The tables of the function at `start` that lie in it, in order.
    fn within(&self, start: u64) -> Vec<Data> {
        let Some(end) = self.end(start) else {
            return Vec::new();
        };
        let mut found = self.indirect(start).at();
        found.retain(|at| (start..end).contains(at));
        self.data_at(start, &found)
    }

    /// Those tables of the function at `start` that begin at one of `at`, in order.
    fn data_at(&self, start: u64, at: &BTreeSet<u64>) -> Vec<Data> {
        if at.is_empty() {
            return Vec::new();
        }
        let own = self.function(start);
        let jumps = self.tables_of(&own);
        let read = || jumps.iter().filter_map(|(_, t)| t.as_ref());
        let mut out: BTreeMap<u64, Data> = BTreeMap::new();
        for t in read().filter(|t| at.contains(&t.at)) {
            let to = t.at + t.targets.len() as u64 * t.width;
            let open = t.end == End::Extent;
            // Only of use where the end is not known.
            let next = open.then(|| self.led(start, &own));
            let next = next.iter().flatten().flat_map(|at| {
                let bytes = range_bytes(&self.image, *at, *at + 15).unwrap_or_default();
                let one = Decoder::with_ip(64, &bytes, *at, DecoderOptions::NONE).decode();
                direct_target(&one)
            });
            let cases = read().filter(|t| !t.calls).flat_map(|t| t.targets.clone());
            let data = Data {
                from: t.at,
                to,
                entries: t.targets.len(),
                open,
                next: next.chain(cases).filter(|n| open && *n >= to).min(),
            };
            // Two jumps can go through one table.
            let known = out.entry(t.at).or_insert_with(|| data.clone());
            if known.to < to || known.to == to && known.open {
                *known = data;
            }
        }
        out.into_values().collect()
    }

    /// The tables read that lie in `[start, end)`: those of the functions `.eh_frame` lists there, and
    /// where some of it is in no function, those of the whole image that lie in none.
    pub fn data(&self, start: u64, end: u64) -> Vec<Data> {
        let mut out = Vec::new();
        let mut at = start;
        let before = self.ends.range(..=start).next_back().map(|(s, _)| *s);
        let functions = self.ends.range(before.unwrap_or(start)..end);
        for (s, e) in functions.filter(|(_, e)| **e > start) {
            if at < *s {
                out.extend(self.strays(at, *s));
            }
            at = at.max(*e);
            out.extend(self.within(*s));
        }
        if at < end {
            out.extend(self.strays(at, end));
        }
        out.retain(|d| d.from < end && start < d.to);
        out.sort_by_key(|d| d.from);
        out.dedup();
        out
    }

    /// The tables that lie in no function and can reach into `[start, end)`.
    fn strays(&self, start: u64, end: u64) -> Vec<Data> {
        let strays = self.strays.get_or_init(|| {
            let mut out = BTreeMap::new();
            for s in self.ends.keys() {
                for at in self.indirect(*s).at() {
                    let held = self.ends.range(..=at).next_back();
                    let code = self.image.module().segment_at(at);
                    if held.is_none_or(|(_, end)| *end <= at) && code.is_ok_and(|s| s.executable) {
                        out.entry(at).or_insert(*s);
                    }
                }
            }
            out
        });
        let from = start.saturating_sub(MOST as u64 * 8);
        strays
            .range(from..end.max(from))
            .flat_map(|(at, s)| self.data_at(*s, &BTreeSet::from([*at])))
            .collect()
    }

    /// The jumps of `jumps` that lead to what is `wrong`: those whose table, read on, goes there, and
    /// where that does not account for all of it, those no table is read for.
    pub fn blamed(
        &self,
        jumps: &[(u64, Option<Table>)],
        wrong: &Wrong,
    ) -> Vec<(u64, Option<Table>)> {
        let mut out = Vec::new();
        let (mut foreign, mut broken) = (wrong.foreign.clone(), !wrong.broken.is_empty());
        for (at, table) in jumps {
            let Some(t) = table else { continue };
            let to = if t.calls { &t.targets } else { &t.beyond };
            let into: BTreeSet<u64> = to
                .iter()
                .map(|t| self.holder(*t))
                .filter(|s| wrong.foreign.contains(s))
                .collect();
            let breaks = !t.calls && to.iter().any(|t| wrong.broken.contains(t));
            if into.is_empty() && !breaks {
                continue;
            }
            out.push((*at, table.clone()));
            broken &= !breaks;
            if !into.is_empty() {
                // What runs on from an address of no function is of none either.
                let none = into.iter().any(|s| self.holding(*s).is_none());
                let reached = self.reached(into);
                foreign.retain(|s| !(reached.contains(s) || none && self.holding(*s).is_none()));
            }
        }
        if broken || !foreign.is_empty() {
            out.extend(jumps.iter().filter(|(_, t)| t.is_none()).cloned());
        }
        out
    }

    /// Whether the words after the last entry of `t`, a `switch`'s, lead to what is `wrong`.
    pub fn runs_on(&self, t: &Table, wrong: &Wrong) -> bool {
        let after = t.beyond.split_last().map_or(&[][..], |(_, after)| after);
        let hits =
            |to: &u64| wrong.broken.contains(to) || wrong.foreign.contains(&self.holder(*to));
        !t.calls && after.iter().any(hits)
    }

    /// The jumps of the extents `own`, one function, each with its table.
    fn read(&self, own: &BTreeSet<u64>) -> Vec<(u64, Option<Table>)> {
        let mut code = BTreeMap::new();
        let bodies: Vec<_> = own.iter().map(|s| self.indirect(*s)).collect();
        let jumps = || bodies.iter().flat_map(|b| &b.tables);
        let tables = jumps().filter_map(|(_, f)| Some(f.as_ref()?.at)).collect();
        jumps()
            .map(|(at, f)| {
                let table = f.as_ref();
                (
                    *at,
                    table.and_then(|f| self.settle(f, own, &tables, &mut code)),
                )
            })
            .collect()
    }

    /// What the entry at `at` of the table `f` leads to.
    fn entry(&self, f: &Found, at: u64) -> Option<u64> {
        let b = range_bytes(&self.image, at, at.checked_add(f.width())?).ok()?;
        if let (true, Some(to)) = (f.wide, self.words().get(&at)) {
            return Some(*to);
        }
        if f.wide {
            return Some(u64::from_le_bytes((*b).try_into().ok()?));
        }
        let offset = i32::from_le_bytes((*b).try_into().ok()?);
        Some(f.at.wrapping_add_signed(i64::from(offset)))
    }

    /// Where the words of the table `f` lead, to the end its index gives it.
    fn entries<'a>(&'a self, f: &'a Found) -> impl Iterator<Item = u64> + 'a {
        let nth = |i: usize| self.entry(f, f.at.checked_add(i as u64 * f.width())?);
        (0..f.count()).map_while(nth)
    }

    /// `f`'s entries and what they are, in the function whose extents are `own` and whose tables begin
    /// at `tables`; `None` where the first leads to no code of the function and to no other function.
    /// `code` is the instructions of the extents decoded so far.
    fn settle(
        &self,
        f: &Found,
        own: &BTreeSet<u64>,
        tables: &BTreeSet<u64>,
        code: &mut BTreeMap<u64, BTreeSet<u64>>,
    ) -> Option<Table> {
        let width = f.width();
        let nth = |i: usize| self.entry(f, f.at.checked_add(i as u64 * width)?);
        // A part none of whose code was seen is entered at its start.
        let mine = |t: u64, s: u64| own.contains(&s) || self.part(t, own).is_some();
        let count = f.count();
        let first = nth(0)?;
        let calls = self.extents().contains_key(&first) && !mine(first, first);
        let next = tables.range(f.at + 1..).next();
        let room = next.map_or(MOST, |next| (next - f.at).div_ceil(width) as usize);
        let mut targets = Vec::new();
        while targets.len() < count.min(room) {
            let Some(t) = nth(targets.len()) else { break };
            let fits = self.holding(t).is_some_and(|s| {
                if calls {
                    return s == t && !mine(t, s);
                }
                mine(t, s)
                    && code
                        .entry(s)
                        .or_insert_with(|| self.instructions(s))
                        .contains(&t)
            });
            if !fits {
                break;
            }
            targets.push(t);
        }
        if targets.is_empty() {
            return None;
        }
        let padding = |t: u64| range_bytes(&self.image, t, t + 1).is_ok_and(|b| *b == [0xcc]);
        let after = (targets.len()..targets.len() + AFTER)
            .map_while(|i| Some((i, nth(i)?)))
            .filter(|(_, t)| !targets.contains(t) && !padding(*t))
            .find(|(_, t)| {
                self.holding(*t).is_some_and(|s| {
                    code.entry(s)
                        .or_insert_with(|| self.instructions(s))
                        .contains(t)
                })
            });
        // An index one less than what was compared reaches the word before the table too.
        let before = f.at.checked_sub(width).and_then(|at| self.entry(f, at));
        let beyond = (targets.len()..WIDEST.max(targets.len()))
            .map_while(nth)
            .chain(before)
            .collect();
        Some(Table {
            at: f.at,
            width,
            // One of more entries than are read ends nowhere here.
            end: f
                .last
                .filter(|(last, _)| *last < MOST as u64 && targets.len() == count)
                .map_or(End::Extent, |(_, end)| end),
            targets,
            beyond,
            after,
            calls,
        })
    }

    /// The addresses of the instructions of the extent at `start`.
    fn instructions(&self, start: u64) -> BTreeSet<u64> {
        let end = self.extents().get(&start).copied().unwrap_or(start);
        let bytes = range_bytes(&self.image, start, end).unwrap_or_default();
        Decoder::with_ip(64, &bytes, start, DecoderOptions::NONE)
            .iter()
            .map(|x| x.ip())
            .collect()
    }
}

fn lock<T>(of: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether the indirect jump `insn` goes through a register or an indexed word, as a table's does,
/// and not through one word (an import's slot).
fn through(insn: &Instruction) -> bool {
    match insn.op0_kind() {
        OpKind::Register => true,
        OpKind::Memory => insn.memory_index() != Register::None,
        _ => false,
    }
}

/// Whether what follows `insn` may run after it.
fn falls_through(insn: &Instruction) -> bool {
    !matches!(
        insn.flow_control(),
        FlowControl::UnconditionalBranch
            | FlowControl::IndirectBranch
            | FlowControl::Return
            | FlowControl::Exception
            | FlowControl::Interrupt
    )
}

/// Where an indirect jump leads.
enum Leads {
    /// One address, loaded before it.
    To(u64),
    Table(Found),
    /// What a word of memory holds that is no table's: out of the function, as through the word itself.
    Out,
}

/// One extent's instructions, and the branches into them.
struct Body {
    insns: Vec<Instruction>,
    into: BTreeMap<usize, Vec<usize>>,
    /// The indirect jumps through a register or an indexed word.
    through: Vec<usize>,
    /// Where those of them lead that are known to lead through a table, or to one address.
    to: BTreeMap<usize, BTreeSet<u64>>,
    info: InstructionInfoFactory,
}

/// The low `bits` of a register, zero-extended: what a value followed back is, at some point.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Held {
    register: Register,
    bits: u32,
}

/// An unsigned compare a path to the jump goes through: its operand, the highest value of it that
/// takes the path, and its address.
struct Bound {
    held: Held,
    last: u64,
    at: u64,
}

/// Takes `most` and what was added since, by `end`, for `last` where it is lower.
fn lower(last: &mut Option<(u64, End)>, most: u64, added: i64, end: End) {
    let most = most.checked_add_signed(added);
    if let Some(most) = most.filter(|m| last.is_none_or(|(l, _)| *m < l)) {
        *last = Some((most, end));
    }
}

/// Takes those of `bounds` that hold of `index` into `last`: of its register, and of no fewer bits
/// than it has, or than it is known to need.
fn compared(last: &mut Option<(u64, End)>, bounds: &mut Vec<Bound>, index: Held, added: i64) {
    while let Some(i) = bounds.iter().position(|b| {
        let fits = |l: u64| added == 0 && l.checked_shr(b.held.bits).unwrap_or(0) == 0;
        b.held.register == index.register
            && (index.bits <= b.held.bits || last.is_some_and(|(l, _)| fits(l)))
    }) {
        let b = bounds.remove(i);
        lower(last, b.last, added, End::Compare(b.at));
    }
}

impl Body {
    fn of(bytes: &[u8], start: u64) -> Body {
        let mut decoder = Decoder::with_ip(64, bytes, start, DecoderOptions::NONE);
        let insns: Vec<Instruction> = decoder.iter().collect();
        let mut into: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (i, x) in insns.iter().enumerate() {
            let branches = matches!(
                x.flow_control(),
                FlowControl::ConditionalBranch | FlowControl::UnconditionalBranch
            );
            let to = branches.then(|| direct_target(x)).flatten();
            if let Some(k) = to.and_then(|t| insns.binary_search_by_key(&t, Instruction::ip).ok()) {
                into.entry(k).or_default().push(i);
            }
        }
        let through = (0..insns.len())
            .filter(|i| {
                let x = &insns[*i];
                x.flow_control() == FlowControl::IndirectBranch && through(x)
            })
            .collect();
        Body {
            insns,
            through,
            to: BTreeMap::new(),
            into,
            info: InstructionInfoFactory::new(),
        }
    }

    fn falls_through(&self, i: usize) -> bool {
        falls_through(&self.insns[i])
    }

    /// The instruction every path to instruction `i` comes from: the one before it, or the one
    /// branch to it. `None` where there are several, or none.
    fn before(&self, i: usize) -> Option<usize> {
        let falls = i.checked_sub(1).filter(|p| self.falls_through(*p));
        match (falls, self.into.get(&i).map(Vec::as_slice)) {
            (Some(p), None) => Some(p),
            (None, Some([from])) => Some(*from),
            _ => None,
        }
    }

    fn writes(&mut self, i: usize, r: Register) -> bool {
        let x = self.insns[i];
        written(&mut self.info, &x).contains(&r)
    }

    /// The instructions a path may come to instruction `i` from: the one before it, the branches to it,
    /// and for one nothing is seen to lead to, but the first, every jump that is not known to lead
    /// elsewhere.
    fn from(&self, i: usize) -> Vec<usize> {
        let runs = i.checked_sub(1);
        let mut out = Vec::new();
        out.extend(runs.filter(|p| self.falls_through(*p)));
        out.extend(self.into.get(&i).into_iter().flatten());
        if out.is_empty() && i != 0 {
            let at = self.insns[i].ip();
            let may = |j: &&usize| self.to.get(j).is_none_or(|to| to.contains(&at));
            out.extend(self.through.iter().filter(may));
        }
        out
    }

    /// The address `r` holds at instruction `i`: what every `lea` a path to it comes from gives it,
    /// where they give one and nothing else does.
    fn address(&mut self, i: usize, r: Register) -> Option<u64> {
        let mut one = None;
        let mut todo = vec![(i, r)];
        // Each instruction and register once, so it ends.
        let mut seen = BTreeSet::from([(i, r as u32)]);
        while let Some((at, r)) = todo.pop() {
            for p in self.from(at) {
                let mut r = r;
                if self.writes(p, r) {
                    let x = self.insns[p];
                    if x.op0_kind() != OpKind::Register || x.op0_register() != r {
                        return None;
                    }
                    if x.mnemonic() == Mnemonic::Lea {
                        let to = rip(&x)?;
                        if one.is_some_and(|o| o != to) {
                            return None;
                        }
                        one = Some(to);
                        continue;
                    }
                    if x.mnemonic() != Mnemonic::Mov || !x.op1_register().is_gpr64() {
                        return None;
                    }
                    r = x.op1_register();
                }
                if seen.insert((p, r as u32)) {
                    todo.push((p, r));
                }
            }
        }
        one
    }

    /// Where the indirect jump at `i` leads.
    fn jump(&mut self, i: usize) -> Option<Leads> {
        let x = self.insns[i];
        if x.op0_kind() == OpKind::Memory {
            return self.table(i, true);
        }
        // Back to what the register jumped through was given.
        let r = x.op0_register();
        let mut at = i;
        let mut added = None;
        for _ in 0..BACK {
            let p = self.before(at)?;
            at = p;
            if !self.writes(p, r) {
                continue;
            }
            let x = self.insns[p];
            if x.op0_kind() != OpKind::Register || x.op0_register().full_register() != r {
                return None;
            }
            match x.mnemonic() {
                Mnemonic::Lea => return rip(&x).map(Leads::To),
                Mnemonic::Add if added.is_none() && x.op1_kind() == OpKind::Register => {
                    added = Some((p, x.op1_register()));
                    // `add b, r`: the entry is in the register added.
                    if self.address(p, r).is_some() {
                        let entry = self.entry(p, x.op1_register())?;
                        return self.based(entry, p, r);
                    }
                }
                Mnemonic::Movsxd if x.op1_kind() == OpKind::Memory => {
                    let (add, base) = added?;
                    return self.based(p, add, base);
                }
                Mnemonic::Mov if x.op1_kind() == OpKind::Memory && added.is_none() => {
                    if x.memory_index() == Register::None {
                        return Some(Leads::Out);
                    }
                    return self.table(p, true);
                }
                _ => return None,
            }
        }
        None
    }

    /// The `movsxd` that gave `r` its value at `i`.
    fn entry(&mut self, i: usize, r: Register) -> Option<usize> {
        let mut at = i;
        for _ in 0..BACK {
            at = self.before(at)?;
            if self.writes(at, r) {
                let x = self.insns[at];
                return (x.mnemonic() == Mnemonic::Movsxd && x.op1_kind() == OpKind::Memory)
                    .then_some(at);
            }
        }
        None
    }

    /// The table of 32-bit entries loaded at `load`, held to the address `base` adds at `add`.
    fn based(&mut self, load: usize, add: usize, base: Register) -> Option<Leads> {
        let added = self.address(add, base)?;
        match self.table(load, false)? {
            Leads::Table(f) if f.at == added => Some(Leads::Table(f)),
            _ => None,
        }
    }

    /// The table instruction `load` reads an entry of.
    fn table(&mut self, load: usize, wide: bool) -> Option<Leads> {
        let x = self.insns[load];
        let scale = if wide { 8 } else { 4 };
        if x.memory_index_scale() != scale || x.memory_size().size() != scale as usize {
            return None;
        }
        let base = match x.memory_base() {
            Register::None => 0,
            b => self.address(load, b)?,
        };
        let index = x.memory_index();
        Some(Leads::Table(Found {
            at: base.wrapping_add(x.memory_displacement64()),
            wide,
            last: self.last(load, index),
        }))
    }

    /// The highest value the index `r` has at `load`, and what says so: the lowest of the compares, the
    /// masks and the shift met on the one path back from it.
    fn last(&mut self, load: usize, r: Register) -> Option<(u64, End)> {
        let mut index = Held {
            register: r,
            bits: 64,
        };
        // What was added to the value since: the index is it and `added`.
        let mut added = 0i64;
        let mut bounds: Vec<Bound> = Vec::new();
        let mut last: Option<(u64, End)> = None;
        let mut at = load;
        for _ in 0..BACK {
            let Some(p) = self.before(at) else { break };
            let x = self.insns[p];
            if x.flow_control() == FlowControl::ConditionalBranch {
                // A branch to where it falls through says nothing.
                let taken = p + 1 != at;
                bounds.extend(self.bound(p, taken));
            }
            let writes = written(&mut self.info, &x);
            let mut begins = false;
            if writes.contains(&index.register) {
                if let Some(h) = moved(&x, index) {
                    index = h;
                } else if let Some((from, by)) = stepped(&x, index) {
                    index = from;
                    added = added.checked_add(by)?;
                } else if let Some(most) = masked(&x, index) {
                    lower(&mut last, most, added, End::Mask(x.ip()));
                    compared(&mut last, &mut bounds, index, added);
                } else {
                    // The value begins here.
                    begins = true;
                    if let Some(bits) = gives(&x, index.register) {
                        index.bits = index.bits.min(bits);
                        if let Some(most) = self.shifted(p) {
                            lower(&mut last, most, added, End::Mask(x.ip()));
                        }
                    }
                    compared(&mut last, &mut bounds, index, added);
                }
            }
            if begins {
                break;
            }
            // Of what the register compared holds before `x`, only what `x` copied is known.
            bounds.retain_mut(|b| {
                !writes.contains(&b.held.register)
                    || moved(&x, b.held).map(|h| b.held = h).is_some()
            });
            compared(&mut last, &mut bounds, index, added);
            at = p;
        }
        last
    }

    /// The highest value the shift right at `i` leaves: its register held a value of so many bits on
    /// the one path to it (`movzx edi, byte [m]; mov r9d, edi; shr r9d, 5`).
    fn shifted(&mut self, i: usize) -> Option<u64> {
        let x = self.insns[i];
        if x.mnemonic() != Mnemonic::Shr || x.op1_kind() != OpKind::Immediate8 {
            return None;
        }
        let to = x.op0_register();
        let mut held = Held {
            register: to.full_register(),
            bits: to.size() as u32 * 8,
        };
        let mut at = i;
        for _ in 0..BACK {
            let Some(before) = self.before(at) else {
                break;
            };
            at = before;
            let from = self.insns[at];
            if !written(&mut self.info, &from).contains(&held.register) {
                continue;
            }
            match moved(&from, held) {
                // A signed copy fills the high bits.
                Some(_) if from.mnemonic() == Mnemonic::Movsxd => return None,
                Some(h) => held = h,
                None => {
                    held.bits = held.bits.min(gives(&from, held.register)?);
                    break;
                }
            }
        }
        let left = held.bits.checked_sub(u32::from(x.immediate8()))?;
        Some((1u64 << left.min(63)) - 1)
    }

    /// What the conditional branch at `branch`, taken or not, says of the operand it was compared
    /// with: an unsigned bound.
    fn bound(&self, branch: usize, taken: bool) -> Option<Bound> {
        // The compare must be of what the register holds at the branch.
        let mut info = InstructionInfoFactory::new();
        let mut since = BTreeSet::new();
        let mut at = branch;
        let compare = (0..BACK).find_map(|_| {
            at = self.before(at)?;
            let x = self.insns[at];
            let sets = x.rflags_modified() != 0;
            if !sets {
                since.extend(written(&mut info, &x));
            }
            sets.then_some(x)
        })?;
        if compare.mnemonic() != Mnemonic::Cmp || compare.op0_kind() != OpKind::Register {
            return None;
        }
        let r = compare.op0_register();
        // `ah` is no low part of its register.
        if matches!(r, Register::AH | Register::BH | Register::CH | Register::DH) {
            return None;
        }
        let bits = r.size() as u32 * 8;
        let limit = immediate(&compare, bits)?;
        let last = match (self.insns[branch].condition_code(), taken) {
            (ConditionCode::a, false) | (ConditionCode::be, true) => limit,
            (ConditionCode::ae, false) | (ConditionCode::b, true) => limit.checked_sub(1)?,
            _ => return None,
        };
        if since.contains(&r.full_register()) {
            return None;
        }
        Some(Bound {
            held: Held {
                register: r.full_register(),
                bits,
            },
            last,
            at: compare.ip(),
        })
    }
}

/// The immediate `x` compares a register of `bits` bits with, as an unsigned value of that width.
fn immediate(x: &Instruction, bits: u32) -> Option<u64> {
    matches!(
        x.op1_kind(),
        OpKind::Immediate8
            | OpKind::Immediate16
            | OpKind::Immediate32
            | OpKind::Immediate8to16
            | OpKind::Immediate8to32
            | OpKind::Immediate8to64
            | OpKind::Immediate32to64
    )
    .then(|| x.immediate(1) & (u64::MAX >> (64 - bits)))
}

/// Where `held`, after the copy `x` wrote its register, was before it: the low bits of the register
/// copied. `None` where `x` is no copy of a register that keeps them. A signed copy is one too: the
/// bound it is held to is unsigned and lower than its sign.
fn moved(x: &Instruction, held: Held) -> Option<Held> {
    let copies = matches!(
        x.mnemonic(),
        Mnemonic::Mov | Mnemonic::Movzx | Mnemonic::Movsxd
    ) && x.op1_kind() == OpKind::Register;
    let (to, from) = (x.op0_register(), x.op1_register());
    let whole = to.is_gpr32() || to.is_gpr64();
    let low = !matches!(
        from,
        Register::AH | Register::BH | Register::CH | Register::DH
    ) && from.is_gpr();
    (copies && whole && low && to.full_register() == held.register).then(|| Held {
        register: from.full_register(),
        bits: held.bits.min(from.size() as u32 * 8),
    })
}

/// Where the 64-bit `held`, which `x` gave a register and a number added (`lea rsi, [r15-1]`,
/// `dec r15`), was before it, and the number.
fn stepped(x: &Instruction, held: Held) -> Option<(Held, i64)> {
    if x.op0_kind() != OpKind::Register || x.op0_register() != held.register || held.bits != 64 {
        return None;
    }
    let of = x.memory_base();
    match x.mnemonic() {
        Mnemonic::Dec => Some((held, -1)),
        Mnemonic::Inc => Some((held, 1)),
        Mnemonic::Lea if of.is_gpr64() && x.memory_index() == Register::None => Some((
            Held {
                register: of,
                bits: 64,
            },
            x.memory_displacement64() as i64,
        )),
        _ => None,
    }
}

/// How many low bits the value `x` begins in `register` has, the rest zero; `None` where `x` writes a
/// part of it, or something else too.
fn gives(x: &Instruction, register: Register) -> Option<u32> {
    let to = x.op0_register();
    if x.op0_kind() != OpKind::Register || to.full_register() != register {
        return None;
    }
    match x.mnemonic() {
        Mnemonic::Movzx => Some(match x.op1_kind() {
            OpKind::Register => x.op1_register().size() as u32 * 8,
            _ => x.memory_size().size() as u32 * 8,
        }),
        _ if to.is_gpr32() => Some(32),
        _ if to.is_gpr64() => Some(64),
        _ => None,
    }
}

/// The highest value the mask `x` leaves of `held`, all of which it is of.
fn masked(x: &Instruction, held: Held) -> Option<u64> {
    let of = x.op0_register();
    if x.mnemonic() != Mnemonic::And || of.full_register() != held.register {
        return None;
    }
    let bits = of.size() as u32 * 8;
    // A 32-bit one clears the rest of the register.
    let whole = bits >= 32 || held.bits <= bits;
    let high = matches!(
        of,
        Register::AH | Register::BH | Register::CH | Register::DH
    );
    (whole && !high).then(|| immediate(x, bits)).flatten()
}
