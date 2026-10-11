//! A panel that edits, in the evidence column's place (ATL-55.5): its title, what it is about and
//! its body. ATL-55.11: the modal dialog and the window it was are gone; nothing asks over the
//! screen but the leaving card of board `Saving`.

use egui::{Id, RichText, Ui};

use crate::theme::{bold, Theme};

pub struct DialogResponse<R> {
    pub inner: R,
    /// Esc, a press on the backdrop, or a window's ✕.
    pub should_close: bool,
}

/// A panel that edits (docs/ui/redesign.md 4, ATL-55.5): a dialog's title, what it is about and its
/// body, drawn in `ui` (the evidence column, in place of the evidence), never over the page. Esc
/// and its ✕ close it, while no popup of it is open.
pub fn panel<R>(
    ui: &mut Ui,
    t: &Theme,
    id: Id,
    title: &str,
    about: &str,
    body: impl FnOnce(&mut Ui) -> R,
) -> DialogResponse<R> {
    let mut closed = false;
    let inner = ui
        .push_id(id, |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    closed = ui.button("✕").on_hover_text("Close").clicked();
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                        ui.add(
                            egui::Label::new(RichText::new(title).family(bold()).color(t.bright))
                                .wrap(),
                        );
                    });
                });
            });
            ui.add(egui::Label::new(RichText::new(about).size(t.small).color(t.dim)).wrap());
            egui::ScrollArea::vertical()
                .id_salt("panel-body")
                .auto_shrink([false, false])
                .show(ui, body)
                .inner
        })
        .inner;
    let ctx = ui.ctx().clone();
    let escape = !egui::Popup::is_any_open(&ctx)
        && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    DialogResponse {
        inner,
        should_close: closed || escape,
    }
}
