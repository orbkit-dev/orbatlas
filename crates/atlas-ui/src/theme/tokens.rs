//! The redesign's tokens (docs/ui/redesign.md, ATL-55.2): the colours, the spacing and the text
//! styles of the boards, the two destinations a name has and the kinds of source, as words.
//! The atoms and the blocks take every colour and size from here; none of them writes one of its own.
//! It names no type of atlas-api: a view turns what atlas-api answers into these words.

use std::sync::Arc;

use egui::{Color32, FontFamily, FontId, Vec2};

const fn hex(s: u32) -> Color32 {
    Color32::from_rgb((s >> 16) as u8, (s >> 8) as u8, s as u8)
}

/// A colour over the page at `alpha` (0..1), as the boards' `rgba()` marks are.
fn over(c: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (alpha * 255.0).round() as u8)
}

/// The boards' colours, by what they are for.
#[derive(Clone, Debug, PartialEq)]
pub struct Colours {
    /// The page.
    pub bg: Color32,
    /// What is set into the page: code, an input, a result.
    pub sunken: Color32,
    /// A card on the page.
    pub raised: Color32,
    /// A menu or a popup.
    pub menu: Color32,
    /// A thin border, a separator.
    pub line: Color32,
    /// A control's border.
    pub line_strong: Color32,
    /// Running text.
    pub fg: Color32,
    /// A title, a name, the result's text.
    pub bright: Color32,
    /// A second line of text.
    pub soft: Color32,
    /// A label, a note, a key's words.
    pub muted: Color32,
    /// A line number.
    pub dim: Color32,
    /// What goes to the header; a link; the field being edited.
    pub teal: Color32,
    pub teal_line: Color32,
    pub teal_fill: Color32,
    /// FreeBSD; a line added; the primary button.
    pub green: Color32,
    pub green_line: Color32,
    pub green_fill: Color32,
    /// Text on a green button.
    pub green_on: Color32,
    /// A confirmation's text.
    pub green_soft: Color32,
    /// Measured; a line that will change.
    pub amber: Color32,
    pub amber_line: Color32,
    pub amber_fill: Color32,
    /// A line removed; a field refused.
    pub red: Color32,
    /// A refusal's text.
    pub red_soft: Color32,
    pub red_line: Color32,
    pub red_fill: Color32,
    /// A library's name; another firmware.
    pub blue: Color32,
    /// A constant in code.
    pub purple: Color32,
    /// A button that cannot be pressed.
    pub disabled_fill: Color32,
    /// A line of the result changed by the step just taken.
    pub mark_changed: Color32,
    /// A line of the result the current step will change.
    pub mark_will_change: Color32,
    /// A line removed, in a diff.
    pub mark_removed: Color32,
    /// A line added, in a diff.
    pub mark_added: Color32,
    /// The declaration selected.
    pub mark_selected: Color32,
    /// A box of something made in place, a banner of the way back (boards `Local`, `CodePanel`).
    pub teal_wash: Color32,
    /// A match Find found; the line of the match it is on (board `CodePanel`).
    pub found: Color32,
    pub line_current: Color32,
    /// A byte map's fields, one shade and the next, so a change of shade is a field boundary
    /// (boards `Structures`, `ModuleState`); bytes no code touches are the page's.
    pub shade_a: Color32,
    pub shade_b: Color32,
}

