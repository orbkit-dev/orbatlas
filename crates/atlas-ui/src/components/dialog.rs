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
    // Held at the top rather than centred: a dialog whose content grows (a form opened in it)
    // does not move what is under the pointer.
    let r = egui::Modal::new(id)
        .area(
            egui::Modal::default_area(id.with("area"))
                .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 90.0)),
        )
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
    // Esc or the backdrop, and not a `ui.close()` inside: a list's popup closing when an item of
    // it is picked closes the list, never the dialog.
    let escape = r.is_top_modal
        && !r.any_popup_open
        && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    DialogResponse {
        should_close: r.backdrop_response.clicked() || escape,
        inner: r.inner,
    }
}
