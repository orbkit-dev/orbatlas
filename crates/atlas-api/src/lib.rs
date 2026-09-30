//! The application's one API: commands and queries as types, and the Atlas trait a front end talks to. Depends on nothing of the domain.
//!
//! ATL-1 holds only what the egui spike draws: a function's C as lines of typed tokens, a call's
//! card, a token's menu, a local's Customize form, a step list and a manual page as Markdown.
#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

/// The project's revision. Every edit bumps it; a query answers for one revision, and a command
/// made against another is refused as `Stale`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Revision(pub u64);

/// A function by identity: its library and its export's NID, or `fn_<address>` for a start the
/// image does not export.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FunctionId {
    pub library: String,
    pub function: String,
}

/// Where the decompiler keeps a local: the identity a name is keyed by, never a position.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Storage {
    /// A register at the instruction that defines the value.
    Register { register: String, at: String },
    /// A stack slot, as an offset from the frame (`-0x40`).
    Stack { offset: String },
}

impl Storage {
    /// In words, as a head or a form shows it.
    pub fn words(&self) -> String {
        match self {
            Storage::Register { register, at } => format!("{register} from {at}"),
            Storage::Stack { offset } => format!("stack {offset}"),
        }
    }
}

/// A local of one function.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct LocalId {
    pub function: FunctionId,
    pub storage: Storage,
}

/// What kind of text a token of the C is; the front end colours by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TokenKind {
    Type,
    Function,
    Keyword,
    Constant,
    Comment,
    Variable,
    Parameter,
    Global,
    Operator,
    Syntax,
}

/// What a declaration rests on, as the C marks it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Said {
    /// `names`, `measured`, `libc`, `libc_unchecked`, `wrapper`, `guess`, …
    pub kind: String,
    /// The mark drawn beside it (●, ◐, ◑, ◌, ○).
    pub mark: String,
    /// What it rests on, in words.
    pub words: String,
}

/// What a token is about, where it is about something a person may act on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Subject {
    /// A local, by its storage in the function shown.
    Local { storage: Storage },
    /// A call: an index of the line's `calls`.
    Call { call: usize },
    /// An address of the image's data.
    Global { address: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Token {
    pub text: String,
    pub kind: TokenKind,
    pub said: Option<Said>,
    pub subject: Option<Subject>,
}

/// Where a call of the C leads.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Call {
    pub name: String,
    pub said: Option<Said>,
    /// The callee, where it is known.
    pub target: Option<FunctionId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeLine {
    pub tokens: Vec<Token>,
    pub calls: Vec<Call>,
}

/// A function's C as the decompiler reads the person's own image.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FunctionC {
    pub function: FunctionId,
    pub name: String,
    pub address: u64,
    pub said: Option<Said>,
    pub lines: Vec<CodeLine>,
    pub warnings: Vec<String>,
}

/// Token `token` of line `line` of the C of `function`, at the revision the C was read at.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TokenAt {
    pub function: FunctionId,
    pub line: usize,
    pub token: usize,
}

/// Call `call` of line `line` of the C of `function`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CallAt {
    pub function: FunctionId,
    pub line: usize,
    pub call: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Param {
    pub ty: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Signature {
    pub returns: String,
    pub params: Vec<Param>,
    pub variadic: bool,
}

/// A callee's declaration as the decompiler is told it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallCard {
    pub callee: FunctionId,
    pub name: String,
    /// declared, measured, not measured, declared by libc, Ghidra's guess, …
    pub state: String,
    pub said: Option<Said>,
    /// `None` for Ghidra's guess.
    pub signature: Option<Signature>,
    pub doc: Option<String>,
    /// The source's chip.
    pub from: String,
    /// What following it says.
    pub follow: String,
    pub followable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MenuKind {
    Local,
    Call,
    Global,
    Constant,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Customize,
    Value,
    Uses,
    Copy,
    Card,
    Follow,
    Name,
    Global,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MenuItem {
    pub action: Action,
    pub label: String,
    pub detail: String,
    pub key: Option<String>,
}

/// What a token offers, and only that.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenMenu {
    pub kind: MenuKind,
    pub head: String,
    pub items: Vec<MenuItem>,
}

/// The source a form's edit is written with, as one line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceLine {
    pub label: String,
}

