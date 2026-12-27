//! ATL-12: the long jobs a front end starts and watches: a firmware's dump or a title added to the
//! store, a library measured into measured/, and measured/ regenerated whole. A job is started
//! against a revision ([`StartJob`]), watched through its [`JobWatch`] without asking the project
//! (so a front end that asks the project on a worker thread reads its progress every frame without
//! waiting behind a query), cancelled through it, and finished by [`crate::Atlas::finish_job`]: a
//! job that succeeded is then applied and bumps the revision; one that failed or was cancelled
//! changes nothing. A person picks a job's inputs, never a number (measured/ is the tool's).

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::Revision;

/// What a job does.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "job", rename_all = "snake_case")]
pub enum Job {
    /// Add a firmware dump to the store…: a dump of a console's modules, laid out as on the console, as
    /// `store add-firmware <dump> --platform <platform> --firmware <firmware>`.
    AddFirmware {
        dump: String,
        platform: String,
        firmware: String,
    },
    /// Add a title to the store…: a caller corpus (a title, or Sony's applications with an id given), as
    /// `store add-callers <dir> [--id <id>]`.
    AddTitle { dir: String, id: Option<String> },
    /// Measure this library: one library of the store into measured/, as `measure --library
    /// <library> [--firmware <firmware>] [--platform <platform>]` (the platform's reference firmware
    /// unless given; the session's platform unless given, ATL-66.3: a PS5 library into
    /// measured/ps5/).
    Measure {
        library: String,
        firmware: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        platform: Option<String>,
    },
    /// The digest note's Regenerate: `measure --all` into a directory beside measured/, swapped in
    /// only when the whole run succeeds, and this orbatlas's measuring digest recorded in
    /// orbatlas.toml.
    Regenerate,
    /// Review a pull request… (ATL-51): an orbdata pull request (its number, a branch or a
    /// commit of the project's repository, or another clone's path) fetched apart from the
    /// working tree, read and checked here, never run. Nothing of the project changes.
    Review { pr: String },
    /// Review what I changed (ATL-72): the project's working tree, its saved files, against its
    /// HEAD, read and checked as a pull request is. The session's unsaved edits are not in it:
    /// the review counts and names them. Nothing of the project changes.
    ReviewChanges,
    /// Commit from the working tree's review (ATL-72): the files it reviewed committed in the
    /// project's repository by git, as the person (his identity, his hooks), one commit of them
    /// all or one per library ([`crate::Mine::parts`]), each with the message the review gives
    /// or the one `edited` gives for it, by its place. Refused while a check of the review fails,
    /// when HEAD moved or the working tree changed since the review, and while a file outside the
    /// data is changed ([`crate::Mine::outside`]).
    Commit {
        per_library: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        edited: Vec<(usize, String)>,
    },
    /// ATL-59.12: Find over the whole library: the C of every function of `library` searched for
    /// `text` ([`crate::FindAsk`]), the C read already reused and the rest read by a decompiler of
    /// its own. Nothing of the project changes, and finishing it keeps the revision: its matches
    /// are then [`crate::Atlas::library_find`]'s answer. It runs beside any other job.
    Find { library: String, text: String },
}

impl Job {
    /// Every kind of job, by [`Job::kind`]: what a recording answers one of each.
    pub const KINDS: [&'static str; 8] = [
        "add_firmware",
        "add_title",
        "measure",
        "regenerate",
        "review",
        "review_changes",
        "commit",
        "find",
    ];

    pub fn kind(&self) -> &'static str {
        match self {
            Job::AddFirmware { .. } => "add_firmware",
            Job::AddTitle { .. } => "add_title",
            Job::Measure { .. } => "measure",
            Job::Regenerate => "regenerate",
            Job::Review { .. } => "review",
            Job::ReviewChanges => "review_changes",
            Job::Commit { .. } => "commit",
            Job::Find { .. } => "find",
        }
    }

    /// In words, as a progress dialog heads it.
    pub fn words(&self) -> String {
        match self {
            Job::AddFirmware {
                dump,
                platform,
                firmware,
            } => format!("adding {platform} {firmware} from {dump} to the store"),
            Job::AddTitle { dir, id: Some(id) } => format!("adding {dir} to the store as {id}"),
            Job::AddTitle { dir, id: None } => format!("adding {dir} to the store"),
            Job::Measure {
                library,
                firmware,
                platform,
            } => {
                let on = platform
                    .as_deref()
                    .filter(|p| *p != "ps4")
                    .map_or_else(String::new, |p| format!(" on {p}"));
                match firmware {
                    Some(fw) => format!("measuring {library}{on} at firmware {fw}"),
                    None => format!("measuring {library}{on}"),
                }
            }
            Job::Regenerate => "regenerating measured/".into(),
            Job::Review { pr } => format!("reviewing the pull request {pr}"),
            Job::ReviewChanges => "reviewing what you changed".into(),
            Job::Commit {
                per_library: false, ..
            } => "committing what you changed".into(),
            Job::Commit { .. } => "committing what you changed, one commit per library".into(),
            Job::Find { library, text } => format!("finding {text:?} in the C of {library}"),
        }
    }
}

