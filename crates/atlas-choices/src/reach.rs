// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What the code was read doing through a public argument (atl-107.87, the `reach` kind), beside
//! what a run saw it do: one rule for `check`, an edit, the generator and every view.
//!
//! [`lay`] puts an argument's reading into the layout of its key, under `reach`, and makes the
//! layout where no run did. A run's own records stay as they are: what compares two measurements
//! compares the runs. [`accesses`] is the two together, [`sizes`] what may be the size of a layout,
//! and [`settle`] the layouts an entry binds as the rules of names/ hold it to them.
//!
//! - **An access.** The reading's exact accesses count as a run's do: one that is no clear begins a
//!   field and touches its bytes. Where both have the instruction, the run's record stands, and the
//!   reading adds only that every byte of a store is the same.
//! - **A piece of a copy** ([`is_piece`]) touches its bytes and begins no field: how a compiler cuts
//!   an object into loads says nothing of what is in it.
//! - **An element of an array.** An access at an offset and any multiple of a step is placed only
//!   where no step is smaller than the structure and it begins in the first element or the one
//!   before it: then it is at one offset of the structure whatever the index is. Else it is an
//!   array inside, shown and nothing more.
//! - **The size.** Two things a reading shows give one, each a lower bound. The writes, where the
//!   pointer was followed completely (nothing of it lost, and none of it handed to an import), no
//!   index was unknown and the writes reach as far as the reads. And a copy of the object from its
//!   first byte on, in two pieces or more, where every such copy is as long and no access goes past
//!   it, whether or not the pointer was followed further. How far the code reads says no size. A
//!   run's extent stays valid beside a larger reading; a console's exact size is the only one.
//! - **A cited length** (atl-107.95). The code may hand the pointer on together with a constant
//!   number ([`Length`]). That it does is read; that the number is a length is not. So it gives a
//!   size only where a source of the entry, a person's or a model's reading, cites the instruction
//!   that sets the number as the structure's `size`, and nothing known of the argument says
//!   another ([`cited_size`]). Without the source the pair is shown, and proposes nothing.
//! - **The library's own copy** (atl-107.99). A read of the library's copy of the structure
//!   ([`OwnCopy`]) begins a field at the place its bytes were copied from, as a read through the
//!   pointer does. It gives no size; one past a size says that size is none, as an access does. It
//!   may stand on a way that no run takes, and its text says so.
//! - **They disagree** where the reading has a run's instruction, and at no offset the run saw
//!   ([`contradictions`]). Neither is taken.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use atlas_format::measured::{read as model, Access, Basis, Extent, Structure, StructureRecord};
use atlas_format::reach::{self, Argument, By, Copied, Direction, Length, OwnCopy, Reach};
use atlas_shared::types::{type_size, TypeSizes};
use serde::Deserialize;
use serde_json::{json, Map, Value};

/// The key of a layout its argument's reading is under.
pub const KEY: &str = "reach";

/// What an [`Access::evidence`] the reading gave says; a run's says `observed`.
pub const READ: &str = "read";

/// What the [`Access::rest`] of a piece of a copy has ([`is_piece`]).
pub const PIECE: &str = "piece";

/// What the [`Access::rest`] of a read of the library's own copy has: the instructions that made it.
pub const OWN: &str = "own_copy";

/// The code of a run and a reading that have one instruction at different offsets.
pub const CONTRADICTION: &str = "reading-contradicts-measured";

/// An argument's reading as [`lay`] puts it under [`KEY`].
#[derive(Debug, Clone, Deserialize)]
struct Laid {
    argument: Argument,
    /// The image read, by its file name.
    #[serde(default)]
    image: String,
    method: String,
    assumes: String,
    task: String,
}

/// `library`'s measurement in `root`, a platform's root, with its reach file laid over it.
pub fn read(root: &Path, library: &str) -> Result<Value, String> {
    let doc = atlas_format::layout::read(root, library)?;
    with_file(doc, &reach::library_file(root, library))
}

/// The measurement in `dir`, a library's directory or a corpus's, with the reach file beside its
/// files laid over it.
pub fn read_dir(dir: &Path) -> Result<Value, String> {
    let doc = atlas_format::layout::read_any(dir)?;
    with_file(doc, &atlas_format::layout::file(dir, reach::KIND))
}

/// `doc` with the reading in `file` laid over it; as it is where there is no such file.
fn with_file(mut doc: Value, file: &Path) -> Result<Value, String> {
    if file.is_file() {
        let read = reach::read(file)?;
        lay(&mut doc, &read[reach::KIND]).map_err(|e| format!("{}: {e}", file.display()))?;
    }
    Ok(doc)
}

