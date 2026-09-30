//! ATL-2.5: the layouts and the module state of a recording, what of them has no recorded answer,
//! and an applied edit's effect on them as far as a name goes. A split or a merge changes what is
//! measured, which the fake does not do: it is answered as recorded and changes nothing shown.

use atlas_api::{Edit, Part, StepKind, StepState};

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
            } => {
                for (library, ranges) in &mut r.module_state {
                    if *library != function.library {
                        continue;
                    }
                    for range in ranges.iter_mut().filter(|g| g.start == *at) {
                        range.structure = Some(name.clone());
                    }
                }
                for ((library, start, _), steps) in &mut r.range_steps {
                    if *library != function.library || start != at {
                        continue;
                    }
                    for s in &mut steps.steps {
                        if s.kind == StepKind::Structure {
                            s.text.clone_from(name);
                            s.state = StepState::Done;
                        }
                    }
                }
            }
            _ => {}
        }
    }
}
