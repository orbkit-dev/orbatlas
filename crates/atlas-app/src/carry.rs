// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi decision-40 in the session (ps4-abi ABI-136.18): the FreeBSD page matched to a function and how, a
//! person's match, the sections carried and the paragraphs chosen of each, and each section as the
//! Sony page would carry it with what check would refuse of it. Nothing is decided here: the match,
//! the paragraphs, the default choice and the refusals are [`atlas_external::freebsd_carry`]'s, and the
//! page is [`Session::manual_page_with`], `ps4-abi manuals`' own code.

use serde::Serialize;
use serde_json::{json, Map, Value};

use atlas_external::freebsd_carry::{self, ErrorItem, Match, Paragraph, SECTIONS};

use crate::{refuse, unsource, Refusal, Session};

/// A refusal of check's, as its code and its words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CarryRefusal {
    pub code: String,
    pub message: String,
}

/// One paragraph of a section that may be carried.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CarryParagraph {
    /// Its id, what names/ records ([`freebsd_carry::Paragraph`]).
    pub id: String,
    /// Its mdoc lines as the Sony page would carry them, Sony's name in place of the page's.
    pub lines: Vec<String>,
    /// Chosen: in names/ where the section is carried, else chosen by default.
    pub ticked: bool,
    /// Chosen by default: it names no parameter the entry lacks.
    pub default: bool,
    /// The parameters it names with `.Fa` that the entry has none of.
    pub lacking: Vec<String>,
    /// check's refusal of it, where it is ticked and names one.
    pub refused: Option<CarryRefusal>,
    /// The error it lists, where it is an entry of an errno-wrapper's ERRORS (decision-17): its id
    /// is then the entry's key.
    pub error: Option<CarryError>,
}

/// An error of an errno-wrapper's ERRORS as the function returns it (decision-17).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CarryError {
    /// FreeBSD's name: `EINVAL`.
    pub code: String,
    /// Its constant in orbis/kernel_error.h, `ORBIS_KERNEL_ERROR_EINVAL`, and the value, 0x80020016;
    /// `None` where FreeBSD's errno.h does not define it.
    pub constant: Option<String>,
    pub value: Option<u32>,
}

/// One section that may be carried.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CarrySection {
    /// `DESCRIPTION`, `RETURN VALUES`, `ERRORS`.
    pub section: String,
    /// The part of a route's path that names it: `description`, `return-values`, `errors`.
    pub slug: String,
    pub carried: bool,
    pub paragraphs: Vec<CarryParagraph>,
    /// The Sony page in mdoc with the ticked paragraphs carried, as `ps4-abi manuals` would write
    /// it; `Err` why none is written.
    pub page: Result<String, String>,
    /// What check refuses of carrying the ticked paragraphs: empty where they may be carried.
    pub refused: Vec<CarryRefusal>,
    /// Carried entry by entry: an errno-wrapper's ERRORS, each error the value it returns
    /// (decision-17).
    pub by_entry: bool,
}

/// What the doc and errors steps offer (ps4-abi decision-40).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Carry {
    /// The person's `freebsd_page`, as written, or `None`.
    pub chosen: Option<String>,
    /// The page matched and how, or `None`.
    pub matched: Option<Match>,
    pub sections: Vec<CarrySection>,
    /// Why no pinned tree is read, where none is.
    pub missing: Option<String>,
}

/// One page of the pinned trees a search finds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PageHit {
    pub name: String,
    pub section: String,
    /// `name(section)`, what `freebsd_page` is written as.
    pub reference: String,
    /// Its one-line description (`.Nd`), where external/freebsd-man has one.
    pub description: Option<String>,
    pub tree: String,
}

/// A section's part of a path: `RETURN VALUES` is `return-values`.
pub fn slug(section: &str) -> String {
    section.to_lowercase().replace(' ', "-")
}

/// The section a path's part names.
pub fn section_of(slug_text: &str) -> Option<&'static str> {
    SECTIONS.iter().copied().find(|s| slug(s) == slug_text)
}

/// The most pages a search answers.
pub const SEARCH_LIMIT: usize = 40;

/// `carry` as names/ writes it: each section in [`SECTIONS`]' order with its paragraphs, ERRORS
/// with its entries where `by_entry` (an errno-wrapper's, decision-17); `None` for none.
fn carry_value(carry: &[(String, Vec<String>)], by_entry: bool) -> Option<Value> {
    let list: Vec<Value> = SECTIONS
        .iter()
        .filter_map(|s| carry.iter().find(|(x, ids)| x == s && !ids.is_empty()))
        .map(|(s, ids)| match s.as_str() {
            "ERRORS" if by_entry => json!({"section": s, "errors": ids}),
            _ => json!({"section": s, "paragraphs": ids}),
        })
        .collect();
    (!list.is_empty()).then_some(Value::Array(list))
}

