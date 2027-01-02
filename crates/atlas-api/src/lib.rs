//! The application's one API: commands and queries as types, and the Atlas trait a front end talks to. Depends on nothing of the domain.
//!
//! ATL-1 holds what the egui spike draws: a function's C as lines of typed tokens, a call's card, a
//! token's menu, a local's Customize form, a step list and a manual page as Markdown. ATL-2.1 adds
//! the commands: every edit ps4-abi's serve has, by identity and revision, each with its source.
#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

mod compatibility;
pub mod words;

mod constants;
mod project;
mod shapes;
pub use constants::*;
pub use project::*;
pub use shapes::*;
mod function;
pub use function::*;
mod code;
pub use code::*;
mod jobs;
pub use jobs::*;
mod preview;
pub use preview::*;
mod unsaved;
pub use unsaved::*;
mod structures;
pub use structures::*;
mod review;
pub use review::*;
mod result;
pub use result::*;
mod facts;
pub use facts::*;
mod firmware;
pub use firmware::*;
mod xref;
pub use xref::*;
mod platform;
pub use platform::*;
mod sites;
pub use sites::*;
mod next_function;
pub use next_function::*;
mod reading;
pub use reading::*;
mod same;
pub use same::*;
mod submit;
pub use submit::*;

/// The project's revision. Every edit bumps it; a query answers for one revision, and a command
/// made against another is refused as `Stale`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Revision(pub u64);

/// A function by identity: its library, image and export's NID, or `fn_<address>` for a start
/// the image does not export. An absent image means the library's base image.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FunctionId {
    pub library: String,
    pub function: String,
    /// The image's path as named by the measurement and store, like `Source::Reading::image`.
    /// `None` keeps existing ids (including `fn_<address>`) in the library's base image.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
}

impl FunctionId {
    /// An export or internal start in the library's base image, with the legacy wire shape.
    pub fn base(library: impl Into<String>, function: impl Into<String>) -> Self {
        Self {
            library: library.into(),
            function: function.into(),
            image: None,
        }
    }

    /// An export or internal start in an explicitly named image.
    pub fn in_image(
        library: impl Into<String>,
        function: impl Into<String>,
        image: impl Into<String>,
    ) -> Self {
        Self {
            image: Some(image.into()),
            ..Self::base(library, function)
        }
    }

    /// Temporary compatibility gate for resolvers that still use the library's base image.
    /// Remove each caller as that resolver learns to carry the explicit image.
    pub fn require_base_image(&self) -> Result<(), Refusal> {
        match &self.image {
            None => Ok(()),
            Some(image) => Err(Refusal::Refused {
                field: Some("image".into()),
                why: format!("alternate image not yet supported: {image}"),
            }),
        }
    }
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
    /// A local decomp keeps in its temporary space, with no register or stack slot to key
    /// a person's name by: said so, never named.
    Temporary,
    /// A call: an index of the line's `calls`.
    Call { call: usize },
    /// An address of the image's data.
    Global { address: u64 },
    /// A type, by the name the decompiler prints it by (ATL-23).
    Type { name: String },
    /// A field after `.` or `->`: the structure it is of, by its type's name, and its offset.
    Field { structure: String, offset: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Token {
    pub text: String,
    pub kind: TokenKind,
    pub said: Option<Said>,
    pub subject: Option<Subject>,
    /// The value of a merged variable it prints: an index of the C's `values` (ATL-2.4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<usize>,
}

/// Where a call of the C leads.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Call {
    pub name: String,
    pub said: Option<Said>,
    /// The callee, where it is known.
    pub target: Option<FunctionId>,
    /// The line passes, assigns or stores the function by its address rather than calling it
    /// (ATL-25): its token is followed, named and shown as a call's, and its card says so.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub passed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeLine {
    pub tokens: Vec<Token>,
    pub calls: Vec<Call>,
    /// The addresses of the instructions the line prints ops of (ATL-55.7): what ties a line of
    /// the C to the image, so it can be cited as code read and found in the assembly. Empty for
    /// a line that prints no instruction (a brace, a declaration).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub addresses: Vec<u64>,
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
    /// Why its code is read-only, for a library nothing measures (ATL-2.4).
    #[serde(default)]
    pub banner: Option<String>,
    /// The image the code is read from, as a reading cites it (`libSceTiny.sprx`, a library
    /// nothing measures its store file's `libSceTinyUnmeasured.sprx`): a line of it cited is read
    /// in this image, whichever library the source is for. `None` for a caller corpus's image,
    /// which its library's id names (`CorpusImage::of`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// The values of each variable the decompiler merged from several.
    #[serde(default)]
    pub values: Vec<MergedValue>,
    /// What the compiler inserted, shown folded (ATL-24): display only, `lines` keeping every
    /// line, so a token is still `(line, token)` of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folds: Vec<Fold>,
}

/// Code the compiler inserted, which the C shows folded into one line until it is clicked or
/// The palette's The compiler's folded code shows it (ATL-24).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fold {
    /// What it is: `stack protector`.
    pub what: String,
    /// The line shown in place of what it hides, drawn where line `at` of the C is.
    pub line: CodeLine,
    pub at: usize,
    /// The lines of the C it hides, ascending.
    pub hidden: Vec<usize>,
    /// The lines shown `by` characters less indented while it is folded: the body of the compare
    /// that guarded them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dedent: Vec<usize>,
    #[serde(default)]
    pub by: usize,
    /// The local of the stack protector's slot, and what the frame's locals label it.
    pub slot: Option<Storage>,
    pub role: String,
}

impl Fold {
    /// Whether it hides line `line` of the C.
    pub fn hides(&self, line: usize) -> bool {
        self.hidden.binary_search(&line).is_ok()
    }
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

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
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
    /// Readable Itanium spelling for display only; the symbol remains unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub demangled: Option<String>,
    /// Navigation identity, absent when the call cannot be resolved. No identity is inferred
    /// from the informational library and symbol labels below.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub callee: Option<FunctionId>,
    /// Informational labels from the call and its declaration, even without a destination.
    pub library: String,
    pub function: String,
    pub name: String,
    /// declared, measured, not measured, declared by libc, Ghidra's guess, …
    pub state: String,
    pub said: Option<Said>,
    /// `None` for Ghidra's guess.
    pub signature: Option<Signature>,
    pub doc: Option<String>,
    /// The source's chip.
    pub from: String,
    /// What following it says, or why there is no destination.
    pub follow: String,
    pub followable: bool,
    /// The function is passed by its address on the line, not called there (ATL-25).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub passed: bool,
    /// ATL-100.7 (decision-31): the known functions with the same code as the callee, where the
    /// identity kind measures any; shown, never a name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub same: Option<SameCode>,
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
    /// A proposed name taken, its edit the item's own (ATL-29).
    Take,
    /// ATL-45: a local's split panel opened.
    Split,
    /// ATL-45: the value the token prints made a variable of its own from there on, or why not.
    SplitHere,
    /// A field of the structure a global points to named where the code reads or writes through
    /// the global at an offset (owner, 2026-10-16): the item's edit is the field, its offset and
    /// width read from the code, its source the instruction; the name and type are the person's.
    FieldOf,
}

/// The fixed group of a token menu an item is drawn in (docs/ui/redesign.md, board `Menus`,
/// ATL-55.7): what names, where it goes, what it is used for, what it copies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MenuGroup {
    Name,
    #[default]
    Go,
    Use,
    Copy,
}

impl MenuGroup {
    /// The groups in the order a menu draws them.
    pub const ORDER: [MenuGroup; 4] = [
        MenuGroup::Name,
        MenuGroup::Go,
        MenuGroup::Use,
        MenuGroup::Copy,
    ];

    /// The group an action is drawn in.
    pub fn of(action: Action) -> MenuGroup {
        match action {
            Action::Customize
            | Action::Value
            | Action::Name
            | Action::Global
            | Action::Take
            | Action::Split
            | Action::SplitHere
            | Action::FieldOf => MenuGroup::Name,
            Action::Uses | Action::Card | Action::Follow => MenuGroup::Go,
            Action::Copy => MenuGroup::Copy,
        }
    }
}

/// Where a name given from a menu goes (rule 7): into the header, or a reading aid only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Destination {
    Header,
    Reading,
}

/// One thing a token offers. Its key, where it has one, is the front end's (its key map), not
/// the API's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MenuItem {
    pub action: Action,
    pub label: String,
    pub detail: String,
    /// The one edit the item makes, for [`Action::Take`] (ATL-29).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edit: Option<Edit>,
    /// The group it is drawn in (ATL-55.7).
    #[serde(default)]
    pub group: MenuGroup,
    /// Why it cannot be chosen here, where it cannot: it is listed, not offered (ATL-55.7).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disabled: Option<String>,
    /// How many of what it shows there are (the lines Show every use marks), where it shows a
    /// count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
}

