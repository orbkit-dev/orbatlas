//! The code view: Ghidra's C of the function selected, its tokens, the call card on hover, the
//! token menu on a right click, and Customize variable from the menu.

use egui::{Align2, Id, Pos2, Rect, RichText, Ui};

use atlas_api::{
    Action, Atlas, CallAt, CallCard, FunctionC, FunctionId, LocalId, Refusal, Revision, Subject,
    TokenAt, TokenMenu,
};

use super::customize::{Customize, Outcome};
use crate::components::{call_card, code_line, token_menu, TokenLook};
use crate::keys::KeyMap;
use crate::shell::action_command;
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

/// Find finds a token whose text holds the query, whatever the case.
fn finds(query: &str, text: &str) -> bool {
    let q = query.trim().to_lowercase();
    !q.is_empty() && text.to_lowercase().contains(&q)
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
    /// Find's text, while Find is open.
    pub find: Option<String>,
    find_focus: bool,
    /// Where the selected token was drawn last: Enter opens its menu there.
    selected_rect: Option<Rect>,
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
            find: None,
            find_focus: false,
            selected_rect: None,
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

    /// A popup or a dialog of the view is open: the plain keys are theirs.
    pub fn popup_open(&self) -> bool {
        self.menu.is_some()
            || self.customize.is_some()
            || self.card.as_ref().is_some_and(|c| c.pinned)
    }

    /// Find opened, its field focused.
    pub fn open_find(&mut self) {
        self.find.get_or_insert_with(String::new);
        self.find_focus = true;
    }

    /// How many tokens of the C Find finds.
    pub fn found(&self) -> usize {
        let (Some(q), Some((_, _, Ok(c)))) = (&self.find, &self.c) else {
            return 0;
        };
        c.lines
            .iter()
            .flat_map(|l| &l.tokens)
            .filter(|t| finds(q, &t.text))
            .count()
    }

    /// The C as last read, where it was.
    fn shown(&self) -> Option<&FunctionC> {
        match &self.c {
            Some((_, _, Ok(c))) => Some(c),
            _ => None,
        }
    }

    /// The selection moved by an arrow: `dx` tokens along the C, or `dy` lines, onto a token that
    /// is text.
    pub fn step(&mut self, sel: &mut Selection, dx: i32, dy: i32) {
        let Some(c) = self.shown() else { return };
        let text = |i: usize, j: usize| !c.lines[i].tokens[j].text.trim().is_empty();
        let all: Vec<(usize, usize)> = c
            .lines
            .iter()
            .enumerate()
            .flat_map(|(i, l)| (0..l.tokens.len()).map(move |j| (i, j)))
            .filter(|&(i, j)| text(i, j))
            .collect();
        let Some(first) = all.first().copied() else {
            return;
        };
        let at = sel
            .token
            .as_ref()
            .filter(|t| t.function == c.function)
            .map(|t| (t.line, t.token));
        let next = match at {
            None => first,
            Some(here) if dy == 0 => {
                let k = all.iter().position(|&p| p == here).unwrap_or(0) as i32 + dx;
                all[k.clamp(0, all.len() as i32 - 1) as usize]
            }
            Some((line, token)) => {
                let lines: Vec<usize> = {
                    let mut l: Vec<usize> = all.iter().map(|p| p.0).collect();
                    l.dedup();
                    l
                };
                let k = lines.iter().position(|&l| l == line).unwrap_or(0) as i32 + dy;
                let line = lines[k.clamp(0, lines.len() as i32 - 1) as usize];
                let on: Vec<usize> = all.iter().filter(|p| p.0 == line).map(|p| p.1).collect();
                let token = on
                    .iter()
                    .copied()
                    .min_by_key(|&j| (j as i64 - token as i64).abs())
                    .unwrap_or(on[0]);
                (line, token)
            }
        };
        sel.token = Some(TokenAt {
            function: c.function.clone(),
            line: next.0,
            token: next.1,
        });
    }

    /// The selected token's menu opened, where it is drawn (Enter).
    pub fn open_menu_at_selection(&mut self, atlas: &dyn Atlas, sel: &Selection) {
        let Some(token) = sel.token.clone() else {
            return;
        };
        let pos = self
            .selected_rect
            .map_or(Pos2::new(400.0, 200.0), |r| r.left_bottom());
        self.card = None;
        self.hover = None;
        self.menu = Some(Menu {
            answer: atlas.token_menu(atlas.revision(), &token),
            at: token,
            pos: pos + egui::vec2(2.0, 4.0),
            rect: None,
        });
    }

    /// What the selected token offers, from its menu.
    pub fn offers(&self, atlas: &dyn Atlas, sel: &Selection) -> Vec<Action> {
        let Some(token) = &sel.token else {
            return Vec::new();
        };
        match atlas.token_menu(atlas.revision(), token) {
            Ok(m) => m.items.iter().map(|i| i.action).collect(),
            Err(_) => Vec::new(),
        }
    }

    /// A token command run on the selected token, as its menu would run it.
    pub fn run_action(
        &mut self,
        action: Action,
        atlas: &mut dyn Atlas,
        sel: &Selection,
        ctx: &egui::Context,
        status: &mut Option<String>,
    ) {
        let (Some(token), Some(c)) = (sel.token.clone(), self.shown().cloned()) else {
            return;
        };
        let rev = atlas.revision();
        self.act(action, token, &c, rev, atlas, ctx, status);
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
        keys: &KeyMap,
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
        let found = self.found();
        if let Some(q) = &mut self.find {
            let mut close = false;
            ui.horizontal(|ui| {
                ui.label(RichText::new("Find").color(t.muted));
                let r = ui.add(
                    egui::TextEdit::singleline(q)
                        .desired_width(220.0)
                        .id_salt("find-query"),
                );
                r.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "find")
                });
                if self.find_focus {
                    r.request_focus();
                    self.find_focus = false;
                }
                if (r.has_focus() || r.lost_focus())
                    && ui.input(|i| i.key_pressed(egui::Key::Escape))
                {
                    close = true;
                }
                if !q.is_empty() {
                    ui.label(
                        RichText::new(format!("{found} found"))
                            .size(t.small)
                            .color(t.muted),
                    );
                }
                if ui.small_button("close").clicked() {
                    close = true;
                }
            });
            if close {
                self.find = None;
            }
        }
        ui.separator();

        let mut clicked = None;
        let mut secondary = None;
        let mut hovered_call = None;
        let menu_at = self.menu.as_ref().map(|m| m.at.clone());
        let query = self.find.clone().filter(|q| !q.trim().is_empty());
        let mut selected_rect = None;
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
                        } else if query
                            .as_deref()
                            .is_some_and(|q| finds(q, &line.tokens[j].text))
                        {
                            TokenLook::Found
                        } else {
                            TokenLook::Plain
                        }
                    };
                    let ev = code_line(ui, t, i, line, highlight, look);
                    if ev.selected.is_some() {
                        selected_rect = ev.selected;
                    }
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

        self.selected_rect = selected_rect;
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
            let r = token_menu(
                &ctx,
                t,
                Id::new("token-menu"),
                menu.pos,
                &menu.answer,
                |a| keys.words(&ctx, action_command(a)),
            );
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