impl Session {
    fn names_entry(&self, nid: &str) -> Option<&Value> {
        self.function_entry(nid)
            .map(|i| &self.lib.names["functions"][i])
    }

    /// The page `nid` is matched to (ps4-abi decision-40): the person's `freebsd_page`, else the measurement's.
    pub fn freebsd_match(&self, nid: &str) -> Option<Match> {
        let docs = self.docs.as_ref().ok()?;
        freebsd_carry::matched(
            docs,
            nid,
            self.lib.measured["functions"].get(nid),
            self.names_entry(nid),
            &|n| self.lib.known.get(n).map(|k| k.name.clone()),
        )
    }

    /// check's refusals of the entry of `nid` in `names_doc` (ps4-abi decision-40), those of its carry.
    fn carry_refusals(&self, names_doc: &Map<String, Value>, nid: &str) -> Vec<CarryRefusal> {
        let Ok(docs) = &self.docs else {
            return Vec::new();
        };
        let function = names_doc["functions"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|e| e["function"].as_str().map(atlas_shared::nid) == Some(nid.to_string()))
            .and_then(|e| e["function"].as_str())
            .unwrap_or_default()
            .to_string();
        let at = format!("functions.{function}.carry");
        atlas_choices::carry::faults(
            names_doc,
            &self.lib.measured,
            &|n| self.lib.known.get(n).map(|k| k.name.clone()),
            docs,
        )
        .into_iter()
        .filter(|f| f.at.starts_with(&at))
        .map(|f| CarryRefusal {
            code: f.code.to_string(),
            message: f.message,
        })
        .collect()
    }

    /// Whether `nid` is a measured errno-wrapper, whose ERRORS is carried entry by entry, each
    /// error the value it returns (decision-17).
    pub fn errno_wrapper(&self, nid: &str) -> bool {
        self.lib.measured["functions"]
            .get(nid)
            .is_some_and(atlas_external::errno::is_wrapper)
    }

    /// The entries of the ERRORS of the page matched to `nid` (decision-17), from `text`.
    fn error_items(text: Option<&freebsd_carry::Carried>) -> Vec<ErrorItem> {
        freebsd_carry::error_items(
            text.and_then(|t| t.sections.get("ERRORS"))
                .map(Vec::as_slice)
                .unwrap_or_default(),
        )
    }

    /// The sections the entry of `nid` carries now, each with the ids of its paragraphs chosen; an
    /// errno-wrapper's ERRORS with the keys of its entries, those of the paragraphs it carries
    /// where it carries paragraphs (decision-17).
    fn carried_now(&self, nid: &str) -> Vec<(String, Vec<String>)> {
        let wrapper = self.errno_wrapper(nid);
        let mut items = None;
        freebsd_carry::carry(self.names_entry(nid))
            .into_iter()
            .map(|c| {
                let ids: Vec<String> = match (wrapper && c.section == "ERRORS", c.errors.is_empty())
                {
                    (true, false) | (false, false) => {
                        c.errors.iter().map(|k| k.to_string()).collect()
                    }
                    (true, true) => items
                        .get_or_insert_with(|| {
                            let text = self
                                .freebsd_match(nid)
                                .and_then(|m| self.docs.as_ref().ok()?.carried_text(&m).ok());
                            Self::error_items(text.as_ref())
                        })
                        .iter()
                        .filter(|i| c.paragraphs.contains(&i.paragraph.as_str()))
                        .map(|i| i.key.clone())
                        .collect(),
                    (false, true) => c.paragraphs.iter().map(|p| p.to_string()).collect(),
                };
                (c.section.to_string(), ids)
            })
            .collect()
    }

    /// The names with the entry of `nid` carrying exactly `carry`; `None` without an entry.
    fn names_carrying(
        &self,
        nid: &str,
        carry: &[(String, Vec<String>)],
    ) -> Option<Map<String, Value>> {
        let i = self.function_entry(nid)?;
        let by_entry = self.errno_wrapper(nid);
        let mut names = self.lib.names.clone();
        let entry = names["functions"][i].as_object_mut()?;
        match carry_value(carry, by_entry) {
            None => entry.remove("carry"),
            Some(v) => entry.insert("carry".into(), v),
        };
        Some(names)
    }

