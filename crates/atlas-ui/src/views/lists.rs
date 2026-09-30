//! The functions list and the steps of the function selected.

use egui::{RichText, Ui};
use egui_extras::{Column, TableBuilder};

use atlas_api::Atlas;

use crate::components::step_row;
use crate::theme::Theme;
use crate::Selection;

pub fn functions(ui: &mut Ui, t: &Theme, atlas: &dyn Atlas, sel: &mut Selection) {
    let functions = atlas.functions();
    TableBuilder::new(ui)
        .striped(false)
        .column(Column::remainder().at_least(160.0))
        .column(Column::auto())
        .header(20.0, |mut h| {
            h.col(|ui| {
                ui.label(RichText::new("function").size(t.small).color(t.muted));
            });
            h.col(|ui| {
                ui.label(RichText::new("NID").size(t.small).color(t.muted));
            });
        })
        .body(|mut body| {
            for (f, name) in &functions {
                body.row(22.0, |mut row| {
                    let on = sel.function.as_ref() == Some(f);
                    row.col(|ui| {
                        let text = RichText::new(name).color(if on { t.bright } else { t.fg });
                        if ui.selectable_label(on, text).clicked() {
                            sel.function = Some(f.clone());
                            sel.token = None;
                        }
                    });
                    row.col(|ui| {
                        ui.label(RichText::new(&f.function).size(t.small).color(t.dim));
                    });
                });
            }
        });
}

pub fn steps(ui: &mut Ui, t: &Theme, atlas: &dyn Atlas, sel: &Selection) {
    let Some(f) = &sel.function else { return };
    match atlas.steps(atlas.revision(), f) {
        Ok(s) => {
            ui.label(
                RichText::new(format!("{} of {} steps done", s.done, s.total))
                    .size(t.small)
                    .color(t.muted),
            );
            let current = s
                .steps
                .iter()
                .position(|x| x.state != atlas_api::StepState::Done);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for (i, step) in s.steps.iter().enumerate() {
                        step_row(ui, t, step, current == Some(i));
                    }
                });
        }
        Err(r) => {
            ui.label(RichText::new(r.to_string()).color(t.red));
        }
    }
}
