// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A value of a set of constants read in another image (atl-107.96): the set is the type of a
//! field of a structure, the image imports a function of the library that takes the structure, and
//! the cited instruction compares that field with the value. The source says the image, the address
//! and the instruction; the field and the functions follow from names/, so each check of the file
//! holds them again.

use std::collections::BTreeSet;
use std::path::Path;

use atlas_choices::constant_sets::{self as sets, Integer, Spelled, Target};
use atlas_choices::names::{bound_keys, integer_index, structure_sizes, MAX_INTEGER_ARITY};
use atlas_measure::reach;
use serde_json::{json, Map, Value};

use super::follow::{Field, Follow, Shown};
use super::*;

/// The directories of a firmware that hold its system libraries, by which a source names an image
/// that nothing measures.
const LIBRARIES: [&str; 4] = [
    "system/common/lib",
    "system/priv/lib",
    "system_ex/common_ex/lib",
    "system_ex/priv_ex/lib",
];

/// What check calls a person's reading whose instruction it could not follow to the field.
pub(crate) const NOT_FOLLOWED: &str = "reading-not-followed";

/// A field with a set as its type.
#[derive(Debug, Clone)]
pub(crate) struct FieldUse {
    /// `SceTinyData.mode`.
    words: String,
    /// The functions that take its structure, as a refusal names them.
    takers: Vec<String>,
    pub(crate) field: Field,
}

/// What a reading in another image is worth.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Held {
    Holds,
    Refused {
        code: &'static str,
        field: &'static str,
        why: String,
    },
    /// A person's: the image, the import, the instruction and the number hold as far as they were
    /// read, and what the instruction compares was not followed.
    NotFollowed(String),
    /// The image could not be read.
    Unread(String),
}

impl From<Held> for Verdict {
    fn from(held: Held) -> Verdict {
        match held {
            Held::Holds => Verdict::Holds,
            Held::Refused { code, field, why } => Verdict::Refused { code, field, why },
            Held::NotFollowed(why) | Held::Unread(why) => Verdict::Unverified(why),
        }
    }
}

fn refused(code: &'static str, field: &'static str, why: String) -> Held {
    Held::Refused { code, field, why }
}

/// Whether `source` is read in an image that is none of the library's own.
pub(crate) fn is_foreign(source: &Value, complete: &Value) -> bool {
    let image = source_image(source).filter(|_| source.get("corpus").is_none());
    let reads = matches!(source["kind"].as_str(), Some("reading" | "model-reading"));
    reads && image.is_some_and(|image| crate::code::measured_image(complete, image).is_err())
}

/// The sources of the values of the set `ty` names that were read in an image that is none of the
/// library's own, each with the name of its value: what the type of a field rests on besides the
/// field's own sources.
pub(crate) fn elsewhere<'a>(
    names: &'a Map<String, Value>,
    ty: &str,
    complete: &Value,
) -> Vec<(&'a str, &'a Value)> {
    let set = sets::bare_type(ty);
    let sets = names.get("constants").and_then(Value::as_array);
    sets.into_iter()
        .flatten()
        .filter(|s| set.is_some() && s["set"].as_str() == set.as_deref())
        .flat_map(|s| s["values"].as_array().into_iter().flatten())
        .flat_map(|v| {
            let sources = v["sources"].as_array().into_iter().flatten();
            sources.map(|s| (v["name"].as_str().unwrap_or_default(), s))
        })
        .filter(|(_, s)| is_foreign(s, complete))
        .collect()
}

/// Whether nothing but fields of structures has `set` as its type or is bound to it.
pub(crate) fn only_fields(names: &Map<String, Value>, set: &str) -> bool {
    let bound = sets::bindings(names);
    let mut bound = bound.iter().filter(|b| b.set == set);
    let spelled = sets::spelled(names, set);
    spelled.iter().all(|s| matches!(s, Spelled::Field { .. }))
        && bound.all(|b| matches!(b.target, Target::Field { .. }))
}

/// A pointer to the structure `name`, as a parameter spells one.
fn points_to(ty: &str, name: &str) -> bool {
    let ty = ty.trim();
    ty.strip_suffix('*').is_some_and(|of| {
        let of = of.trim();
        let mut words = of
            .split_whitespace()
            .filter(|w| !matches!(*w, "const" | "volatile" | "struct"));
        words.next() == Some(name) && words.next().is_none()
    })
}