/// What a token offers, and only that.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenMenu {
    pub kind: MenuKind,
    pub head: String,
    pub items: Vec<MenuItem>,
    /// What the menu is of, as its head names it: the token's text, a global's address
    /// (ATL-55.7).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    /// Where a name given here goes, for a token that can be named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destination: Option<Destination>,
    /// What it is, in a sentence: "A local variable in a register, 8 bytes."
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub about: String,
}

/// The source a form's edit is written with, as one line: what it says and the pick it writes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceLine {
    pub label: String,
    pub pick: Source,
}

/// What a choice rests on: a pick of the one source form, as names/ and annotations/ record it
/// (ps4-abi's `SOURCE_KINDS`). Serialised as serve's pick is.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Source {
    /// A model's reading of an instruction (mnemonic and operands) at an image's address.
    /// Kept with the choice through a merge or squash; acceptance does not make it measured.
    ModelReading {
        model: String,
        image: String,
        at: String,
        insn: String,
    },
    /// Code I read: an address of Sony's image, or of an image of a caller corpus (`corpus`, its
    /// id: `cusa-05952`), where the line was read in a title's or Sony's application.
    Reading {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        corpus: Option<String>,
        image: String,
        at: String,
    },
    /// A line of a pinned FreeBSD tree: the tree's commit, the file and its line.
    Freebsd {
        commit: String,
        file: String,
        line: u64,
    },
    /// What a console run printed.
    ConsoleRun { run: String },
    /// A model's choice of a field's type by a value the observation `tag` of a console's run is
    /// known to have returned there (atl-107.94). `check` holds it to what is known of the run.
    ModelRun {
        model: String,
        run: String,
        tag: String,
    },
    /// A log or error text Sony's image references.
    SonyString {
        image: String,
        at: String,
        text: String,
    },
    /// A caller's call site, in the corpus `corpus` where it lies in one.
    CallSite {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        corpus: Option<String>,
        image: String,
        at: String,
    },
    /// The chain an argument follows, written out.
    ArgumentFlow { chain: String },
    /// A measurement's fact (types only).
    Measurement { fact: String },
    /// decision-25: an error code's name in Sony's image: the assembly of the store it is read
    /// from (its path below the firmware's directory), the platform and firmware, the value
    /// (`0x80B80002`) and the enum (`Sce.Vsh.Common.ErrorCode`). `model` is the id of the model
    /// that took the name, `None` where a person did.
    SonyName {
        image: String,
        platform: String,
        firmware: String,
        value: String,
        #[serde(rename = "enum")]
        of: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        model: Option<String>,
    },
    /// decision-25 amended 2027-01-01: a constant in one of the system's own files, which the name of
    /// a set's value is taken from: the assembly of the store (its path below the firmware's
    /// directory), the platform and firmware, the type with the types around it
    /// (`Sce.Tiny.Outer/Inner`), the field, the number there by its bits (`0xFF`), which may be
    /// another than the value's, and the type of that integer (`uint8_t`). It backs the name alone, never the number. `model` is the id of the model that
    /// took the name, `None` where a person did.
    SonyConstant {
        image: String,
        platform: String,
        firmware: String,
        #[serde(rename = "type")]
        of: String,
        field: String,
        value: String,
        integer: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        model: Option<String>,
    },
}

/// An image as a source's words name it: `eboot.bin`, or `corpus:cusa-05952/eboot.bin` in a
/// corpus, as [`CorpusImage::library`] names it (names/'s typed source reads it back).
pub fn in_corpus(corpus: Option<&str>, image: &str) -> String {
    match corpus {
        Some(c) => CorpusImage {
            corpus: c.to_string(),
            image: image.to_string(),
        }
        .library(),
        None => image.to_string(),
    }
}

impl Source {
    /// In words, as serve cites it.
    pub fn words(&self) -> String {
        match self {
            Source::ModelReading {
                model,
                image,
                at,
                insn,
            } => {
                format!("model-reading {model} {image} {at} {insn}")
            }
            Source::Reading { corpus, image, at } => {
                format!("reading {} {at}", in_corpus(corpus.as_deref(), image))
            }
            Source::Freebsd { commit, file, line } => format!("freebsd {commit} {file}:{line}"),
            Source::ConsoleRun { run } => format!("console-run {run}"),
            Source::ModelRun { model, run, tag } => format!("model-run {model} {run} {tag}"),
            Source::SonyString { image, at, text } => format!("sony-string {image} {at} {text}"),
            Source::CallSite { corpus, image, at } => {
                format!("call-site {} {at}", in_corpus(corpus.as_deref(), image))
            }
            Source::ArgumentFlow { chain } => format!("argument-flow {chain}"),
            Source::Measurement { fact } => format!("measured: {fact}"),
            Source::SonyName {
                image,
                platform,
                firmware,
                value,
                of,
                model,
            } => {
                let by = model.as_ref().map(|m| format!(" taken by {m}"));
                format!(
                    "sony-name {image} {platform} {firmware} {value} {of}{}",
                    by.unwrap_or_default()
                )
            }
            Source::SonyConstant {
                image,
                platform,
                firmware,
                of,
                field,
                value,
                integer,
                model,
            } => {
                let by = model.as_ref().map(|m| format!(" taken by {m}"));
                format!(
                    "sony-constant {image} {platform} {firmware} {of} {field} {value} {integer}{}",
                    by.unwrap_or_default()
                )
            }
        }
    }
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
    /// What the compiler made it, where it did: `canary (compiler)`, the stack protector's slot
    /// (ATL-24).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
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
    /// Why it stands where it does, in the backend's words: the precise wording, for a hover.
    pub why: String,
    /// Why it stands where it does, as a fact the front end words (ATL-55.12).
    #[serde(default)]
    pub reason: Reason,
    /// What it holds now, as its row says it (ATL-55.12b); `None` where it holds nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held: Option<Held>,
    /// What it settles: `name`, `returns`, `arity`, `param`, `doc`, `errors`, `see_also`, `ready`.
    #[serde(default)]
    pub kind: String,
    /// An argument's position, for an argument's step.
    #[serde(default)]
    pub position: Option<usize>,
    /// Whether a person fills it in; if not, a measurement settles it.
    #[serde(default)]
    pub form: bool,
    /// What is still open, and what would settle each.
    #[serde(default)]
    pub open: Vec<Open>,
    /// What progress leaves out as not applicable.
    #[serde(default)]
    pub notes: Vec<String>,
    /// Its value's best proposal, taken in one click from the Steps list (ATL-22).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub take: Option<StepTake>,
    /// Who says what a step done holds (ATL-55.4): the step list's source kind. `None` for a step
    /// not done, and for one whose value rests on no source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
}

impl Step {
    /// Whether it is open to a person, so that a reason can be given for leaving it so. A step
    /// without a form is a measurement's or libc's, and "ready" is a mark: neither takes one.
    pub fn takes_reason(&self) -> bool {
        self.form && self.kind != "ready" && self.state != StepState::Done
    }
}

/// A step's best proposal (ATL-22): the value, where it comes from, and the one edit that takes
/// it with its source: ps4libdoc's name hashing to the NID (its NID is its evidence, as
/// [`Edit::FunctionName`] says), or a parameter's first suggestion ([`Edit::TakeSuggestion`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepTake {
    pub value: String,
    /// Where it comes from, in words: ps4libdoc's file and firmware, a suggestion's origins.
    pub from: Vec<String>,
    pub edit: Edit,
    /// Who proposes it, and from what (ATL-55.12): what `from` says, as facts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub by: Vec<By>,
    /// Who proposes it (ATL-55.4): a name that hashes to the NID and what the code shows are
    /// measured, FreeBSD's page is FreeBSD's, a judgement is the person's.
    #[serde(default = "result::measured")]
    pub origin: Origin,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Steps {
    pub function: FunctionId,
    pub steps: Vec<Step>,
    pub done: usize,
    pub total: usize,
    /// The function's name, its progress group and percent, as the steps' head shows them.
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub percent: u32,
    /// The first step to do.
    #[serde(default)]
    pub current: Option<usize>,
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
    /// ATL-59.14: a FreeBSD page as every pinned tree that has it reads it, in pins.toml's order;
    /// the first is the page above. Empty for a page of ours.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trees: Vec<TreePage>,
}

/// ATL-59.14: a FreeBSD page as one tree reads it: the tree (`FreeBSD 11`), its commit, where the
/// page came from, the page rendered as [`ManualPage::markdown`] is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TreePage {
    pub tree: String,
    pub commit: String,
    pub from: String,
    pub markdown: String,
}

/// One choice of the version bar: what it is and how the bar says it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Choice {
    pub id: String,
    pub text: String,
}

