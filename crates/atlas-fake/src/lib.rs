//! The Atlas trait implemented from recorded answers: the front end runs and is tested without the application behind it.
//!
//! ATL-1: the recording is made by `cargo xtask record-spike` from atlas-app over ps4-abi's data and
//! the owner's store (ATL-6) and kept under `~/.cache/orbatlas-spike/`, never in this repository (it
//! holds Sony's code as decompiled C).
//! ATL-2.1: it holds serve's answer to each command recorded (`cargo xtask record-commands`), and
//! the fake applies a command it has an answer for to an in-memory copy of the recording.
#![forbid(unsafe_code)]

mod code;
mod function;
pub mod replay;
pub mod spike;
pub mod structures;

pub use code::{type_of, CodeViews};

pub use function::{source_subjects, FunctionViews};

/// The texts the recorder records the function view's edits with (ATL-2.3), so a test that
/// types them makes an edit that has an answer.
pub mod typed {
    /// ATL-85: a type of its own made from sceTinyTakesPath's return type step, in the family
    /// panel: its name, the family's note, and its rows (value, name, the person's note), each
    /// taking as its source the call site proposed under it at `SITES` (the first of each
    /// source, `CallSites::cited(1)`: its own image, the other libraries, the caller corpus).
    pub mod own {
        pub const FUNCTION: &str = "sceTinyTakesPath";
        pub const SET: &str = "SceTinyStatus";
        pub const NOTE: &str = "what the last call left";
        pub const ROWS: [(&str, &str, &str); 2] = [
            ("0", "SCE_TINY_STATUS_NONE", ""),
            ("1", "SCE_TINY_STATUS_DONE", "set once the call is finished"),
        ];
        pub const SITES: [usize; 2] = [0, 2];

        /// The rows as the panel holds them, each with the call site it takes where `sourced`.
        pub fn rows(sites: &atlas_api::CallSites, sourced: [bool; 2]) -> Vec<atlas_api::ValueRow> {
            let cited = sites.cited(1);
            ROWS.iter()
                .zip(SITES)
                .zip(sourced)
                .map(
                    |(((value, name, note), site), sourced)| atlas_api::ValueRow {
                        value: value.to_string(),
                        name: name.to_string(),
                        source: cited.get(site).filter(|_| sourced).map(|(_, s)| s.clone()),
                        name_source: None,
                        note: Some(note.to_string()).filter(|n| !n.is_empty()),
                    },
                )
                .collect()
        }
    }
    /// ATL-86: a type of its own made from fnFlagsGate's return type step, from the values the
    /// panel proposes (-22, which its code returns and a caller compares the result with, and 0):
    /// the rows as proposed, nothing typed; then the first named, its first place taken as its
    /// source, the others dropped.
    pub mod values {
        pub const FUNCTION: &str = "fnFlagsGate";
        pub const SET: &str = "SceTinyGate";
        pub const NAME: &str = "SCE_TINY_GATE_REFUSED";

        /// The rows as the panel proposes them: each value measured, no name, no source.
        pub fn proposed(own: &atlas_api::OwnType) -> Vec<atlas_api::ValueRow> {
            own.values
                .iter()
                .map(|v| atlas_api::ValueRow {
                    value: v.value.to_string(),
                    name: String::new(),
                    source: None,
                    name_source: None,
                    note: None,
                })
                .collect()
        }

        /// The row kept: the first value, named, the first place it is seen its source.
        pub fn kept(own: &atlas_api::OwnType) -> Vec<atlas_api::ValueRow> {
            own.values
                .first()
                .map(|v| atlas_api::ValueRow {
                    value: v.value.to_string(),
                    name: NAME.into(),
                    source: v.seen.first().map(|(_, s)| s.clone()),
                    name_source: None,
                    note: None,
                })
                .into_iter()
                .collect()
        }

        /// The edit Apply makes of the row kept.
        pub fn edit(own: &atlas_api::OwnType, library: &str) -> atlas_api::Edit {
            atlas_api::Edit::ConstantOwn {
                library: library.into(),
                set: SET.into(),
                kind: atlas_api::SetKind::Enum,
                base: own.base.clone().unwrap_or_else(|| "int32_t".into()),
                note: None,
                rows: kept(own),
                of: Some(own.of.clone()),
                bind: None,
                source: own.source.as_ref().map(|l| l.pick.clone()),
            }
        }
    }
    /// Owner, 2026-10-15 ("names cannot be edited"): tiny's family clockid changed in place, in
    /// the family panel. Its value of one's own, 16, renamed `NAME` (the row as the panel fills
    /// it: its value's words, the name typed, its note, the source it records), and the name
    /// `TAKEN` (FreeBSD's CLOCK_REALTIME, 0 in the family already), refused at the row as typed.
    /// The family renamed `RENAMED`, and `TAKEN_TYPE`, a standard type, refused.
    pub mod in_place {
        use atlas_api::{ConstantSet, Edit, RowsAsk, ValueRow};

        pub const SET: &str = "clockid";
        pub const VALUE: i64 = 16;
        pub const NAME: &str = "SCE_CLOCK_SAMPLE";
        pub const TAKEN: &str = "CLOCK_REALTIME";
        pub const RENAMED: &str = "SceTinyClock";
        pub const TAKEN_TYPE: &str = "int32_t";

        /// The row of the value edited, named `name`, as the panel holds it.
        pub fn row(set: &ConstantSet, name: &str) -> Option<ValueRow> {
            let v = set.values.iter().find(|v| v.value == VALUE)?;
            Some(ValueRow {
                value: v.words.clone(),
                name: name.into(),
                source: v.sources.first().cloned(),
                name_source: v.name_source.clone(),
                note: v.note.clone(),
            })
        }

        /// The row as the panel asks it, as it is typed.
        pub fn ask(set: &ConstantSet, name: &str) -> Option<RowsAsk> {
            Some(RowsAsk {
                library: set.library.clone(),
                base: set.base.clone().unwrap_or_else(|| "int32_t".into()),
                rows: vec![row(set, name)?],
                set: Some(set.name.clone()),
                was: Some(VALUE),
            })
        }

        /// The edit Apply makes of the row named `name`.
        pub fn edit(set: &ConstantSet, name: &str) -> Option<Edit> {
            let r = row(set, name)?;
            Some(Edit::ConstantValue {
                library: set.library.clone(),
                set: set.name.clone(),
                value: VALUE,
                name: name.into(),
                source: r.source?,
                name_source: r.name_source,
                note: r.note,
                was: Some(VALUE),
            })
        }

        /// The family renamed `to`.
        pub fn rename(library: &str, to: &str) -> Edit {
            Edit::ConstantRename {
                library: library.into(),
                set: SET.into(),
                to: to.into(),
            }
        }
    }
    pub const DOC: &str = "atlas: a doc.";
    /// ATL-55.4: what RETURN VALUES says, typed.
    pub const RETURNS_DOC: &str = "atlas: 0 on success.";
    pub const ERROR_CODE: &str = "SCE_KERNEL_ERROR_EATLAS";
    pub const ERROR_TEXT: &str = "atlas: an error.";
    pub const RETURNS: &str = "int";
    pub const PARAM_NAME: &str = "atlas_from";
    pub const PARAM_TYPE: &str = "const char *";
    pub const ARITIES: &[u32] = &[2, 3];
    /// ATL-2.4: the code view's.
    pub const IMAGE_STRUCTURE: &str = "atlas_image_struct";
    pub const IMAGE_STRUCTURE_SIZE: u64 = 16;
    pub const GLOBAL: &str = "atlas_global";
    pub const GLOBAL_FIELD: &str = "atlas_field";
    /// ATL-16: a global named a single variable, and its type; a data object named by its NID.
    pub const VARIABLE: &str = "atlas_variable";
    pub const VARIABLE_TYPE: &str = "uint32_t";
    /// A type narrower than the access its variable is offered over: the variable covers its
    /// type's one byte, not the panel's range.
    pub const VARIABLE_NARROW: &str = "uint8_t";
    /// A variable typed a pointer to a structure (one of the image's, or one not defined yet): what
    /// a global the code loads and dereferences is.
    pub const VARIABLE_POINTER: &str = "struct TinyPair *";
    /// A variable typed by a name the decompiler is told nothing of (no structure of tiny's, no
    /// header, no set): Name… warns before Apply (owner, 2026-10-16).
    pub const VARIABLE_UNTOLD: &str = "TinyHandle";
    /// The structure a variable is made pointing to, in the same edit (owner, 2026-10-16).
    pub const POINTEE: &str = "TinyHandleState";
    pub const OBJECT: &str = "atlas_object";
    /// ATL-40: a global placed as an instance of a structure the project's annotations/ has.
    pub const INSTANCE: &str = "atlas_instance";
    /// ATL-5.10b: a name typed for an unexported function start.
    pub const LABEL: &str = "atlas_label";
    /// ATL-2.9: a page typed under SEE ALSO.
    pub const SEE_ALSO: &str = "atlas_see_also(3)";
    /// A person's note on a function, two lines: the first is what a list shows of it.
    pub const NOTE: &str = "returns an error code: come back to it once constants read as names\nthe value is an int32_t";
    /// ATL-42: a field of an image's structure typed in its field table, and what a structure
    /// renamed is renamed with (its name, then this).
    pub const FIELD: &str = "atlas_table_field";
    pub const RENAMED: &str = "_atlas";
    /// ATL-44: the types whose size the recorder asks of a field, beside those its tables hold:
    /// a pointer, an int, an array of 11, and one this tool cannot size ([`UNSIZED`]).
    pub const FIELD_TYPES: &[&str] = &["const char *", "int", "int [11]", "uint32_t", UNSIZED];
    /// A type no size is known of: the size stays a person's.
    pub const UNSIZED: &str = "AtlasOpaque";
    /// ATL-39: a prototype typed for an unexported function: its return type, and its one
    /// parameter's type and name.
    pub const PROTOTYPE_RETURNS: &str = "int32_t";
    pub const PROTOTYPE_PARAM: (&str, &str) = ("int32_t", "atlas_param");

    /// The prototype the recorder types for an unexported function.
    pub fn prototype() -> atlas_api::InternalPrototype {
        atlas_api::InternalPrototype {
            returns: PROTOTYPE_RETURNS.into(),
            params: vec![atlas_api::Param {
                ty: PROTOTYPE_PARAM.0.into(),
                name: PROTOTYPE_PARAM.1.into(),
            }],
        }
    }

    /// The name the recorder gives the `k`th local of the first function.
    pub fn local(k: usize) -> String {
        format!("atlas_local_{k}")
    }

    /// The name the recorder gives the `k`th value of a merged variable.
    pub fn value(k: usize) -> String {
        format!("atlas_value_{k}")
    }

    /// ATL-45: the names and types the recorder splits a local into, its `k`th definition or
    /// range each (the types of the first two, then none); and the name it gives every one at once.
    pub fn split(k: usize) -> String {
        format!("atlas_split_{k}")
    }
    pub const SPLIT_TYPES: [&str; 2] = ["int64_t", "uint64_t"];
    pub const SPLIT_SHARED: &str = "atlas_split";
}

use std::path::{Path, PathBuf};

use atlas_api::{
    Applied, ArgValues, Atlas, CallAt, CallCard, CarryView, CheckAsk, Checked, Command,
    ConstantList, ConstantSet, CustomizeForm, CustomizeLocal, Declaration, Edit, EvidenceEntry,
    Family, FamilyYield, FillIn, FormFor, FunctionC, FunctionId, FunctionList, HeaderProposal,
    Layout, Layouts, ListQuery, LocalId, ManualPage, PageId, Proposals, Range, Refusal, Revision,
    SourceForm, StepAt, StepList, Steps, Subject, Token, TokenAt, TokenKind, TokenMenu, Versions,
};
use atlas_api::{CodeLine, Followed, GlobalProposal, Listing, TrialAsk, View};

mod constants;
mod jobs;
pub use jobs::{job_gaps, JobRecord, ReviewMerge, ReviewRecord};
mod project;
pub use project::FakeProjects;
mod preview;
pub use preview::Previews;
mod shapes;
use serde::{Deserialize, Serialize};

/// An argument: a function and a parameter's position.
pub type Argument = (FunctionId, usize);
/// Libraries and run-local attempted identities, in canonical order.
pub type NextFunctionRun = (Vec<String>, Vec<atlas_api::ReviewFunctionId>);
pub type SelectedFunctionRun = (
    atlas_api::NextFunctionSelection,
    Vec<atlas_api::ReviewFunctionId>,
);
/// What a family is asked with: the library, the family, the argument it is held to.
pub type FamilyAsked = (String, Family, Option<Argument>);
/// What headers are asked with: the library, the tree, the argument whose name proposes them.
pub type HeadersAsked = (String, String, Argument);

