// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Classes of the same code (ATL-100.4, decision-31 points 1, 4 and 10; the plan's 3.1 and 3.3):
//! every body of a platform's images, by its shape, and for each function of at least the floor
//! the functions of the platform with its shape that are known (an export of an image, or the same
//! code as one), each at one of atlas-format's three [`Level`]s. What it makes is the identity
//! kind's model (atlas-format's `identity`): a [`Function`] with its [`Same`] list, and an image's
//! [`Counts`].
//!
//! - **The index** is the function exports of the images given (the platform's firmware): an
//!   export with no `.eh_frame` extent (every export of a Mono AOT image, decision-31 point 10) has
//!   no body and is in no class.
//! - **The fixed point:** the bodies of one shape (of one platform: two are compared only as a
//!   reading, decision-31 point 7) start in one class, and a class is split by its members'
//!   references, each as what can be the same across images: an import by its NID and library, an
//!   export by its NIDs, a string by its text, a function nothing exports by its class of the
//!   round before; a datum is never the same across images (decision-31 point 4), within one image
//!   by its address. Split until no class splits (a partition refinement, as a DFA is minimised:
//!   its result does not depend on the order of the images), at most [`MAX_ROUNDS`] rounds. A
//!   class still splitting then, and every function calling into one, is not settled: a function
//!   of it is never the same as another across images by it, so a pair it decides is at most
//!   `same-references`, the call listed in `differs` as any reference not shown the same is.
//! - **Levels** of two functions of one shape: `identical` in one image when every reference is to
//!   the same address (the plan's F2), across images when every reference names the same thing
//!   (the fixed point's equality); `same-references` when every reference that names an import or
//!   an export names the same one and only the rest differs; `same-instructions` when a named
//!   reference differs. Each pair says the references that differ ([`Difference`]).
//! - **What is listed**: a function of at least the floor with a known function of its shape (an
//!   export, or one whose settled class holds an export), and one that is only a jump whatever its
//!   length; `classes` is atlas-format's count of the NID sets its `same` names. Shorter bodies are
//!   counted by length.
//!
//! In memory only; the identity kind's file is written from it (ATL-100.5).

use std::collections::{BTreeMap, HashMap};

use atlas_format::identity::{
    self as model, bucket, Address, Counts, Difference, Export, Function, Level, Same,
    SHORT_BUCKETS,
};
use atlas_image::sce::Platform;

use super::body::{Body, NotRead, Target};
use super::ImageCode;

/// The most rounds the fixed point runs; a class still splitting after them is not settled.
pub const MAX_ROUNDS: usize = 16;

/// A reference as the fixed point compares it: what is the same across images (`Fixed`), or a
/// function nothing exports (`Member`), compared by its class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Token {
    Fixed(u32),
    Member(u32),
}

/// What a fixed token stands for.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Key {
    Import(String, Option<String>),
    Export(Vec<String>),
    Text(String),
    /// A datum, or a function with no body: the same only within its image, at its address.
    Here(usize, u64),
}

/// Every body of a platform's images in its class of the same code.
pub struct Classes<'a> {
    images: &'a [ImageCode],
    /// Each member: its image and its start, in image order and address order.
    members: Vec<(usize, u64)>,
    /// Each image's members by start.
    by_image: Vec<HashMap<u64, u32>>,
    /// Each member's shape group, and each group's members.
    group: Vec<u32>,
    groups: Vec<Vec<u32>>,
    /// Each member's class after the fixed point.
    class: Vec<u32>,
    /// Whether the member's class might still split.
    unsettled: Vec<bool>,
    /// Whether the member is an export or its settled class holds one.
    known: Vec<bool>,
    rounds: usize,
}

