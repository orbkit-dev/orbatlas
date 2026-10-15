//! FloatingPanel (owner, 2026-10-15; docs/ui/differences.md A12): the one window every panel that
//! edits opens in (the token menu's panels, a step's source, a family, a type of its own, a
//! family's type, a field's panel). It floats over every view and is never modal: the code, the
//! assembly, Both and Call sites stay usable under it, so a line is selected and cited while it is
//! open, and changing what the material shows leaves it where it is. One window at a time, under
//! one id: dragged by its head, it opens where it was left for the rest of the session; at first
//! it stands over the evidence column, the size of that column's panel. Its head says what it is
//! and closes it (×), as the panel's own Cancel and Esc do. Like every block it takes plain data
//! and returns what the person did; the caller draws the panel into it.

use egui::{Id, Rect, RichText, Sense, Ui, UiBuilder};

use crate::theme::Tokens;

/// The close button's accessible name.
pub const CLOSE: &str = "Close the panel";

/// The least width of its body: a long label and its field side by side.
const ROOM: f32 = 320.0;

/// What its accessibility node is known by (its role a window, its name its title): a test finds
/// what is drawn in the window under it.
pub const AUTHOR: &str = "floating-panel";

/// The window's id: one for every panel, so it opens where the last one was left.
pub fn id() -> Id {
    Id::new("floating-panel")
}

/// What the window holds: its title, and where it stands the first time (`at`: the evidence
/// column's place, as the shell lays it out).
pub struct FloatingPanel<'a> {
    title: &'a str,
    at: Rect,
}

/// What the person did with the window, and where the panel was drawn in it.
pub struct FloatingOutput<R> {
    pub inner: R,
    /// The window's body, the panel's place.
    pub rect: Rect,
    /// × in its head pressed: the caller closes the panel as its Cancel does.
    pub closed: bool,
}

impl<'a> FloatingPanel<'a> {
    pub fn new(title: &'a str, at: Rect) -> FloatingPanel<'a> {
        FloatingPanel { title, at }
    }

    /// The window over every view, `add` drawing the panel in its body.
    pub fn show<R>(self, ui: &Ui, add: impl FnOnce(&mut Ui) -> R) -> FloatingOutput<R> {
        let ctx = ui.ctx().clone();
        let t = Tokens::of(&ctx);
        let c = &t.colour;
        let pad = t.space.section;
        // The evidence column's room, and enough beside a long label for its field (a family's
        // type).
        let width = self.at.width().max(ROOM);
        let gap = t.space.gap;
        let height = (self.at.height() - 2.0 * gap).max(240.0);
        let outer = egui::vec2(width, height) + egui::Vec2::splat(2.0 * pad);
        // Where it was left this session, else over the evidence column; inside the window.
        let key = id().with("at");
        let screen = ctx.content_rect();
        let mut pos = ctx
            .data(|d| d.get_temp::<egui::Pos2>(key))
            .unwrap_or(egui::pos2(
                self.at.right() + pad - gap - outer.x,
                self.at.top() - pad + gap,
            ));
        let clamp = |p: egui::Pos2| {
            egui::pos2(
                p.x.min(screen.right() - outer.x).max(screen.left()),
                p.y.min(screen.bottom() - outer.y).max(screen.top()),
            )
        };
        pos = clamp(pos);
        let mut closed = false;
        let mut body = Rect::NOTHING;
        let inner = egui::Area::new(id())
            .order(egui::Order::Middle)
            .current_pos(pos)
            .constrain(false)
            .movable(true)
            .show(&ctx, |ui| {
                let title = self.title.to_string();
                ctx.accesskit_node_builder(ui.unique_id(), |n| {
                    n.set_role(egui::accesskit::Role::Window);
                    n.set_label(title);
                    n.set_author_id(AUTHOR);
                });
                egui::Frame::new()
                    .fill(c.raised)
                    .stroke(egui::Stroke::new(1.0, c.line_strong))
                    .corner_radius(f32::from(t.radius.card))
                    .inner_margin(egui::Margin::same(pad as i8))
                    .show(ui, |ui| {
                        ui.set_width(width);
                        ui.spacing_mut().item_spacing.y = t.space.gap;
                        // The head: what it is, and × (its drag is the window's).
                        let head = ui
                            .horizontal(|ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(self.title)
                                            .font(t.bold_in(ui.ctx(), t.text.small))
                                            .color(c.muted),
                                    )
                                    .truncate()
                                    .selectable(false)
                                    .sense(Sense::hover()),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if super::shell::round(ui, "×", CLOSE, false).clicked() {
                                            closed = true;
                                        }
                                    },
                                );
                            })
                            .response
                            .rect;
                        ui.painter().hline(
                            head.x_range(),
                            head.bottom() + t.space.gap / 2.0,
                            egui::Stroke::new(1.0, c.line),
                        );
                        let top = head.bottom() + t.space.gap;
                        body = Rect::from_min_size(
                            egui::pos2(head.left(), top),
                            egui::vec2(width, (height - (top - head.top())).max(160.0)),
                        );
                        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
                            ui.set_clip_rect(body.expand(pad / 2.0).intersect(ui.clip_rect()));
                            ui.set_min_size(body.size());
                            add(ui)
                        })
                        .inner
                    })
                    .inner
            });
        // Dragged by its head (or any place no control takes): where it is left is kept.
        if inner.response.dragged() {
            pos = clamp(pos + inner.response.drag_delta());
        }
        ctx.data_mut(|d| d.insert_temp(key, pos));
        let inner = inner.inner;
        FloatingOutput {
            inner,
            rect: body,
            closed,
        }
    }
}