/// Every answer the fake gives, as recorded.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Recording {
    /// What it was recorded from: the tool, its commit, the image.
    pub recorded_from: String,
    pub revision: Option<Revision>,
    pub functions: Vec<(FunctionId, String)>,
    pub c: Vec<FunctionC>,
    /// A refusal is an answer too, and is recorded as one.
    pub cards: Vec<(CallAt, Result<CallCard, Refusal>)>,
    pub menus: Vec<(TokenAt, Result<TokenMenu, Refusal>)>,
    pub forms: Vec<CustomizeForm>,
    pub steps: Vec<Steps>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub next_functions: Vec<(Vec<String>, Result<atlas_api::NextFunction, Refusal>)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub next_function_runs: Vec<(NextFunctionRun, Result<atlas_api::NextFunction, Refusal>)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub selected_function_runs: Vec<(
        SelectedFunctionRun,
        Result<atlas_api::NextFunction, Refusal>,
    )>,
    #[serde(default)]
    pub readings: Vec<atlas_api::Reading>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub submissions: Vec<(
        atlas_api::SubmitFunction,
        Result<String, atlas_api::SubmitRefusal>,
    )>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub submission_previews: Vec<(atlas_api::SubmitFunction, atlas_api::SubmitPreviewResult)>,
    /// Preconditions for the post-edit readings, captured after each edit's setup.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub readings_before: Vec<(Edit, Vec<atlas_api::Reading>)>,
    /// Reading answers after recorded edits; replay never guesses the domain computation.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub readings_after: Vec<(Edit, Vec<atlas_api::Reading>)>,
    pub pages: Vec<ManualPage>,
    /// The version bar of each library recorded.
    #[serde(default)]
    pub versions: Vec<Versions>,
    /// serve's answer to each command recorded, asked of the recording's state with its setup
    /// applied first where it has one: its message, or its refusal.
    #[serde(default)]
    pub commands: Vec<(Edit, Result<String, Refusal>)>,
    /// ATL-20: what each command recorded that was applied leaves unsaved, asked of the Atlas it
    /// was applied to. The fake answers [`Atlas::unsaved`] with what the edits since the last
    /// save leave, merged. An edit with a setup holds the whole sequence's answer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unsaved: Vec<(Edit, atlas_api::Unsaved)>,
    /// atl-108.8: the commands recorded as answered once others are applied, each with those
    /// others, in order (a SEE ALSO page removed once it is added, a local typed as a structure
    /// once the structure is made): what a person does one after the other. Each is asked of a
    /// fresh Atlas its setup is applied to first; the fake checks the prerequisite state too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub setups: Vec<(Edit, Vec<Edit>)>,
    /// The recorded refusals to setup-dependent commands asked of a pristine Atlas.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub setup_refusals: Vec<replay::Answered>,
    /// ATL-62: the files the recorded save refused, each with why and where it is fixed: the
    /// fake's save keeps the edits that changed them, in their order, and writes the rest. Empty
    /// where it wrote everything, as atlas-app's save over tiny does.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub save_refused: Vec<atlas_api::FileRefused>,
    /// ATL-2.5: each library's API structures, each structure and its steps, what is proposed
    /// for its name (`None`) and each field, and each library's module state with each range's
    /// steps.
    #[serde(default)]
    pub layouts: Vec<Layouts>,
    #[serde(default)]
    pub layout: Vec<Layout>,
    #[serde(default)]
    pub layout_steps: Vec<(String, StepList)>,
    #[serde(default)]
    pub proposals: Vec<((String, Option<usize>), Proposals)>,
    #[serde(default)]
    pub module_state: Vec<(String, Vec<Range>)>,
    #[serde(default)]
    pub range_steps: Vec<((String, u64, u64), StepList)>,
    /// ATL-55.9: each range whole.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub range_details: Vec<((String, u64, u64), atlas_api::RangeDetail)>,
    /// The function view's answers (ATL-2.3).
    #[serde(default)]
    pub function_views: FunctionViews,
    /// ATL-2.6: each library's constant sets, each set whole, what a family yields (for an
    /// argument or none), the headers a parameter proposes, and each argument's values.
    #[serde(default)]
    pub constants: Vec<ConstantList>,
    #[serde(default)]
    pub constant_sets: Vec<ConstantSet>,
    #[serde(default)]
    pub families: Vec<(FamilyAsked, FamilyYield)>,
    #[serde(default)]
    pub headers: Vec<(HeadersAsked, Vec<HeaderProposal>)>,
    #[serde(default)]
    pub arg_values: Vec<ArgValues>,
    /// ATL-15: each argument of the constants list, whole.
    #[serde(default)]
    pub constant_arguments: Vec<atlas_api::ArgumentDetails>,
    /// ATL-2.7: the project as the launcher shows it, the stores it may be pointed at, and each
    /// function's pages.
    #[serde(default)]
    pub project: Option<atlas_api::Project>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull_requests: Option<Result<Vec<atlas_api::PullRequestReview>, Refusal>>,
    /// ATL-31: the project's progress, every library computed.
    #[serde(default)]
    pub progress: Option<atlas_api::ProjectProgress>,
    /// The functions with a note in every library (`Atlas::notes` of none): what the fake answers
    /// of a library too, those of it, and what a note or ready edit applied changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<Vec<atlas_api::FunctionNote>>,
    #[serde(default)]
    pub stores: Vec<atlas_api::Store>,
    /// ATL-59.26: each firmware dump read before it is added, by its directory.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dumps: Vec<atlas_api::DumpRead>,
    #[serde(default)]
    pub function_pages: Vec<atlas_api::FunctionPages>,
    /// The code view's answers (ATL-2.4).
    #[serde(default)]
    pub code_views: CodeViews,
    /// ATL-42: each image's structures and each one's field table.
    #[serde(default)]
    pub structures: structures::StructureViews,
    /// ATL-12: the answer to each job recorded, each started of the project as it was left by the
    /// jobs before it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub jobs: Vec<(atlas_api::Job, Result<JobRecord, Refusal>)>,
    /// ATL-17: each library's headers, each page of the site and each function's address in it.
    #[serde(default)]
    pub previews: Previews,
    /// ATL-51: the pull request under review, and each change of it opened: none until a review
    /// job recorded is finished.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<ReviewRecord>,
    /// ATL-55.4: each function's result, and the after-preview of each edit of a function's entry
    /// recorded: every step's proposal and every such command. A command applied leaves its
    /// function with the result its preview said.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub results: Vec<(FunctionId, Result<atlas_api::FunctionResult, Refusal>)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edit_previews: Vec<(Edit, Result<atlas_api::EditPreview, Refusal>)>,
    /// ATL-55.9: each edit trial recorded: every structure step's proposal, tried on its
    /// structure's definition.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edit_trials: Vec<(atlas_api::EditTrial, Result<atlas_api::Tried, Refusal>)>,
    /// ATL-55.11, board `Firmware`: each library compared with another firmware, and each
    /// function's C compared, as `(library or function, other firmware)`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub firmware_comparisons: Vec<(
        (String, String),
        Result<atlas_api::FirmwareComparison, Refusal>,
    )>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub code_comparisons: Vec<(
        (FunctionId, String),
        Result<atlas_api::CodeComparison, Refusal>,
    )>,
    /// ATL-55.11, board `Unnamed`: the NID each name asked hashes to.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nids: Vec<(String, String)>,
    /// ATL-85: the refusals of the rows of a set of one's own, by the rows asked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub value_rows: Vec<(atlas_api::RowsAsk, Result<atlas_api::RowsChecked, Refusal>)>,
    /// ATL-66.5: each function's side on the other platforms the project holds.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub other_sides: Vec<(FunctionId, Result<Vec<atlas_api::OtherSide>, Refusal>)>,
    /// ATL-66.8: each library compared with another platform the project holds, and each
    /// function's C compared, as `(library or function, other platform)`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub platform_comparisons: Vec<(
        (String, String),
        Result<atlas_api::PlatformComparison, Refusal>,
    )>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub platform_codes: Vec<(
        (FunctionId, String),
        Result<atlas_api::CodeComparison, Refusal>,
    )>,
    /// atl-107.73: each function's instructions beside another platform's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub code_pairs: Vec<((FunctionId, String), Result<atlas_api::CodePairs, Refusal>)>,
    /// ATL-66.5: the same project with its session on each other platform it holds, recorded
    /// after `select`: what the fake answers once that platform is selected.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub platforms: Vec<(String, Recording)>,
}

/// The directory the spike's recordings live in: `$ORBATLAS_SPIKE_DIR`, else
/// `~/.cache/orbatlas-spike`.
pub fn spike_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("ORBATLAS_SPIKE_DIR") {
        return PathBuf::from(dir);
    }
    let home = std::env::var_os("HOME").unwrap_or_default();
    Path::new(&home).join(".cache/orbatlas-spike")
}

/// The recording's file.
pub fn recording_path() -> PathBuf {
    spike_dir().join("recording.json")
}

/// How to make the recording, for every message that finds it missing.
pub const HOW_TO_RECORD: &str =
    "record it with `ORBATLAS_STORE=<the store> cargo xtask record-spike` (asks atlas-app over \
     ps4-abi's data at its pinned commit, in a scratch copy, and the store, read only)";

/// recordings/review.json, as committed (ATL-51): tiny's project as a git repository with pull
/// requests to review, and the reviews of them.
pub const REVIEW: &str = include_str!("../recordings/review.json");

/// recordings/tiny.json, as committed.
pub const TINY: &str = include_str!("../recordings/tiny.json");

/// recordings/stale.json, as committed (ATL-12): tiny's project with measured/ made with another
/// measuring digest and a library of the store not measured, and the jobs that set it right.
pub const STALE: &str = include_str!("../recordings/stale.json");

/// recordings/both.json, as committed (ATL-66.7): tiny's project measured on PS4 and PS5, names on
/// both, and the entries taken across.
pub const BOTH: &str = include_str!("../recordings/both.json");

struct KeptReviewDecision {
    pr: String,
    function: atlas_api::ReviewFunctionId,
    decision: atlas_api::ReviewMarkAt,
}

pub struct Fake {
    /// The saved baseline: what Discard goes back to.
    base: Recording,
    /// The in-memory copy the commands change.
    recording: Recording,
    revision: Revision,
    /// ATL-2.8: each edit since the last save, with the copy before it, the last last; and each
    /// edit undone, to be done again.
    done: Vec<(Recording, Edit, String)>,
    undone: Vec<(Edit, String)>,
    saved: bool,
    /// ATL-62: what the last save did, until the next change.
    last_save: Option<atlas_api::SaveReport>,
    jobs: jobs::Jobs,
    review_decisions: Vec<KeptReviewDecision>,
    closed_pulls: Vec<String>,
}

impl Fake {
    pub fn new(recording: Recording) -> Fake {
        let revision = recording.revision.unwrap_or(Revision(1));
        Fake {
            base: recording.clone(),
            recording,
            revision,
            done: Vec::new(),
            undone: Vec::new(),
            saved: false,
            last_save: None,
            jobs: jobs::Jobs::default(),
            review_decisions: Vec::new(),
            closed_pulls: Vec::new(),
        }
    }

    fn marked_functions(
        &self,
        pr: &str,
        mut functions: Vec<atlas_api::ReviewFunction>,
    ) -> Vec<atlas_api::ReviewFunction> {
        for function in &mut functions {
            let records: Vec<_> = self
                .review_decisions
                .iter()
                .filter(|r| r.pr == pr && r.function == function.id)
                .collect();
            if !records.is_empty() {
                function.mark = atlas_api::ReviewMark::Unread;
            }
            for record in records {
                function.history.push(record.decision.clone());
                if record.decision.head == function.head {
                    function.mark = record.decision.mark.clone();
                }
            }
        }
        functions
    }

