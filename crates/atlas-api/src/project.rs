//! ATL-2.7: a project (a data directory: orbdata, or a directory made for one), the store it reads
//! the console's images from and the firmware it reads them at; the launcher's view of it; and the
//! pages of a function, its manual page and the FreeBSD page matched for it.

use serde::{Deserialize, Serialize};

use crate::{Applied, Atlas, Choice, FunctionId, NoteAction, PageId, Refusal, Revision};

/// A group of the store: a firmware's modules, a caller corpus, the captures.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoreGroup {
    /// `ps4/firmware/11.00`, `ps4/callers/npxs`, `hardware`.
    pub group: String,
    pub files: u64,
    pub bytes: u64,
}

/// The store a project reads the console's images from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Store {
    pub root: String,
    pub groups: Vec<StoreGroup>,
}

impl Store {
    /// The firmwares it holds a dump of, as `(platform, firmware)`.
    pub fn firmwares(&self) -> Vec<(String, String)> {
        self.groups
            .iter()
            .filter_map(|g| {
                let (platform, rest) = g.group.split_once('/')?;
                Some((platform.into(), rest.strip_prefix("firmware/")?.into()))
            })
            .collect()
    }
}

/// A library of the project: whether it has a names file. How far it is named is its
/// [`LibraryProgress`], a query of its own ([`Atlas::progress`], ATL-31).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProjectLibrary {
    pub library: String,
    pub named: bool,
}

/// One library's progress as the site's index shows it: its rows and their mean percentage.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LibraryProgress {
    pub library: String,
    pub entries: u32,
    pub mean_percent: f32,
}

/// The project's progress (ATL-31), computed from the names as they are now, unsaved edits
/// included. Computing a library takes seconds, so it is computed apart from the queries: a
/// library still `computing` shows the progress it had before, if it had one, until it is done,
/// and the progress is asked again at the same revision until nothing is computing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProjectProgress {
    /// Every library measured, by name.
    pub libraries: Vec<LibraryProgress>,
    /// The libraries whose progress at this revision is not computed yet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub computing: Vec<String>,
    /// What the generator refused to compute, a library's name first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// An open project, as the launcher shows it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    /// The data directory.
    pub root: String,
    /// The store it reads, where one is set.
    pub store: Option<Store>,
    pub platform: String,
    /// The firmware its images are read at, where one is picked.
    pub firmware: Option<String>,
    /// The firmwares it may be read at: the store's.
    pub firmwares: Vec<Choice>,
    pub libraries: Vec<ProjectLibrary>,
    /// The sets of functions it names.
    pub sets: Vec<String>,
    /// What opening it noticed (ATL-13): where the data, the store and this orbatlas disagree
    /// with the project file. Shown in the window, never a refusal.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    /// What a note offers to set it right (ATL-12): the digest note's Regenerate.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<NoteAction>,
    /// The libraries the store's images export at the project's reference firmware that have no
    /// measured/ file yet: each can be measured (ATL-12).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unmeasured: Vec<String>,
}

/// A change of the project's settings: where its store is, which firmware it reads.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "change", rename_all = "snake_case")]
pub enum ProjectChange {
    Store { path: String },
    Firmware { platform: String, firmware: String },
}

/// What opens and makes projects: asked before there is an [`Atlas`].
pub trait Projects {
    /// The project at `root`, or why it is none.
    fn open(&mut self, root: &str) -> Result<Box<dyn Atlas>, Refusal>;
    /// A new project at `root`, an empty data directory; one that is a project already is
    /// refused.
    fn create(&mut self, root: &str) -> Result<Box<dyn Atlas>, Refusal>;
}

/// The pages of a function: its manual page (written from names/ by the pinned mandoc) and the
/// FreeBSD page matched for it, where each is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FunctionPages {
    pub function: FunctionId,
    pub manual: Option<PageId>,
    pub freebsd: Option<PageId>,
}

/// A settings change made against a revision, as a command is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Configure {
    pub against: Revision,
    pub change: ProjectChange,
}

/// The answer to [`Configure`]: as a command's.
pub type Configured = Result<Applied, Refusal>;
