//! ATL-55.12: what the step card and the evidence say, as facts. atlas-api carries what a step's
//! reason, an evidence entry, a finding and a way to settle a step are made of (a kind, an
//! argument's position counted from 0, who says so, where it is seen, the values), and the front
//! end words them (docs/ui/redesign.md 11.10: atlas-api carries ids, atlas-ui words them). The
//! backend's own wording of each stays beside it as `precise`, for a hover, never drawn as the
//! sentence.

use serde::{Deserialize, Serialize};

use crate::{CarrySection, FunctionId, Origin, PageId};

/// What a progress element is about: the parts a function's declaration is made of, each a thing
/// a measurement or a person settles.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "element", rename_all = "snake_case")]
pub enum Element {
    /// The function's name, which must hash to its NID.
    Name,
    /// Whether the library's measurement has the function at all.
    Measurement,
    /// The most integer arguments it can take: what its callers prove.
    MostArguments,
    /// The exact count of its integer arguments.
    ExactCount,
    /// The most arguments it takes in floating-point registers.
    MostFloat,
    /// The most arguments it takes on the stack.
    MostStack,
    /// Whether it takes a variable list of arguments.
    Variadic,
    /// How wide its return value is.
    ReturnWidth,
    ReturnType,
    /// The declaration the header writes, exact: it follows from the rest.
    Declaration,
    /// A part of argument `position` (counted from 0).
    Argument {
        position: usize,
        part: ArgPart,
    },
    /// A part of the structure an argument points to (`argument`, counted from 0), or the return's
    /// (`None`).
    Structure {
        argument: Option<usize>,
        part: StructurePart,
    },
    /// An element this front end has no word for, as the backend says it.
    Other {
        what: String,
    },
}

/// A part of an argument.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArgPart {
    /// What kind of value it is: a whole number, a pointer.
    Class,
    /// How many bytes of it the code uses.
    Width,
    /// Whether a family of names names every value callers pass it.
    Values,
    Name,
    Type,
}

/// A part of a structure an argument points to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "part", rename_all = "snake_case")]
pub enum StructurePart {
    Size,
    /// Its size as a console run measures it.
    ConsoleSize,
    /// The name of the field at `offset` bytes.
    Field {
        offset: u64,
    },
}

/// What could still settle an open element.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "way", rename_all = "snake_case")]
pub enum Way {
    /// A console run that fills an output buffer twice and reads what the call wrote.
    ConsoleTwoFills,
    /// A console run that finds how far the call reads its input.
    ConsoleReadExtent,
    /// Nothing calls it: a new set of programs that does, or a console run.
    NewCallers,
    /// A FreeBSD page that agrees with the measurement proposes it: the page and the line.
    Page { page: String, line: Option<u64> },
    /// A person's choice, with a source.
    You,
    /// Nothing known could settle it (why is the backend's, precise).
    NoneKnown,
    /// Nothing measured it, but a source of kind `kind` (a pick's kind) backs a person's choice.
    Sourced { kind: String },
    /// Context: the argument reaches a callee after arithmetic.
    Derived,
    /// Context: the argument is stored into the structure an ioctl call passes.
    IoctlField,
    /// Nothing of its own: it follows once these are settled.
    Follows { elements: Vec<Element> },
}

/// Why a step stands where it does.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum Reason {
    /// Nothing of it is open.
    #[default]
    Settled,
    /// A person's part is open: the step's `open` says which.
    Yours,
    /// Only a measurement is missing, and it can still come: the step's `open` says what gives it.
    Waiting,
    /// Nothing known can settle what is open; a person's choice can.
    NothingKnown,
    /// What is open stands as a person's sourced choice, which no measurement checks.
    SourcedChoice,
    /// The function has no entry yet: every other choice hangs on its name.
    NoEntry,
    /// Written, and no source backs these parts (`name`, `type`, `doc`, `returns`, `returns_doc`,
    /// `errors`): a save refuses it.
    Unsourced {
        parts: Vec<String>,
    },
    /// A section of FreeBSD's page is pulled onto the function's page.
    Pulled {
        section: CarrySection,
        page: Option<String>,
    },
    Written,
    NotWritten,
    /// Marked ready; `open` is what progress still counts open.
    Ready {
        open: Vec<Element>,
    },
    /// Not marked ready: what is still open, whether nothing but a person's choice is left, and
    /// what the header would write less of than the entry says, which refuses the mark (ATL-61).
    NotReady {
        open: Vec<Element>,
        exhausted: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        writes_less: Option<WritesLess>,
    },
    /// libc declares it: FreeBSD's `page` agrees with every fact measured.
    LibcAgrees {
        page: String,
    },
    /// libc declares it, and FreeBSD's `page` disagrees with the measurement: nothing declares it
    /// here.
    LibcDisagrees {
        page: String,
    },
    /// libc declares it, and no pinned page gives its declaration.
    Libc,
    /// A structure's or a range's step, which its own `why` says.
    Other,
}

