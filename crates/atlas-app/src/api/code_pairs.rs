// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! atl-107.73 (decision-31 point 7): an exported function's instructions on the session's platform
//! beside those on another the project holds, so a source on either side can cite its own.
//!
//! - Whether the code is the same is [`crate::same_code::code_there`]'s answer, the one the take
//!   across platforms shows. Equal shapes have equal instruction lengths, so the pairs are made by
//!   the offset from each start, and an offset the two listings do not share refuses the answer.
//! - Each side is read as a session on its platform reads it: its own names, annotations and
//!   firmware, by the range listing a quotation is checked against, over the extent the comparison
//!   read. The other side is read from its files as they are on disk at each call
//!   ([`crate::Session::open_beside`]), as another program's session there reads them; what this
//!   session holds unsaved for that platform is neither read nor touched.
//! - What the other side needs (which image, where each function starts, its names, and both
//!   images' code) is kept while the library is the one asked about, and let go of with it
//!   ([`Held::let_beside_go`]).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use atlas_api::{
    CodeBeside, CodePairs, CodeSide, FunctionId, InstructionAt, InstructionPair, ReferenceAt,
    ReferencePair, Refusal, SameTarget,
};
use atlas_measure::identity::{Body, NotRead};
use serde_json::Value;

use super::{refused, App, Held};
use crate::same_code::ReadCode;
use crate::workbench::Workbench;
use crate::BesideLibrary;

/// What the pairs of one library opened that the session did not hold.
pub(super) struct Beside {
    library: String,
    /// The library on each other platform asked about, with the firmware it was asked at.
    there: BTreeMap<String, (Option<String>, BesideLibrary)>,
    /// The images whose code it read, by [`image_key`](crate::code::image_key).
    codes: BTreeSet<String>,
    /// The images the code view opened for it, by the same key.
    images: BTreeSet<String>,
}

impl Beside {
    fn of(library: &str) -> Beside {
        Beside {
            library: library.to_string(),
            there: BTreeMap::new(),
            codes: BTreeSet::new(),
            images: BTreeSet::new(),
        }
    }

    pub(super) fn is_of(&self, library: &str) -> bool {
        self.library == library
    }
}

/// A function as one platform's session reads it.
struct Side {
    shown: CodeSide,
    measured: Arc<Value>,
    start: u64,
}

fn hex(at: u64) -> String {
    format!("{at:#x}")
}

/// The base image of the library current, as its platform's session names it.
fn image_of(wb: &Workbench) -> Result<(CodeSide, Arc<Value>), String> {
    let measured = wb.function_measured(&FunctionId::base(wb.session.library(), ""))?;
    let at = wb.session.selection();
    let text = |v: &Value| v.as_str().filter(|s| !s.is_empty()).map(str::to_string);
    let shown = CodeSide {
        platform: at.platform.clone(),
        firmware: text(&measured["image"]["firmware"]).or_else(|| Some(at.firmware.clone())),
        image: text(&measured["image"]["name"]),
        start: None,
    };
    Ok((shown, measured))
}

/// `function` in the base image of the library current.
fn side(wb: &mut Workbench, function: &FunctionId) -> Result<Side, String> {
    let shown = wb.shown_function(function)?;
    let start = wb.shown_address(&shown)?;
    let (mut shown, measured) = image_of(wb)?;
    shown.start = Some(hex(start));
    Ok(Side {
        shown,
        measured,
        start,
    })
}

/// Why the base image of the library current does not export `nid`; none where it does.
fn not_exported(wb: &Workbench, nid: &str) -> Result<Option<String>, String> {
    let entry = &wb.session.shown_measured()?["functions"][nid];
    let at = wb.session.selection();
    let library = wb.session.library();
    Ok(if !entry.is_object() {
        Some(format!("{library} exports no {nid} on {}", at.platform))
    } else {
        entry["only_in"].as_str().map(|image| {
            format!(
                "only {image} exports {nid} on {}: the code compared is the base image's",
                at.platform
            )
        })
    })
}

/// Each instruction of `[side.start, end)` as a source cites it, with its offset.
fn instructions(
    wb: &Workbench,
    side: &Side,
    end: u64,
) -> Result<Vec<(u64, InstructionAt)>, String> {
    let lines = wb.code.as_ref().ok_or(Workbench::NO_CODE)?.range_lines_of(
        &wb.session,
        &side.measured,
        side.start,
        end,
    )?;
    Ok(lines
        .iter()
        .filter_map(|line| {
            let at = line.address?;
            let insn = crate::reading::instruction(line);
            Some((at - side.start, InstructionAt { at: hex(at), insn }))
        })
        .collect())
}

