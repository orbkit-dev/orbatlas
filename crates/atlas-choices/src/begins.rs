// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Where a named field of a structure may begin, and by what (atl-107.94): an access a run saw or
//! the code was read making (ps4-abi decision-21, atl-107.87), a value a console's dump holds that
//! was known without it ([`atlas_format::hardware::known`]), or a write a console's run saw begin,
//! an input the caller sets among them (ps4-abi decision-9). `check`, the points an editor splits
//! at, the progress and the generated header all ask here, so that none accepts what another
//! refuses.

use std::collections::BTreeMap;

use atlas_format::hardware::known::{Known, Widths};
use atlas_format::hardware::{console_input, console_known, console_ranges};
use atlas_format::measured::{Access, Structure};

use crate::names::{begins_field, is_clear};
use crate::reach::PIECE;

/// What shows that a field begins at an offset, the strongest first.
#[derive(Debug, Clone, PartialEq)]
pub enum By<'r> {
    Access(&'r Access),
    /// A value known without the dump.
    Known(Box<Known>),
    /// The first byte of an input the caller sets.
    Input,
    /// A run of bytes a console saw written.
    Write,
}

/// Where the fields of one structure may begin.
#[derive(Debug, Clone, Default)]
pub struct Begins<'r> {
    /// By offset, each with the key of the layout that shows it.
    at: BTreeMap<u64, Vec<(&'r str, By<'r>)>>,
    /// The values known where they show no field.
    unproved: Vec<Known>,
}

/// Where the fields `spans` of the structure bound to `records` may begin: the first of `records`
/// that shows an offset is the one it is attributed to.
pub fn begins<'r>(records: &[(&'r str, &'r Structure)], spans: &[(u64, u64)]) -> Begins<'r> {
    let mut out = Begins::default();
    for (key, record) in records {
        for access in record.accesses.iter().filter(|a| begins_field(a, spans)) {
            if let Ok(offset) = u64::try_from(access.offset) {
                out.add(offset, key, By::Access(access));
            }
        }
        for known in console_known(record) {
            match known.proved {
                Some(_) => out.add(known.offset, key, By::Known(Box::new(known))),
                None => out.unproved.push(known),
            }
        }
        let input = console_input(record).map_or(0, |i| i.bytes);
        for [start, _] in console_ranges(record) {
            let by = if start < input { By::Input } else { By::Write };
            out.add(start, key, by);
        }
    }
    out
}

impl<'r> Begins<'r> {
    fn add(&mut self, offset: u64, key: &'r str, by: By<'r>) {
        self.at.entry(offset).or_default().push((key, by));
    }

    pub fn contains(&self, offset: u64) -> bool {
        self.at.contains_key(&offset)
    }

    /// What shows a field at `offset` first, and the layout it was seen at.
    pub fn by(&self, offset: u64) -> Option<(&'r str, &By<'r>)> {
        let rank = |by: &By| match by {
            By::Access(_) => 0,
            By::Known(_) => 1,
            By::Input | By::Write => 2,
        };
        let all = self.at.get(&offset)?.iter();
        all.min_by_key(|(_, by)| rank(by))
            .map(|(key, by)| (*key, by))
    }

    /// The offsets an access or a known value shows a field at. A run of writes that begins says
    /// nothing of what begins with it, so no name is owed there.
    pub fn owed(&self) -> impl Iterator<Item = u64> + '_ {
        let fields = |by: &By| matches!(by, By::Access(_) | By::Known(_));
        let owed = move |all: &[(&str, By)]| all.iter().any(|(_, by)| fields(by));
        self.at
            .iter()
            .filter(move |(_, all)| owed(all))
            .map(|(offset, _)| *offset)
    }

    /// The known values that show a field, by offset, each with the key of its layout.
    pub fn known(&self) -> impl Iterator<Item = &Known> + '_ {
        self.at.values().flatten().filter_map(|(_, by)| match by {
            By::Known(known) => Some(known.as_ref()),
            _ => None,
        })
    }

    /// The values known at `offset` where nothing shows a field, and why they do not.
    pub fn unproved(&self, offset: u64) -> Option<&Known> {
        self.unproved.iter().find(|k| k.offset == offset)
    }

    /// The first known value that shows a field inside `(start, end)`.
    pub fn inside(&self, (start, end): (u64, u64)) -> Option<&Known> {
        self.known().find(|k| start < k.offset && k.offset < end)
    }

    /// The widths a field at `offset` may have by what is known there, of every layout that knows
    /// something. The first that does not allow `width` is returned.
    pub fn refuses(&self, offset: u64, width: u64) -> Option<(&Known, &Widths)> {
        let mut here = self.known().filter(|k| k.offset == offset);
        here.find_map(|k| Some((k, k.widths.as_ref().filter(|w| !w.allow(width))?)))
    }

    /// An access of `records` that begins before `offset` and ends after it, where a known value
    /// alone shows a field: the two disagree. A clear does not say where a field is, and neither
    /// does a piece of a copy.
    pub fn across<'a>(
        &self,
        offset: u64,
        accesses: impl IntoIterator<Item = &'a Access>,
        spans: &[(u64, u64)],
    ) -> Option<&'a Access> {
        if !matches!(self.by(offset), Some((_, By::Known(_)))) {
            return None;
        }
        accesses.into_iter().find(|a| {
            let start = u64::try_from(a.offset).unwrap_or(u64::MAX);
            start < offset
                && start.saturating_add(a.width) > offset
                && !is_clear(a, spans)
                && !a.rest.contains_key(PIECE)
        })
    }
}