/// Who proposes a value, and from what.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "by", rename_all = "snake_case")]
pub enum By {
    /// A model's interpretation, with the instruction it read kept verbatim.
    ModelReading {
        model: String,
        image: String,
        at: String,
        insn: String,
    },
    /// A FreeBSD page (`rename(2)`, or a file and its line) of a pinned tree (`FreeBSD 11`).
    Page { page: String, tree: String },
    /// The code hands the argument on through `callees`, the last of which names its own argument;
    /// `named` is where that name comes from (`names`, a page), where it is said.
    Flow {
        callees: Vec<String>,
        named: Option<String>,
    },
    /// A string of Sony's image (`image`, where the source names it).
    SonyString {
        text: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        image: String,
    },
    /// What a console run printed.
    Run { run: String },
    /// A model, from a value the observation `tag` of a console's run returned.
    ModelRun {
        model: String,
        run: String,
        tag: String,
    },
    /// A caller's call site, or a line of the code a person read.
    CallSite {
        /// The caller corpus the image is of, where it is one (ATL-84).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        corpus: Option<String>,
        image: String,
        at: String,
    },
    Reading {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        corpus: Option<String>,
        image: String,
        at: String,
    },
    /// A measurement's fact.
    Measured,
    /// A name a list of known names gives (at `firmware`, where it says), which hashes to the NID.
    KnownName { firmware: Option<String> },
    /// A name ps5rs lists at `commit`, as the project's external/ holds it, which hashes to the NID
    /// (atl-107.78): ps4libdoc gives the NID none.
    Ps5rs { commit: String },
    /// A name zecoxao/sce_symbols lists at `commit` (decision-20), which hashes, by orbatlas's own
    /// hash, to the NID.
    SceSymbols { commit: String },
    /// A page proposed for SEE ALSO, for what it shares with the function (ATL-59.17); `None` in
    /// an answer recorded before it said what.
    Shares {
        #[serde(default)]
        why: Option<SeeAlsoWhy>,
    },
    /// The person's judgement.
    Judgement,
}

/// Where an evidence entry is seen: what clicking it goes to.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "at", rename_all = "snake_case")]
pub enum Where {
    /// An instruction of the function itself, in its module.
    Code { module: String, address: u64 },
    /// A site in another function (`function`, its label), of `module`.
    /// `opens` is that function where the project can show its code (ATL-55.12b), read only
    /// where it is another library's. `corpus` is the set of programs `module` is of where it is
    /// not the system modules (`cusa-03173`), where said.
    Site {
        module: String,
        function: String,
        address: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        corpus: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        opens: Option<FunctionId>,
    },
    /// A FreeBSD page, of a pinned tree (`FreeBSD 11`), at a line where one is known.
    Page {
        page: PageId,
        tree: String,
        line: Option<u64>,
    },
    /// A console run's log.
    Run { run: String },
}

/// A value a result takes (ATL-86): a signed integer of `bits` bits, and every place it is seen
/// (where the code sets it before a way out, or where a caller compares the result with it).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ValueSeen {
    pub value: i64,
    pub bits: u64,
    pub at: Vec<Where>,
}

/// Why a way out of a function leaves no constant in its result (ATL-86).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoValue {
    /// What the function was entered with, passed through.
    Entry,
    /// What a call it makes returned.
    Call,
    /// A value read from memory.
    Load,
    /// An address.
    Address,
    /// Computed from a value that is not known.
    Computed,
    /// An instruction the reading does not follow.
    Other,
    /// More paths than the reading follows.
    Paths,
    /// An indirect jump, whose target is not read.
    IndirectJump,
    /// A jump to code that is not read.
    JumpOut,
}

/// Which arguments a count is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Registers {
    Integer,
    Float,
    Stack,
}

/// How an instruction uses an argument.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UseKind {
    ReadThrough,
    WrittenThrough,
    MovedToCall,
    ReachedSyscall,
    ReadBeforeWritten,
    ReadAsOperand,
    /// A use this front end has no word for, as measured/ says it.
    Other(String),
}

/// ATL-59.17: why a page is proposed for SEE ALSO, naming what it shares with the function: the
/// rule that proposes it (ps4-abi decision-33), as facts.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "why", rename_all = "snake_case")]
pub enum SeeAlsoWhy {
    /// The FreeBSD page matched to the function, in `tree` (`FreeBSD 11`); `by_person` where a
    /// person pointed at it.
    Matched { tree: String, by_person: bool },
    /// A function the headers declare whose name starts as the function's does: the start they
    /// share, to a word boundary and longer than the prefix the library's names share (ATL-63).
    NameStart { start: String },
    /// A function the headers declare that a caller calls with the function (ATL-63): of the
    /// callers both share, the one that calls the fewest of the library's functions, named as
    /// its code's title names it (`<corpus>/<image> <function>`).
    Caller { caller: String },
}

