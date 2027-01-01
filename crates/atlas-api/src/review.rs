//! ATL-51: an orbdata pull request reviewed. A review is a job ([`crate::Job::Review`]): the pull
//! request fetched, its merge base and its head laid out apart from the person's working tree,
//! what it changes in names/, annotations/ and sets/ read entry by entry, and what it changes
//! checked here, never run: the check before and after, the headers and the manual pages
//! generated from each side, measured/ regenerated from the reviewer's store, a console run's
//! klog and record held to its cut. Whole pull requests only: the verdict is the pull request's,
//! and the summary is text the person copies, nothing sent anywhere.
//!
//! ATL-72: the working tree is a side too ([`crate::Job::ReviewChanges`]): HEAD against the saved
//! files, the same checks, what they change per platform and library, and the commit it offers
//! ([`crate::Job::Commit`]), made by git as the person.

use serde::{Deserialize, Serialize};

use crate::FunctionId;

/// What a review of the working tree names as its pull request (ATL-72).
pub const WORKING_TREE: &str = "working tree";

/// The review of a pull request, as the Review view shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Review {
    /// What was asked: a pull request's number, a branch or a commit, or another clone's path;
    /// [`WORKING_TREE`] for the working tree.
    pub pr: String,
    /// The pull request's head commit, and the merge base it is held to. For the working tree, the
    /// base is HEAD and the head [`WORKING_TREE`] and the digest of its changed files.
    pub head: String,
    pub base: String,
    /// What `base` is the merge base with: the branch the pull request merges into, as its host
    /// names it, or in words the project's HEAD.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub against: String,
    pub verdict: Verdict,
    /// Every check that has ended, in the order they ran.
    pub checks: Vec<ReviewCheck>,
    /// The checks not ended yet, by name: nothing is known of them (atl-107.65). Empty once
    /// every check has.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pending: Vec<String>,
    /// What it changes, library by library, each entry once.
    pub changes: Vec<ReviewChange>,
    /// Head readings of changed functions that retain explicit reasons. A retained reason
    /// is historical evidence; only the reading's remaining needs say it is still open.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub readings: Vec<crate::Reading>,
    /// The readings are still being made, so `readings` holds none yet (atl-107.65).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub readings_pending: bool,
    /// Why the open items of some of its functions are not known and will not be: `readings` and
    /// the functions' counts say nothing of those, so none is not said of them (atl-107.65).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub readings_unread: Option<String>,
    /// Every file it changes, as git says it (`A`, `M`, `D`, a rename's `R`).
    pub files: Vec<ChangedFile>,
    /// The verdict, the checks and a note per change, as text to copy; for the working tree, the
    /// commit message ([`Mine::message`]).
    pub summary: String,
    /// ATL-72: what a review of the working tree adds: the unsaved edits it leaves out, what the
    /// saved files change per platform and library, the files outside the data, the commit it
    /// offers and the commits made from it. None for a pull request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mine: Option<Mine>,
    /// A successful service merge is acceptance; decisions alone do not accept the batch.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub merged: bool,
}

impl Review {
    /// Whether anything of it is still to come: a check, or the changed functions' readings.
    pub fn is_pending(&self) -> bool {
        !self.pending.is_empty() || self.readings_pending
    }

    /// Explicitly reasoned items still unresolved in the reviewed head's current C.
    pub fn open_reading_items(&self) -> usize {
        self.readings
            .iter()
            .flat_map(|r| &r.items)
            .filter(|i| !i.settled() && i.has_reason())
            .count()
    }
}

/// A function on the image whose choices are being reviewed.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ReviewFunctionId {
    pub platform: String,
    /// Empty only for a names entry whose library is unmeasured.
    pub firmware: String,
    pub function: FunctionId,
}

/// What the Review view opens of a review: what [`crate::Atlas::review_ready`] is asked of.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReviewAsk {
    /// [`crate::Atlas::review_function_after`].
    After(ReviewFunctionId),
    /// [`crate::Atlas::review_function_detail`].
    Compared(ReviewFunctionId),
    /// [`crate::Atlas::review_call_sites`].
    Callers(ReviewFunctionId),
    /// [`crate::Atlas::review_detail`].
    Change(usize),
}