/// The versions a library is read at: the platforms, the firmwares, the SDK arms of the function,
/// and what the bar says of the one shown. Which one a viewer looks at is the viewer's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Versions {
    pub library: String,
    pub bar: String,
    pub platforms: Vec<Choice>,
    pub firmwares: Vec<Choice>,
    pub arms: Vec<Choice>,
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
    /// Not answered yet: a front end asks it off its own thread and shows this meanwhile (ATL-13).
    /// atlas-app and atlas-fake never answer it.
    Loading,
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
            Refusal::Loading => write!(f, "Loading…"),
        }
    }
}

/// Customize variable, applied: a local's name and type, with the source they rest on
/// (annotations/, the image shown).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CustomizeLocal {
    pub local: LocalId,
    pub name: String,
    /// The element type; `array` its count where it is an array.
    pub ty: String,
    pub array: Option<u32>,
    pub source: Source,
}

impl CustomizeLocal {
    /// The type as the C declares it: `uint8_t [32]` for an array.
    pub fn declared(&self) -> String {
        match self.array {
            Some(n) => format!("{} [{n}]", self.ty),
            None => self.ty.clone(),
        }
    }
}

/// A parameter's name or its type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    Name,
    Type,
}

/// A section of a FreeBSD page that may be carried onto the function's manual page (ps4-abi decision-40).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CarrySection {
    Description,
    ReturnValues,
    Errors,
}

