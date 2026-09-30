//! The code view: Ghidra's C of the function selected, its tokens, the call card on hover, the
//! token menu on a right click, and Customize variable from the menu.

use egui::{Align2, Id, Pos2, Rect, RichText, Ui};

use atlas_api::{
    Action, Atlas, CallAt, CallCard, FunctionC, FunctionId, LocalId, Refusal, Revision, Subject,
    TokenAt, TokenMenu,
};

use super::customize::{Customize, Outcome};
use crate::components::{call_card, code_line, token_menu, TokenLook};
use crate::theme::Theme;
use crate::Selection;

/// What closes the token menu. Both are on; a test turns one off as its control.
#[derive(Clone, Copy, Debug)]
pub struct MenuClosing {
    pub on_escape: bool,
    pub on_press_outside: bool,
}

impl Default for MenuClosing {
    fn default() -> MenuClosing {
        MenuClosing {
            on_escape: true,
            on_press_outside: true,
        }
    }
}

/// The room a card needs under its call; with less, it opens over the call.
const CARD_ROOM: f32 = 260.0;

struct Hover {
    at: CallAt,
    since: f64,
    rect: Rect,
}

struct Card {
    at: CallAt,
    pos: Pos2,
    /// Where its top left is drawn: `pos`, or above it by the card's height.
    shown: Pos2,
    pivot: Align2,
    answer: Result<CallCard, Refusal>,
    rect: Option<Rect>,
    /// Opened from the menu rather than by hovering: it stays until Esc or a press outside.
    pinned: bool,
}

struct Menu {
    at: TokenAt,
    pos: Pos2,
    answer: Result<TokenMenu, Refusal>,
    rect: Option<Rect>,
}

pub struct CodeView {
    c: Option<(Revision, FunctionId, Result<FunctionC, Refusal>)>,
    hover: Option<Hover>,
    card: Option<Card>,
    menu: Option<Menu>,
    customize: Option<Customize>,
    /// Seconds the pointer rests on a call before its card opens.
    pub hover_delay: f64,
    pub closing: MenuClosing,
}

impl Default for CodeView {
    fn default() -> CodeView {
        CodeView {
            c: None,
            hover: None,
            card: None,
            menu: None,
            customize: None,
            hover_delay: 0.4,
            closing: MenuClosing::default(),
        }
    }
}

impl CodeView {
    pub fn menu_open(&self) -> bool {
        self.menu.is_some()
    }

    pub fn card_open(&self) -> bool {
        self.card.is_some()
    }

    pub fn customize_open(&self) -> bool {
        self.customize.is_some()
    }

    /// The C, read again when the revision or the function changed: a view never shows state
    /// from before an edit.
    fn read(&mut self, atlas: &dyn Atlas, function: &FunctionId) {
        let rev = atlas.revision();
        let fresh = matches!(&self.c, Some((r, f, _)) if *r == rev && f == function);
        if !fresh {
            self.c = Some((rev, function.clone(), atlas.function_c(rev, function)));
            self.hover = None;
            self.card = None;
            self.menu = None;
        }
    }

