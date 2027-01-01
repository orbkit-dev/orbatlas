// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What a function reads of its own copy of an argument (atl-107.99). A library often copies the
//! structure it is handed, to its frame or into an object of its own, and reads the fields there. The
//! walk stops at the copy, for it follows the argument's pointer alone.
//!
//! This follows the bytes. From an export on, and into each function that is called by address with
//! what this very call gives it, it holds which bytes of which object are the argument's, unchanged
//! since they were copied, and which places each register may point to. A read is one of the argument's
//! field where on every way to it the address is that field of the argument or of its copy.
//!
//! What it holds is only what a rule here shows. A store it can place takes the bytes it covers; one
//! it cannot place ends every copy, but one in a frame whose address has not gone out. A function whose
//! ways are not all known (a jump through a register, a frame left open, a direction flag that may be
//! set) shows nothing, and a call of it ends every copy but those same ones. What it assumes beside
//! the walk is in [`super::super::file::ASSUMES`].
//!
use super::copy::{joined, Piece};
use super::*;

/// The most readings of functions one export is given; past them nothing is said of it.
const MOST: usize = 4096;

/// The most steps the reading of one function takes for each of its instructions.
const TURNS: usize = 256;

/// The deepest call followed.
const DEEPEST: usize = 48;

/// The function that writes the same number to every byte it is given, by its name as [`COPIES`] are.
const MEMSET: &str = "memset";

/// The name of the variable that holds the number each guarded frame ends with.
const GUARD: &str = "__stack_chk_guard";

/// The bytes of an address.
const ADDRESS: i64 = 8;

/// The most places a register is held to point to.
const PLACES: usize = 8;

/// A read of an argument's field in the library's own copy, without the way to it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct OwnRead {
    pub argument: u8,
    pub offset: i64,
    pub width: u64,
    pub at: u64,
    pub function: u64,
}

/// Each read with the shortest way to it and the instructions that made the copy it reads.
pub type OwnReads = BTreeMap<OwnRead, (Chain, BTreeSet<u64>)>;

/// An object in memory. Two of them may be one, but for what [`may_be_one`] tells apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Object {
    /// What the export's caller passes.
    Argument(u8),
    /// The frame of the function `depth` calls down, counted from its stack pointer at the entry or
    /// from the one it aligned.
    Frame { depth: usize, aligned: bool },
    /// What the last call at `at` returned.
    Result { depth: usize, at: u64 },
    /// What the function `depth` calls down finds in a register nothing is known of.
    Input { depth: usize, input: u8 },
    /// The image, whose variables are named by address.
    Image,
    /// What nothing writes in the image, named by address as well: an address counted from there stays
    /// there, as one counted from any object stays in it.
    Constant,
    /// The number the platform's ABI has a function put in its frame, which is nobody's address.
    Guard,
}

impl Object {
    fn depth(self) -> usize {
        match self {
            Object::Frame { depth, .. }
            | Object::Result { depth, .. }
            | Object::Input { depth, .. } => depth,
            Object::Argument(_) | Object::Image | Object::Constant | Object::Guard => 0,
        }
    }

    fn is_frame(self) -> bool {
        matches!(self, Object::Frame { .. })
    }
}

/// An object and how far from its start; `None`: anywhere in it.
pub type Place = (Object, Option<i64>);

/// What a register or a word of the stack holds.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Default)]
struct Held {
    /// The places it is one of, a number on another way; `None`: anything.
    places: Option<BTreeSet<Place>>,
    /// The objects whose address it may be made from beside them.
    of: BTreeSet<Object>,
    /// Those of `of` that no way here shows it to be an address of: it is made from one in its lower
    /// 32 bits alone, the upper ones 0, or code not read was given one and returned it.
    unshown: BTreeSet<Object>,
    /// Left in the register by a call: nobody's, until an instruction uses it.
    stale: bool,
    /// What else it may be the address of.
    loose: Loose,
}

/// What an address may be of beside what is known of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
enum Loose {
    #[default]
    Nothing,
    /// The export's caller passed it, or put it in what it passed: assumed of no object the library
    /// holds, but one whose address the library was seen to hand out ([`GivenOut`]).
    Caller,
    /// It was loaded where nothing is known of memory, or returned by code not read: any object but a
    /// frame whose address has not gone out.
    Any,
}

/// The places of objects the library holds whose address an export returns, or stores where its
/// caller reads it.
pub type GivenOut = BTreeSet<Place>;

impl Held {
    fn at(object: Object, offset: Option<i64>) -> Held {
        Held {
            places: Some(BTreeSet::from([(object, offset)])),
            ..Held::default()
        }
    }

    fn number() -> Held {
        Held {
            places: Some(BTreeSet::new()),
            ..Held::default()
        }
    }

    /// Anything, made from the addresses of `of`.
    fn made(of: BTreeSet<Object>) -> Held {
        Held {
            of,
            ..Held::default()
        }
    }

    /// Anything, made from what has gone out.
    fn loose() -> Held {
        Held {
            loose: Loose::Any,
            ..Held::default()
        }
    }

    /// Anything the export's caller has.
    fn the_callers() -> Held {
        Held {
            loose: Loose::Caller,
            ..Held::default()
        }
    }

    /// The objects it is shown to be an address of, or may be made into one of. Where it is known what
    /// it is, what it was made from is none: a call that was given that address returned it.
    fn shown(&self) -> BTreeSet<Object> {
        match &self.places {
            Some(places) => places.iter().map(|(o, _)| *o).collect(),
            None => &self.of - &self.unshown,
        }
    }

    /// Those of `of` that a call given it is given: half an address is none, and what a call not read
    /// was given is out, as all that one it returned may be of.
    fn given_of(&self) -> BTreeSet<Object> {
        &self.of - &self.unshown
    }

    /// Every object whose address it may be, or be made from.
    fn objects(&self) -> BTreeSet<Object> {
        let places = self.places.iter().flatten().map(|(o, _)| *o);
        places.chain(self.of.iter().copied()).collect()
    }

    fn either(&self, other: &Held) -> Held {
        let both = self.places.as_ref().zip(other.places.as_ref());
        let places = both.map(|(a, b)| a | b).filter(|p| p.len() <= PLACES);
        let mut of = &self.of | &other.of;
        if places.is_none() {
            of.extend(self.objects());
            of.extend(other.objects());
        }
        // One of them may be a whole address of it.
        let unshown = match places {
            Some(_) => BTreeSet::new(),
            None => &of - &(&self.shown() | &other.shown()),
        };
        Held {
            places,
            of,
            unshown,
            // An argument is set on every way.
            stale: self.stale || other.stale,
            loose: self.loose.max(other.loose),
        }
    }

    /// `by` bytes on; `None`: any number, inside the object.
    fn moved(&self, by: Option<i64>) -> Held {
        let to =
            |(o, at): &(Object, Option<i64>)| (*o, at.zip(by).map(|(at, by)| at.wrapping_add(by)));
        Held {
            places: self.places.as_ref().map(|p| p.iter().map(to).collect()),
            of: self.of.clone(),
            unshown: BTreeSet::new(),
            stale: false,
            loose: self.loose,
        }
    }

    /// Whether it names no object.
    fn is_nothing(&self) -> bool {
        self.places.is_none() && self.of.is_empty()
    }

    fn used(&self) -> Held {
        Held {
            stale: false,
            ..self.clone()
        }
    }

    /// The one place it is, exactly.
    fn single(&self) -> Option<(Object, i64)> {
        let places = self.places.as_ref().filter(|p| p.len() == 1)?;
        let (object, at) = places.first()?;
        Some((*object, (*at)?))
    }

    /// It holds nothing of the objects `gone` says are no more.
    fn without(&mut self, gone: impl Fn(Object) -> bool) {
        let places = self.places.iter().flatten();
        if places.clone().any(|(o, _)| gone(*o)) {
            self.of.extend(places.map(|(o, _)| *o).collect::<Vec<_>>());
            self.places = None;
        }
        self.of.retain(|o| !gone(*o));
        self.unshown.retain(|o| !gone(*o));
    }
}

/// All addresses that may be somewhere, as far as a call given them is asked for: many [`Held`] in one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Default)]
struct Addresses {
    /// The least place of each object one of them is at; the whole object where it is not known.
    least: BTreeMap<Object, i64>,
    /// What one that is loose may be of beside the object it is named for.
    beside: BTreeSet<Object>,
    /// One of them is loose so: any object but these, which every such one is named for.
    any: Option<BTreeSet<Object>>,
    callers: Option<BTreeSet<Object>>,
}

impl Addresses {
    fn is_empty(&self) -> bool {
        self.least.is_empty() && self.any.is_none() && self.callers.is_none()
    }

    fn put(&mut self, held: &Held) {
        let places = held.places.iter().flatten();
        let places = places.map(|(o, at)| (*o, at.unwrap_or(i64::MIN)));
        let named: BTreeSet<Object> = places.clone().map(|(o, _)| o).collect();
        let beside = held.loose == Loose::Any && !named.is_empty();
        let (beside, whole) = match beside {
            true => (held.given_of(), BTreeSet::new()),
            false => (BTreeSet::new(), held.given_of()),
        };
        self.beside.extend(beside);
        let whole = whole.into_iter().map(|o| (o, i64::MIN));
        let least = places.chain(whole).collect::<Vec<_>>();
        let (any, callers) = match held.loose {
            Loose::Nothing => (None, None),
            Loose::Caller => (None, Some(named)),
            Loose::Any => (Some(named), None),
        };
        self.add(least, &any, &callers);
    }

    fn put_all(&mut self, other: &Addresses) {
        self.beside.extend(&other.beside);
        let least = other.least.iter().map(|(o, at)| (*o, *at));
        self.add(least, &other.any, &other.callers);
    }

    fn add(
        &mut self,
        least: impl IntoIterator<Item = (Object, i64)>,
        any: &Option<BTreeSet<Object>>,
        callers: &Option<BTreeSet<Object>>,
    ) {
        for (object, at) in least {
            let there = self.least.entry(object).or_insert(at);
            *there = (*there).min(at);
        }
        for (here, other) in [(&mut self.any, any), (&mut self.callers, callers)] {
            *here = match (here.take(), other) {
                (Some(a), Some(b)) => Some(&a & b),
                (a, b) => a.or_else(|| b.clone()),
            };
        }
    }

    /// They as what a call is given.
    fn held(&self) -> Vec<Held> {
        let places = |of: &mut dyn Iterator<Item = (&Object, &i64)>| {
            let places = of.map(|(o, at)| (*o, Some(*at).filter(|at| *at != i64::MIN)));
            Some(places.collect::<BTreeSet<Place>>())
        };
        let mut out = vec![Held {
            places: places(&mut self.least.iter()),
            ..Held::default()
        }];
        for (loose, but) in [(Loose::Any, &self.any), (Loose::Caller, &self.callers)] {
            out.extend(but.iter().map(|but| Held {
                places: places(&mut self.least.iter().filter(|(o, _)| but.contains(*o))),
                loose,
                of: match loose {
                    Loose::Any => self.beside.clone(),
                    _ => BTreeSet::new(),
                },
                ..Held::default()
            }));
        }
        out
    }