/// The classes of every body of `images`, one platform's.
pub fn classes(images: &[ImageCode]) -> Classes<'_> {
    let mut members = Vec::new();
    let mut by_image = Vec::with_capacity(images.len());
    for (i, image) in images.iter().enumerate() {
        let mut here = HashMap::with_capacity(image.bodies.len());
        for &start in image.bodies.keys() {
            here.insert(start, members.len() as u32);
            members.push((i, start));
        }
        by_image.push(here);
    }
    let body = |m: usize| -> &Body {
        let (i, start) = members[m];
        &images[i].bodies[&start]
    };
    // A shape is one platform's: two platforms are compared only as a reading (decision-31 point 7).
    let mut shapes: HashMap<(Platform, [u8; 32]), u32> = HashMap::new();
    let mut groups: Vec<Vec<u32>> = Vec::new();
    let mut group = Vec::with_capacity(members.len());
    for m in 0..members.len() {
        let next = groups.len() as u32;
        let platform = images[members[m].0].platform;
        let g = *shapes.entry((platform, body(m).shape)).or_insert(next);
        if g == next {
            groups.push(Vec::new());
        }
        groups[g as usize].push(m as u32);
        group.push(g);
    }
    // Each member's references as tokens.
    let mut keys: HashMap<Key, u32> = HashMap::new();
    let mut fixed = |k: Key| {
        let next = keys.len() as u32;
        Token::Fixed(*keys.entry(k).or_insert(next))
    };
    let tokens: Vec<Vec<Token>> = (0..members.len())
        .map(|m| {
            let image = members[m].0;
            let b = body(m);
            b.references
                .iter()
                .map(|r| match &r.target {
                    Target::Import { nid, library } => {
                        fixed(Key::Import(nid.clone(), library.clone()))
                    }
                    Target::Export { nids, .. } => fixed(Key::Export(nids.clone())),
                    Target::String(a) => match b.text(&r.target) {
                        Some(text) => fixed(Key::Text(text.to_string())),
                        None => fixed(Key::Here(image, a.0)),
                    },
                    Target::Data(a) => fixed(Key::Here(image, a.0)),
                    Target::Function(a) => match by_image[image].get(&a.0) {
                        Some(&callee) => Token::Member(callee),
                        None => fixed(Key::Here(image, a.0)),
                    },
                })
                .collect()
        })
        .collect();
    let (class, unsettled, rounds) = refine(&group, groups.len(), &tokens);
    let exported: Vec<bool> = members
        .iter()
        .map(|(i, start)| images[*i].exports.contains_key(start))
        .collect();
    let count = class.iter().map(|c| *c as usize + 1).max().unwrap_or(0);
    let mut holds = vec![false; count];
    for m in 0..members.len() {
        if exported[m] {
            holds[class[m] as usize] = true;
        }
    }
    // A class the fixed point did not settle may hold functions that are not the export's code.
    let known = (0..members.len())
        .map(|m| exported[m] || (holds[class[m] as usize] && !unsettled[m]))
        .collect();
    Classes {
        images,
        members,
        by_image,
        group,
        groups,
        class,
        unsettled,
        known,
        rounds,
    }
}

