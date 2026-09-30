//! StepRow: one step that settles a function, its state as a mark.

use egui::{Response, RichText, Sense, Ui};

use atlas_api::{Step, StepState};

use crate::theme::Theme;

/// One step; the whole row is its button, labelled `step <label>` for accessibility and tests.
pub fn step_row(ui: &mut Ui, t: &Theme, step: &Step, current: bool) -> Response {
    let (mark, colour) = match step.state {
        StepState::Done => ("✓", t.green),
        StepState::Current => ("▸", t.teal),
        StepState::Todo => ("○", t.muted),
        StepState::Waiting => ("◐", t.amber),
        StepState::Unsourced => ("×", t.red),
    };
    let fill = if current {
        t.sel
    } else {
        egui::Color32::TRANSPARENT
    };
    let inner = egui::Frame::new()
        .fill(fill)
        .corner_radius(t.radius_small)
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                // Not selectable: a press on the text is the row's.
                ui.add(egui::Label::new(RichText::new(mark).color(colour)).selectable(false));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.horizontal_wrapped(|ui| {
                        ui.add(
                            egui::Label::new(RichText::new(&step.label).color(t.bright))
                                .selectable(false),
                        );
                        ui.add(
                            egui::Label::new(RichText::new(&step.text).color(t.soft))
                                .selectable(false),
                        );
                    });
                    if !step.why.is_empty() && step.state != StepState::Done {
                        ui.add(
                            egui::Label::new(RichText::new(&step.why).size(t.small).color(t.dim))
                                .wrap()
                                .selectable(false),
                        );
                    }
                });
            });
        });
    let r = ui.interact(
        inner.response.rect,
        inner.response.id.with("step"),
        Sense::click(),
    );
    let label = format!("step {}", step.label);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
    r
}
