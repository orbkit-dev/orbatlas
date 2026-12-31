// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The structure entries held to the layouts they bind: every field begins where an access
//! began, and every byte of it was touched (ps4-abi decision-21, decision-22).

use super::*;
use crate::begins::{begins, Begins};
use atlas_format::hardware::{console_input, console_ranges};

pub(super) fn check_structures(
    f: &mut Faults,
    names: &Map<String, Value>,
    measured: &Value,
    headers: &dyn HeaderMembers,
) {
    for fault in crate::structure_id::check(names) {
        f.add(fault.at, fault.code, fault.message);
    }
    // decision-24: a field may spell a constant set, sized by its base; a structure by value in a
    // field is not sized here.
    let sets = constant_set_sizes(names);
    let mut seen = BTreeSet::new();
    // A layout is one structure: the entry that bound each key first.
    let mut bound: BTreeMap<&str, &str> = BTreeMap::new();
    for (i, entry) in items(names, "structures").iter().enumerate() {
        let name = entry["structure"].as_str().unwrap_or("?");
        for key in bound_keys(entry).into_iter().collect::<BTreeSet<_>>() {
            if let Some(first) = bound.insert(key, name) {
                f.add(
                    format!("structures[{i}].measured"),
                    "layout-bound-twice",
                    format!(
                        "{key} is bound to {first} and to {name}: a layout is one structure. \
                         Bind both keys to one entry (decision-22)"
                    ),
                );
            }
        }
    }
    for (i, entry) in items(names, "structures").iter().enumerate() {
        let (Some(entry), Some(name)) = (
            entry.as_object(),
            entry.get("structure").and_then(Value::as_str),
        ) else {
            f.add(
                format!("structures[{i}]"),
                "bad-entry",
                "a structure entry begins `- structure: \"<name>\"`",
            );
            continue;
        };
        let at = format!("structures.{name}");
        f.unknown_keys(&at, entry, STRUCTURE_KEYS, "a structure entry");
        if !seen.insert(name) {
            f.add(&at, "duplicate", format!("{name} is named twice"));
        }
        if !is_ident(name) {
            f.add(&at, "bad-name", format!("{name:?} is not a C identifier"));
        }
        if entry.get("opaque") == Some(&Value::Bool(true)) {
            // The honest output for a layout nobody measured: a forward declaration.
            if entry.contains_key("fields") {
                f.add(
                    format!("{at}.fields"),
                    "opaque-with-fields",
                    "an opaque structure has no fields: that is what makes it opaque",
                );
            }
            if !crate::reach::size_sources(&items(names, "structures")[i]).is_empty() {
                f.add(
                    format!("{at}.sources"),
                    "opaque-with-a-size",
                    "an opaque structure has no size, so no source gives it one",
                );
            }
            continue;
        }
        if entry.get("unmeasured") == Some(&Value::Bool(true)) {
            f.add(
                &at,
                "unmeasured-structure",
                "a structure is not `unmeasured: true`. A layout nobody measured is `opaque: \
                 true`, which generates a forward declaration, because a struct emitted as \
                 complete with invented fields is the one mistake that corrupts a consumer's memory",
            );
            continue;
        }
        // ps4-abi decision-22: one key, or a list of distinct keys, every one of them measured.
        let keys = keys_of(entry.get("measured"));
        let shaped = match entry.get("measured") {
            Some(Value::String(_)) => true,
            Some(Value::Array(list)) => {
                !list.is_empty()
                    && list.len() == keys.len()
                    && keys.iter().collect::<BTreeSet<_>>().len() == keys.len()
            }
            _ => false,
        };
        if !shaped {
            f.add(
                format!("{at}.measured"),
                "bad-measured",
                format!(
                    "{} is neither a measured key nor a list of distinct ones (decision-22)",
                    entry.get("measured").unwrap_or(&Value::Null)
                ),
            );
            continue;
        }
        let mut records = Vec::new();
        for key in keys {
            let Some(record) = measured["structures"]
                .get(key)
                .filter(|r| r.is_object())
                .map(|r| r.structure().into_owned())
            else {
                f.add(
                    format!("{at}.measured"),
                    "unknown-measured-key",
                    format!(
                        "{key:?} is in no measured structure of this library. The key is where a \
                         layout was observed, `<library>:<nid>:arg<N>`, or what a function returns, \
                         `<library>:<nid>:ret`; a name has no place in it"
                    ),
                );
                continue;
            };
            // ps4-abi ABI-17: what a pointer accessed below itself points to does not begin at the
            // pointer. A layout declared over it compiles and means nothing.
            if record.kind.as_deref() == Some("below_pointer") {
                f.add(
                    format!("{at}.measured"),
                    "below-pointer-record",
                    format!(
                        "{key}: this argument was accessed below the pointer, so what it points to \
                         does not begin there: a stack top or an interior pointer. No structure \
                         may be declared over it; an opaque declaration is the honest one"
                    ),
                );
                continue;
            }
            records.push((key, record));
        }
        if records.len() == keys_of(entry.get("measured")).len() {
            // The reading of the code counts as a run does, and may give the size (atl-107.87).
            let whole = &items(names, "structures")[i];
            let end = crate::reach::fields_end(whole, &sets);
            let copies = crate::reach::copies_refused(&records);
            held_to_a_length(f, &at, whole, &records, end);
            crate::reach::settle(whole, &mut records, end);
            let records: Vec<(&str, &Structure)> = records.iter().map(|(k, r)| (*k, r)).collect();
            if let (Ok(None), Some(why)) = (bound_size(&records), copies) {
                f.add(&at, "copies-give-no-size", why);
            }
            check_fields(f, &at, entry, &records, headers, &sets);
        }
    }
}

