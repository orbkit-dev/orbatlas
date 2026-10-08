//! CallCard: a callee's declaration, as HoverCard draws it. It never takes the keyboard.

use egui::{Align, Id, Layout, Order, Pos2, Response, RichText};

use atlas_api::{CallCard, Refusal};

use super::pill::{badge, chip, Tone};
use crate::theme::{bold, Theme};

pub const CARD_WIDTH: f32 = 520.0;

/// What the card of a function passed by its address says of it (ATL-25).
pub const PASSED: &str = "passed, not called here";

/// The card at `pos`, in the foreground; its response's rect is where the pointer may rest.
pub fn call_card(
    ctx: &egui::Context,
    t: &Theme,
    id: Id,
    pos: Pos2,
    card: &Result<CallCard, Refusal>,
) -> Response {
    egui::Area::new(id)
        .order(Order::Foreground)
        .fixed_pos(pos)
        .interactable(true)
        .show(ctx, |ui| {
            t.popup_frame().show(ui, |ui| {
                ui.set_width(CARD_WIDTH);
                ui.spacing_mut().item_spacing.y = t.gap;
                match card {
                    Ok(card) => body(ui, t, card),
                    Err(r) => {
                        ui.label(RichText::new(crate::words::refusal(r)).color(t.red));
                    }
                }
            });
        })
        .response
}

fn body(ui: &mut egui::Ui, t: &Theme, card: &CallCard) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(&card.callee.library)
                .size(t.small)
                .color(t.muted),
        );
        ui.label(
            RichText::new(&card.callee.function)
                .size(t.small)
                .color(t.dim),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            badge(ui, t, &card.state);
            // ATL-25: a function the line passes by its address.
            if card.passed {
                badge(ui, t, PASSED);
            }
        });
    });
    // The declaration, wrapped as one paragraph of coloured runs.
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let size = 13.0;
        match &card.signature {
            Some(sig) => {
                ui.label(
                    RichText::new(format!("{} ", sig.returns))
                        .size(size)
                        .color(t.teal),
                );
                ui.label(
                    RichText::new(&card.name)
                        .size(size)
                        .family(bold())
                        .color(t.green),
                );
                ui.label(RichText::new("(").size(size).color(t.bright));
                for (i, p) in sig.params.iter().enumerate() {
                    ui.label(RichText::new(format!("{} ", p.ty)).size(size).color(t.teal));
                    ui.label(
                        RichText::new(&p.name)
                            .size(size)
                            .family(bold())
                            .color(t.bright),
                    );
                    if i + 1 < sig.params.len() || sig.variadic {
                        ui.label(RichText::new(", ").size(size).color(t.muted));
                    }
                }
                if sig.variadic {
                    ui.label(RichText::new("...").size(size).color(t.muted));
                }
                ui.label(RichText::new(")").size(size).color(t.bright));
            }
            None => {
                ui.label(
                    RichText::new(format!("{}(…)", card.name))
                        .size(size)
                        .family(bold())
                        .color(t.green),
                );
            }
        }
    });
    if let Some(doc) = &card.doc {
        let doc = crate::words::plain(doc);
        ui.label(RichText::new(&doc).color(t.soft));
    }
    ui.horizontal_wrapped(|ui| {
        if let Some(said) = &card.said {
            ui.label(RichText::new(&said.mark).color(t.said(&said.kind)));
            chip(
                ui,
                t,
                &crate::words::plain(&card.from),
                Tone::of_said(&said.kind),
                Some(&crate::words::precise(&said.words)),
            );
        } else {
            chip(ui, t, &crate::words::plain(&card.from), Tone::Neutral, None);
        }
    });
    ui.add(
        egui::Label::new(
            RichText::new(crate::words::plain(&card.follow))
                .size(t.small)
                .color(t.dim),
        )
        .wrap(),
    );
    ui.separator();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        let dim = |s: &str| RichText::new(s).size(t.small).color(t.dim);
        if card.followable {
            ui.label(dim("click · follow it"));
        }
        ui.label(dim("the pointer away · close"));
    });
}