/// `reading`, a library's reach record, laid over `doc`, its measurement. Refused where it is of
/// another image: its offsets and instructions would be read as this one's.
pub fn lay(doc: &mut Value, reading: &Value) -> Result<(), String> {
    let reading = Reach::of(reading)?;
    let image = doc["image"]["sha256"].as_str().unwrap_or("none");
    if image != reading.sha256 {
        return Err(format!(
            "the code read is of the image {}, and the library's measurement is of {image}: \
             measure one of them again (`atlas-cli measure --kind reach`)",
            reading.sha256
        ));
    }
    let library = doc["library"].as_str().unwrap_or_default().to_string();
    let Some(doc) = doc.as_object_mut() else {
        return Err("the measurement is no object".into());
    };
    let structures = doc.entry("structures").or_insert_with(|| json!({}));
    let Some(structures) = structures.as_object_mut() else {
        return Err("the measurement's structures are no object".into());
    };
    for function in &reading.functions {
        for argument in &function.arguments {
            let laid = json!({
                "argument": argument,
                "image": reading.image,
                "method": reading.method,
                "assumes": reading.assumes,
                "task": reading.task,
            });
            for nid in &function.nids {
                let key = format!("{library}:{nid}:arg{}", argument.arg);
                let record = structures.entry(key).or_insert_with(|| {
                    let below = argument
                        .accesses
                        .iter()
                        .any(|a| a.steps.is_empty() && a.offset < 0);
                    let mut record = json!({
                        "from": {"function_nid": nid, "arg": argument.arg},
                        "accesses": [],
                        "holes": [],
                    });
                    if below {
                        record["kind"] = json!("below_pointer");
                    }
                    record
                });
                // Another image's layout is not of the code read (ps4-abi ABI-149).
                if record["only_in"].is_null() {
                    record[KEY] = laid.clone();
                }
            }
        }
    }
    Ok(())
}

fn laid(record: &Structure) -> Option<Laid> {
    model(record.rest.get(KEY)?)
}

/// Whether only the code was read reaching this layout: no run and no console measured it.
pub fn is_read_only(record: &Value) -> bool {
    record[KEY].is_object()
        && record["accesses"].as_array().is_none_or(Vec::is_empty)
        && record["write_extent"].is_null()
        && record["access_extent"].is_null()
}

fn word(direction: Direction) -> &'static str {
    match direction {
        Direction::Read => "read",
        Direction::Write => "write",
    }
}

/// Whether `a` is a piece of a copy of one object, and not the one the copy starts with: where such a
/// load or store begins is the compiler's choice, the last one often over the one before it. The
/// start of a copy is where an object begins; and so is a place of an element where the code goes
/// over an array inside it from ([`begins_an_array`]).
pub fn is_piece(argument: &Argument, a: &reach::Access) -> bool {
    let of = |c: &&Copied| (c.function, c.access) == (a.function, a.access) && c.at.contains(&a.at);
    let mut copies = argument.copies.iter().filter(of).peekable();
    let starts = |c: &Copied| c.at.first() == Some(&a.at);
    copies.peek().is_some() && !copies.any(starts) && !begins_an_array(argument, a)
}

/// Whether `a`, at an index, is where an array inside the element begins: another access, of the
/// array's first value, goes from there on by a step as long as it is wide, inside each step of `a`.
fn begins_an_array(argument: &Argument, a: &reach::Access) -> bool {
    argument.accesses.iter().any(|value| {
        let inside = |step: &u64| {
            step.is_multiple_of(value.width)
                && a.offset.abs_diff(value.offset).is_multiple_of(*step)
        };
        // An unrolled loop has one access for each value of a turn: only the first is the start.
        let goes_on = argument.accesses.iter().any(|before| {
            (before.width, &before.steps) == (value.width, &value.steps)
                && value.offset.checked_sub_unsigned(value.width) == Some(before.offset)
        });
        value.steps == [value.width]
            && !goes_on
            && value.width <= 8
            && !a.steps.is_empty()
            && a.steps.iter().all(inside)
    })
}

/// `a` of the reading as a run's accesses are, at `offset`. ⚠ `rest` says where it was read
/// ([`said`]).
fn as_access(l: &Laid, a: &reach::Access, offset: i64) -> Access {
    let mut rest = Map::new();
    rest.insert("function".into(), json!(format!("{:#x}", a.function)));
    let through: Vec<String> = a.through.iter().map(|c| format!("{c:#x}")).collect();
    rest.insert("through".into(), json!(through));
    if !a.steps.is_empty() {
        rest.insert("steps".into(), json!(a.steps));
        rest.insert("first".into(), json!(a.offset));
    }
    if let Some(fill) = a.fill {
        rest.insert("fill".into(), json!(fill));
    }
    if is_piece(&l.argument, a) {
        rest.insert(PIECE.into(), json!(true));
    }
    Access {
        access: word(a.access).into(),
        offset,
        width: a.width,
        at: Some(format!("{:#x}", a.at)),
        evidence: Some(READ.into()),
        zero: a.fill.map(|fill| Some(fill == 0)),
        basis: Basis {
            method: Some(l.method.clone()),
            assumes: Some(l.assumes.clone()),
            source: None,
            task: Some(l.task.clone()),
        },
        rest,
    }
}

/// `own`, a read of the library's own copy, as a run's accesses are, at the place in the structure.
/// ⚠ `rest` says that it is of a copy ([`said`]).
fn as_own_access(l: &Laid, own: &OwnCopy) -> Access {
    let mut read = as_access(l, &access_of(own), own.offset);
    let copied: Vec<String> = own.copied.iter().map(|c| format!("{c:#x}")).collect();
    read.rest.insert(OWN.into(), json!(copied));
    // A piece of a copy made through the pointer is another read.
    read.rest.remove(PIECE);
    read
}