/// The sources that give the structure's size (atl-107.95): the code hands on the length they cite
/// with the pointer, nothing says another size, and the fields end there.
fn held_to_a_length(
    f: &mut Faults,
    at: &str,
    entry: &Value,
    records: &[(&str, Structure)],
    end: Option<u64>,
) {
    match crate::reach::cited_size(entry, records) {
        Some(Err(why)) => f.add(format!("{at}.sources"), "length-gives-no-size", why),
        Some(Ok((_, extent))) if end.is_some_and(|end| end != extent.bytes) => f.add(
            format!("{at}.sources"),
            "size-not-the-length",
            format!(
                "the source of the size cites a length of {} bytes, and the fields end at {}",
                extent.bytes,
                end.unwrap_or(0)
            ),
        ),
        _ => {}
    }
}

pub(super) fn check_fields(
    f: &mut Faults,
    at: &str,
    entry: &Map<String, Value>,
    records: &[(&str, &Structure)],
    headers: &dyn HeaderMembers,
    sets: &Sizes,
) {
    let Some(fields) = entry
        .get("fields")
        .and_then(Value::as_array)
        .filter(|v| !v.is_empty())
    else {
        f.add(
            format!("{at}.fields"),
            "bad-entry",
            "a structure that is not opaque has fields. If nothing is known, say `opaque: true`",
        );
        return;
    };
    let Some(measured_size) = measured_size(f, at, records) else {
        return;
    };
    let spans = field_spans(fields, sets);
    let reached = reached(f, at, records, measured_size, spans);
    let none = sets;
    let mut end = 0u64;
    // The alignment of each field that has one, with its name and its size.
    let mut aligned: Vec<(u64, String, u64)> = Vec::new();
    for (i, field) in fields.iter().enumerate() {
        let here = format!("{at}.fields[{i}]");
        let Some(field) = field.as_object() else {
            f.add(
                &here,
                "bad-entry",
                "a field is {\"offset\": ..., \"name\": ..., \"type\": ...}",
            );
            continue;
        };
        f.unknown_keys(&here, field, FIELD_KEYS, "a field");
        let Some(offset) = field.get("offset").and_then(Value::as_u64) else {
            f.add(
                &here,
                "bad-offset",
                format!(
                    "{} is not an offset",
                    field.get("offset").unwrap_or(&Value::Null)
                ),
            );
            continue;
        };
        let name = field.get("name");
        if !name.and_then(Value::as_str).is_some_and(is_ident) {
            f.add(
                &here,
                "bad-name",
                format!("{} is not a C identifier", name.unwrap_or(&Value::Null)),
            );
        }
        let spelling = field.get("type").and_then(Value::as_str);
        let Some((spelling, size)) = spelling.and_then(|s| Some((s, type_size(s, none)?))) else {
            f.add(
                format!("{here}.type"),
                "unknown-type",
                format!(
                    "{} is not a type this tool can size; an unmeasured run of bytes is uint8_t[N]",
                    field.get("type").unwrap_or(&Value::Null)
                ),
            );
            continue;
        };
        let named = format!("{here} ({})", name.and_then(Value::as_str).unwrap_or("?"));
        let align = atlas_shared::types::type_align(spelling, none).unwrap_or(1);
        aligned.push((align, named.clone(), size));
        match offset.cmp(&end) {
            std::cmp::Ordering::Less => f.add(
                &named,
                "fields-overlap",
                format!("this field begins at {offset} and the one before it ends at {end}"),
            ),
            // ⚠ A gap between two fields is not expressible in C: the compiler puts the next
            // member straight after the one before, and the offsets declared here would be wrong.
            std::cmp::Ordering::Greater => f.add(
                &named,
                "fields-leave-a-gap",
                format!(
                    "this field begins at {offset} and the one before it ends at {end}. A C \
                     structure has no gaps: declare the {} byte(s) between them as uint8_t[N] \
                     filler, which is what they are",
                    offset - end
                ),
            ),
            std::cmp::Ordering::Equal => {}
        }
        let Some(field_end) = offset.checked_add(size).filter(|e| *e <= measured_size) else {
            f.add(
                &named,
                "past-the-measured-extent",
                format!(
                    "this field of {size} bytes begins at {offset}, past the end of the measured \
                     extent of {measured_size} bytes"
                ),
            );
            end = offset.saturating_add(size);
            continue;
        };
        end = field_end;
        // Two rules for a named field: it BEGINS where an access began (ps4-abi decision-21), and every
        // byte of it was TOUCHED by some access. Filler may begin anywhere. An array of `char` may
        // too, but whoever writes one says that text lies there, so it is held to what is known.
        let field = Field {
            named: &named,
            name: name.and_then(Value::as_str),
            sources: field
                .get("sources")
                .and_then(Value::as_array)
                .map_or(&[][..], Vec::as_slice),
            offset,
            end,
            size,
        };
        shown_by_its_runs(f, &field, &reached);
        if !is_filler(spelling) {
            check_named_field(f, &field, &reached, records.len(), headers);
        } else if array(&collapse(spelling)).is_some_and(|(base, _)| base.trim() == "char") {
            held_to_known_values(f, &field, &reached);
        }
    }
    if end != measured_size {
        f.add(
            format!("{at}.fields"),
            "size-differs-from-the-measured-extent",
            format!(
                "the fields declared here cover {end} bytes and the measured extent is \
                 {measured_size}"
            ),
        );
        return;
    }
    let align = aligned.iter().map(|(align, ..)| *align).max().unwrap_or(1);
    if !end.is_multiple_of(align) {
        // A compiler pads the end, and the header's assert of the size would not hold.
        let mut why = format!(
            "a field here is aligned to {align} bytes, so a C structure of these fields is {} \
             bytes long, not {end}",
            end.next_multiple_of(align)
        );
        // A size somebody's reading gives may be the wrong one; a measured one is not.
        let mut extents = records.iter().filter_map(|(_, r)| r.write_extent.as_ref());
        if !extents.any(crate::reach::is_cited) {
            let as_bytes: Vec<String> = aligned
                .iter()
                .filter(|(align, ..)| !end.is_multiple_of(*align))
                .map(|(_, named, size)| format!("{named} as uint8_t[{size}]"))
                .collect();
            why += &format!(
                ". {end} bytes are what was measured, so give {}: bytes are not aligned",
                as_bytes.join(" and ")
            );
        }
        f.add(format!("{at}.fields"), "size-not-aligned", why);
    }
}

