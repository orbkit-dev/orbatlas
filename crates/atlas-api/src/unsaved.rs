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
                .find(|g| g.library == f.library && g.file == f.file)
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

#[cfg(test)]
mod tests {
    use super::*;

    fn file(library: &str, parts: &[&str]) -> UnsavedFile {
        UnsavedFile {
            library: library.into(),
            file: "names".into(),
            parts: parts.iter().map(|p| p.to_string()).collect(),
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
