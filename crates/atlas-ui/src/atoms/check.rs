//! Check (ATL-55.13): the boards' tick box (boards `Main`, `Errors`, `Source`: a paragraph to pull,
//! a page under SEE ALSO, a part a source backs), drawn from the tokens: a small box on the page,
//! teal and ticked when on, its words beside it. One that cannot be changed is drawn muted. It
//! returns the response, `changed` when it was ticked or unticked; the caller keeps the value.

use egui::{Response, Sense, Ui, Widget, WidgetInfo, WidgetText, WidgetType};

use crate::theme::{Line, Tokens};

pub struct Check<'a> {
    on: &'a mut bool,
    words: &'a str,
    named: Option<&'a str>,
    enabled: bool,
}

impl<'a> Check<'a> {
    /// A box ticked where `on` is, with `words` beside it (none where they are empty).
    pub fn new(on: &'a mut bool, words: &'a str) -> Check<'a> {
        Check {
            on,
            words,
            named: None,
            enabled: true,
        }
    }

    /// The name it is found by, where it says more than its words (or it has none).
    pub fn named(mut self, name: &'a str) -> Check<'a> {
        self.named = Some(name);
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Check<'a> {
        self.enabled = enabled;
        self
    }
}

/// The box's side, in points: the boards' native tick box.
const SIDE: f32 = 13.0;

impl Widget for Check<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let galley = (!self.words.is_empty()).then(|| {
            WidgetText::from(self.words).into_galley(
                ui,
                Some(egui::TextWrapMode::Wrap),
                ui.available_width() - SIDE - t.space.gap,
                t.font(t.text.body),
            )
        });
        let text = galley.as_ref().map_or(egui::Vec2::ZERO, |g| g.size());
        let height = text.y.max(SIDE + 2.0);
        let width = SIDE + galley.as_ref().map_or(0.0, |_| t.space.gap + text.x);
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, mut r) = ui.allocate_exact_size(egui::vec2(width, height), sense);
        if self.enabled && r.clicked() {
            *self.on = !*self.on;
            r.mark_changed();
        }
        if ui.is_rect_visible(rect) {
            let p = ui.painter();
            // The box sits on the first line of the words, as a browser sets it.
            let first = galley
                .as_ref()
                .and_then(|g| g.rows.first().map(|row| row.height()))
                .unwrap_or(height);
            let at = egui::pos2(rect.left(), rect.top() + (first - SIDE) / 2.0);
            let square = egui::Rect::from_min_size(at, egui::vec2(SIDE, SIDE));
            let (fill, border) = match (self.enabled, *self.on) {
                (false, _) => (c.disabled_fill, c.line_strong),
                (true, true) => (c.teal_fill, c.teal),
                (true, false) if r.hovered() => (c.raised, c.muted),
                (true, false) => (c.sunken, c.line_strong),
            };
            p.rect_filled(square, f32::from(t.radius.tag), fill);
            super::border(p, square, t.radius.tag, border, Line::Solid);
            if *self.on {
                let ink = if self.enabled { c.teal } else { c.muted };
                let s = square.shrink(3.0);
                let tick = vec![
                    egui::pos2(s.left(), s.center().y),
                    egui::pos2(s.left() + s.width() * 0.4, s.bottom()),
                    egui::pos2(s.right(), s.top()),
                ];
                p.add(egui::Shape::line(tick, egui::Stroke::new(1.6, ink)));
            }
            if let Some(g) = galley {
                let ink = if self.enabled { c.fg } else { c.muted };
                p.galley(
                    egui::pos2(rect.left() + SIDE + t.space.gap, rect.top()),
                    g,
                    ink,
                );
            }
        }
        let label = self.named.unwrap_or(self.words).to_string();
        let on = *self.on;
        let enabled = self.enabled;
        r.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, enabled, on, &label));
        r
    }
}