/// The size of a structure bound to `records` (ps4-abi decision-22): the largest extent measured, or a
/// console's exact size, every other extent within it; `None`, with the fault, where there is none.
fn measured_size(f: &mut Faults, at: &str, records: &[(&str, &Structure)]) -> Option<u64> {
    match bound_size(records) {
        Ok(Some((size, _))) => Some(size),
        Ok(None) => {
            f.add(
                at,
                "no-measured-size",
                "the measurement of this layout has no extent, so a complete structure cannot be \
                 checked against it. `opaque: true` is the honest declaration until ABI-8 or ABI-9 \
                 measures one",
            );
            None
        }
        Err(wrong) => {
            for why in wrong {
                f.add(
                    format!("{at}.measured"),
                    "bound-extents-disagree",
                    format!("{why}: the layouts bound here are not one structure (decision-22)"),
                );
            }
            None
        }
    }
}

/// What the accesses of every bound layout, and a console's writes, reach of a structure of
/// `size` bytes.
struct Reached<'r> {
    /// Each byte some access or console write touched.
    touched: Vec<bool>,
    /// Where a named field may begin (ps4-abi decision-21), and by what.
    begins: Begins<'r>,
    /// Every access, with the key of its layout.
    accesses: Vec<(&'r str, &'r Access)>,
    /// The structure's fields ([`field_spans`]), which say what is a clear.
    fields: Vec<(u64, u64)>,
    /// Where an input the caller sets at the start ends, 0 where a console saw none.
    input: u64,
}

