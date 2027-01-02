//! ATL-2.3, the function view: the functions list, the declaration with its sources, what each
//! step shows under Fill in and Evidence, the one source form, the arity choice and FreeBSD's
//! sections carried.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{CarrySection, Cited, Edit, FunctionId, LocalId, Part, Source};

/// Which functions of a library the list shows (serve's `marks::View`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListView {
    #[default]
    All,
    /// Those with Sony's prefix.
    Sce,
    Named,
    Unnamed,
    /// Those whose names contradict the measurement.
    Contradiction,
    /// The function starts the image does not export (ATL-39), named in annotations/ and not.
    Internal,
}

impl ListView {
    pub const ALL: [ListView; 6] = [
        ListView::All,
        ListView::Sce,
        ListView::Named,
        ListView::Unnamed,
        ListView::Contradiction,
        ListView::Internal,
    ];

    pub fn words(self) -> &'static str {
        match self {
            ListView::All => "all",
            ListView::Sce => "sce",
            ListView::Named => "named",
            ListView::Unnamed => "unnamed",
            ListView::Contradiction => "contradiction",
            ListView::Internal => "internal",
        }
    }
}

/// What the functions list is asked for: a library, or a set's members from every library of the
/// session's platform (ATL-74); a view, a search, where the functions are exported.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ListQuery {
    /// The library listed; not read where a set is given, and left empty by a front end then, so
    /// one answer serves the set from whichever library it is asked.
    pub library: String,
    pub view: ListView,
    /// The members of this set (`sets/`) in every library of the session's platform that measures
    /// one, where one is given: the same groups, each row of its own library (ATL-74).
    pub set: Option<String>,
    /// What a function's name, demangled spelling or NID holds, ignoring case; empty for every function.
    pub search: String,
    /// ATL-66.5: only the functions exported where this says, among the platforms the project
    /// holds; every function where none is given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<crate::OnPlatforms>,
}

impl ListQuery {
    /// The list as the functions view first asks it: every function of the library.
    pub fn of(library: &str) -> ListQuery {
        ListQuery {
            library: library.into(),
            ..ListQuery::default()
        }
    }
}

/// One function of the list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListRow {
    /// Readable Itanium spelling for display only; the symbol remains unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub demangled: Option<String>,
    /// An internal function's description, for reading only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub function: FunctionId,
    /// Its name in names/, else ps4libdoc's, else ps5rs's, else its NID; kept whole however long.
    pub name: String,
    /// Named in names/.
    pub named: bool,
    /// The list `name` is from, where it is neither names/'s nor ps4libdoc's (atl-107.78).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listed: Option<crate::By>,
    /// What the list tags it with (`[FreeBSD]`, `[F syscall 128]`).
    pub tag: Option<String>,
    /// Its progress in thousandths.
    pub permille: u32,
    pub contradiction: bool,
    /// An unexported function's (ATL-39): how many direct calls and jumps of its image reach it,
    /// shown in place of a progress it has none of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub callers: Option<usize>,
    /// What is left of it (ATL-55.6): its steps not done, in the steps' order, as its steps say
    /// them, for a front end to word ("left: argument 2, description"). Empty for a function with
    /// nothing left, and for an unexported one, which has no steps.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left: Vec<Left>,
    /// The first checker fault at this entry, with facts for the UI to word and the exact
    /// diagnostic for precise detail.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conflict: Option<ListConflict>,
}

/// A queue conflict. Diagnostics are precise detail; the UI owns its visible sentence.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListConflict {
    pub code: String,
    pub precise: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arguments: Option<ArgumentConflict>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArgumentConflict {
    pub class: ArgumentClass,
    pub entered: u64,
    pub measured: u64,
    pub bound: ArgumentBound,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArgumentClass {
    Integer,
    Float,
    Stack,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArgumentBound {
    Minimum,
    Maximum,
}

/// A function's note, the person's own ([`crate::Edit::Note`]), with what says where it
/// stands: the platform of the names file it is in, the function, its name in names/, whether it
/// is judged ready, and the note whole.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FunctionNote {
    pub platform: String,
    pub function: FunctionId,
    pub name: String,
    pub ready: bool,
    pub note: String,
}

impl FunctionNote {
    /// The note's first line that says anything: what a list shows of it.
    pub fn first_line(&self) -> &str {
        first_line(&self.note)
    }
}

/// The first line of `note` that says anything, trimmed.
pub fn first_line(note: &str) -> &str {
    note.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("")
}

/// A step of a function not done yet, as the function's steps carry it (ATL-55.6): its kind and
/// position ([`crate::Step::kind`], [`crate::Step::position`]) and its state; `console` where what
/// it waits on is a console run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Left {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<usize>,
    pub state: crate::StepState,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub console: bool,
}