    /// The recording at `path`, or why it cannot be read, with how to make it.
    pub fn load(path: &Path) -> Result<Fake, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("no recording at {}: {e}; {HOW_TO_RECORD}", path.display()))?;
        let recording: Recording = serde_json::from_str(&text).map_err(|e| {
            format!(
                "the recording at {} does not read as atlas-api's types: {e}; {HOW_TO_RECORD}",
                path.display()
            )
        })?;
        Ok(Fake::new(recording))
    }

    /// The recording of atlas-app over the synthetic project built from tiny.c (no code of Sony's),
    /// committed as recordings/tiny.json and made by `cargo xtask record` (ATL-5.10b).
    pub fn tiny() -> Fake {
        match serde_json::from_str::<Recording>(TINY) {
            Ok(r) => Fake::new(r),
            Err(e) => panic!("recordings/tiny.json does not read as atlas-api's types: {e}"),
        }
    }

    /// tiny's project with measured/ stale (ATL-12), committed as recordings/stale.json and made
    /// by `cargo xtask record`.
    pub fn stale() -> Fake {
        match serde_json::from_str::<Recording>(STALE) {
            Ok(r) => Fake::new(r),
            Err(e) => panic!("recordings/stale.json does not read as atlas-api's types: {e}"),
        }
    }

    /// tiny's project with pull requests (ATL-51), committed as recordings/review.json and made
    /// by `cargo xtask record`.
    pub fn review() -> Fake {
        match serde_json::from_str::<Recording>(REVIEW) {
            Ok(r) => Fake::new(r),
            Err(e) => panic!("recordings/review.json does not read as atlas-api's types: {e}"),
        }
    }

    /// tiny's project measured on PS4 and PS5 with names on both (ATL-66.7), committed as
    /// recordings/both.json and made by `cargo xtask record`.
    pub fn both() -> Fake {
        match serde_json::from_str::<Recording>(BOTH) {
            Ok(r) => Fake::new(r),
            Err(e) => panic!("recordings/both.json does not read as atlas-api's types: {e}"),
        }
    }

    /// The spike's recording, from [`recording_path`].
    pub fn load_spike() -> Result<Fake, String> {
        Fake::load(&recording_path())
    }

    pub fn recording(&self) -> &Recording {
        &self.recording
    }

    /// ATL-84: `c` planted as the C of its function an earlier run kept, `current` or not.
    pub fn with_kept(mut self, c: FunctionC, current: bool) -> Fake {
        self.recording
            .code_views
            .kept
            .push((c.function.clone(), (c, current)));
        self
    }

    fn kept(&self, f: &FunctionId) -> Result<(FunctionC, bool), Refusal> {
        self.recording
            .code_views
            .kept
            .iter()
            .find(|(g, _)| g == f)
            .map(|(_, k)| k.clone())
            .ok_or_else(|| Refusal::NotFound {
                why: format!("no C of {} is kept", f.function),
            })
    }

    /// Every query the front end can make of the recorded functions that has no recorded answer:
    /// each token without a menu, each call without a card, each local without a form.
    pub fn gaps(&self) -> Vec<String> {
        let r = &self.recording;
        let mut gaps = Vec::new();
        for c in &r.c {
            for (i, line) in c.lines.iter().enumerate() {
                for (k, _) in line.calls.iter().enumerate() {
                    let at = CallAt {
                        function: c.function.clone(),
                        line: i,
                        call: k,
                    };
                    if !r.cards.iter().any(|(a, _)| *a == at) {
                        gaps.push(format!("no card for call {k} of line {i}"));
                    }
                }
                for (j, t) in line.tokens.iter().enumerate() {
                    if t.text.trim().is_empty() {
                        continue;
                    }
                    let at = TokenAt {
                        function: c.function.clone(),
                        line: i,
                        token: j,
                    };
                    if !r.menus.iter().any(|(a, _)| *a == at) {
                        gaps.push(format!("no menu for token {j} of line {i} ({:?})", t.text));
                    }
                    if let Some(Subject::Local { storage }) = &t.subject {
                        let local = LocalId {
                            function: c.function.clone(),
                            storage: storage.clone(),
                        };
                        // Read-only code has no form, and its menu says so: refused, the person
                        // is shown an error instead (atl-107.61).
                        if c.banner.is_some() {
                            if r.menus.iter().any(|(a, m)| *a == at && m.is_err()) {
                                gaps.push(format!("no menu of the local {}", storage.words()));
                            }
                        } else if !r.forms.iter().any(|f| f.local == local) {
                            gaps.push(format!("no form for the local {}", storage.words()));
                        }
                    }
                }
            }
            if c.banner.is_none() && !r.readings.iter().any(|r| r.function == c.function) {
                gaps.push(format!("no reading of {}", c.name));
            }
            // A library nothing measures has no steps and no versions: its code alone; nor has
            // an unexported start, which no names entry is of.
            let measured = c.banner.is_none() && !c.function.function.starts_with("fn_");
            if measured && !r.steps.iter().any(|s| s.function == c.function) {
                gaps.push(format!("no steps for {}", c.name));
            }
            if measured && !r.versions.iter().any(|v| v.library == c.function.library) {
                gaps.push(format!("no versions of {}", c.function.library));
            }
        }
        gaps.extend(self.shape_gaps());
        r.function_views.gaps(r, &mut gaps);
        gaps.extend(self.constant_gaps());
        r.code_views.gaps(r, &mut gaps);
        r.code_views.link_gaps(&mut gaps);
        r.structures.gaps(&mut gaps);
        Previews::gaps(r, &mut gaps);
        // ATL-55.4: each function with steps has its result, and each step's proposal its
        // after-preview (what a step card shows before it is accepted).
        for s in &r.steps {
            if !r.results.iter().any(|(f, _)| *f == s.function) {
                gaps.push(format!("no result of {}", s.name));
            }
            for t in s.steps.iter().filter_map(|x| x.take.as_ref()) {
                if !r.edit_previews.iter().any(|(e, _)| *e == t.edit) {
                    gaps.push(format!(
                        "no after-preview of {}'s {}",
                        s.name,
                        t.edit.family()
                    ));
                }
            }
        }
        // ATL-55.9: each structure step's proposal has its trial on the structure's definition.
        for (key, list) in &r.layout_steps {
            for p in list.steps.iter().filter_map(|x| x.proposal.as_ref()) {
                let trial = atlas_api::EditTrial {
                    of: atlas_api::TrialOf::Layout { key: key.clone() },
                    edits: p.edits.clone(),
                };
                if !r.edit_trials.iter().any(|(t, _)| *t == trial) {
                    gaps.push(format!("no trial of {key}'s proposal {}", p.value));
                }
            }
        }
        // ATL-55.11: each library with versions compared with another firmware (board
        // `Firmware`), and the C of one of its functions.
        for v in &r.versions {
            if !r
                .firmware_comparisons
                .iter()
                .any(|((l, _), _)| *l == v.library)
            {
                gaps.push(format!("no firmware comparison of {}", v.library));
            }
            if !r
                .code_comparisons
                .iter()
                .any(|((f, _), _)| f.library == v.library)
            {
                gaps.push(format!("no code comparison in {}", v.library));
            }
        }
        // Undo and Redo are the fake's own, over its history: serve has none to record. ATL-66.7:
        // a take is a command of a project holding two platforms alone, and each entry offered
        // to take has its own answer.
        let platforms = r.project.as_ref().map_or(0, |p| p.platforms.len());
        for (function, sides) in &r.other_sides {
            for s in sides.iter().flatten() {
                let offered = s
                    .entry
                    .as_ref()
                    .is_some_and(|e| e.here != atlas_api::HereHolds::Taken);
                let take = Edit::Take {
                    function: function.clone(),
                    from: s.platform.clone(),
                };
                if offered && !r.commands.iter().any(|(e, _)| *e == take) {
                    gaps.push(format!(
                        "no answer to the take of {} from {}",
                        function.function, s.platform
                    ));
                }
                // ATL-73: and each entry offered to take there.
                let there = Edit::TakeThere {
                    function: function.clone(),
                    to: s.platform.clone(),
                };
                if s.send.is_some() && !r.commands.iter().any(|(e, _)| *e == there) {
                    gaps.push(format!(
                        "no answer to the take of {} to {}",
                        function.function, s.platform
                    ));
                }
            }
        }
        // ATL-66.8: a project holding two platforms has each library with versions compared with
        // the other platform, and the C of one of its functions.
        if platforms > 1 {
            for v in &r.versions {
                if !r
                    .platform_comparisons
                    .iter()
                    .any(|((l, _), _)| *l == v.library)
                {
                    gaps.push(format!("no platform comparison of {}", v.library));
                }
                if !r
                    .platform_codes
                    .iter()
                    .any(|((f, _), _)| f.library == v.library)
                {
                    gaps.push(format!("no platform code comparison in {}", v.library));
                }
                if !r
                    .code_pairs
                    .iter()
                    .any(|((f, _), a)| f.library == v.library && a.is_ok())
                {
                    gaps.push(format!("no code in pairs in {}", v.library));
                }
            }
        }
        for family in Edit::FAMILIES.iter().filter(|f| {
            !["undo", "redo"].contains(f) && (platforms > 1 || !["take", "take_there"].contains(f))
        }) {
            if !r.commands.iter().any(|(e, _)| e.family() == *family) {
                gaps.push(format!("no answer to a {family} command"));
            }
        }
        for (edit, _) in &r.setups {
            if !r
                .setup_refusals
                .iter()
                .any(|(e, a)| e == edit && a.is_err())
            {
                gaps.push(format!(
                    "no refusal without setup for a {} command",
                    edit.family()
                ));
            }
        }
        // ATL-20: each applied edit, including a setup sequence, needs its unsaved answer.
        for (e, answer) in &r.commands {
            let kept = !matches!(e, Edit::Save { .. } | Edit::Discard);
            if kept && answer.is_ok() && !r.unsaved.iter().any(|(u, _)| u == e) {
                gaps.push(format!("no unsaved answer to a {} command", e.family()));
            }
        }
        gaps.sort();
        gaps.dedup();
        gaps
    }

    fn unsaved_edit(&self, edit: &Edit, out: &mut atlas_api::Unsaved) -> Result<(), Refusal> {
        if let Edit::Batch { edits } = edit {
            for edit in edits {
                self.unsaved_edit(edit, out)?;
            }
            return Ok(());
        }
        let mut left = self
            .recording
            .unsaved
            .iter()
            .find(|(e, _)| e == edit)
            .map(|(_, u)| u.clone())
            .ok_or_else(|| not_recorded(format!("what a {} edit leaves unsaved", edit.family())))?;
        // Sequence answers are relative to the original recording. A prerequisite already on
        // disk contributes in reverse: removing its page changes the saved names, while keeping
        // its structure leaves those recorded structure parts unchanged.
        if let Some((_, setup)) = self.recording.setups.iter().find(|(e, _)| e == edit) {
            for first in setup
                .iter()
                .filter(|first| Self::setup_applied(&self.base, first))
            {
                let before = self
                    .recording
                    .unsaved
                    .iter()
                    .find(|(e, _)| e == first)
                    .map(|(_, u)| u)
                    .ok_or_else(|| not_recorded("what the saved prerequisite changed".into()))?;
                for file in &before.files {
                    if let Some(current) = left.files.iter_mut().find(|f| {
                        f.library == file.library
                            && f.file == file.file
                            && f.platform == file.platform
                    }) {
                        for part in &file.parts {
                            if current.parts.contains(part) {
                                current.parts.retain(|p| p != part);
                            } else {
                                current.parts.push(part.clone());
                            }
                        }
                    } else {
                        left.files.push(file.clone());
                    }
                }
                left.files.retain(|f| !f.parts.is_empty());
            }
        }
        out.merge(&left);
        Ok(())
    }

    /// serve's recorded answer to `edit`, or its recorded refusal where a prerequisite is absent.
    pub fn answer(&self, edit: &Edit) -> Option<&Result<String, Refusal>> {
        if self.recording.setups.iter().any(|(e, setup)| {
            e == edit
                && !setup
                    .iter()
                    .all(|first| Self::setup_applied(&self.recording, first))
        }) {
            return self
                .recording
                .setup_refusals
                .iter()
                .find(|(e, _)| e == edit)
                .map(|(_, a)| a);
        }
        self.recording
            .commands
            .iter()
            .find(|(e, _)| e == edit)
            .map(|(_, a)| a)
    }

    /// Read the prerequisite's effect from this fake's current copy, so Undo, Discard and Save
    /// have the same effect on availability as on the views they restore or retain.
    fn setup_applied(recording: &Recording, edit: &Edit) -> bool {
        match edit {
            Edit::SeeAlso {
                function,
                page,
                listed,
            } => recording.function_views.fill_ins.iter().any(|(at, fill)| {
                at.function == *function
                    && fill
                        .as_ref()
                        .ok()
                        .and_then(|f| f.see_also.as_ref())
                        .is_some_and(|s| s.listed.contains(page) == *listed)
            }),
            Edit::ImageStructure { function, name, .. } => recording.forms.iter().any(|f| {
                f.local.function == *function && f.types.contains(&format!("struct {name}"))
            }),
            _ => false,
        }
    }

    /// An applied edit's effect on the in-memory copy. The C is changed as far as a name and a
    /// declared type go; it is not decompiled again, which atlas-app does.
    fn apply(&mut self, edit: &Edit) {
        // Queue snapshots belong to the recorded choices. No second scheduler lives in the fake.
        self.recording.next_functions.clear();
        self.recording.next_function_runs.clear();
        self.recording.selected_function_runs.clear();
        // Function display names can change. No post-edit data-xref snapshot was recorded.
        self.recording.code_views.data_xrefs.clear();
        // Range quotations include current names. An edit has no recorded reformatting.
        self.recording.code_views.assembly_ranges.clear();
        self.recording.code_pairs.clear();
        // A reason changes no choices. Applying its independently recorded snapshot here
        // would undo choices made by earlier commands.
        if !matches!(edit, Edit::ReadingOpen { .. } | Edit::Batch { .. }) {
            if let Some(affected) = replay::reading_targets(edit, &self.recording.readings) {
                let before = self
                    .recording
                    .readings_before
                    .iter()
                    .find(|(e, _)| e == edit);
                let after = self
                    .recording
                    .readings_after
                    .iter()
                    .find(|(e, _)| e == edit);
                self.recording.readings.retain_mut(|current| {
                    if !affected.contains(&current.function) {
                        return true;
                    }
                    let of_current = |r: &&atlas_api::Reading| r.function == current.function;
                    let before = before.and_then(|(_, rs)| rs.iter().find(of_current));
                    let after = after.and_then(|(_, rs)| rs.iter().find(of_current));
                    let (Some(before), Some(after)) = (before, after) else {
                        return false;
                    };
                    // Only reasons compose freely. If preceding choices differ from this
                    // transition's precondition, its answer is unavailable rather than stale.
                    let mut choices = current.clone();
                    for item in &mut choices.items {
                        item.left_open = before
                            .items
                            .iter()
                            .find(|i| i.key == item.key)
                            .and_then(|i| i.left_open.clone());
                    }
                    if choices != *before {
                        return false;
                    }
                    let mut next = after.clone();
                    for item in &mut next.items {
                        item.left_open = current
                            .items
                            .iter()
                            .find(|i| i.key == item.key)
                            .and_then(|i| i.left_open.clone());
                    }
                    *current = next;
                    true
                });
            }
        }
        match edit {
            Edit::ReadingOpen {
                function,
                item,
                reason,
                ..
            } => {
                if let Some(r) = self
                    .recording
                    .readings
                    .iter_mut()
                    .find(|r| r.function == *function)
                {
                    if let Some(i) = r.items.iter_mut().find(|i| i.key == *item) {
                        i.left_open = reason.clone();
                        // Removed or given again: the reason from before is gone either way.
                        i.stale = None;
                    }
                }
            }
            Edit::Batch { edits } => {
                for edit in edits {
                    self.apply(edit);
                }
                self.result_after(edit);
                return;
            }
            Edit::Label {
                function,
                address,
                name,
                description: Some(_),
                ..
            } => {
                let target = FunctionId::base(function.library.clone(), format!("fn_{address:x}"));
                if let Some((_, description)) = self
                    .recording
                    .code_views
                    .descriptions
                    .iter()
                    .find(|(e, _)| e == edit)
                {
                    let description = description.clone();
                    for (f, i) in &mut self.recording.code_views.internals {
                        if *f == target {
                            if let Ok(i) = i {
                                i.name = Some(name.clone()).filter(|n| !n.is_empty());
                                i.description = description.clone();
                            }
                        }
                    }
                    for (_, list) in &mut self.recording.function_views.lists {
                        if let Ok(list) = list {
                            for row in list.groups.iter_mut().flat_map(|g| &mut g.rows) {
                                if row.function == target {
                                    row.description = description.as_ref().map(|d| d.text.clone());
                                }
                            }
                        }
                    }
                    for (_, card) in self
                        .recording
                        .cards
                        .iter_mut()
                        .chain(&mut self.recording.code_views.listing_cards)
                    {
                        if let Ok(card) = card {
                            if card.callee.as_ref() == Some(&target) {
                                card.doc = description.as_ref().map(|d| d.text.clone());
                                if let Some(d) = &description {
                                    card.from = d
                                        .sources
                                        .iter()
                                        .map(|s| s.text.as_str())
                                        .collect::<Vec<_>>()
                                        .join(" · ");
                                }
                            }
                        }
                    }
                }
            }
            Edit::Local(c) => self.customize(c),
            Edit::FunctionName { function, name } => {
                for (f, n) in &mut self.recording.functions {
                    if f == function {
                        n.clone_from(name);
                    }
                }
                // The C prints the function by its name, its declaration's and every call's, as
                // atlas-app's decompiled again does.
                let was = self
                    .recording
                    .c
                    .iter()
                    .find(|c| c.function == *function)
                    .map(|c| c.name.clone());
                for c in &mut self.recording.c {
                    if c.function == *function {
                        c.name.clone_from(name);
                    }
                    let Some(was) = was.as_deref().filter(|w| *w != name) else {
                        continue;
                    };
                    for l in &mut c.lines {
                        for t in &mut l.tokens {
                            if t.kind == atlas_api::TokenKind::Function && t.text == was {
                                t.text.clone_from(name);
                            }
                        }
                        for call in &mut l.calls {
                            if call.name == was {
                                call.name.clone_from(name);
                            }
                        }
                    }
                }
            }
            Edit::Discard => self.recording = self.base.clone(),
            // ATL-66.7: taken, the other side's entry is what this platform's holds.
            Edit::Take { function, from } => {
                for (f, sides) in &mut self.recording.other_sides {
                    if f != function {
                        continue;
                    }
                    for s in sides.iter_mut().flatten().filter(|s| s.platform == *from) {
                        if let Some(e) = s.entry.as_mut() {
                            e.here = atlas_api::HereHolds::Taken;
                        }
                    }
                }
            }
            // ATL-73: taken there, this entry is offered there no more.
            Edit::TakeThere { function, to } => {
                for (f, sides) in &mut self.recording.other_sides {
                    if f != function {
                        continue;
                    }
                    for s in sides.iter_mut().flatten().filter(|s| s.platform == *to) {
                        s.send = None;
                    }
                }
            }
            Edit::Value {
                function,
                storage,
                name,
                ..
            } => self.name_value(function, storage, name),
            // ATL-45: the tokens a split names show the name; the C is not decompiled again.
            Edit::SplitLocal { .. } => {
                for (function, tokens, name) in self.recording.code_views.split(edit) {
                    for c in &mut self.recording.c {
                        if c.function != function {
                            continue;
                        }
                        for (i, j) in &tokens {
                            if let Some(t) = c.lines.get_mut(*i).and_then(|l| l.tokens.get_mut(*j))
                            {
                                t.text.clone_from(&name);
                            }
                        }
                    }
                }
            }
            Edit::ImageStructure { function, name, .. } => {
                for f in &mut self.recording.forms {
                    let ty = format!("struct {name}");
                    if f.local.function == *function && !f.types.contains(&ty) {
                        f.types.push(ty);
                    }
                }
            }
            e => {
                self.apply_shape(e);
                if let Edit::ConstantOwn {
                    set,
                    of: Some(atlas_api::OwnFor::Field { layout, index, .. }),
                    source: Some(source),
                    ..
                } = e
                {
                    self.apply_shape(&Edit::Field {
                        layout: layout.clone(),
                        index: *index,
                        part: atlas_api::Part::Type,
                        text: set.clone(),
                        source: source.clone(),
                    });
                }
                self.apply_constant(e);
            }
        }
        self.recording.function_views.apply(edit);
        self.recording
            .structures
            .apply(edit, &self.recording.code_views);
        self.apply_note(edit);
        // ATL-55.5: a function judged ready is in the ready group of its steps' head, as the
        // queue reads it; judged ready no longer, it is back among those in progress.
        if let Edit::Ready { function, ready } = edit {
            for s in self
                .recording
                .steps
                .iter_mut()
                .filter(|s| s.function == *function)
            {
                if *ready {
                    s.group = "ready".into();
                } else if s.group == "ready" {
                    s.group = "in_progress".into();
                }
            }
        }
        // ATL-76: declared (void), the header writes all the entry says: ready is refused for it
        // no longer.
        if let Edit::NoArguments { function } = edit {
            for s in self
                .recording
                .steps
                .iter_mut()
                .filter(|s| s.function == *function)
            {
                for step in &mut s.steps {
                    if let atlas_api::Reason::NotReady { writes_less, .. } = &mut step.reason {
                        *writes_less = None;
                    }
                }
            }
        }
        self.took(edit);
        self.result_after(edit);
    }

    /// A note written or taken away (`Edit::Note`), and a function judged ready or no longer, in
    /// the functions with a note, as atlas-app reads them from names/: a new note last, named as
    /// the recording names its function, ready as its steps' head is.
    fn apply_note(&mut self, edit: &Edit) {
        let Some(notes) = self.recording.notes.as_mut() else {
            return;
        };
        match edit {
            Edit::Note { function, text } => {
                let note = text.trim_end().trim_start_matches(['\n', '\r']);
                if note.trim().is_empty() {
                    notes.retain(|n| n.function != *function);
                } else if let Some(n) = notes.iter_mut().find(|n| n.function == *function) {
                    n.note = note.to_string();
                } else {
                    let name = self
                        .recording
                        .functions
                        .iter()
                        .find(|(f, _)| f == function)
                        .map_or_else(|| function.function.clone(), |(_, n)| n.clone());
                    let ready = self
                        .recording
                        .steps
                        .iter()
                        .any(|s| s.function == *function && s.group == "ready");
                    let platform = self
                        .recording
                        .project
                        .as_ref()
                        .map(|p| p.platform.clone())
                        .unwrap_or_default();
                    notes.push(atlas_api::FunctionNote {
                        platform,
                        function: function.clone(),
                        name,
                        ready,
                        note: note.to_string(),
                    });
                }
            }
            Edit::Ready { function, ready } => {
                for n in notes.iter_mut().filter(|n| n.function == *function) {
                    n.ready = *ready;
                }
            }
            _ => {}
        }
    }

    /// A save applied (ATL-62): what is written is not undone. Where the recording says files were
    /// refused, the edits that changed one (by what each leaves unsaved) stay in their order and
    /// the rest are written; the report says each edit's outcome, and each file refused with the
    /// edit that last changed it, by its place in Undo's list after the save. A file refused for a
    /// change on disk that `confirmed` names is written over, as atlas-app's save does.
    fn saved(&mut self, confirmed: &[String]) {
        self.undone.clear();
        self.saved = true;
        let refused: Vec<atlas_api::FileRefused> = self
            .recording
            .save_refused
            .iter()
            .filter(|r| !(r.changed_on_disk && confirmed.contains(&r.path)))
            .cloned()
            .collect();
        if refused.is_empty() {
            self.base = self.recording.clone();
            self.done.clear();
            self.last_save = None;
            return;
        }
        let files = |edit: &Edit| -> Vec<(String, String)> {
            let mut left = atlas_api::Unsaved::default();
            let _ = self.unsaved_edit(edit, &mut left);
            left.files
                .into_iter()
                .filter(|f| !f.parts.is_empty())
                .map(|f| (f.library, f.file))
                .collect()
        };
        let touches = |edit: &Edit, r: &atlas_api::FileRefused| {
            files(edit)
                .iter()
                .any(|(l, f)| *l == r.library && *f == r.file)
        };
        let kept = |edit: &Edit| refused.iter().any(|r| touches(edit, r));
        let edits = self
            .done
            .iter()
            .rev()
            .map(|(_, e, m)| atlas_api::SavedEdit {
                said: m.clone(),
                library: files(e).first().map(|(l, _)| l.clone()).unwrap_or_default(),
                saved: !kept(e),
            })
            .collect();
        let after: Vec<Edit> = self
            .done
            .iter()
            .rev()
            .filter(|(_, e, _)| kept(e))
            .map(|(_, e, _)| e.clone())
            .collect();
        let refused: Vec<atlas_api::FileRefused> = refused
            .iter()
            .map(|r| atlas_api::FileRefused {
                edit: r.edit.or_else(|| after.iter().position(|e| touches(e, r))),
                ..r.clone()
            })
            .collect();
        let keep: Vec<bool> = self.done.iter().map(|(_, e, _)| kept(e)).collect();
        let written: Vec<Edit> = self
            .done
            .iter()
            .zip(&keep)
            .filter(|(_, keep)| !**keep)
            .map(|((_, edit, _), _)| edit.clone())
            .collect();
        let mut at = keep.iter();
        self.done.retain(|_| *at.next().unwrap_or(&false));
        // Files written by a partial save are the baseline for Discard and for every retained
        // Undo snapshot, including snapshots from before those files were edited.
        let rebase = |recording: &mut Recording| {
            let mut saved = Fake::new(recording.clone());
            for edit in &written {
                saved.apply(edit);
            }
            *recording = saved.recording;
        };
        rebase(&mut self.base);
        for (before, _, _) in &mut self.done {
            rebase(before);
        }
        self.last_save = Some(atlas_api::SaveReport { edits, refused });
    }

    /// ATL-55.4: an edit applied leaves its function with the result its after-preview recorded.
    fn result_after(&mut self, edit: &Edit) {
        let after = self
            .recording
            .edit_previews
            .iter()
            .find(|(e, _)| e == edit)
            .and_then(|(_, p)| p.as_ref().ok())
            .map(|p| p.after.clone());
        if let Some(after) = after {
            for (f, r) in &mut self.recording.results {
                if *f == after.function {
                    *r = Ok(after.clone());
                }
            }
        }
    }

    /// ATL-22: a step's best proposal taken is gone from its row and its Fill in; a function
    /// named has its name step done.
    fn took(&mut self, edit: &Edit) {
        let function = match edit {
            Edit::FunctionName { function, .. } | Edit::TakeSuggestion { function, .. } => function,
            _ => return,
        };
        for steps in self
            .recording
            .steps
            .iter_mut()
            .filter(|s| s.function == *function)
        {
            for step in &mut steps.steps {
                if step.take.as_ref().is_some_and(|t| t.edit == *edit) {
                    step.take = None;
                }
                if let (Edit::FunctionName { name, .. }, "name") = (edit, step.kind.as_str()) {
                    step.take = None;
                    step.state = atlas_api::StepState::Done;
                    step.text = format!("{name} — hashes to {}", function.function);
                }
            }
            if let Edit::FunctionName { name, .. } = edit {
                steps.name.clone_from(name);
            }
            steps.done = steps
                .steps
                .iter()
                .filter(|s| s.state == atlas_api::StepState::Done)
                .count();
        }
        for (at, fill) in &mut self.recording.function_views.fill_ins {
            let Ok(fill) = fill else { continue };
            let named = matches!(edit, Edit::FunctionName { .. });
            if at.function == *function
                && (named || fill.take.as_ref().is_some_and(|t| t.edit == *edit))
            {
                fill.take = None;
            }
        }
    }

    /// The tokens printing one value of a merged variable renamed: that value alone.
    fn name_value(&mut self, function: &FunctionId, storage: &atlas_api::Storage, name: &str) {
        for c in &mut self.recording.c {
            if c.function != *function {
                continue;
            }
            let Some(k) = c
                .values
                .iter()
                .position(|v| v.storage.as_ref() == Some(storage))
            else {
                continue;
            };
            for t in c.lines.iter_mut().flat_map(|l| l.tokens.iter_mut()) {
                if t.value == Some(k) {
                    t.text = name.to_string();
                }
            }
        }
    }

    fn customize(&mut self, e: &CustomizeLocal) {
        let storage = &e.local.storage;
        for c in &mut self.recording.c {
            if c.function != e.local.function {
                continue;
            }
            let mut declared = false;
            for line in &mut c.lines {
                let at: Vec<usize> = line
                    .tokens
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| {
                        matches!(&t.subject, Some(Subject::Local { storage: s }) if s == storage)
                    })
                    .map(|(j, _)| j)
                    .collect();
                for &j in &at {
                    line.tokens[j].text.clone_from(&e.name);
                }
                if !declared && at.len() == 1 && declaration(&line.tokens, at[0]) {
                    redeclare(&mut line.tokens, at[0], e);
                    declared = true;
                }
            }
        }
        for f in &mut self.recording.forms {
            if f.local == e.local {
                f.name.clone_from(&e.name);
                f.ty.clone_from(&e.ty);
                f.array = e.array;
            }
        }
    }

    fn at(&self, at: Revision) -> Result<(), Refusal> {
        if at == self.revision {
            Ok(())
        } else {
            Err(Refusal::Stale { now: self.revision })
        }
    }
}

