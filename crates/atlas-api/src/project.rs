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

/// One library's progress as the site's index shows it: its rows and their mean percentage, and
/// its functions by the queue's groups (ATL-55.10, board `Project`: ready, your move, later, not
/// yours), for a front end to word.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LibraryProgress {
    pub library: String,
    pub entries: u32,
    pub mean_percent: f32,
    /// Its functions, by the progress groups' ids (`ready`, `exhausted`, …), as the queue groups
    /// them; layouts are not counted.
    #[serde(default)]
    pub tally: crate::Tally,
}

/// A set of functions (the functions one application needs) and how far they are named
/// (ATL-55.10, board `Project`): its members by the progress groups of the libraries they are
/// in, and how many libraries those are.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SetProgress {
    pub set: String,
    pub tally: crate::Tally,
    pub libraries: u32,
    /// Why the set is not counted, where it does not resolve: shown in its row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<String>,
}

/// The project's progress (ATL-31), computed from the names as they are now, unsaved edits
/// included. Computing a library takes seconds, so it is computed apart from the queries: a
/// library still `computing` shows the progress it had before, if it had one, until it is done,
/// and the progress is asked again at the same revision until nothing is computing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProjectProgress {
    /// Every library measured, by name.
    pub libraries: Vec<LibraryProgress>,
    /// The libraries whose progress at this revision is not computed yet, and the sets not resolved
    /// yet (ATL-55.10), by name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub computing: Vec<String>,
    /// What the generator refused to compute, a library's name first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    /// Every set of the project, counted over the libraries computed (ATL-55.10).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sets: Vec<SetProgress>,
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
    /// ATL-66.5: every platform the project holds, its firmware fixed; `platform` and `firmware`
    /// above are the one the session is on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub platforms: Vec<crate::HeldPlatform>,
}

/// A change of the project's settings: where its store is, which firmware it reads. `Firmware` of a
/// platform the project does not hold yet joins it (ATL-66.5): the platform is held from then on
/// with that firmware, fixed; of one it holds, any other firmware is refused (11.7).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "change", rename_all = "snake_case")]
pub enum ProjectChange {
    Store { path: String },
    Firmware { platform: String, firmware: String },
}

/// A project to make (board `ProjectDialogs`): its directory, the store it reads, and the
/// firmware its names are for, which is fixed once it is made (docs/ui/redesign.md 11.7).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewProject {
    pub root: String,
    /// The store's directory, where one is given.
    pub store: Option<String>,
    pub platform: String,
    /// The firmware its names are for, one the store holds; where none is given, the store's
    /// first.
    pub firmware: Option<String>,
}

/// What a refusal of a firmware change says (docs/ui/redesign.md 11.7): the project's firmware
/// is fixed when it is made.
pub fn firmware_fixed(platform: &str, firmware: &str) -> String {
    format!(
        "the project's names are for {platform} {firmware}, fixed when it was made: another \
         firmware is only compared with"
    )
}

/// What opens and makes projects: asked before there is an [`Atlas`].
pub trait Projects {
    /// The project at `root`, or why it is none.
    fn open(&mut self, root: &str) -> Result<Box<dyn Atlas>, Refusal>;
    /// A new project, an empty data directory, reading the store given at the firmware given;
    /// one that is a project already is refused, and a store or a firmware that cannot be read
    /// is refused naming its field (`directory`, `store`, `firmware`).
    fn create(&mut self, new: &NewProject) -> Result<Box<dyn Atlas>, Refusal>;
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
