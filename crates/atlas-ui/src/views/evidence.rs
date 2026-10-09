//! The evidence column (board `Main`, ATL-55.6 restyled): what bears on the step the card shows,
//! one entry each: who says so, what, and where it comes from; and, under them, what the token
//! selected in the C rests on (ATL-2.3).

use egui::{RichText, Ui};

use atlas_api::{Atlas, EvidenceBlock, Said, StepAt};

use super::step_model;
use crate::theme::{Theme, Tokens};
use crate::Selection;

/// The column's title, and what it is for.
pub const TITLE: &str = "Evidence";
pub fn for_step(step: &str) -> String {
    format!("for this step: {step}")
}
/// The note under the entries.
pub const ONLY: &str = "Only what bears on this step: the rest opens with the step it bears on.";
/// What it says where nothing bears on the step.
pub const NOTHING: &str = "nothing bears on this step";

/// The heading of the facts of the function's code, under the step's entries (ATL-55.7: the
/// summary card above the C became one line; its every fact is here).
pub const FACTS: &str = "Facts of its code";

pub fn evidence(ui: &mut Ui, t: &Theme, atlas: &dyn Atlas, sel: &mut Selection) {
    let tk = Tokens::of(ui.ctx());
    let Some(f) = sel.function.clone() else {
        ui.label(RichText::new("choose a function").color(t.dim));
        return;
    };
    let f = &f;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = tk.space.card_gap;
            let steps = atlas.steps(atlas.revision(), f).ok();
            // ATL-55.4: the step the card shows, else the one jumped to, else the current.
            let shown = steps.as_ref().and_then(|steps| {
                sel.shown_step
                    .as_ref()
                    .filter(|(g, _)| g == f)
                    .map(|(_, i)| *i)
                    .or(sel.step)
                    .or(steps.current)
                    .filter(|i| *i < steps.steps.len())
            });
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = tk.space.tight;
                ui.label(
                    RichText::new(TITLE)
                        .font(tk.bold_in(ui.ctx(), tk.text.body))
                        .color(tk.colour.bright),
                );
                if let (Some(steps), Some(i)) = (&steps, shown) {
                    ui.label(
                        RichText::new(for_step(&crate::words::step(&steps.steps[i])))
                            .font(tk.font(tk.text.small))
                            .color(tk.colour.teal),
                    );
                }
            });
            if let Some(i) = shown {
                let at = StepAt {
                    function: f.clone(),
                    step: i,
                };
                match atlas.step_evidence(atlas.revision(), &at) {
                    Ok(blocks) => evidence_blocks(ui, &blocks),
                    Err(r) => {
                        ui.label(RichText::new(crate::words::refusal(&r)).color(t.red));
                    }
                }
            }
            ui.add(
                egui::Label::new(
                    RichText::new(ONLY)
                        .font(tk.font(tk.text.small))
                        .color(tk.colour.muted),
                )
                .wrap(),
            );
            facts(ui, atlas, sel);
            ui.separator();
            marks(ui, t, atlas, sel);
        });
}

/// Every fact of the function's code (the summary, ATL-30), each going to the line it is seen
/// on.
fn facts(ui: &mut Ui, atlas: &dyn Atlas, sel: &mut Selection) {
    let tk = Tokens::of(ui.ctx());
    let c = &tk.colour;
    let Some(f) = sel.function.clone() else {
        return;
    };
    let Ok(s) = atlas.summary(atlas.revision(), &f) else {
        return;
    };
    if s.sections.iter().all(|x| x.entries.is_empty()) {
        return;
    }
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = tk.space.tight;
        ui.label(
            RichText::new(FACTS)
                .font(tk.font(tk.text.small))
                .color(c.muted),
        );
        for section in &s.sections {
            for e in &section.entries {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = tk.space.small;
                    ui.label(
                        RichText::new(crate::words::plain(&section.title))
                            .font(tk.font(tk.text.small))
                            .color(c.muted),
                    );
                    let text = RichText::new(&e.text).font(tk.font(tk.text.small));
                    let r = match e.line.or(e.function.as_ref().map(|_| 0)) {
                        Some(_) => {
                            ui.add(egui::Label::new(text.color(c.teal)).sense(egui::Sense::click()))
                        }
                        None => ui.label(text.color(c.bright)),
                    };
                    // Labelled apart from the C's tokens of the same text.
                    let label = format!("summary: {}", e.text);
                    r.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label)
                    });
                    if r.clicked() {
                        if let Some(g) = &e.function {
                            sel.follow = Some(g.clone());
                        } else if let Some(line) = e.line {
                            sel.scroll = Some(line);
                            sel.token = Some(atlas_api::TokenAt {
                                function: f.clone(),
                                line,
                                token: 0,
                            });
                        }
                    }
                    if !e.detail.is_empty() {
                        ui.label(
                            RichText::new(crate::words::plain(&e.detail))
                                .font(tk.font(tk.text.small))
                                .color(c.soft),
                        );
                    }
                });
            }
        }
    });
}

