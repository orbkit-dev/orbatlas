//! ATL-2.3's answers: the function view's queries read from the recording, and the edits of the
//! function view applied to the in-memory copy as far as what those queries show.

use atlas_api::{
    CarryView, CheckAsk, Checked, Declaration, Edit, EvidenceEntry, FieldOf, FillIn, FormFor,
    FunctionId, FunctionList, ListQuery, LocalId, Part, Refusal, SourceForm, StepAt, StepKind,
};
use serde::{Deserialize, Serialize};

use crate::Recording;

/// The function view's recorded answers, each a refusal where serve refused.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FunctionViews {
    pub lists: Vec<(ListQuery, Result<FunctionList, Refusal>)>,
    pub declarations: Vec<(FunctionId, Result<Declaration, Refusal>)>,
    pub evidence: Vec<(StepAt, Result<Vec<EvidenceEntry>, Refusal>)>,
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

/// Every subject the recorded views name with a source (ATL-2.9): each API structure and its
/// fields, each range of module state and its fields, each constant set's value and binding,
/// each global's structure and field, and each value of a merged variable of code not read-only.
pub fn source_subjects(r: &Recording) -> Vec<FormFor> {
    let mut wanted: Vec<FormFor> = Vec::new();

    for (key, list) in &r.layout_steps {
        if list
            .steps
            .iter()
            .any(|s| s.kind == StepKind::Structure && s.form)
        {
            wanted.push(FormFor::Structure {
                layout: key.clone(),
            });
        }
        let fields = r.layout.iter().find(|l| l.key == *key);
        for s in list
            .steps
            .iter()
            .filter(|s| s.kind == StepKind::Field && s.form)
        {
            let index = fields
                .and_then(|l| l.fields.iter().find(|f| Some(f.offset) == s.offset))
                .map(|f| f.index);
            if let Some(index) = index {
                wanted.push(FormFor::Field {
                    layout: key.clone(),
                    index,
                    part: Part::Name,
                });
            }
        }
    }
    for ((library, start, _), list) in &r.range_steps {
        let Some(image) = r
            .functions
            .iter()
            .map(|(f, _)| f)
            .find(|f| f.library == *library)
        else {
            continue;
        };
        for s in list.steps.iter().filter(|s| s.form) {
            match s.kind {
                StepKind::Structure | StepKind::Bind => wanted.push(FormFor::Global {
                    function: image.clone(),
                    at: *start,
                    part: Part::Name,
                }),
                StepKind::Field => wanted.push(FormFor::GlobalField {
                    function: image.clone(),
                    at: *start,
                    offset: s.offset.unwrap_or(0),
                    part: Part::Name,
                }),
                _ => {}
            }
        }
    }
    // ATL-85: each step offering a type of its own asks its values' sources of its function.
    for (_, fill) in &r.function_views.fill_ins {
        if let Some(own) = fill.as_ref().ok().and_then(|f| f.own.as_ref()) {
            let of = FormFor::OwnValue {
                function: own.of.function().clone(),
            };
            if !wanted.contains(&of) {
                wanted.push(of);
            }
        }
    }
    for set in &r.constant_sets {
        wanted.push(FormFor::ConstantValue {
            library: set.library.clone(),
            set: set.name.clone(),
        });
        wanted.push(FormFor::Binding {
            library: set.library.clone(),
            set: set.name.clone(),
        });
    }
    for (at, g) in &r.code_views.globals {
        if let Ok(g) = g {
            wanted.push(FormFor::Global {
                function: at.function.clone(),
                at: g.start,
                part: Part::Name,
            });
            wanted.push(FormFor::GlobalField {
                function: at.function.clone(),
                at: g.start,
                offset: g.offset,
                part: Part::Name,
            });
        }
    }
    for c in r.c.iter().filter(|c| c.banner.is_none()) {
        for v in &c.values {
            if let Some(storage) = &v.storage {
                wanted.push(FormFor::Local {
                    local: LocalId {
                        function: c.function.clone(),
                        storage: storage.clone(),
                    },
                    part: Part::Name,
                });
            }
        }
    }
    wanted.dedup();
    wanted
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

    pub fn evidence(&self, at: &StepAt) -> Result<Vec<EvidenceEntry>, Refusal> {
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
        find(&self.source_forms, of, || {
            format!("the source form of {}", of.words())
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

    /// Every subject the recorded views name with a source that has no source form (ATL-2.9).
    fn subject_gaps(&self, r: &Recording, gaps: &mut Vec<String>) {
        for of in source_subjects(r) {
            if !self.source_forms.iter().any(|(k, _)| *k == of) {
                gaps.push(format!("no source form of {}", of.words()));
            }
        }
    }

    /// Every query of the function view the recorded functions call for that has no answer.
    pub fn gaps(&self, r: &Recording, gaps: &mut Vec<String>) {
        self.subject_gaps(r, gaps);
        for c in
            r.c.iter()
                .filter(|c| !c.function.function.starts_with("fn_"))
        {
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
                chosen,
            } => {
                for (f, c) in &mut self.carries {
                    let Ok(c) = c else { continue };
                    if f != function {
                        continue;
                    }
                    for s in c.sections.iter_mut().filter(|s| s.section == *section) {
                        s.carried = *carried;
                        // ATL-55.8: carried as ticked.
                        if let Some(ids) = chosen {
                            for p in &mut s.paragraphs {
                                p.ticked = ids.contains(&p.id);
                            }
                        }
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
            // ATL-85: a type of its own made from the step: the step's type is the set.
            Edit::ConstantOwn {
                set, of: Some(of), ..
            } => match of {
                // `apply_shape` types it.
                atlas_api::OwnFor::Field { .. } => {}
                atlas_api::OwnFor::Returns { function } => {
                    self.set_field(function, &FieldOf::Returns, vec![set.clone()])
                }
                atlas_api::OwnFor::Param { function, index } => self.set_field(
                    function,
                    &FieldOf::Param {
                        index: *index,
                        part: atlas_api::Part::Type,
                    },
                    vec![set.clone()],
                ),
            },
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
            Edit::SeeAlso {
                function,
                page,
                listed,
            } => {
                for (at, fill) in &mut self.fill_ins {
                    let Ok(fill) = fill else { continue };
                    let Some(s) = fill.see_also.as_mut().filter(|_| at.function == *function)
                    else {
                        continue;
                    };
                    s.listed.retain(|p| p != page);
                    s.proposed.retain(|p| p != page);
                    if *listed {
                        s.listed.push(page.clone());
                    } else {
                        s.proposed.push(page.clone());
                    }
                }
            }
            Edit::Ready { function, ready } => {
                for (at, fill) in &mut self.fill_ins {
                    let Ok(fill) = fill else { continue };
                    if at.function == *function && fill.ready.is_some() {
                        fill.ready = Some(*ready);
                    }
                }
            }
            // A suggestion or a flow taken names the parameter, and types it where it says how.
            Edit::TakeSuggestion {
                function,
                index,
                rank,
            } => {
                let taken = self.suggested(function, *index, |s| {
                    s.suggestions
                        .iter()
                        .find(|x| x.rank == *rank)
                        .map(|x| (x.name.clone(), x.ty.clone()))
                });
                self.named_param(function, *index, taken);
            }
            Edit::AcceptFlow { function, index } => {
                let taken = self.suggested(function, *index, |s| {
                    s.flow.clone().map(|name| (name, None))
                });
                self.named_param(function, *index, taken);
            }
            _ => {}
        }
    }

    /// What `pick` reads of the Fill in of parameter `index` of `function`.
    fn suggested(
        &self,
        function: &FunctionId,
        index: usize,
        pick: impl Fn(&atlas_api::FillIn) -> Option<(String, Option<String>)>,
    ) -> Option<(String, Option<String>)> {
        self.fill_ins.iter().find_map(|(at, fill)| {
            let fill = fill.as_ref().ok()?;
            let param = fill
                .fields
                .iter()
                .any(|x| matches!(x.of, FieldOf::Param { index: i, .. } if i == index));
            (at.function == *function && param)
                .then(|| pick(fill))
                .flatten()
        })
    }

    fn named_param(
        &mut self,
        function: &FunctionId,
        index: usize,
        taken: Option<(String, Option<String>)>,
    ) {
        let Some((name, ty)) = taken else { return };
        let of = |part| FieldOf::Param { index, part };
        self.set_field(function, &of(atlas_api::Part::Name), vec![name]);
        if let Some(ty) = ty {
            self.set_field(function, &of(atlas_api::Part::Type), vec![ty]);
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