/// The person's decision; returning a function requires a comment.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mark", rename_all = "snake_case")]
pub enum ReviewMark {
    #[default]
    Unread,
    Ok,
    Returned {
        comment: String,
    },
}

/// A previous decision, kept even after the function changes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewMarkAt {
    pub head: String,
    pub mark: ReviewMark,
}

/// One function of the batch, with its own last changing commit and decisions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewFunction {
    pub id: ReviewFunctionId,
    #[serde(default)]
    pub name: String,
    /// What this PR changes. The old fn_<start> or NID remains in id.function.function.
    #[serde(default)]
    pub summary: ReviewFunctionSummary,
    /// None when the head's reading could not be opened, or is not read yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_items: Option<usize>,
    /// Its open items are not read yet (atl-107.65): their number is not known, never none.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub open_items_pending: bool,
    pub head: String,
    /// Entry numbers in Review::changes, including annotations owned by this batch function.
    pub changes: Vec<usize>,
    pub mark: ReviewMark,
    pub history: Vec<ReviewMarkAt>,
    /// The latest model submission's committed provenance; ordinary corrections retain it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_run: Option<ModelRun>,
    /// Commit metadata could not be read. The readable model is retained, without a path.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub model_run_unreadable: bool,
}

/// A compact record of a successful function's ladder, independent of the run report.
/// It contains no provider responses, credentials, usage or source quotations.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelRun {
    pub model: String,
    /// Earlier rungs, in order. Empty when the first model chose.
    pub escalations: Vec<ModelEscalation>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelEscalation {
    pub model: String,
    pub reason: ModelEscalationReason,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reason", rename_all = "snake_case", deny_unknown_fields)]
pub enum ModelEscalationReason {
    LowConfidence {
        /// Decimal strings preserve the run's numbers without rounding to percentages.
        confidence: String,
        threshold: String,
    },
    Refusals {
        count: usize,
        /// Short GUI labels of the last refusal's items, never the submitted text or sources.
        items: Vec<String>,
    },
}

/// An open pull request of this project's origin, as the service names its current head.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequestHead {
    pub pr: String,
    pub title: String,
    pub head: String,
    /// The branch it merges into; empty where the service does not say.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub base: String,
    /// Its own branch; empty where the service does not say.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub branch: String,
}

/// One row of Review's open pull requests, with all of its functions and their decisions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequestReview {
    pub pull_request: PullRequestHead,
    /// None are known while `functions_pending`, or where it is `unread`.
    pub functions: Vec<ReviewFunction>,
    /// Whether its functions are still to be read (atl-107.65): an empty list is not none then.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub functions_pending: bool,
    /// Why its functions could not be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unread: Option<String>,
}

/// What is known of the open pull requests now ([`crate::Atlas::pull_requests_known`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnownPullRequests {
    pub pulls: Vec<PullRequestReview>,
    /// Whether the host is being asked again: `pulls` are those it named before.
    pub asking: bool,
}

impl KnownPullRequests {
    /// Whether more is to come.
    pub fn is_pending(&self) -> bool {
        self.asking || self.pulls.iter().any(|p| p.functions_pending)
    }
}

/// Merge the reviewed head, after every function at that head has been marked OK.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergeReview {
    pub against: crate::Revision,
    pub pr: String,
    pub head: String,
}

impl PullRequestReview {
    pub fn all_ok(&self) -> bool {
        !self.functions_pending
            && !self.functions.is_empty()
            && self.functions.iter().all(|f| f.mark == ReviewMark::Ok)
    }
}

/// Set one function's mark at the head that was read. A moved head is refused.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkReview {
    pub against: crate::Revision,
    pub pr: String,
    pub function: ReviewFunctionId,
    pub head: String,
    pub mark: ReviewMark,
}

