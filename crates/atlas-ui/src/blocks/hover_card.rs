//! HoverCard (docs/ui/redesign.md 5.4, board `Menus`, ATL-55.7): the card resting the pointer on
//! a call, a function with no name yet or a type opens. Its first row says where the thing lives
//! and, on the right, its state or the destination's badge; then its title as code (a signature,
//! `struct TinyObject`), a sentence, a sunken box of rows (the arguments at this call, what is
//! known, a structure's fields), who says so, a badge, and a footer of what a click and a key do.
//! It takes plain data and returns what was clicked; it applies nothing.

use egui::text::LayoutJob;
use egui::{RichText, Sense, Ui};

use crate::atoms::{Badge, Tag};
use crate::theme::{Destination, SourceKind, Tokens, Tone};

/// The card's width.
pub const WIDTH: f32 = 420.0;

/// How a run of the title is set (the boards' code colours).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    /// Running code text.
    Plain,
    /// A type: `int`, `const char`.
    Type,
    /// The name the card is of: green, bold.
    Name,
    /// A type's own name: bright, bold.
    Strong,
    /// A keyword: `struct`.
    Keyword,
}

/// What the first row says on its right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardState<'a> {
    /// A state in words and a tone: "declared by libc" (green), "no name yet" (amber).
    Words(&'a str, Tone),
    /// A destination's badge: "in the header".
    Badge(Destination, &'a str),
    None,
}

/// A row of the card's sunken box: a key, its value, whether the value is dim (a gap), and the
/// name of what it links to (a type whose card it opens), where it is a link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CardRow<'a> {
    pub key: &'a str,
    pub value: &'a str,
    pub dim: bool,
    pub link: Option<&'a str>,
}

/// What was clicked on the card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoverAction {
    /// The card itself: follow it, open it.
    Click,
    /// The row of this index, a link.
    Row(usize),
}