impl Default for Colours {
    fn default() -> Colours {
        Colours {
            bg: hex(0x10161d),
            sunken: hex(0x0c1117),
            raised: hex(0x141b23),
            menu: hex(0x151d26),
            line: hex(0x26313d),
            line_strong: hex(0x3a4756),
            fg: hex(0xd9e0e8),
            bright: hex(0xffffff),
            soft: hex(0xb3bdc9),
            muted: hex(0x8e99a8),
            dim: hex(0x7a8695),
            teal: hex(0x62cfd6),
            teal_line: hex(0x2b6f78),
            teal_fill: hex(0x17303a),
            green: hex(0x74d17f),
            green_line: hex(0x2f6b3a),
            green_fill: hex(0x16281b),
            green_on: hex(0x0c1410),
            green_soft: hex(0xa9e6b1),
            amber: hex(0xe3b341),
            amber_line: hex(0x8a6d1f),
            amber_fill: hex(0x231d10),
            red: hex(0xf07b7b),
            red_soft: hex(0xf4a3a3),
            red_line: hex(0xa14d4d),
            red_fill: hex(0x241a1c),
            blue: hex(0x9db8ff),
            purple: hex(0xdd88e6),
            disabled_fill: hex(0x1a232d),
            mark_changed: over(hex(0x74d17f), 0.18),
            mark_will_change: over(hex(0xe3b341), 0.16),
            mark_removed: over(hex(0xf07b7b), 0.10),
            mark_added: over(hex(0x74d17f), 0.12),
            mark_selected: over(hex(0x62cfd6), 0.14),
            teal_wash: hex(0x141f29),
            found: hex(0x3a3418),
            line_current: hex(0x17212b),
            shade_a: hex(0x1a2530),
            shade_b: hex(0x232f3c),
        }
    }
}

/// The boards' spacing, in points: gaps between things, and the padding inside each kind of thing.
#[derive(Clone, Debug, PartialEq)]
pub struct Space {
    /// Between the lines of one thing (a title and its note).
    pub tight: f32,
    /// Between the items of a list.
    pub small: f32,
    /// Between the parts of a row.
    pub gap: f32,
    /// Between the parts of a card.
    pub card_gap: f32,
    /// Between cards.
    pub section: f32,
    /// Inside a card.
    pub card: f32,
    /// Inside a tag: across, down.
    pub tag: Vec2,
    /// Inside a menu's item.
    pub item: Vec2,
    /// Inside an input.
    pub input: Vec2,
    /// Inside a button.
    pub button: Vec2,
    /// Inside a fix's button, under a refusal.
    pub button_small: Vec2,
    /// Inside a line of code or of a result.
    pub line: Vec2,
    /// A field's label column.
    pub label: f32,
    /// A button's least height.
    pub control: f32,
    /// The shell's columns (board `Main`, ATL-55.5): the queue folded to its rail, the queue open,
    /// the material's and the result's widths before they share what is left, and the evidence's.
    pub rail: f32,
    pub queue: f32,
    pub material: f32,
    pub result: f32,
    pub evidence: f32,
    /// The queue's round button.
    pub round: f32,
    /// ATL-55.10: the right-hand column of Project (its result and its setup), of Header (the
    /// declaration selected) and of Review (the verdict and the checks), as boards `Project`,
    /// `Header` and `Review` give them; and a table's first column, the name of a set or a library.
    pub side: f32,
    pub declaration: f32,
    pub verdict: f32,
    pub name_column: f32,
}

impl Default for Space {
    fn default() -> Space {
        Space {
            tight: 2.0,
            small: 6.0,
            gap: 8.0,
            card_gap: 10.0,
            section: 14.0,
            card: 14.0,
            tag: Vec2::new(6.0, 0.0),
            item: Vec2::new(12.0, 5.0),
            input: Vec2::new(8.0, 6.0),
            button: Vec2::new(16.0, 8.0),
            button_small: Vec2::new(10.0, 5.0),
            line: Vec2::new(12.0, 1.0),
            label: 44.0,
            control: 36.0,
            rail: 52.0,
            queue: 300.0,
            material: 400.0,
            result: 440.0,
            evidence: 300.0,
            round: 30.0,
            side: 340.0,
            declaration: 360.0,
            verdict: 400.0,
            name_column: 170.0,
        }
    }
}

/// The boards' corner radii.
#[derive(Clone, Debug, PartialEq)]
pub struct Radius {
    /// A tag, a badge.
    pub tag: u8,
    /// A button, an input, a menu's row.
    pub control: u8,
    /// A box of code or of a result.
    pub frame: u8,
    /// A card, a menu.
    pub card: u8,
}

impl Default for Radius {
    fn default() -> Radius {
        Radius {
            tag: 3,
            control: 4,
            frame: 6,
            card: 8,
        }
    }
}