/// `  <type> [*]<local> [\[n\]];`: the line declares the local at `j`.
fn declaration(tokens: &[Token], j: usize) -> bool {
    let first = tokens.iter().position(|t| !t.text.trim().is_empty());
    let last = tokens.iter().rposition(|t| !t.text.trim().is_empty());
    matches!((first, last), (Some(f), Some(l))
        if f < j && tokens[f].kind == TokenKind::Type && tokens[l].text == ";"
            && tokens[f + 1..j].iter().all(|t| t.kind != TokenKind::Variable))
}

fn plain(text: &str, kind: TokenKind) -> Token {
    Token {
        text: text.into(),
        kind,
        said: None,
        subject: None,
        value: None,
    }
}

/// The declaration of the local at `j` given `e`'s type and array count.
fn redeclare(tokens: &mut Vec<Token>, j: usize, e: &CustomizeLocal) {
    let first = tokens
        .iter()
        .position(|t| !t.text.trim().is_empty())
        .unwrap_or(0);
    let end = tokens.len() - 1;
    let mut after = vec![tokens[j].clone()];
    if let Some(n) = e.array {
        after.push(plain(" ", TokenKind::Syntax));
        after.push(plain("[", TokenKind::Syntax));
        after.push(plain(&n.to_string(), TokenKind::Constant));
        after.push(plain("]", TokenKind::Syntax));
    }
    after.push(tokens[end].clone());
    let mut before = vec![plain(e.ty.trim(), TokenKind::Type)];
    if !e.ty.trim_end().ends_with('*') {
        before.push(plain(" ", TokenKind::Syntax));
    }
    tokens.truncate(first);
    tokens.extend(before);
    tokens.extend(after);
}

/// A recorded answer, or that it was not recorded.
fn found<T: Clone>(answer: Option<&T>, what: impl FnOnce() -> String) -> Result<T, Refusal> {
    answer.cloned().ok_or_else(|| not_recorded(what()))
}

fn not_recorded(what: String) -> Refusal {
    Refusal::NotFound {
        why: format!("{what} was not recorded"),
    }
}

impl Atlas for Fake {
    fn revision(&self) -> Revision {
        self.revision
    }

