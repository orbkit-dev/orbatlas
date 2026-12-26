//! The code view (ATL-55.7, boards `Main`, `CodePanel`, `Menus`): the decompiler's C of the function
//! worked on, or of one a call was followed to, and its assembly; drawn by the
//! [`CodeView`](crate::blocks::CodeView) block, which returns what the pointer did. This view turns
//! that into [`CodeAction`]s and applies them: a token selected, its menu opened (the
//! [`TokenMenu`](crate::blocks::TokenMenu) block, in fixed groups), a call's or a type's card (the
//! [`HoverCard`](crate::blocks::HoverCard) block), a call followed with the step staying on the
//! function worked on, a line cited for the step, found in the assembly. It marks the current
//! step's places, the lines the last edit changed and the lines a pending edit will change (the
//! code is the edit's preview); a fold says how many lines it folds; Find counts and moves between
//! its matches. The panels the menu opens (Rename or retype, Name only this value, Split, Name it,
//! Name this function) are drawn in the floating panel.

use egui::{Align2, Id, Pos2, Rect, RichText, Ui};

use atlas_api::{
    Action, Atlas, CallAt, CallCard, CodeLine, Command, Destination, FindAsk, Fold, Followed,
    FunctionC, FunctionId, Listing, LocalId, MenuGroup as Group, MenuKind, Refusal, Revision,
    StepState, Subject, TokenAt, TokenKind, TokenMenu, TypeAt, TypeCard, TypeShape, View,
};

use super::annotate::{unexported, LabelDialog, ValueDialog};
use super::code_diff::{changes, CodeChange};
use super::customize::{Customize, Outcome};
use super::global::GlobalDialog;
use super::split::{Done, SplitView};
use crate::atoms::{Button, ButtonKind};
use crate::blocks::code_view::{self as cv, CodeToken, Ink, Look, Mark, Row as CodeRow, RowKind};
use crate::blocks::hover_card::{CardRow, CardState, HoverAction, HoverCard, Ink as CardInk};
use crate::blocks::token_menu::{MenuAside, MenuGroup, MenuItem as Item, TokenMenu as MenuBlock};
use crate::blocks::{FindAction, FindBar};
use crate::components::braces::{self, Matched};
use crate::keys::KeyMap;
use crate::shell::action_command;
use crate::theme::{self, SourceKind, Tokens, Tone};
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

/// Find finds a token whose text holds the query, whatever the case: the one test of a match,
/// which the library's search asks too (ATL-59.12).
fn finds(query: &str, text: &str) -> bool {
    atlas_api::finds(query, text)
}

/// The room a card needs under its call; with less, it opens over the call.
const CARD_ROOM: f32 = 300.0;

/// The listing's tab, as the redesign says it (section 3).
pub const ASSEMBLY: &str = "Assembly";
/// The assembly beside the C (board `Assembly`, ATL-55.8): its strip, its note and its menu.
pub const ARRIVE: &str = "Arguments arrive in";
/// The assembly's columns beside the C (board `Assembly`, ATL-59.16), and what the notes are.
pub const ASM_INSTRUCTION: &str = "instruction";
pub const ASM_WHAT: &str = "what it does, in the tool's reading";
pub const ASM_MEASURED: &str = "the right-hand column is what the tool read from the code. An \
                                instruction without a note is one it has nothing to say about.";
pub const ASM_NOTE: &str =
    "Click a line on either side and the other side follows. Right click an \
                            instruction to cite it for the current step, the same as a line of C.";
pub const CITE_INSTRUCTION: &str = "Cite it for the current step";
pub const IN_C: &str = "Show it in the C";

/// The front end's own items of the token menu (board `Menus`).
pub const COPY_LINE: &str = "Copy the line";
pub const COPY_FUNCTION: &str = "Copy the function";
pub const SELECT_ALL: &str = "Select everything";
pub const COPY_SELECTION: &str = "Copy";
pub const CITE_LINE: &str = "Cite this line for the current step";
pub const CITE_CALL: &str = "Cite this call for the current step";
pub const CITE_SELECTION: &str = "Cite for the current step";
pub const IN_ASSEMBLY: &str = "Show it in the assembly";
pub const IN_ASSEMBLY_BAR: &str = "Show in the assembly";
pub const EVERY_CALL: &str = "Show every call to it";
pub const IN_CONSTANTS: &str = "Open this argument in Constants";
/// A number's proposed name, its family's (board `Menus`): "Read it as CLOCK_MONOTONIC".
pub const READ_AS: &str = "Read it as";
/// A number given a name of one's own (board `Menus`).
pub const NAME_VALUE: &str = "Give this value a name of your own…";
/// A global's Module state (board `Menus`).
pub const IN_MODULE_STATE: &str = "Open it in Module state";
/// The functions that touch a global (board `Menus`).
pub const EVERY_TOUCH: &str = "Show every function that touches it";
/// What a read-only library's menu says (board `CodePanel`).
pub const NAMING_OFF: &str = "Naming is off in a read-only library.";
/// The way back after a call followed (board `CodePanel`).
pub use crate::blocks::code_view::{BACK, BACK_TO_STEP, WORK_HERE};
/// What a function passed by its address says on its card (ATL-25, board `Menus`).
pub const PASSED: &str = "Passed here by its address, not called.";
/// The hint under the code (board `Main`).
pub const HINT: &str =
    "Right click a name in the code to rename it for reading only. That never reaches the header.";
/// What the code says while a pending edit is its preview (board `Local`).
pub const PREVIEW_HINT: &str =
    "The code itself is the preview: green marks what Apply would change. Nothing is saved before Apply.";

/// What the hint over the code says of the last edit: `said` is [`CodeChange::words`].
pub fn changed_words(said: &str) -> String {
    format!("Changed by your last edit: {said}.")
}

/// What a rest of the pointer opens a card of: a call, or a type the C names (ATL-23), a field's
/// being its structure's with the field (its name and offset) marked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rest {
    Internal(FunctionId),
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
    Internal(Result<atlas_api::Internal, Refusal>),
    Call(Result<CallCard, Refusal>),
    Type(Result<TypeCard, Refusal>),
}

impl Answer {
    fn loading(&self) -> bool {
        match self {
            Answer::Internal(a) => crate::cache::loading(a),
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
    /// Drawn a frame already: a key pressed now is meant for it, not for what opened it.
    drawn: bool,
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

/// The menu of a line, or of the text selected, on a right click away from a token.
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

    /// How many lines it spans.
    pub fn lines(&self) -> usize {
        self.to.0 - self.from.0 + 1
    }
}

/// What the view does, as the code's pointer and keys, its menus, cards and banners ask it
/// (docs/ui/redesign.md 5.1: blocks return actions, the app applies them).
#[derive(Clone, Debug, PartialEq)]
pub enum CodeAction {
    /// A token selected by a click.
    Select(TokenAt),
    /// A token's menu opened, where it was right clicked.
    OpenMenu(TokenAt, Pos2),
    /// The menu of a line (or of the text selected) opened.
    LineMenu(Option<usize>, Pos2),
    /// A fold opened or folded, by the line it stands at.
    ToggleFold(usize),
    /// A token's action, from its menu or a key.
    Act(Action, TokenAt),
    /// A proposal taken from a menu: its one edit.
    Take(Box<atlas_api::Edit>, TokenAt),
    /// Name this field of X…: the field as the code reads it, to be named (owner, 2026-10-16).
    FieldOf(Box<atlas_api::Edit>, TokenAt),
    ErrorName(Box<atlas_api::Edit>),
    /// A separate reader opened at a function or instruction.
    Float(FunctionId, Option<u64>),
    FloatFollow(CallAt),
    PointerAccesses(atlas_api::PointerTarget),
    /// A call followed.
    Follow(CallAt),
    /// Back to the place before the last call followed.
    Back,
    /// The code back on the function worked on, the way back dropped.
    BackToStep,
    /// The function followed to made the one worked on.
    WorkHere,
    /// A line, or the lines selected, cited for the current step.
    Cite(LineAt),
    /// A line found in the assembly, by its address.
    InAssembly(u64),
    /// The lines of every call of the call on a line, marked.
    EveryCall(usize, usize),
    /// The lines of every use of an argument of the function worked on, by its name, marked.
    EveryUse(String),
    /// A token's text copied.
    CopyText(String),
    /// An argument opened in Constants.
    InConstants(FunctionId, usize),
    /// A value passed to an argument given a name of one's own, in Constants (ATL-55.9): at its
    /// step where a family names the argument already, else in the panel for it.
    NameValue((FunctionId, usize), i64, bool),
    /// Module state opened on what a global is part of (ATL-55.9).
    InModuleState(super::module_state::Item),
    /// ATL-59.10: every function that touches a global, in the floating panel.
    Touching(super::xref::Touching),
    /// Copy the line, the function, the text selected; select everything.
    CopyLine(Option<usize>),
    CopyFunction,
    CopySelection,
    SelectAll,
    /// The step of an argument of the function worked on shown.
    GoToStep(usize),
    Find(FindAction),
    /// A brace's other end scrolled to.
    ScrollTo(usize),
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

/// What a fold's line says (ATL-24, board `CodePanel`): what the compiler inserted, and how many
/// lines it folds, all of them in the code (docs/ui/redesign.md 6, folded text is honest).
pub fn fold_words(f: &Fold) -> String {
    let n = f.hidden.len();
    let lines = if n == 1 {
        "1 line".to_string()
    } else {
        format!("{n} lines")
    };
    format!(
        "the compiler's {} · {lines} folded",
        crate::words::plain(&f.what)
    )
}

/// The label of a fold's line (ATL-24): `▸ …` while folded, `▾ …` open.
pub fn fold_label(f: &Fold, folded: bool) -> String {
    format!("{} {}", if folded { '▸' } else { '▾' }, fold_words(f))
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

/// A row the C draws: a fold's line, folded or open, or a line of the C by its index (less
/// indented by a fold's guard where one is folded).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RowAt {
    Fold(usize, bool),
    Line(usize, Option<usize>),
}

/// What the last edit of a function changed in its C, against the C it had before
/// ([`super::code_diff`]), at its revision.
#[derive(Clone, Debug, Default)]
struct Changed {
    function: Option<FunctionId>,
    at: Option<Revision>,
    change: CodeChange,
}

/// An independent reader; its selection never enters the shell's editing context.
pub struct CodeReader {
    pub id: u64,
    pub selection: Selection,
    pub code: CodeView,
}

pub struct CodeView {
    /// ATL-55.12b: the facts' line over the C opened to their list, each leading to its line.
    pub facts_open: bool,
    pub readers: Vec<CodeReader>,
    next_reader: u64,
    reader: bool,
    instance: u64,
    float_requests: Vec<(FunctionId, Option<u64>)>,
    floating_follow: Option<CallAt>,
    pub pointer_accesses: Option<atlas_api::PointerTarget>,
    c: Option<(Revision, FunctionId, Result<FunctionC, Refusal>)>,
    /// ATL-84: `c` holds the C of this caller an earlier run kept, shown while its C is asked,
    /// and whether it is what decomp is told for now (`None` until that is known).
    kept: Option<(FunctionId, Option<bool>)>,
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
    /// ATL-45: a local's split panel, opened by the token menu's Split… (ATL-49).
    pub split: Option<SplitView>,
    global: Option<GlobalDialog>,
    /// Name this field of X… (owner, 2026-10-16).
    field_of: Option<super::field_of::FieldOfDialog>,
    error_name: Option<super::error_name::ErrorNameDialog>,
    label: Option<LabelDialog>,
    /// Find's text, while Find is open, and the match it is on.
    pub find: Option<String>,
    find_at: Option<usize>,
    find_focus: bool,
    /// ATL-59.12: Find looks in the whole library, and its search there.
    pub find_library: bool,
    pub library_find: super::xref::LibraryFind,
    /// ATL-59.10: the panel of every function that touches a global.
    pub touching: Option<super::xref::Touching>,
    /// Where a cross-reference clicked goes, once that function's C is shown.
    jump: Option<super::xref::Jump>,
    /// Where the selected token was drawn last: Enter opens its menu there.
    selected_rect: Option<Rect>,
    /// Seconds the pointer rests on a call before its card opens.
    pub hover_delay: f64,
    pub closing: MenuClosing,
    /// The places left by following a call, the last one last.
    pub back: Vec<Place>,
    /// The function a call was followed to, where the code shows one other than the function
    /// worked on (docs/ui/redesign.md 6: following a call does not move your step).
    pub followed: Option<FunctionId>,
    /// A line to scroll to on the next frame.
    scroll_to: Option<usize>,
    /// The lines Show every use marks.
    uses: Vec<usize>,
    /// The text selected by a drag, or by Select all.
    pub range: Option<TextRange>,
    /// The drag is over: the bar under the selection is drawn.
    range_done: bool,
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
    /// What the last edit changed.
    changed: Changed,
    /// What a trial changes of the C shown, by the two's digest: found once, not every frame.
    tried_change: std::cell::RefCell<Option<(u64, CodeChange)>>,
    /// A line of the assembly to show, by its address, once the assembly has answered.
    in_assembly: Option<u64>,
    /// An argument asked to be opened in Constants: the app opens it (ATL-55.7).
    pub open_constant: Option<(FunctionId, usize)>,
    /// A value asked a name of one's own: the argument, the value, and whether a family names
    /// the argument already (ATL-55.9). The app opens Constants on it.
    pub name_value: Option<((FunctionId, usize), i64, bool)>,
    /// What Module state is asked to show (ATL-55.9): the app opens it.
    pub open_state: Option<super::module_state::Item>,
    /// The actions of the frame, as the pointer and the menus asked them.
    actions: Vec<CodeAction>,
    /// ATL-55.8 (board `Assembly`): the C and the assembly side by side.
    pub both: bool,
    /// The instruction clicked in the assembly beside the C, by its line of the listing: the C
    /// follows it until a token of the C is clicked.
    pub asm_pick: Option<usize>,
    /// The menu of an instruction beside the C: its line and where it opened.
    asm_menu: Option<(usize, Pos2, Option<Rect>)>,
    /// The token selected when the assembly was last clicked: another one hands the link back to
    /// the C.
    picked_at: Option<TokenAt>,
}

impl Default for CodeView {
    fn default() -> CodeView {
        CodeView {
            facts_open: false,
            readers: Vec::new(),
            next_reader: 0,
            reader: false,
            instance: 0,
            float_requests: Vec::new(),
            floating_follow: None,
            pointer_accesses: None,
            c: None,
            kept: None,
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
            field_of: None,
            error_name: None,
            label: None,
            find: None,
            find_at: None,
            find_focus: false,
            find_library: false,
            library_find: Default::default(),
            touching: None,
            jump: None,
            selected_rect: None,
            hover_delay: 0.4,
            closing: MenuClosing::default(),
            back: Vec::new(),
            followed: None,
            scroll_to: None,
            uses: Vec::new(),
            range: None,
            range_done: false,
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
            changed: Changed::default(),
            tried_change: Default::default(),
            in_assembly: None,
            open_constant: None,
            name_value: None,
            open_state: None,
            actions: Vec::new(),
            both: false,
            asm_pick: None,
            asm_menu: None,
            picked_at: None,
        }
    }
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
        Subject::Local { .. } | Subject::Temporary | Subject::Global { .. } => None,
    }
}

/// A token's colour, by its kind and what it is about.
fn ink(t: &atlas_api::Token, read_only: bool) -> Ink {
    if matches!(t.subject, Some(Subject::Call { .. })) {
        return Ink::Call;
    }
    if read_only && !matches!(t.kind, TokenKind::Function) {
        return Ink::Muted;
    }
    match t.kind {
        TokenKind::Type => Ink::Type,
        TokenKind::Function => Ink::Call,
        TokenKind::Keyword => Ink::Keyword,
        TokenKind::Constant => Ink::Constant,
        TokenKind::Comment => Ink::Comment,
        TokenKind::Global => Ink::Global,
        TokenKind::Variable | TokenKind::Parameter | TokenKind::Operator | TokenKind::Syntax => {
            Ink::Plain
        }
    }
}

/// The call a token of a line is an argument of, and its position: the nearest `(` that holds the
/// token and follows a call's name, and the commas before it at that depth.
pub fn argument_at(line: &CodeLine, token: usize) -> Option<(usize, usize)> {
    // Walk left from the token: count the commas at depth 0, find the `(` that opens it.
    let mut depth = 0i32;
    let mut commas = 0usize;
    for j in (0..token).rev() {
        let tok = &line.tokens[j];
        if matches!(tok.kind, TokenKind::Constant | TokenKind::Comment) && j != token {
            continue;
        }
        for ch in tok.text.chars().rev() {
            match ch {
                ')' => depth += 1,
                '(' if depth > 0 => depth -= 1,
                '(' => {
                    // The call's name before the `(`.
                    let call = line.tokens[..j]
                        .iter()
                        .rev()
                        .find(|t| !t.text.trim().is_empty())
                        .and_then(|t| match t.subject {
                            Some(Subject::Call { call }) => Some(call),
                            _ => None,
                        })?;
                    return Some((call, commas));
                }
                ',' if depth == 0 => commas += 1,
                _ => {}
            }
        }
    }
    None
}

/// The arguments a call of a line passes, as the line prints them: the text between its `(` and
/// its `)`, split at its commas.
pub fn call_arguments(line: &CodeLine, call: usize) -> Vec<String> {
    let Some(start) = line
        .tokens
        .iter()
        .position(|t| t.subject == Some(Subject::Call { call }))
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut now = String::new();
    let mut depth = 0i32;
    let mut started = false;
    for tok in &line.tokens[start + 1..] {
        for ch in tok.text.chars() {
            match ch {
                '(' => {
                    depth += 1;
                    if depth == 1 && !started {
                        started = true;
                        continue;
                    }
                }
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        if !now.trim().is_empty() {
                            out.push(now.trim().to_string());
                        }
                        return out;
                    }
                }
                ',' if depth == 1 => {
                    out.push(now.trim().to_string());
                    now.clear();
                    continue;
                }
                _ => {}
            }
            if started {
                now.push(ch);
            }
        }
        if !started && !tok.text.trim().is_empty() {
            return out;
        }
    }
    out
}

impl CodeView {
    /// Name it's panel opened over the C, as its menu item opens it (ATL-42's tests).
    /// Open an independent reader without moving the main view or its step.
    pub fn open_reader(&mut self, function: FunctionId, at: Option<u64>) {
        let mut selection = Selection {
            function: Some(function.clone()),
            ..Selection::default()
        };
        let mut code = CodeView {
            reader: true,
            ..CodeView::default()
        };
        if let Some(at) = at {
            code.open_at(function, at, &mut selection);
        }
        self.next_reader += 1;
        code.instance = self.next_reader;
        self.readers.push(CodeReader {
            id: self.next_reader,
            selection,
            code,
        });
    }