    /// Nothing is of the objects `gone` says are no more.
    fn without(&mut self, gone: impl Fn(Object) -> bool) {
        self.least.retain(|o, _| !gone(*o));
        self.beside.retain(|o| !gone(*o));
        for but in [&mut self.any, &mut self.callers].into_iter().flatten() {
            but.retain(|o| !gone(*o));
        }
    }
}

/// Bytes of an argument at `from` in a register or behind an address, and what copied them; nothing
/// did where they are the argument's own.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Part {
    from: u64,
    width: u64,
    argument: u8,
    offset: i64,
    by: BTreeSet<u64>,
}

/// The bytes that are the same ones of an argument in `a` and in `b`.
fn common(a: &[Part], b: &[Part]) -> Vec<Part> {
    let mut out = Vec::new();
    for a in a {
        for b in b {
            let (from, end) = (a.from.max(b.from), (a.from + a.width).min(b.from + b.width));
            let apart = |p: &Part| p.offset.wrapping_sub_unsigned(p.from);
            if from < end && a.argument == b.argument && apart(a) == apart(b) {
                out.push(Part {
                    from,
                    width: end - from,
                    argument: a.argument,
                    offset: apart(a).wrapping_add_unsigned(from),
                    by: &a.by | &b.by,
                });
            }
        }
    }
    out
}

/// What a run of bytes in memory holds.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Holds {
    /// The argument's bytes, `apart` further from its start than they are here, copied by `at`.
    Copy {
        argument: u8,
        apart: i64,
        at: BTreeSet<u64>,
    },
    /// A pointer, stored whole.
    Pointer(Held),
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Cell {
    width: i64,
    holds: Holds,
}

impl Cell {
    fn pointer(&self) -> Option<Held> {
        match &self.holds {
            Holds::Pointer(held) => Some(held.clone()),
            Holds::Copy { .. } => None,
        }
    }

    /// What addresses may be in it: among bytes of an argument, those its caller put there.
    fn addresses(&self) -> Held {
        self.pointer().unwrap_or_else(Held::the_callers)
    }
}

/// A part of [`Known`], which is copied for each instruction and seldom changed: copies are one until
/// one of them is written.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Default)]
struct Shared<T>(Rc<T>);

impl<T> std::ops::Deref for Shared<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: Clone> std::ops::DerefMut for Shared<T> {
    fn deref_mut(&mut self) -> &mut T {
        Rc::make_mut(&mut self.0)
    }
}

/// What is known before an instruction, beside the walk's state.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Known {
    held: [Held; 16],
    /// What the vector registers may hold the addresses of.
    vectors: [Held; 16],
    /// By a general register's number, a vector's from 16 on.
    loaded: Shared<BTreeMap<usize, Vec<Part>>>,
    cells: Shared<BTreeMap<(Object, i64), Cell>>,
    /// The objects whose address was given to a call, or stored where this does not follow it.
    out: Shared<BTreeSet<Object>>,
    /// `(object, from, to)`: the addresses that may be somewhere in these bytes of the object and that
    /// no cell tells of, for one was ended, half written over or there on one way only.
    kept: Shared<BTreeMap<(Object, i64, i64), Addresses>>,
    /// Where each copy ended when it was made, by its object, its argument and how far that is.
    ended: Shared<BTreeMap<(Object, u8, i64), i64>>,
    /// The bytes of frames that may have been written since the last call, `(frame, from, to)`: an
    /// argument on the stack was.
    written: Shared<BTreeSet<(Object, i64, i64)>>,
    /// The bytes of frames that may have been written on some way here, as `written`.
    touched: Shared<BTreeSet<(Object, i64, i64)>>,
}

/// Whether a store through a pointer to `to` may write `there`, another object.
fn may_be_one(to: Object, there: Object, out: &BTreeSet<Object>) -> bool {
    use Object::{Argument, Constant, Frame, Guard, Image, Input, Result};
    match (to, there) {
        // A variable's own address is the variable's alone.
        (Image | Constant, _) => false,
        // Each frame is an object of its own.
        (Frame { .. }, Frame { .. }) => false,
        (frame @ Frame { depth: f, .. }, other) | (other, frame @ Frame { depth: f, .. }) => {
            let older = match other {
                // What the export was passed, and the image, are older than every frame.
                Argument(_) | Image | Constant | Guard => true,
                // What its function was passed, or a caller of it was returned, than this one.
                Input { depth, .. } => depth <= f,
                Result { depth, .. } => depth < f,
                Frame { .. } => true,
            };
            !older && out.contains(&frame)
        }
        _ => true,
    }
}

/// The bytes `from..to` of `object` added to `all`, one with what they touch.
fn add(all: &mut BTreeSet<(Object, i64, i64)>, object: Object, mut from: i64, mut to: i64) {
    all.retain(|(o, low, high)| {
        let beside = *o == object && *low <= to && from <= *high;
        if beside {
            (from, to) = (from.min(*low), to.max(*high));
        }
        !beside
    });
    all.insert((object, from, to));
}

impl Known {
    /// What is stored or passed on where this does not follow it: the objects of `of`, and those
    /// whose address is in one of them.
    fn goes_out(&mut self, of: &BTreeSet<Object>) {
        let mut pending: Vec<Object> = of.iter().copied().collect();
        while let Some(object) = pending.pop() {
            if self.out.insert(object) {
                pending.extend(self.pointed_from(object));
            }
        }
    }

    /// The objects whose address is stored in `object`.
    fn pointed_from(&self, object: Object) -> BTreeSet<Object> {
        let pointers = self.pointers_in(object, i64::MIN);
        pointers.iter().flat_map(Held::objects).collect()
    }

    /// The addresses that may be in `object` and end behind `from`.
    fn pointers_in(&self, object: Object, from: i64) -> Vec<Held> {
        self.pointers_between(object, from, i64::MAX)
    }

    /// The addresses that may be in the bytes of `object` between `from` and `end`.
    fn pointers_between(&self, object: Object, from: i64, end: i64) -> Vec<Held> {
        let in_it = self.cells.range((object, i64::MIN)..=(object, i64::MAX));
        let in_it = in_it.filter(|((_, at), c)| *at < end && at.saturating_add(c.width) > from);
        let told = in_it.map(|(_, c)| c.addresses()).filter(|h| !h.stale);
        let kept = self.kept.iter();
        let kept = kept.filter(|((o, at, to), _)| *o == object && *at < end && *to > from);
        told.chain(kept.flat_map(|(_, all)| all.held())).collect()
    }

    /// Somewhere from `from` to `to` of `object` may be `all`, and no cell tells where.
    fn keep(&mut self, object: Object, (from, to): (i64, i64), all: &Addresses) {
        // Nothing writes what is constant.
        if !all.is_empty() && from < to && object != Object::Constant {
            self.kept
                .entry((object, from, to))
                .or_default()
                .put_all(all);
        }
    }

    /// `held` is stored in `width` bytes through `to`, where no cell tells of it.
    fn store(&mut self, to: &Held, width: Option<u64>, held: &Held) {
        let mut all = Addresses::default();
        all.put(held);
        let width = width.and_then(|n| i64::try_from(n).ok());
        for (object, at) in to.places.iter().flatten() {
            let end = at.zip(width).map(|(at, n)| at.saturating_add(n));
            let bytes = (at.unwrap_or(i64::MIN), end.unwrap_or(i64::MAX));
            self.keep(*object, bytes, &all);
        }
        // Through a pointer that is not known, or one a call returned that is of another object than the
        // one it is named for, into any that is out. A call given an object by such an address counts
        // as given all that is out, but for this very object: so of its own address alone it is asked.
        // The caller's own are none the library holds, as assumed of a call given one.
        if is_the_callers(to) {
            return;
        }
        let named: BTreeSet<Object> = to.places.iter().flatten().map(|(o, _)| *o).collect();
        let other = |o: &Object| {
            let one = |n: &Object| n != o && may_be_one(*n, *o, &self.out);
            (named.is_empty() || named.iter().any(one)) && !named.contains(o)
        };
        let others = &*self.out | &to.of;
        let others: Vec<Object> = others.into_iter().filter(other).collect();
        for object in others {
            let whole = (i64::MIN, i64::MAX);
            if object.is_frame() {
                self.keep(object, whole, &all);
            } else if let Some(least) = all.least.get(&object) {
                let mut own = Addresses::default();
                own.least.insert(object, *least);
                self.keep(object, whole, &own);
            }
        }
    }

    /// The bytes from `from` to `to` of `object` are surely others now: no address that no cell tells of
    /// is in them, nor in fewer bytes beside them than an address has.
    fn written_over(&mut self, object: Object, (from, to): (i64, i64)) {
        let touched = |(o, a, b): &(Object, i64, i64)| {
            *o == object && *a < to && *b > from && (from <= *a || *b <= to)
        };
        let touched: Vec<_> = self.kept.keys().copied().filter(touched).collect();
        for key @ (_, a, b) in touched {
            let all = self.kept.remove(&key).unwrap_or_default();
            let beside = if from <= a { (to, b) } else { (a, from) };
            if beside.1.saturating_sub(beside.0) >= ADDRESS {
                self.keep(object, beside, &all);
            }
        }
    }

    /// Nothing is known of the cells `ends` says it of, and what they pointed to may be anywhere.
    fn end(&mut self, ends: impl Fn(&(Object, i64), &Cell) -> bool) {
        let mut ended = Vec::new();
        self.cells.retain(|key, cell| {
            let ends = ends(key, cell);
            if ends {
                ended.push((*key, cell.clone()));
            }
            !ends
        });
        self.lose_sight(ended);
    }

    /// No cell tells any more of what is in `cells`, but it may be there still.
    fn lose_sight(&mut self, cells: Vec<((Object, i64), Cell)>) {
        let mut lost = BTreeSet::new();
        for ((object, at), cell) in cells {
            let held = cell.addresses();
            // What it keeps for its caller it does not use.
            if held.stale {
                continue;
            }
            lost.extend(held.objects());
            let mut all = Addresses::default();
            all.put(&held);
            self.keep(object, (at, at.saturating_add(cell.width)), &all);
        }
        self.goes_out(&lost);
    }

    /// Code not known wrote through any address it may have.
    fn written_anywhere(&mut self, but: &BTreeSet<Object>) {
        let out = self.out.clone();
        self.end(|(object, _), _| {
            !object.is_frame() || out.contains(object) || but.contains(object)
        });
    }