    fn functions(&self) -> Vec<(FunctionId, String)> {
        self.recording.functions.clone()
    }

    fn function_c(&self, at: Revision, function: &FunctionId) -> Result<FunctionC, Refusal> {
        self.at(at)?;
        function.require_base_image()?;
        self.recording
            .c
            .iter()
            .find(|c| c.function == *function)
            .cloned()
            .ok_or_else(|| not_recorded(format!("the C of {}", function.function)))
    }

    fn call_card(&self, at: Revision, call: &CallAt) -> Result<CallCard, Refusal> {
        self.at(at)?;
        call.function.require_base_image()?;
        self.recording
            .cards
            .iter()
            .find(|(a, _)| a == call)
            .map(|(_, c)| c.clone())
            .unwrap_or_else(|| {
                Err(not_recorded(format!(
                    "the card of line {} call {}",
                    call.line, call.call
                )))
            })
    }

    fn token_menu(&self, at: Revision, token: &TokenAt) -> Result<TokenMenu, Refusal> {
        self.at(at)?;
        token.function.require_base_image()?;
        self.recording
            .menus
            .iter()
            .find(|(a, _)| a == token)
            .map(|(_, m)| m.clone())
            .unwrap_or_else(|| {
                Err(not_recorded(format!(
                    "the menu of line {} token {}",
                    token.line, token.token
                )))
            })
    }

    fn customize_form(&self, at: Revision, local: &LocalId) -> Result<CustomizeForm, Refusal> {
        self.at(at)?;
        local.function.require_base_image()?;
        self.recording
            .forms
            .iter()
            .find(|f| f.local == *local)
            .cloned()
            .ok_or_else(|| not_recorded(format!("the form of {}", local.storage.words())))
    }

    fn next_function(
        &self,
        at: Revision,
        libraries: &[String],
    ) -> Result<atlas_api::NextFunction, Refusal> {
        self.at(at)?;
        let mut scope = libraries.to_vec();
        scope.sort();
        scope.dedup();
        self.recording
            .next_functions
            .iter()
            .find(|(q, _)| q == &scope)
            .map(|(_, a)| a.clone())
            .unwrap_or_else(|| Err(not_recorded("next_function".into())))
    }

    fn next_function_after(
        &self,
        at: Revision,
        libraries: &[String],
        attempted: &[atlas_api::ReviewFunctionId],
    ) -> Result<atlas_api::NextFunction, Refusal> {
        self.at(at)?;
        if attempted.is_empty() {
            return self.next_function(at, libraries);
        }
        let mut scope = libraries.to_vec();
        scope.sort();
        scope.dedup();
        let mut attempted = attempted.to_vec();
        attempted.sort();
        attempted.dedup();
        self.recording
            .next_function_runs
            .iter()
            .find(|(q, _)| q == &(scope.clone(), attempted.clone()))
            .map(|(_, a)| a.clone())
            .unwrap_or_else(|| Err(not_recorded("next_function_after".into())))
    }

    fn next_function_selected(
        &self,
        at: Revision,
        selection: &atlas_api::NextFunctionSelection,
        attempted: &[atlas_api::ReviewFunctionId],
    ) -> Result<atlas_api::NextFunction, Refusal> {
        self.at(at)?;
        if let atlas_api::NextFunctionSelection::Libraries(libraries) = selection {
            return self.next_function_after(at, libraries, attempted);
        }
        let mut attempted = attempted.to_vec();
        attempted.sort();
        attempted.dedup();
        self.recording
            .selected_function_runs
            .iter()
            .find(|(q, _)| q == &(selection.clone(), attempted.clone()))
            .map(|(_, answer)| answer.clone())
            .unwrap_or_else(|| Err(not_recorded("next_function_selected".into())))
    }

    fn reading(&self, at: Revision, function: &FunctionId) -> Result<atlas_api::Reading, Refusal> {
        self.at(at)?;
        function.require_base_image()?;
        self.recording
            .readings
            .iter()
            .find(|r| r.function == *function)
            .cloned()
            .ok_or_else(|| not_recorded(format!("the reading of {}", function.function)))
    }

    fn steps(&self, at: Revision, function: &FunctionId) -> Result<Steps, Refusal> {
        self.at(at)?;
        function.require_base_image()?;
        self.recording
            .steps
            .iter()
            .find(|s| s.function == *function)
            .cloned()
            .ok_or_else(|| not_recorded(format!("the steps of {}", function.function)))
    }

    fn manual(&self, at: Revision, page: &PageId) -> Result<ManualPage, Refusal> {
        self.at(at)?;
        self.recording
            .pages
            .iter()
            .find(|p| p.page == *page)
            .cloned()
            .ok_or_else(|| not_recorded(format!("{}({})", page.name, page.section)))
    }

    fn versions(&self, at: Revision, library: &str) -> Result<Versions, Refusal> {
        self.at(at)?;
        self.recording
            .versions
            .iter()
            .find(|v| v.library == library)
            .cloned()
            .ok_or_else(|| not_recorded(format!("the versions of {library}")))
    }

    fn layouts(&self, at: Revision, library: &str) -> Result<Layouts, Refusal> {
        self.at(at)?;
        found(
            self.recording.layouts.iter().find(|l| l.library == library),
            || format!("the layouts of {library}"),
        )
    }

    fn layout(&self, at: Revision, key: &str) -> Result<Layout, Refusal> {
        self.at(at)?;
        found(self.recording.layout.iter().find(|l| l.key == key), || {
            format!("the layout {key}")
        })
    }