    /// What the doc and errors steps offer for `nid`: the page matched and how, and each section
    /// with its paragraphs, those chosen (or, not carried yet, those chosen by default) ticked, the
    /// Sony page carrying them, and what check refuses of them.
    pub fn carry(&self, nid: &str) -> Carry {
        let entry = self.names_entry(nid);
        let now = self.carried_now(nid);
        let m = self.freebsd_match(nid);
        let text = match (&self.docs, &m) {
            (Ok(docs), Some(m)) => docs.carried_text(m).ok(),
            _ => None,
        };
        let wrapper = self.errno_wrapper(nid);
        let errnos = self.docs.as_ref().ok().and_then(|d| d.errnos.clone());
        let sections = SECTIONS
            .iter()
            .map(|s| {
                let by_entry = wrapper && *s == "ERRORS";
                // decision-17: an errno-wrapper's ERRORS offers its entries, each an "id" by its key.
                let items = if by_entry {
                    Self::error_items(text.as_ref())
                } else {
                    Vec::new()
                };
                let paras: Vec<Paragraph> = if by_entry {
                    items
                        .iter()
                        .map(|i| Paragraph {
                            id: i.key.clone(),
                            lines: i.lines.clone(),
                        })
                        .collect()
                } else {
                    text.as_ref()
                        .and_then(|t| t.sections.get(*s).cloned())
                        .unwrap_or_default()
                };
                let carried = now.iter().find(|(x, _)| x == s).map(|(_, ids)| ids.clone());
                let defaults = entry
                    .map(|e| freebsd_carry::default_paragraphs(e, &paras))
                    .unwrap_or_default();
                let ticked = carried.clone().unwrap_or_else(|| defaults.clone());
                let record = self.lib.measured["functions"].get(nid);
                let refused: Vec<CarryRefusal> = match (&m, &text, entry) {
                    (_, _, None) => vec![CarryRefusal {
                        code: "no-entry".into(),
                        message: "name the function first: a carry is written in its names entry"
                            .into(),
                    }],
                    (None, _, _) | (_, None, _) => vec![CarryRefusal {
                        code: "carry-unmatched".into(),
                        message: "no FreeBSD page is matched to the function, by measurement or \
                                  by a person's freebsd_page: nothing can be carried"
                            .into(),
                    }],
                    (Some(m), Some(text), Some(e)) => {
                        let ids: Vec<&str> = ticked.iter().map(String::as_str).collect();
                        if by_entry {
                            freebsd_carry::error_faults(e, m, text, &ids)
                        } else {
                            freebsd_carry::section_faults(e, record, m, text, s, &ids)
                        }
                            .into_iter()
                            .map(|(code, message)| CarryRefusal {
                                code: code.into(),
                                message,
                            })
                            .collect()
                    }
                };
                let page = match self.names_carrying(nid, &[(s.to_string(), ticked.clone())]) {
                    Some(_) if ticked.is_empty() => Err("no paragraph is ticked".to_string()),
                    Some(names) => self.manual_page_with(&names, nid),
                    None => Err("name the function first".to_string()),
                };
                let sony = entry
                    .and_then(|e| e["function"].as_str())
                    .unwrap_or_default();
                let paragraphs = paras
                    .iter()
                    .map(|p| {
                        let lacking = entry
                            .map(|e| freebsd_carry::lacking(e, p))
                            .unwrap_or_default();
                        let is_ticked = ticked.contains(&p.id);
                        let lines = match (&errnos, by_entry) {
                            (Some(e), true) => freebsd_carry::for_kernel(&p.lines, e),
                            _ => p.lines.clone(),
                        };
                        let error = by_entry.then(|| {
                            let code = freebsd_carry::key_error(&p.id).to_string();
                            let known = errnos.as_ref().and_then(|e| e.get(&code));
                            CarryError {
                                constant: known.map(|e| e.constant()),
                                value: known.map(|e| e.value()),
                                code,
                            }
                        });
                        CarryParagraph {
                            id: p.id.clone(),
                            error,
                            lines: m.as_ref().map_or_else(
                                || lines.clone(),
                                |m| freebsd_carry::for_sony(&lines, &m.name, sony),
                            ),
                            ticked: is_ticked,
                            default: defaults.contains(&p.id),
                            refused: (is_ticked && !lacking.is_empty()).then(|| CarryRefusal {
                                code: "carry-unknown-parameter".into(),
                                message: format!(
                                    "names {} with .Fa, and the entry has no parameter of that name",
                                    lacking.join(", ")
                                ),
                            }),
                            lacking,
                        }
                    })
                    .collect();
                CarrySection {
                    section: s.to_string(),
                    slug: slug(s),
                    carried: carried.is_some(),
                    paragraphs,
                    page,
                    refused,
                    by_entry,
                }
            })
            .collect();
        Carry {
            chosen: entry
                .and_then(|e| e["freebsd_page"].as_str())
                .map(str::to_string),
            matched: m,
            sections,
            missing: self.docs.as_ref().err().cloned(),
        }
    }