/// A group of the list (ready, exhausted, in progress, …) and its rows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListGroup {
    pub group: String,
    pub label: String,
    pub rows: Vec<ListRow>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FunctionList {
    /// The library listed; empty for a set's list, which lists every library (ATL-74).
    pub library: String,
    /// The progress line of the library, in the backend's words (`atlas-cli`'s); empty for a
    /// set's list.
    pub progress: String,
    /// The same progress by the groups' ids, for a front end to word (ATL-55.3).
    #[serde(default)]
    pub tally: Tally,
    /// The sets the list can be narrowed to.
    pub sets: Vec<String>,
    pub groups: Vec<ListGroup>,
    /// ATL-74: a set's list, each library that measures a member of it, by name, with the tally
    /// of its members listed (after the view, the search and the platforms); `tally` is theirs
    /// together. Empty for a library's list.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub libraries: Vec<(String, Tally)>,
    /// ATL-77: a set's list, each member no library of the session's platform measures, by the
    /// name that hashes to it (else its NID), in the set's order, whatever the view and the
    /// search: listed nowhere, counted in the note. Empty for a library's list.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unmeasured: Vec<String>,
    /// Binary-dependent reads failed for these images; measured public rows remain listed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unavailable_images: Vec<UnavailableImage>,
}

/// An image-level failure, including images whose internal starts cannot be enumerated.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct UnavailableImage {
    pub library: String,
    pub platform: String,
    pub firmware: String,
    pub image: String,
    pub reason: String,
}

/// How far a library is named, by its groups' ids (ATL-55.3): the numbers of its progress line,
/// worded by the front end, never parsed out of the line.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tally {
    /// Each group's id with how many of the library's functions are in it, in the list's order.
    pub groups: Vec<(String, usize)>,
    /// How many are in the naming queue: every group but `linked` and `system`.
    pub queued: usize,
    /// The queue's mean progress, in thousandths.
    pub permille: u32,
}

/// What a part of the declaration rests on, as the header marks it: `●` sourced, `◐` measured,
/// `×` unsourced, `○` unknown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    pub word: String,
    pub mark: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclPart {
    pub text: String,
    /// `None` for punctuation.
    pub mark: Option<Mark>,
}

/// The declaration the generator would write now, part by part, and the sources it rests on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Declaration {
    pub function: FunctionId,
    pub parts: Vec<DeclPart>,
    /// Why nothing is declared, where nothing is.
    pub none: Option<String>,
    /// The header's comment block, as the generator writes it.
    pub header: Vec<String>,
    /// The declaration the header carries, by the generator's own code (ATL-54); `None` where
    /// libc declares the function or the header carries none.
    pub in_header: Option<InHeader>,
    /// The status lines: the NID, the address, what it is a wrapper of.
    pub status: Vec<String>,
    /// Every source of the entry, as chips.
    pub sources: Vec<Cited>,
}

/// The declaration the header carries for a function (ATL-54), beside the one [`Declaration`]
/// marks part by part, which is the names entry's as written.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InHeader {
    /// As the header declares it in C.
    pub c: String,
    /// As it declares it in C++, where that is spelled otherwise: unspecified arguments are
    /// `(...)` there.
    pub cxx: Option<String>,
    /// Why it differs from the names entry's declaration as written, where it does.
    pub differs: Option<String>,
}

/// Step `step` of a function's steps.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StepAt {
    pub function: FunctionId,
    pub step: usize,
}

/// A part of the names entry a person fills in, by what it is: it says which source form asks
/// its source and which edit sets it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "field", rename_all = "snake_case")]
pub enum FieldOf {
    /// The function's name: its evidence is its NID, it takes no source.
    Name,
    Returns,
    Param {
        index: usize,
        part: Part,
    },
    /// The function's doc, or a parameter's.
    Doc {
        param: Option<usize>,
    },
    /// What the manual page's RETURN VALUES says beyond the code (ATL-55.4).
    ReturnsDoc,
    /// An error: its code and what it means.
    Error,
    Arity,
    FreebsdPage,
}