/// The fixed point over `tokens`, from the shape groups (`group`, `groups` of them): each
/// member's class, whether it might still split, and the rounds run. A round reads only the
/// classes a member of which calls a function whose class changed in the round before (every
/// class, the first round): no other can split.
fn refine(group: &[u32], groups: usize, tokens: &[Vec<Token>]) -> (Vec<u32>, Vec<bool>, usize) {
    let n = group.len();
    let mut callers: Vec<Vec<u32>> = vec![Vec::new(); n];
    for (m, ts) in tokens.iter().enumerate() {
        for t in ts {
            if let Token::Member(c) = *t {
                callers[c as usize].push(m as u32);
            }
        }
    }
    let mut class: Vec<u32> = group.to_vec();
    let mut count = groups as u32;
    let mut rounds = 0;
    let mut dirty: Vec<bool> = vec![true; groups];
    let changed = loop {
        let mut of: HashMap<u32, Vec<u32>> = HashMap::new();
        for (m, &c) in class.iter().enumerate() {
            if dirty[c as usize] {
                of.entry(c).or_default().push(m as u32);
            }
        }
        let before = class.clone();
        let mut changed: Vec<u32> = Vec::new();
        let mut dirty_classes: Vec<(u32, Vec<u32>)> =
            of.into_iter().filter(|(_, m)| m.len() > 1).collect();
        // In class order, so the ids given do not depend on the order of a hash map.
        dirty_classes.sort_by_key(|(c, _)| *c);
        for (_, members) in dirty_classes {
            let mut parts: HashMap<Vec<u32>, Vec<u32>> = HashMap::new();
            for &m in &members {
                let sig = tokens[m as usize]
                    .iter()
                    .map(|t| match *t {
                        Token::Fixed(k) => k << 1,
                        Token::Member(c) => (before[c as usize] << 1) | 1,
                    })
                    .collect();
                parts.entry(sig).or_default().push(m);
            }
            if parts.len() > 1 {
                // The part holding the class's first member keeps its id.
                let mut parts: Vec<Vec<u32>> = parts.into_values().collect();
                parts.sort_by_key(|p| p[0]);
                for p in parts.iter().skip(1) {
                    for &m in p {
                        class[m as usize] = count;
                        changed.push(m);
                    }
                    count += 1;
                }
            }
        }
        rounds += 1;
        if changed.is_empty() {
            return (class, vec![false; n], rounds);
        }
        if rounds > MAX_ROUNDS {
            break changed;
        }
        dirty = vec![false; count as usize];
        for &m in &changed {
            for &caller in &callers[m as usize] {
                dirty[class[caller as usize] as usize] = true;
            }
        }
    };
    // Still splitting after the bound: what changed in the last round, and every function that
    // calls one, may split again.
    let mut unsettled = vec![false; n];
    let mut todo = changed;
    while let Some(m) = todo.pop() {
        if !std::mem::replace(&mut unsettled[m as usize], true) {
            todo.extend(&callers[m as usize]);
        }
    }
    (class, unsettled, rounds)
}

impl<'a> Classes<'a> {
    /// The rounds the fixed point ran.
    pub fn rounds(&self) -> usize {
        self.rounds
    }

    /// How many bodies the classes hold.
    pub fn members(&self) -> usize {
        self.members.len()
    }

    fn member(&self, image: usize, at: u64) -> Option<u32> {
        self.by_image.get(image)?.get(&at).copied()
    }