/// The field of `structure`, an entry of names/, at `offset` with a set of `width` bytes; none
/// where no function takes the structure. `measured` is the library's measurement.
pub(crate) fn field_use(
    names: &Map<String, Value>,
    measured: &Value,
    structure: &Value,
    offset: u64,
    width: u32,
) -> Option<FieldUse> {
    let library = names.get("library")?.as_str()?;
    let name = structure["structure"].as_str()?;
    let functions = || {
        let list = names.get("functions").and_then(Value::as_array);
        list.into_iter().flatten()
    };
    let mut takers = BTreeSet::new();
    for key in bound_keys(structure) {
        let mut parts = key.split(':');
        let (of, nid, at) = (parts.next(), parts.next(), parts.next());
        let argument = at.and_then(|at| at.strip_prefix("arg")?.parse::<u8>().ok());
        if let (Some(nid), Some(argument), true) = (nid, argument, of == Some(library)) {
            takers.insert((nid.to_string(), argument));
        }
    }
    let sizes = structure_sizes(names, measured);
    for function in functions() {
        let nid = function["function"].as_str().map(atlas_shared::nid);
        let params = function["params"].as_array().map_or(&[][..], Vec::as_slice);
        let types: Vec<_> = params.iter().filter_map(|p| p["type"].as_str()).collect();
        if types.len() != params.len() {
            continue;
        }
        // By the registers: a float before it takes none of those that a pointer is passed in.
        for (register, argument) in (0u8..).zip(0..MAX_INTEGER_ARITY as usize) {
            let place = integer_index(types.iter().copied(), argument, &sizes);
            if place.is_some_and(|place| points_to(types[place], name)) {
                takers.extend(nid.clone().map(|nid| (nid, register)));
            }
        }
    }
    if takers.is_empty() {
        return None;
    }
    let called = |nid: &str| {
        let named = functions()
            .filter_map(|f| f["function"].as_str())
            .find(|f| atlas_shared::nid(f) == nid);
        named.unwrap_or(nid).to_string()
    };
    let of: BTreeSet<String> = takers.iter().map(|(nid, _)| called(nid)).collect();
    let fields = || structure["fields"].as_array().into_iter().flatten();
    // Where names/ gives no size, the structure is known to have the first byte of its last field.
    let least = fields().filter_map(|f| f["offset"].as_u64()).max();
    let field = fields()
        .find(|f| f["offset"].as_u64() == Some(offset))
        .and_then(|f| f["name"].as_str())
        .map_or_else(|| format!("+{offset:#x}"), str::to_string);
    Some(FieldUse {
        words: format!("{name}.{field}"),
        takers: of.into_iter().collect(),
        field: Field {
            offset,
            width,
            size: structure["size"].as_u64().or(least.map(|at| at + 1)),
            library: library.to_string(),
            takers,
        },
    })
}

/// The fields whose type is `set`, or that it is bound to, in the structures of `names` that
/// `applies` to the version read and that an argument of a function points to.
pub(crate) fn field_uses(
    names: &Map<String, Value>,
    measured: &Value,
    set: &str,
    mut applies: impl FnMut(&Value) -> bool,
) -> Vec<FieldUse> {
    let list = |section: &str| {
        let list = names.get(section).and_then(Value::as_array);
        list.into_iter().flatten()
    };
    let base = list("constants")
        .find(|s| s["set"] == set)
        .and_then(|s| Integer::of(s["base"].as_str()?));
    let bindings = sets::with_own_types(names);
    let mut out = Vec::new();
    for structure in list("structures") {
        let name = structure["structure"].as_str().unwrap_or_default();
        for field in structure["fields"].as_array().into_iter().flatten() {
            let (Some(offset), ty) = (field["offset"].as_u64(), field["type"].as_str()) else {
                continue;
            };
            if sets::bound_to_field(&bindings, name, offset, ty).is_none_or(|b| b.set != set) {
                continue;
            }
            // Bound to a field of another type, the set is read as wide as the field is.
            let own = ty.filter(|ty| sets::bare_type(ty).as_deref() != Some(set));
            let Some(integer) = own.and_then(Integer::of).or(base) else {
                continue;
            };
            if applies(structure) {
                out.extend(field_use(
                    names,
                    measured,
                    structure,
                    offset,
                    integer.bits / 8,
                ));
            }
        }
    }
    out
}

/// Why there is no image of a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum NoImage {
    /// The store has the firmware's system libraries, and none of this name.
    NotThere(String),
    /// It cannot be said: the store has none of the firmware's libraries, or a file is not read.
    Unread(String),
}

/// The image that `name` is of `owner`'s platform and firmware, in the shape a measured one has:
/// a measured library's, else the file of that name among the firmware's system libraries.
pub(super) fn image_named(
    code: &crate::code::Code,
    owner: &Value,
    name: &str,
    root: Option<&Path>,
) -> Result<Arc<SourceMeasurement>, NoImage> {
    if let Ok(measured) = code.source_measurement(owner, name, root) {
        return Ok(measured);
    }
    let file = code.system_file(owner, name, || {
        let platform = owner["image"]["platform"]
            .as_str()
            .unwrap_or(atlas_format::conventions::DEFAULT_PLATFORM);
        let firmware = owner["image"]["firmware"].as_str().unwrap_or("");
        let base = atlas_measure::module_cache::firmware_dir(code.store(), platform, firmware);
        let mut found: Vec<(String, String)> = Vec::new();
        for directory in LIBRARIES {
            // The file as it is written on the disk: a file system may find one of other letters.
            let path = std::fs::canonicalize(base.join(directory).join(name)).ok();
            let path =
                path.filter(|path| path.is_file() && path.file_name() == Some(name.as_ref()));
            if let Some(path) = path {
                let raw =
                    std::fs::read(&path).map_err(|e| NoImage::Unread(format!("{name}: {e}")))?;
                found.push((format!("/{directory}/{name}"), atlas_shared::sha256(&raw)));
            }
        }
        let Some((path, sha256)) = found.first() else {
            let why = format!(
                "no measurement identifies the image {name:?}, and the store has no system \
                 library of that name for {platform} {firmware}"
            );
            let there = LIBRARIES.iter().any(|dir| base.join(dir).is_dir());
            return Err(match there {
                true => NoImage::NotThere(why),
                false => NoImage::Unread(why),
            });
        };
        if found.iter().any(|(_, other)| other != sha256) {
            return Err(NoImage::Unread(format!(
                "the store has different images named {name} for {platform} {firmware}, and the \
                 source does not say which"
            )));
        }
        Ok(json!({
            "library": name.split('.').next().unwrap_or(name),
            "image": {"platform": platform, "firmware": firmware, "name": name,
                "source_path": path, "sha256": sha256},
            "functions": {},
            "unmeasured": true,
        }))
    })?;
    Ok(Arc::new(SourceMeasurement {
        complete: Arc::clone(&file),
        selected: file,
    }))
}

