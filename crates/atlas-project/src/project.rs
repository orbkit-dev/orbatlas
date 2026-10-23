//! The project file, `orbatlas.toml` at a data repository's root (docs/project-file.md): which
//! directory holds which data, what the store must hold, and the orbatlas version and pins the
//! data was made with (ps4-abi decision-42). Opening one refuses a file that is not exactly this
//! format; checking one says every way the repository, the store and the running tool disagree
//! with it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::locate::Locator;
use crate::store::is_group;
use crate::{io, is_hex, Error, Result};

/// The project file's name, at the data repository's root.
pub const PROJECT_FILE: &str = "orbatlas.toml";
/// The one format this orbatlas reads and writes.
pub const FORMAT: u32 = 1;

/// The project file as it is written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectFile {
    pub format: u32,
    /// The orbatlas the data was made with.
    pub orbatlas: Tool,
    pub data: Data,
    #[serde(default)]
    pub store: Needs,
    /// The inputs other than the store the data was made with, by name.
    #[serde(default)]
    pub pins: BTreeMap<String, Pin>,
}

/// An orbatlas: its commit and the digest of its measuring code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tool {
    /// 40 lower-case hex: the commit, recorded as provenance.
    pub commit: String,
    /// 64 lower-case hex: the digest of the measuring code, which decides whether this orbatlas
    /// reproduces the measurements.
    pub measuring_digest: String,
}

/// Each data directory, relative to the project's root.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Data {
    pub measured: String,
    pub external: String,
    pub names: String,
    pub annotations: String,
    pub sets: String,
    pub hardware: String,
}

impl Default for Data {
    fn default() -> Self {
        Data {
            measured: "measured".into(),
            external: "external".into(),
            names: "names".into(),
            annotations: "annotations".into(),
            sets: "sets".into(),
            hardware: "hardware".into(),
        }
    }
}

impl Data {
    /// Each role and its directory, in the file's order.
    pub fn roles(&self) -> [(&'static str, &str); 6] {
        [
            ("measured", &self.measured),
            ("external", &self.external),
            ("names", &self.names),
            ("annotations", &self.annotations),
            ("sets", &self.sets),
            ("hardware", &self.hardware),
        ]
    }
}

/// What the store must hold for the data to be made again: store groups, `ps4/firmware/11.00`,
/// `ps4/callers/npxs`, `hardware`. The store's path is the person's and is not here.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Needs {
    /// Notes returned when a firmware dump was added, by store group (ATL-71).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub notes: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub needs: Vec<String>,
}

/// One pinned input: where it comes from and what fixes it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pin {
    pub source: String,
    /// 40 lower-case hex.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// 64 lower-case hex, of `file`'s bytes when a file is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// A file in the project that records the commits, one per something (ps4libdoc's per firmware).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commits: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A way the repository, the store or the running orbatlas disagrees with the project file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Finding {
    /// The running orbatlas measures with other code than the data was made with.
    Digest { recorded: String, running: String },
    /// A data directory the file names is not there.
    MissingDirectory { role: String, path: PathBuf },
    /// A pin's `commits` file is not there.
    MissingPinFile { pin: String, path: PathBuf },
    /// The project needs a store and none is located.
    NoStore(String),
    /// The store lacks a group the project needs.
    StoreLacks { group: String, store: PathBuf },
    /// The store and its manifest disagree.
    StoreFault(String),
}

impl std::fmt::Display for Finding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Finding::Digest { recorded, running } => write!(
                f,
                "the data was made with measuring digest {recorded}, and this orbatlas's is \
                 {running}: use that orbatlas, or regenerate measured/ and record this one"
            ),
            Finding::MissingDirectory { role, path } => {
                write!(f, "{role}: {} is not a directory", path.display())
            }
            Finding::MissingPinFile { pin, path } => {
                write!(f, "pin {pin}: {} is not a file", path.display())
            }
            Finding::NoStore(why) => write!(f, "{why}"),
            Finding::StoreLacks { group, store } => {
                write!(f, "the store {} has no {group}", store.display())
            }
            Finding::StoreFault(fault) => write!(f, "the store: {fault}"),
        }
    }
}