    fn layout_steps(&self, at: Revision, key: &str) -> Result<StepList, Refusal> {
        self.at(at)?;
        found(
            self.recording
                .layout_steps
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, s)| s),
            || format!("the steps of {key}"),
        )
    }

    fn layout_proposals(
        &self,
        at: Revision,
        key: &str,
        field: Option<usize>,
    ) -> Result<Proposals, Refusal> {
        self.at(at)?;
        found(
            self.recording
                .proposals
                .iter()
                .find(|((k, f), _)| k == key && *f == field)
                .map(|(_, p)| p),
            || format!("the proposals for {key} {field:?}"),
        )
    }

    fn module_state(&self, at: Revision, library: &str) -> Result<Vec<Range>, Refusal> {
        self.at(at)?;
        found(
            self.recording
                .module_state
                .iter()
                .find(|(l, _)| l == library)
                .map(|(_, r)| r),
            || format!("the module state of {library}"),
        )
    }

    fn range_steps(
        &self,
        at: Revision,
        library: &str,
        start: u64,
        end: u64,
    ) -> Result<StepList, Refusal> {
        self.at(at)?;
        found(
            self.recording
                .range_steps
                .iter()
                .find(|((l, s, e), _)| l == library && *s == start && *e == end)
                .map(|(_, s)| s),
            || format!("the steps of {start:#x}..{end:#x}"),
        )
    }

    fn range_detail(
        &self,
        at: Revision,
        library: &str,
        start: u64,
        end: u64,
    ) -> Result<atlas_api::RangeDetail, Refusal> {
        self.at(at)?;
        found(
            self.recording
                .range_details
                .iter()
                .find(|((l, s, e), _)| l == library && *s == start && *e == end)
                .map(|(_, d)| d),
            || format!("the range {start:#x}..{end:#x}"),
        )
    }

    fn function_list(&self, at: Revision, query: &ListQuery) -> Result<FunctionList, Refusal> {
        self.at(at)?;
        self.recording.function_views.list(query)
    }

    fn declaration(&self, at: Revision, function: &FunctionId) -> Result<Declaration, Refusal> {
        self.at(at)?;
        function.require_base_image()?;
        self.recording.function_views.declaration(function)
    }

    fn step_evidence(&self, at: Revision, step: &StepAt) -> Result<Vec<EvidenceEntry>, Refusal> {
        self.at(at)?;
        step.function.require_base_image()?;
        self.recording.function_views.evidence(step)
    }

    fn fill_in(&self, at: Revision, step: &StepAt) -> Result<FillIn, Refusal> {
        self.at(at)?;
        step.function.require_base_image()?;
        self.recording.function_views.fill_in(step)
    }

    fn carry(&self, at: Revision, function: &FunctionId) -> Result<CarryView, Refusal> {
        self.at(at)?;
        function.require_base_image()?;
        self.recording.function_views.carry(function)
    }

    fn source_form(&self, at: Revision, of: &FormFor) -> Result<SourceForm, Refusal> {
        self.at(at)?;
        of.require_base_image()?;
        self.recording.function_views.source_form(of)
    }

    fn check_source(&self, at: Revision, ask: &CheckAsk) -> Result<Checked, Refusal> {
        self.at(at)?;
        ask.of.require_base_image()?;
        self.recording.function_views.check(ask)
    }

    fn constants(&self, at: Revision, library: &str) -> Result<ConstantList, Refusal> {
        self.at(at)?;
        found(
            self.recording
                .constants
                .iter()
                .find(|c| c.library == library),
            || format!("the constants of {library}"),
        )
    }

    fn value_rows(
        &self,
        at: Revision,
        ask: &atlas_api::RowsAsk,
    ) -> Result<atlas_api::RowsChecked, Refusal> {
        self.at(at)?;
        found(
            self.recording
                .value_rows
                .iter()
                .find(|(a, _)| a == ask)
                .map(|(_, r)| r),
            || format!("the refusals of {} rows of {}", ask.rows.len(), ask.library),
        )?
    }

    fn constant_set(&self, at: Revision, library: &str, set: &str) -> Result<ConstantSet, Refusal> {
        self.at(at)?;
        found(
            self.recording
                .constant_sets
                .iter()
                .find(|c| c.library == library && c.name == set),
            || format!("the set {set}"),
        )
    }

    fn constant_family(
        &self,
        at: Revision,
        library: &str,
        family: &Family,
        argument: Option<&(FunctionId, usize)>,
    ) -> Result<FamilyYield, Refusal> {
        self.at(at)?;
        if let Some((function, _)) = argument {
            function.require_base_image()?;
        }
        found(
            self.recording
                .families
                .iter()
                .find(|((l, f, a), _)| l == library && f == family && a.as_ref() == argument)
                .map(|(_, y)| y),
            || format!("what {}{}* yields", family.header, family.prefix),
        )
    }

    fn constant_argument(
        &self,
        at: Revision,
        argument: &(FunctionId, usize),
    ) -> Result<atlas_api::ArgumentDetails, Refusal> {
        self.at(at)?;
        argument.0.require_base_image()?;
        found(
            self.recording
                .constant_arguments
                .iter()
                .find(|d| d.row.argument == *argument),
            || format!("arg {} of {}", argument.1, argument.0.function),
        )
    }

    fn constant_headers(
        &self,
        at: Revision,
        library: &str,
        tree: &str,
        argument: &(FunctionId, usize),
    ) -> Result<Vec<HeaderProposal>, Refusal> {
        self.at(at)?;
        argument.0.require_base_image()?;
        found(
            self.recording
                .headers
                .iter()
                .find(|((l, t, a), _)| l == library && t == tree && a == argument)
                .map(|(_, h)| h),
            || format!("the headers of tree {tree} for arg {}", argument.1),
        )
    }

    fn arg_values(&self, at: Revision, function: &FunctionId) -> Result<Vec<ArgValues>, Refusal> {
        self.at(at)?;
        function.require_base_image()?;
        let values: Vec<ArgValues> = self
            .recording
            .arg_values
            .iter()
            .filter(|v| v.function == *function)
            .cloned()
            .collect();
        if values.is_empty() {
            return Err(not_recorded(format!(
                "the argument values of {}",
                function.function
            )));
        }
        Ok(values)
    }

    fn project(&self, at: Revision) -> Result<atlas_api::Project, Refusal> {
        self.at(at)?;
        found(self.recording.project.as_ref(), || "the project".into())
    }

    fn progress(&self, at: Revision) -> Result<atlas_api::ProjectProgress, Refusal> {
        self.at(at)?;
        found(self.recording.progress.as_ref(), || "the progress".into())
    }

    fn configure(&mut self, c: atlas_api::Configure) -> atlas_api::Configured {
        self.at(c.against)?;
        let message = self.apply_configure(&c.change)?;
        self.revision = Revision(self.revision.0 + 1);
        Ok(Applied {
            revision: self.revision,
            message,
        })
    }

    fn notes(
        &self,
        at: Revision,
        library: Option<&str>,
    ) -> Result<Vec<atlas_api::FunctionNote>, Refusal> {
        self.at(at)?;
        let all = found(self.recording.notes.as_ref(), || "the notes".into())?;
        Ok(all
            .into_iter()
            .filter(|n| library.is_none_or(|l| n.function.library == l))
            .collect())
    }

    fn store_at(&self, at: Revision, path: &str) -> Result<atlas_api::Store, Refusal> {
        self.at(at)?;
        project::store_of(&self.recording.stores, path)
    }

    fn dump_at(&self, at: Revision, path: &str) -> Result<atlas_api::DumpRead, Refusal> {
        self.at(at)?;
        self.recording
            .dumps
            .iter()
            .find(|d| d.dump == path)
            .cloned()
            .ok_or_else(|| Refusal::Refused {
                field: Some("dump".into()),
                why: format!("no dump was recorded at {path}"),
            })
    }

    fn pages_of(
        &self,
        at: Revision,
        function: &FunctionId,
    ) -> Result<atlas_api::FunctionPages, Refusal> {
        self.at(at)?;
        function.require_base_image()?;
        found(
            self.recording
                .function_pages
                .iter()
                .find(|p| p.function == *function),
            || format!("the pages of {}", function.function),
        )
    }

    fn listing(&self, at: Revision, function: &FunctionId) -> Result<Listing, Refusal> {
        self.at(at)?;
        function.require_base_image()?;
        self.recording.code_views.listing(function)
    }

    fn assembly_range(
        &self,
        at: Revision,
        range: &atlas_api::AssemblyRange,
    ) -> Result<atlas_api::AssemblyListing, Refusal> {
        self.at(at)?;
        self.recording.code_views.assembly_range(range)
    }

    fn listing_card(&self, at: Revision, call: &CallAt) -> Result<CallCard, Refusal> {
        self.at(at)?;
        call.function.require_base_image()?;
        self.recording.code_views.card(call)
    }

    fn listing_menu(&self, at: Revision, token: &TokenAt) -> Result<TokenMenu, Refusal> {
        self.at(at)?;
        token.function.require_base_image()?;
        self.recording.code_views.menu(token)
    }

    fn follow(&self, at: Revision, view: View, call: &CallAt) -> Result<Followed, Refusal> {
        self.at(at)?;
        call.function.require_base_image()?;
        self.recording.code_views.follow(view, call)
    }

    fn trial(&self, at: Revision, ask: &TrialAsk) -> Result<Vec<CodeLine>, Refusal> {
        self.at(at)?;
        ask.require_base_image()?;
        self.recording.code_views.trial(ask)
    }

    fn global_proposal(&self, at: Revision, token: &TokenAt) -> Result<GlobalProposal, Refusal> {
        self.at(at)?;
        token.function.require_base_image()?;
        self.recording.code_views.global(token)
    }

    fn type_card(
        &self,
        at: Revision,
        ty: &atlas_api::TypeAt,
    ) -> Result<atlas_api::TypeCard, Refusal> {
        self.at(at)?;
        ty.function.require_base_image()?;
        self.recording.code_views.type_card(ty)
    }

    fn summary(&self, at: Revision, function: &FunctionId) -> Result<atlas_api::Summary, Refusal> {
        self.at(at)?;
        function.require_base_image()?;
        self.recording.code_views.summary(function)
    }

    fn pointer_targets(
        &self,
        at: Revision,
        view: View,
        token: &TokenAt,
    ) -> Result<Vec<atlas_api::PointerTarget>, Refusal> {
        self.at(at)?;
        token.function.require_base_image()?;
        self.recording.code_views.pointer_targets(view, token)
    }
    fn pointer_accesses(
        &self,
        at: Revision,
        target: &atlas_api::PointerTarget,
    ) -> Result<Vec<atlas_api::PointerAccess>, Refusal> {
        self.at(at)?;
        self.recording.code_views.pointer_accesses(target)
    }

    fn touches(
        &self,
        at: Revision,
        library: &str,
        address: u64,
    ) -> Result<atlas_api::Touches, Refusal> {
        self.at(at)?;
        self.recording.code_views.touches(library, address)
    }

    fn function_at(
        &self,
        at: Revision,
        library: &str,
        address: u64,
    ) -> Result<atlas_api::FunctionAt, Refusal> {
        self.at(at)?;
        self.recording.code_views.function_at(library, address)
    }

    fn data_xrefs(
        &self,
        at: Revision,
        ask: &atlas_api::DataXrefsAsk,
    ) -> Result<atlas_api::DataXrefs, Refusal> {
        self.at(at)?;
        ask.end()?;
        self.recording.code_views.data_xrefs(ask)
    }

    fn call_sites(
        &self,
        at: Revision,
        function: &FunctionId,
    ) -> Result<atlas_api::CallSites, Refusal> {
        self.at(at)?;
        function.require_base_image()?;
        self.recording.code_views.call_sites(function)
    }

    fn kept_c(&self, at: Revision, function: &FunctionId) -> Result<FunctionC, Refusal> {
        self.at(at)?;
        function.require_base_image()?;
        self.kept(function).map(|(c, _)| c)
    }

    fn kept_current(&self, at: Revision, function: &FunctionId) -> Result<bool, Refusal> {
        self.at(at)?;
        function.require_base_image()?;
        self.kept(function).map(|(_, current)| current)
    }

    fn library_find(
        &self,
        at: Revision,
        ask: &atlas_api::FindAsk,
    ) -> Result<atlas_api::LibraryFound, Refusal> {
        self.at(at)?;
        self.jobs
            .found
            .iter()
            .find(|(r, f)| *r == at && f.ask == *ask)
            .map(|(_, f)| f.clone())
            .ok_or_else(|| Refusal::NotFound {
                why: format!(
                    "{:?} was not searched for in {} at this revision: Find over the whole \
                     library runs it",
                    ask.text, ask.library
                ),
            })
    }

    fn split_panel(&self, at: Revision, local: &LocalId) -> Result<atlas_api::SplitPanel, Refusal> {
        self.at(at)?;
        local.function.require_base_image()?;
        self.recording.code_views.split_panel(local)
    }

    fn internal(
        &self,
        at: Revision,
        function: &FunctionId,
    ) -> Result<atlas_api::Internal, Refusal> {
        self.at(at)?;
        function.require_base_image()?;
        self.recording.code_views.internal(function)
    }

    fn image_structures(
        &self,
        at: Revision,
        function: &FunctionId,
    ) -> Result<atlas_api::ImageStructures, Refusal> {
        self.at(at)?;
        function.require_base_image()?;
        self.recording.structures.list(function)
    }

    fn image_structure(
        &self,
        at: Revision,
        of: &atlas_api::StructureAt,
    ) -> Result<atlas_api::ImageStructure, Refusal> {
        self.at(at)?;
        of.function.require_base_image()?;
        self.recording.structures.table(of)
    }

    fn field_type_size(
        &self,
        at: Revision,
        of: &atlas_api::TypeSizeAt,
    ) -> Result<Option<u64>, Refusal> {
        self.at(at)?;
        of.function.require_base_image()?;
        self.recording.structures.size(of)
    }

    fn header(&self, at: Revision, library: &str) -> Result<atlas_api::HeaderPreview, Refusal> {
        self.at(at)?;
        self.recording.previews.header(library)
    }

    fn preview_page(&self, at: Revision, path: &str) -> Result<atlas_api::PreviewFile, Refusal> {
        self.at(at)?;
        self.recording.previews.page(path)
    }

    fn preview_url(&self, at: Revision, function: &FunctionId) -> Result<String, Refusal> {
        self.at(at)?;
        function.require_base_image()?;
        self.recording.previews.url(function)
    }

    fn result(
        &self,
        at: Revision,
        function: &FunctionId,
    ) -> Result<atlas_api::FunctionResult, Refusal> {
        self.at(at)?;
        function.require_base_image()?;
        found(
            self.recording
                .results
                .iter()
                .find(|(f, _)| f == function)
                .map(|(_, r)| r),
            || format!("the result of {}", function.function),
        )?
    }

    fn try_edits(
        &self,
        at: Revision,
        trial: &atlas_api::EditTrial,
    ) -> Result<atlas_api::Tried, Refusal> {
        self.at(at)?;
        trial.require_base_image()?;
        found(
            self.recording
                .edit_trials
                .iter()
                .find(|(t, _)| t == trial)
                .map(|(_, p)| p),
            || "the trial of those edits".to_string(),
        )?
    }

    fn preview_edit(&self, at: Revision, edit: &Edit) -> Result<atlas_api::EditPreview, Refusal> {
        self.at(at)?;
        edit.require_base_image()?;
        found(
            self.recording
                .edit_previews
                .iter()
                .find(|(e, _)| e == edit)
                .map(|(_, p)| p),
            || format!("what an edit of the {} changes", edit.family()),
        )?
    }

    fn review(&self, at: Revision) -> Result<atlas_api::Review, Refusal> {
        self.at(at)?;
        self.recording
            .review
            .as_ref()
            .map(|r| {
                let mut review = self.early().map_or_else(|| r.review.clone(), |e| e.review);
                review.merged |= self.closed_pulls.contains(&review.pr);
                review
            })
            .ok_or_else(|| Refusal::NotFound {
                why: jobs::NO_REVIEW.into(),
            })
    }

    fn review_detail(
        &self,
        at: Revision,
        change: usize,
    ) -> Result<atlas_api::ReviewDetail, Refusal> {
        self.at(at)?;
        let r = self
            .recording
            .review
            .as_ref()
            .ok_or_else(|| Refusal::NotFound {
                why: jobs::NO_REVIEW.into(),
            })?;
        r.details
            .iter()
            .find(|(c, _)| *c == change)
            .map(|(_, d)| d.clone())
            .unwrap_or_else(|| {
                Err(Refusal::NotFound {
                    why: format!("not recorded: change {change} of the review opened"),
                })
            })
    }

    fn pull_requests(&self, at: Revision) -> Result<Vec<atlas_api::PullRequestReview>, Refusal> {
        self.at(at)?;
        let mut pulls =
            self.recording
                .pull_requests
                .clone()
                .ok_or_else(|| Refusal::NotFound {
                    why: "not recorded: open pull requests".into(),
                })??;
        pulls.retain(|p| !self.closed_pulls.contains(&p.pull_request.pr));
        for pull in &mut pulls {
            pull.functions =
                self.marked_functions(&pull.pull_request.pr, std::mem::take(&mut pull.functions));
        }
        Ok(pulls)
    }

    fn review_function_detail(
        &self,
        at: Revision,
        function: &atlas_api::ReviewFunctionId,
    ) -> Result<atlas_api::ReviewDetail, Refusal> {
        self.at(at)?;
        function.function.require_base_image()?;
        self.recording
            .review
            .as_ref()
            .and_then(|r| r.function_details.iter().find(|(id, _)| id == function))
            .map(|(_, answer)| answer.clone())
            .unwrap_or_else(|| {
                Err(Refusal::NotFound {
                    why: "not recorded: this function's review detail".into(),
                })
            })
    }

    fn review_function_after(
        &self,
        at: Revision,
        function: &atlas_api::ReviewFunctionId,
    ) -> Result<atlas_api::ReviewDetail, Refusal> {
        // A projection of the recorded detail, never a new diff or decompiler path.
        self.review_function_detail(at, function)
            .map(atlas_api::ReviewDetail::without_c_alignment)
    }

    fn review_call_sites(
        &self,
        at: Revision,
        function: &atlas_api::ReviewFunctionId,
    ) -> Result<atlas_api::CallSites, Refusal> {
        self.at(at)?;
        self.recording
            .review
            .as_ref()
            .and_then(|r| r.function_callers.iter().find(|(id, _)| id == function))
            .map(|(_, answer)| answer.clone())
            .unwrap_or_else(|| {
                Err(Refusal::NotFound {
                    why: "not recorded: this review function's callers".into(),
                })
            })
    }

    fn merge_review(
        &mut self,
        merge: atlas_api::MergeReview,
    ) -> Result<atlas_api::Applied, Refusal> {
        self.at(merge.against)?;
        let review = self
            .recording
            .review
            .as_ref()
            .ok_or_else(|| Refusal::NotFound {
                why: jobs::NO_REVIEW.into(),
            })?;
        if review.review.pr != merge.pr
            || review.review.head != merge.head
            || review.review.merged
            || self.closed_pulls.contains(&merge.pr)
        {
            return Err(Refusal::Refused {
                field: None,
                why: "open and review this pull request's current head before merging it".into(),
            });
        }
        if self.early().is_some() {
            return Err(Refusal::Refused {
                field: None,
                why: "nothing is merged before every check has ended".into(),
            });
        }
        let marks = self
            .marked_functions(
                &merge.pr,
                review.functions.clone().ok_or_else(|| Refusal::NotFound {
                    why: "not recorded: function decisions".into(),
                })?,
            )
            .into_iter()
            .map(|f| (f.id, f.mark))
            .collect::<Vec<_>>();
        let message = review
            .merges
            .iter()
            .find(|r| r.marks == marks)
            .ok_or_else(|| Refusal::NotFound {
                why: "not recorded: merge with these function decisions".into(),
            })?
            .answer
            .clone()?;
        self.closed_pulls.push(merge.pr);
        if let Some(review) = self.recording.review.as_mut() {
            review.review.merged = true;
        }
        self.revision = Revision(self.revision.0 + 1);
        Ok(atlas_api::Applied {
            revision: self.revision,
            message,
        })
    }

    fn review_functions(&self, at: Revision) -> Result<Vec<atlas_api::ReviewFunction>, Refusal> {
        self.at(at)?;
        let review = self
            .recording
            .review
            .as_ref()
            .ok_or_else(|| Refusal::NotFound {
                why: jobs::NO_REVIEW.into(),
            })?;
        let functions = self
            .early()
            .map_or_else(|| review.functions.clone(), |e| e.functions)
            .ok_or_else(|| Refusal::NotFound {
                why: "not recorded: function decisions".into(),
            })?;
        Ok(self.marked_functions(&review.review.pr, functions))
    }

    fn mark_review(
        &mut self,
        mut mark: atlas_api::MarkReview,
    ) -> Result<atlas_api::Applied, Refusal> {
        self.at(mark.against)?;
        if self.closed_pulls.contains(&mark.pr) {
            return Err(Refusal::Refused {
                field: None,
                why: "the pull request is merged".into(),
            });
        }
        mark.against = Revision(0);
        let review = self
            .recording
            .review
            .as_mut()
            .ok_or_else(|| Refusal::NotFound {
                why: jobs::NO_REVIEW.into(),
            })?;
        let message = review
            .marks
            .iter()
            .find(|(request, _)| request == &mark)
            .ok_or_else(|| Refusal::NotFound {
                why: "not recorded: this function review".into(),
            })?
            .1
            .clone()?;
        review
            .functions
            .as_ref()
            .and_then(|functions| {
                functions
                    .iter()
                    .find(|f| f.id == mark.function && f.head == mark.head)
            })
            .ok_or_else(|| Refusal::NotFound {
                why: "not recorded: this function head".into(),
            })?;
        self.review_decisions.push(KeptReviewDecision {
            pr: mark.pr,
            function: mark.function,
            decision: atlas_api::ReviewMarkAt {
                head: mark.head,
                mark: mark.mark,
            },
        });
        self.revision = Revision(self.revision.0 + 1);
        Ok(atlas_api::Applied {
            revision: self.revision,
            message,
        })
    }

    fn history(&self, at: Revision) -> Result<atlas_api::History, Refusal> {
        self.at(at)?;
        Ok(atlas_api::History {
            undo: self.done.iter().rev().map(|(_, _, m)| m.clone()).collect(),
            redo: self.undone.iter().rev().map(|(_, m)| m.clone()).collect(),
            saved: self.saved,
            last_save: self.last_save.clone(),
        })
    }

    fn unsaved(&self, at: Revision) -> Result<atlas_api::Unsaved, Refusal> {
        self.at(at)?;
        fn include<'a>(r: &Recording, edit: &'a Edit, edits: &mut Vec<&'a Edit>) {
            if let Edit::Batch { edits: batch } = edit {
                for edit in batch {
                    include(r, edit, edits);
                }
                return;
            }
            // A sequence's answer replaces its prerequisites' contributions, including when
            // the sequence cancels them entirely (add a SEE ALSO page, then remove it).
            if let Some((_, setup)) = r.setups.iter().find(|(e, _)| e == edit) {
                for first in setup {
                    edits.retain(|e| *e != first);
                }
            }
            edits.push(edit);
        }
        let mut edits = Vec::new();
        for (_, edit, _) in &self.done {
            include(&self.recording, edit, &mut edits);
        }
        let mut out = atlas_api::Unsaved::default();
        for edit in edits {
            self.unsaved_edit(edit, &mut out)?;
        }
        Ok(out)
    }

    fn preview_submit_function(
        &self,
        mut submission: atlas_api::SubmitFunction,
    ) -> atlas_api::SubmitPreviewResult {
        self.at(submission.against)?;
        submission.function.require_base_image()?;
        submission.batch.require_base_image()?;
        if !self.done.is_empty() || self.saved {
            return Err(not_recorded("submission preview in this edited session".into()).into());
        }
        submission.against = Revision(0);
        self.recording
            .submission_previews
            .iter()
            .find(|(ask, _)| *ask == submission)
            .map(|(_, answer)| answer.clone())
            .ok_or_else(|| {
                atlas_api::SubmitRefusal::from(not_recorded("preview_submit_function".into()))
            })?
    }

    fn save_submission(&mut self, against: Revision) -> Result<atlas_api::SubmissionSave, Refusal> {
        self.at(against)?;
        if self.recording.save_refused.is_empty() {
            self.command(Command {
                against,
                edit: Edit::Save { confirmed: vec![] },
            })?;
            return Ok(atlas_api::SubmissionSave::default());
        }
        // Replay the recorded refusal without the ordinary partial-save rebase.
        let report = atlas_api::SaveReport {
            refused: self.recording.save_refused.clone(),
            edits: self
                .done
                .iter()
                .rev()
                .map(|(_, _, said)| atlas_api::SavedEdit {
                    said: said.clone(),
                    library: self.recording.save_refused[0].library.clone(),
                    saved: false,
                })
                .collect(),
        };
        self.command(Command {
            against,
            edit: Edit::Undo,
        })?;
        self.undone.clear();
        Ok(atlas_api::SubmissionSave {
            not_written: report
                .refused
                .iter()
                .map(|file| file.path.clone())
                .collect(),
            save: report,
            rolled_back: true,
            written: vec![],
        })
    }

    fn submit_function(
        &mut self,
        mut submission: atlas_api::SubmitFunction,
    ) -> atlas_api::SubmitResult {
        self.at(submission.against)?;
        submission.function.require_base_image()?;
        submission.batch.require_base_image()?;
        let against = submission.against;
        submission.against = Revision(0);
        let answer = self
            .recording
            .submissions
            .iter()
            .find(|(ask, _)| *ask == submission)
            .map(|(_, answer)| answer.clone())
            .ok_or_else(|| not_recorded("submit_function".into()))?;
        // These answers were asked of a fresh session. Refuse after any edit rather than
        // guessing that a previously complete submission still passes the domain gate.
        if !self.done.is_empty() || self.saved {
            return Err(not_recorded("submit_function in this edited session".into()).into());
        }
        let message = answer?;
        let mut applied = self.command(Command {
            against,
            edit: submission.batch,
        })?;
        applied.message = message;
        Ok(applied)
    }

    fn command(&mut self, command: Command) -> Result<Applied, Refusal> {
        self.at(command.against)?;
        command.edit.require_base_image()?;
        match &command.edit {
            Edit::Undo => {
                let history = self.history(self.revision)?;
                if let Some(r) = history.undo_refused() {
                    return Err(r);
                }
                let Some((before, edit, message)) = self.done.pop() else {
                    return Err(Refusal::Refused {
                        field: None,
                        why: "nothing to undo".into(),
                    });
                };
                self.recording = before;
                self.undone.push((edit, message.clone()));
                self.last_save = None;
                self.revision = Revision(self.revision.0 + 1);
                return Ok(Applied {
                    revision: self.revision,
                    message: format!("undone: {message}"),
                });
            }
            Edit::Redo => {
                let Some((edit, message)) = self.undone.pop() else {
                    return Err(Refusal::Refused {
                        field: None,
                        why: "nothing to redo".into(),
                    });
                };
                let before = self.recording.clone();
                self.apply(&edit);
                self.done.push((before, edit, message.clone()));
                self.last_save = None;
                self.revision = Revision(self.revision.0 + 1);
                return Ok(Applied {
                    revision: self.revision,
                    message: format!("redone: {message}"),
                });
            }
            _ => {}
        }
        if let Edit::Batch { edits } = &command.edit {
            if let Some(Err(refusal)) = self.answer(&command.edit) {
                return Err(refusal.clone());
            }
            if edits.is_empty() {
                return Err(Refusal::Refused {
                    field: None,
                    why: "an edit of nothing".into(),
                });
            }
            // Try the recorded answers on a private copy: a refusal keeps the whole session.
            let mut trial = Fake::new(self.recording.clone());
            let mut messages = Vec::new();
            let mut library = None;
            for edit in edits {
                if matches!(
                    edit,
                    Edit::Save { .. } | Edit::Undo | Edit::Redo | Edit::Discard
                ) {
                    return Err(Refusal::Refused {
                        field: None,
                        why: "a group cannot save, discard, undo or redo".into(),
                    });
                }
                let against = trial.revision();
                messages.push(
                    trial
                        .command(Command {
                            against,
                            edit: edit.clone(),
                        })?
                        .message,
                );
                let mut left = atlas_api::Unsaved::default();
                trial.unsaved_edit(edit, &mut left)?;
                for next in left.libraries() {
                    if library.as_ref().is_some_and(|lib| *lib != next) {
                        return Err(Refusal::Refused {
                            field: None,
                            why: "one edit changes one library".into(),
                        });
                    }
                    library = Some(next);
                }
            }
            let message = messages.join(" · ");
            trial.result_after(&command.edit);
            let before = std::mem::replace(&mut self.recording, trial.recording);
            self.done.push((before, command.edit, message.clone()));
            self.undone.clear();
            self.saved = false;
            self.last_save = None;
            self.revision = Revision(self.revision.0 + 1);
            return Ok(Applied {
                revision: self.revision,
                message,
            });
        }
        let message = match self.answer(&command.edit) {
            Some(Ok(message)) => message.clone(),
            Some(Err(refusal)) => return Err(refusal.clone()),
            None => {
                return Err(not_recorded(format!(
                    "the answer to {}",
                    serde_json::to_string(&command.edit).unwrap_or_default()
                )))
            }
        };
        if matches!(
            &command.edit,
            Edit::Label {
                description: Some(_),
                ..
            }
        ) && !self
            .recording
            .code_views
            .descriptions
            .iter()
            .any(|(e, _)| *e == command.edit)
        {
            return Err(not_recorded("the description after the label edit".into()));
        }
        let before = self.recording.clone();
        self.apply(&command.edit);
        match &command.edit {
            // What is written is not undone; what is discarded has no history left.
            Edit::Save { confirmed } => self.saved(confirmed),
            Edit::Discard => {
                self.done.clear();
                self.undone.clear();
                self.last_save = None;
            }
            edit => {
                self.done.push((before, edit.clone(), message.clone()));
                self.undone.clear();
                self.saved = false;
                self.last_save = None;
            }
        }
        self.revision = Revision(self.revision.0 + 1);
        Ok(Applied {
            revision: self.revision,
            message,
        })
    }

    fn start_job(&mut self, start: atlas_api::StartJob) -> Result<atlas_api::Started, Refusal> {
        self.start(start)
    }

    fn open_review(&mut self, id: atlas_api::JobId) -> Result<Applied, Refusal> {
        self.open_listed(id)
    }

    fn finish_job(&mut self, id: atlas_api::JobId) -> Result<Applied, Refusal> {
        self.finish(id)
    }

    fn firmware_comparison(
        &self,
        at: Revision,
        library: &str,
        other: &str,
    ) -> Result<atlas_api::FirmwareComparison, Refusal> {
        self.at(at)?;
        found(
            self.recording
                .firmware_comparisons
                .iter()
                .find(|((l, fw), _)| l == library && fw == other)
                .map(|(_, a)| a),
            || format!("{library} compared with firmware {other}"),
        )?
    }

    fn code_comparison(
        &self,
        at: Revision,
        function: &FunctionId,
        other: &str,
    ) -> Result<atlas_api::CodeComparison, Refusal> {
        self.at(at)?;
        function.require_base_image()?;
        found(
            self.recording
                .code_comparisons
                .iter()
                .find(|((f, fw), _)| f == function && fw == other)
                .map(|(_, a)| a),
            || {
                format!(
                    "the C of {} compared with firmware {other}",
                    function.function
                )
            },
        )?
    }

    fn select(&mut self, s: atlas_api::Select) -> Result<Applied, Refusal> {
        self.at(s.against)?;
        let platform = s.selection.platform;
        let project = self
            .recording
            .project
            .as_ref()
            .ok_or_else(|| Refusal::NotFound {
                why: "no project was recorded".into(),
            })?;
        if !project.platforms.iter().any(|h| h.platform == platform) {
            return Err(Refusal::Refused {
                field: Some("platform".into()),
                why: format!(
                    "the project holds no {platform}: a firmware of it joins it in Project"
                ),
            });
        }
        let current = project.platform.clone();
        if current == platform {
            return Ok(Applied {
                revision: self.revision,
                message: format!("already on {platform}"),
            });
        }
        if !self.done.is_empty() {
            return Err(Refusal::Refused {
                field: None,
                why: "save first: another platform opens another names file".into(),
            });
        }
        let Some(i) = self
            .recording
            .platforms
            .iter()
            .position(|(p, _)| *p == platform)
        else {
            return Err(Refusal::NotFound {
                why: format!("no recording of the project on {platform} was made"),
            });
        };
        let (_, mut next) = self.recording.platforms.remove(i);
        let mut was = std::mem::take(&mut self.recording);
        next.platforms = std::mem::take(&mut was.platforms);
        next.platforms.push((current, was));
        let fw = next
            .project
            .as_ref()
            .and_then(|p| p.firmware.clone())
            .map(|f| format!(" {f}"))
            .unwrap_or_default();
        self.recording = next;
        self.base = self.recording.clone();
        self.undone.clear();
        self.revision = Revision(self.revision.0 + 1);
        Ok(Applied {
            revision: self.revision,
            message: format!("on {platform}{fw}"),
        })
    }

    fn other_sides(
        &self,
        at: Revision,
        function: &FunctionId,
    ) -> Result<Vec<atlas_api::OtherSide>, Refusal> {
        self.at(at)?;
        function.require_base_image()?;
        found(
            self.recording
                .other_sides
                .iter()
                .find(|(f, _)| f == function)
                .map(|(_, a)| a),
            || format!("{}'s side on the other platforms", function.function),
        )?
    }

    fn platform_comparison(
        &self,
        at: Revision,
        library: &str,
        other: &str,
    ) -> Result<atlas_api::PlatformComparison, Refusal> {
        self.at(at)?;
        found(
            self.recording
                .platform_comparisons
                .iter()
                .find(|((l, p), _)| l == library && p == other)
                .map(|(_, a)| a),
            || format!("{library} compared with {other}"),
        )?
    }

    fn platform_code(
        &self,
        at: Revision,
        function: &FunctionId,
        other: &str,
    ) -> Result<atlas_api::CodeComparison, Refusal> {
        self.at(at)?;
        function.require_base_image()?;
        found(
            self.recording
                .platform_codes
                .iter()
                .find(|((f, p), _)| f == function && p == other)
                .map(|(_, a)| a),
            || format!("the C of {} compared with {other}", function.function),
        )?
    }

    fn code_pairs(
        &self,
        at: Revision,
        function: &FunctionId,
        other: &str,
    ) -> Result<atlas_api::CodePairs, Refusal> {
        self.at(at)?;
        found(
            self.recording
                .code_pairs
                .iter()
                .find(|((f, p), _)| f == function && p == other)
                .map(|(_, a)| a),
            || format!("the code of {} beside {other}", function.function),
        )?
    }

    fn nid_of(&self, at: Revision, name: &str) -> Result<String, Refusal> {
        self.at(at)?;
        found(
            self.recording
                .nids
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, nid)| nid),
            || format!("the NID of {name}"),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_api::{CodeLine, Source, SourceLine, Storage};

    fn function() -> FunctionId {
        FunctionId::base("libtiny", "fn_10")
    }

    fn storage() -> Storage {
        Storage::Stack {
            offset: "-0x10".into(),
        }
    }

    fn local() -> LocalId {
        LocalId {
            function: function(),
            storage: storage(),
        }
    }

    fn tok(text: &str, kind: TokenKind, local: bool) -> Token {
        Token {
            text: text.into(),
            kind,
            said: None,
            subject: local.then(|| Subject::Local { storage: storage() }),
            value: None,
        }
    }

    fn reading() -> Source {
        Source::Reading {
            corpus: None,
            image: "libtiny.sprx".into(),
            at: "0x10".into(),
        }
    }

    /// `  int x;` then `x`: a local declared and used.
    fn one_local() -> Recording {
        let decl = CodeLine {
            tokens: vec![
                tok("  ", TokenKind::Syntax, false),
                tok("int", TokenKind::Type, false),
                tok(" ", TokenKind::Syntax, false),
                tok("x", TokenKind::Variable, true),
                tok(";", TokenKind::Syntax, false),
            ],
            calls: vec![],
            addresses: vec![],
        };
        let used = CodeLine {
            tokens: vec![tok("x", TokenKind::Variable, true)],
            calls: vec![],
            addresses: vec![],
        };
        let menus = [(0, 1), (0, 3), (0, 4), (1, 0)]
            .into_iter()
            .map(|(line, token)| {
                (
                    TokenAt {
                        function: function(),
                        line,
                        token,
                    },
                    Ok(TokenMenu {
                        kind: atlas_api::MenuKind::Local,
                        head: "x".into(),
                        items: vec![],
                        title: "x".into(),
                        destination: None,
                        about: String::new(),
                    }),
                )
            })
            .collect();
        Recording {
            readings: vec![atlas_api::Reading {
                function: function(),
                image: "synthetic.sprx".into(),
                address: 0x10,
                items: vec![],
                unlisted_reasons: vec![],
            }],
            revision: Some(Revision(3)),
            c: vec![FunctionC {
                function: function(),
                name: "tiny".into(),
                address: 0x10,
                said: None,
                lines: vec![decl, used],
                warnings: vec![],
                banner: None,
                image: None,
                values: vec![],
                folds: vec![],
            }],
            code_views: CodeViews {
                listings: vec![(function(), Err(Refusal::NotFound { why: "none".into() }))],
                ..CodeViews::default()
            },
            menus,
            forms: vec![CustomizeForm {
                local: local(),
                name: "x".into(),
                ty: "int".into(),
                array: None,
                types: vec![],
                uses: vec![0, 1],
                source: SourceLine {
                    label: "reading libtiny.sprx 0x10".into(),
                    pick: reading(),
                },
                role: None,
            }],
            steps: vec![Steps {
                function: function(),
                steps: vec![],
                done: 0,
                total: 0,
                name: "tiny".into(),
                group: "untouched".into(),
                percent: 0,
                current: None,
            }],
            function_views: FunctionViews {
                lists: vec![(
                    atlas_api::ListQuery::of("libtiny"),
                    Err(Refusal::NotFound { why: "none".into() }),
                )],
                declarations: vec![(function(), Err(Refusal::NotFound { why: "none".into() }))],
                carries: vec![(function(), Err(Refusal::NotFound { why: "none".into() }))],
                ..FunctionViews::default()
            },
            versions: vec![Versions {
                library: "libtiny".into(),
                bar: "PS4 · 11.00".into(),
                platforms: vec![],
                firmwares: vec![],
                arms: vec![],
            }],
            commands: vec![
                (Edit::Local(named("count", Some(4))), Ok("set".into())),
                (
                    Edit::Local(named("1bad", None)),
                    Err(Refusal::Refused {
                        field: Some("name".into()),
                        why: "bad-name: \"1bad\" is not a C identifier".into(),
                    }),
                ),
                (Edit::Discard, Ok("discarded".into())),
            ],
            results: vec![(function(), Err(Refusal::NotFound { why: "none".into() }))],
            firmware_comparisons: vec![(
                ("libtiny".into(), "9.00".into()),
                Err(Refusal::NotFound { why: "none".into() }),
            )],
            code_comparisons: vec![(
                (function(), "9.00".into()),
                Err(Refusal::NotFound { why: "none".into() }),
            )],
            ..Recording::default()
        }
    }

    fn named(name: &str, array: Option<u32>) -> CustomizeLocal {
        CustomizeLocal {
            local: local(),
            name: name.into(),
            ty: "uint32_t".into(),
            array,
            source: reading(),
        }
    }

    fn line_text(fake: &Fake, line: usize) -> String {
        let c = fake
            .function_c(fake.revision(), &function())
            .expect("the C");
        c.lines[line]
            .tokens
            .iter()
            .map(|t| t.text.as_str())
            .collect()
    }

    /// The gaps but those of the commands `one_local` does not record.
    fn query_gaps(r: Recording) -> Vec<String> {
        Fake::new(r)
            .gaps()
            .into_iter()
            .filter(|g| !g.ends_with(" command"))
            .collect()
    }

    #[test]
    fn a_complete_recording_has_no_gaps_and_one_without_a_form_has_one() {
        assert_eq!(query_gaps(one_local()), Vec::<String>::new());
        let mut r = one_local();
        r.readings.clear();
        assert_eq!(query_gaps(r), vec!["no reading of tiny".to_string()]);
        // Control: the local's form taken away is found.
        let mut r = one_local();
        r.forms.clear();
        assert_eq!(
            query_gaps(r),
            vec!["no form for the local stack -0x10".to_string()]
        );
        // Read-only code (atl-107.61) needs no form, and its local's menu must answer.
        let mut r = one_local();
        r.c[0].banner = Some("shown read-only".into());
        r.forms.clear();
        let form = |r: &Recording| {
            let gaps = query_gaps(r.clone()).into_iter();
            gaps.filter(|g| g.contains("the local")).collect::<Vec<_>>()
        };
        assert_eq!(form(&r), Vec::<String>::new());
        for (_, menu) in &mut r.menus {
            *menu = Err(Refusal::NotFound {
                why: "no menu".into(),
            });
        }
        let refused = form(&r);
        assert!(!refused.is_empty());
        assert!(refused
            .iter()
            .all(|g| g == "no menu of the local stack -0x10"));
        // Control (ATL-55.4): the function's result taken away is found.
        let mut r = one_local();
        r.results.clear();
        assert_eq!(query_gaps(r), vec!["no result of tiny".to_string()]);
        // Control (ATL-55.11): the library's firmware comparison taken away is found, and the C's.
        let mut r = one_local();
        r.firmware_comparisons.clear();
        assert_eq!(
            query_gaps(r),
            vec!["no firmware comparison of libtiny".to_string()]
        );
        let mut r = one_local();
        r.code_comparisons.clear();
        assert_eq!(
            query_gaps(r),
            vec!["no code comparison in libtiny".to_string()]
        );
    }

    #[test]
    fn every_kind_of_command_without_an_answer_is_a_gap() {
        let gaps = Fake::new(one_local()).gaps();
        assert!(gaps.contains(&"no answer to a save command".to_string()));
        // ATL-55.2: a global placed as an instance of a structure is a kind of its own.
        assert!(gaps.contains(&"no answer to a global_instance command".to_string()));
        assert!(!Fake::tiny()
            .gaps()
            .contains(&"no answer to a global_instance command".to_string()));
        // Control: the kinds it records are none.
        assert!(!gaps.contains(&"no answer to a local command".to_string()));
        assert!(!gaps.contains(&"no answer to a discard command".to_string()));
        // Undo and Redo are the fake's own and need no answer recorded.
        assert!(!gaps.contains(&"no answer to a undo command".to_string()));
        // ATL-20: the local edit is applied, but what it leaves unsaved is not recorded.
        assert!(gaps.contains(&"no unsaved answer to a local command".to_string()));
        // ATL-66.7: nor is a take, of a project that holds one platform; ATL-73: nor a take there.
        assert!(!gaps.contains(&"no answer to a take command".to_string()));
        assert!(!gaps.contains(&"no answer to a take_there command".to_string()));
        assert_eq!(gaps.len(), Edit::FAMILIES.len() - 6 + 1, "{gaps:?}");
        // Control: a project holding two platforms needs one.
        let mut r = one_local();
        r.project = Fake::tiny().recording().project.clone();
        assert_eq!(r.project.as_ref().map(|p| p.platforms.len()), Some(2));
        let two = Fake::new(r).gaps();
        assert!(two.contains(&"no answer to a take command".to_string()));
        assert!(two.contains(&"no answer to a take_there command".to_string()));
        // Control: recorded, it is no gap.
        let mut r = one_local();
        r.unsaved.push((
            Edit::Local(named("count", Some(4))),
            atlas_api::Unsaved::default(),
        ));
        let gaps = Fake::new(r).gaps();
        assert!(!gaps.contains(&"no unsaved answer to a local command".to_string()));
    }

    #[test]
    fn a_query_of_another_revision_is_stale() {
        let fake = Fake::new(one_local());
        let f = fake.recording().c[0].function.clone();
        assert!(fake.function_c(Revision(3), &f).is_ok());
        assert_eq!(
            fake.function_c(Revision(2), &f),
            Err(Refusal::Stale { now: Revision(3) })
        );
    }

    #[test]
    fn a_recorded_command_is_applied_to_the_copy_and_bumps_the_revision() {
        let mut fake = Fake::new(one_local());
        let applied = fake
            .command(Command {
                against: Revision(3),
                edit: Edit::Local(named("count", Some(4))),
            })
            .expect("recorded, applied");
        assert_eq!(applied.revision, Revision(4));
        assert_eq!(fake.revision(), Revision(4));
        assert_eq!(line_text(&fake, 0), "  uint32_t count [4];");
        assert_eq!(line_text(&fake, 1), "count");
        let form = fake
            .customize_form(Revision(4), &local())
            .expect("the form");
        assert_eq!((form.name.as_str(), form.array), ("count", Some(4)));
        // The C before the edit is gone with its revision.
        assert_eq!(
            fake.function_c(Revision(3), &function()),
            Err(Refusal::Stale { now: Revision(4) })
        );
        // Discard goes back to the recording as read.
        fake.command(Command {
            against: Revision(4),
            edit: Edit::Discard,
        })
        .expect("discarded");
        assert_eq!(line_text(&fake, 0), "  int x;");
    }

    #[test]
    fn control_a_command_of_another_revision_is_stale_and_changes_nothing() {
        let mut fake = Fake::new(one_local());
        assert_eq!(
            fake.command(Command {
                against: Revision(2),
                edit: Edit::Local(named("count", Some(4))),
            }),
            Err(Refusal::Stale { now: Revision(3) })
        );
        assert_eq!(fake.revision(), Revision(3));
        assert_eq!(line_text(&fake, 0), "  int x;");
    }

    #[test]
    fn control_a_recorded_refusal_names_its_field_and_changes_nothing() {
        let mut fake = Fake::new(one_local());
        let r = fake.command(Command {
            against: Revision(3),
            edit: Edit::Local(named("1bad", None)),
        });
        assert!(
            matches!(&r, Err(Refusal::Refused { field: Some(f), .. }) if f == "name"),
            "{r:?}"
        );
        assert_eq!(fake.revision(), Revision(3));
        assert_eq!(line_text(&fake, 0), "  int x;");
    }

    #[test]
    fn control_a_command_with_no_recorded_answer_is_not_found() {
        let mut fake = Fake::new(one_local());
        let r = fake.command(Command {
            against: Revision(3),
            edit: Edit::Local(named("other", None)),
        });
        assert!(matches!(r, Err(Refusal::NotFound { .. })), "{r:?}");
        assert_eq!(fake.revision(), Revision(3));
    }

    #[test]
    fn unsaved_is_what_the_edits_since_the_save_left_merged() {
        let mut fake = Fake::tiny();
        let r = fake.recording().clone();
        let left = |family: &str| {
            r.unsaved
                .iter()
                .find(|(e, u)| e.family() == family && !u.is_empty())
                .cloned()
                .unwrap_or_else(|| panic!("no {family} edit leaves anything unsaved"))
        };
        assert!(fake.unsaved(fake.revision()).expect("answered").is_empty());
        let edit = |fake: &mut Fake, e: Edit| {
            let against = fake.revision();
            fake.command(Command { against, edit: e }).expect("applied");
        };
        let (returns, one) = left("returns");
        let (structure, two) = left("image_structure");
        edit(&mut fake, returns.clone());
        edit(&mut fake, structure);
        let mut both = one.clone();
        both.merge(&two);
        assert_eq!(fake.unsaved(fake.revision()).expect("answered"), both);
        // The same edit again changes the same parts: counted once.
        edit(&mut fake, returns);
        assert_eq!(
            fake.unsaved(fake.revision()).expect("answered").edits(),
            both.edits()
        );
        edit(&mut fake, Edit::Save { confirmed: vec![] });
        assert!(fake.unsaved(fake.revision()).expect("answered").is_empty());
        // Control: an edit whose unsaved answer is not recorded is refused, never guessed.
        let (returns, _) = left("returns");
        let mut bare = r.clone();
        bare.unsaved.clear();
        let mut fake = Fake::new(bare);
        edit(&mut fake, returns);
        assert!(matches!(
            fake.unsaved(fake.revision()),
            Err(Refusal::NotFound { .. })
        ));
    }
}