impl FieldOf {
    /// The part the source form is asked for (serve's `?part=`).
    pub fn part(&self) -> String {
        match self {
            FieldOf::Name => "name".into(),
            FieldOf::Returns => "returns".into(),
            FieldOf::Param { index, part } => format!(
                "{index}.{}",
                match part {
                    Part::Name => "name",
                    Part::Type => "type",
                }
            ),
            FieldOf::Doc { param: None } => "doc".into(),
            FieldOf::Doc { param: Some(i) } => format!("{i}.doc"),
            FieldOf::ReturnsDoc => "returns_doc".into(),
            FieldOf::Error => "errors".into(),
            FieldOf::Arity => "arity".into(),
            FieldOf::FreebsdPage => "freebsd_page".into(),
        }
    }

    /// Whether it is set with a source.
    pub fn sourced(&self) -> bool {
        !matches!(self, FieldOf::Name)
    }

    /// Whether its text is a pair: an error's code and what it means.
    pub fn pair(&self) -> bool {
        matches!(self, FieldOf::Error)
    }

    /// The edit that sets it to `text` (an error's `code` and `text` as its pair) with `source`,
    /// which backs `also` too. The one path from a filled-in field to a command. A field set with
    /// a source and given none is refused, and the name takes none.
    pub fn edit(
        &self,
        function: &FunctionId,
        text: &[String],
        source: Option<Source>,
        also: Vec<String>,
    ) -> Result<Edit, String> {
        let first = text
            .first()
            .map(|t| t.trim().to_string())
            .unwrap_or_default();
        let function = function.clone();
        let needed = || {
            source
                .clone()
                .ok_or_else(|| format!("{} needs a source", self.part()))
        };
        Ok(match self {
            FieldOf::Name => Edit::FunctionName {
                function,
                name: first,
            },
            FieldOf::Returns => Edit::Returns {
                function,
                ty: first,
                source: needed()?,
                also,
            },
            FieldOf::Param { index, part } => Edit::Param {
                function,
                index: *index,
                part: *part,
                text: first,
                source: needed()?,
                also,
            },
            FieldOf::Doc { param } => Edit::Doc {
                function,
                param: *param,
                text: first,
                source: needed()?,
                also,
            },
            FieldOf::ReturnsDoc => Edit::ReturnsDoc {
                function,
                text: first,
                source: needed()?,
                also,
            },
            FieldOf::Error => Edit::Error {
                function,
                code: first,
                text: text
                    .get(1)
                    .map(|t| t.trim().to_string())
                    .unwrap_or_default(),
                source: needed()?,
                also,
            },
            FieldOf::Arity => Edit::Arity {
                function,
                arity: first
                    .parse()
                    .map_err(|_| format!("{first:?} is not a count"))?,
                source: needed()?,
                also,
            },
            FieldOf::FreebsdPage => {
                let (name, section) = first
                    .strip_suffix(')')
                    .and_then(|t| t.split_once('('))
                    .ok_or_else(|| format!("{first:?} is not name(section)"))?;
                Edit::FreebsdPage {
                    function,
                    page: crate::PageId {
                        name: name.into(),
                        section: section.into(),
                    },
                    source: needed()?,
                    also,
                }
            }
        })
    }
}

/// One field of a step's form: what it is, what it holds now and what backs it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FillField {
    pub of: FieldOf,
    pub label: String,
    /// What it holds now; for an error, its code and its text.
    pub value: Vec<String>,
    /// The source that backs it, as a chip.
    pub source: Option<Cited>,
    /// Written, and no source backs it: a save refuses it.
    pub unsourced: bool,
}

/// What a step's Fill in shows: its fields, the lines a measurement locks, and what would settle
/// it where a person cannot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FillIn {
    pub at: StepAt,
    /// Whether a person fills it in; if not, a measurement settles it.
    pub form: bool,
    pub fields: Vec<FillField>,
    /// Measured, locked: nobody edits them.
    pub locked: Vec<String>,
    /// Read-only lines about it (a parameter's measurement, a note).
    pub notes: Vec<String>,
    /// The arity choice, for the arity step.
    pub arity: Option<ArityChoice>,
    /// FreeBSD's sections this step may carry.
    pub carry: Vec<CarrySection>,
    /// The see also step's pages (ATL-2.9).
    #[serde(default)]
    pub see_also: Option<SeeAlsoChoice>,
    /// The ready step's judgement, as names/ holds it now.
    #[serde(default)]
    pub ready: Option<bool>,
    /// A parameter step's suggestions, best first, each taken by its rank (ATL-6).
    #[serde(default)]
    pub suggestions: Vec<Suggested>,
    /// The first name the parameter's argument flow proposes, where one does (ATL-6).
    #[serde(default)]
    pub flow: Option<String>,
    /// The step's best proposal, as its row in the Steps list offers it (ATL-22): the name step's
    /// field is prefilled with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub take: Option<crate::StepTake>,
    /// What was measured of a parameter step's argument (ATL-55.12).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measure: Option<crate::Measure>,
    /// Why no proposal can be taken into a parameter yet, where something proposes one (ATL-55.12:
    /// the card's no-proposal box says it, once).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub untakeable: Option<String>,
    /// The return type step's types of the library beside the standard ones (decision-24): its
    /// constant sets, each a type.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub types: Vec<crate::SetType>,
    /// ATL-85: the step offers A type of its own…: what the family panel bound to it is filled
    /// with. The return type step's and an argument's, on a step the tool can go on with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own: Option<crate::OwnType>,
    /// decision-25: the errors step's and the return type step's names of the error codes the
    /// function returns, each from Sony's image in the person's store, to take one by one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub error_names: Vec<ErrorNameProposal>,
}