/// What `records` reach of a structure of `size` bytes, each access past it a fault.
fn reached<'r>(
    f: &mut Faults,
    at: &str,
    records: &[(&'r str, &'r Structure)],
    size: u64,
    fields: Vec<(u64, u64)>,
) -> Reached<'r> {
    let measured_size = size;
    let mut touched = vec![false; usize::try_from(measured_size).unwrap_or(0)];
    // Every bound layout's accesses count, and every one is held to the fields (ps4-abi
    // decision-22).
    let accesses: Vec<(&str, &Access)> = records
        .iter()
        .flat_map(|(key, r)| r.accesses.iter().map(move |a| (*key, a)))
        .collect();
    for (key, access) in &accesses {
        let (Ok(offset), width) = (u64::try_from(access.offset), access.width) else {
            continue;
        };
        if offset.checked_add(width).is_none_or(|e| e > measured_size) {
            f.add(
                format!("{at}.measured"),
                "access-past-the-size",
                format!(
                    "the {width}-byte {} at +{offset} of {key} ends past the structure's \
                     {measured_size} bytes: that layout is not this structure (decision-22)",
                    access.access
                ),
            );
        }
        for byte in offset..offset.saturating_add(width).min(measured_size) {
            if let Some(t) = touched.get_mut(byte as usize) {
                *t = true;
            }
        }
    }
    // A byte a console run saw written is touched too (ps4-abi decision-9), and so is an input the
    // caller sets at the start.
    let input = records.iter().filter_map(|(_, r)| console_input(r));
    let input = input.map(|i| i.bytes).max();
    for (_, record) in records {
        for [start, end] in console_ranges(record) {
            for byte in start..end.min(measured_size) {
                if let Some(t) = touched.get_mut(byte as usize) {
                    *t = true;
                }
            }
        }
    }
    Reached {
        touched,
        begins: begins(records, &fields),
        accesses,
        fields,
        input: input.unwrap_or(0),
    }
}

/// A named field, as [`check_named_field`] holds it.
struct Field<'a> {
    /// Where it is, as a fault names it.
    named: &'a str,
    name: Option<&'a str>,
    sources: &'a [Value],
    offset: u64,
    end: u64,
    size: u64,
}

/// A field whose type a model took from a console's run ([`MODEL_RUN`]) is shown by what is known of
/// that run: the source is a claim of its own, whatever else shows the field.
fn shown_by_its_runs(f: &mut Faults, field: &Field, reached: &Reached) {
    for source in field.sources.iter().filter(|s| s["kind"] == MODEL_RUN) {
        let (Some(run), Some(tag)) = (source["run"].as_str(), source["tag"].as_str()) else {
            continue; // `check_entry_sources` says what the source lacks.
        };
        if let Err(why) = reached
            .begins
            .shown_by(field.offset, field.size, (run, tag))
        {
            f.add(field.named, "run-shows-no-field", why);
        }
    }
}

/// A named field holds what a console's dumps hold of values known without them (atl-107.94), one
/// from a FreeBSD header too: no other such value begins inside it, its bytes read as the values
/// known where it begins, and no access crosses a begin that such a value alone shows.
fn held_to_known_values(f: &mut Faults, field: &Field, reached: &Reached) {
    let Field {
        named,
        offset,
        end,
        size,
        ..
    } = *field;
    if let Some(known) = reached.begins.inside((offset, end)) {
        f.add(
            named,
            "known-value-inside-a-field",
            format!(
                "another field begins inside this one, of {size} byte(s) from {offset}. {}",
                known.said()
            ),
        );
    } else if let Some((known, _)) = reached.begins.refuses(offset, size) {
        f.add(
            named,
            "width-against-a-known-value",
            format!(
                "a field of {size} byte(s) does not read as the value known here. {}",
                known.said()
            ),
        );
    }
    let accesses = reached.accesses.iter().map(|(_, a)| *a);
    if let Some(a) = reached.begins.across(offset, accesses, &reached.fields) {
        f.add(
            named,
            "access-across-a-known-value",
            format!(
                "the {}-byte {} at +{} crosses byte {offset}, where only a value known without the \
                 console's dump shows a field: the code and the run disagree, and neither is taken",
                a.width, a.access, a.offset
            ),
        );
    }
}