/// The read `own` is, but for whose bytes it reads.
fn access_of(own: &OwnCopy) -> reach::Access {
    reach::Access {
        offset: own.offset,
        width: own.width,
        access: Direction::Read,
        at: own.at,
        function: own.function,
        fill: None,
        steps: Vec::new(),
        through: own.through.clone(),
    }
}

/// Every access of the structure's bytes: through the pointer, and to the library's own copy.
fn every_access(argument: &Argument) -> impl Iterator<Item = reach::Access> + '_ {
    let own = argument.own_copy.iter().map(access_of);
    argument.accesses.iter().cloned().chain(own)
}

/// Whether `run`, a run's access, is of the instruction and the kind of `a`.
fn same_instruction(run: &Access, a: &reach::Access) -> bool {
    run.access == word(a.access)
        && run.at.as_deref().and_then(crate::names::parse_address) == Some(a.at)
}

/// Whether `a` may be at `offset`: exactly there, or a multiple of one of its steps away.
fn may_be_at(a: &reach::Access, offset: i64) -> bool {
    let apart = offset.abs_diff(a.offset);
    apart == 0 || a.steps.iter().any(|s| *s > 0 && apart.is_multiple_of(*s))
}

/// Where in a structure of `size` bytes `a` is, when that is known.
fn place(a: &reach::Access, size: Option<u64>) -> Option<i64> {
    let Some(first) = a.steps.first() else {
        return Some(a.offset);
    };
    let size = size.filter(|s| *s > 0 && a.steps.iter().all(|step| step >= s))?;
    let at = |step: u64| a.offset.rem_euclid(i64::try_from(step).ok()?).into();
    let offset: Option<i64> = at(*first);
    let offset = offset?;
    let nearest = i64::try_from(*first).ok()?;
    let in_reach = a.offset < i64::try_from(size).ok()? && a.offset >= -nearest;
    (in_reach && a.steps.iter().all(|s| at(*s) == Some(offset))).then_some(offset)
}

/// Every access through a layout that says where one of its fields may be: a run's, then those only
/// the code was read making. `size` places an element's ([`place`]); one that ends past it is no
/// access of a structure that long.
pub fn accesses(record: &Structure, size: Option<u64>) -> Vec<Access> {
    let mut out = record.accesses.clone();
    let Some(l) = laid(record) else {
        return out;
    };
    for run in &mut out {
        let same = l
            .argument
            .accesses
            .iter()
            .filter(|a| same_instruction(run, a) && may_be_at(a, run.offset));
        if let Some(fill) = same.filter_map(|a| a.fill).next() {
            run.rest.entry("fill").or_insert_with(|| json!(fill));
        }
    }
    let runs = out.len();
    let through = l.argument.accesses.iter().filter_map(|a| {
        let offset = place(a, size)?;
        Some((a.clone(), as_access(&l, a, offset)))
    });
    let own = l.argument.own_copy.iter();
    let own = own.map(|o| (access_of(o), as_own_access(&l, o)));
    for (a, read) in through.chain(own) {
        let known = |x: &Access| {
            (x.offset, x.width, &x.access, &x.at)
                == (read.offset, read.width, &read.access, &read.at)
        };
        let inside = size.is_none_or(|s| read.end().is_none_or(|e| e <= s));
        if inside
            && !out[..runs]
                .iter()
                .any(|run| same_instruction(run, &a) && run.offset == read.offset)
            && !out[runs..].iter().any(known)
        {
            out.push(read);
        }
    }
    out
}

/// The accesses of an array inside the structure, or at an index the reading cannot place in one of
/// `size` bytes: shown, and evidence of no field.
pub fn unplaced(record: &Structure, size: Option<u64>) -> Vec<Access> {
    let Some(l) = laid(record) else {
        return Vec::new();
    };
    l.argument
        .accesses
        .iter()
        .filter(|a| place(a, size).is_none())
        .map(|a| as_access(&l, a, a.offset))
        .collect()
}

/// What of the pointer was not followed, the imports it is handed to last: empty where every use of
/// it was ([`Argument::is_whole`]). ⚠ Empty as well where the reading does not list the argument, and
/// then nothing was followed: only [`laid`] tells the two apart.
pub fn lost(record: &Structure) -> Vec<String> {
    laid(record).map_or_else(Vec::new, |l| not_followed(&l.argument))
}

fn not_followed(argument: &Argument) -> Vec<String> {
    let handed: BTreeSet<String> = argument
        .handed
        .iter()
        .map(|h| {
            let library = h
                .library
                .as_deref()
                .map_or(String::new(), |l| format!("{l}:"));
            format!("handed to the import {library}{}", h.nid)
        })
        .collect();
    argument.lost.iter().cloned().chain(handed).collect()
}

/// What a size of the reading rests on, under [`READ`] of its [`Extent`].
const WRITES: &str = "writes";
const COPY: &str = "copy";
const LENGTH: &str = "length";

fn read_extent(l: Laid, bytes: u64, by: Value) -> Extent {
    Extent {
        bytes,
        basis: Basis {
            method: Some(l.method),
            assumes: Some(l.assumes),
            source: None,
            task: Some(l.task),
        },
        console: None,
        rest: Map::from_iter([(READ.to_string(), by)]),
    }
}

