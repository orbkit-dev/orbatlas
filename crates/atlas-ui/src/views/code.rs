//! The code view: Ghidra's C of the function selected and its listing, as two tabs; its tokens,
//! the call card on hover, the token menu on a right click; a call followed and the way back;
//! a library nothing measures read-only under its banner; text selected by a drag across tokens
//! and lines and copied as shown; Customize variable, one value of a merged variable, and a
//! global's structure and field, from the menu.

use egui::{Align2, Id, Pos2, Rect, RichText, Ui};

use atlas_api::{
    Action, Atlas, CallAt, CallCard, CodeLine, Command, Fold, Followed, FunctionC, FunctionId,
    Listing, LocalId, MenuItem, MenuKind, Refusal, Revision, Subject, TokenAt, TokenMenu, TypeAt,
    TypeCard, View,
};

use super::annotate::{unexported, LabelDialog, ValueDialog};
use super::customize::{Customize, Outcome};
use super::global::GlobalDialog;
use super::split::{Done, SplitView};
use crate::components::braces::{self, Matched};
use crate::components::{call_card, code_line, token_menu, type_card, TokenLook};
use crate::keys::KeyMap;
use crate::shell::action_command;
use crate::theme::Theme;
use crate::{LineAt, Selection};

/// What closes the token menu. All are on; a test turns one off as its control.
#[derive(Clone, Copy, Debug)]
pub struct MenuClosing {
    pub on_escape: bool,
    pub on_press_outside: bool,
    pub on_scroll: bool,
}

impl Default for MenuClosing {
    fn default() -> MenuClosing {
        MenuClosing {
            on_escape: true,
            on_press_outside: true,
            on_scroll: true,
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

/// The listing's tab, as the redesign says it (section 3).
pub const ASSEMBLY: &str = "Assembly";

/// The front end's own items of the token menu, after the token's.
pub const COPY_LINE: &str = "Copy line";
pub const COPY_FUNCTION: &str = "Copy function";

/// What a rest of the pointer opens a card of: a call, or a type the C names (ATL-23), a field's
/// being its structure's with the field (its name and offset) marked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rest {
    Call(CallAt),
    Type {
        at: TypeAt,
        field: Option<(String, u64)>,
    },
}

/// A type card open, as last answered, and the field it marks.
pub type TypeCardShown<'a> = (&'a Result<TypeCard, Refusal>, Option<&'a (String, u64)>);

/// A card's answer: a call's, or a type's.
#[derive(Clone, Debug)]
enum Answer {
    Call(Result<CallCard, Refusal>),
    Type(Result<TypeCard, Refusal>),
}

impl Answer {
    fn loading(&self) -> bool {
        match self {
            Answer::Call(a) => crate::cache::loading(a),
            Answer::Type(a) => crate::cache::loading(a),
        }
    }
}

struct Hover {
    at: Rest,
    since: f64,
    rect: Rect,
}

struct Card {
    at: Rest,
    pos: Pos2,
    /// Where its top left is drawn: `pos`, or above it by the card's height.
    shown: Pos2,
    pivot: Align2,
    answer: Answer,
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

/// What a queued action runs again: a token action, or a call card's click that follows it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Again {
    Act(Action, TokenAt),
    Follow(CallAt),
}

/// An action clicked while its answer was Loading (ATL-21): run again each frame until it answers,
/// dropped once the revision or the selection it was clicked on is no longer the one shown.
#[derive(Clone, Debug)]
struct Queued {
    again: Again,
    rev: Revision,
    function: Option<FunctionId>,
    token: Option<TokenAt>,
}

/// The view's own menu, on a right click away from a token.
struct ViewMenu {
    pos: Pos2,
    line: Option<usize>,
    rect: Option<Rect>,
}

/// Something done on a token refused (ATL-55.3): drawn under the token it was done on, never in
/// the status bar, until a press anywhere, Esc, or another token or function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenRefusal {
    /// The token it was done on; none for the function shown (F2 on an export).
    pub token: Option<TokenAt>,
    pub function: Option<FunctionId>,
    pub why: String,
    pub precise: String,
    /// It was an edit: it says nothing changed.
    pub edit: bool,
}

/// Where the code view was: what Back returns to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub function: FunctionId,
    pub view: View,
    pub line: Option<usize>,
}

/// A token of the view: its line and its index.
pub type TokenPos = (usize, usize);

/// Text selected by a drag, from one token to another, both in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextRange {
    pub from: TokenPos,
    pub to: TokenPos,
}

impl TextRange {
    fn of(a: TokenPos, b: TokenPos) -> TextRange {
        if a <= b {
            TextRange { from: a, to: b }
        } else {
            TextRange { from: b, to: a }
        }
    }

    fn holds(&self, p: TokenPos) -> bool {
        self.from <= p && p <= self.to
    }
}

/// The text of `range` of `lines`, as shown: the lines joined by a newline.
pub fn range_text(lines: &[CodeLine], range: TextRange) -> String {
    let rows: Vec<(usize, CodeLine)> = lines.iter().cloned().enumerate().collect();
    range_text_of(&rows, range)
}

/// The text of `range` of the lines drawn, each with its index in the C: the lines a fold hides
/// are not drawn, and not copied (ATL-24).
pub fn range_text_of(rows: &[(usize, CodeLine)], range: TextRange) -> String {
    let mut out = Vec::new();
    for (i, line) in rows
        .iter()
        .filter(|(i, _)| range.from.0 <= *i && *i <= range.to.0)
        .map(|(i, l)| (*i, l))
    {
        let tokens = &line.tokens;
        let first = if i == range.from.0 { range.from.1 } else { 0 };
        let last = if i == range.to.0 {
            range.to.1.min(tokens.len().saturating_sub(1))
        } else {
            tokens.len().saturating_sub(1)
        };
        let text: String = tokens
            .iter()
            .enumerate()
            .filter(|(j, _)| *j >= first && *j <= last)
            .map(|(_, t)| t.text.as_str())
            .collect();
        out.push(text);
    }
    out.join("\n")
}

fn line_text(line: &CodeLine) -> String {
    line.tokens.iter().map(|t| t.text.as_str()).collect()
}

/// The label of a fold's line (ATL-24): `▸ /* stack protector: … */` while folded, `▾ …` open.
pub fn fold_label(f: &Fold, folded: bool) -> String {
    format!(
        "{} {}",
        if folded { '▸' } else { '▾' },
        line_text(&f.line).trim()
    )
}

/// `line` shown `by` characters less indented: what a fold's guarded body is drawn as.
fn dedented(line: &CodeLine, by: usize) -> CodeLine {
    let mut line = line.clone();
    if let Some(first) = line.tokens.first_mut() {
        if first.text.trim().is_empty() {
            let keep = first.text.len().saturating_sub(by);
            first.text.truncate(keep);
        }
    }
    line
}

/// The C with its comments in plain words (ATL-55.3): what orbatlas writes into the C it tells
/// the decompiler (a prototype's reason, the callees recovered) is a message of its, not the
/// decompiler's code, and is shown, copied and found as the vocabulary says it. A comment token
/// alone changes: every token keeps its place, `(line, token)` still the C's.
fn plain_comments(mut c: FunctionC) -> FunctionC {
    c.lines.iter_mut().for_each(plain_line);
    c.folds.iter_mut().for_each(|f| plain_line(&mut f.line));
    c
}

/// A line's comments in plain words: each run of a comment's tokens (the decompiler splits one
/// into its words, the spaces between them its syntax) worded whole, its words in its first token
/// and the run's other tokens left empty, so a phrase is worded as one and no token moves.
pub fn plain_line(line: &mut CodeLine) {
    use atlas_api::TokenKind;
    let comment = |t: &atlas_api::Token| t.kind == TokenKind::Comment;
    let blank = |t: &atlas_api::Token| t.kind != TokenKind::Comment && t.text.trim().is_empty();
    let mut i = 0;
    while i < line.tokens.len() {
        if !comment(&line.tokens[i]) {
            i += 1;
            continue;
        }
        let mut end = i + 1;
        while end < line.tokens.len() && (comment(&line.tokens[end]) || blank(&line.tokens[end])) {
            end += 1;
        }
        // A trailing space belongs to what follows, not to the comment.
        while end > i + 1 && blank(&line.tokens[end - 1]) {
            end -= 1;
        }
        let run: String = line.tokens[i..end]
            .iter()
            .map(|t| t.text.as_str())
            .collect();
        let worded = crate::words::plain(&run);
        // The run's own spaces at its ends, which wording trims, kept.
        let lead: String = run.chars().take_while(|c| c.is_whitespace()).collect();
        let trail: String = run
            .chars()
            .rev()
            .take_while(|c| c.is_whitespace())
            .collect();
        let worded = format!("{lead}{}{trail}", worded.trim());
        if worded != run {
            line.tokens[i].text = worded;
            for t in &mut line.tokens[i + 1..end] {
                t.text.clear();
            }
        }
        i = end;
    }
}

