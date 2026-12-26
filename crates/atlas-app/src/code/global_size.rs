// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What size a global is known to have, and the types of globals held to it (ATL-107.67). One
//! rule for an edit in the window, a submission and its dry run ([`crate::api`]'s `run`), and a
//! review ([`faults`], [`object_faults`]).
//!
//! Known is what the image itself says of the bytes at an address: the size its export table gives
//! an object, and the bytes a function's loop goes over ([`crate::global_scan`]), which the global
//! has at least. A candidate range of measured/, the distance to the next global, the widest
//! access and the size a person's edit or entry carries are proposals or choices: they refuse
//! nothing here (the measured accesses are held by `atlas_choices::annotations::check`).

use std::collections::{BTreeMap, BTreeSet};

use atlas_choices::annotations::{self, Annotations};
use atlas_choices::names::{parse_address, Fault};
use serde_json::{Map, Value};

use super::Code;
use crate::global_scan::{scan, Scan};
use crate::Session;

/// The code of the fault.
pub const GLOBAL_SIZE: &str = "global-size";

/// What the image says of a global's size.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KnownSize {
    /// The size the export table gives the object there.
    pub exported: Option<u64>,
    /// The loop that goes furthest over it.
    pub scan: Option<Scan>,
}

/// Where a typed global is written, which an edit keeps while it changes its type.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Place {
    /// annotations/, by its address.
    At(u64),
    /// names/, an object this library exports, by its NID.
    Export(String),
}

/// A global a person gave a type.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Typed {
    pub place: Place,
    /// Its entry in the file's list.
    pub entry: usize,
    /// The type as its refusal names it, an array of a structure with its count.
    pub ty: String,
    /// The bytes the type takes, where the file alone says.
    pub size: Option<u64>,
    /// An instance of a structure of the image, which may be laid over more than one object.
    pub laid: bool,
}

/// The globals of an annotations file a person gave a type: a variable of no type is none.
pub fn typed_in(doc: &Map<String, Value>) -> Vec<Typed> {
    let read = Annotations::of(doc);
    let entries = doc.get("globals").and_then(Value::as_array);
    let mut out = Vec::new();
    for (entry, e) in entries.into_iter().flatten().enumerate() {
        let Some(at) = e["at"].as_str().and_then(parse_address) else {
            continue;
        };
        let Some(g) = read.globals.iter().find(|g| g.at == at) else {
            continue;
        };
        let (ty, size) = if g.scalar {
            let Some(ty) = g.ty.clone() else { continue };
            let size = annotations::field_type_size(doc, &ty);
            (ty, size)
        } else if g.count > 1 {
            (format!("{} [{}]", g.structure, g.count), Some(g.size))
        } else {
            (g.structure.clone(), Some(g.size))
        };
        out.push(Typed {
            place: Place::At(at),
            entry,
            ty,
            size,
            laid: !g.scalar,
        });
    }
    out
}

/// The objects this library exports that names/ gives a type.
pub fn typed_exports(names: &Map<String, Value>) -> Vec<Typed> {
    atlas_choices::entries::Names::objects_of(names)
        .into_iter()
        .enumerate()
        .filter(|(_, o)| o.library.is_none())
        .filter_map(|(entry, o)| {
            let ty = o.ty?;
            Some(Typed {
                place: Place::Export(o.nid),
                entry,
                size: annotations::field_type_size(&Map::new(), &ty),
                ty,
                laid: false,
            })
        })
        .collect()
}

fn bytes(n: u64) -> String {
    match n {
        1 => "1 byte".into(),
        n if n < 10 => format!("{n} bytes"),
        n => format!("{n:#x} bytes"),
    }
}

/// A type whose size is known to differ from the size of its global.
#[derive(Debug, Clone)]
pub struct Conflict {
    pub typed: Typed,
    /// The bytes the type takes.
    pub size: u64,
    /// How far that is from what the global is known to have.
    pub off: u64,
    /// The global and what is known of its size, with what says so.
    global: String,
}

impl Conflict {
    /// Both sizes, and where the global's is from.
    pub fn why(&self) -> String {
        format!(
            "{} is {} and {}",
            self.typed.ty,
            bytes(self.size),
            self.global
        )
    }

    /// The same without the type's name, so a review does not take the conflict of a structure
    /// renamed for a new one.
    fn said(&self) -> String {
        format!("its type is {} and {}", bytes(self.size), self.global)
    }
}

/// Whether `ty`, or an array of it, is a structure or a union of the file whose size is not given:
/// how far its fields reach is no size.
fn open(doc: &Map<String, Value>, ty: &str) -> bool {
    !ty.contains('*')
        && atlas_choices::described::named(ty).is_some_and(|name| {
            let entries = doc.get("structures").and_then(Value::as_array);
            entries.into_iter().flatten().any(|s| {
                s["name"] == name.as_str() && s["size"].as_u64().is_none_or(|size| size == 0)
            })
        })
}

