//! Dialog: a modal over the page, its title and what it is about, as LineMenu's Customize draws it.
//! A window (ATL-49) is the same dialog, moved by its title row and closed by its ✕ as well.

use egui::{Id, RichText, Ui};

use crate::theme::{bold, Theme};

pub struct DialogResponse<R> {
    pub inner: R,
    /// Esc, a press on the backdrop, or a window's ✕.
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
    show(ctx, t, id, title, about, width, false, body)
}

/// The dialog as a window (ATL-49): dragged by its title row, closed by its ✕ as by Esc.
pub fn window<R>(
    ctx: &egui::Context,
    t: &Theme,
    id: Id,
    title: &str,
    about: &str,
    width: f32,
    body: impl FnOnce(&mut Ui) -> R,
) -> DialogResponse<R> {
    show(ctx, t, id, title, about, width, true, body)
}

#[allow(clippy::too_many_arguments)]
fn show<R>(
    ctx: &egui::Context,
    t: &Theme,
    id: Id,
    title: &str,
    about: &str,
    width: f32,
    window: bool,
    body: impl FnOnce(&mut Ui) -> R,
) -> DialogResponse<R> {
    // Where a window was dragged to, from where a dialog stands.
    let moved = id.with("moved");
    let offset: egui::Vec2 = ctx.data(|d| d.get_temp(moved)).unwrap_or_default();
    let mut closed = false;
    // Held at the top rather than centred: a dialog whose content grows (a form opened in it)
    // does not move what is under the pointer.
    let r = egui::Modal::new(id)
        .area(
            egui::Modal::default_area(id.with("area"))
                .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 90.0) + offset),
        )
        .frame(
            t.popup_frame()
                .inner_margin(egui::Margin::symmetric(14, 12)),
        )
        .backdrop_color(egui::Color32::from_black_alpha(140))
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 10.0;
            let head = ui.horizontal(|ui| {
                ui.label(RichText::new(title).family(bold()).color(t.bright));
                ui.label(RichText::new(about).size(t.small).color(t.dim));
                if window {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        closed = ui.button("✕").on_hover_text("Close").clicked();
                    });
                }
            });
            if window {
                // The title row, under its ✕, moves the window.
                let mut rect = head.response.rect;
                rect.max.x -= 32.0;
                let drag = ui.interact(rect, id.with("drag"), egui::Sense::drag());
                if drag.dragged() {
                    let to = offset + drag.drag_delta();
                    ui.ctx().data_mut(|d| d.insert_temp(moved, to));
                }
                if drag.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                }
            }
            body(ui)
        });
    // Esc or the backdrop, and not a `ui.close()` inside: a list's popup closing when an item of
    // it is picked closes the list, never the dialog.
    let escape = r.is_top_modal
        && !r.any_popup_open
        && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    let should_close = r.backdrop_response.clicked() || escape || closed;
    if should_close {
        ctx.data_mut(|d| d.remove::<egui::Vec2>(moved));
    }
    DialogResponse {
        should_close,
        inner: r.inner,
    }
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