/// The evidence of a step, one entry per line (board `Main`): who says so, coloured as its kind,
/// with the block it is of; what; and, on hover, all it rests on.
pub fn evidence_blocks(ui: &mut Ui, blocks: &[EvidenceBlock]) {
    let tk = Tokens::of(ui.ctx());
    let c = &tk.colour;
    if blocks.iter().all(|b| b.lines.is_empty()) {
        ui.label(
            RichText::new(NOTHING)
                .font(tk.font(tk.text.small))
                .color(c.muted),
        );
    }
    for b in blocks {
        for l in &b.lines {
            let r = egui::Frame::new()
                .fill(c.bg)
                .stroke(egui::Stroke::new(1.0, c.line))
                .corner_radius(tk.radius.frame)
                .inner_margin(egui::Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = tk.space.tight;
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = tk.space.small;
                        if let Some(o) = l.origin {
                            let kind = step_model::kind_of(o);
                            let look = tk.source(kind);
                            ui.label(
                                RichText::new(kind.words())
                                    .font(tk.font(tk.text.small))
                                    .color(tk.tone(look.tone)),
                            );
                        }
                        ui.label(
                            RichText::new(crate::words::plain(&b.title))
                                .font(tk.font(tk.text.small))
                                .color(c.muted),
                        );
                    });
                    let text = if l.label.is_empty() {
                        crate::words::plain(&l.text)
                    } else {
                        format!(
                            "{} {}",
                            crate::words::plain(&l.label),
                            crate::words::plain(&l.text)
                        )
                    };
                    ui.add(
                        egui::Label::new(
                            RichText::new(text).font(tk.font(tk.text.small)).color(c.fg),
                        )
                        .wrap(),
                    );
                    if !b.about.is_empty() {
                        ui.add(
                            egui::Label::new(
                                RichText::new(crate::words::plain(&b.about))
                                    .font(tk.font(tk.text.small))
                                    .color(c.muted),
                            )
                            .wrap(),
                        );
                    }
                })
                .response;
            if !l.detail.is_empty() {
                r.on_hover_text(crate::words::precise(&l.detail));
            }
        }
    }
}

/// What the function and the token selected rest on, as the C marks them.
fn marks(ui: &mut Ui, t: &Theme, atlas: &dyn Atlas, sel: &Selection) {
    let tk = Tokens::of(ui.ctx());
    let c = &tk.colour;
    let Some(f) = &sel.function else { return };
    let code = match atlas.function_c(atlas.revision(), f) {
        Ok(code) => code,
        Err(r) => {
            ui.label(RichText::new(crate::words::refusal(&r)).color(t.red));
            return;
        }
    };
    let said_row = |ui: &mut Ui, what: &str, said: &Option<Said>| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = tk.space.tight;
            ui.label(
                RichText::new(what)
                    .font(tk.font(tk.text.small))
                    .color(c.bright),
            );
            match said {
                Some(s) => {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(&s.mark)
                                .font(tk.font(tk.text.small))
                                .color(t.said(&s.kind)),
                        );
                        ui.label(
                            RichText::new(crate::words::plain(&s.words))
                                .font(tk.font(tk.text.small))
                                .color(c.soft),
                        )
                        .on_hover_text(crate::words::precise(&s.words));
                    });
                }
                None => {
                    ui.label(
                        RichText::new("the C marks nothing it rests on")
                            .font(tk.font(tk.text.small))
                            .color(c.muted),
                    );
                }
            }
        });
    };
    said_row(ui, &code.name, &code.said);
    let token = sel
        .token
        .as_ref()
        .filter(|at| at.function == *f)
        .and_then(|at| code.lines.get(at.line)?.tokens.get(at.token));
    match token {
        Some(tok) => said_row(ui, &tok.text, &tok.said),
        None => {
            ui.label(
                RichText::new("select a token of the C")
                    .font(tk.font(tk.text.small))
                    .color(c.muted),
            );
        }
    }
}