/// Customize variable: what the form shows for one local.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomizeForm {
    pub local: LocalId,
    pub name: String,
    /// The element type as the C declares it, without the array.
    pub ty: String,
    /// `Some(n)` where the C declares it an array of n.
    pub array: Option<u32>,
    /// The types it may be given from a list.
    pub types: Vec<String>,
    /// The lines of the C that use it.
    pub uses: Vec<usize>,
    /// The source offered first.
    pub source: SourceLine,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepState {
    Done,
    Current,
    Todo,
    Waiting,
    Unsourced,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub label: String,
    pub text: String,
    pub state: StepState,
    pub why: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Steps {
    pub function: FunctionId,
    pub steps: Vec<Step>,
    pub done: usize,
    pub total: usize,
}

/// A manual page by name and section: `unlink(2)`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PageId {
    pub name: String,
    pub section: String,
}

impl PageId {
    /// The link a page's Markdown carries to it: `man:unlink.2`.
    pub fn link(&self) -> String {
        format!("man:{}.{}", self.name, self.section)
    }

    /// The page a `man:` link names.
    pub fn from_link(link: &str) -> Option<PageId> {
        let (name, section) = link.strip_prefix("man:")?.rsplit_once('.')?;
        Some(PageId {
            name: name.into(),
            section: section.into(),
        })
    }
}

/// A manual page, rendered to Markdown by the pinned mandoc; its references are `man:` links.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManualPage {
    pub page: PageId,
    /// Where the page came from: the tree and the file.
    pub from: String,
    pub markdown: String,
}

/// Why a query or a command was not answered.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    /// Made against another revision: read again.
    Stale { now: Revision },
    /// What it names does not exist.
    NotFound { why: String },
    /// Refused, with the field of the form it is about where there is one.
    Refused { field: Option<String>, why: String },
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::Stale { now } => write!(f, "stale: the project is at revision {}", now.0),
            Refusal::NotFound { why } => write!(f, "not found: {why}"),
            Refusal::Refused {
                field: Some(field),
                why,
            } => write!(f, "{field}: {why}"),
            Refusal::Refused { field: None, why } => write!(f, "{why}"),
        }
    }
}

/// Customize variable, applied: a local's name and type, with the source they rest on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomizeLocal {
    pub against: Revision,
    pub local: LocalId,
    pub name: String,
    pub ty: String,
    pub array: Option<u32>,
    pub source: SourceLine,
}

/// A command's answer: the revision it made.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Applied {
    pub revision: Revision,
    pub message: String,
}

/// The one application API. Queries are pure reads for one revision; commands change the project
/// and name what they change by identity.
pub trait Atlas {
    fn revision(&self) -> Revision;
    fn functions(&self) -> Vec<(FunctionId, String)>;
    fn function_c(&self, at: Revision, function: &FunctionId) -> Result<FunctionC, Refusal>;
    fn call_card(&self, at: Revision, call: &CallAt) -> Result<CallCard, Refusal>;
    fn token_menu(&self, at: Revision, token: &TokenAt) -> Result<TokenMenu, Refusal>;
    fn customize_form(&self, at: Revision, local: &LocalId) -> Result<CustomizeForm, Refusal>;
    fn steps(&self, at: Revision, function: &FunctionId) -> Result<Steps, Refusal>;
    fn manual(&self, at: Revision, page: &PageId) -> Result<ManualPage, Refusal>;
    fn customize_local(&mut self, command: CustomizeLocal) -> Result<Applied, Refusal>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_man_link_names_its_page_and_back() {
        let page = PageId {
            name: "chflags".into(),
            section: "2".into(),
        };
        assert_eq!(page.link(), "man:chflags.2");
        assert_eq!(PageId::from_link("man:chflags.2"), Some(page));
        // Control: a link of another scheme names no page.
        assert_eq!(PageId::from_link("https://example.org/chflags.2"), None);
    }
}