/// decision-25: a name Sony's image gives an error code the function returns (the measurement
/// shows a way out leaving it) or its errors list holds, as the store's table reads it. Taken by
/// its `edit`, one edit; nothing is written until then. ATL-58 also reuses a reading-backed
/// name chosen for another function, where Sony's table holds no code.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorNameProposal {
    /// The code, `0x80B80002`.
    pub code: String,
    pub name: String,
    /// The enum and the assembly it is read from: `Sce.Vsh.Common.ErrorCode in
    /// system/common/lib/Sce.Vsh.dll.sprx`.
    pub from: String,
    /// Where the measurement shows the function returning it: the instructions that set it, in
    /// its image; empty where only the errors list holds it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub returned: Vec<crate::facts::Where>,
    /// Whether the errors list holds the code already.
    pub listed: bool,
    /// The name the entry holds now, where it holds one: the proposal is taken already where it
    /// is this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held: Option<String>,
    /// decision-25 #6: each other platform of the project whose image names the value otherwise:
    /// the platform, its firmware and the name. Evidence only: each header writes its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub elsewhere: Vec<(String, String, String)>,
    /// The edit taking it.
    pub edit: crate::Edit,
}

/// A name suggested for a parameter, with every origin that proposes it, as its sources' chips.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Suggested {
    /// 1-based, as listed and taken.
    pub rank: u32,
    pub name: String,
    /// The type an origin gives, where one does.
    pub ty: Option<String>,
    pub from: Vec<String>,
    /// Who proposes it, as facts (ATL-55.12): what `from` says.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub by: Vec<crate::By>,
    /// Another suggestion names the same argument differently.
    pub conflict: bool,
    /// Who proposes it (ATL-55.4): its best origin's kind.
    #[serde(default = "crate::result::measured")]
    pub origin: crate::Origin,
}

/// The manual pages a function's page refers to: those listed, and those proposed (the
/// functions it shares a structure, a set or a caller with). A reference, it takes no source.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeeAlsoChoice {
    /// `name(section)`, as the page lists it.
    pub listed: Vec<String>,
    pub proposed: Vec<String>,
    /// Why each proposed page is (ATL-59.17), in the order of `proposed`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub why: Vec<crate::SeeAlsoProposal>,
}

/// The arity a person may choose within the measured bounds (ps4-abi decision-39).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArityChoice {
    /// Every integer arity within the bounds.
    pub values: Vec<u32>,
    /// What each value is (`= floor`), where it is something.
    pub says: Vec<String>,
    pub bounds: String,
    /// The bounds as numbers (ATL-55.12): the least the code shows, the most its callers allow.
    #[serde(default)]
    pub floor: Option<u32>,
    /// The higher count only FreeBSD's syscall table gives for a number the function uses, which
    /// nothing corroborates (atl-107.82): it holds no choice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<u32>,
    #[serde(default)]
    pub ceiling: Option<u32>,
    /// What the measurement says of the arguments on the stack, where a value above six is offered:
    /// the seventh integer argument and those after it are there, and the bounds count registers
    /// alone. A value above six rests on its source as far as this says nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stack: Option<String>,
    /// Where the measurement fixes the number alone.
    pub exact: Option<u32>,
    /// Why it does not.
    pub open: Option<String>,
    pub chosen: Option<u32>,
    pub source: Option<Cited>,
    pub settled: bool,
}

