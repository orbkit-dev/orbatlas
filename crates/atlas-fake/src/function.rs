//! ATL-2.3's answers: the function view's queries read from the recording, and the edits of the
//! function view applied to the in-memory copy as far as what those queries show.

use atlas_api::{
    CarryView, CheckAsk, Checked, Declaration, Edit, EvidenceBlock, FieldOf, FillIn, FormFor,
    FunctionId, FunctionList, ListQuery, Refusal, SourceForm, StepAt,
};
use serde::{Deserialize, Serialize};

use crate::Recording;

/// The function view's recorded answers, each a refusal where serve refused.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FunctionViews {
    pub lists: Vec<(ListQuery, Result<FunctionList, Refusal>)>,
    pub declarations: Vec<(FunctionId, Result<Declaration, Refusal>)>,
    pub evidence: Vec<(StepAt, Result<Vec<EvidenceBlock>, Refusal>)>,
    pub fill_ins: Vec<(StepAt, Result<FillIn, Refusal>)>,
    pub carries: Vec<(FunctionId, Result<CarryView, Refusal>)>,
    pub source_forms: Vec<(FormFor, Result<SourceForm, Refusal>)>,
    pub checks: Vec<(CheckAsk, Result<Checked, Refusal>)>,
}

fn find<K: PartialEq, V: Clone>(
    list: &[(K, Result<V, Refusal>)],
    key: &K,
    what: impl FnOnce() -> String,
) -> Result<V, Refusal> {
    list.iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.clone())
        .unwrap_or_else(|| {
            Err(Refusal::NotFound {
                why: format!("{} was not recorded", what()),
            })
        })
}

impl FunctionViews {
    pub fn list(&self, q: &ListQuery) -> Result<FunctionList, Refusal> {
        find(&self.lists, q, || {
            format!(
                "the list of {} ({}, set {}, search {:?})",
                q.library,
                q.view.words(),
                q.set.as_deref().unwrap_or("none"),
                q.search
            )
        })
    }

    pub fn declaration(&self, f: &FunctionId) -> Result<Declaration, Refusal> {
        find(&self.declarations, f, || {
            format!("the declaration of {}", f.function)
        })
    }

    pub fn evidence(&self, at: &StepAt) -> Result<Vec<EvidenceBlock>, Refusal> {
        find(&self.evidence, at, || {
            format!("the evidence of step {}", at.step)
        })
    }

    pub fn fill_in(&self, at: &StepAt) -> Result<FillIn, Refusal> {
        find(&self.fill_ins, at, || {
            format!("the form of step {}", at.step)
        })
    }

    pub fn carry(&self, f: &FunctionId) -> Result<CarryView, Refusal> {
        find(&self.carries, f, || {
            format!("FreeBSD's page of {}", f.function)
        })
    }

    pub fn source_form(&self, of: &FormFor) -> Result<SourceForm, Refusal> {
        find(&self.source_forms, of, || match of {
            FormFor::Part { part, .. } => format!("the source form of {part}"),
            FormFor::Local { local, .. } => {
                format!("the source form of the local {}", local.storage.words())
            }
        })
    }

    pub fn check(&self, ask: &CheckAsk) -> Result<Checked, Refusal> {
        find(&self.checks, ask, || {
            format!(
                "the check of {}",
                ask.pick
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            )
        })
    }

    /// Every query of the function view the recorded functions call for that has no answer.
    pub fn gaps(&self, r: &Recording, gaps: &mut Vec<String>) {
        for c in &r.c {
            let f = &c.function;
            if !self.declarations.iter().any(|(k, _)| k == f) {
                gaps.push(format!("no declaration of {}", c.name));
            }
            if !self.carries.iter().any(|(k, _)| k == f) {
                gaps.push(format!("no FreeBSD page of {}", c.name));
            }
            let listed = self
                .lists
                .iter()
                .any(|(q, _)| q.library == f.library && *q == ListQuery::of(&f.library));
            if !listed {
                gaps.push(format!("no list of {}", f.library));
            }
            let Some(steps) = r.steps.iter().find(|s| s.function == *f) else {
                continue;
            };
            for step in 0..steps.steps.len() {
                let at = StepAt {
                    function: f.clone(),
                    step,
                };
                if !self.evidence.iter().any(|(k, _)| *k == at) {
                    gaps.push(format!("no evidence of step {step} of {}", c.name));
                }
                match self.fill_ins.iter().find(|(k, _)| *k == at) {
                    None => gaps.push(format!("no form of step {step} of {}", c.name)),
                    Some((_, Ok(fill))) => {
                        for field in fill.fields.iter().filter(|x| x.of.sourced()) {
                            let of = FormFor::Part {
                                function: f.clone(),
                                part: field.of.part(),
                            };
                            if !self.source_forms.iter().any(|(k, _)| *k == of) {
                                gaps.push(format!(
                                    "no source form of {} of {}",
                                    field.of.part(),
                                    c.name
                                ));
                            }
                        }
                    }
                    Some(_) => {}
                }
            }
        }
    }

    /// An applied edit's effect on what the function view shows.
    pub fn apply(&mut self, edit: &Edit) {
        match edit {
            Edit::Carry {
                function,
                section,
                carried,
            } => {
                for (f, c) in &mut self.carries {
                    let Ok(c) = c else { continue };
                    if f != function {
                        continue;
                    }
                    for s in c.sections.iter_mut().filter(|s| s.section == *section) {
                        s.carried = *carried;
                    }
                }
            }
            Edit::Paragraph {
                function,
                section,
                paragraph,
                ticked,
            } => {
                for (f, c) in &mut self.carries {
                    let Ok(c) = c else { continue };
                    if f != function {
                        continue;
                    }
                    for s in c.sections.iter_mut().filter(|s| s.section == *section) {
                        s.carried = true;
                        for p in s.paragraphs.iter_mut().filter(|p| p.id == *paragraph) {
                            p.ticked = *ticked;
                        }
                    }
                }
            }
            Edit::Arity {
                function, arity, ..
            } => {
                for (at, fill) in &mut self.fill_ins {
                    let Ok(fill) = fill else { continue };
                    if at.function != *function {
                        continue;
                    }
                    if let Some(a) = &mut fill.arity {
                        a.chosen = Some(*arity);
                    }
                }
            }
            Edit::Returns { function, ty, .. } => {
                self.set_field(function, &FieldOf::Returns, vec![ty.clone()])
            }
            Edit::Param {
                function,
                index,
                part,
                text,
                ..
            } => self.set_field(
                function,
                &FieldOf::Param {
                    index: *index,
                    part: *part,
                },
                vec![text.clone()],
            ),
            Edit::Doc {
                function,
                param,
                text,
                ..
            } => self.set_field(
                function,
                &FieldOf::Doc { param: *param },
                vec![text.clone()],
            ),
            Edit::FunctionName { function, name } => {
                self.set_field(function, &FieldOf::Name, vec![name.clone()])
            }
            _ => {}
        }
    }

    fn set_field(&mut self, function: &FunctionId, of: &FieldOf, value: Vec<String>) {
        for (at, fill) in &mut self.fill_ins {
            let Ok(fill) = fill else { continue };
            if at.function != *function {
                continue;
            }
            for field in fill.fields.iter_mut().filter(|x| x.of == *of) {
                field.value.clone_from(&value);
            }
        }
    }
}