/// One edit, by the identity of what it changes. Every choice carries its source in the same
/// edit; there is no edit that would leave a name or a type unsourced.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "edit", rename_all = "snake_case")]
pub enum Edit {
    /// Several choices applied atomically, with one confirmation and one Undo.
    /// Every choice must change the same library. History commands and empty groups are refused.
    Batch { edits: Vec<Edit> },
    /// Leave a reading item open explicitly, or remove its reason. Saved in annotations/.
    ReadingOpen {
        function: FunctionId,
        item: String,
        reason: Option<String>,
        source: Source,
    },
    // names/
    /// The function's name. Its evidence is its NID: a name that does not hash to it is refused,
    /// so it takes no other source.
    FunctionName { function: FunctionId, name: String },
    /// A parameter's name or type.
    Param {
        function: FunctionId,
        index: usize,
        part: Part,
        text: String,
        source: Source,
        /// The other parts the same source backs too (the form's "it also backs").
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        also: Vec<String>,
    },
    /// The return type.
    Returns {
        function: FunctionId,
        ty: String,
        source: Source,
        /// The other parts the same source backs too (the form's "it also backs").
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        also: Vec<String>,
    },
    /// The function's doc (`param: None`) or a parameter's.
    Doc {
        function: FunctionId,
        param: Option<usize>,
        text: String,
        source: Source,
        /// The other parts the same source backs too (the form's "it also backs").
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        also: Vec<String>,
    },
    /// What the manual page's RETURN VALUES says beyond what the code shows (ATL-55.4): a
    /// person's prose, with its source. An empty text takes it away.
    ReturnsDoc {
        function: FunctionId,
        text: String,
        source: Source,
        /// The other parts the same source backs too (the form's "it also backs").
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        also: Vec<String>,
    },
    /// One error of the manual page: its code and what it means.
    Error {
        function: FunctionId,
        code: String,
        text: String,
        source: Source,
        /// The other parts the same source backs too (the form's "it also backs").
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        also: Vec<String>,
    },
    /// decision-25: an error code the function returns named by Sony's image: `name` written on
    /// its entry of `errors` (`code` its value, `0x80B80002`) with `source`, a
    /// [`Source::SonyName`], or [`Source::Reading`] where Sony's table holds no code (ATL-58);
    /// a code the list does not hold yet is added to it, with `returned`,
    /// the source that ties it to the function (a reading of where it is returned). The step's
    /// proposal, taken as it is (`ErrorNameProposal::edit`).
    ErrorName {
        function: FunctionId,
        code: String,
        name: String,
        source: Source,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        returned: Option<Source>,
    },
    /// A person's match of the function to a FreeBSD page.
    FreebsdPage {
        function: FunctionId,
        page: PageId,
        source: Source,
        /// The other parts the same source backs too (the form's "it also backs").
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        also: Vec<String>,
    },
    /// The integer arity within the measured bounds (ps4-abi decision-39).
    Arity {
        function: FunctionId,
        arity: u32,
        source: Source,
        /// The other parts the same source backs too (the form's "it also backs").
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        also: Vec<String>,
    },
    /// The function takes a variable list after the parameters its entry gives (`...`), which its
    /// prologue shows (ps4-abi ABI-6). Refused unless it is measured so. A chosen arity and the
    /// empty list of `(void)` go: a variadic function has no fixed count.
    Variadic {
        function: FunctionId,
        source: Source,
        /// The other parts the same source backs too (the form's "it also backs").
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        also: Vec<String>,
    },
    /// ATL-76: the function takes no argument, declared `(void)`: `params: []` written, where the
    /// count is settled at 0, measured exactly (the floor and the ceiling its source) or chosen 0
    /// within the bounds (the chosen arity's source). Refused where it is not, a floor above 0
    /// among them.
    NoArguments { function: FunctionId },
    /// A section of the matched FreeBSD page carried, or no longer. It rests on the match, whose
    /// source is the page's own (`FreebsdPage`, or the measurement that matched it).
    Carry {
        function: FunctionId,
        section: CarrySection,
        carried: bool,
        /// Carried with exactly these paragraphs (an errno-wrapper's ERRORS: these entries, by
        /// their keys), ticked on the manual page before it was accepted (ATL-55.8); `None` for
        /// those chosen by default.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        chosen: Option<Vec<String>>,
    },
    /// A paragraph of a carried section ticked, or no longer (ATL-2.3); a section not carried yet
    /// is carried with it.
    Paragraph {
        function: FunctionId,
        section: CarrySection,
        paragraph: String,
        ticked: bool,
    },
    /// A structure's name, by its layout key (`<library>:<nid>:arg<n>`).
    Structure {
        layout: String,
        name: String,
        source: Source,
    },
    /// A field of a structure: its name or type.
    Field {
        layout: String,
        index: usize,
        part: Part,
        text: String,
        source: Source,
    },
    /// A filler of a structure split at byte `at`: a field begins there.
    Split { layout: String, at: u64 },
    /// Field `index` merged with the one after it, into filler.
    Merge { layout: String, index: usize },
    // annotations/
    /// Customize variable.
    Local(CustomizeLocal),
    /// One value of a merged variable named alone, keyed by its register and usepoint (ATL-2.4).
    Value {
        function: FunctionId,
        storage: Storage,
        name: String,
        source: Source,
    },
    /// ATL-45: a local split by a person, in one edit: each part a definition (a register value,
    /// by its key) or a range of a stack slot, named and typed; parts sharing a name are one
    /// variable; an empty name takes a part back. Every part rests on `source`.
    SplitLocal {
        function: FunctionId,
        parts: Vec<SplitPart>,
        source: Source,
    },
    /// A structure of the image shown, a type a local may take (annotations/, ATL-2.4).
    ImageStructure {
        function: FunctionId,
        name: String,
        size: u64,
        source: Source,
    },
    /// A name for an unexported function start, by the C of `function`: a call or a passing of
    /// it, or its own. With a prototype (ATL-39), its prototype too, backed by the same source;
    /// `None` leaves the prototype as it is, and an empty return type takes it away. A description
    /// is for reading only, backed by the same source; it needs no chosen name.
    Label {
        function: FunctionId,
        address: u64,
        name: String,
        source: Source,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        prototype: Option<InternalPrototype>,
        /// `None` leaves the description; an empty string removes it. Backed by `source`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        description: Option<String>,
    },
    /// A structure laid over `[at, at + size)` of the image's data.
    Global {
        function: FunctionId,
        at: u64,
        size: u64,
        name: String,
        source: Source,
    },
    /// One value laid over `[at, at + size)` of the image's data, no fields: its name or its type.
    GlobalScalar {
        function: FunctionId,
        at: u64,
        size: u64,
        part: Part,
        text: String,
        source: Source,
    },
    /// A variable of its own at `at` of the image's data, `size` bytes, its name and its type
    /// (`None`: no type; a pointer, `struct T *`, to a structure named or not yet defined) in one
    /// edit, both backed by `source`: a new one, the one there renamed or retyped, or an instance
    /// of a structure there made one value (its structure kept). An empty name takes away whatever
    /// global is named at `at`, its bytes unnamed again. With `structure` (owner, 2026-10-16), the
    /// structure it points to is made in the same edit, a structure of the image with no instance
    /// and the variable typed a pointer to it (`struct <name> *`). With `observed`, its first
    /// fields come from accesses through that global's loaded value (ATL-92).
    GlobalVariable {
        function: FunctionId,
        at: u64,
        size: u64,
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ty: Option<String>,
        source: Source,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        structure: Option<NewStructure>,
    },
    /// A data object the image exports (`library` `None`) or imports from `library`, by its NID:
    /// its name and its type (none: no type), in names/ (ATL-16), both backed by `source`. An
    /// empty name removes it.
    Object {
        function: FunctionId,
        nid: String,
        library: Option<String>,
        name: String,
        ty: Option<String>,
        /// A pointed-to structure made with the object in one edit.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        structure: Option<NewStructure>,
        source: Source,
    },
    /// An instance at `at` of the structure `structure` of the image's annotations/, `count` of
    /// them one after the other (ATL-40): the variable's own name, its size and fields its
    /// structure's. Typed again it renames, retypes or recounts it; an empty name removes it.
    GlobalInstance {
        function: FunctionId,
        at: u64,
        structure: String,
        name: String,
        count: u64,
        source: Source,
    },
    /// A field of the structure laid at `at`: its name or its type, `offset` bytes in.
    GlobalField {
        function: FunctionId,
        at: u64,
        offset: u64,
        size: u64,
        part: Part,
        text: String,
        source: Source,
    },
    /// A structure of the image's annotations/ changed (ATL-42): a field added, rewritten, split,
    /// merged or removed, its size, its name. The image is the one `function` is in.
    Restructure {
        function: FunctionId,
        structure: String,
        change: StructureChange,
    },
    // constants
    /// A value of a set of constants, with its name.
    ConstantValue {
        library: String,
        set: String,
        value: i64,
        name: String,
        source: Source,
        /// The constant that the name is taken from ([`Source::SonyConstant`]); `None` keeps none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name_source: Option<Source>,
        /// The person's note on it (ATL-85): no source; `None` keeps none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
        /// A value of the person's edited in place (the family panel): the value it was, its row
        /// held to the rules a set's rows are ([`RowsAsk`]) and the set's other names, refused at
        /// `value`, `name` or `source`. A value changed is the value it was named no more and
        /// this one named, in one edit, one Undo. Only a value of the person's is edited: one a
        /// FreeBSD header defines is refused.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        was: Option<i64>,
    },
    /// A new set, with no values yet (ATL-2.6), and its base (decision-24): a set of one's own is
    /// refused without one, at `base`; a name a pinned FreeBSD header declares takes none.
    ConstantNew {
        library: String,
        set: String,
        kind: SetKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        base: Option<String>,
    },
    ConstantKind {
        library: String,
        set: String,
        kind: SetKind,
    },
    /// The set's base changed after it is made (decision-24): the fixed-width integer its header's
    /// typedef names, held to the places its bindings reach as check holds it, with the source it
    /// rests on.
    ConstantBase {
        library: String,
        set: String,
        base: String,
        source: Source,
    },
    /// The set's values from a FreeBSD header's family, or no family (`None`). It cites the
    /// pinned tree's header, which is its source.
    ConstantFrom {
        library: String,
        set: String,
        from: Option<Family>,
    },
    /// A person's value named no more.
    ConstantRemoveValue {
        library: String,
        set: String,
        value: i64,
    },
    /// The set bound to what it names, with the source the binding rests on.
    ConstantBind {
        library: String,
        set: String,
        target: BindTarget,
        source: Source,
    },
    ConstantUnbind {
        library: String,
        set: String,
        target: BindTarget,
    },
    /// The set removed, with its bindings.
    ConstantRemove { library: String, set: String },
    /// The set of the person's renamed `to` (decision-24: a set is a type): its entry, every
    /// binding of it, a binding to its type, and every place names/ spells its name (what a
    /// function returns, a parameter's type, a field's) follow in one edit, one Undo, their
    /// sources kept. Refused as check refuses a set's name (`set-twice`, `set-name-taken`,
    /// `bad-set`), at `to`; a set whose name a pinned FreeBSD header declares is that header's,
    /// and refused.
    ConstantRename {
        library: String,
        set: String,
        to: String,
    },
    /// A set made whole in one edit (ATL-15): its kind, its family, the person's values, and the
    /// binding, each value and the binding resting on `source`.
    ConstantMake {
        library: String,
        set: String,
        kind: SetKind,
        /// Its base (decision-24): a set of one's own is refused without one, at `base`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        base: Option<String>,
        from: Option<Family>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        values: Vec<NamedValue>,
        bind: Option<BindTarget>,
        source: Option<Source>,
    },
    /// ATL-85: a set of one's own made whole from its rows in one edit, in the family panel: its
    /// kind and base (decision-24: a typedef of it), the family's note, each row a value with its
    /// own source and the person's note (no source), and either the step whose type it becomes
    /// (`of`: what a function returns, or an argument's type, spelled as the set) or a binding
    /// (`bind`, Constants' argument), resting on `source`. Every row is held to the rules a set's
    /// values are ([`RowsAsk`]) first: a refusal names its row and field (`rows[2].source`), and
    /// nothing is written while one stands. Undo takes it back whole.
    ConstantOwn {
        library: String,
        set: String,
        kind: SetKind,
        base: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
        rows: Vec<ValueRow>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        of: Option<OwnFor>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bind: Option<BindTarget>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source: Option<Source>,
    },
    /// A page listed under SEE ALSO of the function's manual page, or no longer (ATL-2.9). A
    /// reference between pages: it takes no source.
    SeeAlso {
        function: FunctionId,
        /// `name(section)`.
        page: String,
        listed: bool,
    },
    /// The function judged ready, or no longer: a person's judgement, it takes no source.
    Ready { function: FunctionId, ready: bool },
    /// The person's note on the function: the entry's `note` in names/, a reminder of the
    /// person's own (what to come back to, and why), at any step and on a ready function too. It
    /// takes no source and claims nothing: no header, manual page or site carries it, and it
    /// changes neither the entry's `ready`, `when` nor `from`. Its lines are kept as typed, the
    /// trailing blanks dropped; an empty text takes the note away. Refused where the function is
    /// not named yet, or the note says that already.
    Note { function: FunctionId, text: String },
    /// Suggestion `rank` for a parameter taken (ATL-6): its name, the type where an origin gives
    /// one, and every origin's source, as the suggestion lists them ([`FillIn::suggestions`]).
    TakeSuggestion {
        function: FunctionId,
        index: usize,
        rank: u32,
    },
    /// A parameter named after the first name its argument's flow proposes ([`FillIn::flow`]),
    /// with the chain as its source (ATL-6).
    AcceptFlow { function: FunctionId, index: usize },
    /// The argument a layout is of bound to candidate `rank` of the named structures that may be
    /// its type ([`Layout::candidates`]), its strongest evidence the binding's source (ATL-6).
    BindStructure { layout: String, rank: u32 },
    /// A field added after the last of the structure bound to the layout, named by its offset,
    /// which the measurement backs (ATL-6).
    AddField { layout: String },
    /// The structure bound to the layout declared opaque, its fields dropped, or laid out again
    /// from filler (ATL-6).
    Opaque { layout: String, opaque: bool },
    /// The size of the structure bound to the layout, where no measurement gives it: the constant
    /// length the library hands on together with the pointer (atl-107.95). `source` is a reading
    /// ([`Source::Reading`], [`Source::ModelReading`]) of the instruction that sets the length.
    /// Held to the code: the constant must be `size`, go with that very pointer into one call, and
    /// nothing known of the structure may say another size. A structure without fields is laid out
    /// from filler to `size`; one whose fields end before it gets filler for the rest.
    StructureSize {
        layout: String,
        size: u64,
        source: Source,
    },
    /// The structure bound to the layout judged ready, or no longer ([`Layout::ready`]): a
    /// person's judgement, it takes no source (ATL-8).
    StructureReady { layout: String, ready: bool },
    /// The structure bound to the layout marked unsure, or no longer ([`Layout::unsure`]): a
    /// person's doubt, it takes no source (ATL-8).
    StructureUnsure { layout: String, unsure: bool },
    /// Field `index` of the structure bound to the layout removed (ATL-8).
    RemoveField { layout: String, index: usize },
    /// FreeBSD's layout ([`Layout::freebsd`]) written over the structure bound to the layout, each
    /// field with its `freebsd` source, the header's line (ps4-abi decision-20, ATL-8).
    TakeFreebsd { layout: String },
    /// The adjacent candidate ranges `[start, middle)` and `[middle, end)` of the image's module
    /// state merged into one structure over `[start, end)` named `name` (ps4-abi ABI-136.9, ATL-8);
    /// `function` selects the image, as [`Edit::Global`]'s does.
    MergeRanges {
        function: FunctionId,
        start: u64,
        middle: u64,
        end: u64,
        name: String,
        source: Source,
    },
    /// An image structure a function hands out moved to Structures (decision-18): names/ binds
    /// the structure of the image laid where the function's returned pointer points to the layout
    /// measured of what it returns, `layout` (`<library>:<nid>:ret`), under its name and with the
    /// source it was laid with; its fields' names and types are proposed there, each with its
    /// source; the function's return type becomes a pointer to it, sourced by the measurement.
    MoveToStructures { layout: String },
    /// ATL-66.7 (decision-20): the entry of `function` on the platform `from` the project holds,
    /// as it applies there, written as this platform's entry, recorded as taken from `from`, its
    /// sources kept, with the structures bound to its arguments that this platform has no entry
    /// of ([`OtherSide::entry`]). Its own judgement (ready) and words (note) are not taken.
    /// Refused where a measurement of this platform contradicts it, naming the measurement.
    Take { function: FunctionId, from: String },
    /// ATL-73 (decision-20, a take sent from this side): this platform's entry of `function` taken
    /// into the platform `to`'s names in one step, without switching, by the take's own path
    /// ([`OtherSide::send`]): `from` naming this platform, ready there where every measured fact
    /// is the same and it is ready here. Refused where `to`'s measurement contradicts it.
    TakeThere { function: FunctionId, to: String },
    /// Every file with edits written, and those changed on disk that the person chose to overwrite.
    Save { confirmed: Vec<String> },
    /// The last edit of the session since the last save taken back (ATL-2.8).
    Undo,
    /// The last edit taken back done again.
    Redo,
    /// Every unsaved edit dropped.
    Discard,
}

