//! CodeLine and Token: one line of the C, each token coloured by its kind, clickable and hoverable.

use egui::{Color32, Pos2, Rect, Response, RichText, Sense, Ui};

use atlas_api::{CodeLine, Subject, Token};

use crate::theme::Theme;

/// How a token is drawn: plain, picked (selected), or under an open menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenLook {
    Plain,
    Selected,
    Menu,
    /// What Find finds.
    Found,
    /// Inside the text selected by a drag (ATL-2.4).
    Range,
    /// A brace of the selected line, or its match (ATL-47).
    Brace,
}

/// One token. A token that is about something (a local, a call, a global) senses clicks.
pub fn token(ui: &mut Ui, t: &Theme, token: &Token, look: TokenLook) -> Response {
    let mut text = RichText::new(&token.text)
        .font(t.mono(t.text))
        .color(t.token(token.kind));
    let actionable = token.subject.is_some();
    match look {
        TokenLook::Selected => text = text.background_color(t.token_sel).color(t.bright),
        TokenLook::Menu => text = text.background_color(t.token_sel),
        TokenLook::Found => text = text.background_color(t.hl).underline(),
        TokenLook::Range => text = text.background_color(t.token_sel),
        TokenLook::Brace => text = text.background_color(t.token_sel).color(t.amber).strong(),
        TokenLook::Plain => {}
    }
    if matches!(token.subject, Some(Subject::Call { .. })) && look == TokenLook::Plain {
        text = text.color(t.green);
    }
    // Every token takes a right click: the menu says what it offers, even nothing.
    let r = ui.add(
        egui::Label::new(text)
            .selectable(false)
            .sense(Sense::click()),
    );
    if actionable && r.hovered() {
        ui.painter().line_segment(
            [r.rect.left_bottom(), r.rect.right_bottom()],
            egui::Stroke::new(1.0, t.muted),
        );
    }
    r
}

/// What happened on a line this frame.
#[derive(Default)]
pub struct LineEvents {
    /// A token clicked with the primary button.
    pub clicked: Option<usize>,
    /// A token right clicked, and where.
    pub secondary: Option<(usize, Pos2)>,
    /// The token under the pointer, and its rect.
    pub hovered: Option<(usize, Rect)>,
    /// Where the token drawn as selected is.
    pub selected: Option<Rect>,
    /// Where each token was drawn, for a drag across tokens and lines.
    pub rects: Vec<Rect>,
}

/// Line `n` (0-based) of the C, its number in the gutter. `look` says how token `j` is drawn.
pub fn code_line(
    ui: &mut Ui,
    t: &Theme,
    n: usize,
    line: &CodeLine,
    highlight: bool,
    look: impl Fn(usize) -> TokenLook,
) -> LineEvents {
    let mut events = LineEvents::default();
    let fill = if highlight {
        t.hl
    } else {
        Color32::TRANSPARENT
    };
    egui::Frame::new().fill(fill).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.set_min_height(t.code_line);
            let (gutter, _) = ui.allocate_exact_size(egui::vec2(44.0, t.code_line), Sense::hover());
            ui.painter().text(
                gutter.right_center() - egui::vec2(12.0, 0.0),
                egui::Align2::RIGHT_CENTER,
                (n + 1).to_string(),
                t.mono(t.text),
                t.faint,
            );
            for (j, tok) in line.tokens.iter().enumerate() {
                let l = look(j);
                let r = token(ui, t, tok, l);
                events.rects.push(r.rect);
                if l == TokenLook::Selected {
                    events.selected = Some(r.rect);
                }
                if r.clicked() {
                    events.clicked = Some(j);
                }
                if r.secondary_clicked() {
                    let at = r.interact_pointer_pos().unwrap_or(r.rect.left_bottom());
                    events.secondary = Some((j, at));
                }
                if r.hovered() {
                    events.hovered = Some((j, r.rect));
                }
                if let Some(said) = &tok.said {
                    if tok.kind == atlas_api::TokenKind::Function {
                        ui.label(
                            RichText::new(&said.mark)
                                .size(t.tiny)
                                .color(t.said(&said.kind)),
                        )
                        .on_hover_text(&said.words);
                    }
                }
            }
        });
    });
    events
}