/// Two rules for a named field: it BEGINS where an access began (ps4-abi decision-21), or at the member
/// boundary of the FreeBSD header it cites (ps4-abi decision-21's amendment), and every byte of it was
/// TOUCHED by some access.
fn check_named_field(
    f: &mut Faults,
    field: &Field,
    reached: &Reached,
    layouts: usize,
    headers: &dyn HeaderMembers,
) {
    let Field {
        named,
        name,
        sources,
        offset,
        end,
        size,
    } = *field;
    let (starts, accesses, touched) = (&reached.begins, &reached.accesses, &reached.touched);
    // ps4-abi decision-21's amendment: a field named from a pinned FreeBSD header begins at the
    // header's member boundary. A clear may cross it; every other access lies inside
    // it. The header is looked up in the pinned tree wherever a field cites one, an access
    // having begun there or not: the citation is a claim of its own (ps4-abi ABI-111).
    let cited = sources.iter().any(is_freebsd_header_source);
    let at_access = starts.contains(offset);
    let unverified = cited
        .then(|| header_boundary(sources, name.unwrap_or(""), offset, size, headers))
        .flatten();
    let from_header = cited && unverified.is_none();
    if let Some(why) = &unverified {
        let field_name = name.unwrap_or("?");
        if at_access {
            f.add(
                named,
                "header-source-not-in-the-header",
                format!(
                    "the FreeBSD header this field cites puts no member {field_name} of \
                     {size} bytes at byte {offset} in the pinned tree: {why}. An access \
                     began there, so the field may be named; its source may not say the \
                     pinned header gives it"
                ),
            );
        } else {
            f.add(
                named,
                "field-not-at-a-header-member",
                format!(
                    "no access began at byte {offset}, and the FreeBSD header this field \
                     cites puts no member {field_name} of {size} bytes there in the pinned \
                     tree: {why}. A field from a header begins at a member boundary the \
                     pinned header gives (decision-21's amendment); else where an access \
                     began"
                ),
            );
        }
    }
    if from_header {
        for (key, access) in accesses {
            if let Some((o, w)) = crosses_field((offset, end), access, &reached.fields) {
                let of = if layouts > 1 {
                    format!(" of {key}")
                } else {
                    String::new()
                };
                f.add(
                    named,
                    "access-across-a-header-field",
                    format!(
                        "the {w}-byte {} at +{o}{of} crosses a boundary of this field, \
                         which begins at {offset} and ends at {end}. A field named from a \
                         FreeBSD header may begin where no access began, but only a clear (a \
                         store of zero wider than 8 bytes, or of one repeated byte wider than \
                         each field it overlaps) may cross it (decision-21)",
                        access.access
                    ),
                );
            }
        }
    } else if unverified.is_none() && !starts.contains(offset) {
        let known = starts.unproved(offset).map(|k| k.said());
        f.add(
            named,
            FIELD_NOT_AT_AN_ACCESS_START,
            format!(
                "{}: what lies here is uint8_t[N] filler until another access begins at \
                 it{}",
                not_at_an_access_start(offset),
                known.map_or(String::new(), |k| format!(". {k}"))
            ),
        );
    }
    held_to_known_values(f, field, reached);
    if offset < reached.input && reached.input < end {
        f.add(
            named,
            "field-across-the-input",
            format!(
                "this field begins at {offset} and ends at {end}, and the caller sets the first {} \
                 byte(s) alone before the call, which writes the rest: they are fields of their own",
                reached.input
            ),
        );
    }
    let untouched: Vec<u64> = (offset..end).filter(|b| !touched[*b as usize]).collect();
    if let (Some(first), Some(last)) = (untouched.first(), untouched.last()) {
        f.add(
            named,
            "field-at-an-unmeasured-offset",
            format!(
                "no access reached byte(s) {first}..{last} of this field. A run of bytes \
                 nobody measured is uint8_t[N] filler, never a named type: a wrong type \
                 compiles and fails somewhere else"
            ),
        );
    }
}
