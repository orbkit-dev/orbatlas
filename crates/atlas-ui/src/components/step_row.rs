//! StepRow: one step that settles a function, its state as a mark.

use egui::{Response, RichText, Sense, Ui};

use atlas_api::{Step, StepState, StepTake};

use crate::theme::Theme;

/// One step; the whole row is its button, labelled `step <label>` for accessibility and tests.
/// A step whose value has a best proposal (ATL-22) carries `Take <value>` at its right end,
/// labelled `step <label>: Take <value>`, outside the row's own button. The row's response, and
/// whether Take was clicked.
pub fn step_row(ui: &mut Ui, t: &Theme, step: &Step, current: bool) -> (Response, bool) {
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
    let mut take: Option<Response> = None;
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
                match &step.take {
                    Some(p) => {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                            take = Some(take_button(ui, t, step, p));
                            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                                texts(ui, t, step);
                            });
                        });
                    }
                    None => {
                        ui.vertical(|ui| texts(ui, t, step));
                    }
                }
            });
        });
    // The row's button stops short of Take, so the two never cover each other.
    let mut rect = inner.response.rect;
    if let Some(b) = &take {
        rect.max.x = rect.max.x.min(b.rect.min.x - 4.0);
    }
    let r = ui.interact(rect, inner.response.id.with("step"), Sense::click());
    let label = format!("step {}", crate::words::step(step));
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
    (r, take.is_some_and(|b| b.clicked()))
}

/// The step's label and text, and why it stands where it does.
fn texts(ui: &mut Ui, t: &Theme, step: &Step) {
    ui.spacing_mut().item_spacing.y = 1.0;
    ui.horizontal_wrapped(|ui| {
        let label = crate::words::step(step);
        ui.add(egui::Label::new(RichText::new(label).color(t.bright)).selectable(false));
        let text = crate::words::plain(&step.text);
        ui.add(egui::Label::new(RichText::new(text).color(t.soft)).selectable(false));
    });
    if !step.why.is_empty() && step.state != StepState::Done {
        ui.add(
            egui::Label::new(
                RichText::new(crate::words::plain(&step.why))
                    .size(t.small)
                    .color(t.dim),
            )
            .wrap()
            .selectable(false),
        )
        .on_hover_text(crate::words::precise(&step.why));
    }
}

/// `Take <value>`, where it comes from on hover.
fn take_button(ui: &mut Ui, t: &Theme, step: &Step, p: &StepTake) -> Response {
    let words = format!("Take {}", p.value);
    let r = ui
        .add(egui::Button::new(RichText::new(&words).size(t.small)))
        .on_hover_text(crate::words::plain(&p.from.join("\n")));
    let label = format!("step {}: {words}", crate::words::step(step));
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
    r
}