/// A paragraph of a FreeBSD section that may be carried.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Paragraph {
    /// What names/ records it by.
    pub id: String,
    /// As the pinned mandoc renders it alone.
    pub rendered: Vec<String>,
    /// As the pinned mandoc writes it alone to Markdown (`-T markdown`), line by line: what a
    /// front end reads back into the structure mandoc gives it (a list in the paragraph, a
    /// display). Empty where mandoc could not write it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub markdown: Vec<String>,
    pub ticked: bool,
    /// It names no parameter the entry lacks, so it is chosen by default.
    pub default: bool,
    /// The parameters it names that the entry lacks.
    pub lacking: Vec<String>,
    /// Check's refusal of it, beside it.
    pub refused: Option<String>,
    /// The error it lists, where it is an entry of an errno-wrapper's ERRORS (orbatlas
    /// decision-17): its `id` is then the entry's key, `EINVAL`, and `rendered` its text alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<KernelError>,
}

/// An error an errno-wrapper returns (orbatlas decision-17): FreeBSD's name, and its constant in
/// orbis/kernel_error.h with the value, where FreeBSD's errno.h defines it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KernelError {
    pub code: String,
    pub constant: Option<String>,
    pub value: Option<u32>,
}

/// A section of the matched FreeBSD page: carried or not, its paragraphs, and the Sony page's
/// section as it would read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarriedSection {
    pub section: CarrySection,
    pub title: String,
    pub carried: bool,
    pub paragraphs: Vec<Paragraph>,
    pub preview: Vec<String>,
    /// What check refuses of carrying it.
    pub refused: Vec<String>,
    /// Carried entry by entry: an errno-wrapper's ERRORS, its paragraphs its entries (orbatlas
    /// decision-17).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_entry: bool,
}

/// The FreeBSD page matched to a function and what of it may be carried (ps4-abi decision-40).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarryView {
    pub function: FunctionId,
    /// The page matched and how, in words; `None` where none is.
    pub matched: Option<String>,
    /// Why no pinned tree is read.
    pub missing: Option<String>,
    pub sections: Vec<CarriedSection>,
}

impl CarrySection {
    pub const ALL: [CarrySection; 3] = [
        CarrySection::Description,
        CarrySection::ReturnValues,
        CarrySection::Errors,
    ];

    pub fn title(self) -> &'static str {
        match self {
            CarrySection::Description => "DESCRIPTION",
            CarrySection::ReturnValues => "RETURN VALUES",
            CarrySection::Errors => "ERRORS",
        }
    }
}

/// What a source form asks the source of: any subject a person names with a source (ATL-2.9).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "for", rename_all = "snake_case")]
pub enum FormFor {
    /// A part of a function's names entry (`FieldOf::part`), a parameter's included.
    Part { function: FunctionId, part: String },
    /// A local's line of annotations/: its name, or its type. One value of a merged variable is a
    /// local by its own register and usepoint.
    Local { local: LocalId, part: Part },
    /// An API structure's name (names/), by its layout key.
    Structure { layout: String },
    /// A field of an API structure: its name, or its type.
    Field {
        layout: String,
        index: usize,
        part: Part,
    },
    /// A name for the unexported function start at `address` (annotations/).
    Label { function: FunctionId, address: u64 },
    /// What is laid over the range of the image's data at `at` (annotations/): the name of its
    /// structure or of its one value, or that value's type.
    Global {
        function: FunctionId,
        at: u64,
        part: Part,
    },
    /// A field of the structure laid at `at`, `offset` bytes in: its name, or its type.
    GlobalField {
        function: FunctionId,
        at: u64,
        offset: u64,
        part: Part,
    },
    /// A value of a constant set.
    ConstantValue { library: String, set: String },
    /// What a constant set is bound to.
    Binding { library: String, set: String },
    /// ATL-85: a value of a type of one's own made from a step of `function`, the set not made
    /// yet: the kinds a set's value cites, its call sites the function's (its callers', a caller
    /// corpus's with its corpus).
    OwnValue { function: FunctionId },
}

fn part_word(part: Part) -> &'static str {
    match part {
        Part::Name => "name",
        Part::Type => "type",
    }
}

impl FormFor {
    /// The part the source backs, as the form's "it also backs" names it first.
    pub fn part_words(&self) -> String {
        match self {
            FormFor::Part { part, .. } => part.clone(),
            FormFor::Local { part, .. }
            | FormFor::Field { part, .. }
            | FormFor::Global { part, .. }
            | FormFor::GlobalField { part, .. } => part_word(*part).into(),
            FormFor::Structure { .. } => "structure".into(),
            FormFor::Label { .. } => "name".into(),
            FormFor::ConstantValue { .. } | FormFor::OwnValue { .. } => "value".into(),
            FormFor::Binding { .. } => "binding".into(),
        }
    }