    /// A store of `width` bytes (`None`: of any number) through `to`, in the function `depth` calls
    /// down whose walk is at `state`; not `sure`: it may write none of them.
    fn write(
        &mut self,
        to: &Held,
        width: Option<u64>,
        sure: bool,
        (depth, state): (usize, &State),
    ) {
        let Some(places) = to.places.as_ref().filter(|p| !p.is_empty()) else {
            let out = &*self.out | &to.of;
            for object in out.into_iter().filter(|o| o.is_frame()) {
                self.wrote(object, i64::MIN, i64::MAX);
            }
            return self.written_anywhere(&to.of);
        };
        // Of two places it writes one.
        let sure = sure && width.is_some() && places.len() == 1;
        for (object, offset) in places {
            let out = self.out.clone();
            self.end(|(there, _), _| {
                let two_ways = *there != *object
                    && there.is_frame()
                    && object.is_frame()
                    && there.depth() == object.depth()
                    && there.depth() != depth;
                two_ways || *there != *object && may_be_one(*object, *there, &out)
            });
            // The frame of this function counted from its other pointer.
            if let (Object::Frame { aligned, .. }, true) = (*object, object.depth() == depth) {
                let from = offset.map_or((i64::MIN, i64::MAX), |o| state.bounds((aligned, o)));
                let most = width.map_or(i64::MAX, |w| from.1.saturating_add_unsigned(w));
                self.end(|(there, at), cell| {
                    let other = matches!(there, Object::Frame { depth: d, aligned: a }
                        if *d == depth && *a != aligned);
                    let (low, high) = state.bounds((!aligned, *at));
                    other && low < most && from.0 < high.saturating_add(cell.width)
                });
            }
            if object.is_frame() {
                let from = offset.unwrap_or(i64::MIN);
                let to = offset.zip(width);
                let to = to.map_or(i64::MAX, |(o, w)| o.saturating_add_unsigned(w));
                self.wrote(*object, from, to);
            }
            let Some(offset) = *offset else {
                self.end(|(there, _), _| there == object);
                continue;
            };
            let end = width.map_or(i64::MAX, |w| offset.saturating_add_unsigned(w));
            let covered: Vec<i64> = self
                .cells
                .iter()
                .filter(|((there, at), cell)| {
                    there == object && *at < end && offset < at.saturating_add(cell.width)
                })
                .map(|((_, at), _)| *at)
                .collect();
            let mut left = Vec::new();
            for at in covered {
                let Some(cell) = self.cells.remove(&(*object, at)) else {
                    continue;
                };
                let after = at.saturating_add(cell.width);
                // A pointer written over, if only in part, is none; but of two stored at once the other
                // is there still.
                if !sure || matches!(cell.holds, Holds::Pointer(_)) && (at < offset || end < after)
                {
                    left.push(((*object, at), cell.clone()));
                }
                if matches!(cell.holds, Holds::Pointer(_)) {
                    continue;
                }
                for (from, to) in [(at, offset), (end, after)] {
                    if from < to {
                        let beside = Cell {
                            width: to - from,
                            holds: cell.holds.clone(),
                        };
                        self.cells.insert((*object, from), beside);
                    }
                }
            }
            self.lose_sight(left);
            if sure {
                self.written_over(*object, (offset, end));
            }
        }
    }

    /// Which of the `width` bytes at `address` are an argument's on every way.
    fn parts(&self, address: &Held, width: u64) -> Vec<Part> {
        let mut all: Option<Vec<Part>> = None;
        for (object, offset) in address.places.iter().flatten() {
            let Some(offset) = *offset else {
                return Vec::new();
            };
            let here = self.parts_of(*object, offset, width);
            all = Some(all.map_or(here.clone(), |a| common(&a, &here)));
        }
        all.unwrap_or_default()
    }

    fn parts_of(&self, object: Object, offset: i64, width: u64) -> Vec<Part> {
        if let Object::Argument(argument) = object {
            return vec![Part {
                from: 0,
                width,
                argument,
                offset,
                by: BTreeSet::new(),
            }];
        }
        let end = offset.saturating_add_unsigned(width);
        let cells = self.cells.range((object, i64::MIN)..(object, end));
        let parts = cells.filter_map(|((_, at), cell)| {
            let Holds::Copy {
                argument,
                apart,
                at: by,
            } = &cell.holds
            else {
                return None;
            };
            let (from, to) = (offset.max(*at), end.min(at + cell.width));
            (from < to).then(|| Part {
                from: from.abs_diff(offset),
                width: from.abs_diff(to),
                argument: *argument,
                offset: from.wrapping_add(*apart),
                by: by.clone(),
            })
        });
        parts.collect()
    }

    /// Which bytes of an argument the `width` bytes at `address` are on every way, and what copied
    /// them.
    fn of_argument(&self, address: &Held, width: u64) -> Option<(u8, i64, BTreeSet<u64>)> {
        let parts = self.parts(address, width);
        let first = parts.first()?;
        let (argument, offset) = (first.argument, first.offset);
        let mut end = 0;
        let mut by = BTreeSet::new();
        for part in &parts {
            let follows = part.from == end && part.argument == argument;
            if !follows || part.offset != offset.wrapping_add_unsigned(part.from) {
                return None;
            }
            end += part.width;
            by.extend(&part.by);
        }
        (end == width).then_some((argument, offset, by))
    }

    /// Bytes of an argument were copied to `to`, by the instruction `at`.
    fn copy(&mut self, (object, to): (Object, i64), parts: Vec<Part>, at: u64) {
        // An argument's own bytes, whoever wrote them, are the argument's.
        if matches!(object, Object::Argument(_)) {
            return;
        }
        for part in parts {
            let mut by = part.by;
            by.insert(at);
            let place = to.wrapping_add_unsigned(part.from);
            let holds = Holds::Copy {
                argument: part.argument,
                apart: part.offset.wrapping_sub(place),
                at: by,
            };
            if let Ok(width) = i64::try_from(part.width) {
                let key = (object, part.argument, part.offset.wrapping_sub(place));
                let ended = self.ended.entry(key).or_insert(i64::MIN);
                *ended = (*ended).max(place.saturating_add(width));
                self.cells.insert((object, place), Cell { width, holds });
            }
        }
    }

    /// The pointer that the 8 bytes at `address` are, or what a value loaded there is made from.
    fn load(&self, address: &Held, width: Option<u64>) -> Held {
        let mut all: Option<Held> = None;
        let unknown = Held::loose;
        let Some(places) = address.places.as_ref().filter(|p| !p.is_empty()) else {
            return unknown();
        };
        for (object, offset) in places {
            if *object == Object::Guard {
                all = Some(all.map_or_else(Held::number, |a| a.either(&Held::number())));
                continue;
            }
            let whole = offset.and_then(|o| self.cells.get(&(*object, o)));
            let one = match whole {
                Some(Cell {
                    width: 8,
                    holds: Holds::Pointer(held),
                    ..
                }) if width == Some(8) => held.clone(),
                // The caller's own value.
                _ if width.is_some_and(|w| {
                    self.of_argument(&Held::at(*object, *offset), w).is_some()
                }) =>
                {
                    Held::the_callers()
                }
                _ => {
                    let width = width.and_then(|n| i64::try_from(n).ok());
                    let end = offset.zip(width).map(|(at, n)| at.saturating_add(n));
                    let bytes = (offset.unwrap_or(i64::MIN), end.unwrap_or(i64::MAX));
                    let there = self.pointers_between(*object, bytes.0, bytes.1);
                    Held {
                        of: there.iter().flat_map(Held::objects).collect(),
                        ..Held::loose()
                    }
                }
            };
            all = Some(all.map_or(one.clone(), |a| a.either(&one)));
        }
        all.unwrap_or_else(unknown)
    }

    /// The addresses that may be among the `count` bytes at `from`; `None`: any number of them.
    fn addresses_at(&self, from: &Held, count: Option<u64>) -> Addresses {
        let mut out = Addresses::default();
        let places = from.places.iter().flatten();
        if from.places.as_ref().is_none_or(BTreeSet::is_empty) {
            out.put(&Held::loose());
        }
        for (object, at) in places {
            let start = at.unwrap_or(i64::MIN);
            let whole = at.zip(count).is_some_and(|(at, n)| {
                let of = Held::at(*object, Some(at));
                self.of_argument(&of, n).is_some()
            });
            match object {
                Object::Constant | Object::Guard => continue,
                _ if whole => {
                    out.put(&Held::the_callers());
                    continue;
                }
                // What a frame holds is known, but for what code not read may have put there.
                Object::Frame { .. } if !self.out.contains(object) => {}
                _ => out.put(&Held::loose()),
            }
            let width = count.and_then(|n| i64::try_from(n).ok());
            let end = at
                .zip(width)
                .map_or(i64::MAX, |(at, n)| at.saturating_add(n));
            for held in self.pointers_between(*object, start, end) {
                out.put(&held);
            }
        }
        for object in &from.of {
            for held in self.pointers_in(*object, i64::MIN) {
                out.put(&held);
            }
        }
        out
    }

    /// Whether `object`, one that a call returned or that was passed, is in nothing known: on this way
    /// there is none, or none whose address is still held under its name.
    fn has_no(&self, object: Object) -> bool {
        matches!(object, Object::Result { .. } | Object::Input { .. })
            && !self.out.contains(&object)
            && !self.cells.keys().any(|(o, _)| *o == object)
            && !self
                .held
                .iter()
                .chain(&self.vectors)
                .any(|h| h.objects().contains(&object))
            && !self
                .cells
                .values()
                .filter_map(Cell::pointer)
                .any(|h| h.objects().contains(&object))
            && !self.kept.iter().any(|((o, ..), all)| {
                *o == object || all.least.contains_key(&object) || all.beside.contains(&object)
            })
    }

    /// The bytes of `cell`, at `at` of `object`, that nothing on this way can have written, where they
    /// are in the frame of the function `depth` calls down whose walk is at `state`: then that function
    /// does not read them here, by assumption. ⚠ Only a function's own frame, and below its return
    /// address.
    fn never_wrote(
        &self,
        (object, at): (Object, i64),
        cell: &Cell,
        depth: usize,
        state: &State,
    ) -> Vec<(i64, i64)> {
        let own = |o: &Object| matches!(o, Object::Frame { depth: d, .. } if *d == depth);
        let end = at.saturating_add(cell.width);
        let aligned = |o: Object| matches!(o, Object::Frame { aligned: true, .. });
        let (low, high) = (
            state.bounds((aligned(object), at)).0,
            state.bounds((aligned(object), end)).1,
        );
        if !own(&object) || high > 0 || self.out.iter().any(own) {
            return Vec::new();
        }
        let mut left = vec![(at, end)];
        for (there, from, to) in self.touched.iter().filter(|(o, _, _)| own(o)) {
            if *there == object {
                let cut = |(a, b): (i64, i64)| [(a, b.min(*from)), (a.max(*to), b)];
                left = left.into_iter().flat_map(cut).collect();
                left.retain(|(a, b)| a < b);
                continue;
            }
            // Counted from the function's other pointer.
            let of = |at: i64| match at {
                i64::MIN | i64::MAX => (at, at),
                at => state.bounds((aligned(*there), at)),
            };
            if of(*from).0 < high && low < of(*to).1 {
                return Vec::new();
            }
        }
        left
    }

