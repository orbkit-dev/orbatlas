//! TokenMenu: what a token offers, as LineMenu draws it, each item with its key where the key map
//! gives it one.

use egui::{Align, Id, Layout, Order, Pos2, Rect, RichText, Sense};

use atlas_api::{Action, Refusal, TokenMenu};

use crate::theme::Theme;

pub const MENU_WIDTH: f32 = 330.0;

pub struct MenuResponse {
    /// The item picked this frame, and its index among the menu's items.
    pub picked: Option<Action>,
    pub item: Option<usize>,
    /// One of the front end's own items picked (Copy line, Copy function), by its index.
    pub extra: Option<usize>,
    /// Where the menu is drawn: a press outside it closes it.
    pub rect: Rect,
}

/// The menu at `pos`; `key` gives an item's key from the key map, where it has one. `extra` are
/// the front end's own items, after the token's: a label, a detail and a key.
pub fn token_menu(
    ctx: &egui::Context,
    t: &Theme,
    id: Id,
    pos: Pos2,
    menu: &Result<TokenMenu, Refusal>,
    key: impl Fn(Action) -> Option<String>,
    extra: &[(String, String, Option<String>)],
) -> MenuResponse {
    let mut picked = None;
    let mut item_picked = None;
    let mut extra_picked = None;
    let r = egui::Area::new(id)
        .order(Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            t.popup_frame()
                .inner_margin(egui::Margin::same(4))
                .show(ui, |ui| {
                    ui.set_width(MENU_WIDTH);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let menu = match menu {
                        Ok(m) => m,
                        Err(r) => {
                            ui.label(RichText::new(crate::words::refusal(r)).color(t.red));
                            return;
                        }
                    };
                    egui::Frame::new()
                        .inner_margin(egui::Margin {
                            left: 10,
                            right: 10,
                            top: 4,
                            bottom: 6,
                        })
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(crate::words::plain(&menu.head))
                                    .size(t.small)
                                    .color(t.muted),
                            );
                        });
                    ui.separator();
                    if menu.items.is_empty() && extra.is_empty() {
                        egui::Frame::new()
                            .inner_margin(egui::Margin::symmetric(10, 6))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new("nothing to do here")
                                        .size(t.small)
                                        .color(t.dim),
                                );
                            });
                    }
                    for (k, item) in menu.items.iter().enumerate() {
                        let label = crate::words::menu_item(item.action, &item.label);
                        let detail = crate::words::plain(&item.detail);
                        if menu_item(ui, t, &label, &detail, key(item.action).as_deref()) {
                            picked = Some(item.action);
                            item_picked = Some(k);
                        }
                    }
                    if !extra.is_empty() {
                        if !menu.items.is_empty() {
                            ui.separator();
                        }
                        for (k, (label, detail, key)) in extra.iter().enumerate() {
                            if menu_item(ui, t, label, detail, key.as_deref()) {
                                extra_picked = Some(k);
                            }
                        }
                    }
                });
        });
    MenuResponse {
        picked,
        item: item_picked,
        extra: extra_picked,
        rect: r.response.rect,
    }
}

/// One item: its label, its detail under it, its key at the right. True when clicked.
fn menu_item(ui: &mut egui::Ui, t: &Theme, label: &str, detail: &str, key: Option<&str>) -> bool {
    let inner = egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(10, 4))
        .corner_radius(4)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(RichText::new(label).color(t.bright));
                    if !detail.is_empty() {
                        ui.label(RichText::new(detail).size(t.small).color(t.dim));
                    }
                });
                if let Some(key) = key {
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        ui.label(RichText::new(key).size(t.small).color(t.faint));
                    });
                }
            });
        });
    // The whole row is the button, named by its label for accessibility and tests.
    let r = ui.interact(
        inner.response.rect,
        inner.response.id.with("item"),
        Sense::click(),
    );
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    if r.hovered() {
        ui.painter()
            .rect_filled(inner.response.rect, 4, t.hl.gamma_multiply(0.6));
    }
    r.clicked()
}
