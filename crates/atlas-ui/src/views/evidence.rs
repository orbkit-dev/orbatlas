//! The evidence view: what the function and the token selected rest on, as the C marks them, and
//! what bears on the step selected (ATL-2.3).

use egui::{RichText, Ui};

use atlas_api::{Atlas, Said, StepAt};

use super::function::evidence_blocks;
use crate::theme::Theme;
use crate::Selection;

pub fn evidence(ui: &mut Ui, t: &Theme, atlas: &dyn Atlas, sel: &Selection) {
    let Some(f) = &sel.function else {
        ui.label(RichText::new("choose a function").color(t.dim));
        return;
    };
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            marks(ui, t, atlas, sel);
            let Ok(steps) = atlas.steps(atlas.revision(), f) else {
                return;
            };
            // ATL-55.4: the step the card shows, else the one jumped to, else the current.
            let shown = sel
                .shown_step
                .as_ref()
                .filter(|(g, _)| g == f)
                .map(|(_, i)| *i)
                .or(sel.step)
                .or(steps.current)
                .filter(|i| *i < steps.steps.len());
            let Some(i) = shown else {
                return;
            };
            ui.separator();
            ui.label(
                RichText::new(format!(
                    "Evidence for the step {}",
                    crate::words::step(&steps.steps[i])
                ))
                .color(t.muted),
            );
            let at = StepAt {
                function: f.clone(),
                step: i,
            };
            match atlas.step_evidence(atlas.revision(), &at) {
                Ok(blocks) => evidence_blocks(ui, t, &blocks),
                Err(r) => {
                    ui.label(RichText::new(crate::words::refusal(&r)).color(t.red));
                }
            }
        });
}

/// What the function and the token selected rest on, as the C marks them.
fn marks(ui: &mut Ui, t: &Theme, atlas: &dyn Atlas, sel: &Selection) {
    let Some(f) = &sel.function else { return };
    let c = match atlas.function_c(atlas.revision(), f) {
        Ok(c) => c,
        Err(r) => {
            ui.label(RichText::new(crate::words::refusal(&r)).color(t.red));
            return;
        }
    };
    let said_row = |ui: &mut Ui, what: &str, said: &Option<Said>| {
        ui.label(RichText::new(what).color(t.bright));
        match said {
            Some(s) => {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&s.mark).color(t.said(&s.kind)));
                    ui.label(RichText::new(crate::words::plain(&s.words)).color(t.soft))
                        .on_hover_text(crate::words::precise(&s.words));
                });
            }
            None => {
                ui.label(RichText::new("the C marks nothing it rests on").color(t.dim));
            }
        }
    };
    said_row(ui, &c.name, &c.said);
    ui.separator();
    let token = sel
        .token
        .as_ref()
        .filter(|at| at.function == *f)
        .and_then(|at| c.lines.get(at.line)?.tokens.get(at.token));
    match token {
        Some(tok) => said_row(ui, &tok.text, &tok.said),
        None => {
            ui.label(RichText::new("select a token of the C").color(t.dim));
        }
    }
}