/// ATL-72, Review what I changed: the working tree against HEAD.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mine {
    /// The session's unsaved edits when it was reviewed, each as the history says it: not in the
    /// review, which reads the files as saved.
    pub unsaved: Vec<String>,
    /// What the saved files change, platform by platform (PS4 first) and library by library; what
    /// is of no one library last.
    pub libraries: Vec<MineLibrary>,
    /// Every file changed outside names/, annotations/, sets/, measured/, external/ and
    /// orbatlas.toml: a commit is refused while there is one, and it is left alone.
    pub outside: Vec<String>,
    /// The commit message the review gives for one commit of every file: a short first line, then
    /// a paragraph per library.
    pub message: String,
    /// One commit per library: each library's files and message, the files of no one library
    /// (sets/, external/, orbatlas.toml) last.
    pub parts: Vec<CommitPart>,
    /// The commits made from this review, the first first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub committed: Vec<Committed>,
}

/// What the saved files change of one library on one platform: each list names the entries.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MineLibrary {
    /// `ps4`, `ps5`; none for what is of no one library (sets/, external/, orbatlas.toml).
    pub platform: Option<String>,
    pub library: String,
    /// Entries added or given a name: a function, a structure, an unexported function.
    pub named: Vec<String>,
    /// Entries whose return type or a type of theirs changed.
    pub retyped: Vec<String>,
    /// Entries marked ready.
    pub ready: Vec<String>,
    /// Entries taken across from the other platform (`from:`).
    pub taken: Vec<String>,
    /// annotations/ entries added or changed: the image's structures, globals, functions, locals.
    pub annotated: Vec<String>,
    /// Entries changed otherwise, or removed.
    pub other: Vec<String>,
    /// Its files the working tree changes.
    pub files: Vec<String>,
}

/// One commit the review offers: what it is of (`PS4 libkernel`), its files and its message.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitPart {
    pub of: String,
    pub files: Vec<String>,
    pub message: String,
}

/// A commit made from the review.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Committed {
    pub commit: String,
    /// Its message's first line.
    pub subject: String,
    pub files: usize,
}

/// The whole pull request taken or left: nothing in between.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "verdict", rename_all = "snake_case")]
pub enum Verdict {
    /// Every check passes.
    Accept,
    /// A check fails, or cannot be verified here: each said.
    Reject { why: Vec<String> },
    /// It changes no file, so nothing was checked: why.
    Nothing { why: String },
    /// Not every check has ended: there is no verdict yet ([`Review::pending`], atl-107.65).
    Checking,
    /// The checks were stopped before every one ended, so there is no verdict: why.
    Unfinished { why: String },
}

impl Verdict {
    pub fn words(&self) -> String {
        match self {
            Verdict::Accept => "accept: every check passes".into(),
            Verdict::Reject { why } => format!("reject: {}", why.join("; ")),
            Verdict::Nothing { why } => format!("nothing to review: {why}"),
            Verdict::Checking => "no verdict yet: the checks are running".into(),
            Verdict::Unfinished { why } => {
                format!("no verdict: the checks did not all end ({why})")
            }
        }
    }
}

/// How a check came out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Pass,
    Fail,
    /// What it checks cannot be made again here (a firmware the store lacks): it fails the
    /// verdict, as a failure does.
    CannotVerify,
}

impl Outcome {
    pub fn words(self) -> &'static str {
        match self {
            Outcome::Pass => "pass",
            Outcome::Fail => "FAIL",
            Outcome::CannotVerify => "cannot verify",
        }
    }
}

/// One check of the pull request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewCheck {
    /// Which: `files`, `check`, `generated`, `measured`, `hardware`.
    pub check: String,
    pub outcome: Outcome,
    /// What it found, in a line.
    pub said: String,
    /// What it found, each thing on a line of its own.
    pub lines: Vec<String>,
    /// What it found, as facts for a front end to word (ATL-55.10, board `Review`); `said` and
    /// `lines` stay its precise wording.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub found: Option<Found>,
}

