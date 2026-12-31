//! ATL-2.5: the layouts and the module state of a recording, what of them has no recorded answer,
//! and an applied edit's effect on them as far as a name, a judgement or a field goes. A split or a merge changes what is
//! measured, which the fake does not do: it is answered as recorded and changes nothing shown.

use atlas_api::{Cited, Edit, LayoutField, Part, StepKind, StepState};

use crate::Fake;

impl Fake {
    /// Every structure listed without its layout or its steps, and every range without its steps.
    pub(crate) fn shape_gaps(&self) -> Vec<String> {
        let r = &self.recording;
        let mut gaps = Vec::new();
        for layouts in &r.layouts {
            for row in &layouts.rows {
                if !r.layout.iter().any(|l| l.key == row.key) {
                    gaps.push(format!("no layout for {}", row.key));
                }
                if !r.layout_steps.iter().any(|(k, _)| *k == row.key) {
                    gaps.push(format!("no steps for {}", row.key));
                }
            }
        }
        for (library, ranges) in &r.module_state {
            for range in ranges {
                let has = r
                    .range_steps
                    .iter()
                    .any(|((l, s, e), _)| l == library && *s == range.start && *e == range.end);
                if !has {
                    gaps.push(format!(
                        "no steps for the range {:#x}..{:#x}",
                        range.start, range.end
                    ));
                }
                let whole = r
                    .range_details
                    .iter()
                    .any(|((l, s, e), _)| l == library && *s == range.start && *e == range.end);
                if !whole {
                    gaps.push(format!(
                        "no detail of the range {:#x}..{:#x}",
                        range.start, range.end
                    ));
                }
            }
        }
        gaps
    }

