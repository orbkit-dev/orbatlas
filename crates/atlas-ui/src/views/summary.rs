//! ATL-30: a function's summary card above its C: facts only, in sections, each entry a button
//! that goes to the line of the C it is seen on, or follows to the function it names, labelled
//! `summary: <entry>` for accessibility and tests.

use egui::{RichText, Ui};

use atlas_api::{FunctionId, Summary};

use crate::theme::Theme;

/// What a click on an entry asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Clicked {
    Line(usize),
    Function(FunctionId),
}

/// The card, folded under one header, open by default; what was clicked, where anything was.
pub fn summary_card(ui: &mut Ui, t: &Theme, s: &Summary) -> Option<Clicked> {
    if s.sections.is_empty() {
        return None;
    }
    let mut clicked = None;
    t.popup_frame()
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::CollapsingHeader::new(
                RichText::new("summary · facts of its code").color(t.muted),
            )
            .id_salt("summary-card")
            .default_open(true)
            .show(ui, |ui| {
                // A long card scrolls, so the C stays in view below it.
                egui::ScrollArea::vertical()
                    .id_salt("summary-scroll")
                    .max_height(400.0)
                    .show(ui, |ui| {
                        for section in &s.sections {
                            ui.label(
                                RichText::new(crate::words::plain(&section.title))
                                    .size(t.small)
                                    .color(t.dim),
                            );
                            for e in &section.entries {
                                ui.horizontal_wrapped(|ui| {
                                    let go = e
                                        .function
                                        .clone()
                                        .map(Clicked::Function)
                                        .or(e.line.map(Clicked::Line));
                                    let text = RichText::new(&e.text).font(t.mono(t.text));
                                    let r = match &go {
                                        Some(_) => ui.add(
                                            egui::Button::new(text.color(t.teal)).frame(false),
                                        ),
                                        None => ui.label(text.color(t.bright)),
                                    };
                                    // Labelled apart from the C's tokens of the same text.
                                    let label = format!("summary: {}", e.text);
                                    r.widget_info(|| {
                                        egui::WidgetInfo::labeled(
                                            egui::WidgetType::Button,
                                            true,
                                            &label,
                                        )
                                    });
                                    if r.clicked() {
                                        clicked = go.clone();
                                    }
                                    ui.label(
                                        RichText::new(crate::words::plain(&e.detail))
                                            .size(t.small)
                                            .color(t.soft),
                                    );
                                });
                            }
                        }
                    });
            });
        });
    clicked
}
