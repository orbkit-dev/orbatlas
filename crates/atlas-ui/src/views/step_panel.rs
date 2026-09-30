//! The steps of a structure, a range or a set, as the function view's: the list on top, the step
//! shown below it with its Fill in and its Evidence. The step shown is the one picked, else the
//! one to do next.

use egui::{RichText, Ui};

use atlas_api::{Cited, Evidence, SourceLine, Step, StepItem, StepList, StepState};

use crate::components::{chip, step_row, Tone};
use crate::theme::Theme;

/// A chip's tone by what its source is: a measurement, FreeBSD's, or a person's.
pub fn tone_of(kind: &str) -> Tone {
    match kind {
        "measurement" | "measured" => Tone::Amber,
        "freebsd" => Tone::Teal,
        _ => Tone::Green,
    }
}

/// Every source of what a step or a field holds, as chips with their whole text on hover.
pub fn chips(ui: &mut Ui, t: &Theme, cited: &[Cited]) {
    for c in cited {
        chip(ui, t, &c.label, tone_of(&c.kind), Some(&c.text));
    }
}

#[derive(Default)]
pub struct StepPanel {
    /// The step picked, where one was.
    pub picked: Option<usize>,
    /// The Evidence tab rather than the Fill in.
    pub evidence: bool,
}

impl StepPanel {
    /// The step shown: the one picked, else the current one, else the first.
    pub fn shown(&self, list: &StepList) -> Option<usize> {
        let n = list.steps.len();
        if n == 0 {
            return None;
        }
        Some(match self.picked {
            Some(i) if i < n => i,
            _ => list.current.filter(|c| *c < n).unwrap_or(0),
        })
    }

    /// The steps' head and list. True when a step was picked this frame.
    pub fn list(&mut self, ui: &mut Ui, t: &Theme, list: &StepList) -> bool {
        let shown = self.shown(list);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(&list.name).color(t.bright).strong());
            crate::components::badge(ui, t, &list.group.replace('_', " "));
            ui.label(
                RichText::new(format!("{} of {} steps", list.done, list.total))
                    .size(t.small)
                    .color(t.dim),
            );
        });
        let mut picked = false;
        ui.spacing_mut().item_spacing.y = 2.0;
        for (i, s) in list.steps.iter().enumerate() {
            let step = Step {
                label: s.label.clone(),
                text: s.text.clone(),
                state: s.state,
                why: String::new(),
                kind: String::new(),
                position: None,
                form: false,
                open: Vec::new(),
                notes: Vec::new(),
            };
            let r = step_row(ui, t, &step, shown == Some(i));
            if r.clicked() {
                self.picked = Some(i);
                picked = true;
            }
        }
        picked
    }

    /// The Fill in and Evidence tabs of the step shown. True for the Fill in.
    pub fn tabs(&mut self, ui: &mut Ui, t: &Theme, step: &StepItem) -> bool {
        ui.horizontal(|ui| {
            if ui.selectable_label(!self.evidence, "Fill in").clicked() {
                self.evidence = false;
            }
            if ui
                .selectable_label(self.evidence, "Evidence for it")
                .clicked()
            {
                self.evidence = true;
            }
            ui.label(
                RichText::new(format!("step: {}", step.label))
                    .size(t.small)
                    .color(t.dim),
            );
        });
        !self.evidence
    }
}

/// Why a step is where it is; a warning (⚠) in amber, a wait in amber too.
pub fn why(ui: &mut Ui, t: &Theme, step: &StepItem) {
    if step.why.is_empty() {
        return;
    }
    let colour = if step.why.starts_with('⚠') || step.state == StepState::Waiting {
        t.amber
    } else {
        t.soft
    };
    ui.add(egui::Label::new(RichText::new(&step.why).color(colour)).wrap());
}

/// The Evidence tab: what bears on the step, and nothing else.
pub fn evidence(ui: &mut Ui, t: &Theme, step: &StepItem) {
    why(ui, t, step);
    for o in &step.open {
        let mark = if o.person { "✎" } else { "○" };
        ui.add(
            egui::Label::new(
                RichText::new(format!("{mark} {} — {}", o.what, o.methods))
                    .size(t.small)
                    .color(t.soft),
            )
            .wrap(),
        );
    }
    for e in &step.evidence {
        let text = match e {
            Evidence::Finding { text } => text.clone(),
            Evidence::Access { index } => format!("measured access {index} (ABI-152)"),
            Evidence::Candidates => {
                "the measured candidate ranges (ABI-152): a proposal, never a structure".into()
            }
        };
        ui.add(egui::Label::new(RichText::new(text).size(t.small).color(t.fg)).wrap());
    }
    if step.evidence.is_empty() && step.open.is_empty() {
        ui.label(
            RichText::new("nothing measured bears on this step")
                .size(t.small)
                .color(t.dim),
        );
    }
}

/// The source an edit is written with: a pick of those the subject offers, one line each.
/// `None` where none is offered.
pub fn source_pick(
    ui: &mut Ui,
    t: &Theme,
    id: &str,
    sources: &[SourceLine],
    picked: &mut usize,
) -> Option<SourceLine> {
    if sources.is_empty() {
        ui.label(
            RichText::new("no source is offered for this subject")
                .size(t.small)
                .color(t.red),
        );
        return None;
    }
    *picked = (*picked).min(sources.len() - 1);
    egui::ComboBox::new(id, "source")
        .selected_text(&sources[*picked].label)
        .width(260.0)
        .show_ui(ui, |ui| {
            for (i, s) in sources.iter().enumerate() {
                ui.selectable_value(picked, i, &s.label);
            }
        });
    sources.get(*picked).cloned()
}

/// A single-line field labelled for accessibility by `label`.
pub fn field(ui: &mut Ui, label: &str, text: &mut String, hint: &str) -> egui::Response {
    ui.horizontal(|ui| {
        ui.label(label);
        let r = ui.add(
            egui::TextEdit::singleline(text)
                .hint_text(hint)
                .desired_width(220.0)
                .id_salt(("field", label)),
        );
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, label));
        r
    })
    .inner
}
