//! Dialog: a modal over the page, its title and what it is about, as LineMenu's Customize draws it.

use egui::{Id, RichText, Ui};

use crate::theme::{bold, Theme};

pub struct DialogResponse<R> {
    pub inner: R,
    /// Esc, or a press on the backdrop.
    pub should_close: bool,
}

pub fn dialog<R>(
    ctx: &egui::Context,
    t: &Theme,
    id: Id,
    title: &str,
    about: &str,
    width: f32,
    body: impl FnOnce(&mut Ui) -> R,
) -> DialogResponse<R> {
    let r = egui::Modal::new(id)
        .frame(
            t.popup_frame()
                .inner_margin(egui::Margin::symmetric(14, 12)),
        )
        .backdrop_color(egui::Color32::from_black_alpha(140))
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 10.0;
            ui.horizontal(|ui| {
                ui.label(RichText::new(title).family(bold()).color(t.bright));
                ui.label(RichText::new(about).size(t.small).color(t.dim));
            });
            body(ui)
        });
    DialogResponse {
        should_close: r.should_close(),
        inner: r.inner,
    }
}