    /// `self` and what another way brings, where the function `depth` calls down is at `state`, or
    /// returns where there is none: whether anything changed.
    fn join(&mut self, other: &Known, here: Option<(usize, &State)>) -> bool {
        let before = self.clone();
        for (a, b) in self.held.iter_mut().zip(&other.held) {
            *a = a.either(b);
        }
        for (a, b) in self.vectors.iter_mut().zip(&other.vectors) {
            *a = a.either(b);
        }
        self.loaded.retain(|r, a| {
            *a = other.loaded.get(r).map_or(Vec::new(), |b| common(a, b));
            !a.is_empty()
        });
        for (object, from, to) in other.written.iter() {
            add(&mut self.written, *object, *from, *to);
        }
        for (object, from, to) in other.touched.iter() {
            add(&mut self.touched, *object, *from, *to);
        }
        for ((object, from, to), all) in other.kept.iter() {
            self.keep(*object, (*from, *to), all);
        }
        for (key, end) in other.ended.iter() {
            let there = self.ended.entry(*key).or_insert(i64::MIN);
            *there = (*there).max(*end);
        }
        // What only one way has a cell of.
        let mut lost = Vec::new();
        // An address of an object that one way does not have is from the other: its bytes are too. And
        // so are bytes of its frame that a function never wrote on one way.
        let of = |a: &Known, b: &Known| {
            let copies = a.cells.iter().filter(|(_, c)| c.pointer().is_none());
            let mut only = Vec::new();
            for (key @ (object, at), cell) in copies {
                let pieces = if b.has_no(*object) {
                    vec![(*at, at + cell.width)]
                } else {
                    here.map_or(Vec::new(), |(d, s)| b.never_wrote(*key, cell, d, s))
                };
                only.extend(pieces.into_iter().map(|(from, to)| {
                    let holds = cell.holds.clone();
                    let width = to - from;
                    ((*object, from), Cell { width, holds })
                }));
            }
            only
        };
        let mut only = of(&before, other);
        only.extend(of(other, &before));
        let mut cells: BTreeMap<(Object, i64), Cell> = BTreeMap::new();
        for (key @ (object, at), cell) in self.cells.iter() {
            match &cell.holds {
                Holds::Pointer(held) => match other.cells.get(key).map(|c| &c.holds) {
                    Some(Holds::Pointer(there)) => {
                        let holds = Holds::Pointer(held.either(there));
                        let width = cell.width.max(other.cells[key].width);
                        cells.insert(*key, Cell { width, holds });
                    }
                    _ => lost.push((*key, cell.clone())),
                },
                Holds::Copy {
                    argument,
                    apart,
                    at: by,
                } => {
                    if other.cells.get(key).is_none_or(|c| c.pointer().is_some()) {
                        lost.push((*key, cell.clone()));
                    }
                    let end = at + cell.width;
                    let there = other.cells.range((*object, i64::MIN)..(*object, end));
                    for ((_, from), there) in there {
                        let Holds::Copy {
                            argument: a,
                            apart: p,
                            at: too,
                        } = &there.holds
                        else {
                            continue;
                        };
                        let (low, high) = (*at.max(from), end.min(from + there.width));
                        if (a, p) == (argument, apart) && low < high {
                            let holds = Holds::Copy {
                                argument: *argument,
                                apart: *apart,
                                at: by | too,
                            };
                            let piece = Cell {
                                width: high - low,
                                holds,
                            };
                            cells.insert((*object, low), piece);
                        }
                    }
                }
            }
        }
        for (key, cell) in other.cells.iter() {
            let pointer = |c: &Cell| c.pointer().is_some();
            if self.cells.get(key).map(pointer) != Some(pointer(cell)) {
                lost.push((*key, cell.clone()));
            }
        }
        cells.extend(only);
        self.cells = Shared(Rc::new(cells));
        self.lose_sight(lost);
        self.goes_out(&other.out);
        *self != before
    }

    /// A call at `at` of code not read, `given` what is passed to it. Where `anywhere`, it is code of
    /// the image whose ways are not known: it may have written through any address.
    fn unread(
        &mut self,
        given: &[Held],
        given_out: &GivenOut,
        (depth, at): (usize, u64),
        anywhere: bool,
    ) {
        // The least address it is given of each object: by itself, or in an object it is given, at or
        // behind the address it has of that. What an address is only made from is given whole.
        let mut least: BTreeMap<Object, i64> = BTreeMap::new();
        let mut all_given = Addresses::default();
        // Objects it may be given beside those it is given by name. What they hold is out itself, or is
        // the very object the address is named for.
        let mut whole: BTreeSet<Object> = BTreeSet::new();
        // How far each object was asked.
        let mut asked: BTreeMap<Object, i64> = BTreeMap::new();
        let mut pending: Vec<Held> = given.to_vec();
        while let Some(held) = pending.pop() {
            // What it only keeps on the stack for its caller is nobody's.
            if held.stale {
                continue;
            }
            all_given.put(&held);
            // What it is named for is the object it points to, wherever that came from.
            let places = held.places.iter().flatten();
            let places = places.map(|(o, at)| (*o, at.unwrap_or(i64::MIN)));
            let mut places: Vec<(Object, i64)> = places.collect();
            let named: BTreeSet<Object> = places.iter().map(|(o, _)| *o).collect();
            if held.loose == Loose::Caller {
                let others = given_out.iter().filter(|(o, _)| !named.contains(o));
                let others: BTreeSet<Place> = others.copied().collect();
                // What the library or another export put in a variable is not known.
                if others.iter().any(|(o, _)| *o == Object::Image) {
                    pending.push(Held::loose());
                }
                pending.push(Held {
                    places: Some(others),
                    ..Held::default()
                });
            }
            if held.loose == Loose::Any {
                let there = self.cells.keys().map(|(o, _)| *o).filter(|o| !o.is_frame());
                let any = self.out.iter().copied().chain(there).chain([Object::Image]);
                whole.extend(any.filter(|o| !named.contains(o)));
            }
            if held.loose == Loose::Any && !named.is_empty() {
                whole.extend(&held.of);
            } else {
                places.extend(held.given_of().into_iter().map(|o| (o, i64::MIN)));
            }
            for (object, at) in places {
                let there = least.entry(object).or_insert(at);
                *there = (*there).min(at);
                if asked.get(&object).is_none_or(|l| at < *l) {
                    asked.insert(object, at);
                    pending.extend(self.pointers_in(object, at));
                }
            }
        }
        // By name only is it given what the export was passed, as assumed of a pointer of its caller's.
        let theirs = |o: &Object| matches!(o, Object::Argument(_)) && !least.contains_key(o);
        let others: BTreeSet<Object> = whole.iter().copied().filter(theirs).collect();
        least.extend(whole.into_iter().map(|o| (o, i64::MIN)));
        // A copy ends where it did when it was made, whatever wrote its last bytes since.
        let ends = self.ended.clone();
        let out = self.out.clone();
        self.end(|(object, from), cell| {
            let last = match &cell.holds {
                Holds::Copy {
                    argument, apart, ..
                } => {
                    let end = ends.get(&(*object, *argument, *apart));
                    end.map_or(i64::MAX, |end| *end)
                }
                Holds::Pointer(_) => from + cell.width,
            };
            least.get(object).is_some_and(|least| last > *least)
                || object.is_frame() && out.contains(object)
                || anywhere && !object.is_frame()
        });
        // It may put what it is given into any object it is given, and code of the image whatever it
        // finds.
        let mut into = least.clone();
        into.retain(|o, _| !others.contains(o));
        if anywhere {
            let frames = self.out.iter().filter(|o| o.is_frame());
            into.extend(frames.map(|o| (*o, i64::MIN)));
            all_given.put(&Held::loose());
        }
        for (object, at) in into {
            let mut all = all_given.clone();
            // Of the object itself nothing more is given by its own address in it, but of the image,
            // which holds many.
            if object != Object::Image {
                all.least.entry(object).and_modify(|at| *at = i64::MAX);
            }
            self.keep(object, (at, i64::MAX), &all);
        }
        let all: BTreeSet<Object> = least.into_keys().collect();
        self.goes_out(&all);
        self.returned(all, depth, at);
        self.called(given);
    }

    /// The registers behind the call at `at` of code not read, which may have left in them what it was
    /// given, `left`, or found elsewhere.
    fn returned(&mut self, mut left: BTreeSet<Object>, depth: usize, at: u64) {
        // The object it returned by another call here is another.
        let result = Object::Result { depth, at };
        self.forget(|o| o == result);
        left.remove(&result);
        for r in VOLATILE {
            self.loaded.remove(&r);
            self.held[r] = Held {
                stale: r != RAX,
                ..Held::loose()
            };
        }
        self.held[RAX].places = Some(BTreeSet::from([(result, Some(0))]));
        self.held[RAX].of = left;
        self.loaded.retain(|r, _| *r < 16);
        self.vectors = std::array::from_fn(|_| Held::loose());
    }

    /// Bytes of a frame that may be written here, `from..to`.
    fn wrote(&mut self, object: Object, from: i64, to: i64) {
        add(&mut self.written, object, from, to);
        add(&mut self.touched, object, from, to);
    }

    /// A call was given `given`: of the frames what it may have written.
    fn called(&mut self, given: &[Held]) {
        self.written.clear();
        for (object, offset) in given.iter().flat_map(|h| h.places.iter().flatten()) {
            if object.is_frame() {
                self.wrote(*object, offset.unwrap_or(i64::MIN), i64::MAX);
            }
        }
        for object in given.iter().flat_map(|h| &h.of).filter(|o| o.is_frame()) {
            self.wrote(*object, i64::MIN, i64::MAX);
        }
    }

    /// The frame's bytes below the stack pointer, `top`, are the callee's.
    fn below(&mut self, top: Option<SlotKey>, depth: usize, state: &State) {
        let above = |aligned: bool, at: i64| {
            top.is_some_and(|top| {
                if aligned == top.0 {
                    at >= top.1
                } else {
                    state.bounds((aligned, at)).0 >= state.bounds(top).1
                }
            })
        };
        self.cells.retain(|(object, at), _| match object {
            Object::Frame { depth: d, aligned } if *d == depth => above(*aligned, *at),
            _ => true,
        });
        self.kept.retain(|(object, _, to), _| match object {
            Object::Frame { depth: d, aligned } if *d == depth => above(*aligned, *to - 1),
            _ => true,
        });
    }

    /// The pointers a call may be passed on the stack: they are in the bytes from the stack pointer,
    /// `top`, on, all written since the last call.
    /// Behind a register not set there is no argument but a structure passed whole: of its words
    /// those count that are known to be pointers.
    fn passed_on_the_stack(&self, top: Option<SlotKey>, depth: usize, taken: usize) -> Vec<Held> {
        let full = self.passed(taken).len() == PASSED;
        let counts = |held: &Held| full || held.places.iter().flatten().next().is_some();
        let Some((aligned, top)) = top else {
            // Where they are is not known.
            let frames = |o: &Object| o.is_frame() && o.depth() == depth;
            let cells = self.cells.iter().filter(|((o, _), _)| frames(o));
            return cells
                .filter_map(|(_, c)| c.pointer().filter(counts))
                .collect();
        };
        let frame = Object::Frame { depth, aligned };
        let end = self.arguments_end((aligned, top), depth);
        let there = |object: &Object, at: i64, c: &Cell| {
            *object == frame && at < end && at.saturating_add(c.width) > top
        };
        let cells = self.cells.iter().filter(|((o, at), c)| there(o, *at, c));
        let mut passed: Vec<Held> = cells
            .filter_map(|(_, c)| c.pointer().filter(counts))
            .collect();
        let kept = self.kept.iter();
        let kept =
            kept.filter(|((o, from, to), _)| top < end && *o == frame && *from < end && *to > top);
        passed.extend(kept.flat_map(|(_, all)| all.held()));
        if end == i64::MAX && full {
            // Written by code or at a place not known.
            passed.push(Held::loose());
        }
        passed
    }

