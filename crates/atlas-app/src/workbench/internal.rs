// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-39: internal functions, the starts `.eh_frame` lists that the image does not export, named
//! and typed by a person in annotations/ (decision-38), this image only, never a header's:
//!
//! - the list of them, named and not, each with how many direct calls and jumps reach it;
//! - a prototype typed for one, what decomp is then told of it ([`atlas_decomp::ghidra_facts`]);
//! - what measured/ says of its parameters: the probe measures exports, so it holds no ceiling of
//!   an unexported function's, and the flows from exports into it bound nothing above;
//! - names proposed from what its code does, read from the instructions alone
//!   ([`atlas_decomp::effects`]), each with its fact: an export runs it once by `pthread_once`
//!   (`<export's words>_init`), it opens a path written from a string (`open_<path's base>`), it
//!   writes a global a person named (`set_<global>`). Proposals only: nothing is written until a
//!   person takes one (Take), one edit.

use atlas_choices::annotations::{Annotations, Prototype};
use atlas_decomp::effects::{self, Value as Effect};
use serde_json::Value;

use super::global_names::{callee_name, from_export, opened, path_base};
use super::{Shown, Workbench};

/// The functions an export runs its init routine by, once.
const ONCES: &[&str] = &["pthread_once", "_pthread_once", "scePthreadOnce"];

/// An unexported function start of the image shown: its address, its name in annotations/, and
/// how many direct calls and jumps of the image reach it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InternalRow {
    pub description: Option<String>,
    pub address: u64,
    pub name: Option<String>,
    pub callers: usize,
}

/// A name proposed for an unexported function, the fact it rests on, and the instruction of the
/// image the fact is read at: the reading taking it cites.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct InternalName {
    pub name: String,
    pub fact: String,
    pub image: String,
    pub at: u64,
}

/// An unexported function as its Name dialog shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InternalFunction {
    pub description: Option<(String, Vec<Value>)>,
    pub address: u64,
    pub name: Option<String>,
    pub prototype: Option<Prototype>,
    /// The most parameters measured/ allows it: none, it measures exports alone.
    pub ceiling: Option<u32>,
    pub measured: String,
    pub callers: usize,
    pub names: Vec<InternalName>,
}

/// What measured/ says of the parameters of the unexported function at `start`: no ceiling, and
/// the flows from exports that reach its arguments, a floor at most.
fn measured_words(measured: &Value, start: u64, naming: &dyn Fn(&str) -> String) -> String {
    use std::collections::BTreeSet;
    let mut exports = BTreeSet::new();
    let mut reached = BTreeSet::new();
    let mut moved = BTreeSet::new();
    for (nid, record) in measured["functions"].as_object().into_iter().flatten() {
        for e in record["flows"]["edges"].as_array().into_iter().flatten() {
            let to_it = e["to"] == "internal"
                && e["target"]
                    .as_str()
                    .and_then(atlas_format::conventions::address)
                    == Some(start);
            let Some(into) = e["callee_position"].as_u64().filter(|_| to_it) else {
                continue;
            };
            exports.insert(naming(nid));
            reached.insert(into);
            if e["moved"] == true {
                moved.insert(into);
            }
        }
    }
    let list = |s: &BTreeSet<u64>| s.iter().map(u64::to_string).collect::<Vec<_>>().join(", ");
    let mut out = "measured/ measures exports, not this function: no ceiling of its parameters \
                   is measured, so no number of them is refused"
        .to_string();
    if reached.is_empty() {
        out.push_str("; no flow measured from an export reaches it");
        return out;
    }
    let mut from: Vec<String> = exports.iter().take(3).cloned().collect();
    if exports.len() > 3 {
        from.push(format!("{} more", exports.len() - 3));
    }
    out.push_str(&format!(
        "; flows measured from {} export(s) ({}) reach its arguments {}",
        exports.len(),
        from.join(", "),
        list(&reached)
    ));
    out.push_str(&if moved.is_empty() {
        ", none moved there: each a value left in its register, which it could read".to_string()
    } else {
        format!(
            ", moved there for {}: a floor, never a ceiling",
            list(&moved)
        )
    });
    out
}

/// The name a person gave the global at `address`, by the image's annotations: a scalar's, a
/// field's of a structure laid over it, else the structure's.
fn global_named(a: &Annotations, address: u64) -> Option<String> {
    let g = a.global_at(address)?;
    if g.scalar {
        return Some(g.name.clone());
    }
    Some(
        g.field_at(address)
            .map_or_else(|| g.name.clone(), |f| f.name.clone()),
    )
}

impl Workbench {
    /// The unexported function starts of the image shown, each with its name and its callers.
    pub fn internal_rows(&self) -> Result<Vec<InternalRow>, String> {
        self.internal_rows_of(self.session.shown_measured()?)
    }

    pub(crate) fn internal_rows_of(&self, measured: &Value) -> Result<Vec<InternalRow>, String> {
        let code = self.code.as_ref().ok_or(Self::NO_CODE)?;
        let annotated = self.session.read_annotations_file(measured)?;
        code.instructions_and_callers(&self.session, measured, |image, naming, callers| {
            Ok(image
                .unexported_starts()
                .map(|address| InternalRow {
                    description: annotated
                        .as_ref()
                        .and_then(|f| f.description(address))
                        .map(|(text, _)| text),
                    address,
                    name: naming.labels.get(&address).cloned(),
                    callers: callers.get(&address).copied().unwrap_or(0),
                })
                .collect())
        })
    }

