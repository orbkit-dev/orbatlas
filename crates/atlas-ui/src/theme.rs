//! The Theme: the canvas designs' tokens (colours, radii, spacing, fonts), and what installs them.
//!
//! [`tokens`] is the redesign's (docs/ui/redesign.md, ATL-55.2): the atoms and the blocks draw from
//! it alone; the views drawn from [`Theme`] move to it stage by stage.

pub mod tokens;

pub use tokens::{Destination, Ink, Line, Look, SourceKind, Tokens, Tone};

use std::sync::Arc;

use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Stroke};

use atlas_api::TokenKind;

const JETBRAINS_MONO: &[u8] = include_bytes!("../assets/fonts/JetBrainsMonoNL-Regular.ttf");
const JETBRAINS_MONO_BOLD: &[u8] = include_bytes!("../assets/fonts/JetBrainsMonoNL-Bold.ttf");

/// The family of the bold face, for the few places the designs set weight 700.
pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

#[derive(Clone, Debug)]
pub struct Theme {
    pub bg: Color32,
    pub panel: Color32,
    pub raised: Color32,
    pub line: Color32,
    pub line_strong: Color32,
    pub fg: Color32,
    pub bright: Color32,
    pub soft: Color32,
    pub muted: Color32,
    pub dim: Color32,
    pub faint: Color32,
    pub green: Color32,
    pub teal: Color32,
    pub red: Color32,
    pub amber: Color32,
    pub blue: Color32,
    pub purple: Color32,
    pub type_blue: Color32,
    pub sel: Color32,
    pub hl: Color32,
    pub token_bg: Color32,
    pub token_sel: Color32,
    pub radius_small: u8,
    pub radius: u8,
    pub radius_pill: u8,
    pub gap: f32,
    pub pad: i8,
    pub text: f32,
    pub small: f32,
    pub tiny: f32,
    /// A line of code: its text's size, and its height.
    pub code: f32,
    pub code_line: f32,
}

impl Default for Theme {
    /// The boards' own: every colour and size from the redesign's [`Tokens`] (ATL-55.6, docs/ui/
    /// redesign.md 8: a stage restyles everything its screens show), so the views drawn from the
    /// Theme draw what the blocks draw.
    fn default() -> Theme {
        Theme::of(&Tokens::default())
    }
}

impl Theme {
    /// The Theme of `t`: each of the old names given the token that stands for it on the boards.
    pub fn of(t: &Tokens) -> Theme {
        let c = &t.colour;
        Theme {
            bg: c.bg,
            panel: c.sunken,
            raised: c.raised,
            line: c.line,
            line_strong: c.line_strong,
            fg: c.fg,
            bright: c.bright,
            soft: c.soft,
            muted: c.muted,
            dim: c.dim,
            // No faint text on the boards: a note is muted, a line number dim.
            faint: c.dim,
            green: c.green,
            teal: c.teal,
            red: c.red,
            amber: c.amber,
            blue: c.blue,
            purple: c.purple,
            type_blue: c.blue,
            sel: c.teal_fill,
            hl: c.raised,
            token_bg: c.disabled_fill,
            token_sel: c.teal_fill,
            radius_small: t.radius.tag,
            radius: t.radius.frame,
            radius_pill: t.radius.card + 1,
            gap: t.space.small,
            pad: t.space.card_gap as i8,
            text: t.text.body,
            small: t.text.small,
            tiny: t.text.group,
            code: t.text.code,
            code_line: t.text.code * 1.5 + 2.0,
        }
    }
}

impl Theme {
    /// A token's colour by its kind, as serve's style.css draws `.c-<kind>`.
    pub fn token(&self, kind: TokenKind) -> Color32 {
        match kind {
            TokenKind::Type => self.type_blue,
            TokenKind::Function => self.green,
            TokenKind::Keyword => self.teal,
            TokenKind::Constant => self.purple,
            TokenKind::Comment => self.dim,
            TokenKind::Global => self.amber,
            // The boards set names and punctuation in the running text's colour.
            TokenKind::Variable
            | TokenKind::Parameter
            | TokenKind::Operator
            | TokenKind::Syntax => self.fg,
        }
    }

    /// A mark's colour by what it rests on (●, ◐, ◑, ◌, ○).
    pub fn said(&self, kind: &str) -> Color32 {
        match kind {
            "names" => self.green,
            "libc" | "wrapper" => self.teal,
            "measured" | "libc_unchecked" | "guess" => self.amber,
            _ => self.muted,
        }
    }

    pub fn mono(&self, size: f32) -> FontId {
        FontId::new(size, FontFamily::Monospace)
    }

    pub fn popup_frame(&self) -> egui::Frame {
        egui::Frame::new()
            .fill(self.raised)
            .stroke(Stroke::new(1.0, self.line_strong))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(12, 10))
            .shadow(egui::Shadow {
                offset: [0, 8],
                blur: 24,
                spread: 0,
                color: Color32::from_black_alpha(128),
            })
    }

    /// JetBrains Mono for every family, and the visuals of the boards.
    pub fn install(&self, ctx: &egui::Context) {
        install_fonts(ctx);
        self.install_style(ctx);
    }

    fn install_style(&self, ctx: &egui::Context) {
        let mut style = (*ctx.global_style()).clone();
        for (text_style, size) in [
            (egui::TextStyle::Body, self.text),
            (egui::TextStyle::Monospace, self.text),
            (egui::TextStyle::Button, self.text),
            (egui::TextStyle::Small, self.small),
            (egui::TextStyle::Heading, self.text + 1.0),
        ] {
            style.text_styles.insert(text_style, self.mono(size));
        }
        let v = &mut style.visuals;
        *v = egui::Visuals::dark();
        v.panel_fill = self.bg;
        v.window_fill = self.raised;
        v.extreme_bg_color = self.bg;
        v.faint_bg_color = self.panel;
        v.window_stroke = Stroke::new(1.0, self.line_strong);
        // No override_text_color: it would paint links in the text's colour too.
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, self.fg);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, self.fg);
        v.hyperlink_color = self.teal;
        v.selection.bg_fill = self.sel;
        v.selection.stroke = Stroke::new(1.0, self.teal);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, self.line);
        v.widgets.inactive.bg_fill = self.bg;
        v.widgets.inactive.weak_bg_fill = self.bg;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, self.line_strong);
        v.widgets.hovered.weak_bg_fill = self.hl;
        v.widgets.hovered.bg_fill = self.hl;
        v.widgets.active.weak_bg_fill = self.sel;
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = CornerRadius::same(self.radius_small + 1);
        }
        style.spacing.item_spacing = egui::vec2(self.gap, self.gap);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        style.spacing.interact_size.y = 26.0;
        ctx.set_global_style(style);
    }
}

/// JetBrains Mono, regular and bold, for every family: the one face of the boards, old and new.
pub(crate) fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "jetbrains-mono".into(),
        Arc::new(FontData::from_static(JETBRAINS_MONO)),
    );
    fonts.font_data.insert(
        "jetbrains-mono-bold".into(),
        Arc::new(FontData::from_static(JETBRAINS_MONO_BOLD)),
    );
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .insert(0, "jetbrains-mono".into());
    }
    let mut b = vec!["jetbrains-mono-bold".to_string()];
    b.extend(
        fonts.families[&FontFamily::Monospace]
            .iter()
            .skip(1)
            .cloned(),
    );
    fonts.families.insert(bold(), b);
    ctx.set_fonts(fonts);
}