    fn body(&self, m: u32) -> &'a Body {
        let (i, start) = self.members[m as usize];
        &self.images[i].bodies[&start]
    }

    /// Whether `here` (a reference of member `a`) and `there` (of member `b`), at one position of
    /// two bodies of one shape, are the same: in one image the same target; across images the
    /// same import, exports of the same NIDs, strings of the same text, or functions of one
    /// settled class.
    fn alike(&self, a: u32, here: &Target, b: u32, there: &Target) -> bool {
        let (ia, ib) = (self.members[a as usize].0, self.members[b as usize].0);
        if ia == ib {
            return here == there;
        }
        match (here, there) {
            (Target::String(_), Target::String(_)) => {
                let (x, y) = (self.body(a).text(here), self.body(b).text(there));
                x.is_some() && x == y
            }
            (Target::Function(x), Target::Function(y)) => {
                match (self.member(ia, x.0), self.member(ib, y.0)) {
                    (Some(x), Some(y)) => {
                        self.class[x as usize] == self.class[y as usize]
                            && !self.unsettled[x as usize]
                            && !self.unsettled[y as usize]
                    }
                    _ => false,
                }
            }
            _ => here.names_the_same(there),
        }
    }

    /// The level of `b` to `a`, two members of one shape, and the references that differ.
    fn level(&self, a: u32, b: u32) -> (Level, Vec<Difference>) {
        let (ra, rb) = (&self.body(a).references, &self.body(b).references);
        let mut differs = Vec::new();
        let mut named = false;
        for (x, y) in ra.iter().zip(rb) {
            if !self.alike(a, &x.target, b, &y.target) {
                named |= x.target.is_named() || y.target.is_named();
                differs.push(Difference {
                    offset: Address(u64::from(x.offset)),
                    here: x.target.clone(),
                    there: y.target.clone(),
                });
            }
        }
        let level = if differs.is_empty() {
            Level::Identical
        } else if named {
            Level::SameInstructions
        } else {
            Level::SameReferences
        };
        (level, differs)
    }

    /// Every `(nid, library)` the `image`th image exports at `at`.
    fn exports(&self, image: usize, at: u64) -> Vec<Export> {
        self.images[image]
            .exports
            .get(&at)
            .into_iter()
            .flatten()
            .map(|(nid, library)| Export {
                nid: nid.clone(),
                library: library.clone(),
            })
            .collect()
    }

    /// Every known function of the shape of the function at `at` of the `image`th image, but
    /// itself, by level, image and address. Empty for an address no body starts at.
    pub fn same(&self, image: usize, at: u64) -> Vec<Same> {
        let Some(a) = self.member(image, at) else {
            return Vec::new();
        };
        let mut out: Vec<Same> = self.groups[self.group[a as usize] as usize]
            .iter()
            .copied()
            .filter(|&b| b != a && self.known[b as usize])
            .map(|b| {
                let (level, differs) = self.level(a, b);
                let (i, start) = self.members[b as usize];
                Same {
                    image: self.images[i].name.clone(),
                    at: Address(start),
                    nids: self.exports(i, start),
                    level,
                    differs,
                    rest: Default::default(),
                }
            })
            .collect();
        out.sort_by(|x, y| (x.level, &x.image, x.at).cmp(&(y.level, &y.image, y.at)));
        out
    }

    /// The functions of the `image`th image the identity kind lists, by address.
    pub fn listed(&self, image: usize) -> Vec<Function> {
        let Some(code) = self.images.get(image) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (&at, body) in &code.bodies {
            let same = if body.under_floor() {
                Vec::new()
            } else {
                self.same(image, at)
            };
            if same.is_empty() && body.jump_only.is_none() {
                continue;
            }
            let mut exported: Vec<String> =
                self.exports(image, at).into_iter().map(|e| e.nid).collect();
            exported.sort();
            exported.dedup();
            let classes = (!same.is_empty()).then(|| model::classes(&same));
            out.push(Function {
                start: Address(at),
                end: Address(body.end),
                instructions: body.instructions,
                exported,
                jump_only: body.jump_only.clone(),
                same,
                classes,
                rest: Default::default(),
            });
        }
        out
    }

    /// What the `image`th image's functions came to, its `listed` as [`Self::listed`] lists.
    pub fn counts(&self, image: usize) -> Option<Counts> {
        let code = self.images.get(image)?;
        let mut short_by_length: BTreeMap<String, u64> =
            SHORT_BUCKETS.iter().map(|b| (b.to_string(), 0)).collect();
        let mut short = 0;
        for b in code.bodies.values().filter(|b| b.under_floor()) {
            short += 1;
            *short_by_length
                .entry(bucket(b.len()).to_string())
                .or_insert(0) += 1;
        }
        let plt = code
            .not_read
            .values()
            .filter(|w| **w == NotRead::Plt)
            .count();
        Some(Counts {
            functions: (code.functions - plt) as u64,
            read: code.bodies.len() as u64,
            invalid: code
                .not_read
                .values()
                .filter(|w| **w == NotRead::Undecodable)
                .count() as u64,
            short,
            short_by_length,
            no_extent_exports: code.no_extent_exports.len() as u64,
            listed: self.listed(image).len() as u64,
        })
    }

    /// Whether the function at `at` of the `image`th image is an export, or in a settled class
    /// across images with one.
    pub fn known(&self, image: usize, at: u64) -> bool {
        self.member(image, at)
            .is_some_and(|m| self.known[m as usize])
    }
}