/// How far the writes of `record`'s reading go, where the pointer was followed completely and to exact
/// offsets from it on. That nothing reached further is [`by_reading`]'s to hold.
fn written_size(record: &Structure) -> Option<Extent> {
    let l = laid(record)?;
    let exact = |a: &reach::Access| a.steps.is_empty() && a.offset >= 0;
    if !l.argument.is_whole() || !l.argument.accesses.iter().all(exact) {
        return None;
    }
    let written = l.argument.accesses.iter();
    let written = written.filter(|a| a.access == Direction::Write);
    let ends =
        written.filter_map(|a| u64::try_from(a.offset.saturating_add_unsigned(a.width)).ok());
    let writes = ends.max().unwrap_or(0);
    (writes > 0).then(|| read_extent(l, writes, json!({"by": WRITES})))
}

/// The copies the library makes of the whole of what the pointer points at, as the code shows it:
/// from the pointer on, by a string instruction or by moves of two pieces or more. ⚠ One piece is
/// what a compiler makes of an array the structure begins with, and a call of memcpy may copy
/// one: neither says how long the structure is.
fn whole_copies(argument: &Argument) -> impl Iterator<Item = &Copied> {
    argument.copies.iter().filter(|c| {
        let pieces = match c.by {
            By::Moves => c.at.len() > 1,
            By::String => true,
            By::Import => false,
        };
        c.offset == 0 && c.steps.is_empty() && c.access == Direction::Read && pieces
    })
}

/// Where a copy was read: `through` calls, in the function that has it.
fn copied_at(c: &Copied) -> String {
    let at: Vec<String> = c.at.iter().map(|a| format!("{a:#x}")).collect();
    let through: Vec<String> = c.through.iter().map(|a| format!("{a:#x}")).collect();
    place_said(&at.join(", "), &format!("{:#x}", c.function), &through)
}

/// The size the copies of the layouts `records`, one structure, give: how many bytes the library
/// copies of it as one object. `None` where it copies none. Refused, with why, where two copies
/// differ or an access of a run or of a reading goes past them. It does not ask that the pointer
/// was followed completely.
fn copied_size(records: &[(&str, Structure)]) -> Option<Result<(usize, Extent), String>> {
    let read: Vec<(usize, Laid)> = records
        .iter()
        .enumerate()
        .filter_map(|(i, (_, r))| Some((i, laid(r)?)))
        .collect();
    let copies: Vec<(usize, &Copied)> = read
        .iter()
        .flat_map(|(i, l)| whole_copies(&l.argument).map(move |c| (*i, c)))
        .collect();
    let (first, copy) = *copies.first()?;
    let copies_it = |c: &Copied| {
        format!(
            "the library copies {:#x} bytes of it, {}",
            c.bytes,
            copied_at(c)
        )
    };
    if let Some((_, other)) = copies.iter().find(|(_, c)| c.bytes != copy.bytes) {
        return Some(Err(format!(
            "{}, and {:#x} bytes, {}: two copies of different length say no size",
            copies_it(copy),
            other.bytes,
            copied_at(other)
        )));
    }
    let outside = |offset: i64, width: u64| {
        offset < 0
            || offset.saturating_add_unsigned(width) > copy.bytes.try_into().unwrap_or(i64::MAX)
    };
    let runs = records.iter().flat_map(|(_, r)| &r.accesses);
    let run = runs
        .filter(|a| outside(a.offset, a.width))
        .map(|a| {
            (
                a.offset,
                a.width,
                a.at.clone().unwrap_or_else(|| "?".into()),
            )
        })
        .next();
    let past = run.or_else(|| {
        let accesses = read.iter().flat_map(|(_, l)| every_access(&l.argument));
        accesses
            // An element of an array of the structure is where it is in the structure.
            .map(|a| (place(&a, Some(copy.bytes)).unwrap_or(a.offset), a))
            .find(|(offset, a)| outside(*offset, a.width))
            .map(|(offset, a)| (offset, a.width, format!("{:#x}", a.at)))
    });
    if let Some((offset, width, at)) = past {
        return Some(Err(format!(
            "{}, and the access at {at} is of {width} bytes at {offset:+}, outside them: that copy is \
             not of the whole",
            copies_it(copy)
        )));
    }
    let l = read.iter().find(|(i, _)| *i == first)?.1.clone();
    let lost: BTreeSet<String> = read
        .iter()
        .flat_map(|(_, l)| not_followed(&l.argument))
        .collect();
    let by = json!({"by": COPY, "at": copied_at(copy), "lost": lost});
    Some(Ok((first, read_extent(l, copy.bytes, by))))
}

/// Every copy the code was read making of what the layout lays out, or onto it, for its reader.
/// Whether it says the size is [`largest`]'s.
pub fn copies(record: &Structure) -> Vec<String> {
    let argument = laid(record).map(|l| l.argument);
    let copies = argument.iter().flat_map(|a| &a.copies);
    copies
        .map(|c| {
            let of = match c.access {
                Direction::Read => "of it",
                Direction::Write => "to it",
            };
            let mut from = match c.offset {
                0 => String::new(),
                offset => format!(" from {offset:+#x} on"),
            };
            if !c.steps.is_empty() {
                let steps: Vec<String> = c.steps.iter().map(|s| format!("{s:#x}")).collect();
                from += &format!(", and any multiple of {} further", steps.join(" or "));
            }
            let by = match c.by {
                By::Import => ", by a call of memcpy or memmove",
                By::Moves | By::String => "",
            };
            format!(
                "the library copies {:#x} bytes {of}{from}{by}, {}",
                c.bytes,
                copied_at(c)
            )
        })
        .collect()
}