impl Edit {
    /// Every kind of edit, as [`Edit::family`] names it.
    pub const FAMILIES: [&'static str; 64] = [
        "reading_open",
        "batch",
        "function_name",
        "param",
        "returns",
        "doc",
        "returns_doc",
        "error",
        "error_name",
        "freebsd_page",
        "arity",
        "variadic",
        "no_arguments",
        "carry",
        "paragraph",
        "structure",
        "field",
        "split",
        "merge",
        "local",
        "value",
        "split_local",
        "image_structure",
        "label",
        "global",
        "global_scalar",
        "global_variable",
        "global_instance",
        "global_field",
        "restructure",
        "object",
        "constant_value",
        "constant_new",
        "constant_kind",
        "constant_base",
        "constant_from",
        "constant_remove_value",
        "constant_bind",
        "constant_unbind",
        "constant_remove",
        "constant_rename",
        "constant_make",
        "constant_own",
        "see_also",
        "ready",
        "note",
        "take_suggestion",
        "accept_flow",
        "bind_structure",
        "add_field",
        "opaque",
        "structure_size",
        "structure_ready",
        "structure_unsure",
        "remove_field",
        "take_freebsd",
        "merge_ranges",
        "move_to_structures",
        "take",
        "take_there",
        "save",
        "undo",
        "redo",
        "discard",
    ];

    /// One answer's edits, keeping a single edit in its established form.
    pub fn together(mut edits: Vec<Edit>) -> Self {
        if edits.len() == 1 {
            edits.pop().expect("one edit")
        } else {
            Self::Batch { edits }
        }
    }

    /// The kind of edit this is.
    pub fn family(&self) -> &'static str {
        match self {
            Edit::ReadingOpen { .. } => "reading_open",
            Edit::Batch { .. } => "batch",
            Edit::FunctionName { .. } => "function_name",
            Edit::Param { .. } => "param",
            Edit::Returns { .. } => "returns",
            Edit::Doc { .. } => "doc",
            Edit::ReturnsDoc { .. } => "returns_doc",
            Edit::Error { .. } => "error",
            Edit::ErrorName { .. } => "error_name",
            Edit::FreebsdPage { .. } => "freebsd_page",
            Edit::Arity { .. } => "arity",
            Edit::Variadic { .. } => "variadic",
            Edit::NoArguments { .. } => "no_arguments",
            Edit::Carry { .. } => "carry",
            Edit::Paragraph { .. } => "paragraph",
            Edit::Structure { .. } => "structure",
            Edit::Field { .. } => "field",
            Edit::Split { .. } => "split",
            Edit::Merge { .. } => "merge",
            Edit::Local(_) => "local",
            Edit::Value { .. } => "value",
            Edit::SplitLocal { .. } => "split_local",
            Edit::ImageStructure { .. } => "image_structure",
            Edit::Label { .. } => "label",
            Edit::Global { .. } => "global",
            Edit::GlobalScalar { .. } => "global_scalar",
            Edit::GlobalVariable { .. } => "global_variable",
            Edit::GlobalInstance { .. } => "global_instance",
            Edit::GlobalField { .. } => "global_field",
            Edit::Restructure { .. } => "restructure",
            Edit::Object { .. } => "object",
            Edit::ConstantValue { .. } => "constant_value",
            Edit::ConstantNew { .. } => "constant_new",
            Edit::ConstantKind { .. } => "constant_kind",
            Edit::ConstantBase { .. } => "constant_base",
            Edit::ConstantFrom { .. } => "constant_from",
            Edit::ConstantRemoveValue { .. } => "constant_remove_value",
            Edit::ConstantBind { .. } => "constant_bind",
            Edit::ConstantUnbind { .. } => "constant_unbind",
            Edit::ConstantRemove { .. } => "constant_remove",
            Edit::ConstantRename { .. } => "constant_rename",
            Edit::ConstantMake { .. } => "constant_make",
            Edit::ConstantOwn { .. } => "constant_own",
            Edit::SeeAlso { .. } => "see_also",
            Edit::Ready { .. } => "ready",
            Edit::Note { .. } => "note",
            Edit::TakeSuggestion { .. } => "take_suggestion",
            Edit::AcceptFlow { .. } => "accept_flow",
            Edit::BindStructure { .. } => "bind_structure",
            Edit::AddField { .. } => "add_field",
            Edit::Opaque { .. } => "opaque",
            Edit::StructureSize { .. } => "structure_size",
            Edit::StructureReady { .. } => "structure_ready",
            Edit::StructureUnsure { .. } => "structure_unsure",
            Edit::RemoveField { .. } => "remove_field",
            Edit::TakeFreebsd { .. } => "take_freebsd",
            Edit::MergeRanges { .. } => "merge_ranges",
            Edit::MoveToStructures { .. } => "move_to_structures",
            Edit::Take { .. } => "take",
            Edit::TakeThere { .. } => "take_there",
            Edit::Save { .. } => "save",
            Edit::Undo => "undo",
            Edit::Redo => "redo",
            Edit::Discard => "discard",
        }
    }
}

/// The session's edits since the last save, as Undo and Redo see them: what each would take
/// back or do again, the last first; `saved` where a save wrote what it held. A save writes
/// every file whose check passes (ATL-62): the edits of a file it refused stay, in their order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct History {
    pub undo: Vec<String>,
    pub redo: Vec<String>,
    pub saved: bool,
    /// What the last save did, file by file, until the next edit, Undo, Redo or Discard
    /// (ATL-62, board `Saving`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_save: Option<SaveReport>,
}

impl History {
    /// Why an undo is refused now, where it is.
    pub fn undo_refused(&self) -> Option<Refusal> {
        self.undo.is_empty().then(|| Refusal::Refused {
            field: None,
            why: if self.saved {
                "the file is written: a save is not undone".into()
            } else {
                "nothing to undo".into()
            },
        })
    }

    pub fn redo_refused(&self) -> Option<Refusal> {
        self.redo.is_empty().then(|| Refusal::Refused {
            field: None,
            why: "nothing to redo".into(),
        })
    }
}

/// An edit made against the revision it was read at; another revision is refused as `Stale`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Command {
    pub against: Revision,
    pub edit: Edit,
}

/// A command's answer: the revision it made.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Applied {
    pub revision: Revision,
    pub message: String,
}

/// The one application API. Queries are pure reads for one revision; commands change the project
/// and name what they change by identity. `Send`, so a front end may ask it on a thread of its
/// own (ATL-13).
pub trait Atlas: Send {
    fn revision(&self) -> Revision;
    fn functions(&self) -> Vec<(FunctionId, String)>;
    fn function_c(&self, at: Revision, function: &FunctionId) -> Result<FunctionC, Refusal>;
    fn call_card(&self, at: Revision, call: &CallAt) -> Result<CallCard, Refusal>;
    fn token_menu(&self, at: Revision, token: &TokenAt) -> Result<TokenMenu, Refusal>;
    fn customize_form(&self, at: Revision, local: &LocalId) -> Result<CustomizeForm, Refusal>;
    fn steps(&self, at: Revision, function: &FunctionId) -> Result<Steps, Refusal>;
    /// The reading gate for people and models. Failure to read C is a refusal, never completeness.
    fn reading(&self, at: Revision, function: &FunctionId) -> Result<Reading, Refusal>;
    /// Next returned function or bottom-up recursion group in these libraries. Empty means
    /// nothing left. Each identity retains its platform and firmware; names never identify it.
    fn next_function(&self, at: Revision, libraries: &[String]) -> Result<NextFunction, Refusal>;
    /// The same queue with run-local attempts omitted. This changes no reading or review mark.
    /// Attempted members are removed only after whole recursion groups have been prioritized.
    fn next_function_after(
        &self,
        at: Revision,
        libraries: &[String],
        attempted: &[ReviewFunctionId],
    ) -> Result<NextFunction, Refusal> {
        if attempted.is_empty() {
            self.next_function(at, libraries)
        } else {
            Err(Refusal::Refused {
                field: None,
                why: "run-local queue cursor unavailable".into(),
            })
        }
    }