/// The boards' text sizes. One face, JetBrains Mono, regular and bold.
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    /// Running text.
    pub body: f32,
    /// A note, a label, a tag, a key's words.
    pub small: f32,
    /// A line of code or of the result.
    pub code: f32,
    /// A group's heading in a menu.
    pub group: f32,
    /// A step's question, a card's title.
    pub heading: f32,
}

impl Default for Text {
    fn default() -> Text {
        Text {
            body: 13.0,
            small: 12.0,
            code: 12.5,
            group: 11.0,
            heading: 17.0,
        }
    }
}

/// Where a name goes (rule 7): into the header, or a reading aid only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Destination {
    Header,
    Reading,
}

impl Destination {
    pub const ALL: [Destination; 2] = [Destination::Header, Destination::Reading];

    pub fn words(self) -> &'static str {
        match self {
            Destination::Header => "goes to the header",
            Destination::Reading => "for reading only",
        }
    }
}

/// Who says so (rule 8), as words, never as a dot alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SourceKind {
    /// The tool read it from the code.
    Measured,
    /// Taken from FreeBSD's page or header.
    Freebsd,
    /// The person's own reading.
    You,
    /// A named model's reading.
    Model,
}

impl SourceKind {
    pub const ALL: [SourceKind; 4] = [
        SourceKind::Measured,
        SourceKind::Freebsd,
        SourceKind::You,
        SourceKind::Model,
    ];

    pub fn words(self) -> &'static str {
        match self {
            SourceKind::Measured => "measured",
            SourceKind::Freebsd => "FreeBSD",
            SourceKind::You => "you",
            SourceKind::Model => "model",
        }
    }
}

/// The colour of a tag's words and border, by what it says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tone {
    /// Running text on a muted border: for reading only.
    Neutral,
    Bright,
    Teal,
    Green,
    Amber,
    Red,
    Blue,
}

/// The colour of words, by what they are (ATL-55.10): the tones and the page's greys, as the
/// boards set them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ink {
    Fg,
    Bright,
    Soft,
    Muted,
    Teal,
    Green,
    /// A confirmation's green.
    GreenSoft,
    Amber,
    Red,
    /// A refusal's red.
    RedSoft,
    Blue,
}

/// A border drawn whole or in dashes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Line {
    Solid,
    Dashed,
}

/// How a tag is drawn: its tone and its border's line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Look {
    pub tone: Tone,
    pub line: Line,
}

/// Every token of the redesign.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tokens {
    pub colour: Colours,
    pub space: Space,
    pub radius: Radius,
    pub text: Text,
}

impl Tokens {
    fn key() -> egui::Id {
        egui::Id::new("atlas-ui.theme.tokens")
    }

    /// The fonts installed and these tokens kept in `ctx`, where [`Tokens::of`] finds them.
    pub fn install(self, ctx: &egui::Context) {
        super::install_fonts(ctx);
        ctx.data_mut(|d| d.insert_temp(Tokens::key(), Arc::new(self)));
    }

    /// The tokens `ctx` was given, or the boards' own where it was given none.
    pub fn of(ctx: &egui::Context) -> Arc<Tokens> {
        ctx.data(|d| d.get_temp::<Arc<Tokens>>(Tokens::key()))
            .unwrap_or_default()
    }

    pub fn font(&self, size: f32) -> FontId {
        FontId::new(size, FontFamily::Monospace)
    }

    pub fn bold(&self, size: f32) -> FontId {
        FontId::new(size, super::bold())
    }

    /// The bold face where `ctx` has it bound, else the regular one: fonts installed in a frame
    /// are bound from the next (ATL-55.4: a block drawn in the app's first frame).
    pub fn bold_in(&self, ctx: &egui::Context, size: f32) -> FontId {
        let bound = ctx.fonts(|f| f.definitions().families.contains_key(&super::bold()));
        if bound {
            self.bold(size)
        } else {
            self.font(size)
        }
    }