    /// A copy among the arguments on the stack of code not read is an argument, and the callee's.
    /// Behind a register not set only a structure passed whole is there, which begins where they do.
    /// What it is given with it: the pointers the export's caller put in such a copy.
    #[must_use]
    fn give_the_stack(&mut self, top: Option<SlotKey>, depth: usize, taken: usize) -> Option<Held> {
        let before = self.cells.len();
        self.take_the_stack(top, depth, taken);
        (self.cells.len() < before).then(Held::the_callers)
    }

    fn take_the_stack(&mut self, top: Option<SlotKey>, depth: usize, taken: usize) {
        let own = |object: &Object| object.is_frame() && object.depth() == depth;
        let Some((aligned, from)) = top else {
            let copy = |c: &Cell| c.pointer().is_none();
            self.cells.retain(|(o, _), c| !(own(o) && copy(c)));
            return;
        };
        let frame = Object::Frame { depth, aligned };
        let mut end = from;
        if self.passed(taken).len() == PASSED {
            end = self.arguments_end((aligned, from), depth);
        } else {
            while let Some(cell) = self.cells.get(&(frame, end)) {
                if cell.pointer().is_some() {
                    break;
                }
                end += cell.width;
            }
        }
        self.cells.retain(|(object, at), c| {
            let there = *object == frame && *at < end && at.saturating_add(c.width) > from;
            c.pointer().is_some() || !there
        });
    }

    /// What a call that takes at most `taken` registers is passed in them. One that an earlier call
    /// left as it is, on any way, is no argument, by what the measured ceilings are made of.
    fn passed(&self, taken: usize) -> Vec<Held> {
        let registers = INPUTS[..PASSED].iter().take(taken);
        let held = registers.map(|r| self.held[*r].clone());
        held.filter(|h| !h.stale).collect()
    }

    /// The objects `gone` are no more.
    fn forget(&mut self, gone: impl Fn(Object) -> bool) {
        self.cells.retain(|(object, _), _| !gone(*object));
        for cell in self.cells.values_mut() {
            if let Holds::Pointer(held) = &mut cell.holds {
                held.without(&gone);
            }
        }
        for held in self.held.iter_mut().chain(&mut self.vectors) {
            held.without(&gone);
        }
        self.kept.retain(|(object, ..), all| {
            all.without(&gone);
            !gone(*object) && !all.is_empty()
        });
        self.ended.retain(|(o, _, _), _| !gone(*o));
        self.out.retain(|o| !gone(*o));
        self.written.retain(|(o, _, _)| !gone(*o));
        self.touched.retain(|(o, _, _)| !gone(*o));
    }
}

/// How one function is read: from which call, with what.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Entry {
    start: u64,
    depth: usize,
    constants: Constants,
    known: Known,
    /// The place its caller has at the stack pointer of its entry.
    above: Option<(Object, i64)>,
}

/// What came of it: the reads, and what is known where it returns; `None` where a way of it is not
/// known.
#[derive(Debug, Clone)]
struct Outcome {
    reads: OwnReads,
    exit: Option<Known>,
}

/// The readings of one export.
#[derive(Default)]
struct Readings {
    made: BTreeMap<Entry, Rc<Outcome>>,
    /// The readings asked for reached their limit: nothing found holds.
    full: bool,
    /// What the library is known to hand out before the first reading.
    given_out: GivenOut,
    /// What these readings saw it hand out.
    seen_out: GivenOut,
}

impl Readings {
    /// The export's caller can read `held`.
    fn hands_out(&mut self, held: &Held) {
        let places = held.places.iter().flatten().copied();
        let of = held.of.iter().filter(|_| held.places.is_none());
        let of = of.filter(|o| !held.unshown.contains(o));
        let of = of.map(|o| (*o, None));
        let holds = |(o, _): &Place| !o.is_frame() && !matches!(o, Object::Argument(_));
        self.seen_out.extend(places.chain(of).filter(holds));
    }
}

/// Whether what is at `address` is the export's caller's to read.
fn is_the_callers(address: &Held) -> bool {
    let mut places = address.places.iter().flatten();
    places.any(|(o, _)| matches!(o, Object::Argument(_)))
        || address.places.is_none() && address.loose == Loose::Caller
}

type Body = BTreeMap<u64, Instruction>;