/// A job asked for, against the revision it was made at, as a command is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartJob {
    pub against: Revision,
    pub job: Job,
}

/// A job started, by its number in the project open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct JobId(pub u64);

/// Where a job is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum JobState {
    Running,
    /// Done: what finishing it applies.
    Succeeded {
        message: String,
    },
    /// Stopped by what it ran into; finishing it changes nothing.
    Failed {
        why: String,
    },
    /// Cancelled; finishing it changes nothing.
    Cancelled,
}

impl JobState {
    pub fn ended(&self) -> bool {
        !matches!(self, JobState::Running)
    }
}

/// What a job has done so far: its lines, as atlas-cli prints them, and how far it is where that
/// is known (`done` of `total` files).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobProgress {
    pub job: Job,
    pub lines: Vec<String>,
    pub done: u32,
    pub total: Option<u32>,
    pub state: JobState,
}

/// A running job, as its starter watches it: read without asking the project, so it never waits
/// behind a query.
pub trait JobWatch: Send + Sync {
    fn progress(&self) -> JobProgress;
    /// Ask it to stop. It is [`JobState::Cancelled`] from then on, and what it made is never
    /// applied; the work it is in the middle of may run on until its next step, unseen.
    fn cancel(&self);
    /// Whether a review still running has read its entries, so it can be opened before its checks
    /// end ([`crate::Atlas::open_review`], atl-107.65).
    fn listed(&self) -> bool {
        false
    }
}

/// A job started: its number, and its watch.
#[derive(Clone)]
pub struct Started {
    pub id: JobId,
    pub watch: Arc<dyn JobWatch>,
}

impl std::fmt::Debug for Started {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Started").field("id", &self.id).finish()
    }
}

/// An action a note of the project offers: the note it is beside (its index in
/// [`crate::Project::notes`]), its button's title and the job it starts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteAction {
    pub note: usize,
    pub title: String,
    pub job: Job,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_serialises_by_its_kind_and_every_kind_is_listed() {
        let jobs = [
            Job::AddFirmware {
                dump: "d".into(),
                platform: "ps4".into(),
                firmware: "11.00".into(),
            },
            Job::AddTitle {
                dir: "t".into(),
                id: None,
            },
            Job::Measure {
                library: "libSceTiny".into(),
                firmware: None,
                platform: None,
            },
            Job::Regenerate,
            Job::Review { pr: "7".into() },
            Job::ReviewChanges,
            Job::Commit {
                per_library: true,
                edited: vec![(0, "data: x".into())],
            },
            Job::Find {
                library: "libSceTiny".into(),
                text: "x".into(),
            },
        ];
        for j in &jobs {
            let v = serde_json::to_value(j).expect("serialises");
            assert_eq!(v["job"], j.kind());
            assert!(Job::KINDS.contains(&j.kind()));
        }
        assert_eq!(jobs.len(), Job::KINDS.len());
        // Control: a job of a kind atlas-api does not know is refused.
        assert!(serde_json::from_value::<Job>(serde_json::json!({"job": "format_disk"})).is_err());
    }

    #[test]
    fn only_a_running_job_has_not_ended() {
        assert!(!JobState::Running.ended());
        assert!(JobState::Cancelled.ended());
        // Control: a failure has ended too.
        assert!(JobState::Failed { why: "x".into() }.ended());
    }
}

/// ATL-59.26, ATL-66.2 (board `ProjectDialogs`, "Read from the dump"): what a firmware dump says of
/// itself, read before anything is copied, as the add-firmware job reads it: the platform its
/// images are laid out for, the firmware a row of the firmware table states for what they carry
/// (`None`: no row does, and the person says which), how many files of it would be copied and their
/// bytes, and what is worth saying of it (images that do not read, words no row states).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DumpRead {
    /// The dump's directory, as asked.
    pub dump: String,
    pub platform: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub firmware: Option<String>,
    pub files: u64,
    pub bytes: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}