    /// The unexported function `shown` is, as its Name dialog shows it (see the module).
    pub fn internal(&self, shown: &Shown) -> Result<InternalFunction, String> {
        let (Shown::Unexported { start, .. }
        | Shown::InImage {
            start,
            end: Some(_),
            ..
        }) = shown
        else {
            return Err("an export is named in names/, by the name that hashes to its NID".into());
        };
        let start = *start;
        let code = self.code.as_ref().ok_or(Self::NO_CODE)?;
        let measured = self.session.shown_measured()?;
        let image_name = measured["image"]["name"]
            .as_str()
            .unwrap_or("<image>")
            .to_string();
        let annotations = match self.session.annotations_for(measured) {
            Some(Ok(a)) => a,
            _ => Annotations::default(),
        };
        let key = crate::code::Code::key(&self.session, measured, &Default::default());
        let (callers, names, measured_said) =
            code.instructions_and_callers(&self.session, measured, |image, naming, callers| {
                let callers = callers.get(&start).copied().unwrap_or(0);
                let mut names: Vec<InternalName> = Vec::new();
                let mut offer = |n: InternalName| {
                    if annotations.labels.get(&start) != Some(&n.name)
                        && !names.iter().any(|x| x.name == n.name)
                    {
                        names.push(n);
                    }
                };
                // An export runs it once: named from the first that does, by the address of its
                // call, the others counted.
                let mut onces = Vec::new();
                for r in self.reach(&key, image).by.get(&start).into_iter().flatten() {
                    let Some((to, position)) = &r.passed else {
                        continue;
                    };
                    let Some(once) = callee_name(to.as_ref(), naming)
                        .filter(|n| ONCES.contains(&n.as_str()))
                    else {
                        continue;
                    };
                    // An export by a name, never its NID or an address.
                    let Some(export) = image
                        .exports()
                        .get(&r.from)
                        .and_then(|nids| nids.iter().find_map(|n| naming.name(n)))
                    else {
                        continue;
                    };
                    if let Some(words) = from_export(&export) {
                        onces.push((r.at, export, words, once, *position));
                    }
                }
                onces.sort();
                if let Some((at, export, words, once, position)) = onces.first() {
                    let others = match onces.len() - 1 {
                        0 => String::new(),
                        1 => ", and 1 other export does too".to_string(),
                        n => format!(", and {n} other exports do too"),
                    };
                    offer(InternalName {
                        name: format!("{words}_init"),
                        fact: format!(
                            "{export} passes it to {once}, argument {} of the call at {at:#x}{others}: \
                             it is run once",
                            position + 1
                        ),
                        image: image_name.clone(),
                        at: *at,
                    });
                }
                if let Ok(e) = effects::of(image, start) {
                    // It opens a path written from a string.
                    for c in &e.calls {
                        let Some((path, _, words)) = opened(&e, c.at, naming) else {
                            continue;
                        };
                        let Some(base) = path_base(&path) else {
                            continue;
                        };
                        offer(InternalName {
                            name: format!("open_{base}"),
                            fact: format!("it opens \"{path}\" at {:#x}: {words}", c.at),
                            image: image_name.clone(),
                            at: c.at,
                        });
                    }
                    // It writes a global a person named.
                    for s in &e.stores {
                        let Some(global) = global_named(&annotations, s.global) else {
                            continue;
                        };
                        let what = match &s.value {
                            Effect::Result { call } => e
                                .call(*call)
                                .and_then(|c| callee_name(c.jump.as_ref(), naming))
                                .map_or_else(String::new, |n| format!(" with {n}'s result")),
                            _ => String::new(),
                        };
                        offer(InternalName {
                            name: format!("set_{global}"),
                            fact: format!(
                                "it writes {global} ({:#x}){what} at {:#x}",
                                s.global, s.at
                            ),
                            image: image_name.clone(),
                            at: s.at,
                        });
                    }
                }
                let known = |nid: &str| naming.name(nid).unwrap_or_else(|| nid.to_string());
                Ok((callers, names, measured_words(measured, start, &known)))
            })?;
        Ok(InternalFunction {
            description: self.session.description(start),
            address: start,
            name: self.session.label(start),
            prototype: self.session.prototype(start),
            ceiling: None,
            measured: measured_said,
            callers,
            names,
        })
    }

    /// The unexported function at `address` of the image `shown` is in given `prototype` with the
    /// source `pick` (ATL-39), or its prototype taken away (`None`). Refused for a library nothing
    /// measures, an address that is no unexported start, and a function with no name, which the
    /// prototype rides on.
    pub fn type_unexported(
        &mut self,
        shown: &Shown,
        address: u64,
        prototype: Option<Prototype>,
        pick: &serde_json::Map<String, Value>,
    ) -> Result<String, crate::source_form::FieldRefusal> {
        use crate::source_form::FieldRefusal;
        if let Shown::Unmeasured(u) = shown {
            return Err(FieldRefusal::whole(format!(
                "{} is not measured: its code is shown read-only, and nothing of annotations/ is \
                 edited from it (ABI-136.22)",
                u.library
            )));
        }
        let address = self
            .labelable(shown, Some(address))
            .map_err(FieldRefusal::whole)?;
        let source = match &prototype {
            None => None,
            Some(_) => {
                let subject = Shown::Unexported {
                    start: address,
                    end: address,
                };
                let (mut source, _) = self.held_source_of(
                    Some(&subject),
                    crate::reading::ReadingAbout::Code,
                    "type",
                    &[],
                    pick,
                    &self.quote_address(shown),
                )?;
                source["for"] = serde_json::json!(["prototype"]);
                Some(source)
            }
        };
        self.session
            .set_prototype(address, prototype.as_ref(), source)
            .map_err(|r| FieldRefusal::whole(r.0))?;
        let name = self
            .session
            .label(address)
            .unwrap_or_else(|| format!("fn_{address:x}"));
        Ok(match prototype {
            Some(p) => format!("{} in annotations/", p.declared(&name)),
            None => format!("{name}: no prototype"),
        })
    }
}
