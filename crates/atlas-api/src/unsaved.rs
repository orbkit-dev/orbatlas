//! ATL-20: what the session holds that its files do not, by the library and the file it is of, so
//! a front end can ask before it quits or opens another project, and say what would be lost.

use serde::{Deserialize, Serialize};

/// Every file with unsaved edits; none where nothing is unsaved.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unsaved {
    pub files: Vec<UnsavedFile>,
}

/// One file with unsaved edits.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnsavedFile {
    pub library: String,
    /// `names` or `annotations`.
    pub file: String,
    /// Each part that differs from the file, as `<list> <id> <part>` (`functions <nid>
    /// params.0.name`), or a top-level key of the file alone.
    pub parts: Vec<String>,
    /// ATL-73: the platform whose names file it is, where it is not the session's: an entry taken
    /// there from this side (`names/<platform>/<library>.yaml`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
}

impl Unsaved {
    pub fn is_empty(&self) -> bool {
        self.files.iter().all(|f| f.parts.is_empty())
    }

    /// The parts changed across every file: what a dialog counts.
    pub fn edits(&self) -> usize {
        self.files.iter().map(|f| f.parts.len()).sum()
    }

    /// The libraries with edits, each once, in the order of the files.
    pub fn libraries(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for f in self.files.iter().filter(|f| !f.parts.is_empty()) {
            if !out.contains(&f.library) {
                out.push(f.library.clone());
            }
        }
        out
    }

    /// The parts of each library, counted.
    pub fn by_library(&self) -> Vec<(String, usize)> {
        self.libraries()
            .into_iter()
            .map(|l| {
                let n = self
                    .files
                    .iter()
                    .filter(|f| f.library == l)
                    .map(|f| f.parts.len())
                    .sum();
                (l, n)
            })
            .collect()
    }

    /// `other`'s files merged in: a file both have holds the parts of either, each once.
    pub fn merge(&mut self, other: &Unsaved) {
        for f in &other.files {
            match self
                .files
                .iter_mut()
                .find(|g| g.library == f.library && g.file == f.file && g.platform == f.platform)
            {
                Some(g) => {
                    for p in &f.parts {
                        if !g.parts.contains(p) {
                            g.parts.push(p.clone());
                        }
                    }
                }
                None => self.files.push(f.clone()),
            }
        }
    }
}

/// What a save did (ATL-62, docs/ui/redesign.md 12.9, board `Saving`): it writes every file whose
/// check passes, and names each file it refused with why and where that is fixed.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveReport {
    /// Each edit the save took up, the last first, as [`crate::History::undo`] listed them before
    /// it: whether the files it changed were written.
    pub edits: Vec<SavedEdit>,
    /// Each file the save did not write.
    pub refused: Vec<FileRefused>,
}

impl SaveReport {
    /// The edits written.
    pub fn saved(&self) -> usize {
        self.edits.iter().filter(|e| e.saved).count()
    }
}

/// The submission Save outcome. Rollback is complete only after preflight refused,
/// nothing was written, and the submission's single edit was undone and forgotten.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubmissionSave {
    pub save: SaveReport,
    pub rolled_back: bool,
    pub written: Vec<String>,
    pub not_written: Vec<String>,
}

/// An edit a save took up.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedEdit {
    /// What it did, as [`crate::History::undo`] says it.
    pub said: String,
    /// The library it changed.
    pub library: String,
    /// Whether every file it changed was written. One that was not is still unsaved, in the
    /// history in its order.
    pub saved: bool,
}

/// A file a save did not write, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileRefused {
    pub library: String,
    /// `names` or `annotations`, as [`UnsavedFile::file`].
    pub file: String,
    /// ATL-73: the platform whose file it is, where it is not the session's, as
    /// [`UnsavedFile::platform`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
    /// Where it is, as the save names it.
    pub path: String,
    /// The save's own words.
    pub why: String,
    /// Changed on disk since it was read: written only once the person confirms it.
    pub changed_on_disk: bool,
    /// Each contradiction check found in it, with where it is fixed.
    pub faults: Vec<SaveFault>,
    /// The edit that last changed what it was refused for, by its place in
    /// [`crate::History::undo`] after the save (0: the one Undo takes back next); `None` where no
    /// edit since the last save changed it.
    pub edit: Option<usize>,
}

/// A fault a save was refused for (a contradiction, or a part not given yet), and the step it is
/// fixed at.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveFault {
    /// The function whose entry holds it, where one does.
    pub function: Option<crate::FunctionId>,
    /// That function's name as its entry writes it, where one does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Its step's kind (`arity`, `param`) and an argument's position (from 0).
    pub step: Option<String>,
    pub position: Option<usize>,
    /// check's code (`fewer-than-the-floor`) and its own words.
    pub code: String,
    pub message: String,
    /// It says only that a part is not given yet, its step not done (`missing-returns`), not that
    /// what is given contradicts the measurement (atlas-choices' `not_given_yet`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unfinished: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(library: &str, parts: &[&str]) -> UnsavedFile {
        UnsavedFile {
            library: library.into(),
            file: "names".into(),
            parts: parts.iter().map(|p| p.to_string()).collect(),
            platform: None,
        }
    }

    #[test]
    fn merged_files_hold_each_part_once_and_count_it_once() {
        let mut a = Unsaved {
            files: vec![file("libA", &["functions x function"])],
        };
        let b = Unsaved {
            files: vec![
                file("libA", &["functions x function", "functions x doc"]),
                file("libB", &["functions y returns"]),
            ],
        };
        a.merge(&b);
        assert_eq!(a.edits(), 3);
        assert_eq!(a.libraries(), vec!["libA", "libB"]);
        assert_eq!(
            a.by_library(),
            vec![("libA".to_string(), 2), ("libB".to_string(), 1)]
        );
        // Control: nothing merged into nothing is empty, and a file of no part counts none.
        let mut none = Unsaved::default();
        none.merge(&Unsaved {
            files: vec![file("libC", &[])],
        });
        assert!(none.is_empty());
        assert!(none.libraries().is_empty());
        assert!(!a.is_empty());
    }
}