/// ATL-59.17: a page proposed for SEE ALSO (`sceKernelRmdir(3)`) and why.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SeeAlsoProposal {
    pub page: String,
    pub why: SeeAlsoWhy,
}

/// One fact, as the evidence and the step card word it. Arguments are counted from 0.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "fact", rename_all = "snake_case")]
pub enum Fact {
    /// How many arguments of a kind the code shows at least (`floor`), and its callers at most
    /// (`ceiling`, from `callers` callers). `table`: the higher number FreeBSD's syscall table
    /// gives for the same syscall number, where nothing corroborates it: it holds no choice.
    Count {
        of: Registers,
        floor: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        table: Option<u64>,
        ceiling: Option<u64>,
        callers: usize,
    },
    /// Whether it takes a variable list of arguments, where the prologue said.
    Variadic { verdict: Option<bool> },
    /// What its return register was last written by: an instruction, of these widths in bits, or a
    /// call it makes.
    Returns { bits: Vec<u64>, by_call: bool },
    /// A thin wrapper over system call `syscall` (FreeBSD's `name`, where known).
    Wrapper { syscall: u64, name: Option<String> },
    /// Its code is a stub of system call `syscall`: a number only, no name (ATL-68, PS5).
    SyscallStub { syscall: u64 },
    /// On failure it returns 0x80020000 | errno, through `callee`.
    ErrnoWrapper { callee: String },
    /// It hands the call on to `callee`.
    Forwarder { callee: String },
    /// FreeBSD's whole prototype would be copied from `page`.
    Copies { page: String },
    /// FreeBSD's prototype cannot be copied whole (why is precise).
    CannotCopy,
    /// What the measurement left unsettled, by measured/'s keys.
    Unsettled { what: Vec<String> },
    /// It is not exported at the firmware looked at.
    Absent,
    /// Another firmware's facts of it.
    OtherFirmware,
    /// The header declares it with an empty list until the argument count is exact.
    Pending,
    /// Argument `position` is used as `class` (`int`, `pointer`, …): in the code, or by its
    /// callers.
    Class {
        position: usize,
        class: String,
        callers: bool,
    },
    /// The code uses `bits` of argument `position`.
    Width { position: usize, bits: u64 },
    /// An instruction uses argument `position` (a floating-point one where `float`).
    Use {
        position: usize,
        float: bool,
        how: UseKind,
    },
    /// Argument `position` arrives at `callee`'s argument `callee_position`: moved there by the
    /// code, or left where it was.
    Flow {
        position: usize,
        callee: String,
        callee_position: usize,
        moved: bool,
    },
    /// It reads or writes module state at `[start, end)`, `accesses` times, as do `others`;
    /// `laid` is the structure a person laid there.
    Global {
        start: u64,
        end: u64,
        accesses: usize,
        others: Vec<String>,
        candidate: bool,
        laid: Option<String>,
    },
    /// Its callers call `other` before (or after) it, at `count` of `sites` sites in `corpus`.
    Around {
        other: String,
        before: bool,
        count: u64,
        sites: u64,
        corpus: String,
    },
    /// A console run printed `printed` (what the console wrote, quoted).
    Run { run: String, printed: String },
    /// It is called from `count` sites, in these sets of programs (`system`, a corpus).
    CallSites { count: usize, corpora: Vec<String> },
    /// How its callers use its result (ps4-abi ABI-28), counted over the `sites` call sites a
    /// run reached and followed to their first use of it, in these sets of programs (`system`, a
    /// corpus): `reads`, by width in bits, how many read it (an address use apart); of the reads,
    /// how many sign- or zero-extend it; how many use it as an address, write over it before
    /// reading it, return it unread, or make another call first. A read bounds the width from
    /// below and never gives the type. `sites` 0: no call site reached shows a use.
    ResultUse {
        sites: u64,
        corpora: Vec<String>,
        reads: Vec<(u64, u64)>,
        sign_extended: u64,
        zero_extended: u64,
        address: u64,
        overwritten: u64,
        returned: u64,
        call_before: u64,
    },
    /// The values its result takes, read from the code (ATL-86): each constant a way out of its
    /// code leaves (`returned`), with where the code sets it; the ways out that leave none, by why,
    /// each how many (`unsettled`); and each constant its callers compare the result with
    /// (`compared`), with where each compare is, over the `sites` call sites a run reached and
    /// read after the call, in these sets of programs (`corpora`). Which values occur and where,
    /// never what they mean.
    ResultValues {
        returned: Vec<ValueSeen>,
        unsettled: Vec<(NoValue, u64)>,
        compared: Vec<ValueSeen>,
        sites: u64,
        corpora: Vec<String>,
    },
    /// A FreeBSD page has its shape (argument count, kinds, variable list): `prototype` as it
    /// declares it, where read.
    PageAgrees {
        page: String,
        prototype: Option<String>,
    },
    /// No FreeBSD page has its shape.
    NoPage,
    /// The pages proposed for SEE ALSO, and why each is (ATL-59.17).
    SeeAlso {
        pages: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        why: Vec<SeeAlsoProposal>,
    },
    /// A name proposed for an argument, `rank` 1 best, with its type and who proposes it.
    /// `chosen` says whether the argument holds it now, where it holds a name (ATL-55.12b: the one
    /// not picked stays in the evidence, marked so).
    Suggestion {
        rank: u32,
        name: String,
        ty: Option<String>,
        by: Vec<By>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        chosen: Option<bool>,
    },
    /// Ready is the person's judgement: its evidence is the checklist (board `Main`).
    Judgement,
    /// `count` of the values the header rests on come from the entry's source kind (its
    /// `origin`): the steps that hold them.
    Sourced { count: usize, steps: Vec<StepRef> },
    /// No measurement is pending and nothing contradicts the entry.
    NothingPending,
    /// How much of what the header rests on is settled.
    Progress {
        established: usize,
        applicable: usize,
    },
    /// An element still open, and what could settle it.
    Open { element: Element, ways: Vec<Way> },
    /// What bears on the step could not be read (why is precise).
    Unread,
}