/// Why the copies the library makes of what `keys` lay out, one structure, give no size; `None`
/// where it makes none, or they give one.
pub fn copies_refused(records: &[(&str, Structure)]) -> Option<String> {
    copied_size(records)?.err()
}

/// The part of a structure's entry a source of a cited length backs.
pub const SIZE: &str = "size";

/// The sources of `entry`, a structure of names/, that give its size: each a reading of the
/// instruction that sets the length the library hands on with the pointer.
pub fn size_sources(entry: &Value) -> Vec<&Value> {
    let sources = entry["sources"].as_array().into_iter().flatten();
    let gives = |s: &&Value| {
        let parts = s["for"].as_array().into_iter().flatten();
        parts.into_iter().any(|p| p == SIZE)
    };
    sources.filter(gives).collect()
}

/// A length as a sentence has it: the number, its instruction, and the call.
fn length_said(l: &Length) -> String {
    let set: Vec<String> = l.set.iter().map(|a| format!("{a:#x}")).collect();
    let data = l.data.map_or_else(String::new, |d| {
        format!(", from the constant data at {d:#x}")
    });
    let through: Vec<String> = l.through.iter().map(|a| format!("{a:#x}")).collect();
    let calls = match through.as_slice() {
        [] => String::new(),
        all => format!(", through the call at {}", all.join(" and ")),
    };
    format!(
        "{:#x} (set at {}{data}), in a pair whose address is in an argument register at the call at {:#x} \
         (fn_{:x}){calls}",
        l.bytes,
        set.join(" and "),
        l.at,
        l.function
    )
}

/// Every constant number the code was read handing on together with the pointer of a layout, for its
/// reader. None of them is a size by itself.
pub fn lengths(record: &Structure) -> Vec<String> {
    said_of_lengths(record, |_| true)
}

/// Those of [`lengths`] that a reading may cite for the structure's size: of the pointer itself.
pub fn citable_lengths(record: &Structure) -> Vec<String> {
    said_of_lengths(record, |l| l.offset == 0)
}

fn said_of_lengths(record: &Structure, of: impl Fn(&Length) -> bool) -> Vec<String> {
    let argument = laid(record).map(|l| l.argument);
    let lengths = argument.iter().flat_map(|a| &a.lengths);
    lengths
        .filter(|l| of(l))
        .map(|l| {
            let of = match l.offset {
                0 => "the pointer".to_string(),
                offset => format!("the pointer {offset:+#x}"),
            };
            format!(
                "the library hands on {of} together with the number {}; what the number means the \
                 code does not say, and it gives no size unless a reading cited for the size says \
                 it is the length",
                length_said(l)
            )
        })
        .collect()
}

/// The size `source`, one of [`size_sources`], gives the structure bound to `records`, and whose
/// layout it was read of. Refused, with why, where the code hands on no constant set at the cited
/// instruction with that pointer, or where what is known of the structure says another size.
fn cited_length(records: &[(&str, Structure)], source: &Value) -> Result<(usize, Extent), String> {
    let cited = source["at"].as_str().unwrap_or("?");
    let at = crate::names::parse_address(cited);
    let image = source["image"].as_str().unwrap_or("?");
    let read: Vec<(usize, Laid)> = records
        .iter()
        .enumerate()
        .filter_map(|(i, (_, r))| Some((i, laid(r)?)))
        .collect();
    if source.get("corpus").is_some() || !read.iter().any(|(_, l)| l.image == image) {
        return Err(format!(
            "the size cites {image}, and the code read of this structure is {}",
            match read.first() {
                Some((_, l)) => format!("{}'s", l.image),
                None => "none (`atlas-cli measure --kind reach` reads it)".to_string(),
            }
        ));
    }
    let all = || {
        let lengths = read
            .iter()
            .map(|(i, l)| (*i, l, l.argument.lengths.as_slice()));
        lengths.flat_map(|(i, l, of)| of.iter().map(move |length| (i, l, length)))
    };
    let here = || all().filter(|(_, _, l)| at.is_some_and(|at| l.set.contains(&at)));
    let Some((i, l, length)) = here().find(|(_, _, l)| l.offset == 0) else {
        if let Some((_, _, other)) = here().next() {
            return Err(format!(
                "the number set at {cited} goes with the pointer {:+#x}, not with the start of \
                 the structure",
                other.offset
            ));
        }
        let others: BTreeSet<String> = all()
            .filter(|(_, _, l)| l.offset == 0)
            .map(|(_, _, l)| length_said(l))
            .collect();
        return Err(format!(
            "the code was read handing on no constant number set at {cited} together with this \
             pointer: the two must be the halves of one pair whose address a call is given. {}",
            if others.is_empty() {
                "None goes with it".to_string()
            } else {
                let others: Vec<String> = others.into_iter().collect();
                format!("What goes with it: {}", others.join("; "))
            }
        ));
    };
    let bytes = length.bytes;
    // Wherever it is set: a structure has one length.
    if let Some((_, _, other)) = all().find(|(_, _, l)| l.offset == 0 && l.bytes != bytes) {
        return Err(format!(
            "two numbers are handed on with this pointer, and at most one is its length: {}; and {}",
            length_said(length),
            length_said(other)
        ));
    }
    if let Some(why) = says_another(records, bytes) {
        return Err(format!(
            "the library hands on {bytes:#x} bytes with the pointer, set at {cited}, and {why}"
        ));
    }
    let who = match source["model"].as_str() {
        Some(model) => format!("the reading of {model}"),
        None => "a person's reading".to_string(),
    };
    let by = json!({
        "by": LENGTH,
        "at": place_said(cited, &format!("{:#x}", length.function), &[]),
        "said": length_said(length),
        "who": who,
    });
    let mut extent = read_extent(l.clone(), bytes, by);
    // The rule of the size, not the reading of the code it rests on.
    extent.basis.task = Some("atl-107.95".into());
    Ok((i, extent))
}