/// What a check found, by its kind (ATL-55.10).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "found", rename_all = "snake_case")]
pub enum Found {
    /// `files`: how many files it changes, and how many of them are no plain file.
    Files { changed: usize, not_plain: usize },
    /// `check`: each conflict the pull request adds, how many it takes away, and how many of its
    /// files do not read; and each reading of a person's, and each set with numbers that are not
    /// shown, that it brings and the tool could not verify, which is no conflict.
    Conflicts {
        new: Vec<Conflict>,
        gone: usize,
        unreadable: usize,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        not_verified: Vec<String>,
    },
    /// `generated`: how many files of include/ and man/ change and are new, the files no longer
    /// generated, and the libraries the generator refuses with the pull request.
    Generated {
        changed: usize,
        added: usize,
        gone: Vec<String>,
        refused: Vec<String>,
    },
    /// `measured`: what remaking measured/ from the reviewer's store says, over how many of its
    /// files the pull request changes.
    Measured { measured: Remade, files: usize },
    /// `hardware`: how many console runs it adds or changes, and how many of them are at fault.
    Hardware { runs: usize, faults: usize },
}

/// What remaking measured/ from the reviewer's store says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Remade {
    /// The pull request leaves measured/ as it is (but for what the console's runs give).
    Untouched,
    /// What it changes is what the store gives, byte for byte.
    Reproduces,
    /// It is not what the store gives.
    Differs,
    /// The store lacks what it is made from, or it was made by other measuring code.
    CannotVerify,
    Cancelled,
}

/// A conflict a pull request adds: the file and the entry it is in, the check's code, and the
/// NID of a function's name where the entry names one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Conflict {
    pub file: String,
    /// The library the file is of, where it is a library's.
    pub library: Option<String>,
    /// Where in the file: `functions.sceTinyNoSuchFunction`.
    pub at: String,
    /// The entry's name: `sceTinyNoSuchFunction`.
    pub subject: String,
    /// The check's code: `not-measured`.
    pub code: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nid: Option<String>,
    /// The check's own message.
    pub message: String,
}

/// What kind of entry a change is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    /// names/: an export's name and prototype.
    Function,
    /// names/: an API structure.
    Structure,
    /// names/: a set of constants.
    ConstantSet,
    /// names/: a set bound to a parameter, a field or a type.
    Binding,
    /// names/: a data object.
    Object,
    /// names/ `labels`, annotations/ `functions`: an unexported function.
    InternalFunction,
    /// annotations/: a structure of the image.
    ImageStructure,
    /// annotations/: a global.
    Global,
    /// annotations/: a local of a function.
    Local,
    /// A reading need explicitly left open, with its reason.
    ReadingOpen,
    /// sets/: a set of functions.
    Set,
    /// A file of names/ or annotations/ added or removed whole, or its own keys (`schema`,
    /// `library`, `image`) changed: one change, the file's path its subject and the keys its
    /// fields; the entries it adds, removes or changes follow it, each a change of its own.
    File,
}

impl ChangeKind {
    pub fn words(self) -> &'static str {
        match self {
            ChangeKind::Function => "function",
            ChangeKind::Structure => "structure",
            ChangeKind::ConstantSet => "constant set",
            ChangeKind::Binding => "binding",
            ChangeKind::Object => "object",
            ChangeKind::InternalFunction => "internal function",
            ChangeKind::ImageStructure => "image structure",
            ChangeKind::Global => "global",
            ChangeKind::ReadingOpen => "open reading item",
            ChangeKind::Local => "local",
            ChangeKind::Set => "set of functions",
            ChangeKind::File => "file",
        }
    }
}

/// Whether an entry is new, gone or changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeState {
    Added,
    Removed,
    Changed,
}

impl ChangeState {
    pub fn words(self) -> &'static str {
        match self {
            ChangeState::Added => "added",
            ChangeState::Removed => "removed",
            ChangeState::Changed => "changed",
        }
    }
}

/// One entry the pull request changes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewChange {
    /// Its number in the review: what [`crate::Atlas::review_detail`] is asked with.
    pub id: usize,
    /// The library its file is of (`ps5/libX` for another platform's names), or the set's name.
    pub library: String,
    /// The file, relative to the project.
    pub file: String,
    pub kind: ChangeKind,
    /// The entry: a function's name, a structure's, a global's, `0x…` for an address.
    pub subject: String,
    pub state: ChangeState,
    /// The function it is of, where it is of one: its C, header and manual page are shown.
    pub function: Option<FunctionId>,
    /// Ownership independent of whether the current view can navigate to this image.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<ReviewFunctionId>,
    /// Each part that differs, before and after.
    pub fields: Vec<FieldChange>,
    /// The sources of the entry as the pull request leaves it (as it was, where it is removed).
    pub sources: Vec<String>,
    /// Structured choices, retaining per-part evidence independently of display prose.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<ReviewChoice>,
}