/// One entry of a step's evidence (board `Main`): who says so, the fact, where it is seen, and
/// the precise wording on hover.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceEntry {
    pub fact: Fact,
    /// `None` where it is no source's (a refusal, the checklist).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
    /// Where it is seen, first first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub at: Vec<Where>,
    /// What it rests on in full (the backend's words: method, assumptions), for a hover.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub precise: String,
}

/// What was measured of an argument, as a step's form shows it beside its fields.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Measure {
    /// How many bits of it the code uses, where measured.
    pub bits: Option<u64>,
    /// What it is used as (`int`, `pointer`), where measured.
    pub class: Option<String>,
}

/// A step of a function by what it settles: its kind and an argument's position (from 0).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StepRef {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<usize>,
}

/// What a step holds now, as its row in the step list says it (ATL-55.12b, board `Main`): the
/// value itself, never the backend's sentence about it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "held", rename_all = "snake_case")]
pub enum Held {
    /// A name: the entry's (`yours`), or one a list of known names gives, not taken yet.
    Name { name: String, yours: bool },
    /// The return type.
    Type { ty: String },
    /// The argument count: measured, or chosen.
    Count { count: u64, measured: bool },
    /// The parameters a variadic function's entry writes before its `...`.
    Variadic { fixed: u64 },
    /// An argument's name and type, either missing.
    Param {
        name: Option<String>,
        ty: Option<String>,
    },
    /// A text the entry writes: its description.
    Text { text: String },
    /// A section of FreeBSD's page pulled, with how many of its paragraphs: of its entries, where
    /// it is carried entry by entry (an errno-wrapper's ERRORS, orbatlas decision-17).
    Pulled {
        section: CarrySection,
        page: Option<String>,
        paragraphs: usize,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        by_entry: bool,
    },
    /// Items the entry lists: its errors' codes, its SEE ALSO pages.
    Listed { items: Vec<String> },
    /// Marked ready.
    Ready,
    /// libc's declaration.
    Libc { prototype: String },
}

/// Why the header writes less of a function than its entry says (ATL-55.12b, boards `Main`,
/// `NoMeasurement`): what the result's status line words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "left_out", rename_all = "snake_case")]
pub enum LeftOut {
    /// Nothing is declared: what it waits on (its name, what the measurement alone lacks).
    Undeclared { needs: Vec<Element> },
    /// The argument list is left out until these are settled.
    Arguments { until: Vec<Element> },
    /// libc declares it, never a header here.
    Libc,
}

/// What the header would write less of than a function's entry says (ATL-61,
/// docs/ui/redesign.md 12.2): why ready is refused, part by part. The generator's own verdict,
/// the one the result's "≠ header" line says.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WritesLess {
    /// The declaration the header writes now.
    pub header: String,
    /// Each argument the entry lists and the header leaves out: its position (from 0) and the
    /// argument as the entry writes it. Empty where the entry lists none: the list is what is
    /// left out.
    pub arguments: Vec<(usize, String)>,
    /// What the list waits on, as the result's status line says it, where it says.
    pub left_out: Option<LeftOut>,
    /// ATL-76: the count is settled at 0, the entry lists no parameter, and declared `(void)`
    /// ([`crate::Edit::NoArguments`]) the header writes all the entry says: the one way on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub takes_none: bool,
}