    /// The common target queue for MCP and describe, with run-local attempts omitted after
    /// recursion groups are prioritized. Explicit targets retain their order where edges allow.
    fn next_function_selected(
        &self,
        at: Revision,
        selection: &NextFunctionSelection,
        attempted: &[ReviewFunctionId],
    ) -> Result<NextFunction, Refusal> {
        match selection {
            NextFunctionSelection::Libraries(libraries) => {
                self.next_function_after(at, libraries, attempted)
            }
            _ => Err(Refusal::Refused {
                field: None,
                why: "target queue unavailable".into(),
            }),
        }
    }

    fn manual(&self, at: Revision, page: &PageId) -> Result<ManualPage, Refusal>;
    fn versions(&self, at: Revision, library: &str) -> Result<Versions, Refusal>;
    /// A library's API structures (ATL-2.5).
    fn layouts(&self, at: Revision, library: &str) -> Result<Layouts, Refusal>;
    /// An API structure by its key.
    fn layout(&self, at: Revision, key: &str) -> Result<Layout, Refusal>;
    fn layout_steps(&self, at: Revision, key: &str) -> Result<StepList, Refusal>;
    /// What is proposed for the structure's name (`field: None`) or a field's name and type.
    fn layout_proposals(
        &self,
        at: Revision,
        key: &str,
        field: Option<usize>,
    ) -> Result<Proposals, Refusal>;
    /// ATL-55.9: edits tried in order over the session and put back, nothing of them kept: what
    /// an API structure's definition or a function's C would read after them (a step card's
    /// after-preview). A refused edit is answered with its refusal; the revision stays.
    fn try_edits(&self, at: Revision, trial: &EditTrial) -> Result<Tried, Refusal>;
    /// The measured candidate ranges of a library's module state.
    fn module_state(&self, at: Revision, library: &str) -> Result<Vec<Range>, Refusal>;
    fn range_steps(
        &self,
        at: Revision,
        library: &str,
        start: u64,
        end: u64,
    ) -> Result<StepList, Refusal>;
    /// ATL-55.9: a candidate range whole: its accesses, the functions that make them, what hands
    /// it out.
    fn range_detail(
        &self,
        at: Revision,
        library: &str,
        start: u64,
        end: u64,
    ) -> Result<RangeDetail, Refusal>;
    // ATL-2.3, the function view.
    /// A library's functions, grouped, narrowed as asked.
    fn function_list(&self, at: Revision, query: &ListQuery) -> Result<FunctionList, Refusal>;
    fn declaration(&self, at: Revision, function: &FunctionId) -> Result<Declaration, Refusal>;
    /// What bears on a step, and only that.
    fn step_evidence(&self, at: Revision, step: &StepAt) -> Result<Vec<EvidenceEntry>, Refusal>;
    /// A step's form.
    fn fill_in(&self, at: Revision, step: &StepAt) -> Result<FillIn, Refusal>;
    fn carry(&self, at: Revision, function: &FunctionId) -> Result<CarryView, Refusal>;
    fn source_form(&self, at: Revision, of: &FormFor) -> Result<SourceForm, Refusal>;
    /// What a pick would write, or the field refused; a check, not an edit.
    fn check_source(&self, at: Revision, ask: &CheckAsk) -> Result<Checked, Refusal>;
    /// A library's constant sets, and the arguments callers pass constants to with none (ATL-2.6).
    fn constants(&self, at: Revision, library: &str) -> Result<ConstantList, Refusal>;
    fn constant_set(&self, at: Revision, library: &str, set: &str) -> Result<ConstantSet, Refusal>;
    /// ATL-85: the refusals of a set's rows as typed, each at its row and field, before anything
    /// is written: what [`Edit::ConstantOwn`] would be refused for. Empty where none stands.
    /// Nothing changes: the revision stays.
    fn value_rows(&self, at: Revision, ask: &RowsAsk) -> Result<RowsChecked, Refusal>;
    /// What a family yields, held to what callers pass `argument` where one is given.
    fn constant_family(
        &self,
        at: Revision,
        library: &str,
        family: &Family,
        argument: Option<&(FunctionId, usize)>,
    ) -> Result<FamilyYield, Refusal>;
    /// One argument whole: what callers pass, the set bound, the sets and the FreeBSD families
    /// proposed, and what a new set for it is filled with (ATL-15).
    fn constant_argument(
        &self,
        at: Revision,
        argument: &(FunctionId, usize),
    ) -> Result<ArgumentDetails, Refusal>;
    /// The headers of `tree` a parameter's name proposes.
    fn constant_headers(
        &self,
        at: Revision,
        library: &str,
        tree: &str,
        argument: &(FunctionId, usize),
    ) -> Result<Vec<HeaderProposal>, Refusal>;
    /// The values of each argument of `function` callers pass constants to or a set is bound to,
    /// for its row in the function view.
    fn arg_values(&self, at: Revision, function: &FunctionId) -> Result<Vec<ArgValues>, Refusal>;
    /// The project open, as the launcher shows it (ATL-2.7). Cheap: its progress is
    /// [`Atlas::progress`].
    fn project(&self, at: Revision) -> Result<Project, Refusal>;
    /// How far each library of the project is named (ATL-31), computed apart from every other
    /// query: an answer with libraries still `computing` is asked again.
    fn progress(&self, at: Revision) -> Result<ProjectProgress, Refusal>;
    /// Every function with a person's note ([`Edit::Note`]) in the libraries of the session's
    /// platform, or in `library` alone where one is given, unsaved edits included: by library,
    /// then in the order of its names file. What the palette's "Functions with a note", the
    /// queue's mark and `atlas-cli notes` read, one path.
    fn notes(&self, at: Revision, library: Option<&str>) -> Result<Vec<FunctionNote>, Refusal>;
    /// A change of the project's settings, made against the revision it was read at. Applied,
    /// it bumps the revision.
    fn configure(&mut self, configure: Configure) -> Configured;
    /// ATL-55.10 (board `ProjectDialogs`): what the store at `path` holds, read and nothing
    /// changed, so a store is checked before the project is pointed at it; one that cannot be
    /// read is refused naming the field `store`.
    fn store_at(&self, at: Revision, path: &str) -> Result<Store, Refusal>;
    /// ATL-59.26 (board `ProjectDialogs`, "Read from the dump"): what the firmware dump at `path`
    /// says of itself, read and nothing copied, as the add-firmware job reads it before it copies
    /// ([`DumpRead`]); one that cannot be read is refused naming the field `dump`.
    fn dump_at(&self, at: Revision, path: &str) -> Result<DumpRead, Refusal>;
    /// A function's manual page and the FreeBSD page matched for it.
    fn pages_of(&self, at: Revision, function: &FunctionId) -> Result<FunctionPages, Refusal>;
    /// What Undo and Redo would take back or do again now (ATL-2.8).
    fn history(&self, at: Revision) -> Result<History, Refusal>;
    /// Every file with unsaved edits, by its library (ATL-20): what quitting would lose.
    fn unsaved(&self, at: Revision) -> Result<Unsaved, Refusal>;
    // ATL-2.4, the code view.
    fn listing(&self, at: Revision, function: &FunctionId) -> Result<Listing, Refusal>;
    /// Bounded assembly from a decoded instruction start, including code outside functions.
    fn assembly_range(
        &self,
        at: Revision,
        range: &AssemblyRange,
    ) -> Result<AssemblyListing, Refusal> {
        if at != self.revision() {
            return Err(Refusal::Stale {
                now: self.revision(),
            });
        }
        Err(Refusal::NotFound {
            why: format!("assembly range of {} unavailable", range.library),
        })
    }
    /// The card of the call line `call.line` of the listing makes (`call.call` is 0).
    fn listing_card(&self, at: Revision, call: &CallAt) -> Result<CallCard, Refusal>;
    fn listing_menu(&self, at: Revision, token: &TokenAt) -> Result<TokenMenu, Refusal>;
    /// Where a call of the C or a line of the listing leads; nothing changes.
    fn follow(&self, at: Revision, view: View, call: &CallAt) -> Result<Followed, Refusal>;
    /// ATL-103: the function of `library`'s image, on the session's platform, that `address` lies
    /// in, opened as a call to its start is followed; refused, saying why, where it lies in no
    /// function the image lists. Nothing changes.
    fn function_at(&self, at: Revision, library: &str, address: u64)
        -> Result<FunctionAt, Refusal>;
    /// The C with pending local, global, split or value names tried, nothing kept.
    fn trial(&self, at: Revision, ask: &TrialAsk) -> Result<Vec<CodeLine>, Refusal>;
    /// ATL-45: a local's split panel: its definitions and uses, or its ranges, from the
    /// instructions.
    fn split_panel(&self, at: Revision, local: &LocalId) -> Result<SplitPanel, Refusal>;
    /// What a global token proposes: its range and its field.
    fn global_proposal(&self, at: Revision, token: &TokenAt) -> Result<GlobalProposal, Refusal>;
    /// What a type the C names is, as the decompiler is told it, and where that comes from
    /// (ATL-23); a field's card is its structure's.
    fn type_card(&self, at: Revision, ty: &TypeAt) -> Result<TypeCard, Refusal>;
    /// A function's summary card, above its C (ATL-30).
    fn summary(&self, at: Revision, function: &FunctionId) -> Result<Summary, Refusal>;
    /// ATL-59.10: every function of `library` whose code touches the global at `address`, each
    /// access with what it does, from measured/'s globals scan.
    /// The originating globals and offsets of this dereference, from its instructions.
    /// Empty when no global load can be traced to it; the UI explains that limit.
    fn pointer_targets(
        &self,
        at: Revision,
        view: View,
        token: &TokenAt,
    ) -> Result<Vec<PointerTarget>, Refusal>;
    /// Every instruction accessing this offset through this one global's loads.
    fn pointer_accesses(
        &self,
        at: Revision,
        target: &PointerTarget,
    ) -> Result<Vec<PointerAccess>, Refusal>;
    fn touches(&self, at: Revision, library: &str, address: u64) -> Result<Touches, Refusal>;
    /// Measured global accesses overlapping an explicit data range, in the selected platform,
    /// firmware and image. No binary scan or decompilation is needed.
    fn data_xrefs(&self, at: Revision, ask: &DataXrefsAsk) -> Result<DataXrefs, Refusal> {
        let now = self.revision();
        if at != now {
            return Err(Refusal::Stale { now });
        }
        ask.end()?;
        Err(Refusal::NotFound {
            why: "data cross-references are not available".into(),
        })
    }
    /// The constants of the system's own files that `ask` finds, at the platform and firmware that
    /// `library` is read at: at most 20, each with the source its name is taken by (decision-25
    /// amended 2027-01-01). Refused where no store is read or it holds none.
    fn sony_constants(
        &self,
        at: Revision,
        library: &str,
        ask: &ConstantSearch,
    ) -> Result<SonyConstants, Refusal> {
        let now = self.revision();
        if at != now {
            return Err(Refusal::Stale { now });
        }
        let _ = (library, ask);
        Err(Refusal::NotFound {
            why: "the constants of the system's files are not available".into(),
        })
    }
    /// ATL-84: every call site of `function`, by source (its own image, the other libraries of
    /// the store, each caller corpus), each with what the measurement records there: read from
    /// the cross-reference index and the measurement, nothing decompiled. A caller's code is read
    /// when its [`CallSite::opens`] is asked for, as any function's is.
    fn call_sites(&self, at: Revision, function: &FunctionId) -> Result<CallSites, Refusal>;
    /// Call sites of the function containing an address in one measured image. Omitting the
    /// image uses the base. This read does not supply a navigation target in another image.
    fn call_sites_at(
        &self,
        at: Revision,
        library: &str,
        image: Option<&str>,
        address: u64,
    ) -> Result<CallSites, Refusal> {
        let now = self.revision();
        if at != now {
            return Err(Refusal::Stale { now });
        }
        if let Some(image) = image {
            FunctionId::in_image(library, "", image).require_base_image()?;
        }
        let function = self.function_at(at, library, address)?;
        self.call_sites(at, &function.function)
    }
    /// ATL-84: a caller's C as an earlier run of the app decompiled it and kept it on this
    /// machine, read without decompiling or checking anything, so it is shown while
    /// [`Atlas::function_c`] is asked; not found where none is kept (a function of a library, a
    /// caller never decompiled, one whose decompiling code changed since).
    fn kept_c(&self, at: Revision, function: &FunctionId) -> Result<FunctionC, Refusal>;
    /// ATL-84: whether the [`Atlas::kept_c`] of `function` is the C decomp is told for now:
    /// false where what the libraries name for its image changed since it was kept, and
    /// [`Atlas::function_c`] decompiles it again; not found where none is kept.
    fn kept_current(&self, at: Revision, function: &FunctionId) -> Result<bool, Refusal>;
    /// ATL-59.12: what a [`Job::Find`] for `ask` found, once it finished at this revision; refused
    /// as not found before.
    fn library_find(&self, at: Revision, ask: &FindAsk) -> Result<LibraryFound, Refusal>;
    /// An unexported function (`fn_<address>`) as its Name dialog shows it (ATL-39): its name and
    /// prototype, what measured/ says of its parameters, its callers, and the names proposed.
    fn internal(&self, at: Revision, function: &FunctionId) -> Result<Internal, Refusal>;
    /// The structures of the image `function` is in, from its annotations/ (ATL-42).
    fn image_structures(
        &self,
        at: Revision,
        function: &FunctionId,
    ) -> Result<ImageStructures, Refusal>;
    /// One structure of an image as its field table shows it (ATL-42).
    fn image_structure(&self, at: Revision, of: &StructureAt) -> Result<ImageStructure, Refusal>;
    /// The bytes a field of the type `of` holds in a structure of its image (ATL-44): a pointer 8,
    /// `int [11]` 44, a structure of the image its size; `None` where this tool cannot say, the
    /// size then a person's. The one size the check holds a field's type to.
    fn field_type_size(&self, at: Revision, of: &TypeSizeAt) -> Result<Option<u64>, Refusal>;
    // ATL-17, the live preview.
    /// A library's headers generated from the names as they are now, unsaved edits included.
    fn header(&self, at: Revision, library: &str) -> Result<HeaderPreview, Refusal>;
    /// The site's file at `path` generated from the names as they are now.
    fn preview_page(&self, at: Revision, path: &str) -> Result<PreviewFile, Refusal>;
    /// Where the site has `function`'s page: its own, else its library's.
    fn preview_url(&self, at: Revision, function: &FunctionId) -> Result<String, Refusal>;
    /// ATL-55.4: a function's part of what the generator writes now, unsaved edits included: its
    /// lines of its header and its manual page, by the generator's own code.
    fn result(&self, at: Revision, function: &FunctionId) -> Result<FunctionResult, Refusal>;
    /// ATL-55.4: an edit of a function's entry tried and not applied: what its result would
    /// become, by the same code as [`Atlas::result`]; a refused edit is answered with the command's
    /// refusal. Nothing changes: the revision stays.
    fn preview_edit(&self, at: Revision, edit: &Edit) -> Result<EditPreview, Refusal>;
    /// ATL-51: the pull request under review, once a [`Job::Review`] has finished; none before.
    /// ATL-72: or the working tree, once a [`Job::ReviewChanges`] has, with the commits a
    /// [`Job::Commit`] made from it. atl-107.65: a pull request opened before its checks ended
    /// ([`Atlas::open_review`]) says which have not ([`Review::pending`]), and is asked again at the
    /// same revision until nothing of it is to come.
    fn review(&self, at: Revision) -> Result<Review, Refusal>;
    /// One change of the review opened: its function's header, manual page and C before and
    /// after.
    fn review_detail(&self, at: Revision, change: usize) -> Result<ReviewDetail, Refusal>;
    /// Whether `ask` of the review is answered at once now (atl-107.65). Where it is not, it is
    /// being read from then on, before anything read ahead, and asked again; one not asked again
    /// is dropped. The query itself waits for its answer.
    fn review_ready(&self, _at: Revision, _ask: &ReviewAsk) -> Result<bool, Refusal> {
        Ok(true)
    }
    /// The pull request a running [`Job::Review`] has listed, opened before its checks end
    /// (atl-107.65): the session's review from then on, which [`Atlas::finish_job`] completes.
    fn open_review(&mut self, _job: JobId) -> Result<Applied, Refusal> {
        Err(Refusal::Refused {
            field: None,
            why: "a review opens when its job has finished".into(),
        })
    }
    /// Every open pull request of the project's orbdata origin and its current function marks.
    fn pull_requests(&self, _at: Revision) -> Result<Vec<PullRequestReview>, Refusal> {
        Err(Refusal::Refused {
            field: None,
            why: "pull request listing unavailable".into(),
        })
    }
    /// The open pull requests as far as they are known now (atl-107.65), without waiting for the
    /// host or for a history: [`Refusal::Loading`] until the host has named them, then each with
    /// its functions or `functions_pending`. Asked again while [`KnownPullRequests::is_pending`]
    /// is so; another `asked`, or a new revision, asks the host anew. Reading goes on only while
    /// this is asked.
    fn pull_requests_known(&self, at: Revision, _asked: u64) -> Result<KnownPullRequests, Refusal> {
        Ok(KnownPullRequests {
            pulls: self.pull_requests(at)?,
            asking: false,
        })
    }
    /// One batch function opened through the existing review detail path, on its own image.
    fn review_function_detail(
        &self,
        _at: Revision,
        _function: &ReviewFunctionId,
    ) -> Result<ReviewDetail, Refusal> {
        Err(Refusal::Refused {
            field: None,
            why: "function review details unavailable".into(),
        })
    }
    /// Complete after-C, choices and both sides' evidence, without computing a C alignment.
    /// `c` and `c_rows` are empty; Before/Diff consumers request `review_function_detail`.
    fn review_function_after(
        &self,
        _at: Revision,
        _function: &ReviewFunctionId,
    ) -> Result<ReviewDetail, Refusal> {
        Err(Refusal::Refused {
            field: None,
            why: "function review after view unavailable".into(),
        })
    }
    /// Every call site of a function of the open review, on the function's own platform and
    /// firmware, whatever the project is opened on ([`Atlas::call_sites`] answers for that).
    fn review_call_sites(
        &self,
        _at: Revision,
        _function: &ReviewFunctionId,
    ) -> Result<CallSites, Refusal> {
        Err(Refusal::Refused {
            field: None,
            why: "function review callers unavailable".into(),
        })
    }
    /// Revalidate the current heads and marks, then merge through the PR service.
    fn merge_review(&mut self, _merge: MergeReview) -> Result<Applied, Refusal> {
        Err(Refusal::Refused {
            field: None,
            why: "pull request merging unavailable".into(),
        })
    }
    /// Current decisions and retained history for every function of the opened pull request.
    fn review_functions(&self, _at: Revision) -> Result<Vec<ReviewFunction>, Refusal> {
        Err(Refusal::Refused {
            field: None,
            why: "function reviews unavailable".into(),
        })
    }
    /// Persist one person's decision in the project's review session store.
    fn mark_review(&mut self, _mark: MarkReview) -> Result<Applied, Refusal> {
        Err(Refusal::Refused {
            field: None,
            why: "function reviews unavailable".into(),
        })
    }