impl Reader<'_> {
    /// What the export at `start` reads of its own copies of its arguments, `given_out` being what of
    /// the image's data the exports are seen to hand out ([`Reader::given_out`]).
    pub fn own_reads(&mut self, start: u64, given_out: &GivenOut) -> OwnReads {
        let summary = self.read(start);
        let mut copies = summary.copies.keys().cloned().collect::<Vec<_>>();
        copies.retain(|c| c.direction == Direction::Read && c.steps.is_exact());
        if copies.is_empty() {
            return OwnReads::new();
        }
        // A value kept in the frame alone is no copy of a structure.
        let of_a_copy = |read: &OwnRead| {
            let end = read.offset.saturating_add_unsigned(read.width);
            copies.iter().any(|c| {
                let whole = c.offset..=c.offset.saturating_add_unsigned(c.bytes);
                c.argument == read.argument && whole.contains(&read.offset) && whole.contains(&end)
            })
        };
        let mut given_out = given_out.clone();
        loop {
            let (outcome, readings) = self.readings(start, given_out.clone());
            if readings.full || outcome.exit.is_none() {
                return OwnReads::new();
            }
            // What it hands out at the end it may be passed at the next call.
            if readings.seen_out.is_subset(&given_out) {
                let mut reads = outcome.reads.clone();
                reads.retain(|read, _| of_a_copy(read));
                return reads;
            }
            given_out.extend(readings.seen_out);
        }
    }

    /// The places in the image's data whose address one of `exports` returns, or stores where its
    /// caller reads it. ⚠ Only what a way that is followed shows; of an object that a pointer alone
    /// names, nothing tells which other export hands it out. Nor is an address seen that comes out of
    /// the image's constant data or is given to a function of the caller's, or an exported variable.
    /// Every export is read, also where the whole image is handed out already: the file names the
    /// ceilings that all of these readings were held to.
    pub fn given_out(&mut self, exports: impl IntoIterator<Item = u64>) -> GivenOut {
        let mut out = GivenOut::new();
        for start in exports {
            out.extend(self.readings(start, GivenOut::new()).1.seen_out);
        }
        out.retain(|(o, _)| *o == Object::Image);
        out
    }

    fn readings(&mut self, start: u64, given_out: GivenOut) -> (Rc<Outcome>, Readings) {
        self.find_rings(start);
        let mut held: [Held; 16] = Default::default();
        for (n, r) in (0u8..).zip(INPUTS) {
            let object = if n < ARGUMENTS {
                Object::Argument(n)
            } else {
                Object::Input { depth: 0, input: n }
            };
            held[r] = Held {
                loose: Loose::Caller,
                ..Held::at(object, Some(0))
            };
        }
        let entry = Entry {
            start,
            depth: 0,
            constants: [None; ARGUMENTS as usize],
            known: Known {
                held,
                vectors: Default::default(),
                loaded: Shared::default(),
                cells: Shared::default(),
                out: Shared::default(),
                kept: Shared::default(),
                ended: Shared::default(),
                written: Shared::default(),
                touched: Shared::default(),
            },
            above: None,
        };
        let mut readings = Readings {
            given_out,
            ..Readings::default()
        };
        let outcome = self.outcome(entry, &mut readings);
        if let Some(exit) = &outcome.exit {
            readings.hands_out(&exit.held[RAX]);
            // The second word of a structure of two that it returns, where it is set on every way.
            if !exit.held[RDX].stale {
                readings.hands_out(&exit.held[RDX]);
            }
        }
        (outcome, readings)
    }

    fn outcome(&mut self, entry: Entry, readings: &mut Readings) -> Rc<Outcome> {
        if let Some(made) = readings.made.get(&entry) {
            return Rc::clone(made);
        }
        let none = Outcome {
            reads: OwnReads::new(),
            exit: None,
        };
        if readings.made.len() >= MOST || entry.depth > DEEPEST {
            readings.full = true;
            return Rc::new(none);
        }
        // Counted before it is read, so that what it calls counts too.
        readings.made.insert(entry.clone(), Rc::new(none.clone()));
        let made = Rc::new(self.own(&entry, readings).unwrap_or(none));
        readings.made.insert(entry, Rc::clone(&made));
        made
    }

    /// The reading of one function; `None` where a way of it is not known.
    fn own(&mut self, entry: &Entry, readings: &mut Readings) -> Option<Outcome> {
        let body = self.body(entry.start);
        let (states, taken) = self.states(entry.start, &entry.constants);
        if !states
            .iter()
            .all(|(at, s)| self.is_followed(entry.start, &body[at], s, &body))
        {
            return None;
        }
        let moved = whole_moves(&moves(&body));
        let mut before = BTreeMap::from([(entry.start, entry.known.clone())]);
        // What came of the function each instruction calls, when it was last read: with what is known
        // there at the end.
        let mut inside = BTreeMap::new();
        let mut pending = BTreeSet::from([entry.start]);
        let mut exit: Option<Known> = None;
        let mut info = InstructionInfoFactory::new();
        let mut left = TURNS.saturating_mul(states.len());
        while let Some(at) = pending.pop_first() {
            if readings.full || left == 0 {
                return None;
            }
            left -= 1;
            let (i, state) = (&body[&at], states.get(&at)?);
            let known = before[&at].clone();
            let step = self.own_step(entry, i, state, &taken, known.clone(), &mut info, readings);
            let (mut after, called) = step;
            inside.insert(at, called);
            let leaves = !is_call(i) && self.leaves(i, &body);
            let ends = i.flow_control() == FlowControl::Return || leaves;
            if ends {
                match &mut exit {
                    Some(e) => {
                        e.join(&after, None);
                    }
                    None => exit = Some(after.clone()),
                }
            }
            if leaves {
                // Where a jump on a condition is not taken nothing was done.
                after = known;
            }
            for to in successors(i, state) {
                // Past the end: a call that does not return, or the jump out just read.
                if !body.contains_key(&to) {
                    continue;
                }
                let changed = match before.get_mut(&to) {
                    Some(b) => b.join(&after, Some((entry.depth, states.get(&to)?))),
                    None => {
                        before.insert(to, after.clone());
                        true
                    }
                };
                if changed {
                    pending.insert(to);
                }
            }
        }
        let mut reads = OwnReads::new();
        for (at, known) in &before {
            let (i, state) = (&body[at], &states[at]);
            // A register taken back from the stack is no field.
            let restored = i.mnemonic() == Mnemonic::Pop;
            if !moved.contains(at) && !i.is_string_instruction() && !restored {
                for m in info.info(i).used_memory() {
                    let width = m.memory_size().size() as u64;
                    let field = (1..=FIELD).contains(&width);
                    // One it writes back is a change of the copy, whatever part of a field it is.
                    let only_read = matches!(m.access(), OpAccess::Read | OpAccess::CondRead);
                    if !only_read || !field || i.mnemonic() == Mnemonic::Lea {
                        continue;
                    }
                    let address = self.address_of(entry, i, m, state, known);
                    let Some((argument, offset, copied)) = known.of_argument(&address, width)
                    else {
                        continue;
                    };
                    if copied.is_empty() {
                        continue;
                    }
                    let read = OwnRead {
                        argument,
                        offset,
                        width,
                        at: *at,
                        function: entry.start,
                    };
                    found(&mut reads, read, Vec::new(), &copied);
                }
            }
            let called = inside.get(at).into_iter().flatten();
            for (read, (chain, copied)) in called.flat_map(|o: &Rc<Outcome>| &o.reads) {
                let way = std::iter::once(*at).chain(chain.iter().copied()).collect();
                found(&mut reads, read.clone(), way, copied);
            }
        }
        // One that never returns shows nothing: what makes it so may be a way that was not seen.
        Some(Outcome {
            reads,
            exit: Some(exit?),
        })
    }

    /// Whether everything `i` does, and every place it leads to, is something this has a rule for.
    fn is_followed(&self, start: u64, i: &Instruction, state: &State, body: &Body) -> bool {
        use Mnemonic as M;
        // The direction of a string instruction, or a second way out of a transaction.
        let known = !matches!(
            i.mnemonic(),
            M::Std
                | M::Popf
                | M::Popfd
                | M::Popfq
                | M::Xbegin
                | M::Xend
                | M::Xabort
                | M::Xrstor
                | M::Xrstor64
                | M::Enter
        );
        // Registers this does not follow, which may carry an address all the same.
        let followed = (0..i.op_count()).all(|n| {
            let r = i.op_register(n);
            i.op_kind(n) != OpKind::Register
                || !(r.is_mm() || r.is_k() || r.is_st())
                || matches!(i.mnemonic(), M::Emms | M::Femms)
        }) && !matches!(
            i.mnemonic(),
            M::Fild | M::Fistp | M::Fisttp | M::Fbld | M::Fbstp
        );
        let closed =
            state.registers[RSP] == Value::exact(Base::Frame, 0) && !state.returns_elsewhere;
        known
            && followed
            && match i.flow_control() {
                FlowControl::Return => closed && i.op_count() == 0,
                FlowControl::Next | FlowControl::Exception => {
                    i.flow_control() == FlowControl::Exception || body.contains_key(&i.next_ip())
                }
                FlowControl::Call | FlowControl::IndirectCall => {
                    body.contains_key(&i.next_ip())
                        || self.code.ends.get(&start) == Some(&i.next_ip())
                }
                // A table, for all that is known, unless the word it jumps through is an import's.
                FlowControl::IndirectBranch => {
                    closed && matches!(self.target(i), Some(Target::Import(..)))
                }
                FlowControl::UnconditionalBranch | FlowControl::ConditionalBranch => {
                    let to = i.near_branch_target();
                    let next = i.flow_control() == FlowControl::UnconditionalBranch
                        || body.contains_key(&i.next_ip());
                    let there = body.contains_key(&to)
                        || closed && !matches!(self.target(i), Some(Target::Outside));
                    next && there
                }
                FlowControl::Interrupt => i.mnemonic() != M::Int || body.contains_key(&i.next_ip()),
                FlowControl::XbeginXabortXend => false,
            }
    }

    /// Whether `i` may jump out of the function.
    fn leaves(&self, i: &Instruction, body: &Body) -> bool {
        i.flow_control() == FlowControl::IndirectBranch
            || (i.is_jmp_short_or_near() || i.is_jcc_short_or_near())
                && !body.contains_key(&i.near_branch_target())
    }

    /// What is known after `i`, and what came of the function it calls.
    #[allow(clippy::too_many_arguments)]
    fn own_step(
        &mut self,
        entry: &Entry,
        i: &Instruction,
        state: &State,
        taken: &Taken,
        mut known: Known,
        info: &mut InstructionInfoFactory,
        readings: &mut Readings,
    ) -> (Known, Option<Rc<Outcome>>) {
        let depth = entry.depth;
        let body = self.body(entry.start);
        let call = is_call(i);
        if call || self.leaves(i, &body) {
            return self.own_call(entry, i, state, known, readings);
        }
        if is_system_call(i) {
            let mut given: Vec<Held> = INPUTS[..PASSED]
                .iter()
                .map(|r| known.held[*r].clone())
                .collect();
            given.push(known.held[10].clone());
            known.unread(&given, &readings.given_out, (depth, i.ip()), false);
            // The kernel keeps the rest, and returns no object.
            known.held[RAX].places = None;
            return (known, None);
        }
        let mut after = state.clone();
        self.step(info, entry.start, i, &mut after, taken, &mut taken.clone());
        let facts = info.info(i);
        let old = known.clone();
        // What the values it reads are made from, and whether all of those were only found.
        let mut of = BTreeSet::new();
        let mut loose = Loose::Nothing;
        for n in numbers(values_read(i, facts)) {
            let objects = old.held[n].objects();
            loose = loose.max(old.held[n].loose);
            of.extend(objects);
        }
        for v in vectors_read(i, facts) {
            of.extend(old.vectors[v].objects());
            loose = loose.max(old.vectors[v].loose);
        }
        let mut stores = false;
        // A copy by a string instruction of a constant count.
        let string = matches!(
            i.mnemonic(),
            Mnemonic::Movsb | Mnemonic::Movsw | Mnemonic::Movsd | Mnemonic::Movsq
        ) && i.is_string_instruction();
        let mut source = None;
        for m in facts.used_memory() {
            if i.mnemonic() == Mnemonic::Lea || !reads(m.access()) {
                continue;
            }
            let address = self.address_of(entry, i, m, state, &old);
            let width = match repeat(i, state, element(i, m)) {
                Repeat::Once(n) | Repeat::Times(n) => Some(n),
                Repeat::Unknown => None,
            };
            // The image's constant data is nobody's address but one of the image.
            let constant = address.single().zip(width).is_some_and(|((o, at), n)| {
                let n = usize::try_from(n).unwrap_or(usize::MAX);
                o == Object::Constant && self.code.constant(at as u64, n).is_some()
            });
            if constant {
                continue;
            }
            let loaded = old.load(&address, width);
            let objects = loaded.objects();
            loose = loose.max(loaded.loose);
            of.extend(objects);
            if let (true, Some(w)) = (string && width.is_some(), width) {
                source = Some((old.parts(&address, w), w, address));
            }
        }
        for m in facts.used_memory() {
            if i.mnemonic() == Mnemonic::Lea || !writes(m.access()) {
                continue;
            }
            stores = true;
            let to = self.address_of(entry, i, m, state, &old);
            let (width, sure) = match repeat(i, state, element(i, m)) {
                Repeat::Times(0) => continue,
                Repeat::Once(n) => (Some(n), surely(m.access())),
                // As often as its count says, which is not 0.
                Repeat::Times(n) => (Some(n), true),
                Repeat::Unknown => (None, false),
            };
            known.write(&to, width, sure, (depth, state));
            if is_the_callers(&to) {
                match stored_register(i).filter(|(r, w)| *r < 16 && *w == 8) {
                    Some((r, _)) => readings.hands_out(&old.held[r]),
                    None => readings.hands_out(&Held::made(of.clone())),
                }
            }
            // What a frame's cell does not tell of is kept with the place it may be at.
            let stored = match stored_register(i).filter(|(r, w)| *r < 16 && *w == 8) {
                Some((r, _)) if i.mnemonic() == Mnemonic::Push && old.held[r].stale => {
                    Held::default()
                }
                Some((r, _)) => old.held[r].used(),
                None => Held {
                    loose,
                    ..Held::made(of.clone())
                },
            };
            let address = width.is_none_or(|w| w >= ADDRESS as u64);
            let told = to.single().is_some_and(|(o, _)| o.is_frame()) && width.is_some() && sure;
            if address && !told {
                known.store(&to, width, &stored);
            }
            let (Some(to), Some(width), true) = (to.single(), width, sure) else {
                continue;
            };
            let Ok(size) = i64::try_from(width) else {
                continue;
            };
            let mut parts = Vec::new();
            if let Some((copied, w, from)) = &source {
                // One onto itself repeats what it wrote.
                let itself = from.places.iter().flatten().any(|(o, _)| *o == to.0);
                if string && *w == width && !itself {
                    parts.clone_from(copied);
                }
            } else if let Some((r, w)) = stored_register(i).filter(|(_, w)| *w == width) {
                parts = old.loaded.get(&r).cloned().unwrap_or_default();
                parts.retain_mut(|p| {
                    p.width = p.width.min(w.saturating_sub(p.from));
                    p.width > 0
                });
            }
            if !parts.is_empty() {
                known.copy(to, parts, i.ip());
                continue;
            }
            let holds = stored_register(i)
                .filter(|(r, w)| *r < 16 && *w == 8 && width == 8 && to.0.is_frame())
                .map(|(r, _)| {
                    // One it only keeps for its caller is still nobody's.
                    let stale = i.mnemonic() == Mnemonic::Push && old.held[r].stale;
                    Holds::Pointer(Held {
                        stale,
                        ..old.held[r].clone()
                    })
                });
            let kept = matches!(holds, Some(Holds::Pointer(_))) && !known.out.contains(&to.0);
            let holds = holds.or_else(|| {
                // A piece of an address is none.
                let made =
                    to.0.is_frame() && (loose != Loose::Nothing || !of.is_empty()) && width >= 8;
                made.then(|| {
                    Holds::Pointer(Held {
                        loose,
                        ..Held::made(of.clone())
                    })
                })
            });
            if let Some(holds) = holds {
                if kept {
                    of.clear();
                }
                let cell = Cell { width: size, holds };
                known.cells.insert(to, cell);
            }
        }
        let mut elsewhere = false;
        let written: Vec<Register> = facts
            .used_registers()
            .iter()
            .filter(|r| writes(r.access()))
            .map(|r| r.register())
            .collect();
        let made = Held {
            loose,
            ..Held::made(of.clone())
        };
        for register in written {
            if let Some(v) = vector(register) {
                known.loaded.remove(&(16 + v));
                elsewhere = true;
                // Moved in as a whole, or a constant: what it held is gone.
                known.vectors[v] = if after.vectors[v].is_some() {
                    Held::default()
                } else if lengths::is_load(i) {
                    made.clone()
                } else {
                    made.either(&old.vectors[v])
                };
            } else if register.is_gpr() {
                let n = register.full_register().number();
                known.loaded.remove(&n);
                known.held[n] =
                    self.leaves_in(entry, i, n, state, &old, facts.used_memory(), &made);
            }
        }
        // Half of an address is none; the two are one again where the high one is moved up.
        let narrow = i.op_count() > 0 && i.op0_kind() == OpKind::Register && !call && {
            let r = i.op0_register();
            r.is_gpr()
                && r.size() <= 4
                && facts.used_registers().iter().any(|u| {
                    writes(u.access()) && u.register().full_register() == r.full_register()
                })
                && facts.used_registers().iter().all(|u| {
                    !writes(u.access())
                        || !u.register().is_gpr64()
                        || u.register() == r.full_register()
                })
        };
        if narrow {
            let n = i.op0_register().full_register().number();
            if i.op0_register().is_gpr32() || old.held[n].loose == Loose::Nothing {
                known.held[n].loose = Loose::Nothing;
            }
            if i.op0_register().is_gpr32() {
                known.held[n].unshown = known.held[n].of.clone();
            }
        }
        let half = i.op_count() > 1
            && i.op0_kind() == OpKind::Register
            && i.op0_register().is_gpr64()
            && state.operand(i, i.op_count() - 1).as_number() == Some(32);
        match i.mnemonic() {
            Mnemonic::Shl | Mnemonic::Shld if half => {
                known.held[i.op0_register().number()].loose = Loose::Any;
            }
            Mnemonic::Shr | Mnemonic::Sar if half => {
                known.held[i.op0_register().number()].loose = Loose::Nothing;
            }
            _ => {}
        }
        if let Some((r, width)) = loaded_register(i) {
            let address = facts.used_memory().iter().find(|m| reads(m.access()));
            let address = address.map(|m| self.address_of(entry, i, m, state, &old));
            let mut parts = address.map(|a| old.parts(&a, width)).unwrap_or_default();
            for part in &mut parts {
                part.by.insert(i.ip());
            }
            if !parts.is_empty() {
                known.loaded.insert(r, parts);
            }
        }
        // What the walk knows of a register is never less.
        for n in 0..16 {
            if let Some(held) = self.held_as(entry, after.registers[n]) {
                known.held[n] = held;
            }
        }
        // An address in memory or in a register this does not follow, or made into another value.
        let made = known.held.iter().zip(&old.held);
        let lost: BTreeSet<Object> = made
            .filter(|(a, b)| a != b && a.places.is_none())
            .flat_map(|(a, _)| a.of.clone())
            .collect();
        known.goes_out(&lost);
        if stores || elsewhere {
            known.goes_out(&of);
        }
        if i.mnemonic() == Mnemonic::And && i.op0_register() == Register::RSP {
            let aligned = Object::Frame {
                depth,
                aligned: true,
            };
            known.end(|(o, _), _| *o == aligned);
            known.forget(|o| o == aligned);
        }
        (known, None)
    }

    /// What is known after the call `i`, or the jump by which the function ends.
    fn own_call(
        &mut self,
        entry: &Entry,
        i: &Instruction,
        state: &State,
        mut known: Known,
        readings: &mut Readings,
    ) -> (Known, Option<Rc<Outcome>>) {
        let (depth, at, call) = (entry.depth, i.ip(), is_call(i));
        let top = slot_key(state.registers[RSP]);
        known.below(top, depth, state);
        let target = self.target(i);
        let taken = match &target {
            Some(Target::Import(nid, library)) => self.taken(nid, library.as_deref()),
            _ => PASSED,
        };
        let of = |known: &Known, n: usize| known.held[INPUTS[n]].clone();
        if let Some(Target::Import(nid, _)) = &target {
            let fills = atlas_shared::nid(MEMSET) == *nid;
            if fills || COPIES.iter().any(|n| atlas_shared::nid(n) == *nid) {
                // One byte's number over and over is no argument's byte and no address.
                let from = if fills { Held::number() } else { of(&known, 1) };
                let to = of(&known, 0);
                let count = state.registers[RDX].as_number();
                let count = count.and_then(|n| u64::try_from(n).ok());
                let source = count.map(|n| known.parts(&from, n)).unwrap_or_default();
                let addresses = if fills {
                    Addresses::default()
                } else {
                    known.addresses_at(&from, count)
                };
                // The pointers among the bytes are now in both.
                let from = from.objects();
                let from = from.iter().flat_map(|o| known.pointed_from(*o));
                let pointers: BTreeSet<Object> = from.collect();
                known.write(&to, count, true, (depth, state));
                if is_the_callers(&to) {
                    readings.hands_out(&Held::made(pointers.clone()));
                }
                known.goes_out(&pointers);
                known.returned(BTreeSet::new(), depth, at);
                known.called(&[]);
                match to.single() {
                    Some((object, start)) => {
                        let width = count.and_then(|n| i64::try_from(n).ok());
                        let end = width.map_or(i64::MAX, |w| start.saturating_add(w));
                        known.copy((object, start), source, at);
                        if object.is_frame() {
                            known.wrote(object, start, end);
                        } else {
                            known.called(std::slice::from_ref(&to));
                        }
                        known.keep(object, (start, end), &addresses);
                    }
                    None => {
                        known.called(std::slice::from_ref(&to));
                        for object in to.objects() {
                            known.keep(object, (i64::MIN, i64::MAX), &addresses);
                        }
                    }
                }
                known.held[RAX] = to.used();
                return (known, None);
            }
        }
        if let Some(Target::Function(to)) = target {
            let ring = self.rings.get(&to) == self.rings.get(&entry.start);
            let mut given = known.passed_on_the_stack(top, depth, PASSED);
            given.extend(known.passed(PASSED));
            let apart = known.set_apart(&given, top, depth);
            if !ring {
                let mut constants = [None; ARGUMENTS as usize];
                for (constant, value) in constants.iter_mut().zip(state.inputs()) {
                    *constant = value.as_number();
                }
                let above = if call {
                    let of =
                        |(aligned, at): SlotKey| (Object::Frame { depth, aligned }, at - ABOVE);
                    top.map(of)
                } else {
                    let own = Object::Frame {
                        depth,
                        aligned: false,
                    };
                    entry.above.or(Some((own, 0)).filter(|_| depth == 0))
                };
                let inside = Entry {
                    start: to,
                    depth: depth + 1,
                    constants,
                    known: known.passed_into(depth + 1),
                    above,
                };
                let outcome = self.outcome(inside, readings);
                if let Some(exit) = &outcome.exit {
                    let mut after = known.after(exit.clone(), depth);
                    after.called(&given);
                    after.cells.extend(apart);
                    return (after, Some(outcome));
                }
            }
            given.extend(known.give_the_stack(top, depth, PASSED));
            known.unread(&given, &readings.given_out, (depth, at), true);
            known.cells.extend(apart);
            return (known, None);
        }
        let anywhere = !matches!(target, Some(Target::Import(..) | Target::Unnamed));
        let mut given = known.passed_on_the_stack(top, depth, taken);
        given.extend(known.passed(taken));
        given.extend(known.give_the_stack(top, depth, taken));
        known.unread(&given, &readings.given_out, (depth, at), anywhere);
        (known, None)
    }

    /// What `i` leaves in a register that it loads the address of an import to: that of no object the
    /// library made.
    fn imported(&self, i: &Instruction) -> Option<Held> {
        let slot = i
            .is_ip_rel_memory_operand()
            .then(|| i.ip_rel_memory_address())?;
        let (nid, _) = self.code.got.get(&slot)?;
        Some(if *nid == atlas_shared::nid(GUARD) {
            Held::at(Object::Guard, Some(0))
        } else {
            Held::default()
        })
    }

    /// The address `at` of the image. A variable may hold the address of any object the library has.
    fn of_the_image(&self, at: Option<i64>) -> Held {
        match at.and_then(|at| self.code.constant(at as u64, 1)) {
            Some(_) => Held::at(Object::Constant, at),
            None => Held {
                loose: Loose::Any,
                ..Held::at(Object::Image, at)
            },
        }
    }

    /// What the walk knows a value to be; `None` where that is nothing.
    fn held_as(&self, entry: &Entry, value: Value) -> Option<Held> {
        let Value::Known {
            base,
            offset,
            steps,
            ..
        } = value
        else {
            return None;
        };
        let offset = Some(offset).filter(|_| steps.is_exact());
        match base {
            Base::Number => offset.map(|_| Held::number()),
            Base::Argument(n) => Some(entry.known.held[INPUTS[usize::from(n)]].moved(offset)),
            // Without the offset the walk does not say whose data it is; what it was counted from does.
            Base::Image => offset.map(|at| self.of_the_image(Some(at))),
            Base::Frame | Base::Aligned => {
                let object = Object::Frame {
                    depth: entry.depth,
                    aligned: base == Base::Aligned,
                };
                // Above its return address is its caller's frame.
                match (base, offset) {
                    (Base::Frame, Some(o)) if o >= ABOVE && entry.depth > 0 => {
                        let of = |(object, at)| Held::at(object, Some(o + at));
                        Some(entry.above.map_or_else(Held::default, of))
                    }
                    _ => Some(Held::at(object, offset)),
                }
            }
        }
    }

    /// The place the memory operand `m` of `i` names.
    fn address_of(
        &self,
        entry: &Entry,
        i: &Instruction,
        m: &UsedMemory,
        state: &State,
        known: &Known,
    ) -> Held {
        if is_a_threads(m.segment()) {
            return Held::default();
        }
        let variable = i.is_ip_rel_memory_operand()
            && matches!(m.base(), Register::None | Register::RIP | Register::EIP)
            && m.index() == Register::None;
        if variable {
            return self.of_the_image(Some(i.ip_rel_memory_address() as i64));
        }
        let is_address = |v: &Value| {
            !matches!(
                v,
                Value::Known {
                    base: Base::Number,
                    ..
                }
            )
        };
        let place = state.place(i, m).filter(is_address);
        if let Some(held) = place.and_then(|v| self.held_as(entry, v)) {
            return held;
        }
        // A bit's number moves the place by any amount.
        let bit = matches!(
            i.mnemonic(),
            Mnemonic::Bt | Mnemonic::Bts | Mnemonic::Btr | Mnemonic::Btc
        ) && i.op1_kind() == OpKind::Register;
        let displacement = Some(m.displacement() as i64).filter(|_| !bit);
        known.address(state, (m.base(), m.index(), m.scale()), displacement)
    }

    /// What `i` leaves in the general register `n`, `of` being what it reads is made from.
    #[allow(clippy::too_many_arguments)]
    fn leaves_in(
        &self,
        entry: &Entry,
        i: &Instruction,
        n: usize,
        state: &State,
        old: &Known,
        memory: &[UsedMemory],
        made: &Held,
    ) -> Held {
        use Mnemonic as M;
        let unknown = || made.clone();
        let to = i.op0_register();
        // The low half of an address is none, and what is made of the high one is made from it still.
        if i.mnemonic() == M::Mov
            && to.is_gpr32()
            && i.op1_kind() == OpKind::Register
            && old.held[i.op1_register().full_register().number()]
                .places
                .is_some()
        {
            return Held::number();
        }
        let first = i.op_count() > 0
            && i.op0_kind() == OpKind::Register
            && to.is_gpr64()
            && to.number() == n;
        if !first {
            return unknown();
        }
        let from = || {
            if i.op1_kind() == OpKind::Memory || i.mnemonic() == M::Pop {
                let m = memory.iter().find(|m| reads(m.access()))?;
                if let Some(import) = self.imported(i) {
                    return Some(import);
                }
                let address = self.address_of(entry, i, m, state, old);
                Some(old.load(&address, Some(8)))
            } else if i.op1_kind() == OpKind::Register && i.op1_register().is_gpr64() {
                Some(old.held[i.op1_register().number()].used())
            } else {
                None
            }
        };
        let own = &old.held[n];
        match i.mnemonic() {
            M::Mov | M::Pop => from().unwrap_or_else(unknown),
            M::Lea if !i.is_ip_rel_memory_operand() => {
                let registers = (i.memory_base(), i.memory_index(), i.memory_index_scale());
                let displacement = Some(i.memory_displacement64() as i64);
                old.address(state, registers, displacement)
            }
            M::Add | M::Sub => {
                let number = match state.operand(i, 1).as_number() {
                    Some(n) if i.mnemonic() == M::Sub => Some(n.wrapping_neg()),
                    n => n,
                };
                match (number, from()) {
                    (Some(by), _) => own.moved(Some(by)),
                    (None, Some(other)) if i.mnemonic() == M::Add => sum(own, &other, true),
                    _ => unknown(),
                }
            }
            _ if i.condition_code() != ConditionCode::None && i.op_count() == 2 => {
                from().map_or_else(unknown, |other| own.used().either(&other))
            }
            _ => unknown(),
        }
    }
}