    /// The subject in words, as a message about the form names it.
    pub fn words(&self) -> String {
        match self {
            FormFor::Part { function, part } => format!("{part} of {}", function.function),
            FormFor::Local { local, part } => {
                format!(
                    "the {} of the local {}",
                    part_word(*part),
                    local.storage.words()
                )
            }
            FormFor::Structure { layout } => format!("the structure {layout}"),
            FormFor::Field {
                layout,
                index,
                part,
            } => format!("the {} of field {index} of {layout}", part_word(*part)),
            FormFor::Label { address, .. } => format!("the name of fn_{address:x}"),
            FormFor::Global { at, part, .. } => {
                format!("the {} of the global at {at:#x}", part_word(*part))
            }
            FormFor::GlobalField {
                at, offset, part, ..
            } => format!(
                "the {} of the field +{offset} of the global at {at:#x}",
                part_word(*part)
            ),
            FormFor::ConstantValue { set, .. } => format!("a value of the set {set}"),
            FormFor::Binding { set, .. } => format!("the binding of the set {set}"),
            FormFor::OwnValue { function } => {
                format!("a value of a type of its own of {}", function.function)
            }
        }
    }
}

/// A pick of the source form: the fields of a source (`kind`, `commit`, `file`, `line`, `image`,
/// `at`, `run`, `text`, `chain`, `fact`), as the form's choices set them.
pub type Pick = BTreeMap<String, String>;

/// A value the person types at a level instead of choosing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Typed {
    /// The pick's field it sets.
    pub key: String,
    pub label: String,
    /// Where the code's cursor gives it.
    pub cursor: bool,
}

/// One choice of a level: its label, what it says, the fields it sets, the next question.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LevelChoice {
    pub label: String,
    pub detail: Option<String>,
    pub set: Pick,
    pub next: Option<Box<Level>>,
}

/// A question of the form: a tree, a page, a line of it, an image, an address…
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Level {
    pub label: String,
    pub choices: Vec<LevelChoice>,
    /// The one chosen unless another is.
    pub picked: usize,
    pub typed: Option<Typed>,
    /// Why there is nothing to choose.
    pub none: Option<String>,
}

/// A kind of source the part accepts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceKind {
    pub kind: String,
    pub label: String,
    pub says: String,
    pub level: Option<Level>,
}

/// A source already on the entry that the part accepts: reused as it is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reuse {
    pub cited: Cited,
    /// The parts it backs already.
    pub backs: Vec<String>,
    pub pick: Pick,
}

/// Another part the same source may back too.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Back {
    pub id: String,
    pub label: String,
    /// The kinds of source it accepts.
    pub kinds: Vec<String>,
}

/// What the text line asks where prose is set with its source in one edit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextAsk {
    pub label: String,
    /// An error's two labels: its code and when it is returned.
    pub pair: Option<(String, String)>,
}

/// The one source form (canvas SourceForm): how do you know?
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceForm {
    pub of: FormFor,
    pub title: String,
    pub text: Option<TextAsk>,
    pub reuse: Vec<Reuse>,
    pub kinds: Vec<SourceKind>,
    pub backs: Vec<Back>,
}

/// A field of a pick refused, in words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PickRefused {
    pub field: String,
    pub message: String,
}

/// What a pick would write, checked: the source and its citation, the names/ line, the line it
/// cites quoted; or the field refused.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checked {
    pub cited: Option<Cited>,
    pub line: Option<String>,
    pub quote: Option<String>,
    pub refused: Option<PickRefused>,
}

/// A source check asked: the form, the pick and the other parts it backs.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CheckAsk {
    pub of: FormFor,
    pub pick: Pick,
    pub also: Vec<String>,
}