/// What is known of the structure bound to `records` that no structure of `bytes` bytes has: an
/// access or a copy past them, a number handed on with an address in it that goes past them, a
/// longer extent, or another size a console or a copy shows.
fn says_another(records: &[(&str, Structure)], bytes: u64) -> Option<String> {
    for (key, record) in records {
        let extents = [
            ("write extent", &record.write_extent),
            ("access extent", &record.access_extent),
        ];
        for (what, extent) in extents {
            let Some(extent) = extent.as_ref() else {
                continue;
            };
            let exact = extent.console.is_some() && extent.bytes != bytes;
            if exact || extent.bytes > bytes {
                let what = if extent.console.is_some() {
                    "a console's size"
                } else {
                    what
                };
                return Some(format!("{what} of {key} is {:#x} bytes", extent.bytes));
            }
        }
    }
    let past = |offset: i64, width: u64| {
        offset < 0 || offset.saturating_add_unsigned(width) > bytes.try_into().unwrap_or(i64::MAX)
    };
    let runs = records.iter().flat_map(|(_, r)| {
        let at = |a: &Access| a.at.clone().unwrap_or_else(|| "?".into());
        r.accesses.iter().map(move |a| (a.offset, a.width, at(a)))
    });
    let read: Vec<Argument> = records
        .iter()
        .filter_map(|(_, r)| Some(laid(r)?.argument))
        .collect();
    let accesses = read.iter().flat_map(every_access).map(|a| {
        let offset = place(&a, Some(bytes)).unwrap_or(a.offset);
        (offset, a.width, format!("{:#x}", a.at))
    });
    if let Some((offset, width, at)) = runs.chain(accesses).find(|(o, w, _)| past(*o, *w)) {
        return Some(format!(
            "the access at {at} is of {width} bytes at {offset:+}, outside them"
        ));
    }
    // Of one at an index the accesses said it.
    let mut copies = (read.iter().flat_map(|a| &a.copies)).filter(|c| c.steps.is_empty());
    if let Some(c) = copies.find(|c| past(c.offset, c.bytes)) {
        return Some(format!(
            "a copy of {:#x} bytes from {:+#x} on goes past them, {}",
            c.bytes,
            c.offset,
            copied_at(c)
        ));
    }
    // A header and a body handed on one after the other, or the elements of an array.
    let mut lengths = read.iter().flat_map(|a| &a.lengths);
    if let Some(l) = lengths.find(|l| past(l.offset, l.bytes)) {
        return Some(format!(
            "with the pointer {:+#x} it hands on a number that goes past them: {}",
            l.offset,
            length_said(l)
        ));
    }
    match copied_size(records) {
        Some(Ok((_, copy))) if copy.bytes != bytes => Some(format!(
            "it copies {:#x} bytes as the whole structure",
            copy.bytes
        )),
        Some(Err(why)) => Some(why),
        _ => None,
    }
}

/// The size the sources of `entry` give by a length the library hands on with the pointer
/// ([`size_sources`]); `None` where it has none. Refused where one of them gives none. Two that are
/// not refused give one size: the code hands on no other number.
pub fn cited_size(
    entry: &Value,
    records: &[(&str, Structure)],
) -> Option<Result<(usize, Extent), String>> {
    let mut out: Option<(usize, Extent)> = None;
    for source in size_sources(entry) {
        match cited_length(records, source) {
            Ok(of) => out = out.or(Some(of)),
            Err(why) => return Some(Err(why)),
        }
    }
    out.map(Ok)
}

/// Whether `extent` is a length a source of the entry cites ([`cited_size`]).
pub fn is_cited(extent: &Extent) -> bool {
    extent.rest.get("read").is_some_and(|r| r["by"] == LENGTH)
}

/// Whether the size `entry` is laid out by is a length it cites, and no run or reading gives as
/// much ([`settle`]).
pub fn is_sized_by_citation(entry: &Value, measured: &Value, sizes: &impl TypeSizes) -> bool {
    let bound = bound(entry, measured, sizes).unwrap_or_default();
    let mut extents = bound.iter().filter_map(|(_, r)| r.write_extent.as_ref());
    extents.any(is_cited)
}

/// Whether `extent` is a reading's ([`settle`]), not a run's.
pub fn is_read(extent: &Extent) -> bool {
    extent.rest.contains_key(READ)
}

