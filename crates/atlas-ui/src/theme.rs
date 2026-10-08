//! The Theme: the canvas designs' tokens (colours, radii, spacing, fonts), and what installs them.
//!
//! [`tokens`] is the redesign's (docs/ui/redesign.md, ATL-55.2): the atoms and the blocks draw from
//! it alone; the views drawn from [`Theme`] move to it stage by stage.

pub mod tokens;

pub use tokens::{Destination, Line, Look, SourceKind, Tokens, Tone};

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
    pub code_line: f32,
}

impl Default for Theme {
    /// The dark theme of the canvas boards (Main, HoverCard, LineMenu, SourceForm).
    fn default() -> Theme {
        let hex = |s: u32| Color32::from_rgb((s >> 16) as u8, (s >> 8) as u8, s as u8);
        Theme {
            bg: hex(0x0d1014),
            panel: hex(0x12161b),
            raised: hex(0x151b22),
            line: hex(0x252c35),
            line_strong: hex(0x34404d),
            fg: hex(0xd4dbe3),
            bright: hex(0xeef2f6),
            soft: hex(0xc7d0da),
            muted: hex(0x8a95a3),
            dim: hex(0x6f7b88),
            faint: hex(0x4a5460),
            green: hex(0x7ccf7c),
            teal: hex(0x56c2c6),
            red: hex(0xef6f6c),
            amber: hex(0xe3b95f),
            blue: hex(0x7aa7ff),
            purple: hex(0xd58ae0),
            type_blue: hex(0x9dbdff),
            sel: hex(0x1a2733),
            hl: hex(0x18222c),
            token_bg: hex(0x1b232c),
            token_sel: hex(0x2a3a4a),
            radius_small: 3,
            radius: 6,
            radius_pill: 9,
            gap: 6.0,
            pad: 10,
            text: 12.0,
            small: 11.0,
            tiny: 10.0,
            code_line: 21.0,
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
            TokenKind::Variable | TokenKind::Parameter => self.fg,
            TokenKind::Global => self.amber,
            TokenKind::Operator | TokenKind::Syntax => self.muted,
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
            (egui::TextStyle::Heading, 14.0),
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
        v.hyperlink_color = self.blue;
        v.selection.bg_fill = self.sel;
        v.selection.stroke = Stroke::new(1.0, self.teal);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, self.line);
        v.widgets.inactive.bg_fill = self.bg;
        v.widgets.inactive.weak_bg_fill = self.bg;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, hexa(0x2f3843));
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
        style.spacing.button_padding = egui::vec2(10.0, 4.0);
        style.spacing.interact_size.y = 26.0;
        ctx.set_global_style(style);
    }
}

fn hexa(s: u32) -> Color32 {
    Color32::from_rgb((s >> 16) as u8, (s >> 8) as u8, s as u8)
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