    pub fn ui(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        atlas: &mut dyn Atlas,
        sel: &mut Selection,
        status: &mut Option<String>,
    ) {
        let Some(function) = sel.function.clone() else {
            ui.label(RichText::new("choose a function").color(t.dim));
            return;
        };
        self.read(atlas, &function);
        let Some((rev, _, answer)) = &self.c else {
            return;
        };
        let rev = *rev;
        let c = match answer {
            Ok(c) => c.clone(),
            Err(r) => {
                ui.label(RichText::new(r.to_string()).color(t.red));
                return;
            }
        };

        ui.horizontal(|ui| {
            ui.label(RichText::new("Ghidra's C").color(t.bright));
            ui.label(RichText::new(format!("{} · {}", function.library, c.name)).color(t.muted));
            if let Some(said) = &c.said {
                ui.label(RichText::new(&said.mark).color(t.said(&said.kind)))
                    .on_hover_text(&said.words);
            }
            ui.label(
                RichText::new("hover a call · right click a token")
                    .size(t.small)
                    .color(t.dim),
            );
        });
        ui.separator();

        let mut clicked = None;
        let mut secondary = None;
        let mut hovered_call = None;
        let menu_at = self.menu.as_ref().map(|m| m.at.clone());
        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (i, line) in c.lines.iter().enumerate() {
                    let highlight = sel.token.as_ref().is_some_and(|s| s.line == i);
                    let look = |j: usize| {
                        let here = |a: &Option<TokenAt>| {
                            a.as_ref().is_some_and(|a| a.line == i && a.token == j)
                        };
                        if here(&menu_at) {
                            TokenLook::Menu
                        } else if here(&sel.token) {
                            TokenLook::Selected
                        } else {
                            TokenLook::Plain
                        }
                    };
                    let ev = code_line(ui, t, i, line, highlight, look);
                    if let Some(j) = ev.clicked {
                        clicked = Some((i, j));
                    }
                    if let Some((j, pos)) = ev.secondary {
                        secondary = Some((i, j, pos));
                    }
                    if let Some((j, rect)) = ev.hovered {
                        if let Some(Subject::Call { call }) = &line.tokens[j].subject {
                            hovered_call = Some((i, *call, rect));
                        }
                    }
                }
            });

        let at = |line, token| TokenAt {
            function: function.clone(),
            line,
            token,
        };
        if let Some((i, j)) = clicked {
            sel.token = Some(at(i, j));
        }
        let ctx = ui.ctx().clone();
        let now = ui.input(|i| i.time);

        // The token menu: opened by a right click, closed by Esc and by a press outside it.
        if let Some((i, j, pos)) = secondary {
            let token = at(i, j);
            sel.token = Some(token.clone());
            self.card = None;
            self.hover = None;
            self.menu = Some(Menu {
                answer: atlas.token_menu(rev, &token),
                at: token,
                pos: pos + egui::vec2(2.0, 4.0),
                rect: None,
            });
        } else if let Some(menu) = &self.menu {
            let escape = self.closing.on_escape && ui.input(|i| i.key_pressed(egui::Key::Escape));
            let outside = self.closing.on_press_outside
                && ui.input(|i| {
                    i.pointer.any_pressed()
                        && i.pointer
                            .press_origin()
                            .is_some_and(|p| menu.rect.is_some_and(|r| !r.contains(p)))
                });
            if escape || outside {
                self.menu = None;
            }
        }
        if let Some(menu) = &mut self.menu {
            let r = token_menu(&ctx, t, Id::new("token-menu"), menu.pos, &menu.answer);
            menu.rect = Some(r.rect);
            if let Some(action) = r.picked {
                let token = menu.at.clone();
                self.menu = None;
                self.act(action, token, &c, rev, atlas, &ctx, status);
            }
        }

        // The call card: after the pointer rests on a call, until it leaves the call and the card.
        if self.menu.is_none() && self.customize.is_none() {
            match hovered_call {
                Some((line, call, rect)) => {
                    let call_at = CallAt {
                        function: function.clone(),
                        line,
                        call,
                    };
                    let same = self.hover.as_ref().is_some_and(|h| h.at == call_at);
                    if !same {
                        if self.card.as_ref().is_some_and(|c| c.at != call_at) {
                            self.card = None;
                        }
                        self.hover = Some(Hover {
                            at: call_at,
                            since: now,
                            rect,
                        });
                    }
                    if let Some(h) = &self.hover {
                        let waited = now - h.since;
                        if self.card.is_none() {
                            if waited >= self.hover_delay {
                                self.open_card(
                                    h.at.clone(),
                                    h.rect,
                                    rev,
                                    atlas,
                                    false,
                                    ctx.content_rect(),
                                );
                            } else {
                                ctx.request_repaint_after_secs((self.hover_delay - waited) as f32);
                            }
                        }
                    }
                }
                None if self.card.as_ref().is_some_and(|c| c.pinned) => {
                    let rect = self.card.as_ref().and_then(|c| c.rect);
                    let close = ui.input(|i| {
                        i.key_pressed(egui::Key::Escape)
                            || (i.pointer.any_pressed()
                                && i.pointer
                                    .press_origin()
                                    .is_some_and(|p| rect.is_some_and(|r| !r.contains(p))))
                    });
                    if close {
                        self.card = None;
                    }
                }
                None => {
                    let pointer = ui.input(|i| i.pointer.hover_pos());
                    let on_card = self
                        .card
                        .as_ref()
                        .and_then(|c| c.rect)
                        .zip(pointer)
                        .is_some_and(|(r, p)| r.contains(p));
                    if !on_card {
                        self.hover = None;
                        self.card = None;
                    }
                }
            }
        }
        if let Some(card) = &mut self.card {
            if card.pivot == Align2::LEFT_BOTTOM {
                // Over the call: its bottom 6 points above the call's top, by its last height.
                let height = card.rect.map_or(CARD_ROOM, |r| r.height());
                card.shown = card.pos - egui::vec2(0.0, height);
            }
            let r = call_card(&ctx, t, Id::new("call-card"), card.shown, &card.answer);
            card.rect = Some(r.rect);
            if r.clicked() {
                if let Ok(c) = &card.answer {
                    *status = Some(format!("follow: {}", c.follow));
                }
            }
        }

        if let Some(customize) = &mut self.customize {
            match customize.ui(&ctx, t, atlas) {
                Outcome::Open => {}
                Outcome::Close => self.customize = None,
                Outcome::Applied(message) => {
                    *status = Some(message);
                    self.customize = None;
                }
            }
        }
    }

    /// The card under the call, or over it where the page has no room below.
    fn open_card(
        &mut self,
        at: CallAt,
        rect: Rect,
        rev: Revision,
        atlas: &dyn Atlas,
        pinned: bool,
        screen: Rect,
    ) {
        let above = screen.bottom() - rect.bottom() < CARD_ROOM;
        let (pos, pivot) = if above {
            (rect.left_top() - egui::vec2(0.0, 6.0), Align2::LEFT_BOTTOM)
        } else {
            (rect.left_bottom() + egui::vec2(0.0, 6.0), Align2::LEFT_TOP)
        };
        self.card = Some(Card {
            answer: atlas.call_card(rev, &at),
            at,
            pos,
            shown: pos,
            pivot,
            rect: None,
            pinned,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn act(
        &mut self,
        action: Action,
        token: TokenAt,
        c: &FunctionC,
        rev: Revision,
        atlas: &mut dyn Atlas,
        ctx: &egui::Context,
        status: &mut Option<String>,
    ) {
        let tok = &c.lines[token.line].tokens[token.token];
        match (action, &tok.subject) {
            (Action::Customize, Some(Subject::Local { storage })) => {
                let local = LocalId {
                    function: token.function.clone(),
                    storage: storage.clone(),
                };
                match atlas.customize_form(rev, &local) {
                    Ok(form) => self.customize = Some(Customize::new(form, rev)),
                    Err(r) => *status = Some(r.to_string()),
                }
            }
            (Action::Card, Some(Subject::Call { call })) => {
                let at = CallAt {
                    function: token.function.clone(),
                    line: token.line,
                    call: *call,
                };
                let pos = ctx.input(|i| i.pointer.hover_pos()).unwrap_or_default();
                let screen = ctx.content_rect();
                self.open_card(
                    at,
                    Rect::from_min_size(pos, egui::Vec2::ZERO),
                    rev,
                    atlas,
                    true,
                    screen,
                );
            }
            (Action::Copy, _) => ctx.copy_text(tok.text.clone()),
            (other, _) => *status = Some(format!("{other:?}: not in the spike")),
        }
    }
}