impl Source {
    /// The pick that writes it: what [`Source::from_pick`] reads back as it.
    pub fn pick(&self) -> Pick {
        let mut p = Pick::new();
        let mut set = |k: &str, v: &str| {
            p.insert(k.into(), v.into());
        };
        match self {
            Source::ModelReading {
                model,
                image,
                at,
                insn,
            } => {
                set("model", model);
                set("image", image);
                set("at", at);
                set("insn", insn);
            }
            Source::Reading { corpus, image, at } | Source::CallSite { corpus, image, at } => {
                if let Some(c) = corpus {
                    set("corpus", c);
                }
                set("image", image);
                set("at", at);
            }
            Source::Freebsd { commit, file, line } => {
                set("commit", commit);
                set("file", file);
                set("line", &line.to_string());
            }
            Source::ConsoleRun { run } => set("run", run),
            Source::ModelRun { model, run, tag } => {
                set("model", model);
                set("run", run);
                set("tag", tag);
            }
            Source::SonyString { image, at, text } => {
                set("image", image);
                set("at", at);
                set("text", text);
            }
            Source::ArgumentFlow { chain } => set("chain", chain),
            Source::Measurement { fact } => set("fact", fact),
            Source::SonyName {
                image,
                platform,
                firmware,
                value,
                of,
                model,
            } => {
                set("image", image);
                set("platform", platform);
                set("firmware", firmware);
                set("value", value);
                set("enum", of);
                if let Some(model) = model {
                    set("model", model);
                }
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
                set("image", image);
                set("platform", platform);
                set("firmware", firmware);
                set("type", of);
                set("field", field);
                set("value", value);
                set("integer", integer);
                if let Some(model) = model {
                    set("model", model);
                }
            }
        }
        let kind = match self {
            Source::ModelReading { .. } => "model-reading",
            Source::Reading { .. } => "reading",
            Source::CallSite { .. } => "call-site",
            Source::Freebsd { .. } => "freebsd",
            Source::ConsoleRun { .. } => "console-run",
            Source::ModelRun { .. } => "model-run",
            Source::SonyString { .. } => "sony-string",
            Source::ArgumentFlow { .. } => "argument-flow",
            Source::Measurement { .. } => "measurement",
            Source::SonyName { .. } => "sony-name",
            Source::SonyConstant { .. } => "sony-constant",
        };
        p.insert("kind".into(), kind.into());
        p
    }