/// The reading that may give a structure bound to `records` its size, and whose it is: the largest,
/// where nothing any run or reading of them did reaches past it. None beside a console's exact size.
fn by_reading(records: &[(&str, Structure)]) -> Option<(usize, Extent)> {
    let console = |r: &Structure| r.write_extent.as_ref().is_some_and(|e| e.console.is_some());
    if records.iter().any(|(_, r)| console(r)) {
        return None;
    }
    if records
        .iter()
        .any(|(_, r)| r.kind.as_deref() == Some("below_pointer"))
    {
        return None;
    }
    let written = records
        .iter()
        .enumerate()
        .filter_map(|(i, (_, r))| Some((i, written_size(r)?)));
    let (i, extent) = written
        .chain(copied_size(records).and_then(Result::ok))
        .max_by_key(|(i, e)| (e.bytes, std::cmp::Reverse(*i)))?;
    let reached = records.iter().flat_map(|(_, r)| {
        let runs = r.accesses.iter().filter_map(Access::end);
        let extents = [&r.write_extent, &r.access_extent];
        let extents = extents.into_iter().flatten().map(|e| e.bytes);
        let read = laid(r).into_iter();
        let read = read.flat_map(|l| every_access(&l.argument).collect::<Vec<_>>());
        let reading = read.filter_map(|a| {
            // An index that is no element's of the structure starts where it says.
            let at = place(&a, Some(extent.bytes)).unwrap_or(a.offset);
            u64::try_from(at.saturating_add_unsigned(a.width)).ok()
        });
        runs.chain(extents).chain(reading).collect::<Vec<_>>()
    });
    (reached.max().unwrap_or(0) <= extent.bytes).then_some((i, extent))
}

/// The layouts an entry binds as names/ is held to them: every access of each
/// ([`accesses`]), and, where the reading gives the size, it as the write extent of the layout read
/// that far. Both the runs' size and a larger reading are valid, and `end`, how far the entry's
/// fields go, says which one it was laid out by; without fields the runs' where there is one. A
/// length `entry` cites is the size of one laid out by it ([`cited_size`]), and of nothing else.
pub fn settle(entry: &Value, records: &mut [(&str, Structure)], end: Option<u64>) {
    let Ok(size) = settle_size(entry, records, end) else {
        // The runs disagree with each other: that is said, and nothing is laid over it.
        return;
    };
    for (_, record) in records {
        record.accesses = accesses(record, size);
    }
}

/// The part of [`settle`] that gives the size; `Err` where the bound layouts disagree on it.
fn settle_size(
    entry: &Value,
    records: &mut [(&str, Structure)],
    end: Option<u64>,
) -> Result<Option<u64>, Vec<String>> {
    let runs = {
        let records: Vec<(&str, &Structure)> = records.iter().map(|(k, r)| (*k, r)).collect();
        crate::names::bound_size(&records)?.map(|(bytes, _)| bytes)
    };
    let mut size = runs;
    if let Some((i, extent)) = by_reading(records) {
        if runs.is_none_or(|run| extent.bytes > run && end.is_some_and(|end| end > run)) {
            size = Some(extent.bytes);
            records[i].1.write_extent = Some(extent);
        }
    }
    if let Some(Ok((i, extent))) = cited_size(entry, records) {
        // A run or a reading that gives as much stands: it says more than a number does.
        if size.is_none_or(|s| extent.bytes > s && end.is_some_and(|end| end > s)) {
            size = Some(extent.bytes);
            records[i].1.write_extent = Some(extent);
        }
    }
    Ok(size)
}

/// How far the fields of `entry` go, by the last of them; `None` without fields, or where its type
/// has no size `sizes` knows.
pub fn fields_end(entry: &Value, sizes: &impl TypeSizes) -> Option<u64> {
    let last = entry["fields"].as_array()?.last()?;
    last["offset"]
        .as_u64()?
        .checked_add(type_size(last["type"].as_str()?, sizes)?)
}

/// The layouts `entry` binds over `measured`, settled ([`settle`]); `None` where one of them is not
/// measured.
pub fn bound<'e>(
    entry: &'e Value,
    measured: &Value,
    sizes: &impl TypeSizes,
) -> Option<Vec<(&'e str, Structure)>> {
    let mut records: Vec<(&str, Structure)> = crate::names::bound_keys(entry)
        .into_iter()
        .map(|k| {
            let record = measured["structures"].get(k).filter(|r| r.is_object())?;
            Some((k, record.structure().into_owned()))
        })
        .collect::<Option<_>>()?;
    settle(entry, &mut records, fields_end(entry, sizes));
    Some(records)
}

/// The largest size a structure bound to `keys` alone may be laid out with, and what it rests on
/// where only the reading gives it ([`size_said`]): what a structure begins as before it has a
/// field. A length only an entry's source gives is no such size ([`largest_of`]).
pub fn largest(keys: &[&str], measured: &Value) -> Option<(u64, Option<String>)> {
    largest_of(&Value::Null, keys, measured)
}