impl ReviewChange {
    /// Whether it is a variable's reason saved under the variable's new name and otherwise as it
    /// was (atl-107.77).
    pub fn is_renamed_reason(&self) -> bool {
        self.kind == ChangeKind::ReadingOpen
            && matches!(&self.fields[..], [one]
                if one.field == "item" && one.before.is_some() && one.after.is_some())
    }

    /// How the entry changes, in words.
    pub fn state_words(&self) -> &'static str {
        if self.is_renamed_reason() {
            RENAMED_REASON
        } else {
            self.state.words()
        }
    }
}

/// What a review says of a reason whose variable alone has another name.
pub const RENAMED_REASON: &str = "renamed, same reason";

/// One part of an entry, before and after; `None` where it is not there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldChange {
    /// `name`, `returns`, `params.0.type`, `fields.8.name`, `ready`, `see_also`.
    pub field: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

/// A file the pull request changes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangedFile {
    pub status: String,
    pub path: String,
}

/// A side of a review.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewSide {
    Before,
    After,
}

/// One change opened: what its function's header, manual page and C are before and after.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewDetail {
    pub change: usize,
    /// The library's headers, the lines that differ with some around them.
    pub header: Vec<DiffLine>,
    /// The function's manual page (mdoc), likewise.
    pub manual: Vec<DiffLine>,
    /// The function's C, decompiled with each side's annotations, likewise: the lines that differ
    /// with some around them, empty where it is the same.
    pub c: Vec<DiffLine>,
    /// The same C, aligned by code_comparison's rule for a before/after view.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub c_rows: Vec<crate::ComparedLine>,
    /// The reviewed function's own name on the base side, resolved by its full identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before_name: Option<String>,
    /// Complete before-C, independent of the optional alignment.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub before_c: Vec<String>,
    /// The sides whose C could not be read, the notes saying why: what it says there is not known,
    /// so no line of the other is added or removed, and the two are not aligned.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub c_unread: Vec<ReviewSide>,
    /// What could not be shown, and why.
    pub notes: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<ReviewChoice>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub open_items: Vec<ReviewOpenItem>,
    /// Complete after-C from the ordinary function_c query. Line references below are zero based.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub after_c: Vec<crate::CodeLine>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after_image: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub renamed: Vec<ReviewIdentifier>,
}

impl ReviewDetail {
    /// Project the recorded/detail answer into the After query without inventing evidence.
    pub fn without_c_alignment(mut self) -> Self {
        self.c.clear();
        self.c_rows.clear();
        self.notes
            .retain(|n| n != crate::words::REVIEW_ALIGNMENT_FALLBACK);
        self
    }
}

/// One line of a difference.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffLine {
    pub kind: DiffKind,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffKind {
    /// On both sides.
    Same,
    /// Only after.
    Added,
    /// Only before.
    Removed,
    /// Lines on both sides left out: the text says how many.
    Skipped,
}

impl DiffLine {
    /// The line as a unified diff prints it.
    pub fn unified(&self) -> String {
        match self.kind {
            DiffKind::Same => format!(" {}", self.text),
            DiffKind::Added => format!("+{}", self.text),
            DiffKind::Removed => format!("-{}", self.text),
            DiffKind::Skipped => format!("@@ {}", self.text),
        }
    }
}

/// Counts are entries changed, rather than individual fields changed on an entry.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewFunctionSummary {
    pub name: bool,
    pub prototype: bool,
    pub locals: usize,
    pub globals: usize,
    pub structures: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReviewChoiceKind {
    Name,
    Returns,
    Parameter {
        position: usize,
    },
    Local {
        storage: String,
    },
    Global {
        address: String,
    },
    Structure {
        id: String,
    },
    Field {
        structure: String,
        offset: String,
    },
    ReadingOpen {
        key: String,
        /// The name the same reason was saved under before, where the decompiler numbered its
        /// variable again (atl-107.77).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        was: Option<String>,
    },
    Other,
}