impl Known {
    /// Takes out the frames' bytes that a function given `given` has no address of: those of a frame
    /// whose address has not gone out and is in nothing it is given. `top` is where the arguments on
    /// the stack begin.
    fn set_apart(
        &mut self,
        given: &[Held],
        top: Option<SlotKey>,
        depth: usize,
    ) -> BTreeMap<(Object, i64), Cell> {
        let mut reached = BTreeSet::new();
        let mut pending: Vec<Object> = given.iter().flat_map(Held::objects).collect();
        while let Some(object) = pending.pop() {
            if reached.insert(object) {
                pending.extend(self.pointed_from(object));
            }
        }
        // The arguments on the stack are its own.
        let end = top.map(|top| self.arguments_end(top, depth));
        let passed = |object: &Object, at: i64| {
            object.depth() == depth
                && top.zip(end).is_none_or(|((aligned, top), end)| {
                    *object != Object::Frame { depth, aligned } || at >= top && at < end
                })
        };
        let out = &self.out;
        let apart = |(object, at): &(Object, i64)| {
            object.is_frame()
                && !out.contains(object)
                && !reached.contains(object)
                && !passed(object, *at)
        };
        let cells = self.cells.iter().map(|(key, cell)| (*key, cell.clone()));
        let (apart, kept) = cells.partition(|(key, _)| apart(key));
        self.cells = Shared(Rc::new(kept));
        apart
    }