    /// A tone's colour: the words' and the border's alike, but for [`Tone::Neutral`]'s border.
    pub fn tone(&self, tone: Tone) -> Color32 {
        let c = &self.colour;
        match tone {
            Tone::Neutral => c.fg,
            Tone::Bright => c.bright,
            Tone::Teal => c.teal,
            Tone::Green => c.green,
            Tone::Amber => c.amber,
            Tone::Red => c.red,
            Tone::Blue => c.blue,
        }
    }

    /// The colour of `ink`.
    pub fn ink(&self, ink: Ink) -> Color32 {
        let c = &self.colour;
        match ink {
            Ink::Fg => c.fg,
            Ink::Bright => c.bright,
            Ink::Soft => c.soft,
            Ink::Muted => c.muted,
            Ink::Teal => c.teal,
            Ink::Green => c.green,
            Ink::GreenSoft => c.green_soft,
            Ink::Amber => c.amber,
            Ink::Red => c.red,
            Ink::RedSoft => c.red_soft,
            Ink::Blue => c.blue,
        }
    }

    /// The border of a tag in `tone`.
    pub fn tone_border(&self, tone: Tone) -> Color32 {
        match tone {
            Tone::Neutral => self.colour.muted,
            other => self.tone(other),
        }
    }

    /// The two badges (rule 7): solid teal into the header, dashed for reading only.
    pub fn destination(&self, d: Destination) -> Look {
        match d {
            Destination::Header => Look {
                tone: Tone::Teal,
                line: Line::Solid,
            },
            Destination::Reading => Look {
                tone: Tone::Neutral,
                line: Line::Dashed,
            },
        }
    }

    /// Source kinds: measured amber, FreeBSD green, a person's dashed, a model's blue dashed.
    pub fn source(&self, k: SourceKind) -> Look {
        match k {
            SourceKind::Measured => Look {
                tone: Tone::Amber,
                line: Line::Solid,
            },
            SourceKind::Freebsd => Look {
                tone: Tone::Green,
                line: Line::Solid,
            },
            SourceKind::Model => Look {
                tone: Tone::Blue,
                line: Line::Dashed,
            },
            SourceKind::You => Look {
                tone: Tone::Bright,
                line: Line::Dashed,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The words are the boards' and the specification's (rules 7 and 8), and no two badges or
    /// kinds look alike, so each can be told apart without its words. The control: two looks
    /// made equal are found.
    #[test]
    fn the_badges_and_the_kinds_are_words_and_differ() {
        let t = Tokens::default();
        let words: Vec<&str> = Destination::ALL.iter().map(|d| d.words()).collect();
        assert_eq!(words, ["goes to the header", "for reading only"]);
        let words: Vec<&str> = SourceKind::ALL.iter().map(|k| k.words()).collect();
        assert_eq!(words, ["measured", "FreeBSD", "you", "model"]);
        let mut looks: Vec<Look> = Destination::ALL.iter().map(|d| t.destination(*d)).collect();
        looks.extend(SourceKind::ALL.iter().map(|k| t.source(*k)));
        let distinct = |looks: &[Look]| {
            looks
                .iter()
                .enumerate()
                .all(|(i, a)| looks[i + 1..].iter().all(|b| a != b))
        };
        assert!(distinct(&looks));
        assert_eq!(t.destination(Destination::Header).line, Line::Solid);
        assert_eq!(t.destination(Destination::Reading).line, Line::Dashed);
        let mut same = looks.clone();
        same[1] = same[0];
        assert!(!distinct(&same), "two equal looks pass");
    }

    /// What `install` keeps is what `of` gives; without it, the boards' own. The control: other
    /// tokens installed are not the default.
    #[test]
    fn of_gives_what_install_kept() {
        let ctx = egui::Context::default();
        assert_eq!(*Tokens::of(&ctx), Tokens::default());
        let mut other = Tokens::default();
        other.text.body = 20.0;
        other.clone().install(&ctx);
        assert_eq!(*Tokens::of(&ctx), other);
        assert_ne!(*Tokens::of(&ctx), Tokens::default());
    }
}
