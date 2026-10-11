//! The Theme: the canvas designs' tokens (colours, radii, spacing, fonts), and what installs them.
//!
//! [`tokens`] is the redesign's (docs/ui/redesign.md, ATL-55.2): the atoms, the blocks and the
//! views draw from it alone (ATL-55.13: the old Theme the views drew from is gone). [`install`]
//! gives an app's context the tokens, the face and egui's own visuals in the tokens' colours.

pub mod tokens;

pub use tokens::{Destination, Ink, Line, Look, SourceKind, Tokens, Tone};

use std::sync::Arc;

use egui::{CornerRadius, FontData, FontDefinitions, FontFamily, Stroke};

const JETBRAINS_MONO: &[u8] = include_bytes!("../assets/fonts/JetBrainsMonoNL-Regular.ttf");
const JETBRAINS_MONO_BOLD: &[u8] = include_bytes!("../assets/fonts/JetBrainsMonoNL-Bold.ttf");

/// The family of the bold face, for the few places the designs set weight 700.
pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

/// `t` kept in `ctx`, JetBrains Mono for every family, and egui's visuals in the boards' colours,
/// so what egui itself draws (a scroll bar, a selection, a text cursor) is drawn as the boards do.
pub fn install(ctx: &egui::Context, t: &Tokens) {
    t.clone().install(ctx);
    install_style(ctx, t);
}

fn install_style(ctx: &egui::Context, t: &Tokens) {
    let c = &t.colour;
    let mut style = (*ctx.global_style()).clone();
    for (text_style, size) in [
        (egui::TextStyle::Body, t.text.body),
        (egui::TextStyle::Monospace, t.text.body),
        (egui::TextStyle::Button, t.text.body),
        (egui::TextStyle::Small, t.text.small),
        (egui::TextStyle::Heading, t.text.body + 1.0),
    ] {
        style.text_styles.insert(text_style, t.font(size));
    }
    let v = &mut style.visuals;
    *v = egui::Visuals::dark();
    v.panel_fill = c.bg;
    v.window_fill = c.raised;
    v.extreme_bg_color = c.bg;
    v.faint_bg_color = c.sunken;
    v.window_stroke = Stroke::new(1.0, c.line_strong);
    // No override_text_color: it would paint links in the text's colour too.
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, c.fg);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, c.fg);
    v.hyperlink_color = c.teal;
    v.selection.bg_fill = c.teal_fill;
    v.selection.stroke = Stroke::new(1.0, c.teal);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, c.line);
    v.widgets.inactive.bg_fill = c.bg;
    v.widgets.inactive.weak_bg_fill = c.bg;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, c.line_strong);
    v.widgets.hovered.weak_bg_fill = c.raised;
    v.widgets.hovered.bg_fill = c.raised;
    v.widgets.active.weak_bg_fill = c.teal_fill;
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = CornerRadius::same(t.radius.control);
    }
    style.spacing.item_spacing = egui::vec2(t.space.small, t.space.small);
    style.spacing.button_padding = t.space.button_small;
    style.spacing.interact_size.y = 26.0;
    ctx.set_global_style(style);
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