    /// One edit, applied or refused. Applied, it bumps the revision.
    fn command(&mut self, command: Command) -> Result<Applied, Refusal>;

    /// Apply one function's complete model submission atomically through the ordinary edit path.
    fn submit_function(&mut self, _submission: SubmitFunction) -> SubmitResult {
        Err(Refusal::Refused {
            field: None,
            why: "function submissions unavailable".into(),
        }
        .into())
    }
    /// Check every pending file before writing. A preflight refusal writes nothing and
    /// undoes and forgets the submission's single edit, retaining earlier pending edits.
    /// A write failure retains the session and reports written and unwritten files without
    /// attempting file restoration. Request failures are errors and imply no rollback.
    fn save_submission(&mut self, _against: Revision) -> Result<SubmissionSave, Refusal> {
        Err(Refusal::Refused {
            field: None,
            why: "submission saving unavailable".into(),
        })
    }

    /// Inspect the ordinary submission gate and pending C/reading without changing the session.
    fn preview_submit_function(&self, _submission: SubmitFunction) -> SubmitPreviewResult {
        Err(Refusal::Refused {
            field: None,
            why: "function submission previews unavailable".into(),
        }
        .into())
    }
    // ATL-12, the long jobs.
    /// A job started against a revision, or refused naming the field of its form (`dump`,
    /// `platform`, `firmware`, `dir`, `id`, `library`). Starting one changes nothing: the revision
    /// stays.
    fn start_job(&mut self, start: StartJob) -> Result<Started, Refusal>;
    /// A job that has ended, finished: one that succeeded applied, the revision bumped and its
    /// message the answer; one that failed or was cancelled refused, nothing changed. A job still
    /// running is refused.
    fn finish_job(&mut self, id: JobId) -> Result<Applied, Refusal>;
    // ATL-55.11, board `Firmware`: another firmware, for reading only (docs/ui/redesign.md 11.7).
    /// `library` at the project's firmware beside `other`: every function of either, compared by
    /// its measured facts. A firmware the library is not measured at, or the project's own, is
    /// refused. Nothing changes: the revision stays.
    fn firmware_comparison(
        &self,
        at: Revision,
        library: &str,
        other: &str,
    ) -> Result<FirmwareComparison, Refusal>;
    /// `function`'s C at the project's firmware beside its C at `other`, line by line. Refused as
    /// [`Atlas::firmware_comparison`] is, and where either side has no C.
    fn code_comparison(
        &self,
        at: Revision,
        function: &FunctionId,
        other: &str,
    ) -> Result<CodeComparison, Refusal>;
    /// ATL-55.11, board `Unnamed`: the NID `name` hashes to, so a name typed for an export is
    /// checked on every letter (an export's name must hash to its NID, docs/ui/redesign.md 11.5).
    /// Nothing changes: the revision stays.
    fn nid_of(&self, at: Revision, name: &str) -> Result<String, Refusal>;
    /// ATL-66.5: the session put on another platform the project holds, its names for that
    /// platform's firmware; refused while an edit is not saved (another names file opens) and for
    /// a platform the project does not hold. Applied, it bumps the revision.
    fn select(&mut self, select: Select) -> Result<Applied, Refusal>;
    /// ATL-66.5: `function`'s side on each other platform the project holds, by its NID. Nothing
    /// changes: the revision stays.
    fn other_sides(&self, at: Revision, function: &FunctionId) -> Result<Vec<OtherSide>, Refusal>;
    /// ATL-66.8: `library` on the platform the session is on beside `other`, a platform the
    /// project holds: every function of either, each with its measured facts on both. Refused for
    /// the session's own platform, a platform not held, and where the library is not measured on
    /// both. Nothing changes: the revision stays.
    fn platform_comparison(
        &self,
        at: Revision,
        library: &str,
        other: &str,
    ) -> Result<PlatformComparison, Refusal>;
    /// ATL-66.8: `function`'s C on the session's platform beside its C on `other`, aligned line
    /// by line as [`Atlas::code_comparison`] aligns two firmwares' (the answer's `firmware` and
    /// `other` name the two platforms). Refused as [`Atlas::platform_comparison`] is, and where
    /// either side does not export it or has no C.
    fn platform_code(
        &self,
        at: Revision,
        function: &FunctionId,
        other: &str,
    ) -> Result<CodeComparison, Refusal>;
    /// atl-107.73: the exported `function`'s instructions on the session's platform beside those on
    /// `other`, where they are the same, and every reference that differs. Refused for a function
    /// this platform does not export, the session's own platform and one the project does not hold;
    /// what the other platform lacks is an answer ([`CodeBeside`]).
    fn code_pairs(
        &self,
        at: Revision,
        function: &FunctionId,
        other: &str,
    ) -> Result<CodePairs, Refusal> {
        let now = self.revision();
        if at != now {
            return Err(Refusal::Stale { now });
        }
        Err(Refusal::NotFound {
            why: format!(
                "the code of {} on {other} is not available",
                function.function
            ),
        })
    }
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