/// A row the C draws: a fold's line, folded or open, or a line of the C by its index.
enum Row {
    Fold(Fold, bool),
    Line(usize, CodeLine),
}

pub struct CodeView {
    c: Option<(Revision, FunctionId, Result<FunctionC, Refusal>)>,
    listing: Option<(Revision, FunctionId, Result<Listing, Refusal>)>,
    /// The tab shown: the C or the listing.
    pub view: View,
    shown_view: View,
    hover: Option<Hover>,
    card: Option<Card>,
    menu: Option<Menu>,
    view_menu: Option<ViewMenu>,
    customize: Option<Customize>,
    value: Option<ValueDialog>,
    /// ATL-45: a local's split window, opened by the token menu's Split… (ATL-49).
    pub split: Option<SplitView>,
    global: Option<GlobalDialog>,
    label: Option<LabelDialog>,
    /// Find's text, while Find is open.
    pub find: Option<String>,
    find_focus: bool,
    /// Where the selected token was drawn last: Enter opens its menu there.
    selected_rect: Option<Rect>,
    /// Seconds the pointer rests on a call before its card opens.
    pub hover_delay: f64,
    pub closing: MenuClosing,
    /// The places left by following a call, the last one last.
    pub back: Vec<Place>,
    /// A line to scroll to on the next frame.
    scroll_to: Option<usize>,
    /// The lines Show every use marks.
    uses: Vec<usize>,
    /// The text selected by a drag, or by Select all.
    pub range: Option<TextRange>,
    anchor: Option<TokenPos>,
    /// Where each token was drawn last frame.
    rects: Vec<(TokenPos, Rect)>,
    /// The text the view last put on the clipboard.
    pub copied: Option<String>,
    /// The actions clicked while their answer was Loading, one per action (ATL-21).
    queued: Vec<Queued>,
    /// Whether such an action is queued; a test turns it off as its control.
    pub queue: bool,
    /// View > Show compiler-inserted code (ATL-24): no fold folds.
    pub compiler: bool,
    /// The folds opened by a click on their line, by function and the line they stand at.
    opened: Vec<(FunctionId, usize)>,
    /// What was last refused on a token, drawn under it (ATL-55.3).
    pub refusal: Option<TokenRefusal>,
    /// When it was drawn first: a press that came before does not close it.
    refused_at: Option<f64>,
    /// The function being named (the selection's), whose arguments are named in their steps alone
    /// (ATL-55.4, docs/ui/redesign.md 6).
    named: Option<FunctionId>,
}

impl Default for CodeView {
    fn default() -> CodeView {
        CodeView {
            c: None,
            listing: None,
            view: View::C,
            shown_view: View::C,
            hover: None,
            card: None,
            menu: None,
            view_menu: None,
            customize: None,
            value: None,
            split: None,
            global: None,
            label: None,
            find: None,
            find_focus: false,
            selected_rect: None,
            hover_delay: 0.4,
            closing: MenuClosing::default(),
            back: Vec::new(),
            scroll_to: None,
            uses: Vec::new(),
            range: None,
            anchor: None,
            rects: Vec::new(),
            copied: None,
            named: None,
            queued: Vec::new(),
            queue: true,
            compiler: false,
            opened: Vec::new(),
            refusal: None,
            refused_at: None,
        }
    }
}

/// The extra items of a menu: Copy line, where there is a `line`, and Copy function, `name`.
fn extras(line: Option<usize>, name: &str) -> Vec<(String, String, Option<String>)> {
    let mut out = Vec::new();
    if let Some(l) = line {
        out.push((COPY_LINE.to_string(), format!("line {}", l + 1), None));
    }
    out.push((COPY_FUNCTION.to_string(), name.to_string(), None));
    out
}

/// What the pointer did on the lines drawn: the token clicked and right-clicked (with where), and
/// what it rests on that has a card (a call, a type, a field); and the area they were drawn in.
struct Drawn {
    area: Rect,
    clicked: Option<TokenPos>,
    secondary: Option<(usize, usize, Pos2)>,
    hovered: Option<(Rest, Rect)>,
}

/// What resting on a token of `subject`, text `text`, on line `line` of `function`'s C opens a
/// card of, where it opens one.
fn rest_of(function: &FunctionId, line: usize, text: &str, subject: &Subject) -> Option<Rest> {
    let ty = |name: &str| TypeAt {
        function: function.clone(),
        name: name.to_string(),
    };
    match subject {
        Subject::Call { call } => Some(Rest::Call(CallAt {
            function: function.clone(),
            line,
            call: *call,
        })),
        Subject::Type { name } => Some(Rest::Type {
            at: ty(name),
            field: None,
        }),
        Subject::Field { structure, offset } => Some(Rest::Type {
            at: ty(structure),
            field: Some((text.trim().to_string(), *offset)),
        }),
        Subject::Local { .. } | Subject::Global { .. } => None,
    }
}

impl CodeView {
    /// Name it's dialog opened over the C, as its menu item opens it (ATL-42's tests).
    pub fn open_global(&mut self, dialog: GlobalDialog) {
        self.global = Some(dialog);
    }
}

impl CodeView {
    pub fn menu_open(&self) -> bool {
        self.menu.is_some()
    }

    pub fn view_menu_open(&self) -> bool {
        self.view_menu.is_some()
    }

    pub fn card_open(&self) -> bool {
        self.card.is_some()
    }

