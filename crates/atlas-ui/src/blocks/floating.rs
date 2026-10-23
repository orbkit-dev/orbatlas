//! FloatingPanel (owner, 2026-10-15; docs/ui/differences.md A12): the one window every panel that
//! edits opens in (the token menu's panels, a step's source, a family, a type of its own, a
//! family's type, a field's panel). It floats over every view and is never modal: the code, the
//! assembly, Both and Call sites stay usable under it, so a line is selected and cited while it is
//! open, and changing what the material shows leaves it where it is. One window at a time, under
//! one id: dragged by its head, it opens where it was left for the rest of the session; at first
//! it stands over the evidence column, as tall as that column's panel and wide enough for a form
//! (owner, 2026-10-16: "bardzo się uparłeś żeby te okienko było wąskie, a to bez sensu"). Its edges
//! and its corner resize it, and the size it is left at is kept for the session too; never wider or
//! taller than the screen. What it holds is laid out at its body's width and wraps there. Its head
//! says what it is and closes it (×), as the panel's own Cancel and Esc do. Like every block it
//! takes plain data and returns what the person did; the caller draws the panel into it.

use egui::{Id, Rect, RichText, Sense, Ui, UiBuilder, Vec2};

use crate::theme::Tokens;

/// The close button's accessible name.
pub const CLOSE: &str = "Close the panel";

/// The resize grip's accessible name (its corner); its right and bottom edges', which resize it
/// across and down.
pub const RESIZE: &str = "Resize the panel";
pub const RESIZE_ACROSS: &str = "Resize the panel across";
pub const RESIZE_DOWN: &str = "Resize the panel down";

/// The width of its body at first: a form's labels, fields and notes side by side.
pub const WIDTH: f32 = 520.0;

/// The least width of its body: a long label and its field side by side, a new structure's box
/// under a field.
pub const LEAST: f32 = 320.0;

/// The least height of its body.
const LOW: f32 = 200.0;

/// Kept between it and the screen's edges.
const MARGIN: f32 = 8.0;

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
    id: Id,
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
        FloatingPanel {
            title,
            at,
            id: id(),
        }
    }

    /// Independent windows keep their own position, size and resize handles.
    pub fn with_id(mut self, id: Id) -> Self {
        self.id = id;
        self
    }

    /// The window over every view, `add` drawing the panel in its body.
    pub fn show<R>(self, ui: &Ui, add: impl FnOnce(&mut Ui) -> R) -> FloatingOutput<R> {
        let ctx = ui.ctx().clone();
        let t = Tokens::of(&ctx);
        let c = &t.colour;
        let pad = t.space.section;
        let gap = t.space.gap;
        let screen = ctx.content_rect();
        // Its size: as it was left this session, else a form's width (the evidence column's
        // where that is wider) and the evidence column's height; within the screen.
        let size_key = self.id.with("size");
        let most = (screen.size() - Vec2::splat(2.0 * (pad + MARGIN))).max(Vec2::new(LEAST, LOW));
        let fit = |s: Vec2| s.clamp(Vec2::new(LEAST, LOW), most);
        let mut size = fit(ctx
            .data(|d| d.get_temp::<Vec2>(size_key))
            .unwrap_or(egui::vec2(
                self.at.width().max(WIDTH),
                (self.at.height() - 2.0 * gap).max(240.0),
            )));
        let outer = |size: Vec2| size + Vec2::splat(2.0 * pad);
        // Where it was left this session, else over the evidence column; inside the window.
        let key = self.id.with("at");
        let first = ctx.data(|d| d.get_temp::<egui::Pos2>(key)).is_none();
        let mut pos = ctx
            .data(|d| d.get_temp::<egui::Pos2>(key))
            .unwrap_or(egui::pos2(
                self.at.right() + pad - gap - outer(size).x,
                self.at.top() - pad + gap,
            ));
        let clamp = |p: egui::Pos2, size: Vec2| {
            let o = outer(size);
            egui::pos2(
                p.x.min(screen.right() - o.x).max(screen.left()),
                p.y.min(screen.bottom() - o.y).max(screen.top()),
            )
        };
        pos = clamp(pos, size);
        let (width, height) = (size.x, size.y);
        let mut closed = false;
        let mut body = Rect::NOTHING;
        let mut resized = Vec2::ZERO;
        let inner = egui::Area::new(self.id)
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
                let frame = egui::Frame::new()
                    .fill(c.raised)
                    .stroke(egui::Stroke::new(1.0, c.line_strong))
                    .corner_radius(f32::from(t.radius.card))
                    .inner_margin(egui::Margin::same(pad as i8))
                    .show(ui, |ui| {
                        ui.set_width(width);
                        ui.set_max_width(width);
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
                        // The body's width is the panel's: what it holds wraps there.
                        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
                            ui.set_clip_rect(body.expand(pad / 2.0).intersect(ui.clip_rect()));
                            ui.set_min_size(body.size());
                            ui.set_max_width(width);
                            add(ui)
                        })
                        .inner
                    });
                resized = grips(ui, &t, frame.response.rect, self.id);
                frame.inner
            });
        // Dragged by its head (or any place no control takes): where it is left is kept. Its
        // edges or its corner dragged: the size it is left at is kept.
        if resized != Vec2::ZERO {
            size = fit(size + resized);
        }
        if inner.response.dragged() {
            pos += inner.response.drag_delta();
        }
        pos = clamp(pos, size);
        ctx.data_mut(|d| {
            d.insert_temp(key, pos);
            d.insert_temp(size_key, size);
        });
        if first {
            ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, self.id));
        }
        let inner = inner.inner;
        FloatingOutput {
            inner,
            rect: body,
            closed,
        }
    }
}