    /// The source a pick writes, or the field it lacks.
    pub fn from_pick(pick: &Pick) -> Result<Source, PickRefused> {
        let get = |key: &str| {
            pick.get(key).cloned().ok_or_else(|| PickRefused {
                field: key.into(),
                message: format!("the pick has no {key}"),
            })
        };
        let kind = get("kind")?;
        // A corpus is named only where the line was read in one (a title's or Sony's application).
        let corpus = pick.get("corpus").filter(|c| !c.is_empty()).cloned();
        Ok(match kind.as_str() {
            "model-reading" => Source::ModelReading {
                model: get("model")?,
                image: get("image")?,
                at: get("at")?,
                insn: get("insn")?,
            },
            "reading" => Source::Reading {
                corpus,
                image: get("image")?,
                at: get("at")?,
            },
            "freebsd" => Source::Freebsd {
                commit: get("commit")?,
                file: get("file")?,
                line: get("line")?.parse().map_err(|_| PickRefused {
                    field: "line".into(),
                    message: "a line is a number".into(),
                })?,
            },
            "console-run" => Source::ConsoleRun { run: get("run")? },
            "model-run" => Source::ModelRun {
                model: get("model")?,
                run: get("run")?,
                tag: get("tag")?,
            },
            "sony-string" => Source::SonyString {
                image: get("image")?,
                at: get("at")?,
                text: get("text")?,
            },
            "call-site" => Source::CallSite {
                corpus,
                image: get("image")?,
                at: get("at")?,
            },
            "argument-flow" => Source::ArgumentFlow {
                chain: get("chain")?,
            },
            "measurement" => Source::Measurement { fact: get("fact")? },
            "sony-name" => Source::SonyName {
                image: get("image")?,
                platform: get("platform")?,
                firmware: get("firmware")?,
                value: get("value")?,
                of: get("enum")?,
                model: pick.get("model").cloned(),
            },
            "sony-constant" => Source::SonyConstant {
                image: get("image")?,
                platform: get("platform")?,
                firmware: get("firmware")?,
                of: get("type")?,
                field: get("field")?,
                value: get("value")?,
                integer: get("integer")?,
                model: pick.get("model").cloned(),
            },
            other => {
                return Err(PickRefused {
                    field: "kind".into(),
                    message: format!("{other:?} is no kind of source"),
                })
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(pairs: &[(&str, &str)]) -> Pick {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn a_pick_writes_its_source_and_one_lacking_a_field_names_it() {
        let p = pick(&[
            ("kind", "freebsd"),
            ("commit", "5ed7eb0d97ba"),
            ("file", "sys/kern/syscalls.master"),
            ("line", "270"),
        ]);
        assert_eq!(
            Source::from_pick(&p),
            Ok(Source::Freebsd {
                commit: "5ed7eb0d97ba".into(),
                file: "sys/kern/syscalls.master".into(),
                line: 270
            })
        );
        // Control: the same pick without its line is refused on the line.
        let mut q = p.clone();
        q.remove("line");
        assert_eq!(
            Source::from_pick(&q).map_err(|r| r.field),
            Err("line".into())
        );
    }

    #[test]
    fn a_source_s_pick_writes_it_back() {
        let sources = [
            Source::Reading {
                corpus: None,
                image: "libSceTiny.sprx".into(),
                at: "0x4".into(),
            },
            Source::Freebsd {
                commit: "5ed7eb0d97ba".into(),
                file: "sys/sys/time.h".into(),
                line: 401,
            },
            Source::SonyString {
                image: "a".into(),
                at: "0x1".into(),
                text: "t".into(),
            },
            Source::Measurement { fact: "f".into() },
            Source::SonyName {
                image: "system/common/lib/Sce.Tiny.dll.sprx".into(),
                platform: "ps4".into(),
                firmware: "11.00".into(),
                value: "0x80FF0001".into(),
                of: "Sce.Tiny.Common.ErrorCode".into(),
                model: None,
            },
            Source::SonyName {
                image: "system/common/lib/Sce.Tiny.dll.sprx".into(),
                platform: "ps4".into(),
                firmware: "11.00".into(),
                value: "0x80FF0001".into(),
                of: "Sce.Tiny.Common.ErrorCode".into(),
                model: Some("synthetic/model".into()),
            },
            Source::SonyConstant {
                image: "system/common/lib/Sce.Tiny.dll.sprx".into(),
                platform: "ps4".into(),
                firmware: "11.00".into(),
                of: "Sce.Tiny.Outer/Inner".into(),
                field: "Cross".into(),
                value: "0x80".into(),
                integer: "uint32_t".into(),
                model: Some("synthetic/model".into()),
            },
            Source::Reading {
                corpus: Some("cusa-99999".into()),
                image: "eboot.bin".into(),
                at: "0x40".into(),
            },
            Source::CallSite {
                corpus: Some("cusa-99999".into()),
                image: "eboot.bin".into(),
                at: "0x44".into(),
            },
        ];
        for s in sources {
            assert_eq!(Source::from_pick(&s.pick()), Ok(s.clone()));
        }
        // ATL-84: a corpus's reading says it, a library's does not (the control).
        let titled = Source::Reading {
            corpus: Some("cusa-99999".into()),
            image: "eboot.bin".into(),
            at: "0x40".into(),
        };
        assert_eq!(Some(&"cusa-99999".to_string()), titled.pick().get("corpus"));
        assert_eq!("reading corpus:cusa-99999/eboot.bin 0x40", titled.words());
        let own = Source::Reading {
            corpus: None,
            image: "libSceTiny.sprx".into(),
            at: "0x4".into(),
        };
        assert_eq!(None, own.pick().get("corpus"));
        assert_eq!("reading libSceTiny.sprx 0x4", own.words());
        // Control: a pick of a call site is not a reading's, though its fields are the same.
        let site = Source::CallSite {
            corpus: None,
            image: "a".into(),
            at: "0x1".into(),
        };
        assert_ne!(
            Source::from_pick(&site.pick()),
            Ok(Source::Reading {
                corpus: None,
                image: "a".into(),
                at: "0x1".into()
            })
        );
    }

    #[test]
    fn a_field_s_edit_is_the_one_it_is() {
        let f = FunctionId::base("libkernel", "52NcYU9+lEo");
        let source = Source::ConsoleRun { run: "r".into() };
        let e = FieldOf::Error
            .edit(
                &f,
                &["EINVAL".into(), "bad".into()],
                Some(source.clone()),
                vec![],
            )
            .expect("an error");
        assert!(
            matches!(e, Edit::Error { ref code, ref text, .. } if code == "EINVAL" && text == "bad")
        );
        assert_eq!(
            FieldOf::Param {
                index: 1,
                part: Part::Type
            }
            .part(),
            "1.type"
        );
        // Control: an arity that is no number is refused before any command.
        assert!(FieldOf::Arity
            .edit(&f, &["two".into()], Some(source), vec![])
            .is_err());
        // Control: a sourced field given no source is refused, the name is not.
        assert!(FieldOf::Doc { param: None }
            .edit(&f, &["x".into()], None, vec![])
            .is_err());
        assert!(FieldOf::Name.edit(&f, &["x".into()], None, vec![]).is_ok());
    }
}