    /// The type card open, as last answered, and the field it marks (ATL-23).
    pub fn type_card_shown(&self) -> Option<TypeCardShown<'_>> {
        match self.card.as_ref()? {
            Card {
                answer: Answer::Type(a),
                at: Rest::Type { field, .. },
                ..
            } => Some((a, field.as_ref())),
            _ => None,
        }
    }

    pub fn customize_open(&self) -> bool {
        self.customize.is_some()
            || self.value.is_some()
            || self.split.is_some()
            || self.global.is_some()
            || self.label.is_some()
    }

    /// A popup or a dialog of the view is open: the plain keys are theirs.
    pub fn popup_open(&self) -> bool {
        self.menu.is_some()
            || self.view_menu.is_some()
            || self.customize_open()
            || self.card.as_ref().is_some_and(|c| c.pinned)
    }

    /// Find opened, its field focused.
    pub fn open_find(&mut self) {
        self.find.get_or_insert_with(String::new);
        self.find_focus = true;
    }

    /// How many tokens of the view Find finds, on the lines drawn.
    pub fn found(&self) -> usize {
        let Some(q) = &self.find else { return 0 };
        self.shown_lines()
            .iter()
            .flat_map(|(_, l)| &l.tokens)
            .filter(|t| finds(q, &t.text))
            .count()
    }

    /// The folds of the C shown, each with whether it is folded now (ATL-24): none in the
    /// listing, and none while View > Show compiler-inserted code is on.
    pub fn folds(&self) -> Vec<(Fold, bool)> {
        if self.view != View::C || self.compiler {
            return Vec::new();
        }
        let Some(c) = self.shown() else {
            return Vec::new();
        };
        c.folds
            .iter()
            .map(|f| {
                let open = self.opened.contains(&(c.function.clone(), f.at));
                (f.clone(), !open)
            })
            .collect()
    }

    /// The fold standing at line `at` of the C shown folded or opened, as a click on its line
    /// does.
    pub fn toggle_fold(&mut self, at: usize) {
        let Some(f) = self.shown().map(|c| c.function.clone()) else {
            return;
        };
        let key = (f, at);
        match self.opened.iter().position(|k| *k == key) {
            Some(i) => {
                self.opened.remove(i);
            }
            None => self.opened.push(key),
        }
    }

    /// The rows the view draws: a fold's line where it stands, the lines a folded fold hides left
    /// out, a guarded body less indented.
    fn rows(&self) -> Vec<Row> {
        let folds = self.folds();
        let mut out = Vec::new();
        for (i, line) in self.lines().into_iter().enumerate() {
            for (f, folded) in folds.iter().filter(|(f, _)| f.at == i) {
                out.push(Row::Fold(f.clone(), *folded));
            }
            let folded: Vec<&Fold> = folds.iter().filter(|(_, x)| *x).map(|(f, _)| f).collect();
            if folded.iter().any(|f| f.hides(i)) {
                continue;
            }
            match folded.iter().find(|f| f.dedent.contains(&i)) {
                Some(f) => out.push(Row::Line(i, dedented(&line, f.by))),
                None => out.push(Row::Line(i, line)),
            }
        }
        out
    }

    /// The lines of the view as drawn, each with its index in the C (ATL-24).
    pub fn shown_lines(&self) -> Vec<(usize, CodeLine)> {
        self.rows()
            .into_iter()
            .filter_map(|r| match r {
                Row::Line(i, l) => Some((i, l)),
                Row::Fold(..) => None,
            })
            .collect()
    }

    /// The view's text as drawn, a fold's line among it.
    pub fn shown_text(&self) -> Vec<String> {
        self.rows()
            .iter()
            .map(|r| match r {
                Row::Fold(f, _) => line_text(&f.line),
                Row::Line(_, l) => line_text(l),
            })
            .collect()
    }

    /// The C as last read, where it was.
    fn shown(&self) -> Option<&FunctionC> {
        match &self.c {
            Some((_, _, Ok(c))) => Some(c),
            _ => None,
        }
    }

    /// The lines of the tab shown, as last read.
    pub fn lines(&self) -> Vec<CodeLine> {
        match self.view {
            View::C => self.shown().map(|c| c.lines.clone()).unwrap_or_default(),
            View::Listing => match &self.listing {
                Some((_, _, Ok(l))) => l.lines.iter().map(|l| l.line.clone()).collect(),
                _ => Vec::new(),
            },
        }
    }

    /// `text` put on the clipboard, and kept as the text copied last.
    pub fn put(&mut self, ctx: &egui::Context, text: String) {
        ctx.copy_text(text.clone());
        self.copied = Some(text);
    }

    /// The whole view selected (⌘A).
    pub fn select_all(&mut self) {
        let rows = self.shown_lines();
        let (Some((first, _)), Some((last, line))) = (rows.first(), rows.last()) else {
            return;
        };
        let end = line.tokens.len().saturating_sub(1);
        self.range = Some(TextRange {
            from: (*first, 0),
            to: (*last, end),
        });
    }

    /// The text selected, as shown, where there is one.
    pub fn selected_text(&self) -> Option<String> {
        self.range.map(|r| range_text_of(&self.shown_lines(), r))
    }

    /// The selection moved by an arrow: `dx` tokens along the C, or `dy` lines, onto a token that
    /// is text.
    pub fn step(&mut self, sel: &mut Selection, dx: i32, dy: i32) {
        let lines = self.lines();
        let Some(function) = sel.function.clone() else {
            return;
        };
        let text = |i: usize, j: usize| !lines[i].tokens[j].text.trim().is_empty();
        // ATL-24: onto the lines drawn only.
        let all: Vec<(usize, usize)> = self
            .shown_lines()
            .iter()
            .flat_map(|(i, l)| (0..l.tokens.len()).map(move |j| (*i, j)))
            .filter(|&(i, j)| text(i, j))
            .collect();
        let Some(first) = all.first().copied() else {
            return;
        };
        let at = sel
            .token
            .as_ref()
            .filter(|t| t.function == function)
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
            function,
            line: next.0,
            token: next.1,
        });
    }

    /// What the token offers; in code read-only (a library nothing measures), nothing that
    /// edits.
    fn menu_of(&self, atlas: &dyn Atlas, token: &TokenAt) -> Result<TokenMenu, Refusal> {
        let mut menu = match self.view {
            View::C => atlas.token_menu(atlas.revision(), token),
            View::Listing => atlas.listing_menu(atlas.revision(), token),
        }?;
        // ATL-55.4: an argument of the function being named is named in one place, its step: its
        // menu accepts the step's proposal or goes to the step, and never writes on its own.
        if let Some((step, s)) = self.argument_step(atlas, token) {
            menu.items
                .retain(|i| matches!(i.action, Action::Uses | Action::Copy));
            let mut items = Vec::new();
            if let Some(p) = &s.take {
                items.push(MenuItem {
                    action: Action::Take,
                    label: format!("Accept {}", p.value),
                    detail: format!("proposed · {}", crate::words::plain(&p.from.join("; "))),
                    edit: Some(p.edit.clone()),
                });
            }
            items.push(MenuItem {
                action: Action::Name,
                label: GO_TO_STEP.into(),
                detail: "its name and type are set in one place: its step".into(),
                edit: None,
            });
            items.append(&mut menu.items);
            menu.items = items;
            menu.head = format!(
                "{} · {} of {}: a name here goes to the header",
                self.lines()
                    .get(token.line)
                    .and_then(|l| l.tokens.get(token.token))
                    .map_or("", |t| t.text.as_str()),
                crate::words::argument(s.position.unwrap_or(step)),
                self.shown().map_or("", |c| c.name.as_str()),
            );
        }
        if self.shown().is_some_and(|c| c.banner.is_some()) {
            menu.items.retain(|i| {
                matches!(
                    i.action,
                    Action::Card | Action::Follow | Action::Copy | Action::Uses
                )
            });
        }
        Ok(menu)
    }

    /// The step of the function being named an argument token is, and the step: the token a
    /// parameter of the C shown, which is that function's, the `k`-th parameter of its
    /// declaration's line the `k`-th argument step.
    fn argument_step(
        &self,
        atlas: &dyn Atlas,
        token: &TokenAt,
    ) -> Option<(usize, atlas_api::Step)> {
        if self.named.as_ref() != Some(&token.function) || self.view != View::C {
            return None;
        }
        let k = argument_of(&self.lines(), token)?;
        let steps = atlas.steps(atlas.revision(), &token.function).ok()?;
        steps
            .steps
            .iter()
            .enumerate()
            .filter(|(_, s)| s.kind == "param")
            .nth(k)
            .map(|(i, s)| (i, s.clone()))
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
            answer: self.menu_of(atlas, &token),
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
        match self.menu_of(atlas, token) {
            Ok(m) => m.items.iter().map(|i| i.action).collect(),
            Err(_) => Vec::new(),
        }
    }

    /// Rename (ATL-39): the selected token's function where its menu offers Name it, else the
    /// function shown where it is unexported; whether a dialog opened.
    pub fn rename(
        &mut self,
        atlas: &mut dyn Atlas,
        sel: &mut Selection,
        ctx: &egui::Context,
        status: &mut Option<String>,
    ) -> bool {
        if self.offers(atlas, sel).contains(&Action::Name) {
            self.run_action(Action::Name, atlas, sel, ctx, status);
            return self.label.is_some();
        }
        let Some(f) = sel.function.clone() else {
            return false;
        };
        match unexported(&f) {
            Some(address) => {
                self.label = Some(LabelDialog::new(f, address, atlas.revision()));
                true
            }
            None => {
                self.refuse(
                    sel.token.clone(),
                    Some(f),
                    "An exported function is named in its Steps, by the name that hashes to its NID.",
                    false,
                );
                false
            }
        }
    }

    /// A token command run on the selected token, as its menu would run it.
    pub fn run_action(
        &mut self,
        action: Action,
        atlas: &mut dyn Atlas,
        sel: &mut Selection,
        ctx: &egui::Context,
        status: &mut Option<String>,
    ) {
        let Some(token) = sel.token.clone() else {
            return;
        };
        let rev = atlas.revision();
        self.act(action, token, rev, atlas, sel, ctx, status);
    }

    /// The summary card above the C (ATL-30): an entry clicked goes to its line, or follows to
    /// the function it names, the way back kept.
    fn summary_ui(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        summary: Result<atlas_api::Summary, Refusal>,
        sel: &mut Selection,
    ) {
        use super::summary::{summary_card, Clicked};
        let Ok(s) = summary else { return };
        match summary_card(ui, t, &s) {
            Some(Clicked::Line(line)) => {
                self.scroll_to = Some(line);
                sel.token = Some(TokenAt {
                    function: s.function.clone(),
                    line,
                    token: 0,
                });
            }
            Some(Clicked::Function(f)) => {
                self.back.push(Place {
                    function: s.function.clone(),
                    view: self.view,
                    line: None,
                });
                sel.function = Some(f);
                sel.token = None;
                sel.step = None;
                self.range = None;
                self.scroll_to = None;
            }
            None => {}
        }
    }

    /// Back to the place left by the last call followed.
    pub fn go_back(&mut self, sel: &mut Selection) {
        let Some(place) = self.back.pop() else { return };
        sel.function = Some(place.function.clone());
        sel.token = None;
        sel.step = None;
        self.view = place.view;
        self.scroll_to = place.line;
        self.range = None;
        if let Some(line) = place.line {
            sel.token = Some(TokenAt {
                function: place.function,
                line,
                token: 0,
            });
        }
    }

    /// Where a call leads, gone to: another function, the way back kept; or a line of this one.
    /// Whether its answer is still Loading.
    fn follow(
        &mut self,
        at: CallAt,
        atlas: &dyn Atlas,
        sel: &mut Selection,
        _status: &mut Option<String>,
    ) -> bool {
        let answer = atlas.follow(atlas.revision(), self.view, &at);
        let loading = crate::cache::loading(&answer);
        match answer {
            Ok(Followed::Place { function, message }) => {
                self.back.push(Place {
                    function: at.function.clone(),
                    view: self.view,
                    line: Some(at.line),
                });
                sel.function = Some(function);
                sel.token = None;
                sel.step = None;
                self.range = None;
                self.scroll_to = None;
                // Where it leads is the head's breadcrumb now; nothing to say in the status bar.
                let _ = message;
            }
            Ok(Followed::Line { line }) => {
                self.scroll_to = Some(line);
                sel.token = Some(TokenAt {
                    function: at.function,
                    line,
                    token: 0,
                });
            }
            Err(Refusal::Loading) => {}
            Err(r) => {
                let token = sel.token.clone().filter(|t| t.line == at.line);
                self.refuse_with(token, Some(at.function.clone()), &r, false);
            }
        }
        loading
    }

    /// `again` queued to run once its answer is in, in place of one queued for the same action.
    fn enqueue(&mut self, again: Again, rev: Revision, sel: &Selection) {
        if !self.queue {
            return;
        }
        let same = |q: &Queued| match (&q.again, &again) {
            (Again::Act(a, _), Again::Act(b, _)) => a == b,
            (Again::Follow(_), Again::Follow(_)) => true,
            _ => false,
        };
        self.queued.retain(|q| !same(q));
        self.queued.push(Queued {
            again,
            rev,
            function: sel.function.clone(),
            token: sel.token.clone(),
        });
    }

    /// How many actions clicked are waiting for their answer.
    pub fn queued(&self) -> usize {
        self.queued.len()
    }

    /// The actions queued run again: each one whose revision and selection are still the ones
    /// shown, queued again by itself while its answer is Loading; the others dropped.
    fn run_queued(
        &mut self,
        atlas: &mut dyn Atlas,
        sel: &mut Selection,
        ctx: &egui::Context,
        status: &mut Option<String>,
    ) {
        let rev = atlas.revision();
        for q in std::mem::take(&mut self.queued) {
            // The Loading… it said: said again below while it still is, gone once it is dropped.
            if status.as_deref() == Some(&Refusal::Loading.to_string()) {
                *status = None;
            }
            if q.rev != rev || q.function != sel.function || q.token != sel.token {
                continue;
            }
            match q.again {
                Again::Act(action, token) => self.act(action, token, rev, atlas, sel, ctx, status),
                Again::Follow(at) => {
                    if self.follow(at.clone(), atlas, sel, status) {
                        self.enqueue(Again::Follow(at), rev, sel);
                    }
                }
            }
        }
    }

    /// The C and the listing, read again when the revision or the function changed: a view
    /// never shows state from before an edit.
    fn read(&mut self, atlas: &dyn Atlas, function: &FunctionId) {
        let rev = atlas.revision();
        let fresh = matches!(&self.c, Some((r, f, a)) if *r == rev && f == function && !crate::cache::loading(a));
        let moved = !matches!(&self.c, Some((_, f, _)) if f == function);
        // ATL-38: the answer before the edit, while the new one is asked, is kept as it was.
        let (answer, at) = match fresh {
            true => (None, rev),
            false => {
                let (a, at) = crate::cache::answered(rev, || atlas.function_c(rev, function));
                (Some(a), at)
            }
        };
        let kept = matches!(&self.c, Some((r, f, a)) if *r == at && f == function && !crate::cache::loading(a));
        if let Some(answer) = answer.filter(|_| !kept) {
            self.c = Some((at, function.clone(), answer.map(plain_comments)));
            self.hover = None;
            self.card = None;
            self.menu = None;
            self.view_menu = None;
            if moved {
                self.range = None;
                self.uses.clear();
            }
        }
        if self.view == View::Listing {
            let fresh = matches!(&self.listing, Some((r, f, a)) if *r == rev && f == function && !crate::cache::loading(a));
            if !fresh {
                let (answer, at) = crate::cache::answered(rev, || atlas.listing(rev, function));
                self.listing = Some((at, function.clone(), answer));
            }
        }
        if self.shown_view != self.view {
            self.shown_view = self.view;
            self.hover = None;
            self.card = None;
            self.menu = None;
            self.view_menu = None;
            self.range = None;
        }
        // A card or a menu opened while its answer was loading is asked again (ATL-13).
        if let Some(card) = self.card.as_mut().filter(|c| c.answer.loading()) {
            card.answer = Self::answer_of(self.view, &card.at, rev, atlas);
        }
        if let Some(at) = self
            .menu
            .as_ref()
            .filter(|m| crate::cache::loading(&m.answer))
            .map(|m| m.at.clone())
        {
            let answer = self.menu_of(atlas, &at);
            if let Some(menu) = self.menu.as_mut() {
                menu.answer = answer;
            }
        }
    }

    /// The token nearest `pos`: on the line under it, else on the nearest line.
    fn token_near(&self, pos: Pos2) -> Option<TokenPos> {
        let on_line = self
            .rects
            .iter()
            .filter(|(_, r)| r.y_range().contains(pos.y));
        let near = |it: &mut dyn Iterator<Item = &(TokenPos, Rect)>| {
            it.min_by(|a, b| {
                let d = |r: &Rect| r.distance_sq_to_pos(pos);
                d(&a.1).total_cmp(&d(&b.1))
            })
            .map(|(p, _)| *p)
        };
        near(&mut on_line.into_iter()).or_else(|| near(&mut self.rects.iter()))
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
        self.named = sel.function.clone();
        self.draw(ui, t, atlas, sel, status, keys);
        sel.line = self.line_at(sel);
    }

    /// The braces the selected line shows (ATL-47): a brace on it and its match, over the lines of
    /// the C as drawn. None in the listing, or where the line holds no matched brace.
    pub fn brace(&self, sel: &Selection) -> Option<Matched> {
        if self.view != View::C {
            return None;
        }
        let token = sel.token.as_ref()?;
        if token.function != self.shown()?.function {
            return None;
        }
        braces::matched(&self.shown_lines(), token.line, Some(token.token))
    }

    /// The line the selected token is on, in the reading shown, with its address where the line
    /// has one: the shared selection a source form reads (ATL-2.9).
    pub fn line_at(&self, sel: &Selection) -> Option<LineAt> {
        let token = sel.token.as_ref()?;
        let shown = self.shown()?;
        if token.function != shown.function {
            return None;
        }
        let address = match self.view {
            View::C => None,
            View::Listing => match &self.listing {
                Some((_, _, Ok(l))) => l.lines.get(token.line)?.address,
                _ => None,
            },
        };
        Some(LineAt {
            function: token.function.clone(),
            view: self.view,
            line: token.line,
            address,
        })
    }

    fn draw(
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
        let rev = atlas.revision();
        let c = match &self.c {
            Some((_, _, Ok(c))) => c.clone(),
            Some((_, _, Err(r))) => {
                let why = crate::words::refusal(r);
                self.head(ui, t, sel, None);
                ui.label(RichText::new(why).color(t.red));
                return;
            }
            None => return,
        };
        let banner = match self.view {
            View::C => c.banner.clone(),
            View::Listing => match &self.listing {
                Some((_, _, Ok(l))) => l.banner.clone(),
                _ => None,
            },
        };
        self.head(ui, t, sel, Some(&c));
        if let Some(b) = &banner {
            ui.add(
                egui::Label::new(
                    RichText::new(format!("read-only · {}", crate::words::plain(b)))
                        .size(t.small)
                        .color(t.amber),
                )
                .wrap(),
            );
        }
        if self.view == View::Listing {
            if let Some((_, _, Err(r))) = &self.listing {
                ui.label(RichText::new(crate::words::refusal(r)).color(t.red));
                return;
            }
        }
        self.find_bar(ui, t);
        if self.view == View::C {
            self.summary_ui(ui, t, atlas.summary(rev, &function), sel);
        }
        ui.separator();
        let Drawn {
            area,
            clicked,
            secondary,
            hovered,
        } = self.lines_ui(ui, t, sel);
        let at = |line, token| TokenAt {
            function: function.clone(),
            line,
            token,
        };
        let ctx = ui.ctx().clone();
        let now = ui.input(|i| i.time);
        let popup = self.menu.is_some() || self.view_menu.is_some() || self.customize_open();

        // A drag across tokens and lines selects text; a click on a token selects the token.
        let pos = self.drag(ui, area, popup);
        if let Some((i, j)) = clicked {
            sel.token = Some(at(i, j));
            self.range = None;
        }

        // The token menu: opened by a right click, closed by Esc, a press outside it and a scroll.
        let scrolling = ui.input(|i| {
            i.smooth_scroll_delta != egui::Vec2::ZERO
                || i.raw
                    .events
                    .iter()
                    .any(|e| matches!(e, egui::Event::MouseWheel { .. }))
        });
        let away_right = ui.input(|i| i.pointer.secondary_clicked())
            && secondary.is_none()
            && pos.is_some_and(|p| area.contains(p));
        if let Some((i, j, pos)) = secondary {
            let token = at(i, j);
            sel.token = Some(token.clone());
            self.card = None;
            self.hover = None;
            self.view_menu = None;
            self.menu = Some(Menu {
                answer: self.menu_of(atlas, &token),
                at: token,
                pos: pos + egui::vec2(2.0, 4.0),
                rect: None,
            });
        } else if away_right && self.menu.is_none() {
            let line = pos.and_then(|p| {
                self.rects
                    .iter()
                    .find(|(_, r)| r.y_range().contains(p.y))
                    .map(|((i, _), _)| *i)
            });
            self.card = None;
            self.view_menu = pos.map(|pos| ViewMenu {
                pos: pos + egui::vec2(2.0, 4.0),
                line,
                rect: None,
            });
        } else {
            let closes = |rect: Option<Rect>| {
                let escape =
                    self.closing.on_escape && ui.input(|i| i.key_pressed(egui::Key::Escape));
                let outside = self.closing.on_press_outside
                    && ui.input(|i| {
                        i.pointer.any_pressed()
                            && i.pointer
                                .press_origin()
                                .is_some_and(|p| rect.is_some_and(|r| !r.contains(p)))
                    });
                let scroll = self.closing.on_scroll && scrolling;
                escape || outside || scroll
            };
            if self.menu.as_ref().is_some_and(|m| closes(m.rect)) {
                self.menu = None;
            }
            if self.view_menu.as_ref().is_some_and(|m| closes(m.rect)) {
                self.view_menu = None;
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
                &extras(Some(menu.at.line), &c.name),
            );
            menu.rect = Some(r.rect);
            let token = menu.at.clone();
            // ATL-29: a Take makes its item's own edit, one click one edit.
            let take = r
                .item
                .and_then(|k| menu.answer.as_ref().ok()?.items.get(k)?.edit.clone())
                .filter(|_| r.picked == Some(Action::Take));
            if let Some(edit) = take {
                self.menu = None;
                // Applied, the confirmation strip says what it did; refused, it is said here.
                if let Err(r) = atlas.command(Command { against: rev, edit }) {
                    self.refuse_with(Some(token.clone()), Some(token.function.clone()), &r, true);
                }
            } else if let Some(action) = r.picked {
                self.menu = None;
                self.act(action, token, rev, atlas, sel, &ctx, status);
            } else if let Some(k) = r.extra {
                self.menu = None;
                self.copy_extra(k == 0, Some(token.line), &c.name, &ctx, status);
            }
        }
        self.view_menu_ui(&ctx, t, keys, &c.name, status);

        // The card: after the pointer rests on a call or a type, until it leaves it and the card.
        self.card_ui(ui, &ctx, t, hovered, (now, rev), atlas, sel, status);

        self.run_queued(atlas, sel, &ctx, status);
        self.refusal_ui(&ctx, sel, area);
    }

    /// `why` refused on `token` (or on the function shown), drawn under it.
    pub fn refuse(
        &mut self,
        token: Option<TokenAt>,
        function: Option<FunctionId>,
        why: &str,
        edit: bool,
    ) {
        self.refusal = Some(TokenRefusal {
            token,
            function,
            why: why.to_string(),
            precise: why.to_string(),
            edit,
        });
        self.refused_at = None;
    }

    fn refuse_with(
        &mut self,
        token: Option<TokenAt>,
        function: Option<FunctionId>,
        r: &Refusal,
        edit: bool,
    ) {
        self.refusal = Some(TokenRefusal {
            token,
            function,
            why: crate::words::refusal(r),
            precise: crate::words::refusal_precise(r),
            edit,
        });
        self.refused_at = None;
    }

    /// The refusal under its token, or under the code's head for the function shown; gone after
    /// a press anywhere, Esc, or another token or function.
    fn refusal_ui(&mut self, ctx: &egui::Context, sel: &Selection, area: Rect) {
        let Some(r) = self.refusal.clone() else {
            return;
        };
        let now = ctx.input(|i| i.time);
        let since = *self.refused_at.get_or_insert(now);
        let moved = r.function.is_some() && r.function != sel.function
            || r.token.is_some() && r.token != sel.token;
        let pressed = now > since && ctx.input(|i| i.pointer.any_pressed());
        if moved || pressed || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.refusal = None;
            self.refused_at = None;
            return;
        }
        let under = r
            .token
            .as_ref()
            .and_then(|t| {
                self.rects
                    .iter()
                    .find(|(p, _)| *p == (t.line, t.token))
                    .map(|(_, rect)| rect.left_bottom() + egui::vec2(0.0, 4.0))
            })
            .unwrap_or(area.left_top() + egui::vec2(48.0, 4.0));
        egui::Area::new(Id::new("token-refusal"))
            .order(egui::Order::Foreground)
            .fixed_pos(under)
            .show(ctx, |ui| {
                ui.set_max_width(420.0);
                let mut block = crate::blocks::Refused::new(&r.why).precise(&r.precise);
                if r.edit {
                    block = block.note(crate::words::NOTHING_CHANGED);
                }
                block.show(ui);
            });
    }

    /// Every line of the view drawn, each token as it looks, scrolled to the line asked for;
    /// where they were drawn and what the pointer did on them.
    fn lines_ui(&mut self, ui: &mut Ui, t: &Theme, sel: &Selection) -> Drawn {
        let rows = self.rows();
        let mut toggled = None;
        let mut clicked = None;
        let mut secondary = None;
        let mut hovered = None;
        let function = self.shown().map(|c| c.function.clone());
        let menu_at = self.menu.as_ref().map(|m| m.at.clone());
        let query = self.find.clone().filter(|q| !q.trim().is_empty());
        let mut selected_rect = None;
        let range = self.range;
        let uses = self.uses.clone();
        let scroll_to = self.scroll_to.take();
        let mut rects = Vec::new();
        let brace = self.brace(sel);
        let mut guide = BraceGuide::default();
        // The code in its box (board `Main`): set into the material, bordered, rounded.
        let scrolled = egui::Frame::new()
            .fill(t.bg)
            .stroke(egui::Stroke::new(1.0, t.line))
            .corner_radius(t.radius)
            .inner_margin(egui::Margin::symmetric(0, 8))
            .show(ui, |ui| {
                // As tall as the code, up to the column (board `Main`).
                egui::ScrollArea::both()
                    .auto_shrink([false, true])
                    .scroll_source(egui::containers::scroll_area::ScrollSource {
                        drag: egui::containers::scroll_area::DragScroll::Never,
                        ..Default::default()
                    })
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for row in &rows {
                            let (i, line) = match row {
                                Row::Fold(f, folded) => {
                                    if fold_row(ui, t, f, *folded).clicked() {
                                        toggled = Some(f.at);
                                    }
                                    continue;
                                }
                                Row::Line(i, line) => (*i, line),
                            };
                            let highlight = sel.token.as_ref().is_some_and(|s| s.line == i)
                                || uses.contains(&i)
                                || brace.is_some_and(|m| m.there.line == i);
                            let look = |j: usize| {
                                let here = |a: &Option<TokenAt>| {
                                    a.as_ref().is_some_and(|a| a.line == i && a.token == j)
                                };
                                if here(&menu_at) {
                                    TokenLook::Menu
                                } else if range.is_some_and(|r| r.holds((i, j))) {
                                    TokenLook::Range
                                } else if here(&sel.token) {
                                    TokenLook::Selected
                                } else if brace.is_some_and(|m| {
                                    [m.here, m.there]
                                        .iter()
                                        .any(|b| b.line == i && b.token == j)
                                }) {
                                    TokenLook::Brace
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
                            if let Some(m) = brace {
                                guide.saw(&m, i, line, &ev.rects);
                            }
                            for (j, r) in ev.rects.iter().enumerate() {
                                rects.push(((i, j), *r));
                            }
                            if scroll_to == Some(i) {
                                if let Some(r) = ev.rects.first() {
                                    ui.scroll_to_rect(*r, Some(egui::Align::Center));
                                }
                            }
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
                                let tok = &line.tokens[j];
                                let rest = tok
                                    .subject
                                    .as_ref()
                                    .zip(function.as_ref())
                                    .and_then(|(s, f)| rest_of(f, i, &tok.text, s));
                                if let Some(rest) = rest {
                                    hovered = Some((rest, rect));
                                }
                            }
                        }
                        guide.paint(ui, t)
                    })
            })
            .inner;
        if let (Some(m), Some(up)) = (brace, scrolled.inner) {
            if self.brace_hint(ui, t, scrolled.inner_rect, m.there.line, up) {
                self.scroll_to = Some(m.there.line);
            }
        }
        self.rects = rects;
        self.selected_rect = selected_rect;
        if let Some(at) = toggled {
            self.toggle_fold(at);
        }
        Drawn {
            area: scrolled.inner_rect,
            clicked,
            secondary,
            hovered,
        }
    }

    /// Where a brace's match scrolled away is (ATL-47): its line number at the top of the C's
    /// gutter (`up`) or at its bottom, over the lines; whether it was clicked.
    fn brace_hint(&self, ui: &mut Ui, t: &Theme, area: Rect, line: usize, up: bool) -> bool {
        let text = format!("{} line {}", if up { '▴' } else { '▾' }, line + 1);
        let size = egui::vec2(96.0, t.code_line + 4.0);
        let at = if up {
            area.left_top() + egui::vec2(2.0, 2.0)
        } else {
            area.left_bottom() + egui::vec2(2.0, -size.y - 2.0)
        };
        let words = self
            .shown_lines()
            .into_iter()
            .find(|(i, _)| *i == line)
            .map(|(_, l)| line_text(&l).trim().to_string())
            .unwrap_or_default();
        let mut child =
            ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(at, size)));
        child
            .add(
                egui::Button::new(RichText::new(text).font(t.mono(t.small)).color(t.amber))
                    .fill(t.raised),
            )
            .on_hover_text(words)
            .clicked()
    }

    /// A drag across tokens and lines selects text, unless a `popup` is open; where the pointer is.
    fn drag(&mut self, ui: &Ui, area: Rect, popup: bool) -> Option<Pos2> {
        let (pressed, down, dragging, pos, origin) = ui.input(|i| {
            (
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                i.pointer.is_decidedly_dragging(),
                i.pointer.interact_pos(),
                i.pointer.press_origin(),
            )
        });
        if !popup {
            if pressed && origin.is_some_and(|o| area.contains(o)) {
                self.anchor = origin.and_then(|o| self.token_near(o));
            }
            if down && dragging {
                if let (Some(a), Some(p)) = (self.anchor, pos) {
                    if let Some(b) = self.token_near(p) {
                        self.range = Some(TextRange::of(a, b));
                    }
                }
            }
            if !down {
                self.anchor = None;
            }
        }
        pos
    }

    /// The menu of the view, opened by a right click outside a token: copy, the line's and the
    /// function's (`name`) text, select all.
    fn view_menu_ui(
        &mut self,
        ctx: &egui::Context,
        t: &Theme,
        keys: &KeyMap,
        name: &str,
        status: &mut Option<String>,
    ) {
        let Some(vm) = &mut self.view_menu else {
            return;
        };
        let mut items = Vec::new();
        if self.range.is_some() {
            items.push((
                "Copy".to_string(),
                "the text selected".to_string(),
                keys.words(ctx, "edit.copy"),
            ));
        }
        items.extend(extras(vm.line, name));
        items.push((
            "Select all".to_string(),
            "the whole view".to_string(),
            keys.words(ctx, "edit.select-all"),
        ));
        let head = match self.view {
            View::C => "the C",
            View::Listing => "the assembly",
        };
        let empty = Ok(TokenMenu {
            kind: MenuKind::None,
            head: head.into(),
            items: vec![],
        });
        let r = token_menu(
            ctx,
            t,
            Id::new("view-menu"),
            vm.pos,
            &empty,
            |_| None,
            &items,
        );
        vm.rect = Some(r.rect);
        let line = vm.line;
        if let Some(k) = r.extra {
            self.view_menu = None;
            match items[k].0.as_str() {
                "Copy" => {
                    if let Some(text) = self.selected_text() {
                        self.put(ctx, text.clone());
                        *status = Some(format!("copied {} characters", text.chars().count()));
                    }
                }
                "Select all" => self.select_all(),
                label => self.copy_extra(label == COPY_LINE, line, name, ctx, status),
            }
        }
    }

    /// The card of what the pointer rests on (`hovered`), opened after it rests there, `(now,
    /// rev)`: a call's, followed when clicked; a type's, whose links open the type they name.
    #[allow(clippy::too_many_arguments)]
    fn card_ui(
        &mut self,
        ui: &Ui,
        ctx: &egui::Context,
        t: &Theme,
        hovered: Option<(Rest, Rect)>,
        (now, rev): (f64, Revision),
        atlas: &mut dyn Atlas,
        sel: &mut Selection,
        status: &mut Option<String>,
    ) {
        if self.menu.is_none() && self.view_menu.is_none() && !self.customize_open() {
            match hovered {
                Some((rest, rect)) => {
                    let same = self.hover.as_ref().is_some_and(|h| h.at == rest);
                    if !same {
                        if self.card.as_ref().is_some_and(|c| c.at != rest) {
                            self.card = None;
                        }
                        self.hover = Some(Hover {
                            at: rest,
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
        let mut follow_card = None;
        let mut linked = None;
        let mut edited = false;
        if let Some(card) = &mut self.card {
            if card.pivot == Align2::LEFT_BOTTOM {
                // Over the call: its bottom 6 points above the call's top, by its last height.
                let height = card.rect.map_or(CARD_ROOM, |r| r.height());
                card.shown = card.pos - egui::vec2(0.0, height);
            }
            match (&card.answer, &card.at) {
                (Answer::Call(answer), Rest::Call(at)) => {
                    let r = call_card(ctx, t, Id::new("call-card"), card.shown, answer);
                    card.rect = Some(r.rect);
                    if r.clicked() && answer.as_ref().is_ok_and(|c| c.followable) {
                        follow_card = Some(at.clone());
                    }
                }
                (Answer::Type(answer), Rest::Type { at, field }) => {
                    let r = type_card(
                        ctx,
                        t,
                        Id::new("type-card"),
                        card.shown,
                        answer,
                        field.as_ref(),
                    );
                    card.rect = Some(r.rect);
                    // ATL-42: Edit structure, the Structures view at it.
                    if let (Some(kind), Ok(c)) = (r.edit, answer) {
                        match kind {
                            crate::StructureKind::Image => sel.edit_image_structure(&c.name),
                            crate::StructureKind::Api => sel.edit_api_structure(&c.name),
                        }
                        edited = true;
                    }
                    if let Some(name) = r.link {
                        linked = Some(TypeAt {
                            function: at.function.clone(),
                            name,
                        });
                    }
                }
                _ => {}
            }
        }
        if edited {
            self.card = None;
            self.hover = None;
        }
        // A link of a type card: that type's card in its place, kept until the pointer leaves.
        if let Some(at) = linked {
            if let Some(card) = &mut self.card {
                card.at = Rest::Type { at, field: None };
                card.answer = Self::answer_of(self.view, &card.at, rev, atlas);
                card.pinned = true;
                self.hover = None;
            }
        }
        if let Some(at) = follow_card {
            self.card = None;
            self.hover = None;
            if self.follow(at.clone(), atlas, sel, status) {
                self.enqueue(Again::Follow(at), rev, sel);
            }
        }
    }

    /// Whether a panel the token menu opened edits now (ATL-55.5): the shell draws it in place of
    /// the evidence column.
    pub fn editing(&self) -> bool {
        self.customize_open()
    }

    /// The panels the token menu opens (Rename or retype, Name this value only, Split, Name it,
    /// Name this function), drawn in `ui`, the evidence column's place (ATL-55.5): none is a modal
    /// window. The line selected in the code is what their source forms take.
    pub fn panel(&mut self, ui: &mut Ui, t: &Theme, atlas: &mut dyn Atlas, sel: &mut Selection) {
        let line = self.line_at(sel);
        let line = line.as_ref();
        if let Some(customize) = &mut self.customize {
            match customize.ui(ui, t, atlas, line) {
                Outcome::Open => {}
                Outcome::Close => self.customize = None,
                Outcome::Applied(_) => self.customize = None,
            }
        }
        if let Some(value) = &mut self.value {
            match value.ui(ui, t, atlas, line) {
                Outcome::Open => {}
                Outcome::Close => self.value = None,
                Outcome::Applied(_) => self.value = None,
            }
        }
        // ATL-49: the split window, of the function shown only.
        if self
            .split
            .as_ref()
            .is_some_and(|s| sel.function.as_ref() != Some(&s.local.function))
        {
            self.split = None;
        }
        let rev = atlas.revision();
        if let Some(split) = &mut self.split {
            match split.ui(ui, t, atlas, rev, line) {
                Done::None => {}
                Done::Closed => self.split = None,
                Done::Applied(_) => self.split = None,
            }
        }
        let mut edit_structure = None;
        if let Some(global) = &mut self.global {
            match global.ui(ui, t, atlas, line) {
                Outcome::Open => {}
                Outcome::Close => {
                    edit_structure = global.edit_structure.take();
                    self.global = None;
                }
                Outcome::Applied(_) => self.global = None,
            }
        }
        // ATL-42: the dialog's Edit the structure: the Structures view at it.
        if let Some(name) = edit_structure {
            sel.edit_image_structure(&name);
        }
        if let Some(label) = &mut self.label {
            match label.ui(ui, t, atlas, line) {
                Outcome::Open => {}
                Outcome::Close => self.label = None,
                Outcome::Applied(_) => self.label = None,
            }
        }
    }

    /// The head: the way back, what the function rests on.
    fn head(&mut self, ui: &mut Ui, t: &Theme, sel: &mut Selection, c: Option<&FunctionC>) {
        // ATL-55.5: the C and the assembly are chosen in the material column's head.
        ui.horizontal_wrapped(|ui| {
            let back = !self.back.is_empty();
            let label = match self.back.last() {
                Some(p) => format!("← back to {}", p.function.function),
                None => "← back".to_string(),
            };
            if ui.add_enabled(back, egui::Button::new(label)).clicked() {
                self.go_back(sel);
            }
            let title = match self.view {
                View::C => "the decompiler's C",
                View::Listing => "Assembly",
            };
            ui.label(RichText::new(title).color(t.bright));
            if let (Some(c), Some(f)) = (c, &sel.function) {
                ui.label(RichText::new(format!("{} · {}", f.library, c.name)).color(t.muted));
                if let Some(said) = &c.said {
                    ui.label(RichText::new(&said.mark).color(t.said(&said.kind)))
                        .on_hover_text(crate::words::plain(&said.words));
                }
            }
            if !self.back.is_empty() {
                let crumbs: Vec<&str> = self
                    .back
                    .iter()
                    .map(|p| p.function.function.as_str())
                    .collect();
                ui.label(
                    RichText::new(format!("{} ›", crumbs.join(" › ")))
                        .size(t.small)
                        .color(t.dim),
                );
            }
            ui.label(
                RichText::new("hover a call or a type · right click a token · drag to select")
                    .size(t.small)
                    .color(t.dim),
            );
        });
    }

    fn find_bar(&mut self, ui: &mut Ui, t: &Theme) {
        let found = self.found();
        let Some(q) = &mut self.find else { return };
        let mut close = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Find").color(t.muted));
            let r = ui.add(
                egui::TextEdit::singleline(q)
                    .desired_width(220.0)
                    .id_salt("find-query"),
            );
            r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "find"));
            if self.find_focus {
                r.request_focus();
                self.find_focus = false;
            }
            if (r.has_focus() || r.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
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

    /// Copy line (`line`, or the selected one) or Copy function: the text as shown.
    fn copy_extra(
        &mut self,
        is_line: bool,
        line: Option<usize>,
        name: &str,
        ctx: &egui::Context,
        status: &mut Option<String>,
    ) {
        let lines = self.shown_lines();
        let shown = self.shown_text();
        let text = if is_line {
            match line.and_then(|l| lines.iter().find(|(i, _)| *i == l)) {
                Some((_, l)) => line_text(l),
                None => return,
            }
        } else {
            shown.join("\n")
        };
        self.put(ctx, text.clone());
        *status = Some(if is_line {
            format!("copied line {}", line.unwrap_or(0) + 1)
        } else {
            format!("copied {name}, {} lines", shown.len())
        });
    }

    /// The answer of the card of `at`, in the reading `view`.
    fn answer_of(view: View, at: &Rest, rev: Revision, atlas: &dyn Atlas) -> Answer {
        match at {
            Rest::Call(call) => Answer::Call(match view {
                View::C => atlas.call_card(rev, call),
                View::Listing => atlas.listing_card(rev, call),
            }),
            Rest::Type { at, .. } => Answer::Type(atlas.type_card(rev, at)),
        }
    }

    /// The card under the token, or over it where the page has no room below.
    fn open_card(
        &mut self,
        at: Rest,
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
        let answer = Self::answer_of(self.view, &at, rev, atlas);
        self.card = Some(Card {
            answer,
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
        rev: Revision,
        atlas: &mut dyn Atlas,
        sel: &mut Selection,
        ctx: &egui::Context,
        status: &mut Option<String>,
    ) {
        let lines = self.lines();
        let Some(tok) = lines
            .get(token.line)
            .and_then(|l| l.tokens.get(token.token))
            .cloned()
        else {
            return;
        };
        let local_of = |storage: &atlas_api::Storage| LocalId {
            function: token.function.clone(),
            storage: storage.clone(),
        };
        // Whether the answer the action needs is still Loading: it is queued, not dropped, and
        // says so in the status bar meanwhile; anything else refused is said under the token.
        let mut loading = false;
        let mut said: Option<Refusal> = None;
        let mut refused = |r: Refusal, status: &mut Option<String>| {
            loading = matches!(r, Refusal::Loading);
            if loading {
                *status = Some(r.to_string());
            } else {
                said = Some(r);
            }
        };
        match (action, &tok.subject) {
            (Action::Customize, Some(Subject::Local { storage })) => {
                // ATL-38: the form is made against the revision its answer is of.
                match crate::cache::answered(rev, || atlas.customize_form(rev, &local_of(storage)))
                {
                    (Ok(form), at) => self.customize = Some(Customize::new(form, at)),
                    (Err(r), _) => refused(r, status),
                }
            }
            (Action::Uses, Some(Subject::Local { storage })) => {
                match atlas.customize_form(rev, &local_of(storage)) {
                    Ok(form) => {
                        *status = Some(format!("{}: {} line(s)", form.name, form.uses.len()));
                        self.uses = form.uses;
                    }
                    Err(r) => refused(r, status),
                }
            }
            (Action::Value, Some(Subject::Local { storage })) => {
                let value = tok.value.and_then(|k| {
                    let c = self.shown()?;
                    Some((k, c.values.get(k)?.clone(), c.values.clone()))
                });
                let Some((k, v, all)) = value else {
                    let why = format!(
                        "{} prints one variable here, not one of several merged.",
                        tok.text
                    );
                    self.refuse(
                        Some(token.clone()),
                        Some(token.function.clone()),
                        &why,
                        false,
                    );
                    return;
                };
                match crate::cache::answered(rev, || atlas.customize_form(rev, &local_of(storage)))
                {
                    (Ok(form), at) => {
                        self.value = ValueDialog::new(token.function.clone(), k, v, &all, form, at)
                    }
                    (Err(r), _) => refused(r, status),
                }
            }
            // ATL-45: the local's split window (ATL-49), and the row of the value selected; it
            // opens once its answer is in, so a click while it loads is queued (ATL-21).
            (Action::Split | Action::SplitHere, Some(Subject::Local { storage })) => {
                let local = local_of(storage);
                match crate::cache::answered(rev, || atlas.split_panel(rev, &local)) {
                    (Ok(p), _) => {
                        sel.token = Some(token.clone());
                        let mut view = SplitView::new(local);
                        if action == Action::SplitHere {
                            view.here = Some((token.line, token.token));
                            match p.refused_here {
                                Some(why) => {
                                    said = Some(Refusal::Refused { field: None, why });
                                }
                                None => {
                                    *status = Some(format!(
                                    "Split here: name the definition {} prints in the split window",
                                    tok.text
                                ))
                                }
                            }
                        }
                        self.split = Some(view);
                    }
                    (Err(r), _) => refused(r, status),
                }
            }
            (Action::Global, Some(Subject::Global { .. })) => {
                match crate::cache::answered(rev, || atlas.global_proposal(rev, &token)) {
                    (Ok(p), at) => {
                        self.global = Some(GlobalDialog::new(token.function.clone(), p, at))
                    }
                    (Err(r), _) => refused(r, status),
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
                    Rest::Call(at),
                    Rect::from_min_size(pos, egui::Vec2::ZERO),
                    rev,
                    atlas,
                    true,
                    screen,
                );
            }
            (Action::Follow, subject) => {
                let call = match subject {
                    Some(Subject::Call { call }) => *call,
                    _ => 0,
                };
                let at = CallAt {
                    function: token.function.clone(),
                    line: token.line,
                    call,
                };
                loading = self.follow(at, atlas, sel, status);
            }
            // ATL-39: a call's or a passing's callee, else the function shown, its own name.
            // ATL-55.4: an argument of the function being named goes to its step.
            (Action::Name, _) if self.argument_step(atlas, &token).is_some() => {
                if let Some((i, _)) = self.argument_step(atlas, &token) {
                    sel.step = Some(i);
                    sel.show_steps = true;
                }
            }
            (Action::Name, subject) => {
                let address = match subject {
                    Some(Subject::Call { call }) => lines
                        .get(token.line)
                        .and_then(|l| l.calls.get(*call))
                        .and_then(|c| c.target.as_ref())
                        .and_then(unexported),
                    _ => unexported(&token.function),
                };
                match address {
                    Some(address) => {
                        self.label = Some(LabelDialog::new(token.function.clone(), address, rev))
                    }
                    None => {
                        let why = format!(
                            "{} is exported: it is named in its Steps, by the name that hashes to its NID.",
                            tok.text
                        );
                        said = Some(Refusal::Refused { field: None, why });
                    }
                }
            }
            (Action::Copy, _) => {
                self.put(ctx, tok.text.clone());
                *status = Some(format!("copied {:?}", tok.text));
            }
            (_, _) => {
                said = Some(Refusal::Refused {
                    field: None,
                    why: "this token offers nothing of the kind here".into(),
                });
            }
        }
        if let Some(r) = said {
            self.refuse_with(Some(token.clone()), Some(token.function.clone()), &r, false);
        }
        if loading {
            self.enqueue(Again::Act(action, token), rev, sel);
        }
    }
}

/// Where the braces of a match were drawn this frame (ATL-47): the left of the first word of the
/// `{`'s line, and both braces' lines.
#[derive(Default)]
struct BraceGuide {
    indent: Option<f32>,
    open: Option<Rect>,
    close: Option<Rect>,
    there: Option<Rect>,
}

impl BraceGuide {
    /// Line `i`, drawn as `rects`, noted where it holds a brace of `m`.
    fn saw(&mut self, m: &Matched, i: usize, line: &CodeLine, rects: &[Rect]) {
        let at = |j: usize| rects.get(j).copied();
        if i == m.pair.open.line {
            self.open = at(m.pair.open.token);
            self.indent = line
                .tokens
                .iter()
                .position(|t| !t.text.trim().is_empty())
                .and_then(at)
                .map(|r| r.left());
        }
        if i == m.pair.close.line {
            self.close = at(m.pair.close.token);
        }
        if i == m.there.line {
            self.there = at(m.there.token);
        }
    }

    /// A faint line down the block, from the `{`'s line to the `}`'s, at the indent of the
    /// smaller; and where the match is out of view, whether above it.
    fn paint(&self, ui: &Ui, t: &Theme) -> Option<bool> {
        if let (Some(o), Some(c)) = (self.open, self.close) {
            let x = self.indent.unwrap_or(o.left()).min(c.left()) + 1.0;
            if c.top() > o.bottom() {
                ui.painter().line_segment(
                    [egui::pos2(x, o.bottom()), egui::pos2(x, c.top())],
                    egui::Stroke::new(1.0, t.faint),
                );
            }
        }
        let clip = ui.clip_rect();
        let there = self.there?;
        if there.bottom() <= clip.top() {
            Some(true)
        } else if there.top() >= clip.bottom() {
            Some(false)
        } else {
            None
        }
    }
}

/// A fold's line (ATL-24): the comment that stands for what it hides, in the gutter's place a
/// marker, folded `▸` or open `▾`; a click folds or opens it.
fn fold_row(ui: &mut Ui, t: &Theme, f: &Fold, folded: bool) -> egui::Response {
    let indent: String = f
        .line
        .tokens
        .first()
        .filter(|x| x.text.trim().is_empty())
        .map(|x| x.text.clone())
        .unwrap_or_default();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.set_min_height(t.code_line);
        ui.allocate_exact_size(egui::vec2(44.0, t.code_line), egui::Sense::hover());
        ui.label(RichText::new(indent).font(t.mono(t.text)));
        let label = fold_label(f, folded);
        let r = ui.add(
            egui::Button::new(
                RichText::new(&label)
                    .font(t.mono(t.text))
                    .color(t.token(atlas_api::TokenKind::Comment)),
            )
            .frame(false),
        );
        let what = if folded {
            format!("compiler-inserted code, {}: click to show it", f.what)
        } else {
            format!("compiler-inserted code, {}: click to fold it", f.what)
        };
        r.on_hover_text(what)
    })
    .inner
}

/// The label of the item that goes to an argument's step (ATL-55.4).
pub const GO_TO_STEP: &str = "Go to its step";

/// Which parameter of its function's declaration the token is, by its place among the parameters
/// of the first line that declares any (a parameter told apart by its local where it has one,
/// else by its name); `None` for a token that is no parameter.
pub fn argument_of(lines: &[atlas_api::CodeLine], token: &TokenAt) -> Option<usize> {
    let key = |t: &atlas_api::Token| match &t.subject {
        Some(Subject::Local { storage }) => format!("{storage:?}"),
        _ => t.text.clone(),
    };
    let t = lines.get(token.line)?.tokens.get(token.token)?;
    if t.kind != atlas_api::TokenKind::Parameter {
        return None;
    }
    let declared = lines.iter().find(|l| {
        l.tokens
            .iter()
            .any(|x| x.kind == atlas_api::TokenKind::Parameter)
    })?;
    let mut seen: Vec<String> = Vec::new();
    for x in &declared.tokens {
        if x.kind == atlas_api::TokenKind::Parameter && !seen.contains(&key(x)) {
            seen.push(key(x));
        }
    }
    seen.iter().position(|k| *k == key(t))
}