/// The body at `side`'s start, or why there is none.
fn body<'c>(code: &'c ReadCode, side: &Side) -> Result<&'c Body, String> {
    code.code.bodies.get(&side.start).ok_or_else(|| {
        let at = side.start;
        match code.code.not_read.get(&at) {
            Some(NotRead::Plt) => format!("{at:#x} lies in the image's stubs for its imports"),
            Some(NotRead::Undecodable) => {
                format!("the function at {at:#x} does not decode as code from its start to its end")
            }
            None => format!(
                "the image's .eh_frame lists no function that starts at {at:#x}, so where it \
                 ends is not known"
            ),
        }
    })
}

/// The instructions of both sides in pairs. Refused where an offset is not both sides'.
fn paired(
    here: Vec<(u64, InstructionAt)>,
    there: Vec<(u64, InstructionAt)>,
    differs: &BTreeSet<u64>,
) -> Result<Vec<InstructionPair>, String> {
    if here.len() != there.len() {
        return Err(format!(
            "the listings hold {} and {} instructions of the same code",
            here.len(),
            there.len()
        ));
    }
    here.into_iter()
        .zip(there)
        .map(|((offset, here), (other, there))| {
            if offset != other {
                return Err(format!(
                    "{} and {} are at different offsets of the same code",
                    here.at, there.at
                ));
            }
            Ok(InstructionPair {
                here,
                there,
                differs: differs.contains(&offset),
            })
        })
        .collect()
}

impl Held {
    /// The images read for their code and those the code view has open.
    fn images_held(&self) -> (BTreeSet<String>, BTreeSet<String>) {
        let code = self.workbench.as_ref().and_then(|wb| wb.code.as_ref());
        (
            self.codes.keys().cloned().collect(),
            code.map(|c| c.images_open()).unwrap_or_default(),
        )
    }

    /// What the pairs of a library opened, let go of.
    pub(super) fn let_beside_go(&mut self) {
        let Some(b) = self.beside.take() else {
            return;
        };
        self.codes.retain(|key, _| !b.codes.contains(key));
        if let Some(code) = self.workbench.as_ref().and_then(|wb| wb.code.as_ref()) {
            for key in &b.images {
                code.close_image(key);
            }
        }
    }
}

impl App {
    /// `f` over the workbench with `library` as a session on `other` opened at `firmware` reads its
    /// code current, its names and annotations as their files are now.
    pub(super) fn on_other<T>(
        &self,
        library: &str,
        other: &str,
        firmware: Option<&str>,
        f: impl FnOnce(&mut Workbench) -> Result<T, String>,
    ) -> Result<T, Refusal> {
        let (names, measured) = self.across_paths(library, other);
        let held = self
            .held
            .borrow_mut()
            .beside
            .as_mut()
            .and_then(|b| b.there.remove(other))
            .filter(|(at, _)| at.as_deref() == firmware);
        let (there, out) = self.on(library, |wb| {
            let there = match held {
                Some((_, mut there)) => there.refresh().map(|()| there),
                None => wb.session.open_beside(other, names, &measured, firmware),
            };
            let there = there.map_err(refused)?;
            let context = wb.session.begin_beside(there).map_err(refused)?;
            let out = f(wb);
            Ok((wb.session.end_beside(context).map_err(refused)?, out))
        })?;
        if let Some(b) = &mut self.held.borrow_mut().beside {
            let at = firmware.map(str::to_string);
            b.there.insert(other.to_string(), (at, there));
        }
        out.map_err(refused)
    }

    /// `function`'s code on the session's platform beside its code on `other`, what it opens noted.
    pub(super) fn pairs_beside(
        &self,
        function: &FunctionId,
        other: &str,
    ) -> Result<CodePairs, Refusal> {
        let library = function.library.as_str();
        // The library current first: what another one's pairs opened goes with it.
        self.on(library, |_| Ok(()))?;
        let (codes, images) = {
            let mut held = self.held.borrow_mut();
            held.beside.get_or_insert_with(|| Beside::of(library));
            held.images_held()
        };
        let out = self.pairs_of(function, other);
        let mut held = self.held.borrow_mut();
        let now = held.images_held();
        if let Some(b) = &mut held.beside {
            b.codes.extend(now.0.difference(&codes).cloned());
            b.images.extend(now.1.difference(&images).cloned());
        }
        out
    }