/// The types of `typed` whose size is known to differ from the size of their global, in the image
/// `measured` names. `doc` is the image's annotations file. Nothing is said of a type whose size
/// nothing gives, of a global whose bytes the file splits between several, or where the image
/// cannot be read.
pub fn conflicts(
    code: &Code,
    session: &Session,
    measured: &Value,
    doc: &Map<String, Value>,
    typed: &[Typed],
) -> Vec<Conflict> {
    let read = Annotations::of(doc);
    let places: Vec<&Place> = typed.iter().map(|t| &t.place).collect();
    let Ok(known) = code.known_sizes(session, measured, &places) else {
        return Vec::new();
    };
    // A bare name may be a type of the pinned headers.
    let described = |ty: &str| {
        let card =
            atlas_choices::described::card(ty, |n| code.described(session, measured, n)).ok()?;
        card.size
            .filter(|_| !card.base.is_some_and(|base| open(doc, &base)))
    };
    typed
        .iter()
        .zip(known)
        .filter_map(|(t, known)| {
            let (at, known) = known?;
            if open(doc, &t.ty) {
                return None;
            }
            let given = |n: &u64| *n > 0;
            let size = t
                .size
                .filter(given)
                .or_else(|| described(&t.ty).filter(given))?;
            let split = |end: u64| {
                read.globals
                    .iter()
                    .any(|g| g.at > at && g.at < at.saturating_add(end))
            };
            let conflict = |off: u64, global: String| Conflict {
                typed: t.clone(),
                size,
                off,
                global,
            };
            let object = known.exported.is_some();
            if let Some(n) = known.exported.filter(|n| !split(*n)) {
                if size < n || (size > n && !t.laid) {
                    return Some(conflict(
                        size.abs_diff(n),
                        format!(
                            "the exported object at {at:#x} is {}, by the image's export table",
                            bytes(n)
                        ),
                    ));
                }
            }
            let s = known.scan.filter(|s| !split(s.reaches))?;
            (size < s.reaches).then(|| {
                conflict(
                    s.reaches - size,
                    format!(
                        "the {} at {at:#x} is at least {}: the code of {} goes over it in {} \
                         steps of {} (instruction {:#x})",
                        if object { "exported object" } else { "global" },
                        bytes(s.reaches),
                        session.function_start_id(measured, s.function),
                        s.turns,
                        bytes(s.step),
                        s.at,
                    ),
                )
            })
        })
        .collect()
}

fn fault(at: String, message: String) -> Fault {
    Fault {
        arguments: None,
        at,
        code: GLOBAL_SIZE,
        message,
    }
}

/// [`conflicts`] of an annotations file, as faults of its entries.
pub fn faults(
    code: &Code,
    session: &Session,
    measured: &Value,
    doc: &Map<String, Value>,
) -> Vec<Fault> {
    conflicts(code, session, measured, doc, &typed_in(doc))
        .into_iter()
        .map(|c| fault(format!("globals[{}].type", c.typed.entry), c.said()))
        .collect()
}

/// [`conflicts`] of the objects the library of `session` exports, as faults of names/.
pub fn object_faults(code: &Code, session: &Session) -> Vec<Fault> {
    let typed = typed_exports(session.names());
    if typed.is_empty() {
        return Vec::new();
    }
    let measured = session.measured();
    let doc = session
        .annotations_file(measured)
        .map(|f| f.doc.clone())
        .unwrap_or_default();
    conflicts(code, session, measured, &doc, &typed)
        .into_iter()
        .map(|c| {
            let nid = match &c.typed.place {
                Place::Export(nid) => nid.clone(),
                Place::At(at) => format!("{at:#x}"),
            };
            fault(format!("objects.{nid}"), c.said())
        })
        .collect()
}

impl Code {
    /// What the image `measured` names says of the size of each global of `places`, with its
    /// address; `None` for an export the image has not, and where it says nothing.
    pub fn known_sizes(
        &self,
        session: &Session,
        measured: &Value,
        places: &[&Place],
    ) -> Result<Vec<Option<(u64, KnownSize)>>, String> {
        if places.is_empty() {
            return Ok(Vec::new());
        }
        self.with_opened_of(session, measured, Vec::new(), |opened, _| {
            // The functions that take each address, as measured/ lists them.
            let mut taking: BTreeMap<u64, BTreeSet<u64>> = BTreeMap::new();
            for (at, x) in annotations::accesses_touching(&measured["globals"], 0, u64::MAX) {
                if x["access"] == "address" {
                    let function = x["function"].as_str().and_then(parse_address);
                    taking.entry(at).or_default().extend(function);
                }
            }
            places
                .iter()
                .map(|place| {
                    let object = opened.objects.iter().find(|o| match place {
                        Place::At(at) => o.address == *at,
                        Place::Export(nid) => o.nids.contains(nid),
                    });
                    let at = match (place, object) {
                        (Place::At(at), _) => *at,
                        (Place::Export(_), Some(o)) => o.address,
                        (Place::Export(_), None) => return Ok(None),
                    };
                    let mut known = KnownSize {
                        exported: object.map(|o| o.size).filter(|n| *n > 0),
                        scan: None,
                    };
                    for function in taking.get(&at).into_iter().flatten() {
                        let Some((start, end)) = opened.bounds(*function) else {
                            continue;
                        };
                        let body = opened.image.bytes_from(start)?;
                        let Some(body) = body.get(..(end - start) as usize) else {
                            continue;
                        };
                        if let Some(s) = scan(body, start, at) {
                            if known.scan.as_ref().is_none_or(|f| s.reaches > f.reaches) {
                                known.scan = Some(s);
                            }
                        }
                    }
                    Ok((known != KnownSize::default()).then_some((at, known)))
                })
                .collect()
        })
    }
}
