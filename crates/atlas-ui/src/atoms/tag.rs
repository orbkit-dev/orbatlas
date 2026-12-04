//! Tag: a word in a thin border, or the word alone. The three source kinds are tags (rule 8).

use egui::{Response, Sense, Ui, Widget, WidgetInfo, WidgetText, WidgetType};

use crate::theme::{Destination, Line, Look, SourceKind, Tokens, Tone};

/// Where a tag's look comes from: given, or the tokens' look of a kind or a destination, read
/// when it is drawn so installed tokens win.
#[derive(Clone, Copy, Debug)]
enum LookOf {
    Given(Look),
    Source(SourceKind),
    Destination(Destination),
}

/// A word in a tone, in a solid or a dashed border, or bare (the word alone, as the boards set a
/// source kind inside a sentence).
#[derive(Clone, Debug)]
pub struct Tag<'a> {
    text: &'a str,
    look: LookOf,
    bare: bool,
    truncate: bool,
    hover: Option<&'a str>,
}

impl<'a> Tag<'a> {
    pub fn new(text: &'a str, tone: Tone) -> Tag<'a> {
        Tag {
            text,
            look: LookOf::Given(Look {
                tone,
                line: Line::Solid,
            }),
            bare: false,
            truncate: false,
            hover: None,
        }
    }

    /// A source kind in its own words and look: measured, FreeBSD, you.
    pub fn source(kind: SourceKind) -> Tag<'static> {
        Tag {
            text: kind.words(),
            look: LookOf::Source(kind),
            bare: false,
            truncate: false,
            hover: None,
        }
    }

    /// A destination's look, in `text` (the badge's words, or a longer form of them).
    pub(crate) fn destination(text: &'a str, d: Destination) -> Tag<'a> {
        Tag {
            text,
            look: LookOf::Destination(d),
            bare: false,
            truncate: false,
            hover: None,
        }
    }

    pub fn look(mut self, look: Look) -> Tag<'a> {
        self.look = LookOf::Given(look);
        self
    }

    /// A given look's border in dashes.
    pub fn dashed(mut self) -> Tag<'a> {
        if let LookOf::Given(look) = &mut self.look {
            look.line = Line::Dashed;
        }
        self
    }

    /// Elide text to fit the available width inside the border.
    pub fn truncate(mut self) -> Tag<'a> {
        self.truncate = true;
        self
    }

    /// The word alone, no border.
    pub fn bare(mut self) -> Tag<'a> {
        self.bare = true;
        self
    }

    /// What the tag means, shown on hover.
    pub fn hover(mut self, text: &'a str) -> Tag<'a> {
        self.hover = Some(text);
        self
    }
}

impl Widget for Tag<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let t = Tokens::of(ui.ctx());
        let look = match self.look {
            LookOf::Given(look) => look,
            LookOf::Source(k) => t.source(k),
            LookOf::Destination(d) => t.destination(d),
        };
        let colour = t.tone(look.tone);
        let pad = if self.bare {
            egui::Vec2::ZERO
        } else {
            t.space.tag + egui::vec2(1.0, 1.0)
        };
        let galley = WidgetText::from(self.text).into_galley(
            ui,
            Some(if self.truncate {
                egui::TextWrapMode::Truncate
            } else {
                egui::TextWrapMode::Extend
            }),
            if self.truncate {
                (ui.available_width() - 2.0 * pad.x).max(0.0)
            } else {
                f32::INFINITY
            },
            t.font(t.text.small),
        );
        let (rect, r) = ui.allocate_exact_size(galley.size() + 2.0 * pad, Sense::hover());
        if ui.is_rect_visible(rect) {
            if !self.bare {
                super::border(
                    ui.painter(),
                    rect,
                    t.radius.tag,
                    t.tone_border(look.tone),
                    look.line,
                );
            }
            ui.painter().galley(rect.min + pad, galley, colour);
        }
        let label = self.text.to_string();
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &label));
        match self.hover {
            Some(h) => r.on_hover_text(h),
            None => r,
        }
    }
}