    /// Independent windows are drawn even when a different material or an edit panel is open.
    pub fn reader_windows(
        &mut self,
        ui: &mut Ui,
        atlas: &mut dyn Atlas,
        sel: &mut Selection,
        at: Rect,
    ) {
        if let Some(call) = self.floating_follow.clone() {
            match atlas.follow(atlas.revision(), self.view, &call) {
                Ok(Followed::Place { function, .. }) => {
                    self.float_requests.push((function, None));
                    self.floating_follow = None;
                }
                Ok(Followed::Line { line }) => {
                    self.scroll_to = Some(line);
                    self.floating_follow = None;
                }
                Err(Refusal::Loading) => {}
                Err(r) => {
                    self.refuse_with(None, Some(call.function), &r, false);
                    self.floating_follow = None;
                }
            }
        }
        for (function, address) in std::mem::take(&mut self.float_requests) {
            self.open_reader(function, address);
        }
        let mut readers = std::mem::take(&mut self.readers);
        let t = Tokens::of(ui.ctx());
        readers.retain_mut(|reader| {
            let function = reader.code.displayed(&reader.selection);
            let name = function
                .as_ref()
                .and_then(|f| atlas.function_c(atlas.revision(), f).ok())
                .map(|c| format!("{} · {} · {:#x}", c.name, c.function.library, c.address))
                .unwrap_or_else(|| {
                    function
                        .as_ref()
                        .map(|f| f.function.clone())
                        .unwrap_or_default()
                });
            let title = format!("Code · {name}");
            let mut swap = false;
            let out = crate::blocks::FloatingPanel::new(
                &title,
                at.translate(egui::vec2(
                    (reader.id % 5) as f32 * 24.0,
                    (reader.id % 5) as f32 * 24.0,
                )),
            )
            .with_id(egui::Id::new(("code-reader", reader.id)))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (view, label) in [(View::C, "C"), (View::Listing, "Assembly")] {
                        let kind = if reader.code.view == view {
                            ButtonKind::Primary
                        } else {
                            ButtonKind::Secondary
                        };
                        if ui.add(Button::new(label, kind).small()).clicked() {
                            reader.code.both = false;
                            reader.code.view = view;
                        }
                    }
                    if ui
                        .add_enabled(
                            !reader.code.back.is_empty(),
                            Button::new(BACK, ButtonKind::Secondary).small(),
                        )
                        .clicked()
                    {
                        reader.code.go_back(&mut reader.selection);
                    }
                    if ui
                        .add(Button::new("Open in main view", ButtonKind::Secondary).small())
                        .clicked()
                    {
                        swap = true;
                    }
                    if ui
                        .add(Button::new("Open in floating window", ButtonKind::Secondary).small())
                        .clicked()
                    {
                        if let Some(f) = reader.code.displayed(&reader.selection) {
                            self.float_requests.push((f, None));
                        }
                    }
                });
                ui.label(
                    "To name, cite a line or Work here, open in main view (swaps the readers).",
                );
                let mut status = None;
                reader.code.ui(
                    ui,
                    &t,
                    atlas,
                    &mut reader.selection,
                    &mut status,
                    &KeyMap::parse("{}").expect("empty key map"),
                );
                if let Some(status) = status {
                    ui.label(status);
                }
            });
            if let Some(target) = reader.code.pointer_accesses.take() {
                self.pointer_accesses = Some(target);
            }
            if let Some(touching) = reader.code.touching.take() {
                self.touching = Some(touching);
            }
            if swap {
                self.swap_reader(reader, sel);
            }
            for request in std::mem::take(&mut reader.code.float_requests) {
                self.float_requests.push(request);
            }
            if let Some(call) = reader.code.floating_follow.clone() {
                match atlas.follow(atlas.revision(), reader.code.view, &call) {
                    Ok(Followed::Place { function, .. }) => {
                        self.float_requests.push((function, None));
                        reader.code.floating_follow = None;
                    }
                    Ok(Followed::Line { line }) => {
                        reader.code.scroll_to = Some(line);
                        reader.code.floating_follow = None;
                    }
                    Err(Refusal::Loading) => {}
                    Err(r) => {
                        reader
                            .code
                            .refuse_with(None, Some(call.function), &r, false);
                        reader.code.floating_follow = None;
                    }
                }
            }
            !out.closed
        });
        self.readers = readers;
    }

    fn swap_reader(&mut self, reader: &mut CodeReader, sel: &mut Selection) {
        let main = self.displayed(sel);
        let floating = reader.code.displayed(&reader.selection);
        self.close_panels();
        reader.code.close_panels();
        let requests = std::mem::take(&mut self.float_requests);
        std::mem::swap(self, &mut reader.code);
        self.float_requests.extend(requests);
        self.reader = false;
        reader.code.reader = true;
        self.named = sel.function.clone();
        self.followed = floating.filter(|f| Some(f) != sel.function.as_ref());
        reader.selection.function = main;
        reader.code.named = reader.selection.function.clone();
        reader.code.followed = None;
        std::mem::swap(&mut sel.token, &mut reader.selection.token);
        std::mem::swap(&mut sel.line, &mut reader.selection.line);
        std::mem::swap(&mut sel.scroll, &mut reader.selection.scroll);
        std::mem::swap(&mut sel.follow, &mut reader.selection.follow);
        std::mem::swap(&mut self.next_reader, &mut reader.code.next_reader);
    }

    pub fn open_global(&mut self, dialog: GlobalDialog) {
        self.global = Some(dialog);
    }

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
            || self.field_of.is_some()
            || self.error_name.is_some()
            || self.label.is_some()
            || self.touching.is_some()
            || self.pointer_accesses.is_some()
    }

    /// The token menu's panels closed, as their Cancel closes them: the floating window's ×.
    pub fn close_panels(&mut self) {
        self.customize = None;
        self.value = None;
        self.split = None;
        self.global = None;
        self.field_of = None;
        self.error_name = None;
        self.label = None;
        self.touching = None;
        self.pointer_accesses = None;
    }

    /// A popup or a panel of the view is open: the plain keys are theirs.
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

    /// The matches Find finds on the lines drawn, in order: each token's line and index.
    pub fn matches(&self) -> Vec<TokenPos> {
        let Some(q) = &self.find else {
            return Vec::new();
        };
        self.shown_lines()
            .iter()
            .flat_map(|(i, l)| {
                l.tokens
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| finds(q, &t.text))
                    .map(move |(j, _)| (*i, j))
            })
            .collect()
    }

    /// How many tokens of the view Find finds, on the lines drawn.
    pub fn found(&self) -> usize {
        self.matches().len()
    }

    /// The match Find is on, of [`CodeView::matches`].
    pub fn find_current(&self) -> Option<usize> {
        self.find_at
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

    /// The rows the view draws, by index: a fold's line where it stands, the lines a folded fold
    /// hides left out, a guarded body less indented.
    fn row_ats(&self) -> Vec<RowAt> {
        let folds = self.folds();
        let n = self.line_count();
        let mut out = Vec::with_capacity(n + folds.len());
        for i in 0..n {
            for (k, (f, folded)) in folds.iter().enumerate() {
                if f.at == i {
                    out.push(RowAt::Fold(k, *folded));
                }
            }
            let mut hidden = false;
            let mut by = None;
            for (f, folded) in &folds {
                if !*folded {
                    continue;
                }
                if f.hides(i) {
                    hidden = true;
                }
                if by.is_none() && f.dedent.contains(&i) {
                    by = Some(f.by);
                }
            }
            if !hidden {
                out.push(RowAt::Line(i, by));
            }
        }
        out
    }

    /// The lines of the view as drawn, each with its index in the C (ATL-24).
    pub fn shown_lines(&self) -> Vec<(usize, CodeLine)> {
        let lines = self.lines();
        self.row_ats()
            .into_iter()
            .filter_map(|r| match r {
                RowAt::Line(i, by) => lines.get(i).map(|l| {
                    (
                        i,
                        match by {
                            Some(by) => dedented(l, by),
                            None => l.clone(),
                        },
                    )
                }),
                RowAt::Fold(..) => None,
            })
            .collect()
    }

    /// The view's text as drawn, a fold's line among it.
    pub fn shown_text(&self) -> Vec<String> {
        let lines = self.lines();
        let folds = self.folds();
        self.row_ats()
            .iter()
            .map(|r| match r {
                RowAt::Fold(k, folded) => fold_label(&folds[*k].0, *folded),
                RowAt::Line(i, by) => {
                    let l = &lines[*i];
                    match by {
                        Some(by) => line_text(&dedented(l, *by)),
                        None => line_text(l),
                    }
                }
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

    fn line_count(&self) -> usize {
        match self.view {
            View::C => self.shown().map_or(0, |c| c.lines.len()),
            View::Listing => match &self.listing {
                Some((_, _, Ok(l))) => l.lines.len(),
                _ => 0,
            },
        }
    }

    fn line(&self, i: usize) -> Option<&CodeLine> {
        match self.view {
            View::C => self.shown()?.lines.get(i),
            View::Listing => match &self.listing {
                Some((_, _, Ok(l))) => l.lines.get(i).map(|l| &l.line),
                _ => None,
            },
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

    /// The function the code shows: the one a call was followed to, else the one worked on.
    pub fn displayed(&self, sel: &Selection) -> Option<FunctionId> {
        self.followed.clone().or_else(|| sel.function.clone())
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
        self.range_done = true;
    }

    /// The text selected, as shown, where there is one.
    pub fn selected_text(&self) -> Option<String> {
        self.range.map(|r| range_text_of(&self.shown_lines(), r))
    }

    /// The selection moved by an arrow: `dx` tokens along the C, or `dy` lines, onto a token that
    /// is text.
    pub fn step(&mut self, sel: &mut Selection, dx: i32, dy: i32) {
        let lines = self.lines();
        let Some(function) = self.displayed(sel) else {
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

    /// Whether the code shown is read only: a library nothing measures (ATL-2.4).
    fn read_only(&self) -> bool {
        match self.view {
            View::C => self.shown().is_some_and(|c| c.banner.is_some()),
            View::Listing => matches!(&self.listing, Some((_, _, Ok(l))) if l.banner.is_some()),
        }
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
                items.push(atlas_api::MenuItem {
                    action: Action::Take,
                    label: format!("Accept {}", p.value),
                    detail: crate::words::plain(&p.from.join("; ")),
                    edit: Some(p.edit.clone()),
                    group: Group::Name,
                    disabled: None,
                    count: None,
                });
            }
            items.push(atlas_api::MenuItem {
                action: Action::Name,
                label: GO_TO_STEP.into(),
                detail: String::new(),
                edit: None,
                group: Group::Name,
                disabled: None,
                count: None,
            });
            items.append(&mut menu.items);
            menu.items = items;
            let title = self
                .lines()
                .get(token.line)
                .and_then(|l| l.tokens.get(token.token))
                .map_or(String::new(), |t| t.text.clone());
            let k = s.position.unwrap_or(step);
            let of = self.shown().map_or("", |c| c.name.as_str());
            menu.head = format!(
                "{title} · {} of {of}: a name here goes to the header",
                crate::words::argument(k),
            );
            menu.title = title;
            menu.destination = Some(Destination::Header);
            menu.about = format!(
                "{} of {of}. Its name and type are set in one place: its step.",
                capital(&crate::words::argument(k))
            );
        }
        if self.read_only() {
            menu.items.retain(|i| {
                matches!(
                    i.action,
                    Action::Card | Action::Follow | Action::Copy | Action::Uses
                )
            });
        }
        // Redesign 7: Split here is gone, the one Split… picks the right kind.
        menu.items.retain(|i| i.action != Action::SplitHere);
        Ok(menu)
    }

    /// The step of the function being named an argument token is, and the step: the token a
    /// parameter of the C shown, which is that function's, and the step of the integer argument it
    /// is ([`argument_of`]). `None` for a float, which has no step.
    fn argument_step(
        &self,
        atlas: &dyn Atlas,
        token: &TokenAt,
    ) -> Option<(usize, atlas_api::Step)> {
        if self.named.as_ref() != Some(&token.function) || self.view != View::C {
            return None;
        }
        let k = argument_of(&self.lines(), token)??;
        let steps = atlas.steps(atlas.revision(), &token.function).ok()?;
        steps
            .steps
            .iter()
            .enumerate()
            .find(|(_, s)| s.kind == "param" && s.position == Some(k))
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
            drawn: false,
        });
    }

    /// What the selected token offers, from its menu.
    pub fn offers(&self, atlas: &dyn Atlas, sel: &Selection) -> Vec<Action> {
        let Some(token) = &sel.token else {
            return Vec::new();
        };
        match self.menu_of(atlas, token) {
            Ok(m) => m
                .items
                .iter()
                .filter(|i| i.disabled.is_none())
                .map(|i| i.action)
                .collect(),
            Err(_) => Vec::new(),
        }
    }

    /// F2 (docs/ui/redesign.md 5.3: F2 always names): the selected token's own naming, as its
    /// menu offers it (Rename or retype a local, Name it a global, Go to its step an argument,
    /// Name it an unexported function), else the function shown where it is unexported; whether
    /// a panel opened or a step was gone to.
    pub fn rename(
        &mut self,
        atlas: &mut dyn Atlas,
        sel: &mut Selection,
        ctx: &egui::Context,
        status: &mut Option<String>,
    ) -> bool {
        let offers = self.offers(atlas, sel);
        for action in [Action::Customize, Action::Global, Action::Name] {
            if offers.contains(&action) {
                let step = sel.step;
                self.run_action(action, atlas, sel, ctx, status);
                return self.customize_open() || sel.step != step || sel.show_steps;
            }
        }
        let Some(f) = self.displayed(sel) else {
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
                    "An exported function is named in its steps, by the name that hashes to its NID.",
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

    /// Back to the place left by the last call followed: the code shows it, the step stays.
    pub fn go_back(&mut self, sel: &mut Selection) {
        let Some(place) = self.back.pop() else { return };
        self.followed =
            (Some(&place.function) != sel.function.as_ref()).then(|| place.function.clone());
        sel.token = None;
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

    /// The code back on the function worked on, the way back dropped (board `CodePanel`).
    pub fn back_to_step(&mut self, sel: &mut Selection) {
        self.followed = None;
        self.back.clear();
        self.range = None;
        sel.token = None;
    }

    /// The function followed to made the one worked on (board `CodePanel`).
    pub fn work_here(&mut self, sel: &mut Selection) {
        if let Some(f) = self.followed.take() {
            sel.function = Some(f.clone());
            self.named = Some(f);
            sel.step = None;
            sel.token = None;
            self.back.clear();
            self.range = None;
        }
    }

    /// Where a call leads, gone to: another function, the step staying on the function worked
    /// on and the way back kept; or a line of this one. Whether its answer is still Loading.
    fn follow(&mut self, at: CallAt, atlas: &dyn Atlas, sel: &mut Selection) -> bool {
        let answer = atlas.follow(atlas.revision(), self.view, &at);
        let loading = crate::cache::loading(&answer);
        match answer {
            Ok(Followed::Place { function, .. }) => {
                self.back.push(Place {
                    function: at.function.clone(),
                    view: self.view,
                    line: Some(at.line),
                });
                self.followed = (Some(&function) != sel.function.as_ref()).then_some(function);
                sel.token = None;
                self.range = None;
                self.scroll_to = None;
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
            function: self.displayed(sel),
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
            if q.rev != rev || q.function != self.displayed(sel) || q.token != sel.token {
                continue;
            }
            match q.again {
                Again::Act(action, token) => self.act(action, token, rev, atlas, sel, ctx, status),
                Again::Follow(at) => {
                    if self.follow(at.clone(), atlas, sel) {
                        *status = Some(Refusal::Loading.to_string());
                        self.enqueue(Again::Follow(at), rev, sel);
                    }
                }
            }
        }
    }

    /// The C and the listing, read again when the revision or the function changed: a view
    /// never shows state from before an edit. The C before an edit is kept, to mark the lines
    /// the edit changed.
    fn read(&mut self, atlas: &dyn Atlas, function: &FunctionId) {
        let rev = atlas.revision();
        // ATL-84: a caller's C kept from an earlier run is shown while its C is asked, never
        // taken for the answer.
        let showing_kept = self.kept.as_ref().is_some_and(|(f, _)| f == function);
        if !showing_kept {
            self.kept = None;
        }
        let fresh = !showing_kept
            && matches!(&self.c, Some((r, f, a)) if *r == rev && f == function && !crate::cache::loading(a));
        let moved = !matches!(&self.c, Some((_, f, _)) if f == function);
        // ATL-84: no C of it shown yet, the one kept is asked first, so the worker reads it
        // before it decompiles.
        let ask_kept = !fresh && (moved || showing_kept || self.shown().is_none());
        let (held, current) = match ask_kept {
            true => (
                atlas.kept_c(rev, function).ok(),
                atlas.kept_current(rev, function).ok(),
            ),
            false => (None, None),
        };
        // ATL-38: the answer before the edit, while the new one is asked, is kept as it was.
        let (answer, at) = match fresh {
            true => (None, rev),
            false => {
                let (a, at) = crate::cache::answered(rev, || atlas.function_c(rev, function));
                (Some(a), at)
            }
        };
        let mut answer = answer;
        if let (Some(c), Some(a)) = (held, &answer) {
            if crate::cache::loading(a) {
                if !showing_kept {
                    self.hover = None;
                    self.card = None;
                    self.menu = None;
                    self.view_menu = None;
                    self.range = None;
                    self.uses.clear();
                    self.find_at = None;
                }
                self.c = Some((rev, function.clone(), Ok(plain_comments(c))));
                self.kept = Some((function.clone(), current));
                self.changed = Changed::default();
                answer = None;
            }
        }
        if showing_kept && answer.is_some() {
            // The answer replaces the kept C, which no edit made: no line is marked changed.
            self.kept = None;
            self.c = None;
        }
        let kept = self.kept.is_none()
            && matches!(&self.c, Some((r, f, a)) if *r == at && f == function && !crate::cache::loading(a));
        if let Some(answer) = answer.filter(|_| !kept) {
            let answer = answer.map(plain_comments);
            // ATL-55.7: what the edit changed, against the C of the same function before, read
            // as code (the decompiler's own names renumbered are no change).
            match (&self.c, &answer) {
                (Some((r, f, Ok(old))), Ok(new)) if f == function && *r != at => {
                    self.changed = Changed {
                        function: Some(function.clone()),
                        at: Some(at),
                        change: changes(&old.lines, &new.lines),
                    };
                }
                _ if moved => self.changed = Changed::default(),
                _ => {}
            }
            self.c = Some((at, function.clone(), answer));
            self.hover = None;
            self.card = None;
            self.menu = None;
            self.view_menu = None;
            if moved {
                self.range = None;
                self.uses.clear();
                self.find_at = None;
            }
        }
        // ATL-55.8: both side by side read the C and the listing.
        if self.both {
            self.view = View::C;
        }
        if self.view == View::Listing || self.both {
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
            self.find_at = None;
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

    /// The view restored to a place saved (ATL-41): the function worked on and the way back,
    /// kept as they are when it first draws.
    pub fn restored(&mut self, function: &FunctionId) {
        self.named = Some(function.clone());
        self.followed = None;
    }

    pub fn ui(
        &mut self,
        ui: &mut Ui,
        t: &Tokens,
        atlas: &mut dyn Atlas,
        sel: &mut Selection,
        status: &mut Option<String>,
        keys: &KeyMap,
    ) {
        // Another function worked on, chosen elsewhere: the code is on it; the way back stays.
        if sel.function != self.named {
            self.followed = None;
            self.named = sel.function.clone();
        }
        if let Some(line) = sel.scroll.take() {
            self.scroll_to = Some(line);
        }
        // A function a fact names, read as a call followed is.
        if let Some(f) = sel.follow.take() {
            if let Some(here) = self.displayed(sel) {
                self.back.push(Place {
                    function: here,
                    view: self.view,
                    line: None,
                });
            }
            self.followed = (Some(&f) != sel.function.as_ref()).then_some(f);
            sel.token = None;
            self.range = None;
        }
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
        let c = self.shown()?;
        if token.function != c.function {
            return None;
        }
        // The lines drawn are read only where the selected line holds a brace.
        let brace = c
            .lines
            .get(token.line)?
            .tokens
            .iter()
            .any(|t| t.text.contains(['{', '}']));
        if !brace {
            return None;
        }
        braces::matched(&self.shown_lines(), token.line, Some(token.token))
    }

    /// The line `line` of the reading shown, with its address where it has one (a line of the C
    /// its first instruction's, ATL-55.7).
    fn line_of(&self, function: &FunctionId, line: usize) -> Option<LineAt> {
        let (address, image) = match self.view {
            View::C => {
                let c = self.shown()?;
                (
                    c.lines.get(line)?.addresses.first().copied(),
                    c.image.clone(),
                )
            }
            View::Listing => match &self.listing {
                Some((_, _, Ok(l))) => (l.lines.get(line)?.address, l.image.clone()),
                _ => (None, None),
            },
        };
        Some(LineAt {
            function: function.clone(),
            view: self.view,
            line,
            address,
            image,
        })
    }

    /// The line the selected token is on, in the reading shown, with its address where the line
    /// has one: the shared selection a source form reads (ATL-2.9).
    pub fn line_at(&self, sel: &Selection) -> Option<LineAt> {
        let token = sel.token.as_ref()?;
        let shown = self.shown()?;
        if token.function != shown.function {
            return None;
        }
        self.line_of(&token.function, token.line)
    }

    /// Whether a panel the token menu opened edits now (ATL-55.5): the shell draws it in place of
    /// the evidence column.
    pub fn editing(&self) -> bool {
        self.customize_open()
    }

    /// The step the step card shows, of the function worked on: its kind and position.
    fn step_shown(atlas: &dyn Atlas, sel: &Selection) -> Option<(String, Option<usize>, String)> {
        // As the step card last showed it: the code asks nothing of the steps itself, so an edit's
        // steps are answered for the view it was made from first (ATL-38).
        let _ = atlas;
        let f = sel.function.as_ref()?;
        let s = sel.shown_kind.as_ref().filter(|s| &s.function == f)?;
        Some((s.kind.clone(), s.position, s.words.clone()))
    }

    /// The lines of the C that are the current step's places, and what the hint says of them
    /// (board `Main`): every use of the argument the step names, every return, the declaration.
    fn step_places(&self, atlas: &dyn Atlas, sel: &Selection) -> (Vec<usize>, Option<String>) {
        if self.followed.is_some() || self.view != View::C {
            return (Vec::new(), None);
        }
        let Some((kind, position, _)) = Self::step_shown(atlas, sel) else {
            return (Vec::new(), None);
        };
        let Some(c) = self.shown() else {
            return (Vec::new(), None);
        };
        step_lines(&c.lines, &c.name, &kind, position)
    }

    fn draw(
        &mut self,
        ui: &mut Ui,
        _t: &Tokens,
        atlas: &mut dyn Atlas,
        sel: &mut Selection,
        status: &mut Option<String>,
        keys: &KeyMap,
    ) {
        let tk = Tokens::of(ui.ctx());
        let Some(function) = self.displayed(sel) else {
            crate::views::quiet(ui, "choose a function");
            return;
        };
        self.read(atlas, &function);
        let rev = atlas.revision();
        ui.spacing_mut().item_spacing.y = tk.space.card_gap;
        if !self.reader && (self.followed.is_some() || !self.back.is_empty()) {
            self.head(ui, keys, &function);
        }
        if !self.reader && self.followed.is_some() {
            self.banner(ui, atlas, sel, &function);
        }
        let c = match &self.c {
            Some((_, _, Ok(c))) => c.clone(),
            Some((_, _, Err(r))) => {
                crate::views::unread(ui, r);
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
        if let Some(b) = &banner {
            cv::read_only_banner(
                ui,
                &crate::words::code_library(&function.library),
                &crate::words::plain(b),
            );
        }
        // ATL-84: a kept C whose image's names changed since, shown while it is decompiled again.
        if matches!(&self.kept, Some((f, Some(false))) if *f == function) {
            crate::views::quiet(ui, crate::words::KEPT_STALE);
        }
        if self.view == View::Listing {
            if let Some((_, _, Err(r))) = &self.listing {
                crate::views::unread(ui, r);
                return;
            }
        }
        // What the hint over the code says: the pending edit's preview, the last edit's lines,
        // the step's places.
        let preview = self.preview(atlas);
        let (places, place_hint) = self.step_places(atlas, sel);
        let changed = self.changed_by_edit(&function);
        // One kind of mark at a time, as the hint says one thing (board `Main`): the pending
        // edit's, else the last edit's, else the step's places.
        let places = if preview.is_some() || !changed.is_empty() {
            Vec::new()
        } else {
            places
        };
        let (hint, tone) = if preview.is_some() {
            (Some(PREVIEW_HINT.to_string()), tk.colour.green)
        } else if let Some(said) = self.shown().and_then(|c| changed.words(&c.lines)) {
            (Some(changed_words(&said)), tk.colour.green)
        } else {
            (place_hint, tk.colour.amber)
        };
        if let Some(h) = &hint {
            ui.add(
                egui::Label::new(RichText::new(h).font(tk.font(tk.text.small)).color(tone)).wrap(),
            );
        }
        if self.view == View::C {
            if unexported(&function).is_some() {
                if let Ok(i) = atlas.internal(rev, &function) {
                    if let Some(d) = &i.description {
                        crate::views::annotate::description(ui, d);
                    }
                }
            }
            if let Ok(s) = atlas.summary(rev, &function) {
                if let Some(d) = &s.demangled {
                    crate::views::quiet(ui, d);
                }
                // One line (docs/ui/redesign.md 7, board `Main`); all of it on hover, and a click
                // opens every fact under it, each leading to its line (ATL-55.12b: the evidence
                // column keeps to the step).
                if let Some(facts) = facts(&s) {
                    let r = ui
                        .add(
                            egui::Label::new(
                                RichText::new(&facts)
                                    .font(tk.font(tk.text.small))
                                    .color(tk.colour.soft),
                            )
                            .truncate()
                            .sense(egui::Sense::click()),
                        )
                        .on_hover_text(format!(
                            "{facts}\nClick to list every fact, each leading to its line."
                        ));
                    r.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::Button,
                            true,
                            crate::views::evidence::FACTS,
                        )
                    });
                    if r.clicked() {
                        self.facts_open = !self.facts_open;
                    }
                    if self.facts_open {
                        crate::views::evidence::facts_list(ui, &*atlas, sel, &function);
                    }
                }
            }
        }
        self.find_bar(ui);
        // ATL-59.12: Find over the whole library, its row and what it found under the bar.
        self.library_find.poll(ui.ctx(), atlas);
        if self.find.is_some() && self.find_library {
            let list_room = (ui.available_height() * 0.3).max(80.0);
            if let Some(j) = self.library_find.ui(ui, &*atlas, list_room) {
                self.go(j, sel);
            }
        }
        // A cross-reference clicked, once the C it goes to is shown.
        if self.view == View::C {
            self.land(&c, sel);
        }
        // The code, its hint under it: room is kept for the hint.
        let hint_room = 3.0 * tk.text.small * 1.5
            + tk.space.card_gap
            + if self.find.is_some() { 48.0 } else { 0.0 };
        let room = (ui.available_height() - hint_room).max(120.0);
        // ATL-55.8 (board `Assembly`): the C and the assembly side by side, a line clicked on
        // either side outlined with what it came from on the other.
        // ATL-84: a function followed to reads side by side too, a caller opened from Call
        // sites at its call.
        let both = self.both;
        if self.picked_at != sel.token {
            self.asm_pick = None;
            self.picked_at = None;
        }
        let linked_c: Vec<usize> = match (both, self.asm_pick) {
            (true, Some(k)) => self.c_lines_of(k),
            _ => Vec::new(),
        };
        let out = if both {
            let whole = ui.available_rect_before_wrap();
            let gap = tk.space.section;
            let half = ((whole.width() - gap) / 2.0).max(80.0);
            let left = Rect::from_min_size(whole.min, egui::vec2(half, room + 40.0));
            let right = Rect::from_min_size(
                whole.min + egui::vec2(half + gap, 0.0),
                egui::vec2(half, room + 40.0),
            );
            let out = ui
                .scope_builder(egui::UiBuilder::new().max_rect(left), |ui| {
                    self.code_box(
                        ui,
                        atlas,
                        sel,
                        &function,
                        &places,
                        &changed,
                        preview.as_ref(),
                        room,
                        &linked_c,
                    )
                })
                .inner;
            let used = ui
                .scope_builder(egui::UiBuilder::new().max_rect(right), |ui| {
                    self.asm_box(ui, atlas, sel, &function, &places, room);
                    ui.min_rect()
                })
                .inner;
            ui.allocate_rect(
                Rect::from_min_max(
                    whole.min,
                    egui::pos2(whole.right(), used.bottom().max(out.area.bottom())),
                ),
                egui::Sense::hover(),
            );
            out
        } else {
            self.code_box(
                ui,
                atlas,
                sel,
                &function,
                &places,
                &changed,
                preview.as_ref(),
                room,
                &[],
            )
        };
        ui.add(
            egui::Label::new(
                RichText::new(HINT)
                    .font(tk.font(tk.text.small))
                    .color(tk.colour.muted),
            )
            .wrap(),
        );
        // ATL-55.12b: what the token selected rests on, under the C (once the evidence column's).
        if self.followed.is_none() && self.view == View::C {
            if let Some(c) = self.shown().cloned() {
                crate::views::evidence::token_said(ui, &c, sel);
            }
        }
        let area = out.area;
        let ctx = ui.ctx().clone();
        let now = ui.input(|i| i.time);
        let popup = self.menu.is_some() || self.view_menu.is_some() || self.customize_open();
        let at = |line, token| TokenAt {
            function: function.clone(),
            line,
            token,
        };
        // A drag across tokens and lines selects text; a click on a token selects the token.
        let pos = self.drag(ui, area, popup);
        if let Some((i, j)) = out.clicked {
            self.actions.push(CodeAction::Select(at(i, j)));
        }
        let scrolling = ui.input(|i| {
            i.smooth_scroll_delta != egui::Vec2::ZERO
                || i.raw
                    .events
                    .iter()
                    .any(|e| matches!(e, egui::Event::MouseWheel { .. }))
        });
        match out.secondary {
            Some((i, Some(j), pos)) => self.actions.push(CodeAction::OpenMenu(at(i, j), pos)),
            Some((i, None, pos)) if self.menu.is_none() => {
                self.actions.push(CodeAction::LineMenu(Some(i), pos))
            }
            _ => {
                let away_right = ui.input(|i| i.pointer.secondary_clicked())
                    && out.secondary.is_none()
                    && pos.is_some_and(|p| area.contains(p));
                if away_right && self.menu.is_none() {
                    if let Some(p) = pos {
                        self.actions.push(CodeAction::LineMenu(None, p));
                    }
                } else {
                    let closes = |rect: Option<Rect>| {
                        let escape = self.closing.on_escape
                            && ui.input(|i| i.key_pressed(egui::Key::Escape));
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
            }
        }
        self.menu_ui(&ctx, keys, atlas, sel, &c);
        self.view_menu_ui(&ctx, keys, atlas, sel, &function);
        // The card: after the pointer rests on a call or a type, until it leaves it and the card.
        let hovered = out.hovered.and_then(|(i, j, rect)| {
            let tok = self.line(i)?.tokens.get(j)?;
            let rest = tok
                .subject
                .as_ref()
                .and_then(|s| rest_of(&function, i, &tok.text, s))
                .or_else(|| {
                    (tok.kind == TokenKind::Function
                        && tok.text.trim() == c.name
                        && unexported(&function).is_some()
                        && atlas
                            .internal(rev, &function)
                            .ok()
                            .is_some_and(|i| i.description.is_some()))
                    .then(|| Rest::Internal(function.clone()))
                })?;
            Some((rest, rect))
        });
        self.card_ui(ui, &ctx, hovered, (now, rev), atlas, sel, &function);
        // The actions of the frame, applied in the order they were asked.
        for a in std::mem::take(&mut self.actions) {
            self.apply(a, atlas, sel, &ctx, status);
        }
        self.run_queued(atlas, sel, &ctx, status);
        self.refusal_ui(&ctx, sel, area);
    }

    /// The lines of the C whose instructions include line `k` of the listing's (board `Assembly`).
    fn c_lines_of(&self, k: usize) -> Vec<usize> {
        let address = match &self.listing {
            Some((_, _, Ok(l))) => l.lines.get(k).and_then(|l| l.address),
            _ => None,
        };
        let (Some(a), Some(c)) = (address, self.shown()) else {
            return Vec::new();
        };
        c.lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.addresses.contains(&a))
            .map(|(i, _)| i)
            .collect()
    }

    /// The assembly beside the C (board `Assembly`, ATL-55.8): where the arguments arrive, the
    /// listing with the step's places and the line linked to the C marked, and an instruction's
    /// menu, which cites it for the current step or shows it in the C.
    fn asm_box(
        &mut self,
        ui: &mut Ui,
        atlas: &mut dyn Atlas,
        sel: &mut Selection,
        function: &FunctionId,
        places: &[usize],
        room: f32,
    ) {
        let tk = Tokens::of(ui.ctx());
        let listing = match &self.listing {
            Some((_, _, Ok(l))) => l.clone(),
            Some((_, _, Err(r))) => {
                crate::views::unread(ui, r);
                return;
            }
            None => {
                ui.label(RichText::new("Loading…").color(tk.colour.muted));
                return;
            }
        };
        ui.spacing_mut().item_spacing.y = tk.space.gap;
        // Where the arguments arrive: the registers of the count the steps settled, each named.
        if let Some(strip) = arrives(&listing, self.shown(), sel, &*atlas) {
            egui::Frame::new()
                .fill(tk.colour.bg)
                .stroke(egui::Stroke::new(1.0, tk.colour.line))
                .corner_radius(f32::from(tk.radius.frame))
                .inner_margin(egui::Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(ARRIVE)
                                .font(tk.font(tk.text.small))
                                .color(tk.colour.muted),
                        );
                        for (reg, what, precise) in &strip {
                            ui.label(
                                RichText::new(reg)
                                    .font(tk.font(tk.text.small))
                                    .color(tk.colour.bright),
                            );
                            // A register passed along is muted, what it rests on on hover.
                            let r =
                                ui.label(RichText::new(what).font(tk.font(tk.text.small)).color(
                                    if precise.is_some() {
                                        tk.colour.muted
                                    } else {
                                        tk.colour.soft
                                    },
                                ));
                            if let Some(p) = precise {
                                r.on_hover_text(p);
                            }
                        }
                    });
                });
        }
        let c_places: Vec<u64> = self
            .shown()
            .map(|c| {
                places
                    .iter()
                    .filter_map(|i| c.lines.get(*i))
                    .flat_map(|l| l.addresses.iter().copied())
                    .collect()
            })
            .unwrap_or_default();
        let linked_from_c: Vec<u64> = match (&sel.token, self.asm_pick) {
            (Some(t), None) if t.function == *function => self
                .shown()
                .and_then(|c| c.lines.get(t.line))
                .map(|l| l.addresses.clone())
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        let kinds = vec![RowKind::Line; listing.lines.len()];
        // ATL-59.16: each line's instruction, and its notes in a column of their own (board
        // `Assembly`): what the tool read of it.
        fn instruction(l: &atlas_api::ListingLine) -> &[atlas_api::Token] {
            let end = l.note_at.unwrap_or(l.line.tokens.len());
            &l.line.tokens[..end.min(l.line.tokens.len())]
        }
        // The spaces every instruction's address is padded by, left out beside the C.
        let pad = listing
            .lines
            .iter()
            .filter(|l| l.address.is_some())
            .filter_map(|l| l.line.tokens.first())
            .map(|t| t.text.len() - t.text.trim_start_matches(' ').len())
            .min()
            .unwrap_or(0);
        let shown = |k: usize, j: usize, text: &str| -> usize {
            if j == 0 && listing.lines[k].address.is_some() {
                pad.min(text.len())
            } else {
                0
            }
        };
        let widest = listing
            .lines
            .iter()
            .enumerate()
            .map(|(k, l)| {
                instruction(l)
                    .iter()
                    .enumerate()
                    .map(|(j, t)| t.text.chars().count() - shown(k, j, &t.text))
                    .sum::<usize>()
            })
            .max()
            .unwrap_or(0);
        let notes: Vec<String> = listing.lines.iter().map(|l| l.notes.join(" · ")).collect();
        let note_at = widest + 3;
        let columns = note_at + notes.iter().map(|n| n.chars().count()).max().unwrap_or(0);
        let read_only = self.read_only();
        let scroll = self.asm_pick.is_none().then(|| {
            listing
                .lines
                .iter()
                .position(|l| l.address.is_some_and(|a| linked_from_c.contains(&a)))
        });
        let id = view_id(self.instance, ("assembly-beside", function));
        let out = cv::CodeView::new(id, &kinds, columns)
            .reader_scroll()
            .notes(Some(cv::Notes {
                at: note_at,
                notes: &notes,
                head: (ASM_INSTRUCTION, ASM_WHAT),
            }))
            .max_height(Some(room))
            .scroll_to(
                scroll
                    .flatten()
                    .filter(|_| sel.token.is_some() && self.asm_menu.is_none()),
            )
            .show(ui, |k| {
                let line = &listing.lines[k];
                let at = line.address;
                let mark =
                    if self.asm_pick == Some(k) || at.is_some_and(|a| linked_from_c.contains(&a)) {
                        Mark::Linked
                    } else if at.is_some_and(|a| c_places.contains(&a)) {
                        Mark::Step
                    } else if self.asm_menu.as_ref().is_some_and(|m| m.0 == k) {
                        Mark::Selected
                    } else {
                        Mark::None
                    };
                CodeRow::Line {
                    number: k + 1,
                    tokens: instruction(line)
                        .iter()
                        .enumerate()
                        .map(|(j, tok)| CodeToken {
                            text: &tok.text[shown(k, j, &tok.text)..],
                            ink: ink(tok, read_only),
                            look: Look::Plain,
                            link: false,
                        })
                        .collect(),
                    mark,
                    tag: None,
                }
            });
        // What the notes' column is (board `Assembly`): the measurement's reading.
        let mut said = egui::text::LayoutJob::default();
        let small = tk.font(tk.text.small);
        said.append(
            "measured",
            0.0,
            egui::TextFormat::simple(small.clone(), tk.colour.amber),
        );
        said.append(
            &format!(" {ASM_MEASURED}"),
            0.0,
            egui::TextFormat::simple(small, tk.colour.muted),
        );
        ui.add(egui::Label::new(said).wrap());
        let note = ui.add(
            egui::Label::new(
                RichText::new(ASM_NOTE)
                    .font(tk.font(tk.text.small))
                    .color(tk.colour.muted),
            )
            .wrap(),
        );
        let _ = note;
        if let Some((k, _)) = out.clicked {
            self.asm_pick = Some(k);
            self.picked_at = sel.token.clone();
            self.asm_menu = None;
            if let Some(&i) = self.c_lines_of(k).first() {
                self.scroll_to = Some(i);
            }
        }
        if let Some((k, _, pos)) = out.secondary {
            self.asm_pick = Some(k);
            self.picked_at = sel.token.clone();
            self.asm_menu = Some((k, pos + egui::vec2(2.0, 4.0), None));
        }
        // The instruction's menu.
        let Some((k, pos, rect)) = self.asm_menu else {
            return;
        };
        let line = listing.lines.get(k);
        let address = line.and_then(|l| l.address);
        let words = line
            .map(|l| {
                l.line
                    .tokens
                    .iter()
                    .map(|t| t.text.as_str())
                    .collect::<String>()
                    .trim()
                    .to_string()
            })
            .unwrap_or_default();
        let cite_why = address
            .is_none()
            .then_some("this line is no instruction: it has no address");
        let step = sel
            .shown_kind
            .as_ref()
            .filter(|s| sel.function.as_ref() == Some(&s.function))
            .map(|s| s.words.clone());
        let no_step = step.is_none().then_some("no step is shown");
        let cite_detail = step
            .as_ref()
            .map(|w| format!("as code you read, for the step: {w}"))
            .unwrap_or_default();
        let groups = vec![
            MenuGroup {
                title: "Use",
                items: vec![Item::new(CITE_INSTRUCTION)
                    .detail(&cite_detail)
                    .disabled(cite_why.or(no_step))],
            },
            MenuGroup {
                title: "Go",
                items: vec![Item::new(IN_C)
                    .detail("the line of the C it came from, outlined")
                    .disabled(cite_why)],
            },
        ];
        let ctx = ui.ctx().clone();
        let area = egui::Area::new(view_id(self.instance, "assembly-menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(&ctx, |ui| {
                MenuBlock::new(&words)
                    .aside(MenuAside::Words("an instruction"))
                    .groups(groups)
                    .show(ui)
            });
        let chosen = area.inner;
        let drawn = area.response.rect;
        let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
        let outside = rect.is_some()
            && ui.input(|i| {
                i.pointer.any_pressed()
                    && i.pointer.press_origin().is_some_and(|p| !drawn.contains(p))
            });
        self.asm_menu = Some((k, pos, Some(drawn)));
        match chosen {
            Some(c) if c.group == 0 => {
                if let Some(a) = address {
                    self.actions.push(CodeAction::Cite(LineAt {
                        function: function.clone(),
                        view: View::Listing,
                        line: k,
                        address: Some(a),
                        // The image the assembly is read from: what the reading cites.
                        image: listing.image.clone(),
                    }));
                }
                self.asm_menu = None;
            }
            Some(_) => {
                if let Some(&i) = self.c_lines_of(k).first() {
                    self.scroll_to = Some(i);
                }
                self.asm_menu = None;
            }
            None if escape || outside => self.asm_menu = None,
            None => {}
        }
    }

    /// The lines the last edit changed, while the C shown is the one that edit made.
    fn changed_by_edit(&self, function: &FunctionId) -> CodeChange {
        let current = self.c.as_ref().map(|(r, _, _)| *r);
        if self.changed.function.as_ref() == Some(function)
            && self.changed.at == current
            && self.view == View::C
            && self.customize.is_none()
        {
            self.changed.change.clone()
        } else {
            CodeChange::default()
        }
    }

    /// The pending edit of a panel open as the code's preview (docs/ui/redesign.md 5.5): the
    /// lines it will change, and the C it would read, where the decompiler tried it (a local's
    /// name and type); else the lines that print what it names.
    fn preview(&self, atlas: &dyn Atlas) -> Option<Preview> {
        if self.view != View::C {
            return None;
        }
        let c = self.shown()?;
        let trial = self
            .customize
            .as_ref()
            .and_then(|c| c.tried().cloned())
            .or_else(|| self.global.as_ref().and_then(|g| g.tried(atlas)))
            .or_else(|| self.split.as_ref().and_then(|s| s.tried(atlas)))
            .or_else(|| self.value.as_ref().and_then(|v| v.tried(atlas)));
        if let Some(Ok(lines)) = trial {
            let tried: Vec<CodeLine> = lines
                .iter()
                .cloned()
                .map(|mut l| {
                    plain_line(&mut l);
                    l
                })
                .collect();
            // What the trial changes of the C shown, as the last edit's marks are found
            // (one comparison, super::code_diff), once for the two.
            let digest = {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                for (k, lines) in [&c.lines, &tried].into_iter().enumerate() {
                    k.hash(&mut h);
                    for t in lines.iter().flat_map(|l| &l.tokens) {
                        (&t.text, t.kind as u8, t.said.as_ref().map(|s| &s.words)).hash(&mut h);
                    }
                    lines.len().hash(&mut h);
                }
                h.finish()
            };
            let mut cell = self.tried_change.borrow_mut();
            let change = match cell.as_ref() {
                Some((d, change)) if *d == digest => change.clone(),
                _ => {
                    let change = changes(&c.lines, &tried);
                    *cell = Some((digest, change.clone()));
                    change
                }
            };
            return Some(Preview {
                change,
                tried: Some(tried),
            });
        }
        if let Some(cz) = &self.customize {
            let uses = cz.form.uses.clone();
            return cz.pending().then_some(Preview {
                change: CodeChange::of_lines(uses),
                tried: None,
            });
        }
        let uses_of = |pred: &dyn Fn(&atlas_api::Token) -> bool| -> CodeChange {
            CodeChange::of_lines(
                c.lines
                    .iter()
                    .enumerate()
                    .filter(|(_, l)| l.tokens.iter().any(pred))
                    .map(|(i, _)| i)
                    .collect(),
            )
        };
        if let Some(g) = &self.global {
            let address = g.proposal.address;
            let change = uses_of(&|t| t.subject == Some(Subject::Global { address }));
            return Some(Preview {
                change,
                tried: None,
            });
        }
        if let Some(s) = &self.split {
            let storage = s.local.storage.clone();
            let change = uses_of(&|t| {
                t.subject
                    == Some(Subject::Local {
                        storage: storage.clone(),
                    })
            });
            return Some(Preview {
                change,
                tried: None,
            });
        }
        if let Some(v) = &self.value {
            let index = v.index;
            let change = uses_of(&|t| t.value == Some(index));
            return Some(Preview {
                change,
                tried: None,
            });
        }
        let _ = atlas;
        None
    }

    /// The lines of the code shown marked now, by what (ATL-55.7): the current step's places,
    /// the lines the last edit changed, the lines the pending edit will change.
    pub fn marks(&self, atlas: &dyn Atlas, sel: &Selection) -> Marks {
        let (places, hint) = self.step_places(atlas, sel);
        let change = self
            .displayed(sel)
            .map(|f| self.changed_by_edit(&f))
            .unwrap_or_default();
        let will_change = self.preview(atlas).map(|p| p.change).unwrap_or_default();
        Marks {
            places,
            changed: change.code_lines(),
            will: will_change.code_lines(),
            change,
            will_change,
            hint,
        }
    }

    /// How many lines of the code the pending edit changes, in words (board `Local`).
    pub fn changes(&self, atlas: &dyn Atlas) -> Option<String> {
        let n = self.preview(atlas)?.change.code_lines().len();
        Some(if n == 1 {
            "1 line changes".to_string()
        } else {
            format!("{n} lines change")
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn code_box(
        &mut self,
        ui: &mut Ui,
        atlas: &dyn Atlas,
        sel: &Selection,
        function: &FunctionId,
        places: &[usize],
        changed: &CodeChange,
        preview: Option<&Preview>,
        room: f32,
        linked: &[usize],
    ) -> cv::CodeOutput {
        // A trial that moved the lines is drawn whole, without folds: its lines are not the C's.
        let moved = preview
            .and_then(|p| p.tried.as_ref())
            .is_some_and(|t| t.len() != self.line_count());
        let ats: Vec<RowAt> = if moved {
            let n = preview
                .and_then(|p| p.tried.as_ref())
                .map_or(0, |t| t.len());
            (0..n).map(|i| RowAt::Line(i, None)).collect()
        } else {
            self.row_ats()
        };
        let folds = if moved { Vec::new() } else { self.folds() };
        let read_only = self.read_only();
        let menu_at = self.menu.as_ref().map(|m| m.at.clone());
        // The line whose menu is open is marked as selected (board `Menus`).
        let line_menu = self.view_menu.as_ref().and_then(|m| m.line);
        let query = self.find.clone().filter(|q| !q.trim().is_empty());
        let matches = self.matches();
        let current = self.find_at.and_then(|k| matches.get(k)).copied();
        let range = self.range;
        let uses = self.uses.clone();
        let brace = self.brace(sel);
        let token = sel.token.clone().filter(|t| &t.function == function);
        // The rows: the code's, and the bar under a selection once the drag is over.
        let mut kinds: Vec<RowKind> = ats
            .iter()
            .map(|r| match r {
                RowAt::Fold(..) => RowKind::Fold,
                RowAt::Line(..) => RowKind::Line,
            })
            .collect();
        let bar_after = range.filter(|_| self.range_done).and_then(|r| {
            ats.iter()
                .rposition(|a| matches!(a, RowAt::Line(i, _) if *i <= r.to.0))
        });
        let mut rows = ats.clone();
        if let Some(k) = bar_after {
            kinds.insert(k + 1, RowKind::Bar);
            rows.insert(k + 1, RowAt::Fold(usize::MAX, false));
        }
        let scroll_row = self.scroll_to.take().and_then(|line| {
            rows.iter()
                .position(|r| matches!(r, RowAt::Line(i, _) if *i == line))
        });
        // The lines drawn: the trial's, else the C's as read, borrowed (the listing's are made
        // once a frame from its own).
        let listing: Vec<CodeLine>;
        let lines: &[CodeLine] = match (preview.and_then(|p| p.tried.as_ref()), self.view) {
            (Some(tried), _) => tried,
            (None, View::C) => self.shown().map_or(&[][..], |c| c.lines.as_slice()),
            (None, View::Listing) => {
                listing = self.lines();
                &listing
            }
        };
        let columns = lines
            .iter()
            .map(|l| {
                l.tokens
                    .iter()
                    .map(|t| t.text.chars().count())
                    .sum::<usize>()
            })
            .max()
            .unwrap_or(0);
        // One kind of change marked at a time, as the hint says one: the pending edit's, else the
        // last edit's; a line whose shape changed whole, a token on its own, orbatlas's own
        // comment apart.
        let (marked, whole) = match preview {
            Some(p) => (&p.change, Mark::WillChange),
            None => (changed, Mark::Changed),
        };
        let selected_lines = range.map(|r| r.lines()).unwrap_or(0);
        let id = view_id(self.instance, ("code", function, self.view == View::C));
        let mut dedented: Vec<(usize, CodeLine)> = Vec::new();
        for r in &rows {
            if let RowAt::Line(i, Some(by)) = r {
                if let Some(l) = lines.get(*i) {
                    dedented.push((*i, dedented_line(l, *by)));
                }
            }
        }
        let fold_labels: Vec<String> = folds.iter().map(|(f, _)| fold_words(f)).collect();
        let bar_text = format!(
            "{} selected",
            if selected_lines == 1 {
                "1 line".to_string()
            } else {
                format!("{selected_lines} lines")
            }
        );
        // Find's keys, under the code while it is open (board `CodePanel`).
        let footer = self.find.is_some().then_some(if self.find_library {
            crate::words::FIND_LIBRARY_NOTE
        } else {
            cv::FIND_NOTE
        });
        let out = cv::CodeView::new(id, &kinds, columns)
            .reader_scroll()
            .scroll_to(scroll_row)
            .max_height(Some(room))
            .footer(footer)
            .show(ui, |k| match rows[k] {
                RowAt::Fold(usize::MAX, _) => CodeRow::Bar {
                    text: bar_text.clone(),
                    buttons: if self.reader {
                        vec![COPY_SELECTION, IN_ASSEMBLY_BAR]
                    } else {
                        vec![COPY_SELECTION, CITE_SELECTION, IN_ASSEMBLY_BAR]
                    },
                },
                RowAt::Fold(f, folded) => CodeRow::Fold {
                    label: fold_labels[f].clone(),
                    folded,
                },
                RowAt::Line(i, by) => {
                    let line: &CodeLine = match by {
                        Some(_) => dedented
                            .iter()
                            .find(|(x, _)| *x == i)
                            .map(|(_, l)| l)
                            .unwrap_or(&lines[i]),
                        None => &lines[i],
                    };
                    let tokens = line
                        .tokens
                        .iter()
                        .enumerate()
                        .map(|(j, tok)| {
                            let here = |a: &Option<TokenAt>| {
                                a.as_ref().is_some_and(|a| a.line == i && a.token == j)
                            };
                            let look = if here(&menu_at) {
                                Look::Menu
                            } else if range.is_some_and(|r| r.holds((i, j))) {
                                Look::Range
                            } else if here(&token) {
                                Look::Selected
                            } else if brace.is_some_and(|m| {
                                [m.here, m.there]
                                    .iter()
                                    .any(|b| b.line == i && b.token == j)
                            }) {
                                Look::Brace
                            } else if current == Some((i, j)) {
                                Look::FoundCurrent
                            } else if query.as_deref().is_some_and(|q| finds(q, &tok.text)) {
                                Look::Found
                            } else if marked.token(i, j) {
                                Look::Changed
                            } else {
                                Look::Plain
                            };
                            CodeToken {
                                text: tok.text.as_str(),
                                ink: ink(tok, read_only),
                                look,
                                link: matches!(
                                    tok.subject,
                                    Some(
                                        Subject::Call { .. }
                                            | Subject::Type { .. }
                                            | Subject::Field { .. }
                                    )
                                ),
                            }
                        })
                        .collect();
                    let mark = if line_menu == Some(i)
                        || range.is_some_and(|r| r.from.0 <= i && i <= r.to.0)
                            && range.is_some_and(|r| r.lines() > 1 || self.range_done)
                    {
                        Mark::Selected
                    } else if linked.contains(&i) {
                        Mark::Linked
                    } else if marked.lines.contains(&i) {
                        whole
                    } else if marked.comments.contains(&i) {
                        Mark::Said
                    } else if current.is_some_and(|c| c.0 == i) {
                        // The line Find is on (board `CodePanel`).
                        Mark::Current
                    } else if places.contains(&i) {
                        Mark::Step
                    } else if uses.contains(&i) {
                        Mark::Uses
                    } else if token.as_ref().is_some_and(|t| t.line == i) {
                        Mark::Current
                    } else {
                        Mark::None
                    };
                    // Where the selected brace's other end is (board `CodePanel`).
                    let tag = brace
                        .filter(|m| m.here.line == i && m.there.line != i)
                        .map(|m| {
                            if m.there.line > i {
                                format!("closes on line {}", m.there.line + 1)
                            } else {
                                format!("opens on line {}", m.there.line + 1)
                            }
                        });
                    CodeRow::Line {
                        number: i + 1,
                        tokens,
                        mark,
                        tag,
                    }
                }
            });
        let _ = atlas;
        // The pointer's tokens, by the line of the C and the index.
        self.rects = out
            .rects
            .iter()
            .filter_map(|((k, j), r)| match rows.get(*k) {
                Some(RowAt::Line(i, _)) => Some(((*i, *j), *r)),
                _ => None,
            })
            .collect();
        self.selected_rect = token.as_ref().and_then(|t| {
            self.rects
                .iter()
                .find(|(p, _)| *p == (t.line, t.token))
                .map(|(_, r)| *r)
        });
        let line_of = |k: usize| match rows.get(k) {
            Some(RowAt::Line(i, _)) => Some(*i),
            _ => None,
        };
        if let Some(k) = out.toggled {
            if let Some(RowAt::Fold(f, _)) = rows.get(k) {
                if let Some((fold, _)) = folds.get(*f) {
                    self.actions.push(CodeAction::ToggleFold(fold.at));
                }
            }
        }
        if let Some(k) = out.tag {
            if let (Some(m), Some(_)) = (brace, line_of(k)) {
                self.actions.push(CodeAction::ScrollTo(m.there.line));
            }
        }
        if let Some(b) = out.bar {
            let first = range.map(|r| r.from.0);
            let b = if self.reader && b == 1 { 2 } else { b };
            let action = match b {
                0 => CodeAction::CopySelection,
                1 => match first.and_then(|l| self.line_of(function, l)) {
                    Some(l) => CodeAction::Cite(l),
                    None => CodeAction::CopySelection,
                },
                _ => match first.and_then(|l| self.line_of(function, l)?.address) {
                    Some(a) => CodeAction::InAssembly(a),
                    None => CodeAction::ScrollTo(first.unwrap_or(0)),
                },
            };
            self.actions.push(action);
        }
        // Map the rows' clicks back to the lines of the C; none while a trial that moved the
        // lines is drawn, whose lines are not the C's.
        if moved {
            return cv::CodeOutput {
                area: out.area,
                drawn: out.drawn.clone(),
                ..Default::default()
            };
        }
        let mut mapped = cv::CodeOutput {
            area: out.area,
            drawn: out.drawn.clone(),
            ..Default::default()
        };
        mapped.clicked = out.clicked.and_then(|(k, j)| Some((line_of(k)?, j)));
        mapped.secondary = out
            .secondary
            .and_then(|(k, j, p)| Some((line_of(k)?, j, p)));
        mapped.hovered = out.hovered.and_then(|(k, j, r)| Some((line_of(k)?, j, r)));
        mapped
    }

    /// The head after a call followed (board `CodePanel`): Back, its key, and the way here.
    fn head(&mut self, ui: &mut Ui, keys: &KeyMap, function: &FunctionId) {
        let crumbs: Vec<String> = self
            .back
            .iter()
            .map(|p| p.function.function.clone())
            .collect();
        let crumbs: Vec<&str> = crumbs.iter().map(String::as_str).collect();
        let here = match self.shown() {
            Some(s) if &s.function == function => s.name.clone(),
            _ => function.function.clone(),
        };
        // The key as it is pressed: egui names `[` OpenBracket where it is not ⌘'s.
        let key = keys
            .first_words(ui.ctx(), "go.back")
            .unwrap_or_default()
            .replace("OpenBracket", "[");
        if cv::CodeHead::new(&crumbs, &here)
            .key(&key)
            .back(!self.back.is_empty())
            .show(ui)
        {
            self.actions.push(CodeAction::Back);
        }
    }

    /// The banner after a call followed (board `CodePanel`): the step stays on the function worked
    /// on, the way back to it, and what is left of the function read.
    fn banner(&mut self, ui: &mut Ui, atlas: &dyn Atlas, sel: &Selection, function: &FunctionId) {
        let step = Self::step_shown(atlas, sel).map(|(_, _, words)| words);
        let named = sel.function.as_ref().map(|f| {
            atlas
                .steps(atlas.revision(), f)
                .ok()
                .map(|s| s.name)
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| f.function.clone())
        });
        let what = match (&step, &named) {
            (Some(s), Some(n)) => format!("{s} of {n}"),
            (None, Some(n)) => n.clone(),
            _ => "where you left it".into(),
        };
        // What the function read is: its library, its group, what is left of it.
        let this = atlas.steps(atlas.revision(), function).ok().map(|steps| {
            let left: Vec<atlas_api::Left> = steps
                .steps
                .iter()
                .filter(|s| s.state != StepState::Done)
                .map(|s| atlas_api::Left {
                    kind: s.kind.clone(),
                    position: s.position,
                    state: s.state,
                    console: false,
                })
                .collect();
            let mut words = format!("This function: {}", function.library);
            if !steps.group.is_empty() {
                words.push_str(&format!(" · {}", crate::words::group(&steps.group)));
            }
            words.push_str(&format!(" · {}", crate::words::left(&left)));
            words
        });
        if ui
            .add(Button::new("Open in floating window", ButtonKind::Secondary).small())
            .clicked()
        {
            self.actions.push(CodeAction::Float(function.clone(), None));
        }
        if self.reader {
            return;
        }
        match cv::FollowBanner::new(&what).this(this.as_deref()).show(ui) {
            Some(cv::FollowAction::BackToStep) => self.actions.push(CodeAction::BackToStep),
            Some(cv::FollowAction::WorkHere) => self.actions.push(CodeAction::WorkHere),
            None => {}
        }
    }

    fn find_bar(&mut self, ui: &mut Ui) {
        let matches = self.matches();
        let Some(q) = self.find.clone() else { return };
        let r = FindBar::new(
            view_id(self.instance, "find-bar"),
            matches.len(),
            self.find_at,
        )
        .focus(std::mem::take(&mut self.find_focus))
        .whole_library(self.find_library)
        .show(ui, &q);
        if let Some(a) = r {
            self.actions.push(CodeAction::Find(a));
        }
    }

    /// ATL-84: a call site of the Call sites clicked: its caller's C beside its assembly, at the
    /// call, as a call followed is (the step stays, Back returns); that one function is
    /// decompiled, once, when the code asks for it.
    pub fn open_at(&mut self, function: FunctionId, at: u64, sel: &mut Selection) {
        self.go(super::xref::Jump::Access { function, at }, sel);
        self.both = true;
    }

    /// ATL-59.10, ATL-59.12: a cross-reference clicked: its function's C shown, as a call
    /// followed is (the step stays), and the place in it once it is drawn ([`Self::land`]).
    fn go(&mut self, j: super::xref::Jump, sel: &mut Selection) {
        if self.displayed(sel).as_ref() != Some(j.function()) {
            sel.follow = Some(j.function().clone());
        }
        self.view = View::C;
        self.jump = Some(j);
    }

    /// The place a cross-reference goes to, once `c`, its function's C, is shown: the line of
    /// the access's instruction (else the first line after it), or the match, scrolled to.
    fn land(&mut self, c: &FunctionC, sel: &mut Selection) {
        let Some(j) = self.jump.as_ref().filter(|j| *j.function() == c.function) else {
            return;
        };
        match j.clone() {
            super::xref::Jump::Access { function, at } => {
                let line = c
                    .lines
                    .iter()
                    .position(|l| l.addresses.contains(&at))
                    .or_else(|| {
                        c.lines
                            .iter()
                            .enumerate()
                            .flat_map(|(i, l)| l.addresses.iter().map(move |a| (*a, i)))
                            .filter(|(a, _)| *a >= at)
                            .min()
                            .map(|(_, i)| i)
                    });
                if let Some(line) = line {
                    self.scroll_to = Some(line);
                    sel.token = Some(TokenAt {
                        function,
                        line,
                        token: 0,
                    });
                }
            }
            super::xref::Jump::Match { line, token, .. } => {
                self.scroll_to = Some(line);
                self.find_at = self.matches().iter().position(|m| *m == (line, token));
            }
        }
        self.jump = None;
    }

    /// A Find's action applied: the query typed, the next or the previous match, closed.
    fn find(&mut self, a: FindAction, sel: &mut Selection, atlas: &mut dyn Atlas) {
        // ATL-59.12: in the whole library, Enter searches it, on a thread of the job's own.
        let library = self.displayed(sel).map(|f| f.library);
        let ask = |q: &Option<String>| -> Option<FindAsk> {
            Some(FindAsk {
                library: library.clone()?,
                text: q
                    .clone()
                    .filter(|q| !q.trim().is_empty())?
                    .trim()
                    .to_string(),
            })
        };
        match &a {
            FindAction::Library(on) => {
                self.find_library = *on;
                if *on {
                    if let Some(ask) = ask(&self.find) {
                        self.library_find.start(atlas, ask);
                    }
                }
                return;
            }
            FindAction::Next | FindAction::Previous if self.find_library => {
                if let Some(ask) = ask(&self.find) {
                    self.library_find.start(atlas, ask);
                }
                return;
            }
            FindAction::Close => self.library_find.cancel(),
            _ => {}
        }
        match a {
            FindAction::Typed(q) => {
                self.find = Some(q);
                self.find_at = None;
                let m = self.matches();
                if !m.is_empty() {
                    self.find_at = Some(0);
                    self.scroll_to = Some(m[0].0);
                }
            }
            FindAction::Next | FindAction::Previous => {
                let m = self.matches();
                if m.is_empty() {
                    return;
                }
                let n = m.len();
                let k = match (self.find_at, a == FindAction::Next) {
                    (None, true) => 0,
                    (None, false) => n - 1,
                    (Some(k), true) => (k + 1) % n,
                    (Some(k), false) => (k + n - 1) % n,
                };
                self.find_at = Some(k);
                self.scroll_to = Some(m[k].0);
                let _ = sel;
            }
            FindAction::Close => {
                self.find = None;
                self.find_at = None;
            }
            FindAction::Library(_) => {}
        }
    }

    /// An action applied: what the view's pointer, menus, cards and banners asked.
    fn apply(
        &mut self,
        a: CodeAction,
        atlas: &mut dyn Atlas,
        sel: &mut Selection,
        ctx: &egui::Context,
        status: &mut Option<String>,
    ) {
        let rev = atlas.revision();
        if self.reader
            && matches!(
                &a,
                CodeAction::Take(..)
                    | CodeAction::ErrorName(..)
                    | CodeAction::FieldOf(..)
                    | CodeAction::WorkHere
                    | CodeAction::Cite(..)
                    | CodeAction::GoToStep(..)
                    | CodeAction::InConstants(..)
                    | CodeAction::NameValue(..)
                    | CodeAction::InModuleState(..)
            )
        {
            return;
        }
        match a {
            CodeAction::Float(function, at) => self.float_requests.push((function, at)),
            CodeAction::FloatFollow(at) => self.floating_follow = Some(at),
            CodeAction::PointerAccesses(target) => {
                self.pointer_accesses = Some(target);
                self.menu = None;
            }

            CodeAction::Select(at) => {
                sel.token = Some(at);
                self.range = None;
            }
            CodeAction::OpenMenu(token, pos) => {
                sel.token = Some(token.clone());
                self.card = None;
                self.hover = None;
                self.view_menu = None;
                self.menu = Some(Menu {
                    answer: self.menu_of(atlas, &token),
                    at: token,
                    pos: pos + egui::vec2(2.0, 4.0),
                    rect: None,
                    drawn: false,
                });
            }
            CodeAction::LineMenu(line, pos) => {
                let line = line.or_else(|| {
                    self.rects
                        .iter()
                        .find(|(_, r)| r.y_range().contains(pos.y))
                        .map(|((i, _), _)| *i)
                });
                self.card = None;
                self.view_menu = Some(ViewMenu {
                    pos: pos + egui::vec2(2.0, 4.0),
                    line,
                    rect: None,
                });
            }
            CodeAction::ToggleFold(at) => self.toggle_fold(at),
            CodeAction::Act(action, token) => self.act(action, token, rev, atlas, sel, ctx, status),
            CodeAction::ErrorName(edit) => {
                let edit = super::error_name::offered(atlas, *edit);
                let name = match &edit {
                    atlas_api::Edit::ErrorName { name, .. } => name.clone(),
                    _ => String::new(),
                };
                self.close_panels();
                self.error_name = Some(super::error_name::ErrorNameDialog {
                    edit,
                    against: rev,
                    name,
                    refusal: None,
                });
            }
            CodeAction::FieldOf(edit, _) => {
                if let Some(d) = super::field_of::FieldOfDialog::new(*edit, rev) {
                    self.close_panels();
                    self.field_of = Some(d);
                }
            }
            CodeAction::Take(edit, token) => {
                // Applied, the confirmation strip says what it did; refused, it is said here.
                if let Err(r) = atlas.command(Command {
                    against: rev,
                    edit: *edit,
                }) {
                    self.refuse_with(Some(token.clone()), Some(token.function.clone()), &r, true);
                }
            }
            CodeAction::Follow(at) => {
                if self.follow(at.clone(), atlas, sel) {
                    *status = Some(Refusal::Loading.to_string());
                    self.enqueue(Again::Follow(at), rev, sel);
                }
            }
            CodeAction::Back => self.go_back(sel),
            CodeAction::BackToStep => self.back_to_step(sel),
            CodeAction::WorkHere => self.work_here(sel),
            CodeAction::Cite(line) => {
                if line.address.is_none() {
                    self.refuse(
                        sel.token.clone(),
                        Some(line.function.clone()),
                        "This line prints no instruction: cite a line that does, or its line in the assembly.",
                        false,
                    );
                } else {
                    sel.line = Some(line.clone());
                    sel.cite = Some(line);
                    sel.show_steps = true;
                }
            }
            CodeAction::InAssembly(address) => {
                self.view = View::Listing;
                self.in_assembly = Some(address);
            }
            CodeAction::EveryCall(line, call) => {
                let name = self
                    .line(line)
                    .and_then(|l| l.calls.get(call))
                    .map(|c| c.name.clone());
                if let Some(name) = name {
                    let lines: Vec<usize> = self
                        .lines()
                        .iter()
                        .enumerate()
                        .filter(|(_, l)| l.calls.iter().any(|c| c.name == name))
                        .map(|(i, _)| i)
                        .collect();
                    *status = Some(format!("{name}: {} line(s)", lines.len()));
                    self.uses = lines;
                }
            }
            CodeAction::EveryUse(name) => {
                let lines: Vec<usize> = self
                    .lines()
                    .iter()
                    .enumerate()
                    .filter(|(_, l)| {
                        l.tokens
                            .iter()
                            .any(|t| t.kind == TokenKind::Parameter && t.text.trim() == name)
                    })
                    .map(|(i, _)| i)
                    .collect();
                *status = Some(format!("{name}: {} line(s)", lines.len()));
                self.uses = lines;
            }
            CodeAction::CopyText(text) => {
                self.put(ctx, text.clone());
                *status = Some(format!("copied {text:?}"));
            }
            CodeAction::InConstants(f, k) => self.open_constant = Some((f, k)),
            CodeAction::NameValue(a, v, bound) => self.name_value = Some((a, v, bound)),
            CodeAction::InModuleState(item) => self.open_state = Some(item),
            CodeAction::Touching(t) => {
                self.touching = Some(t);
                self.menu = None;
            }
            CodeAction::CopyLine(line) => {
                let line = line.or(sel.token.as_ref().map(|t| t.line));
                self.copy_extra(true, line, ctx, status);
            }
            CodeAction::CopyFunction => self.copy_extra(false, None, ctx, status),
            CodeAction::CopySelection => {
                if let Some(text) = self.selected_text() {
                    self.put(ctx, text.clone());
                    *status = Some(format!("copied {} characters", text.chars().count()));
                }
            }
            CodeAction::SelectAll => self.select_all(),
            CodeAction::GoToStep(i) => {
                sel.step = Some(i);
                sel.show_steps = true;
            }
            CodeAction::Find(f) => self.find(f, sel, atlas),
            CodeAction::ScrollTo(line) => self.scroll_to = Some(line),
        }
        // The assembly's line of an address, once it has answered.
        if let (Some(address), View::Listing) = (self.in_assembly, self.view) {
            if let Some((_, f, Ok(l))) = &self.listing {
                if let Some(i) = l.lines.iter().position(|x| x.address == Some(address)) {
                    self.scroll_to = Some(i);
                    sel.token = Some(TokenAt {
                        function: f.clone(),
                        line: i,
                        token: 0,
                    });
                    self.in_assembly = None;
                }
            }
        }
    }

    /// The token menu, drawn by the TokenMenu block: atlas-api's items in their groups, and the
    /// view's own (cite, every call, the line's and the function's copy).
    fn menu_ui(
        &mut self,
        ctx: &egui::Context,
        keys: &KeyMap,
        atlas: &dyn Atlas,
        sel: &Selection,
        c: &FunctionC,
    ) {
        let Some(menu) = &self.menu else { return };
        let token = menu.at.clone();
        let was_drawn = menu.drawn;
        let tok = self
            .c
            .as_ref()
            .and_then(|(_, _, a)| a.as_ref().ok())
            .filter(|_| self.view == View::C)
            .and_then(|c| c.lines.get(token.line)?.tokens.get(token.token).cloned())
            .or_else(|| {
                // The listing's.
                match &self.listing {
                    Some((_, _, Ok(l))) if self.view == View::Listing => l
                        .lines
                        .get(token.line)?
                        .line
                        .tokens
                        .get(token.token)
                        .cloned(),
                    _ => None,
                }
            });
        let line = match self.view {
            View::C => c.lines.get(token.line).cloned(),
            View::Listing => None,
        };
        let read_only = self.reader || c.banner.is_some();
        let words_of = |k: Option<String>| k;
        // Each item of each group, and what it does.
        let mut picks: Vec<Vec<Pick>> = vec![Vec::new(); 4];
        let mut labels: Vec<Vec<Words>> = vec![Vec::new(); 4];
        let slot = |g: Group| Group::ORDER.iter().position(|x| *x == g).unwrap_or(1);
        let mut push = |g: Group,
                        pick: Pick,
                        label: String,
                        detail: String,
                        hint: Option<String>,
                        proposal: bool,
                        disabled: Option<String>| {
            let k = slot(g);
            picks[k].push(pick);
            labels[k].push((label, detail, hint, proposal, disabled));
        };
        let answer = self
            .menu
            .as_ref()
            .map(|m| m.answer.clone())
            .unwrap_or(Err(Refusal::Loading));
        let (title, aside_badge, aside_words, about, empty) = match &answer {
            Ok(m) => {
                let first_take = m.items.iter().position(|i| i.action == Action::Take);
                for (k, item) in m.items.iter().enumerate() {
                    if self.reader
                        && !matches!(
                            item.action,
                            Action::Follow | Action::Card | Action::Uses | Action::Copy
                        )
                    {
                        continue;
                    }
                    let (label, hint) = menu_words(item, tok.as_ref(), m.kind);
                    let hint = hint
                        .or_else(|| words_of(keys.words(ctx, action_command(item.action))))
                        .filter(|_| item.action != Action::Take);
                    let proposal = Some(k) == first_take;
                    let hint = if proposal {
                        Some("proposed · Enter".to_string())
                    } else {
                        hint
                    };
                    push(
                        item.group,
                        Pick::Item(k),
                        label,
                        crate::words::plain(&menu_detail(item)),
                        hint,
                        proposal,
                        item.disabled.as_ref().map(|d| crate::words::plain(d)),
                    );
                }
                let title = if m.title.is_empty() {
                    m.head.split(" · ").next().unwrap_or_default().to_string()
                } else {
                    m.title.clone()
                };
                let what = m
                    .head
                    .split_once(" · ")
                    .map(|(_, w)| crate::words::plain(w))
                    .unwrap_or_default();
                (title, m.destination, what, m.about.clone(), None)
            }
            Err(r) => (
                tok.as_ref()
                    .map_or(String::new(), |t| t.text.trim().to_string()),
                None,
                String::new(),
                String::new(),
                Some(crate::words::refusal(r)),
            ),
        };
        // The view's own items (board `Menus`).
        // An argument of the function worked on: every use of it, its name copied.
        let argument = self.view == View::C
            && tok
                .as_ref()
                .is_some_and(|t| t.kind == TokenKind::Parameter && t.subject.is_none())
            && self.named.as_ref() == Some(&token.function);
        if let (true, Some(tok)) = (argument, &tok) {
            let name = tok.text.trim().to_string();
            let n = self
                .lines()
                .iter()
                .filter(|l| {
                    l.tokens
                        .iter()
                        .any(|t| t.kind == TokenKind::Parameter && t.text.trim() == name)
                })
                .count();
            let lines = if n == 1 {
                "1 line".to_string()
            } else {
                format!("{n} lines")
            };
            push(
                Group::Go,
                Pick::Do(Box::new(CodeAction::EveryUse(name.clone()))),
                "Show every use".into(),
                String::new(),
                Some(lines),
                false,
                None,
            );
            push(
                Group::Copy,
                Pick::Do(Box::new(CodeAction::CopyText(name))),
                "Copy the name".into(),
                String::new(),
                keys.words(ctx, "edit.copy"),
                false,
                None,
            );
        }
        if let (Some(tok), Some(line)) = (&tok, &line) {
            if let Some(Subject::Call { call }) = tok.subject {
                push(
                    Group::Go,
                    Pick::Do(Box::new(CodeAction::EveryCall(token.line, call))),
                    EVERY_CALL.into(),
                    String::new(),
                    Some("in this function".into()),
                    false,
                    None,
                );
                // Read only or not: a reading names the image the line is read in (a library
                // nothing measures, another library followed into, a caller corpus's,
                // `LineAt::image`), as the assembly's menu does; only naming is off there.
                if let Some(l) = self.line_of(&token.function, token.line) {
                    let why = l
                        .address
                        .is_none()
                        .then(|| "this line prints no instruction".to_string());
                    push(
                        Group::Use,
                        Pick::Do(Box::new(CodeAction::Cite(l))),
                        CITE_CALL.into(),
                        "recorded as a call site you read".into(),
                        None,
                        false,
                        why,
                    );
                }
            }
            if tok.kind == TokenKind::Constant {
                if !read_only {
                    if let Some(edit) = super::error_name::returned(atlas, c, &token) {
                        push(
                            Group::Name,
                            Pick::Do(Box::new(CodeAction::ErrorName(Box::new(edit)))),
                            "Name this error…".into(),
                            "A name backed by this line of the C".into(),
                            None,
                            false,
                            None,
                        );
                    }
                }
                if let Some((call, k)) = argument_at(line, token.token) {
                    if let Some(target) = line.calls.get(call).and_then(|x| x.target.clone()) {
                        if target.library == token.function.library {
                            // ATL-55.9 (board `Menus`): the value read as the name its family
                            // proposes, or given a name of one's own.
                            let argument = (target.clone(), k);
                            let rev = atlas.revision();
                            let value = super::family_panel::parse_value(tok.text.trim());
                            if let (Some(v), Ok(d)) =
                                (value, atlas.constant_argument(rev, &argument))
                            {
                                let bound = d.row.set.is_some();
                                let from = d.make.from.clone().filter(|_| !bound);
                                let yielded = from.as_ref().and_then(|f| {
                                    atlas
                                        .constant_family(rev, &target.library, f, Some(&argument))
                                        .ok()
                                });
                                let named = yielded.as_ref().and_then(|y| {
                                    y.members
                                        .iter()
                                        .find(|(m, _, _)| *m == v)
                                        .map(|(_, n, _)| n.clone())
                                });
                                let edit = super::constants::names_edit(&d, yielded.as_ref());
                                if let (Some(name), Some(edit), Some(f)) = (named, edit, &from) {
                                    push(
                                        Group::Name,
                                        Pick::Do(Box::new(CodeAction::Take(
                                            Box::new(edit),
                                            token.clone(),
                                        ))),
                                        format!("{READ_AS} {name}"),
                                        format!("{}* from FreeBSD's {}", f.prefix, f.header),
                                        Some("proposed · Enter".into()),
                                        true,
                                        None,
                                    );
                                }
                                push(
                                    Group::Name,
                                    Pick::Do(Box::new(CodeAction::NameValue(
                                        argument.clone(),
                                        v,
                                        bound,
                                    ))),
                                    NAME_VALUE.into(),
                                    "it becomes a #define in the header".into(),
                                    None,
                                    false,
                                    None,
                                );
                            }
                            push(
                                Group::Go,
                                Pick::Do(Box::new(CodeAction::InConstants(target, k))),
                                IN_CONSTANTS.into(),
                                String::new(),
                                None,
                                false,
                                None,
                            );
                        }
                    }
                }
            }
        }
        if matches!(
            tok.as_ref().and_then(|t| t.subject.as_ref()),
            Some(Subject::Global { .. } | Subject::Field { .. })
        ) {
            match atlas.pointer_targets(atlas.revision(), self.view, &token) {
                Ok(targets) if !targets.is_empty() => {
                    for target in targets {
                        let label = format!("Every access through {} {:+#x}", target.name, target.offset);
                        push(Group::Go, Pick::Do(Box::new(CodeAction::PointerAccesses(target))), label,
                            "Follows this global's loads in every function".into(), None, false, None);
                    }
                }
                answer => push(Group::Go, Pick::Do(Box::new(CodeAction::CopyText(String::new()))),
                    "Every access through a global pointer".into(), String::new(), None, false,
                    Some(match answer {
                        Err(Refusal::Loading) => "Finding originating globals…".into(),
                        Err(r) => crate::words::refusal(&r),
                        Ok(_) => "No originating global load can be traced to this dereference's instructions. Argument pointers, computed addresses and stack spills are not followed.".into(),
                    })),
            }
        }
        if matches!(
            tok.as_ref().and_then(|t| t.subject.as_ref()),
            Some(Subject::Call { .. })
        ) {
            let call = match tok.as_ref().and_then(|t| t.subject.as_ref()) {
                Some(Subject::Call { call }) => *call,
                _ => 0,
            };
            push(
                Group::Go,
                Pick::Do(Box::new(CodeAction::FloatFollow(CallAt {
                    function: token.function.clone(),
                    line: token.line,
                    call,
                }))),
                "Follow in floating window".into(),
                String::new(),
                None,
                false,
                None,
            );
        }
        push(
            Group::Go,
            Pick::Do(Box::new(CodeAction::Float(
                token.function.clone(),
                line.as_ref().and_then(|l| l.addresses.first().copied()),
            ))),
            "Open in floating window".into(),
            String::new(),
            None,
            false,
            None,
        );
        // ATL-55.9 (board `Menus`): a global opened in Module state, where it is part of what
        // Module state lists, and the functions that touch it.
        if let Some(Subject::Global { address }) = tok.as_ref().and_then(|t| t.subject.clone()) {
            let rev = atlas.revision();
            let library = &token.function.library;
            let named = atlas
                .image_structures(rev, &token.function)
                .ok()
                .and_then(|s| {
                    s.globals
                        .iter()
                        .find(|g| {
                            address >= g.at && address < g.at + (g.size * g.count.max(1)).max(1)
                        })
                        .map(|g| g.at)
                });
            let range = atlas.module_state(rev, library).ok().and_then(|r| {
                r.into_iter()
                    .find(|r| address >= r.start && address < r.end)
            });
            let item = named.map(super::module_state::Item::Global).or_else(|| {
                range
                    .as_ref()
                    .map(|r| super::module_state::Item::Range(r.start, r.end))
            });
            let why = item
                .is_none()
                .then(|| "Module state lists nothing at this address".to_string());
            push(
                Group::Go,
                Pick::Do(Box::new(CodeAction::InModuleState(
                    item.clone()
                        .unwrap_or(super::module_state::Item::Global(address)),
                ))),
                IN_MODULE_STATE.into(),
                String::new(),
                None,
                false,
                why,
            );
            // ATL-59.10: the functions that touch it, listed in the floating panel.
            let touching = atlas.touches(rev, library, address);
            let functions = touching.as_ref().ok().map(|t| t.functions.len());
            let name = tok
                .as_ref()
                .map(|t| t.text.trim().to_string())
                .unwrap_or_else(|| format!("{address:#x}"));
            push(
                Group::Go,
                Pick::Do(Box::new(CodeAction::Touching(super::xref::Touching {
                    library: library.clone(),
                    address,
                    name,
                }))),
                EVERY_TOUCH.into(),
                String::new(),
                functions.filter(|n| *n > 0).map(|n| n.to_string()),
                false,
                match &touching {
                    Ok(t) if t.functions.is_empty() => Some(crate::words::NO_TOUCH.to_string()),
                    Ok(_) | Err(Refusal::Loading) => None,
                    Err(r) => Some(crate::words::refusal(r)),
                },
            );
        }
        push(
            Group::Copy,
            Pick::Do(Box::new(CodeAction::CopyLine(Some(token.line)))),
            COPY_LINE.into(),
            String::new(),
            None,
            false,
            None,
        );
        if !argument
            && !matches!(
                tok.as_ref().and_then(|t| t.subject.as_ref()),
                Some(Subject::Global { .. })
            )
        {
            push(
                Group::Copy,
                Pick::Do(Box::new(CodeAction::CopyFunction)),
                COPY_FUNCTION.into(),
                String::new(),
                None,
                false,
                None,
            );
        }
        // Each group in the boards' order: the proposal first, Follow before its card.
        let rank = |p: &Pick| -> u8 {
            match p {
                Pick::Item(k) => match answer
                    .as_ref()
                    .ok()
                    .and_then(|m| m.items.get(*k))
                    .map(|i| i.action)
                {
                    Some(Action::Take) => 0,
                    Some(Action::Customize | Action::Global) => 1,
                    Some(Action::FieldOf) => 2,
                    Some(Action::Name) => 2,
                    Some(Action::Value) => 3,
                    Some(Action::Split | Action::SplitHere) => 4,
                    Some(Action::Follow) => 0,
                    Some(Action::Card) => 1,
                    Some(Action::Uses) => 3,
                    Some(Action::Copy) => 0,
                    None => 9,
                },
                Pick::Do(a) => match **a {
                    CodeAction::EveryCall(..) => 2,
                    CodeAction::InConstants(..) => 4,
                    CodeAction::Take(..) => 0,
                    CodeAction::NameValue(..) => 1,
                    CodeAction::InModuleState(_) => 4,
                    CodeAction::EveryUse(_) => 3,
                    CodeAction::CopyText(_) => 0,
                    CodeAction::CopyLine(_) => 1,
                    CodeAction::CopyFunction => 2,
                    _ => 5,
                },
            }
        };
        for g in 0..4 {
            let mut both: Vec<(Pick, _)> = picks[g].drain(..).zip(labels[g].drain(..)).collect();
            if self.reader {
                both.retain(|(p, _)| !matches!(p, Pick::Do(a) if matches!(**a,
                    CodeAction::Cite(..) | CodeAction::Take(..) | CodeAction::FieldOf(..) | CodeAction::GoToStep(..) |
                    CodeAction::InConstants(..) | CodeAction::NameValue(..) | CodeAction::InModuleState(..))));
            }
            both.sort_by_key(|(p, _)| rank(p));
            for (p, l) in both {
                picks[g].push(p);
                labels[g].push(l);
            }
        }
        // A number: its value in decimal beside it (board `Menus`).
        let value = tok
            .as_ref()
            .filter(|t| t.kind == TokenKind::Constant)
            .and_then(|t| decimal(&t.text));
        let note = read_only.then_some(NAMING_OFF);
        let aside = match (aside_badge, read_only) {
            (Some(d), false) => {
                let words = match d {
                    Destination::Header => "a name here goes to the header",
                    Destination::Reading => "a name here is for reading only",
                };
                MenuAside::Badge(destination(d), words)
            }
            _ if !aside_words.is_empty() && !read_only => MenuAside::Words(&aside_words),
            _ => MenuAside::None,
        };
        let groups: Vec<MenuGroup<'_>> = Group::ORDER
            .iter()
            .enumerate()
            .map(|(k, g)| MenuGroup {
                title: group_title(*g),
                items: labels[k]
                    .iter()
                    .map(|(l, d, h, p, why)| {
                        Item::new(l)
                            .detail(d)
                            .hint(h.as_deref())
                            .proposal(*p)
                            .disabled(why.as_deref())
                    })
                    .collect(),
            })
            .collect();
        let value_words = value.map(|v| format!("= {v}"));
        let pos = self.menu.as_ref().map_or(Pos2::ZERO, |m| m.pos);
        let last = self.menu.as_ref().and_then(|m| m.rect);
        let pos = placed(ctx, pos, last);
        let mut chosen = None;
        let r = egui::Area::new(view_id(self.instance, "token-menu"))
            .order(egui::Order::Foreground)
            .constrain(false)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                let mut block = MenuBlock::new(&title)
                    .value(value_words.as_deref())
                    .aside(aside)
                    .about(Some(about.as_str()).filter(|_| !read_only))
                    .note(note)
                    .groups(groups);
                if let Some(e) = &empty {
                    block = block.empty(e);
                } else {
                    block = block.empty("nothing to do here");
                }
                chosen = block.show(ui);
            });
        if let Some(menu) = &mut self.menu {
            menu.rect = Some(r.response.rect);
            menu.drawn = true;
        }
        let _ = sel;
        // Enter accepts the proposal, where the menu has one (board `Menus`); not the Enter that
        // opened it.
        let enter = was_drawn && ctx.input(|i| i.key_pressed(egui::Key::Enter));
        if chosen.is_none() && enter {
            let drawn: Vec<usize> = (0..4).filter(|k| !picks[*k].is_empty()).collect();
            let take = |p: &Pick| match (p, &answer) {
                (Pick::Item(k), Ok(m)) => m.items.get(*k).is_some_and(|i| i.action == Action::Take),
                _ => false,
            };
            chosen = drawn.iter().enumerate().find_map(|(g, k)| {
                picks[*k]
                    .iter()
                    .position(take)
                    .map(|item| crate::blocks::Chosen { group: g, item })
            });
        }
        let Some(ch) = chosen else { return };
        // The groups the block drew are those with items, in order.
        let drawn: Vec<usize> = (0..4).filter(|k| !picks[*k].is_empty()).collect();
        let Some(pick) = drawn
            .get(ch.group)
            .and_then(|k| picks[*k].get(ch.item))
            .cloned()
        else {
            return;
        };
        self.menu = None;
        match pick {
            Pick::Item(k) => {
                let Ok(m) = &answer else { return };
                let Some(item) = m.items.get(k) else { return };
                match (item.action, &item.edit) {
                    // ATL-29: a Take makes its item's own edit, one click one edit.
                    (Action::Take, Some(edit)) => self
                        .actions
                        .push(CodeAction::Take(Box::new(edit.clone()), token)),
                    (Action::FieldOf, Some(edit)) => self
                        .actions
                        .push(CodeAction::FieldOf(Box::new(edit.clone()), token)),
                    (action, _) => self.actions.push(CodeAction::Act(action, token)),
                }
            }
            Pick::Do(a) => self.actions.push(*a),
        }
        let _ = atlas;
    }

    /// The menu of a line, or of the text selected, opened by a right click away from a token
    /// (board `Menus`): cite it for the current step, find it in the assembly, copy it.
    fn view_menu_ui(
        &mut self,
        ctx: &egui::Context,
        keys: &KeyMap,
        atlas: &dyn Atlas,
        sel: &Selection,
        function: &FunctionId,
    ) {
        let Some(vm) = &self.view_menu else {
            return;
        };
        let line = vm.line;
        let pos = vm.pos;
        let at = line.and_then(|l| self.line_of(function, l));
        let mut picks: Vec<Vec<CodeAction>> = vec![Vec::new(); 4];
        let mut labels: Vec<Vec<LineWords>> = vec![Vec::new(); 4];
        // What it is cited for: the step the card shows (board `Menus`).
        let cited = match Self::step_shown(atlas, sel) {
            Some((_, _, words)) => format!("{words} · recorded as code you read"),
            None => "recorded as code you read".to_string(),
        };
        if let Some(l) = &at {
            // Read only or not, as the assembly's menu: the line is cited in the image it is read
            // in (`LineAt::image`), a library nothing measures, another library followed into,
            // or a caller corpus's (ATL-84).
            if !self.reader && self.view == View::C {
                let why = l
                    .address
                    .is_none()
                    .then(|| "this line prints no instruction".to_string());
                picks[2].push(CodeAction::Cite(l.clone()));
                labels[2].push((CITE_LINE.into(), cited.clone(), None, why));
            }
            if self.view == View::C {
                let why = l
                    .address
                    .is_none()
                    .then(|| "this line prints no instruction".to_string());
                picks[1].push(CodeAction::InAssembly(l.address.unwrap_or(0)));
                labels[1].push((IN_ASSEMBLY.into(), String::new(), None, why));
            }
        }
        if self.range.is_some() {
            picks[3].push(CodeAction::CopySelection);
            labels[3].push((
                COPY_SELECTION.into(),
                "the text selected".into(),
                keys.words(ctx, "edit.copy"),
                None,
            ));
        }
        if line.is_some() {
            picks[3].push(CodeAction::CopyLine(line));
            labels[3].push((
                COPY_LINE.into(),
                String::new(),
                self.range
                    .is_none()
                    .then(|| keys.words(ctx, "edit.copy"))
                    .flatten(),
                None,
            ));
        }
        picks[3].push(CodeAction::CopyFunction);
        labels[3].push((COPY_FUNCTION.into(), String::new(), None, None));
        picks[3].push(CodeAction::SelectAll);
        labels[3].push((
            SELECT_ALL.into(),
            String::new(),
            keys.words(ctx, "edit.select-all"),
            None,
        ));
        let title = match (line, self.view) {
            (Some(l), _) => format!("line {}", l + 1),
            (None, View::C) => "the C".to_string(),
            (None, View::Listing) => "the assembly".to_string(),
        };
        let place = at
            .as_ref()
            .and_then(|l| l.address.map(|a| format!("{} {a:#x}", function.library)));
        // A line's menu leads with what it is used for (board `Menus`): Use, Go, Copy.
        let order = [2usize, 1, 3, 0];
        let groups: Vec<MenuGroup<'_>> = order
            .iter()
            .map(|&k| MenuGroup {
                title: group_title(Group::ORDER[k]),
                items: labels[k]
                    .iter()
                    .map(|(l, d, h, why)| {
                        Item::new(l)
                            .detail(d)
                            .hint(h.as_deref())
                            .disabled(why.as_deref())
                    })
                    .collect(),
            })
            .collect();
        let last = self.view_menu.as_ref().and_then(|m| m.rect);
        let pos = placed(ctx, pos, last);
        let mut chosen = None;
        let r = egui::Area::new(view_id(self.instance, "view-menu"))
            .order(egui::Order::Foreground)
            .constrain(false)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                chosen = MenuBlock::new(&title)
                    .aside(match &place {
                        Some(p) => MenuAside::Words(p),
                        None => MenuAside::None,
                    })
                    .groups(groups)
                    .show(ui);
            });
        if let Some(vm) = &mut self.view_menu {
            vm.rect = Some(r.response.rect);
        }
        let Some(ch) = chosen else { return };
        let drawn: Vec<usize> = order
            .into_iter()
            .filter(|k| !picks[*k].is_empty())
            .collect();
        if let Some(a) = drawn
            .get(ch.group)
            .and_then(|k| picks[*k].get(ch.item))
            .cloned()
        {
            self.view_menu = None;
            self.actions.push(a);
        }
    }

    /// The card of what the pointer rests on (`hovered`), opened after it rests there, `(now,
    /// rev)`: a call's, followed when clicked; a type's, whose links open the type they name.
    #[allow(clippy::too_many_arguments)]
    fn card_ui(
        &mut self,
        ui: &Ui,
        ctx: &egui::Context,
        hovered: Option<(Rest, Rect)>,
        (now, rev): (f64, Revision),
        atlas: &mut dyn Atlas,
        sel: &mut Selection,
        function: &FunctionId,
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
        let call_args = match self.card.as_ref().map(|c| &c.at) {
            Some(Rest::Call(at)) => self
                .line(at.line)
                .map(|l| call_arguments(l, at.call))
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        // ATL-59.11 (board `Menus`): what is known of a function with no name yet says whether
        // a call site of its library calls it directly, from its facts once they are read.
        let callee_direct = match self.card.as_ref().map(|c| &c.answer) {
            Some(Answer::Call(Ok(c))) => c
                .callee
                .as_ref()
                .filter(|id| unexported(id).is_some())
                .and_then(|id| atlas.summary(rev, id).ok())
                .and_then(|s| s.direct),
            _ => None,
        };
        if let Some(card) = &mut self.card {
            card.shown = card.pos;
            let mut action = None;
            // Over the call, its bottom 6 points above the call's top: the area's own pivot, so
            // it is placed by its size from its first frame on and never covers the call.
            let r = egui::Area::new(view_id(
                self.instance,
                match card.answer {
                    Answer::Internal(_) => "internal-card",
                    Answer::Call(_) => "call-card",
                    Answer::Type(_) => "type-card",
                },
            ))
            .order(egui::Order::Foreground)
            .pivot(card.pivot)
            .fixed_pos(card.shown)
            .interactable(true)
            .show(ctx, |ui| match (&card.answer, &card.at) {
                (Answer::Internal(answer), Rest::Internal(_)) => match answer {
                    Ok(i) => {
                        let name = i
                            .name
                            .clone()
                            .unwrap_or_else(|| format!("fn_{:x}", i.address));
                        let text = i.description.as_ref().map(|d| d.text.as_str());
                        let source = i.description.as_ref().map(|d| {
                            d.sources
                                .iter()
                                .map(|s| s.text.as_str())
                                .collect::<Vec<_>>()
                                .join(" · ")
                        });
                        HoverCard::new(&i.function.library)
                            .title(vec![(&name, CardInk::Name)])
                            .about(text)
                            .source(source.as_deref().map(|s| (SourceKind::You, s)))
                            .footer("F2: name it · move away: close")
                            .show(ui);
                    }
                    Err(r) => {
                        crate::views::unread(ui, r);
                    }
                },
                (Answer::Call(answer), Rest::Call(_)) => {
                    action = call_card(ui, answer, &call_args, function, callee_direct);
                }
                (Answer::Type(answer), Rest::Type { field, .. }) => {
                    action = type_card(ui, answer, field.as_ref(), &function.library);
                }
                _ => {}
            });
            card.rect = Some(r.response.rect);
            match (&card.answer, &card.at, action) {
                (Answer::Call(Ok(c)), Rest::Call(at), Some(HoverAction::Click))
                    if c.followable && c.callee.is_some() =>
                {
                    follow_card = Some(at.clone());
                }
                (Answer::Type(Ok(c)), Rest::Type { .. }, Some(HoverAction::Click))
                    if !self.reader =>
                {
                    // ATL-42: a structure the Structures view edits, opened there.
                    if let Some(kind) = crate::components::type_card::editable(c) {
                        match kind {
                            crate::StructureKind::Image => sel.edit_image_structure(&c.name),
                            crate::StructureKind::Api => sel.edit_api_structure(&c.name),
                        }
                        edited = true;
                    }
                }
                (Answer::Type(Ok(c)), Rest::Type { at, .. }, Some(HoverAction::Row(k))) => {
                    if let Some(name) = type_link_of(c, k) {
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
            self.actions.push(CodeAction::Follow(at));
        }
    }

    /// The panels the token menu opens (Rename or retype, Name only this value, Split, Name it,
    /// Name this function), drawn in `ui`, the floating panel (owner, 2026-10-15): none is a modal
    /// window. The line selected in the code is what their source forms take.
    pub fn panel(&mut self, ui: &mut Ui, t: &Tokens, atlas: &mut dyn Atlas, sel: &mut Selection) {
        // Name this function scrolls in its own panel; an EditPanel longer than the column
        // scrolls in it.
        if self.label.is_some() {
            let line = self.line_at(sel);
            if let Some(label) = &mut self.label {
                match label.ui(ui, atlas, line.as_ref()) {
                    Outcome::Open | Outcome::SplitAll => {}
                    Outcome::Close | Outcome::Applied(_) => self.label = None,
                }
            }
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("edit-panel")
            .auto_shrink([false, false])
            .show(ui, |ui| self.panels(ui, t, atlas, sel));
    }

    fn panels(&mut self, ui: &mut Ui, t: &Tokens, atlas: &mut dyn Atlas, sel: &mut Selection) {
        if let Some(target) = self.pointer_accesses.clone() {
            ui.label(format!(
                "Every access through {} {:+#x}",
                target.name, target.offset
            ));
            ui.label("Instruction walk: register copies and direct branches; computed/indexed addresses, stack spills and indirect jumps are not followed.");
            match atlas.pointer_accesses(atlas.revision(), &target) {
                Ok(rows) => {
                    if rows.is_empty() {
                        ui.label("No pointer access at this offset.");
                    }
                    for row in rows {
                        let label = format!(
                            "{} · {:#x} · {} · {} bytes",
                            row.name,
                            row.at,
                            crate::words::touch_kind(&row.kind),
                            row.width
                        );
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add(Button::new(&label, ButtonKind::Secondary).small())
                                .clicked()
                            {
                                self.go(
                                    super::xref::Jump::Access {
                                        function: row.function.clone(),
                                        at: row.at,
                                    },
                                    sel,
                                );
                            }
                            if ui
                                .add(
                                    Button::new("Open in floating window", ButtonKind::Secondary)
                                        .small(),
                                )
                                .clicked()
                            {
                                self.float_requests
                                    .push((row.function.clone(), Some(row.at)));
                            }
                        });
                    }
                }
                Err(r) => {
                    ui.label(crate::words::refusal(&r));
                }
            }
            if ui
                .add(Button::new("Close access list", ButtonKind::Secondary).small())
                .clicked()
            {
                self.pointer_accesses = None;
            }
            return;
        }
        // ATL-59.10: every function that touches a global.
        if let Some(touching) = &self.touching {
            match touching.ui(ui, &*atlas) {
                super::xref::TouchingOut::Open => {}
                super::xref::TouchingOut::Close => self.touching = None,
                super::xref::TouchingOut::Jump(j) => self.go(j, sel),
            }
            return;
        }
        let line = self.line_at(sel);
        let line = line.as_ref();
        let changes = self.changes(atlas);
        let changes = changes.as_deref();
        if let Some(customize) = &mut self.customize {
            match customize.ui(ui, atlas, line, changes) {
                Outcome::Open | Outcome::SplitAll => {}
                Outcome::Close => self.customize = None,
                Outcome::Applied(_) => self.customize = None,
            }
        }
        if let Some(value) = &mut self.value {
            match value.ui(ui, atlas, line, changes) {
                Outcome::Open => {}
                Outcome::Close => self.value = None,
                Outcome::Applied(_) => self.value = None,
                // The split of its variable, in its place.
                Outcome::SplitAll => {
                    let local = LocalId {
                        function: value.function.clone(),
                        storage: value.form.local.storage.clone(),
                    };
                    self.value = None;
                    self.split = Some(SplitView::new(local));
                }
            }
        }
        // ATL-49: the split panel, of the function shown only.
        let shown = self.displayed(sel);
        if self
            .split
            .as_ref()
            .is_some_and(|s| shown.as_ref() != Some(&s.local.function))
        {
            self.split = None;
        }
        let rev = atlas.revision();
        if let Some(split) = &mut self.split {
            match split.ui(ui, t, atlas, rev, line, changes) {
                Done::None => {}
                Done::Closed => self.split = None,
                Done::Applied(_) => self.split = None,
            }
        }
        let mut edit_structure = None;
        if let Some(global) = &mut self.global {
            match global.ui(ui, atlas, line, changes) {
                Outcome::Open | Outcome::SplitAll => {}
                Outcome::Close => {
                    edit_structure = global.edit_structure.take();
                    self.global = None;
                }
                Outcome::Applied(_) => self.global = None,
            }
        }
        if let Some(d) = &mut self.error_name {
            match d.ui(ui, atlas) {
                Outcome::Open | Outcome::SplitAll => {}
                Outcome::Close | Outcome::Applied(_) => self.error_name = None,
            }
            return;
        }
        if let Some(d) = &mut self.field_of {
            match d.ui(ui, atlas) {
                Outcome::Open | Outcome::SplitAll => {}
                Outcome::Close | Outcome::Applied(_) => self.field_of = None,
            }
        }
        // ATL-42: the panel's Edit the structure: the Structures view at it.
        if let Some(name) = edit_structure {
            sel.edit_image_structure(&name);
        }
        if let Some(label) = &mut self.label {
            match label.ui(ui, atlas, line) {
                Outcome::Open | Outcome::SplitAll => {}
                Outcome::Close => self.label = None,
                Outcome::Applied(_) => self.label = None,
            }
        }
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
        let shown = self.displayed(sel);
        let moved = r.function.is_some() && r.function != shown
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
        egui::Area::new(view_id(self.instance, "token-refusal"))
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
                        self.range_done = false;
                    }
                }
            }
            if !down {
                if self.anchor.is_some() && self.range.is_some() {
                    self.range_done = true;
                }
                self.anchor = None;
            }
        }
        pos
    }

    /// Copy the line (`line`, or the selected one) or the function: the text as shown.
    fn copy_extra(
        &mut self,
        is_line: bool,
        line: Option<usize>,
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
        let name = self.shown().map_or(String::new(), |c| c.name.clone());
        *status = Some(if is_line {
            format!("copied line {}", line.unwrap_or(0) + 1)
        } else {
            format!("copied {name}, {} lines", shown.len())
        });
    }

    /// The answer of the card of `at`, in the reading `view`.
    fn answer_of(view: View, at: &Rest, rev: Revision, atlas: &dyn Atlas) -> Answer {
        match at {
            Rest::Internal(function) => Answer::Internal(atlas.internal(rev, function)),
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
        if self.reader
            && !matches!(
                action,
                Action::Follow | Action::Card | Action::Uses | Action::Copy
            )
        {
            return;
        }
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
        let close_panels = |v: &mut CodeView| {
            v.customize = None;
            v.value = None;
            v.split = None;
            v.global = None;
            v.label = None;
        };
        match (action, &tok.subject) {
            (Action::Customize, Some(Subject::Local { storage })) => {
                // ATL-38: the form is made against the revision its answer is of.
                match crate::cache::answered(rev, || atlas.customize_form(rev, &local_of(storage)))
                {
                    (Ok(form), at) => {
                        close_panels(self);
                        self.customize = Some(Customize::new(form, at));
                    }
                    (Err(r), _) => refused(r, status),
                }
            }
            (Action::Uses, Some(Subject::Local { storage })) => {
                // From the C shown: read-only code has no form to ask (atl-107.61).
                let of = Some(Subject::Local {
                    storage: storage.clone(),
                });
                self.uses = lines
                    .iter()
                    .enumerate()
                    .filter(|(_, l)| l.tokens.iter().any(|t| t.subject == of))
                    .map(|(i, _)| i)
                    .collect();
                *status = Some(format!("{}: {} line(s)", tok.text, self.uses.len()));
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
                        close_panels(self);
                        self.value = ValueDialog::new(token.function.clone(), k, v, &all, form, at)
                    }
                    (Err(r), _) => refused(r, status),
                }
            }
            // ATL-45: the local's split panel (ATL-49), and the row of the value selected; it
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
                                    "Split here: name the definition {} prints in the split panel",
                                    tok.text
                                ))
                                }
                            }
                        }
                        close_panels(self);
                        self.split = Some(view);
                    }
                    (Err(r), _) => refused(r, status),
                }
            }
            (Action::Global, Some(Subject::Global { .. })) => {
                match crate::cache::answered(rev, || atlas.global_proposal(rev, &token)) {
                    (Ok(p), at) => {
                        close_panels(self);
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
                loading = self.follow(at, atlas, sel);
                // ATL-84: said while it is asked, as any action waiting for its answer is.
                if loading {
                    *status = Some(Refusal::Loading.to_string());
                }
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
                        close_panels(self);
                        self.label = Some(LabelDialog::new(token.function.clone(), address, rev))
                    }
                    None => {
                        let why = format!(
                            "{} is exported: it is named in its steps, by the name that hashes to its NID.",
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

/// Whether a parameter as the C declares it takes a float register: a `float` or a `double`, which
/// the decompiler calls `float4` and `float8` where nothing declares it, and no pointer to one.
fn is_float(param: &str) -> bool {
    let word = |w: &str| param.split_whitespace().any(|x| x == w);
    !param.contains(['*', '['])
        && !word("long")
        && ["float", "double", "float4", "float8"]
            .into_iter()
            .any(word)
}

/// Where each of `params`, a declaration's parameters as C spells them, is at the function's first
/// instruction, by the calling convention: an integer or a pointer in the next of six registers, a
/// `float` or a `double` in the next of xmm0 to xmm7, and past either on the stack, one eightbyte
/// each above the return address (atl-107.57). A `long double` ends the list: where it goes, and so
/// what follows it, is not worked out here.
fn places(params: &[&str]) -> Vec<String> {
    const REGISTERS: [&str; 6] = ["rdi", "rsi", "rdx", "rcx", "r8", "r9"];
    const VECTORS: usize = 8;
    let (mut integers, mut vectors, mut stack) = (0, 0, 0);
    let mut out = Vec::new();
    for p in params {
        let word = |w: &str| !p.contains('*') && p.split_whitespace().any(|x| x == w);
        if word("long") && word("double") {
            break;
        }
        let register = if is_float(p) {
            vectors += 1;
            (vectors <= VECTORS).then(|| format!("xmm{}", vectors - 1))
        } else {
            integers += 1;
            REGISTERS.get(integers - 1).map(|r| r.to_string())
        };
        out.push(register.unwrap_or_else(|| {
            stack += 1;
            format!("[rsp+{:#x}]", stack * 8)
        }));
    }
    out
}

/// Where a menu asked at `pos` is drawn: moved up and left by as much as its size drawn last
/// frame (`last`) would leave the window, and never moved again while it stays that size, so a
/// press on an item meets the item it was aimed at.
/// Where the arguments arrive (board `Assembly`): the registers of the count the steps hold, in
/// the calling convention's order, each with its argument and its name in the C's first line;
/// then each register the listing says is passed along and no argument (ATL-59.15), with what
/// that rests on.
fn arrives(
    listing: &atlas_api::Listing,
    c: Option<&FunctionC>,
    sel: &Selection,
    _atlas: &dyn Atlas,
) -> Option<Vec<(String, String, Option<String>)>> {
    let c = c?;
    let _ = sel;
    // The C's declaration declares the parameters the steps settled, in order.
    let head: String = c
        .lines
        .iter()
        .map(|l| l.tokens.iter().map(|t| t.text.as_str()).collect::<String>())
        .find(|l| !l.trim_start().starts_with("/*") && l.contains(&format!("{}(", c.name)))?;
    let open = head.find('(')?;
    let close = head.rfind(')')?;
    let inner = head.get(open + 1..close)?.trim();
    if inner.is_empty() || inner == "void" {
        return None;
    }
    let params: Vec<&str> = inner.split(',').map(str::trim).collect();
    Some(
        places(&params)
            .into_iter()
            .enumerate()
            .map(|(k, place)| {
                let n = params[k].rsplit([' ', '*']).next().unwrap_or("");
                let what = if n.is_empty() {
                    format!("{},", crate::words::argument(k))
                } else {
                    format!("{}, {n}", crate::words::argument(k))
                };
                (place, what, None)
            })
            .chain(listing.passed_along.iter().map(|p| {
                (
                    p.register.clone(),
                    crate::words::passed_along(p),
                    Some(crate::words::passed_along_precise(p)),
                )
            }))
            .collect(),
    )
}

fn placed(ctx: &egui::Context, pos: Pos2, last: Option<Rect>) -> Pos2 {
    let screen = ctx.content_rect();
    let size = last.map_or(egui::vec2(400.0, 380.0), |r| r.size());
    egui::pos2(
        pos.x.min(screen.right() - size.x - 4.0).max(screen.left()),
        pos.y.min(screen.bottom() - size.y - 4.0).max(screen.top()),
    )
}

/// The lines of the code marked, by what (ATL-55.7).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    /// The current step's places, and what the hint over the code says of them.
    pub places: Vec<usize>,
    pub hint: Option<String>,
    /// The lines of code changed by the last edit, whole or at a token.
    pub changed: Vec<usize>,
    /// The lines of code that will change if the pending edit is applied.
    pub will: Vec<usize>,
    /// What the last edit changed: whole lines, tokens, orbatlas's own comments.
    pub change: CodeChange,
    /// What the pending edit will change.
    pub will_change: CodeChange,
}

/// A pending edit as the code's preview: the lines it changes, and the C it would read where the
/// decompiler tried it.
#[derive(Clone, Debug)]
struct Preview {
    change: CodeChange,
    tried: Option<Vec<CodeLine>>,
}

/// An item's words in a menu: its label, detail, hint, whether it is the proposal, and why it
/// cannot be chosen.
type Words = (String, String, Option<String>, bool, Option<String>);
/// An item's words in a line's menu: its label, detail, hint and why it cannot be chosen.
type LineWords = (String, String, Option<String>, Option<String>);

/// What a menu's item does: an item of atlas-api's menu, by its index, or an action of the view.
#[derive(Clone, Debug)]
enum Pick {
    Item(usize),
    Do(Box<CodeAction>),
}

fn dedented_line(line: &CodeLine, by: usize) -> CodeLine {
    dedented(line, by)
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// A number's value in decimal, where its text is a hexadecimal one: `0xf` is 15.
fn decimal(text: &str) -> Option<String> {
    let t = text.trim();
    let (neg, t) = match t.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, t),
    };
    let hex = t.strip_prefix("0x")?;
    let hex = hex.trim_end_matches(['U', 'L', 'u', 'l']);
    let v = u64::from_str_radix(hex, 16).ok()?;
    Some(if neg { format!("-{v}") } else { v.to_string() })
}

fn destination(d: Destination) -> theme::Destination {
    match d {
        Destination::Header => theme::Destination::Header,
        Destination::Reading => theme::Destination::Reading,
    }
}

/// A group's heading (board `Menus`).
fn group_title(g: Group) -> &'static str {
    match g {
        Group::Name => "Name",
        Group::Go => "Go",
        Group::Use => "Use",
        Group::Copy => "Copy",
    }
}

/// An item of atlas-api's menu in the redesign's words (board `Menus`), and its count on the
/// right where it has one.
fn menu_words(
    item: &atlas_api::MenuItem,
    tok: Option<&atlas_api::Token>,
    kind: MenuKind,
) -> (String, Option<String>) {
    let lines = |n: usize| {
        if n == 1 {
            "1 line".to_string()
        } else {
            format!("{n} lines")
        }
    };
    match item.action {
        Action::Customize => ("Rename or retype…".into(), None),
        Action::Value => ("Name only the value used here…".into(), None),
        Action::Split => match item.count {
            Some(n) if n > 1 => (format!("Split it into its {n} values…"), None),
            _ => ("Split…".into(), None),
        },
        Action::Uses => ("Show every use".into(), item.count.map(lines)),
        Action::Card => ("Keep its card open".into(), None),
        Action::Follow => ("Follow it".into(), None),
        // Section 3: "Name it" is retired, Name… (F2) names; a proposal is accepted.
        Action::Global => ("Name…".into(), None),
        Action::Name if item.label == GO_TO_STEP => (GO_TO_STEP.into(), None),
        Action::Name => ("Name…".into(), None),
        Action::Take => (crate::words::menu_item(item.action, &item.label), None),
        Action::Copy => {
            let what = match (kind, tok.map(|t| t.kind)) {
                (MenuKind::Global, _) => "Copy the address",
                (MenuKind::Constant, _) | (_, Some(TokenKind::Constant)) => "Copy the value",
                _ => "Copy the name",
            };
            (what.into(), None)
        }
        Action::SplitHere => ("Split here".into(), None),
        Action::FieldOf => match &item.edit {
            Some(atlas_api::Edit::Restructure { structure, .. }) => {
                (format!("Name this field of {structure}…"), None)
            }
            _ => (item.label.clone(), None),
        },
    }
}

/// What an item's line under its label says (board `Menus`): the redesign's words where it has
/// them, else the backend's detail.
fn menu_detail(item: &atlas_api::MenuItem) -> String {
    match item.action {
        Action::Customize | Action::Uses | Action::Card | Action::Copy => String::new(),
        Action::Value => "the one written just before this line".into(),
        Action::Split => "each becomes a variable of its own".into(),
        Action::Global => "a variable, a field of a structure, or one of several alike".into(),
        Action::Follow if item.disabled.is_some() => String::new(),
        Action::Follow => String::new(),
        Action::Name if item.label == GO_TO_STEP => String::new(),
        _ => item.detail.clone(),
    }
}

/// The facts of a function's code in one line (board `Main`, docs/ui/redesign.md 7): each section
/// of its summary as its first fact and how many more; every fact is in the evidence column.
pub fn facts(s: &atlas_api::Summary) -> Option<String> {
    let parts: Vec<String> = s
        .sections
        .iter()
        .filter_map(|sec| {
            let first = sec.entries.first()?;
            let more = sec.entries.len() - 1;
            let mut words = format!(
                "{} {}",
                crate::words::summary_section(sec.kind),
                first.text.trim()
            );
            if more > 0 {
                words.push_str(&format!(" and {more} more"));
            }
            Some(words)
        })
        .collect();
    // ATL-59.11 (board `Menus`): a function no export makes reachable from another library,
    // which no call site of its own calls directly, says so.
    // First: the line is cut where the column ends.
    let mut parts = parts;
    if unexported(&s.function).is_some() {
        if let Some(words) = crate::words::direct_calls(s.direct.as_ref()) {
            parts.insert(0, words.to_string());
        }
    }
    // ATL-100.7 (decision-31): the known function with the same code, first: beside a function
    // with no name yet it is what says most of it. Shown, never a name.
    if let Some(words) = s.same.as_ref().and_then(crate::words::same_code_line) {
        parts.insert(0, words);
    }
    (!parts.is_empty()).then(|| format!("{}.", capital(&parts.join(" · "))))
}

/// The lines of a C that bear on a step (board `Main`): an argument's every use, every return,
/// the declaration of its name; and what the hint over the code says of them.
pub fn step_lines(
    lines: &[CodeLine],
    name: &str,
    kind: &str,
    position: Option<usize>,
) -> (Vec<usize>, Option<String>) {
    match (kind, position) {
        ("param", Some(k)) => {
            let Some((want, _)) = declared_parameters(lines)
                .into_iter()
                .find(|(_, argument)| *argument == Some(k))
            else {
                return (Vec::new(), None);
            };
            let at: Vec<usize> = lines
                .iter()
                .enumerate()
                .filter(|(_, l)| {
                    l.tokens
                        .iter()
                        .any(|x| x.kind == TokenKind::Parameter && parameter_key(x) == want)
                })
                .map(|(i, _)| i)
                .collect();
            let hint = format!(
                "Highlighted: every place {} is used.",
                crate::words::argument(k)
            );
            (at, Some(hint))
        }
        ("returns", _) | ("errors", _) => {
            let at: Vec<usize> = lines
                .iter()
                .enumerate()
                .filter(|(_, l)| {
                    l.tokens
                        .iter()
                        .any(|x| x.kind == TokenKind::Keyword && x.text.trim() == "return")
                })
                .map(|(i, _)| i)
                .collect();
            let hint = if kind == "returns" {
                "Highlighted: every place it returns."
            } else {
                "Highlighted: every value it returns."
            };
            let some = !at.is_empty();
            (at, some.then(|| hint.to_string()))
        }
        ("name", _) | ("arity", _) => {
            let at: Vec<usize> = lines
                .iter()
                .position(|l| {
                    l.tokens
                        .iter()
                        .any(|x| x.kind == TokenKind::Function && x.text.trim() == name)
                })
                .into_iter()
                .collect();
            let hint = if kind == "name" {
                "Highlighted: where it is declared."
            } else {
                "Highlighted: its declaration, where its arguments are."
            };
            (at.clone(), (!at.is_empty()).then(|| hint.to_string()))
        }
        _ => (Vec::new(), None),
    }
}

/// A call's card (board `Menus`): where the callee lives and its state, its declaration, what it
/// does, the arguments at this call, who says so; or a function with no name yet.
fn call_card(
    ui: &mut Ui,
    answer: &Result<CallCard, Refusal>,
    args: &[String],
    function: &FunctionId,
    direct: Option<atlas_api::DirectCalls>,
) -> Option<HoverAction> {
    let card = match answer {
        Ok(c) => c,
        Err(r) => {
            let words = crate::words::refusal(r);
            return HoverCard::new("").loading(Some(&words)).show(ui).0;
        }
    };
    // ATL-100.7 (decision-31): the known functions with the same code as the callee, each with
    // its level; shown, never a name.
    let same: Vec<(String, &'static str)> = card
        .same
        .iter()
        .flat_map(|s| &s.same)
        .map(|m| (crate::words::same_as(m), crate::words::same_level(m.level)))
        .collect();
    let same_rows = || -> Vec<CardRow<'_>> {
        same.iter()
            .map(|(value, key)| CardRow {
                key,
                value,
                dim: false,
                link: None,
            })
            .collect()
    };
    // A function nothing names: its address, "no name yet", what is known.
    if let Some(address) = card
        .callee
        .as_ref()
        .and_then(unexported)
        .filter(|_| card.signature.is_none())
    {
        let place = format!("{} · {address:#x}", card.library);
        let title = match &card.demangled {
            Some(d) => format!("{}(…) · {d}", card.name),
            None => format!("{}(…)", card.name),
        };
        let mut known: Vec<String> = Vec::new();
        if card.passed {
            known.push(PASSED.into());
        }
        known.push("Not exported: no other library can call it.".into());
        if let Some(words) = crate::words::direct_calls(direct.as_ref()) {
            known.push(format!("{words}."));
        }
        let rows: Vec<CardRow<'_>> = known
            .iter()
            .map(|k| CardRow {
                key: "",
                value: k,
                dim: false,
                link: None,
            })
            .collect();
        let footer = if card.followable && card.callee.is_some() {
            "click: follow it · F2: name it · move away: close"
        } else {
            "F2: name it · move away: close"
        };
        let _ = function;
        return HoverCard::new(&place)
            .state(CardState::Words("no name yet", Tone::Amber))
            .title(vec![(title.as_str(), CardInk::Name)])
            .about(card.doc.as_deref().or(Some(
                "Nothing declares it. What you see in its code is the decompiler's guess.",
            )))
            .source(
                card.doc
                    .as_ref()
                    .map(|_| (SourceKind::You, card.from.as_str())),
            )
            .rows(Some("what is known"), rows, 0.0)
            .same(crate::words::SAME_CODE_HEADING, same_rows())
            .badge(Some((
                theme::Destination::Reading,
                "a name here is for reading only",
            )))
            .footer(footer)
            .show(ui)
            .0;
    }
    let place = format!("{} · {}", card.library, card.function);
    let state = crate::words::plain(&card.state);
    let tone = match card.said.as_ref().map(|s| s.kind.as_str()) {
        Some("names") | Some("libc") | Some("wrapper") => Tone::Green,
        Some("measured") | Some("libc_unchecked") | Some("guess") => Tone::Amber,
        _ => Tone::Neutral,
    };
    let mut runs: Vec<(String, CardInk)> = Vec::new();
    match &card.signature {
        Some(sig) => {
            runs.push((format!("{} ", sig.returns), CardInk::Type));
            runs.push((card.name.clone(), CardInk::Name));
            runs.push(("(".into(), CardInk::Plain));
            for (i, p) in sig.params.iter().enumerate() {
                let (ty, star) = split_pointer(&p.ty);
                runs.push((ty, CardInk::Type));
                runs.push((format!(" {star}{}", p.name), CardInk::Plain));
                if i + 1 < sig.params.len() || sig.variadic {
                    runs.push((", ".into(), CardInk::Plain));
                }
            }
            if sig.variadic {
                runs.push(("...".into(), CardInk::Plain));
            }
            runs.push((")".into(), CardInk::Plain));
        }
        None => runs.push((format!("{}(…)", card.name), CardInk::Name)),
    }
    if let Some(d) = &card.demangled {
        runs.push((format!(" · {d}"), CardInk::Plain));
    }
    let doc = card.doc.as_deref().map(crate::words::plain);
    let names: Vec<String> = match &card.signature {
        Some(sig) => sig.params.iter().map(|p| p.name.clone()).collect(),
        None => Vec::new(),
    };
    let rows: Vec<CardRow<'_>> = args
        .iter()
        .enumerate()
        .map(|(i, a)| CardRow {
            key: names.get(i).map_or("", |n| n.as_str()),
            value: a,
            dim: false,
            link: None,
        })
        .collect();
    let kind = if card.callee.as_ref().and_then(unexported).is_some() && card.doc.is_some() {
        Some(SourceKind::You)
    } else {
        card.said.as_ref().map(|s| match s.kind.as_str() {
            "libc" | "libc_unchecked" => SourceKind::Freebsd,
            "names" => SourceKind::You,
            _ => SourceKind::Measured,
        })
    };
    let from = crate::words::plain(&card.from);
    let footer = if card.followable && card.callee.is_some() {
        "click: follow it · right click: more · move away: close"
    } else {
        "right click: more · move away: close"
    };
    let state = if card.passed {
        format!("{state} · passed, not called here")
    } else {
        state
    };
    let heading = (!rows.is_empty()).then_some("at this call");
    let (action, response) = HoverCard::new(&place)
        .state(CardState::Words(&state, tone))
        .title(runs.iter().map(|(t, i)| (t.as_str(), *i)).collect())
        .about(doc.as_deref())
        .rows(heading, rows, 64.0)
        .same(crate::words::SAME_CODE_HEADING, same_rows())
        .source(kind.map(|k| (k, from.as_str())))
        .footer(footer)
        .show(ui);
    if card.callee.is_none() {
        response.on_hover_text(&card.follow);
    }
    action
}

/// `const char *` as `const char` and `*`: a type's base and its pointer, as the card sets them.
fn split_pointer(ty: &str) -> (String, String) {
    let t = ty.trim();
    let stars = t
        .chars()
        .rev()
        .take_while(|c| *c == '*' || *c == ' ')
        .collect::<String>();
    let base = t[..t.len() - stars.len()].trim().to_string();
    let stars: String = stars.chars().filter(|c| *c == '*').collect();
    (base, stars)
}

/// The words of a field's row on a type card: its type and its name.
pub fn field_words(f: &atlas_api::TypeField) -> String {
    format!("{} {}", f.ty, f.name)
}

/// A type's card (board `Menus`): its size and where it goes, `struct Name`, its fields at their
/// offsets (or a typedef's chain, an enum's values), where it comes from.
fn type_card(
    ui: &mut Ui,
    answer: &Result<TypeCard, Refusal>,
    field: Option<&(String, u64)>,
    library: &str,
) -> Option<HoverAction> {
    let card = match answer {
        Ok(c) => c,
        Err(r) => {
            let words = crate::words::refusal(r);
            return HoverCard::new("").loading(Some(&words)).show(ui).0;
        }
    };
    let size = card.size.map(|s| {
        if s == 1 {
            "1 byte".to_string()
        } else {
            format!("{s} bytes")
        }
    });
    let place = match &size {
        Some(s) => format!("{library} · {s}"),
        None => library.to_string(),
    };
    let editable = crate::components::type_card::editable(card);
    let state = match editable {
        Some(crate::StructureKind::Api) => {
            CardState::Badge(theme::Destination::Header, "in the header")
        }
        Some(crate::StructureKind::Image) => {
            CardState::Badge(theme::Destination::Reading, "for reading only")
        }
        None => CardState::None,
    };
    let keyword = match card.shape {
        TypeShape::Structure => "struct ",
        TypeShape::Union => "union ",
        TypeShape::Typedef => "typedef ",
        TypeShape::Enum => "enum ",
        _ => "",
    };
    let mut rows_text: Vec<(String, String, bool, Option<String>)> = Vec::new();
    match card.shape {
        TypeShape::Structure | TypeShape::Union => {
            let mut at = 0u64;
            for f in &card.fields {
                if f.offset > at {
                    rows_text.push((
                        format!("+{at:#04x}"),
                        format!("{} bytes no field names", f.offset - at),
                        true,
                        None,
                    ));
                }
                let marked = field.is_some_and(|(n, o)| *n == f.name && *o == f.offset);
                rows_text.push((
                    format!("+{:#04x}", f.offset),
                    field_words(f),
                    !marked && field.is_some(),
                    f.link.clone(),
                ));
                at = at.max(f.offset + f.size);
            }
            if let Some(s) = card.size.filter(|s| *s > at) {
                rows_text.push((
                    format!("+{at:#04x}"),
                    format!("{} bytes without a name", s - at),
                    true,
                    None,
                ));
            }
        }
        TypeShape::Typedef => {
            for s in &card.chain {
                rows_text.push((
                    s.name.clone(),
                    format!("→ {}", s.to),
                    false,
                    atlas_api::type_link(&s.to),
                ));
            }
        }
        TypeShape::Enum => {
            for v in &card.values {
                // ATL-85: a value's note is the person's, said as theirs.
                let value = match &v.note {
                    Some(n) => format!("{} · {}", v.value, crate::words::person_note(n)),
                    None => v.value.to_string(),
                };
                rows_text.push((v.name.clone(), value, false, None));
            }
        }
        _ => {}
    }
    let key_width = if matches!(card.shape, TypeShape::Structure | TypeShape::Union) {
        48.0
    } else {
        120.0
    };
    let rows: Vec<CardRow<'_>> = rows_text
        .iter()
        .map(|(k, v, dim, link)| CardRow {
            key: k,
            value: v,
            dim: *dim,
            link: link.as_deref(),
        })
        .collect();
    let from = crate::words::plain(&crate::components::type_card::from_line(&card.from));
    let about = match field {
        Some((name, offset)) => Some(match card.field(*offset, name) {
            Some(f) => format!(
                "{}: {} at +{:#x}, {} bytes.",
                crate::components::type_card::field_head(name, &card.name),
                f.ty,
                f.offset,
                f.size
            ),
            None => format!("{} describes no field {name} at +{offset:#x}.", card.name),
        }),
        None => match (&card.base, &card.why) {
            (Some(b), _) if card.shape == TypeShape::Typedef => {
                Some(format!("base type {b} · {from}"))
            }
            (_, Some(why)) => Some(format!("{} · {from}", crate::words::plain(why))),
            _ => Some(from.clone()),
        },
    };
    // ATL-85: the family's note, the person's, never a source.
    let about = match (about, &card.note) {
        (Some(a), Some(n)) => Some(format!("{a} · {}", crate::words::person_note(n))),
        (None, Some(n)) => Some(crate::words::person_note(n)),
        (a, None) => a,
    };
    let source = match card.shape {
        TypeShape::Structure => Some((SourceKind::Measured, "size and offsets come from the code")),
        _ => None,
    };
    let state = match (state, card.shape) {
        (CardState::None, TypeShape::Unknown) => CardState::Words("not described", Tone::Amber),
        (CardState::None, TypeShape::Base) => {
            CardState::Words("the decompiler's own", Tone::Neutral)
        }
        (CardState::None, TypeShape::Opaque) => CardState::Words("opaque", Tone::Neutral),
        (s, _) => s,
    };
    let footer = match editable {
        Some(_) => "click: open it in Structures · move away: close",
        None => "click a type: its card · move away: close",
    };
    let name_runs = vec![
        (keyword, CardInk::Keyword),
        (card.name.as_str(), CardInk::Strong),
    ];
    HoverCard::new(&place)
        .state(state)
        .title(name_runs)
        .about(about.as_deref())
        .rows(None, rows, key_width)
        .source(source)
        .footer(footer)
        .show(ui)
        .0
}

/// The type a type card's row `k` links to.
fn type_link_of(card: &TypeCard, k: usize) -> Option<String> {
    match card.shape {
        TypeShape::Structure | TypeShape::Union => {
            // Rows are the fields with the gaps between them.
            let mut at = 0u64;
            let mut row = 0usize;
            for f in &card.fields {
                if f.offset > at {
                    row += 1;
                }
                if row == k {
                    return f.link.clone();
                }
                row += 1;
                at = at.max(f.offset + f.size);
            }
            None
        }
        TypeShape::Typedef => card.chain.get(k).and_then(|s| atlas_api::type_link(&s.to)),
        _ => None,
    }
}

/// The label of the item that goes to an argument's step (ATL-55.4).
pub const GO_TO_STEP: &str = "Go to its step";

/// What tells a parameter of the C apart: its local where it has one, else its name.
fn parameter_key(t: &atlas_api::Token) -> String {
    match &t.subject {
        Some(Subject::Local { storage }) => format!("{storage:?}"),
        _ => t.text.clone(),
    }
}

/// The parameters the C's declaration declares, in order, each by its key and the integer argument
/// it is, as the steps count them; `None` for a float ([`is_float`]), which takes no integer
/// register. The declaration ends at the body's brace, however many lines it is printed on.
fn declared_parameters(lines: &[atlas_api::CodeLine]) -> Vec<(String, Option<usize>)> {
    let mut out: Vec<(String, Option<usize>)> = Vec::new();
    let mut spelling = String::new();
    let mut integers = 0;
    for t in lines
        .iter()
        .flat_map(|l| &l.tokens)
        .take_while(|t| t.text.trim() != "{")
    {
        if t.kind == TokenKind::Parameter {
            let key = parameter_key(t);
            if out.iter().all(|(k, _)| *k != key) {
                let argument = (!is_float(&spelling)).then_some(integers);
                integers += usize::from(argument.is_some());
                out.push((key, argument));
            }
        } else if let Some(at) = t.text.rfind(['(', ',']) {
            spelling = t.text[at + 1..].to_string();
        } else {
            spelling.push_str(&t.text);
        }
    }
    out
}

/// Which integer argument of its function's declaration the token is ([`declared_parameters`]):
/// `None` for a token that is no parameter, `Some(None)` for a float.
pub fn argument_of(lines: &[atlas_api::CodeLine], token: &TokenAt) -> Option<Option<usize>> {
    let t = lines.get(token.line)?.tokens.get(token.token)?;
    if t.kind != TokenKind::Parameter {
        return None;
    }
    let key = parameter_key(t);
    declared_parameters(lines)
        .into_iter()
        .find_map(|(k, argument)| (k == key).then_some(argument))
}

fn view_id(instance: u64, source: impl std::hash::Hash + std::fmt::Debug) -> Id {
    let id = Id::new(source);
    if instance == 0 {
        id
    } else {
        id.with(("reader", instance))
    }
}

#[cfg(test)]
mod tests {
    use super::{declared_parameters, places};

    /// atl-107.57: a declaration printed on several lines declares them all, a float among them
    /// being no integer argument. The control: a parameter used in the body adds none.
    #[test]
    fn a_declaration_on_several_lines_numbers_every_parameter() {
        use atlas_api::{CodeLine, Token, TokenKind};
        let line = |tokens: &[(&str, TokenKind)]| CodeLine {
            tokens: tokens
                .iter()
                .map(|(text, kind)| Token {
                    text: text.to_string(),
                    kind: *kind,
                    said: None,
                    subject: None,
                    value: None,
                })
                .collect(),
            calls: vec![],
            addresses: vec![],
        };
        let (word, name, sign) = (TokenKind::Type, TokenKind::Parameter, TokenKind::Syntax);
        let lines = [
            line(&[
                ("int4 f(", sign),
                ("double", word),
                (" ", sign),
                ("a", name),
                (",", sign),
            ]),
            line(&[("int4", word), (" ", sign), ("b", name), (",", sign)]),
            line(&[("double", word), (" *", sign), ("c", name), (")", sign)]),
            line(&[("{", sign)]),
            line(&[("d", name)]),
        ];
        let found = declared_parameters(&lines);
        let found: Vec<_> = found.iter().map(|(k, n)| (k.as_str(), *n)).collect();
        assert_eq!(vec![("a", None), ("b", Some(0)), ("c", Some(1))], found);
    }

    /// atl-107.57: the seventh integer argument is on the stack, eight bytes above the return
    /// address, and a float takes an xmm register and none of the six. The controls: six integers
    /// stay in registers, a pointer to a `double` is an integer, and a `long double` ends what is
    /// known.
    #[test]
    fn each_argument_is_placed_by_the_calling_convention() {
        let registers = ["rdi", "rsi", "rdx", "rcx", "r8", "r9"];
        assert_eq!(registers.to_vec(), places(&["int a"; 6]));
        assert_eq!(
            vec![
                "rdi",
                "rsi",
                "rdx",
                "rcx",
                "r8",
                "r9",
                "[rsp+0x8]",
                "[rsp+0x10]"
            ],
            places(&["int a"; 8])
        );
        let mut mixed = vec!["double d", "int a", "double *p", "float f"];
        assert_eq!(vec!["xmm0", "rdi", "rsi", "xmm1"], places(&mixed));
        // As the decompiler spells them where nothing declares them.
        let guessed = ["float8 d", "int4 a", "float8 *p", "float4 f"];
        assert_eq!(vec!["xmm0", "rdi", "rsi", "xmm1"], places(&guessed));
        mixed.extend(["int b"; 5]);
        assert_eq!(Some(&"[rsp+0x8]".to_string()), places(&mixed).last());
        let doubles = places(&["double d"; 9]);
        assert_eq!(("xmm7", "[rsp+0x8]"), (&*doubles[7], &*doubles[8]));
        assert_eq!(vec!["rdi"], places(&["int a", "long double l", "int b"]));
    }
}