    #[test]
    fn a_source_serialises_as_serve_s_pick() {
        let reading = Source::Reading {
            corpus: None,
            image: "libSceTiny.sprx".into(),
            at: "0x4".into(),
        };
        let v = serde_json::to_value(&reading).expect("serialises");
        assert_eq!(
            v,
            serde_json::json!({"kind": "reading", "image": "libSceTiny.sprx", "at": "0x4"})
        );
        let run: Source =
            serde_json::from_value(serde_json::json!({"kind": "console-run", "run": "r1"}))
                .expect("reads");
        assert_eq!(run, Source::ConsoleRun { run: "r1".into() });
        // Control: a pick of a kind names/ does not know is refused.
        assert!(serde_json::from_value::<Source>(
            serde_json::json!({"kind": "hearsay", "who": "a forum"})
        )
        .is_err());
    }

    /// The families `family` names, read from its arms in this file.
    fn families_named(source: &str) -> Vec<String> {
        let body = source
            .split("pub fn family(&self) -> &'static str {")
            .nth(1)
            .and_then(|rest| rest.split("\n    }\n").next())
            .expect("family's body");
        body.lines()
            .filter_map(|l| l.split("=> \"").nth(1))
            .filter_map(|rest| rest.split('"').next())
            .map(str::to_string)
            .collect()
    }

    /// FAMILIES lists every family `family` names, once, and nothing else (ATL-55.1 found
    /// global_instance missing, so atlas-fake never asked a recording for its answer). The
    /// control: the arms with one taken away differ from the list.
    #[test]
    fn families_lists_every_family_family_names() {
        let named = families_named(include_str!("lib.rs"));
        assert_eq!(named.len(), Edit::FAMILIES.len(), "{named:?}");
        let mut sorted = named.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), named.len(), "a family named twice");
        let mut listed: Vec<String> = Edit::FAMILIES.iter().map(|f| f.to_string()).collect();
        listed.sort();
        assert_eq!(sorted, listed);
        assert!(listed.contains(&"global_instance".to_string()));

        let mut fewer = sorted.clone();
        fewer.retain(|f| f != "global_instance");
        assert_ne!(fewer, listed, "a family left out passes");
    }
}