    fn pairs_of(&self, function: &FunctionId, other: &str) -> Result<CodePairs, Refusal> {
        function.require_base_image()?;
        let (library, nid) = (function.library.as_str(), function.function.as_str());
        if crate::same_code::unexported_start(nid).is_some() {
            return Err(Refusal::Refused {
                field: Some("function".into()),
                why: format!("{nid} is not exported: only an export is the same function on both"),
            });
        }
        let firmware = self.held_other(other)?;
        let here = self.on(library, |wb| {
            let entry = &wb.session.shown_measured().map_err(refused)?["functions"][nid];
            if entry["only_in"].is_string() {
                return Err(Refusal::Refused {
                    field: Some("function".into()),
                    why: not_exported(wb, nid).map_err(refused)?.unwrap_or_default(),
                });
            }
            super::function_of(wb, library, nid)?;
            side(wb, function).map_err(refused)
        })?;
        let answer = |there: CodeSide, code: CodeBeside| CodePairs {
            function: function.clone(),
            here: here.shown.clone(),
            there,
            code,
        };
        let (_, measured) = self.across_paths(library, other);
        if !atlas_format::layout::has_library(&measured, library) {
            let there = CodeSide {
                platform: other.to_string(),
                firmware,
                image: None,
                start: None,
            };
            let why = format!(
                "{library} is not measured on {other}: Measure it there in Project, or run \
                 atlas-cli measure --library {library} --platform {other}"
            );
            let why = atlas_measure::module_cache::with_native_hint(why, &measured, library);
            return Ok(answer(there, CodeBeside::NotMeasured { why }));
        }
        // A missing export is an answer, with the image that lacks it.
        let (image, found) = self.on_other(library, other, firmware.as_deref(), |wb| {
            let (image, _) = image_of(wb)?;
            let found = match not_exported(wb, nid)? {
                Some(why) => Err(why),
                None => Ok(side(wb, function)?),
            };
            Ok((image, found))
        })?;
        let there = match found {
            Ok(side) => side,
            Err(why) => return Ok(answer(image, CodeBeside::NotExported { why })),
        };
        let read = |side: &Side| {
            let code = self.held.borrow_mut().image_code(&side.measured);
            code.map_err(|why| CodeBeside::NotRead {
                platform: side.shown.platform.clone(),
                why,
            })
        };
        let codes = read(&here).and_then(|a| Ok((a, read(&there)?)));
        let (a, b) = match codes {
            Ok(both) => both,
            Err(code) => return Ok(answer(there.shown, code)),
        };
        let bodies = |code: &'_ Arc<ReadCode>, side: &Side| {
            body(code, side)
                .cloned()
                .map_err(|why| CodeBeside::NotRead {
                    platform: side.shown.platform.clone(),
                    why,
                })
        };
        let (x, y) = match bodies(&a, &here).and_then(|x| Ok((x, bodies(&b, &there)?))) {
            Ok(both) => both,
            Err(code) => return Ok(answer(there.shown, code)),
        };
        let Some(mut compared) = crate::same_code::code_there(&a, here.start, &b, there.start)
        else {
            return Err(refused("the code was not compared"));
        };
        let Some(level) = compared.level else {
            return Ok(answer(there.shown, CodeBeside::Different));
        };
        {
            let mut held = self.held.borrow_mut();
            crate::same_code::named_there(&mut compared, library, &mut |l, n| held.name_of(l, n));
        }
        let offsets = compared.differs.iter().map(|d| d.offset).collect();
        let reference = |code: &ReadCode, side: &Side, offset: u64, target: SameTarget| {
            let at = side.start + offset;
            ReferenceAt {
                at: hex(at),
                text: match &target {
                    SameTarget::String { address } | SameTarget::Data { address } => {
                        code.text_at(side.start, at, *address)
                    }
                    _ => None,
                },
                target,
            }
        };
        let texts = compared
            .texts
            .into_iter()
            .map(|t| {
                let string = |address| SameTarget::String { address };
                ReferencePair {
                    here: reference(&a, &here, t.offset, string(t.here)),
                    there: reference(&b, &there, t.offset, string(t.there)),
                }
            })
            .collect();
        let differs = compared
            .differs
            .into_iter()
            .map(|d| ReferencePair {
                here: reference(&a, &here, d.offset, d.here),
                there: reference(&b, &there, d.offset, d.there),
            })
            .collect();
        let ours = self.on(library, |wb| {
            instructions(wb, &here, x.end).map_err(refused)
        })?;
        let theirs = self.on_other(library, other, firmware.as_deref(), |wb| {
            instructions(wb, &there, y.end)
        })?;
        let pairs = paired(ours, theirs, &offsets).map_err(refused)?;
        Ok(answer(
            there.shown,
            CodeBeside::Paired {
                level,
                instructions: x.instructions,
                differs,
                texts,
                pairs,
            },
        ))
    }
}

#[cfg(test)]
#[path = "../../tests/code_pairs/held.rs"]
mod tests;