/// [`largest`] of what `entry` binds to `keys`, by a length it cites as well ([`cited_size`]).
pub fn largest_of(entry: &Value, keys: &[&str], measured: &Value) -> Option<(u64, Option<String>)> {
    let mut records: Vec<(&str, Structure)> = keys
        .iter()
        .map(|k| {
            let record = measured["structures"].get(*k).filter(|r| r.is_object())?;
            Some((*k, record.structure().into_owned()))
        })
        .collect::<Option<_>>()?;
    let bytes = settle_size(entry, &mut records, Some(u64::MAX)).ok()??;
    let mut extents = records.iter().filter_map(|(_, r)| r.write_extent.as_ref());
    let read = extents.find(|e| e.bytes == bytes && is_read(e));
    Some((bytes, read.and_then(size_said)))
}

/// Every instruction of a layout's run the reading has at no offset the run saw it at, as the
/// structure's key and a sentence. Neither is taken over the other.
pub fn contradictions(measured: &Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (key, record) in measured["structures"].as_object().into_iter().flatten() {
        if !record[KEY].is_object() {
            continue;
        }
        let record = record.structure();
        let Some(l) = laid(&record) else {
            out.push((key.clone(), "its reading does not read as its model".into()));
            continue;
        };
        for run in &record.accesses {
            let read: Vec<reach::Access> = every_access(&l.argument)
                .filter(|a| same_instruction(run, a))
                .collect();
            if read.is_empty() || read.iter().any(|a| may_be_at(a, run.offset)) {
                continue;
            }
            let at: BTreeMap<i64, ()> = read.iter().map(|a| (a.offset, ())).collect();
            let at: Vec<String> = at.keys().map(|o| format!("{o:+}")).collect();
            out.push((
                key.clone(),
                format!(
                    "a run saw the {} at {} at {:+}, and the code was read making it at {}",
                    run.access,
                    run.at.as_deref().unwrap_or("?"),
                    run.offset,
                    at.join(", ")
                ),
            ));
        }
    }
    out
}

/// The most instructions of a copy a sentence names; the reach file has them all.
const SHOWN: usize = 6;

/// The place `at` in the code of `function`, reached `through` calls, for a reader.
fn place_said(at: &str, function: &str, through: &[String]) -> String {
    let function = function.strip_prefix("0x").unwrap_or(function);
    let through = match through {
        [] => String::new(),
        [one] => format!(", through the call at {one}"),
        [before @ .., last] => format!(", through the calls at {} and {last}", before.join(", ")),
    };
    format!("read in the code at {at} (fn_{function}){through}")
}

/// What an access rests on where only the code was read making it, for its reader: at which
/// instruction, in which function and through which calls. `None` for a run's.
pub fn said(access: &Access) -> Option<String> {
    let function = access.rest.get("function").and_then(Value::as_str)?;
    if access.evidence.as_deref() != Some(READ) {
        return None;
    }
    let calls: Vec<String> = access
        .rest
        .get("through")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|c| Some(c.as_str()?.to_string()))
        .collect();
    let steps: Vec<String> = access
        .rest
        .get("steps")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
        .map(|s| format!("{s:#x}"))
        .collect();
    let steps = match steps.is_empty() {
        true => String::new(),
        false => format!(", in steps of {} bytes", steps.join(" or ")),
    };
    let piece = match access.rest.contains_key(PIECE) {
        true => ", a piece of a copy, which begins no field",
        false => "",
    };
    let own = access.rest.get(OWN).map_or_else(String::new, |copied| {
        let copied: Vec<&str> = copied
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let copied = match copied.as_slice() {
            [] => "?".to_string(),
            [one] => one.to_string(),
            [all @ .., last] if all.len() < SHOWN => format!("{} and {last}", all.join(", ")),
            all => format!(
                "{} and {} other instructions",
                all[..SHOWN].join(", "),
                all.len() - SHOWN
            ),
        };
        format!(", of the library's own copy of the structure, copied at {copied}")
    });
    let way = match own.is_empty() {
        true => "",
        false => ", and it may be on a way that no run takes",
    };
    Some(format!(
        "{}{steps}{piece}{own}; no run saw it{way}",
        place_said(access.at.as_deref().unwrap_or("?"), function, &calls)
    ))
}

/// What a size rests on where only the reading gave it, for its reader; `None` for a run's.
pub fn size_said(extent: &Extent) -> Option<String> {
    let by = extent.rest.get(READ)?;
    let bytes = extent.bytes;
    if by["by"] == LENGTH {
        let word = |key: &str| by[key].as_str().unwrap_or("?");
        return Some(format!(
            "{bytes} bytes: the library hands on {bytes:#x} bytes with the pointer: {}. That the \
             number is the length is {}, at {}; no run measured it",
            word("said"),
            word("who"),
            word("at")
                .strip_prefix("read in the code at ")
                .unwrap_or("?"),
        ));
    }
    Some(match by["at"].as_str() {
        Some(at) if by["by"] == COPY => {
            let lost: Vec<&str> = by["lost"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            let longer = match lost.is_empty() {
                true => String::new(),
                false => format!(
                    "; the pointer was not followed completely ({}), so the structure may be longer",
                    lost.join(", ")
                ),
            };
            format!(
                "at least {bytes} bytes: the library copies {bytes:#x} bytes, {at}{longer}; no run \
                 measured it"
            )
        }
        _ => format!("at least {bytes} bytes, by the writes read in the code; no run measured it"),
    })
}