    pub(crate) fn apply_shape(&mut self, edit: &Edit) {
        let r = &mut self.recording;
        match edit {
            Edit::Structure { layout, name, .. } => {
                for row in r.layouts.iter_mut().flat_map(|l| &mut l.rows) {
                    if row.key == *layout {
                        row.name = Some(name.clone());
                    }
                }
                for l in r.layout.iter_mut().filter(|l| l.key == *layout) {
                    l.name = Some(name.clone());
                }
                for (_, steps) in r.layout_steps.iter_mut().filter(|(k, _)| k == layout) {
                    steps.name.clone_from(name);
                    for s in &mut steps.steps {
                        if s.kind == StepKind::Structure {
                            s.text.clone_from(name);
                            s.state = StepState::Done;
                        }
                    }
                }
            }
            Edit::Opaque { layout, opaque } => {
                for l in r.layout.iter_mut().filter(|l| l.key == *layout) {
                    l.opaque = *opaque;
                }
            }
            Edit::StructureSize { layout, .. } => {
                for l in r.layout.iter_mut().filter(|l| l.key == *layout) {
                    l.opaque = false;
                }
            }
            Edit::BindStructure { layout, rank } => {
                let bound = r
                    .layout
                    .iter()
                    .filter(|l| l.key == *layout)
                    .flat_map(|l| &l.candidates)
                    .find(|c| c.rank == *rank)
                    .map(|c| c.structure.clone());
                let Some(name) = bound else { return };
                for row in r.layouts.iter_mut().flat_map(|l| &mut l.rows) {
                    if row.key == *layout {
                        row.name = Some(name.clone());
                    }
                }
                for l in r.layout.iter_mut().filter(|l| l.key == *layout) {
                    l.name = Some(name.clone());
                    l.candidates.clear();
                }
            }
            Edit::Field {
                layout,
                index,
                part,
                text,
                ..
            } => {
                let mut at = None;
                for l in r.layout.iter_mut().filter(|l| l.key == *layout) {
                    if let Some(f) = l.fields.iter_mut().find(|f| f.index == *index) {
                        match part {
                            Part::Name => f.name.clone_from(text),
                            Part::Type => f.ty.clone_from(text),
                        }
                        at = Some((f.offset, format!("{}: {}", f.name, f.ty)));
                    }
                }
                let Some((offset, words)) = at else { return };
                for (_, steps) in r.layout_steps.iter_mut().filter(|(k, _)| k == layout) {
                    for s in &mut steps.steps {
                        if s.kind == StepKind::Field && s.offset == Some(offset) {
                            s.text.clone_from(&words);
                        }
                    }
                }
            }
            Edit::Global {
                function, at, name, ..
            }
            | Edit::GlobalInstance {
                function, at, name, ..
            } => name_range(r, &function.library, *at, name),
            // The structure over both ranges begins where the first does.
            Edit::MergeRanges {
                function,
                start,
                name,
                ..
            } => name_range(r, &function.library, *start, name),
            // decision-18: the range's image structure is now the API structure of the layout.
            Edit::MoveToStructures { layout } => {
                for (_, d) in r.range_details.iter_mut() {
                    if let Some(ret) = d.returned.as_mut().filter(|t| t.layout == *layout) {
                        ret.moved.clone_from(&ret.structure);
                    }
                }
            }
            Edit::StructureReady { layout, ready } => {
                for l in r.layout.iter_mut().filter(|l| l.key == *layout) {
                    l.ready = *ready;
                }
            }
            Edit::StructureUnsure { layout, unsure } => {
                for l in r.layout.iter_mut().filter(|l| l.key == *layout) {
                    l.unsure = *unsure;
                }
            }
            Edit::RemoveField { layout, index } => {
                let mut gone = None;
                for l in r.layout.iter_mut().filter(|l| l.key == *layout) {
                    if let Some(i) = l.fields.iter().position(|f| f.index == *index) {
                        gone = Some(l.fields.remove(i).offset);
                        for f in l.fields.iter_mut().filter(|f| f.index > *index) {
                            f.index -= 1;
                        }
                    }
                }
                let Some(offset) = gone else { return };
                for (_, steps) in r.layout_steps.iter_mut().filter(|(k, _)| k == layout) {
                    let at = steps
                        .steps
                        .iter()
                        .position(|s| s.kind == StepKind::Field && s.offset == Some(offset));
                    let Some(at) = at else { continue };
                    if steps.steps.remove(at).state == StepState::Done {
                        steps.done = steps.done.saturating_sub(1);
                    }
                    steps.total = steps.total.saturating_sub(1);
                    steps.current = steps.current.map(|c| if c > at { c - 1 } else { c });
                }
            }
            Edit::TakeFreebsd { layout } => {
                for l in r.layout.iter_mut().filter(|l| l.key == *layout) {
                    let Some(p) = &l.freebsd else { continue };
                    let cited = Cited {
                        kind: "freebsd".into(),
                        label: p.at.clone(),
                        text: format!("{} at {}", p.structure, p.at),
                    };
                    l.fields = p
                        .fields
                        .iter()
                        .enumerate()
                        .map(|(index, f)| LayoutField {
                            index,
                            offset: f.offset,
                            name: f.name.clone(),
                            ty: f.ty.clone(),
                            filler: false,
                            cited: vec![cited.clone()],
                            faults: vec![],
                        })
                        .collect();
                    l.opaque = false;
                }
            }
            _ => {}
        }
    }
}

/// The range of `library`'s module state beginning at `at` named `name`, and its structure step.
fn name_range(r: &mut crate::Recording, library: &str, at: u64, name: &str) {
    for (l, ranges) in &mut r.module_state {
        if l != library {
            continue;
        }
        for range in ranges.iter_mut().filter(|g| g.start == at) {
            range.structure = Some(name.into());
        }
    }
    for ((l, start, _), steps) in &mut r.range_steps {
        if l != library || *start != at {
            continue;
        }
        for s in &mut steps.steps {
            if s.kind == StepKind::Structure {
                s.text = name.into();
                s.state = StepState::Done;
            }
        }
    }
}