    /// The pages of the pinned trees whose name or one-line description holds `query`, ignoring
    /// case: a name that is `query` first, then one that begins with it, then the rest, each once.
    pub fn freebsd_page_search(&self, query: &str) -> Vec<PageHit> {
        let q = query.trim().to_lowercase();
        let Ok(docs) = &self.docs else {
            return Vec::new();
        };
        if q.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<(u8, PageHit)> = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for tree in &docs.trees {
            for (name, section) in tree.files.keys() {
                let description = tree
                    .descriptions
                    .get(name)
                    .filter(|d| d.section == *section)
                    .map(|d| d.text.clone());
                let lower = name.to_lowercase();
                let rank = if lower == q {
                    0
                } else if lower.starts_with(&q) {
                    1
                } else if lower.contains(&q)
                    || description
                        .as_deref()
                        .is_some_and(|d| d.to_lowercase().contains(&q))
                {
                    2
                } else {
                    continue;
                };
                if !seen.insert((name.clone(), section.clone())) {
                    continue;
                }
                hits.push((
                    rank,
                    PageHit {
                        reference: format!("{name}({section})"),
                        name: name.clone(),
                        section: section.clone(),
                        description,
                        tree: tree.label.clone(),
                    },
                ));
            }
        }
        hits.sort_by(|a, b| (a.0, &a.1.name, &a.1.section).cmp(&(b.0, &b.1.name, &b.1.section)));
        hits.into_iter()
            .take(SEARCH_LIMIT)
            .map(|(_, h)| h)
            .collect()
    }

    /// A person's match of `nid` to a FreeBSD page (ps4-abi decision-40): `name(section)`, `none` to remove
    /// a wrong automatic match, empty to take the person's match back. ⚠ A page no pinned tree has
    /// is refused, as check refuses it. `Ok(true)` when one was set, which then needs its source.
    pub fn set_freebsd_page(&mut self, nid: &str, text: &str) -> Result<bool, Refusal> {
        let text = text.trim();
        if let Some((name, section)) = atlas_external::page_ref(text) {
            match &self.docs {
                Err(missing) => return refuse(format!("{missing}: {text} cannot be checked")),
                Ok(docs) if !docs.has_page(name, section) => {
                    return refuse(format!(
                        "freebsd-page-not-pinned: {text} is no page in a FreeBSD tree pins.toml \
                         pins (decision-40)"
                    ))
                }
                Ok(_) => {}
            }
        }
        self.checked(|s| {
            let entry = s.function_mut(nid)?;
            unsource(entry, &[json!("freebsd_page")]);
            if text.is_empty() {
                entry.remove("freebsd_page");
            } else {
                entry.insert("freebsd_page".into(), json!(text));
            }
            s.lib.touch();
            Ok(!text.is_empty())
        })
    }

    /// Set the entry of `nid` to carry `carry`, refused where check refuses it, naming the code:
    /// nothing is kept that a save would then refuse.
    fn set_carry(&mut self, nid: &str, carry: Vec<(String, Vec<String>)>) -> Result<(), Refusal> {
        if let Err(why) = &self.docs {
            return refuse(format!("{why}: a carry cannot be checked"));
        }
        let names = self
            .names_carrying(nid, &carry)
            .ok_or_else(|| Refusal("name the function first".into()))?;
        if let Some(r) = self.carry_refusals(&names, nid).into_iter().next() {
            return refuse(format!("{}: {}", r.code, r.message));
        }
        let by_entry = self.errno_wrapper(nid);
        self.checked(|s| {
            let entry = s.function_mut(nid)?;
            match carry_value(&carry, by_entry) {
                None => entry.remove("carry"),
                Some(v) => entry.insert("carry".into(), v),
            };
            s.lib.touch();
            Ok(())
        })
    }

    /// `section` carried from the page matched to `nid`, with the paragraphs chosen by default
    /// (ps4-abi decision-40), or no longer. ⚠ Refused where check would refuse it, and where no paragraph
    /// is chosen by default: then one is ticked by hand. `Ok(true)` when it is carried afterwards.
    pub fn toggle_carry(&mut self, nid: &str, section: &str) -> Result<bool, Refusal> {
        let section = self.section_named(section)?;
        let mut carry = self.carried_now(nid);
        if carry.iter().any(|(s, _)| s == section) {
            carry.retain(|(s, _)| s != section);
            self.set_carry(nid, carry)?;
            return Ok(false);
        }
        if self.freebsd_match(nid).is_none() {
            return refuse(
                "carry-unmatched: no FreeBSD page is matched to the function, by measurement or by \
                 a person's freebsd_page: nothing can be carried (decision-40)",
            );
        }
        let defaults = self.defaults(nid, section);
        if defaults.is_empty() {
            return refuse(format!(
                "nothing of {section} is chosen by default (each paragraph or entry names a \
                 parameter the entry lacks, or there is none): tick one"
            ));
        }
        carry.push((section.to_string(), defaults));
        self.set_carry(nid, carry)?;
        Ok(true)
    }