#[cfg(test)]
mod firmware_tests {
    use super::*;

    fn id() -> FunctionId {
        FunctionId::base("libtiny", "AAAAAAAAAAA")
    }

    /// ATL-55.11: a comparison recorded is answered as recorded, revision kept; one not recorded
    /// is refused, never guessed. The control: the same question of another firmware.
    #[test]
    fn a_firmware_comparison_is_answered_as_recorded_and_another_refused() {
        let compared = atlas_api::FirmwareComparison {
            library: "libtiny".into(),
            firmware: "11.00".into(),
            other: "9.00".into(),
            functions: vec![atlas_api::ComparedFunction {
                function: id(),
                name: "tiny".into(),
                named: true,
                compared: atlas_api::Compared::Differs,
                facts: vec![atlas_api::FactDiffers {
                    fact: "arity floor".into(),
                    here: Some("2".into()),
                    there: Some("1".into()),
                }],
            }],
        };
        let code = atlas_api::CodeComparison {
            function: id(),
            firmware: "11.00".into(),
            other: "9.00".into(),
            lines: vec![atlas_api::ComparedLine {
                here: Some("return 1;".into()),
                there: None,
                differs: true,
            }],
        };
        let fake = Fake::new(Recording {
            revision: Some(Revision(1)),
            firmware_comparisons: vec![(("libtiny".into(), "9.00".into()), Ok(compared.clone()))],
            code_comparisons: vec![((id(), "9.00".into()), Ok(code.clone()))],
            ..Recording::default()
        });
        let at = fake.revision();
        assert_eq!(
            fake.firmware_comparison(at, "libtiny", "9.00"),
            Ok(compared)
        );
        assert_eq!(fake.code_comparison(at, &id(), "9.00"), Ok(code));
        assert_eq!(fake.revision(), at);
        // Control: another firmware was not recorded.
        assert!(matches!(
            fake.firmware_comparison(at, "libtiny", "7.00"),
            Err(Refusal::NotFound { .. })
        ));
        assert!(matches!(
            fake.code_comparison(at, &id(), "7.00"),
            Err(Refusal::NotFound { .. })
        ));
    }
}