#[derive(Clone, Debug)]
pub struct HoverCard<'a> {
    place: &'a str,
    state: CardState<'a>,
    title: Vec<(&'a str, Ink)>,
    about: Option<&'a str>,
    heading: Option<&'a str>,
    rows: Vec<CardRow<'a>>,
    key_width: f32,
    /// ATL-100.7: a second box, of the known functions with the same code: its heading and rows.
    same: Option<(&'a str, Vec<CardRow<'a>>)>,
    source: Option<(SourceKind, &'a str)>,
    badge: Option<(Destination, &'a str)>,
    footer: &'a str,
    loading: Option<&'a str>,
    width: f32,
}

impl<'a> HoverCard<'a> {
    /// A card whose first row says `place` ("libkernel · MhC53TKmjVA").
    pub fn new(place: &'a str) -> HoverCard<'a> {
        HoverCard {
            place,
            state: CardState::None,
            title: Vec::new(),
            about: None,
            heading: None,
            rows: Vec::new(),
            key_width: 64.0,
            same: None,
            source: None,
            badge: None,
            footer: "",
            loading: None,
            width: WIDTH,
        }
    }

    pub fn state(mut self, state: CardState<'a>) -> HoverCard<'a> {
        self.state = state;
        self
    }

    /// The title, as runs of code.
    pub fn title(mut self, runs: Vec<(&'a str, Ink)>) -> HoverCard<'a> {
        self.title = runs;
        self
    }

    pub fn about(mut self, about: Option<&'a str>) -> HoverCard<'a> {
        self.about = about.filter(|a| !a.is_empty());
        self
    }

    /// The sunken box: its heading ("at this call", "what is known"), its rows, and the width of
    /// their keys.
    pub fn rows(
        mut self,
        heading: Option<&'a str>,
        rows: Vec<CardRow<'a>>,
        key_width: f32,
    ) -> HoverCard<'a> {
        self.heading = heading;
        self.rows = rows;
        self.key_width = key_width;
        self
    }

    /// ATL-100.7 (decision-31): a sunken box under the rows of the known functions with the same
    /// code, each row its level as the key and the function as the value; none drawn while it is
    /// empty.
    pub fn same(mut self, heading: &'a str, rows: Vec<CardRow<'a>>) -> HoverCard<'a> {
        self.same = (!rows.is_empty()).then_some((heading, rows));
        self
    }

    pub fn source(mut self, source: Option<(SourceKind, &'a str)>) -> HoverCard<'a> {
        self.source = source;
        self
    }

    pub fn badge(mut self, badge: Option<(Destination, &'a str)>) -> HoverCard<'a> {
        self.badge = badge;
        self
    }

    /// What a click and the keys do: "click: follow it · right click: more · move away: close".
    pub fn footer(mut self, footer: &'a str) -> HoverCard<'a> {
        self.footer = footer;
        self
    }

    /// The card's answer is still loading, or could not be read: these words in its place.
    pub fn loading(mut self, words: Option<&'a str>) -> HoverCard<'a> {
        self.loading = words;
        self
    }

    pub fn width(mut self, width: f32) -> HoverCard<'a> {
        self.width = width;
        self
    }

    /// The card drawn in `ui` (the caller places it); what was clicked, and the card's response.
    pub fn show(self, ui: &mut Ui) -> (Option<HoverAction>, egui::Response) {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let mut action = None;
        // The card's own click, under its rows' links: sensed over where it was drawn last frame,
        // before what it holds, so a link drawn after wins.
        // Keyed by what it is of, so cards side by side (the gallery's) are apart.
        let id = ui.id().with(("hover-card", self.place));
        let last: Option<egui::Rect> = ui.ctx().data(|d| d.get_temp(id));
        let card = last.map(|rect| ui.interact(rect, id, Sense::click()));
        let frame = egui::Frame::new()
            .fill(c.menu)
            .stroke(egui::Stroke::new(1.0, c.line_strong))
            .corner_radius(f32::from(t.radius.card))
            .inner_margin(egui::Margin::same(t.space.card as i8 - 2))
            .show(ui, |ui| {
                ui.set_width(self.width);
                ui.spacing_mut().item_spacing.y = t.space.gap;
                let small = |text: &str, colour| {
                    RichText::new(text.to_string())
                        .font(t.font(t.text.small))
                        .color(colour)
                };
                ui.horizontal_wrapped(|ui| {
                    ui.label(small(self.place, c.muted));
                    ui.with_layout(
                        egui::Layout::right_to_left(egui::Align::Min),
                        |ui| match self.state {
                            CardState::Words(w, tone) => {
                                ui.label(small(w, t.tone(tone)));
                            }
                            CardState::Badge(d, w) => {
                                ui.add(Badge::new(d).words(w));
                            }
                            CardState::None => {}
                        },
                    );
                });
                if let Some(words) = self.loading {
                    ui.label(small(words, c.muted));
                    return;
                }
                if !self.title.is_empty() {
                    let mut job = LayoutJob::default();
                    for (text, ink) in &self.title {
                        let (font, colour) = match ink {
                            Ink::Plain => (t.font(t.text.code), c.bright),
                            Ink::Type | Ink::Keyword => (t.font(t.text.code), c.blue),
                            Ink::Name => (t.bold_in(ui.ctx(), t.text.code), c.green),
                            Ink::Strong => (t.bold_in(ui.ctx(), t.text.code), c.bright),
                        };
                        job.append(
                            text,
                            0.0,
                            egui::TextFormat {
                                font_id: font,
                                color: colour,
                                ..Default::default()
                            },
                        );
                    }
                    job.wrap.max_width = ui.available_width();
                    ui.label(job);
                }
                if let Some(a) = self.about {
                    ui.add(
                        egui::Label::new(RichText::new(a).font(t.font(t.text.body)).color(c.soft))
                            .wrap(),
                    );
                }
                if self.heading.is_some() || !self.rows.is_empty() {
                    if let Some(i) = sunken(ui, &t, self.heading, &self.rows, self.key_width, false)
                    {
                        action = Some(HoverAction::Row(i));
                    }
                }
                if let Some((heading, rows)) = &self.same {
                    sunken(ui, &t, Some(heading), rows, 112.0, true);
                }
                if let Some((kind, text)) = self.source {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = t.space.gap;
                        ui.add(Tag::source(kind).bare());
                        ui.label(small(text, c.soft));
                    });
                }
                if let Some((d, w)) = self.badge {
                    ui.add(Badge::new(d).words(w));
                }
                if !self.footer.is_empty() {
                    let top = ui.cursor().top();
                    ui.painter().hline(
                        ui.max_rect().x_range(),
                        top,
                        egui::Stroke::new(1.0, c.line),
                    );
                    egui::Frame::new()
                        .inner_margin(egui::Margin {
                            left: 0,
                            right: 0,
                            top: t.space.gap as i8,
                            bottom: 0,
                        })
                        .show(ui, |ui| {
                            ui.add(egui::Label::new(small(self.footer, c.muted)).wrap());
                        });
                }
            });
        let rect = frame.response.rect;
        ui.ctx().data_mut(|d| d.insert_temp(id, rect));
        let r = card.unwrap_or_else(|| ui.interact(rect, id, Sense::click()));
        // The card is found by its title, and a click on it is what its footer says.
        let title: String = self.title.iter().map(|(t, _)| *t).collect();
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &title));
        if action.is_none() && r.clicked() {
            action = Some(HoverAction::Click);
        }
        (action, frame.response.union(r))
    }
}

/// A sunken box of the card: its heading and its rows, each key `key_width` wide, and with `keyed`
/// each row found by its key and value (`identical: sceTinyErrnoCallee (…)`); the index of the
/// row whose link was clicked.
fn sunken(
    ui: &mut Ui,
    t: &Tokens,
    heading: Option<&str>,
    rows: &[CardRow<'_>],
    key_width: f32,
    keyed: bool,
) -> Option<usize> {
    let c = &t.colour;
    let small = |text: &str, colour| {
        RichText::new(text.to_string())
            .font(t.font(t.text.small))
            .color(colour)
    };
    let mut action = None;
    egui::Frame::new()
        .fill(c.sunken)
        .corner_radius(f32::from(t.radius.frame))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = t.space.tight;
            if let Some(h) = heading {
                ui.label(small(h, c.muted));
            }
            for (i, row) in rows.iter().enumerate() {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = t.space.card_gap;
                    if !row.key.is_empty() {
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(key_width, 0.0), Sense::hover());
                        let g = egui::WidgetText::from(small(row.key, c.soft)).into_galley(
                            ui,
                            Some(egui::TextWrapMode::Extend),
                            f32::INFINITY,
                            t.font(t.text.small),
                        );
                        ui.painter().galley(rect.min, g, c.soft);
                        ui.add_space(0.0);
                    }
                    let colour = if row.dim { c.muted } else { c.bright };
                    let mut text = small(row.value, colour);
                    if row.link.is_some() {
                        text = text.color(c.teal).underline();
                    }
                    let r = ui.add(egui::Label::new(text).wrap().sense(if row.link.is_some() {
                        Sense::click()
                    } else {
                        Sense::hover()
                    }));
                    // A link is a button, found by its words.
                    if row.link.is_some() {
                        r.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, row.value)
                        });
                    } else if keyed && !row.key.is_empty() {
                        let words = format!("{}: {}", row.key, row.value);
                        r.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &words)
                        });
                    }
                    if row.link.is_some() && r.clicked() {
                        action = Some(i);
                    }
                });
            }
        });
    action
}