    /// `section` carried from the page matched to `nid` with exactly the paragraphs (an
    /// errno-wrapper's ERRORS: the entries) `ids`, in the page's order, as they were ticked on the
    /// manual page before it was accepted (ATL-55.8). ⚠ Refused where check would refuse it, and
    /// where none is ticked.
    pub fn carry_chosen(
        &mut self,
        nid: &str,
        section: &str,
        ids: &[String],
    ) -> Result<(), Refusal> {
        let section = self.section_named(section)?;
        if ids.is_empty() {
            return refuse(format!(
                "nothing of {section} is ticked: tick what to carry"
            ));
        }
        if self.freebsd_match(nid).is_none() {
            return refuse(
                "carry-unmatched: no FreeBSD page is matched to the function, by measurement or by \
                 a person's freebsd_page: nothing can be carried (decision-40)",
            );
        }
        let order: Vec<String> = self
            .carry(nid)
            .sections
            .into_iter()
            .find(|s| s.section == section)
            .map(|s| s.paragraphs.into_iter().map(|p| p.id).collect())
            .unwrap_or_default();
        if let Some(gone) = ids.iter().find(|i| !order.contains(i)) {
            return refuse(format!("{section} has no paragraph or entry {gone}"));
        }
        let mut chosen = ids.to_vec();
        chosen.sort_by_key(|x| order.iter().position(|o| o == x).unwrap_or(usize::MAX));
        chosen.dedup();
        let mut carry = self.carried_now(nid);
        carry.retain(|(s, _)| s != section);
        carry.push((section.to_string(), chosen));
        self.set_carry(nid, carry)
    }

    /// Paragraph `id` of `section` ticked, or no longer (ps4-abi decision-40): a section not carried yet is
    /// carried with it and the paragraphs chosen by default; the last dropped drops the section.
    /// ⚠ Refused where check would refuse it. `Ok(true)` when it is ticked afterwards.
    pub fn toggle_paragraph(
        &mut self,
        nid: &str,
        section: &str,
        id: &str,
    ) -> Result<bool, Refusal> {
        let section = self.section_named(section)?;
        let mut carry = self.carried_now(nid);
        let ticked = match carry.iter_mut().find(|(s, _)| s == section) {
            Some((_, ids)) if ids.iter().any(|x| x == id) => {
                ids.retain(|x| x != id);
                false
            }
            Some((_, ids)) => {
                ids.push(id.to_string());
                true
            }
            None => {
                let mut ids = self.defaults(nid, section);
                let ticked = !ids.iter().any(|x| x == id);
                if ticked {
                    ids.push(id.to_string());
                } else {
                    ids.retain(|x| x != id);
                }
                carry.push((section.to_string(), ids));
                ticked
            }
        };
        // In the page's order.
        let order: Vec<String> = self
            .carry(nid)
            .sections
            .into_iter()
            .find(|s| s.section == section)
            .map(|s| s.paragraphs.into_iter().map(|p| p.id).collect())
            .unwrap_or_default();
        for (s, ids) in &mut carry {
            if s == section {
                ids.sort_by_key(|x| order.iter().position(|o| o == x).unwrap_or(usize::MAX));
            }
        }
        self.set_carry(nid, carry)?;
        Ok(ticked)
    }

    fn section_named(&self, section: &str) -> Result<&'static str, Refusal> {
        SECTIONS
            .iter()
            .copied()
            .find(|s| *s == section)
            .ok_or_else(|| {
                Refusal(format!(
                    "{section:?} is not a section that may be carried: {}",
                    SECTIONS.join(", ")
                ))
            })
    }

    /// The paragraphs of `section` chosen by default for `nid` (ps4-abi decision-40).
    fn defaults(&self, nid: &str, section: &str) -> Vec<String> {
        self.carry(nid)
            .sections
            .into_iter()
            .find(|s| s.section == section)
            .map(|s| {
                s.paragraphs
                    .into_iter()
                    .filter(|p| p.default)
                    .map(|p| p.id)
                    .collect()
            })
            .unwrap_or_default()
    }
}