/// Whether `source`, read in an image that is none of the library's, shows the value `value` of a
/// set that is the type of `uses`. `owner` is the library's measurement at the version read.
pub(crate) fn value_read(
    code: &crate::code::Code,
    source: &Value,
    value: i64,
    uses: &[FieldUse],
    owner: &Value,
    root: Option<&Path>,
) -> Held {
    let name = source_image(source).unwrap_or("");
    let Some(address) = source["at"].as_str().and_then(at) else {
        return refused(
            "address-not-instruction",
            "at",
            "the address cannot be represented as an image address (u64)".into(),
        );
    };
    let measured = match image_named(code, owner, name, root) {
        Ok(measured) => Arc::clone(&measured.selected),
        Err(NoImage::NotThere(why)) => return refused("reading-image-mismatch", "image", why),
        Err(NoImage::Unread(why)) => return Held::Unread(why),
    };
    let ceilings = code.ceilings(owner, root);
    let read = code.reading_image(&measured, |image, evidence| {
        let callers = |field: &Field| -> BTreeSet<u64> {
            let of = |nid: &str| {
                evidence
                    .import_callers
                    .get(&(field.library.clone(), nid.into()))
            };
            let each = field.takers.iter().filter_map(|(nid, _)| of(nid));
            each.flatten().copied().collect()
        };
        let imports = |field: &Field| {
            image.imports().iter().any(|i| {
                i.library.as_deref() == Some(field.library.as_str())
                    && field.takers.iter().any(|(nid, _)| *nid == i.nid)
            })
        };
        let imported: Vec<&FieldUse> = uses.iter().filter(|u| imports(&u.field)).collect();
        if imported.is_empty() {
            let fields: Vec<_> = uses
                .iter()
                .map(|u| format!("{} ({})", u.words, u.takers.join(", ")))
                .collect();
            return refused(
                "field-functions-not-imported",
                "image",
                format!(
                    "{name} imports no function that takes the structure of the field: {}",
                    fields.join("; ")
                ),
            );
        }
        let plain = Naming::default();
        match evidence.verify(image, &plain, source, Ok(None), ReadingAbout::Code) {
            Verdict::Holds => {}
            Verdict::Refused { code, field, why } => return refused(code, field, why),
            Verdict::Unverified(why) => return Held::Unread(why),
        }
        let person = source["kind"] == "reading";
        let code = match reach::Code::of(image, &evidence.functions) {
            Ok(code) => code.held_to((*ceilings).clone()),
            Err(why) => return Held::Unread(format!("{name}: {why}")),
        };
        let mut said: Option<Held> = None;
        for used in imported {
            let words = format!("{} of what {} is given", used.words, used.takers.join(", "));
            let field = &used.field;
            let mut follow = Follow::new(&code, &evidence.functions, &evidence.calls, field);
            let held = match follow.read(address, &callers(field)) {
                Shown::Number(number) if number == value as u64 & field.mask() => {
                    return Held::Holds
                }
                Shown::Number(number) => refused(
                    "field-value-mismatch",
                    "at",
                    format!(
                        "{address:#x} compares {words} with {number:#x}, and the value is {}",
                        sets::value_words(value)
                    ),
                ),
                Shown::Not(why) => refused(
                    "field-not-compared",
                    "at",
                    format!("{address:#x} does not compare {words} with a number: {why}"),
                ),
                Shown::NotFollowed(why) => {
                    let why = format!("{address:#x}: that it compares {words} is not shown: {why}");
                    match person {
                        true => Held::NotFollowed(why),
                        false => refused("field-not-followed", "at", why),
                    }
                }
            };
            // What a person read stands where one of the fields may be the one.
            if said.is_none() || matches!(held, Held::NotFollowed(_)) {
                said = Some(held);
            }
        }
        said.expect("a field was asked for")
    });
    read.unwrap_or_else(Held::Unread)
}

#[cfg(test)]
#[path = "../../tests/reading/field.rs"]
mod tests;