    /// Where the arguments on the stack end that begin at `top`: bytes all written since the last call.
    fn arguments_end(&self, (aligned, top): SlotKey, depth: usize) -> i64 {
        let frame = Object::Frame { depth, aligned };
        let mut end = top;
        for (object, from, to) in self.written.iter() {
            // An argument of 16 bytes begins at a multiple of 16.
            let hole = if end == top { 0 } else { 8 };
            if *object == frame && *from <= end.saturating_add(hole) && *to > end {
                end = *to;
            }
        }
        end
    }

    /// What a function called now finds, `depth` calls down.
    fn passed_into(&self, depth: usize) -> Known {
        let mut out = self.clone();
        for (input, r) in (0u8..).zip(INPUTS) {
            let held = &mut out.held[r];
            if held.places.is_none() {
                let place = (Object::Input { depth, input }, Some(0));
                held.places = Some(BTreeSet::from([place]));
            }
        }
        // It has another name there, by which the callee may write what it is made from.
        let named = |h: &&Held| h.places.is_none() && !h.stale;
        let made = INPUTS.iter().map(|r| &self.held[*r]).filter(named);
        out.goes_out(&made.flat_map(|h| h.of.iter().copied()).collect());
        out.written.clear();
        out.touched.clear();
        // A callee stores what it keeps, and does nothing else with it.
        for r in KEPT {
            out.loaded.remove(&r);
            out.held[r] = Held {
                stale: true,
                ..Held::default()
            };
        }
        for r in [RAX, 10, 11] {
            out.held[r].stale = true;
        }
        // Nor does it read what is no argument, or what is only kept there or loose.
        for held in out.held.iter_mut().filter(|h| h.stale) {
            *held = Held {
                stale: true,
                ..Held::default()
            };
        }
        out.cells
            .retain(|_, c| c.pointer().is_none_or(|h| !h.stale && !h.is_nothing()));
        // An object none of this names is one of those that a loose pointer may point to, no more.
        let mut named: BTreeSet<Object> = out.cells.keys().map(|(o, _)| *o).collect();
        let pointers = out.cells.values().filter_map(Cell::pointer);
        named.extend(pointers.flat_map(|h| h.objects()));
        for ((object, ..), all) in out.kept.iter() {
            named.insert(*object);
            named.extend(all.least.keys().chain(&all.beside));
        }
        named.extend(out.held.iter().flat_map(Held::objects));
        named.extend(out.vectors.iter().flat_map(Held::objects));
        let is = |o: &Object| {
            !matches!(
                o,
                Object::Argument(_) | Object::Image | Object::Constant | Object::Guard
            )
        };
        out.out
            .retain(|o| is(o) && (o.is_frame() || named.contains(o)));
        out
    }

    /// `self` after a call of a function read, which left `exit`.
    fn after(self, exit: Known, depth: usize) -> Known {
        let mut out = exit;
        for (object, from, to) in self.touched.iter() {
            add(&mut out.touched, *object, *from, *to);
        }
        for r in KEPT.into_iter().chain([RSP]) {
            out.held[r] = self.held[r].clone();
        }
        for r in VOLATILE {
            if r != RAX && r != RDX {
                out.held[r] = Held {
                    stale: true,
                    ..Held::made(out.held[r].objects())
                };
            }
        }
        out.loaded.clear();
        out.forget(|o| o.depth() > depth);
        out
    }
}

impl Known {
    /// `base + index * scale + displacement`, the last not known where it is `None`.
    fn address(
        &self,
        state: &State,
        (base, index, scale): (Register, Register, u32),
        displacement: Option<i64>,
    ) -> Held {
        let of = |r: Register| match r {
            Register::None => Held::number(),
            r if r.is_gpr64() => self.held[r.number()].used(),
            r if r.is_gpr() => {
                let whole = &self.held[r.full_register().number()];
                Held {
                    loose: whole.loose,
                    ..Held::made(whole.objects())
                }
            }
            _ => Held::loose(),
        };
        let base = of(base);
        if index == Register::None {
            return base.moved(displacement);
        }
        let number = index.is_gpr64().then(|| state.registers[index.number()]);
        if let Some(n) = number.and_then(Value::as_number) {
            let by = n.wrapping_mul(i64::from(scale));
            return base.moved(displacement.map(|d| d.wrapping_add(by)));
        }
        sum(&base, &of(index), scale == 1)
    }
}

/// A pointer and an index, or two values either of which may be the pointer where `plain`: the
/// index, whatever it is, stays inside the object.
fn sum(a: &Held, b: &Held, plain: bool) -> Held {
    let is_pointer = |h: &Held| h.places.as_ref().is_some_and(|p| !p.is_empty());
    match (a.objects().is_empty(), b.objects().is_empty()) {
        (false, true) if is_pointer(a) => a.moved(None),
        (true, false) if is_pointer(b) && plain => b.moved(None),
        _ => Held {
            loose: a.loose.max(b.loose),
            ..Held::made(&a.objects() | &b.objects())
        },
    }
}

/// The vector registers whose values `i` reads, by number.
fn vectors_read(i: &Instruction, facts: &InstructionInfo) -> BTreeSet<usize> {
    let read = facts.used_registers().iter().filter(|r| reads(r.access()));
    let explicit = (0..i.op_count())
        .filter(|n| i.op_kind(*n) == OpKind::Register && reads(facts.op_access(*n)))
        .map(|n| i.op_register(n));
    let all = read.map(|r| r.register()).chain(explicit);
    all.filter_map(vector).collect()
}

/// The register a plain store stores, as [`Known::loaded`] numbers them, and how many bytes.
fn stored_register(i: &Instruction) -> Option<(usize, u64)> {
    let r = if i.mnemonic() == Mnemonic::Push && i.op0_kind() == OpKind::Register {
        i.op0_register()
    } else if is_store(i) && i.op1_kind() == OpKind::Register {
        i.op1_register()
    } else {
        return None;
    };
    let width = match i.mnemonic() {
        Mnemonic::Push => 8,
        _ => i.memory_size().size() as u64,
    };
    if let Some(v) = vector(r) {
        return Some((16 + v, width));
    }
    let high = matches!(r, Register::AH | Register::BH | Register::CH | Register::DH);
    (r.is_gpr() && !high && r.size() as u64 == width).then(|| (r.full_register().number(), width))
}

/// The register `i` loads from memory as it is, and how many bytes.
fn loaded_register(i: &Instruction) -> Option<(usize, u64)> {
    let r = i.op0_register();
    let plain = lengths::is_load(i)
        || i.op_count() == 2
            && i.op0_kind() == OpKind::Register
            && matches!(
                i.mnemonic(),
                Mnemonic::Movzx | Mnemonic::Movsx | Mnemonic::Movsxd
            );
    if !plain || i.op1_kind() != OpKind::Memory {
        return None;
    }
    let width = i.memory_size().size() as u64;
    if let Some(v) = vector(r) {
        return Some((16 + v, width));
    }
    let high = matches!(r, Register::AH | Register::BH | Register::CH | Register::DH);
    (r.is_gpr() && !high).then(|| (r.full_register().number(), width))
}

/// The loads of `moves` that are pieces of one object's copy: they read no field.
fn whole_moves(moves: &[Move]) -> BTreeSet<u64> {
    let mut objects: BTreeMap<_, Vec<Piece>> = BTreeMap::new();
    for m in moves {
        let apart = m.from.displacement.wrapping_sub(m.to.displacement);
        let piece = Piece {
            offset: m.from.displacement,
            width: m.width,
            at: m.from.at,
        };
        let object = (m.from.origin, m.to.origin, apart);
        objects.entry(object).or_default().push(piece);
    }
    let pieces = objects.into_values();
    pieces
        .filter(|p| joined(p.clone()).is_some())
        .flat_map(|p| p.into_iter().map(|p| p.at))
        .collect()
}

/// `read` by `way`, the shortest of all.
fn found(reads: &mut OwnReads, read: OwnRead, way: Chain, copied: &BTreeSet<u64>) {
    let (there, by) = reads
        .entry(read)
        .or_insert_with(|| (way.clone(), BTreeSet::new()));
    if shorter(&way, there) {
        *there = way;
    }
    by.extend(copied);
}