/// The window's right and bottom edges and its corner, each dragged to resize it (the corner
/// drawn as a grip); how far they were dragged this frame.
fn grips(ui: &mut Ui, t: &Tokens, frame: Rect, id: Id) -> Vec2 {
    let edge = 6.0;
    let corner = 14.0;
    let right = Rect::from_min_max(
        egui::pos2(frame.right() - edge, frame.top() + corner),
        egui::pos2(frame.right(), frame.bottom() - corner),
    );
    let bottom = Rect::from_min_max(
        egui::pos2(frame.left() + corner, frame.bottom() - edge),
        egui::pos2(frame.right() - corner, frame.bottom()),
    );
    let grip = Rect::from_min_max(
        frame.right_bottom() - Vec2::splat(corner),
        frame.right_bottom(),
    );
    let mut moved = Vec2::ZERO;
    let handles = [
        (
            right,
            RESIZE_ACROSS,
            egui::CursorIcon::ResizeHorizontal,
            Vec2::X,
        ),
        (
            bottom,
            RESIZE_DOWN,
            egui::CursorIcon::ResizeVertical,
            Vec2::Y,
        ),
        (
            grip,
            RESIZE,
            egui::CursorIcon::ResizeNwSe,
            Vec2::new(1.0, 1.0),
        ),
    ];
    for (rect, name, cursor, axes) in handles {
        let r = ui
            .interact(rect, id.with(("resize", name)), Sense::drag())
            .on_hover_cursor(cursor);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, name));
        if r.dragged() {
            ui.ctx().set_cursor_icon(cursor);
            moved += r.drag_delta() * axes;
        }
    }
    // The grip: three short diagonals in the corner, the line's colour.
    let stroke = egui::Stroke::new(1.0, t.colour.line_strong);
    let end = frame.right_bottom() - Vec2::splat(3.0);
    for k in 1..=3 {
        let d = 3.0 * k as f32;
        ui.painter()
            .line_segment([end - egui::vec2(d, 0.0), end - egui::vec2(0.0, d)], stroke);
    }
    moved
}