/// Whether `p` stays inside the project: relative, and nothing but names.
fn is_inside(p: &str) -> bool {
    !p.is_empty()
        && !p.contains('\\')
        && Path::new(p)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

fn is_pin_name(n: &str) -> bool {
    !n.is_empty()
        && n.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl ProjectFile {
    /// A new project's file: the conventional directories, no needs, no pins.
    pub fn new(tool: Tool) -> ProjectFile {
        ProjectFile {
            format: FORMAT,
            orbatlas: tool,
            data: Data::default(),
            store: Needs::default(),
            pins: BTreeMap::new(),
        }
    }

    /// Parse and validate the text of a project file; `path` names it in errors.
    pub fn parse(path: &Path, text: &str) -> Result<ProjectFile> {
        let file: ProjectFile =
            toml::from_str(text).map_err(|e| Error(format!("{}: {e}", path.display())))?;
        let problems = file.problems();
        if problems.is_empty() {
            Ok(file)
        } else {
            Err(Error(format!(
                "{}: {}",
                path.display(),
                problems.join("; ")
            )))
        }
    }

    /// Every way this file breaks the format that parsing alone does not catch.
    pub fn problems(&self) -> Vec<String> {
        let mut p = Vec::new();
        if self.format != FORMAT {
            p.push(format!(
                "format {} is not {FORMAT}, the one this orbatlas reads",
                self.format
            ));
        }
        if !is_hex(&self.orbatlas.commit, 40) {
            p.push("orbatlas.commit is not 40 lower-case hex digits".into());
        }
        if !is_hex(&self.orbatlas.measuring_digest, 64) {
            p.push("orbatlas.measuring_digest is not 64 lower-case hex digits".into());
        }
        let mut dirs = BTreeSet::new();
        for (role, dir) in self.data.roles() {
            if !is_inside(dir) {
                p.push(format!(
                    "data.{role} = {dir:?} is not a relative path inside the project"
                ));
            } else if !dirs.insert(dir) {
                p.push(format!("data.{role} = {dir:?} is named twice"));
            }
        }
        let mut needs = BTreeSet::new();
        for need in &self.store.needs {
            if !is_group(need) {
                p.push(format!(
                    "store.needs: {need:?} is not <platform>/firmware/<fw>, \
                     <platform>/callers/<id> or hardware"
                ));
            } else if !needs.insert(need) {
                p.push(format!("store.needs: {need:?} is given twice"));
            }
        }
        for group in self.store.notes.keys() {
            if !is_group(group) || !group.contains("/firmware/") {
                p.push(format!(
                    "store.notes: {group:?} is not <platform>/firmware/<fw>"
                ));
            }
        }
        for (name, pin) in &self.pins {
            let at = format!("pins.{name}");
            if !is_pin_name(name) {
                p.push(format!(
                    "{at}: a pin's name is lower-case letters, digits and -"
                ));
            }
            if pin.source.is_empty() {
                p.push(format!("{at}.source is empty"));
            }
            if pin.commit.as_ref().is_some_and(|c| !is_hex(c, 40)) {
                p.push(format!("{at}.commit is not 40 lower-case hex digits"));
            }
            if pin.sha256.as_ref().is_some_and(|s| !is_hex(s, 64)) {
                p.push(format!("{at}.sha256 is not 64 lower-case hex digits"));
            }
            if pin.commits.as_ref().is_some_and(|c| !is_inside(c)) {
                p.push(format!(
                    "{at}.commits is not a relative path inside the project"
                ));
            }
            if pin.commit.is_none() && pin.sha256.is_none() && pin.commits.is_none() {
                p.push(format!(
                    "{at} pins nothing: it needs a commit, a sha256 or a commits file"
                ));
            }
        }
        p
    }

    /// The file's text, as [`Project::save`] writes it.
    pub fn to_toml(&self) -> Result<String> {
        let body = toml::to_string(self).map_err(|e| Error(e.to_string()))?;
        Ok(format!(
            "# The orbatlas project file (docs/project-file.md in orbatlas).\n\n{body}"
        ))
    }
}

/// A data repository opened as a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub root: PathBuf,
    pub file: ProjectFile,
}

impl Project {
    /// The project whose file is at `root`.
    pub fn open(root: &Path) -> Result<Project> {
        let path = root.join(PROJECT_FILE);
        let text = std::fs::read_to_string(&path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Error(format!(
                    "{} is not a project: it has no {PROJECT_FILE}",
                    root.display()
                ))
            } else {
                io(&path)(e)
            }
        })?;
        Ok(Project {
            root: root.to_path_buf(),
            file: ProjectFile::parse(&path, &text)?,
        })
    }

    /// Make `root` a project made with `tool`: write its file and each data directory that is not
    /// there yet. What is there already is kept, so an existing data tree can be made a project; a
    /// project file already there is refused, never overwritten.
    pub fn create(root: &Path, tool: Tool) -> Result<Project> {
        let path = root.join(PROJECT_FILE);
        if path.exists() {
            return Err(Error(format!("{} is a project already", root.display())));
        }
        let project = Project {
            root: root.to_path_buf(),
            file: ProjectFile::new(tool),
        };
        let problems = project.file.problems();
        if !problems.is_empty() {
            return Err(Error(problems.join("; ")));
        }
        for (_, dir) in project.file.data.roles() {
            let dir = root.join(dir);
            std::fs::create_dir_all(&dir).map_err(io(&dir))?;
        }
        project.save()?;
        Ok(project)
    }

    /// Write the project file, after validating it.
    pub fn save(&self) -> Result<()> {
        let problems = self.file.problems();
        if !problems.is_empty() {
            return Err(Error(problems.join("; ")));
        }
        let path = self.root.join(PROJECT_FILE);
        std::fs::write(&path, self.file.to_toml()?).map_err(io(&path))
    }

    /// A data directory by role (`measured`, `names`, …), or `None` for a role that is not one.
    pub fn dir(&self, role: &str) -> Option<PathBuf> {
        self.file
            .data
            .roles()
            .into_iter()
            .find(|(r, _)| *r == role)
            .map(|(_, d)| self.root.join(d))
    }

    /// Every way the repository, the store `locator` finds and `running` disagree with the file.
    /// Empty means the data can be made again here. The commit is provenance and is not compared;
    /// the measuring digest is. The store is located and verified only when the file needs one.
    pub fn check(&self, running: &Tool, locator: &Locator) -> Vec<Finding> {
        let mut found = Vec::new();
        if running.measuring_digest != self.file.orbatlas.measuring_digest {
            found.push(Finding::Digest {
                recorded: self.file.orbatlas.measuring_digest.clone(),
                running: running.measuring_digest.clone(),
            });
        }
        for (role, dir) in self.file.data.roles() {
            let path = self.root.join(dir);
            // ATL-13: no annotations/ is no annotations, as a library without a names file has
            // none; only something there that is not a directory is a finding.
            let optional = role == "annotations" && !path.exists();
            if !path.is_dir() && !optional {
                found.push(Finding::MissingDirectory {
                    role: role.into(),
                    path,
                });
            }
        }
        for (name, pin) in &self.file.pins {
            if let Some(c) = &pin.commits {
                let path = self.root.join(c);
                if !path.is_file() {
                    found.push(Finding::MissingPinFile {
                        pin: name.clone(),
                        path,
                    });
                }
            }
        }
        if self.file.store.needs.is_empty() {
            return found;
        }
        let store = match locator.locate() {
            Ok(s) => s,
            Err(e) => {
                found.push(Finding::NoStore(e.0));
                return found;
            }
        };
        match store.groups() {
            Ok(groups) => {
                for need in &self.file.store.needs {
                    if !groups.iter().any(|g| &g.group == need) {
                        found.push(Finding::StoreLacks {
                            group: need.clone(),
                            store: store.root.clone(),
                        });
                    }
                }
            }
            Err(e) => {
                found.push(Finding::StoreFault(e.0));
                return found;
            }
        }
        match store.verify() {
            Ok((_, faults)) => found.extend(faults.into_iter().map(Finding::StoreFault)),
            Err(e) => found.push(Finding::StoreFault(e.0)),
        }
        found
    }
}
