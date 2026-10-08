//! Chip (a source) and Badge (a state): the two pills of the designs.

use egui::{Color32, CornerRadius, Response, RichText, Sense, Ui};

use crate::theme::Theme;

/// The tone a pill is drawn in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Green,
    Teal,
    Amber,
    Red,
    Neutral,
}

impl Tone {
    /// What a declaration resting on `kind` is drawn in.
    pub fn of_said(kind: &str) -> Tone {
        match kind {
            "names" => Tone::Green,
            "libc" | "wrapper" => Tone::Teal,
            "measured" | "libc_unchecked" => Tone::Amber,
            "guess" => Tone::Red,
            _ => Tone::Neutral,
        }
    }

    /// A card's state, as HoverCard draws it.
    pub fn of_state(state: &str) -> Tone {
        match state {
            "declared" => Tone::Green,
            "declared by libc" | "a proven thin wrapper" => Tone::Teal,
            "Ghidra's guess" => Tone::Red,
            "measured" | "pending" => Tone::Amber,
            _ => Tone::Neutral,
        }
    }

    /// The fill and the text colour.
    fn colours(self, t: &Theme) -> (Color32, Color32) {
        let hex = |s: u32| Color32::from_rgb((s >> 16) as u8, (s >> 8) as u8, s as u8);
        match self {
            Tone::Green => (hex(0x16241c), t.green),
            Tone::Teal => (hex(0x16302e), t.teal),
            Tone::Amber => (hex(0x2e2614), t.amber),
            Tone::Red => (hex(0x2a1719), t.red),
            Tone::Neutral => (hex(0x232a33), t.muted),
        }
    }
}

fn pill(ui: &mut Ui, t: &Theme, text: &str, tone: Tone, size: f32) -> Response {
    let (fill, colour) = tone.colours(t);
    // Laid out first and allocated at its size, so a wrapping row wraps before a pill rather
    // than letting it run past the edge.
    let galley = egui::WidgetText::from(RichText::new(text).size(size).color(colour)).into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::TextStyle::Body,
    );
    let pad = egui::vec2(7.0, 1.0);
    let (rect, r) = ui.allocate_exact_size(galley.size() + 2.0 * pad, Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(t.radius_pill), fill);
        ui.painter().galley(rect.min + pad, galley, colour);
    }
    let label = text.to_string();
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &label));
    r
}

/// Chip: where a fact comes from, its whole text on hover.
pub fn chip(ui: &mut Ui, t: &Theme, text: &str, tone: Tone, hover: Option<&str>) -> Response {
    let r = pill(ui, t, text, tone, t.small);
    match hover {
        Some(h) => r.on_hover_text(h),
        None => r,
    }
}

/// Badge: a state (declared, not measured, the decompiler's guess), its tone by the backend's word
/// for it and its text in plain words (ATL-55.3).
pub fn badge(ui: &mut Ui, t: &Theme, state: &str) -> Response {
    pill(
        ui,
        t,
        &crate::words::plain(state),
        Tone::of_state(state),
        t.tiny,
    )
}