/// The stored source and its original `for` parts. Reading denotes a person's choice;
/// ModelReading retains the choosing model, image, address and exact quoted instruction.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewChoiceSource {
    pub source: crate::Source,
    pub parts: Vec<String>,
    /// Original source record as JSON, retaining optional notes and structured flow evidence.
    pub recorded: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewChoice {
    /// Entry identity in its file (address/storage or persistent structure id), never its name.
    pub entry: String,
    /// In a function's detail, the function this choice is of: the reviewed one, or another whose
    /// entry the submission owns too (an internal callee's name, local or open reason). None for
    /// what is of no one function (a global, a structure), and outside a function's detail.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub function: Option<ReviewFunctionId>,
    pub field: String,
    pub kind: ReviewChoiceKind,
    pub before: Option<String>,
    pub after: Option<String>,
    pub sources: Vec<ReviewChoiceSource>,
    /// Evidence of the previous value, kept independently on replacements and removals.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub before_sources: Vec<ReviewChoiceSource>,
    /// The base image's decompiler reading of this value where the base files store none: the
    /// function's own fn_… name, a parameter's param_N or declared type, a local's name or
    /// declared type. Never a stored choice; None where the base C shows no such token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guess: Option<String>,
    pub warnings: Vec<String>,
    /// Identifier used by this choice in after-C, including a type-only choice's existing name.
    pub identifier: Option<String>,
    pub identifier_lines: Vec<usize>,
    /// (line, token) in after_c, resolved by the code view's token subjects, never spelling.
    /// Also retains the code resolver's declaration and parameter identities.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub identifier_tokens: Vec<(usize, usize)>,
    pub evidence_lines: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewOpenItem {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stale: Option<crate::ReadingOpenStatus>,
    pub key: String,
    /// The key the file has, where the C now has another name for the variable the reason is of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub written: Option<String>,
    pub reason: String,
    pub sources: Vec<ReviewChoiceSource>,
    /// None when the item cannot be matched to the head's reading or form steps.
    pub open: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewIdentifier {
    pub choice: usize,
    pub before: Option<String>,
    pub after: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn function_decisions_serialize_explicitly_and_unknown_marks_are_refused() {
        let mark = ReviewMark::Returned {
            comment: "Explain the pointer".into(),
        };
        let encoded = serde_json::to_value(&mark).unwrap();
        assert_eq!(encoded["mark"], "returned");
        assert_eq!(serde_json::from_value::<ReviewMark>(encoded).unwrap(), mark);
        assert_eq!(serde_json::to_value(ReviewMark::Ok).unwrap()["mark"], "ok");
        // Controls: unread is distinct from approval, and an unknown decision is never approval.
        assert_ne!(ReviewMark::default(), ReviewMark::Ok);
        assert!(
            serde_json::from_value::<ReviewMark>(serde_json::json!({"mark": "ready"})).is_err()
        );
    }

    #[test]
    fn a_verdict_and_an_outcome_serialise_by_name() {
        let v = serde_json::to_value(Verdict::Reject {
            why: vec!["check fails".into()],
        })
        .expect("serialises");
        assert_eq!(v["verdict"], "reject");
        assert_eq!(
            serde_json::to_value(Outcome::CannotVerify).expect("serialises"),
            "cannot_verify"
        );
        // Control: a verdict atlas-api does not know is refused, never read as one it does.
        assert!(serde_json::from_value::<Verdict>(serde_json::json!({"verdict": "half"})).is_err());
    }

    #[test]
    fn a_diff_line_prints_as_a_unified_diff() {
        let l = |kind, text: &str| DiffLine {
            kind,
            text: text.into(),
        };
        assert_eq!(l(DiffKind::Added, "x").unified(), "+x");
        assert_eq!(l(DiffKind::Removed, "x").unified(), "-x");
        // Control: a line on both sides is neither.
        assert_eq!(l(DiffKind::Same, "x").unified(), " x");
    }
}
