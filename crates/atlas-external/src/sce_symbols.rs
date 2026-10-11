// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! zecoxao/sce_symbols, a second list of names beside ps4libdoc's (decision-20): files of names,
//! one per line (`ps4_names.txt`, `ps5_names.txt`), and `aerolib.csv`, a NID and a name per line.
//! Read at run time from the pinned checkout the caller names ([`At`]), never transposed into
//! external/: it carries no licence, so nothing of it is kept but what a person takes into names/.
//!
//! ⚠ The NID a name is kept under is orbatlas's own hash of it (atlas-shared's [`nid`]), whatever a
//! file says: aerolib.csv's NID column is read only to count where it disagrees with the hash
//! ([`Read::listed_differs`]). A name is proposed for an export only where that hash is the export's
//! NID, so nothing a file says can name a function the hash does not.

use std::collections::BTreeMap;
use std::path::PathBuf;

use atlas_shared::nid;

/// Where the list was cloned from, as a proposal names it.
pub const SOURCE: &str = "https://github.com/zecoxao/sce_symbols";

/// The list's name, as a proposal's source says it.
pub const NAME: &str = "sce_symbols";

/// The pinned checkout, as the caller found it: pins.toml's `[sce-symbols]` and where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct At {
    /// The checkout (or, for a test, a directory of synthetic files).
    pub dir: PathBuf,
    /// The full 40-digit commit it is at.
    pub commit: String,
    /// The files read, in order: a NID named by two files is kept from the first.
    pub files: Vec<String>,
}

impl At {
    /// The first twelve characters of the commit.
    pub fn short(&self) -> &str {
        self.commit.get(..12).unwrap_or(&self.commit)
    }

    /// Every file read and hashed; an error where one is missing (the checkout was not fetched).
    pub fn read(&self) -> Result<List, String> {
        let mut list = List {
            commit: self.commit.clone(),
            names: BTreeMap::new(),
            read: Vec::new(),
        };
        for file in &self.files {
            let path = self.dir.join(file);
            let text = std::fs::read_to_string(&path)
                .map_err(|e| format!("{}: {e}; run `cargo xtask bootstrap`", path.display()))?;
            list.add(file, &text);
        }
        Ok(list)
    }
}

/// A name of the list, by the NID it hashes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    pub name: String,
    /// The first file that lists it.
    pub file: String,
}

/// What reading one file found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Read {
    pub file: String,
    /// Lines that are not empty.
    pub lines: usize,
    /// NIDs this file named first.
    pub kept: usize,
    /// aerolib.csv's lines whose NID is not the hash of their name: their name is kept under its
    /// hash, never under the NID listed.
    pub listed_differs: usize,
    /// Names that hash to a NID an earlier name of the list (another, or this file) holds already
    /// under a different spelling: never both.
    pub collisions: usize,
}

/// The list, read: every name by the NID orbatlas hashes it to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct List {
    /// The commit the files were read at.
    pub commit: String,
    names: BTreeMap<String, Named>,
    /// Each file, as reading it went.
    pub read: Vec<Read>,
}

impl List {
    /// The name that hashes to `id`, if the list has one. Checked again here: the map is only as
    /// good as the hash.
    pub fn name(&self, id: &str) -> Option<&Named> {
        self.names.get(id).filter(|n| nid(&n.name) == id)
    }

    /// How many NIDs it names.
    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// The first twelve characters of the commit.
    pub fn short(&self) -> &str {
        self.commit.get(..12).unwrap_or(&self.commit)
    }

    /// `text`, the file `file`, added: a line of `NID name` where the file is a `.csv`, else a
    /// name.
    fn add(&mut self, file: &str, text: &str) {
        let csv = file.ends_with(".csv");
        let mut read = Read {
            file: file.to_string(),
            ..Read::default()
        };
        for line in text.lines() {
            let line = line.trim_end_matches('\r');
            if line.trim().is_empty() {
                continue;
            }
            read.lines += 1;
            let (listed, name) = if csv {
                match line.split_once(' ') {
                    Some((id, name)) => (Some(id), name),
                    None => continue,
                }
            } else {
                (None, line.trim())
            };
            let id = nid(name);
            if listed.is_some_and(|l| l != id) {
                read.listed_differs += 1;
            }
            match self.names.get(&id) {
                Some(have) if have.name != name => read.collisions += 1,
                Some(_) => {}
                None => {
                    read.kept += 1;
                    self.names.insert(
                        id,
                        Named {
                            name: name.to_string(),
                            file: file.to_string(),
                        },
                    );
                }
            }
        }
        self.read.push(read);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(files: &[(&str, &str)]) -> List {
        let mut l = List {
            commit: "0".repeat(40),
            names: BTreeMap::new(),
            read: Vec::new(),
        };
        for (f, t) in files {
            l.add(f, t);
        }
        l
    }

    #[test]
    fn a_name_is_kept_under_its_own_hash() {
        let l = list(&[("a_names.txt", "sceAtlasInvented\n\nsceAtlasOther\n")]);
        assert_eq!(2, l.len());
        let n = l.name(&nid("sceAtlasInvented")).expect("named");
        assert_eq!(("sceAtlasInvented", "a_names.txt"), (&*n.name, &*n.file));
        assert_eq!(2, l.read[0].lines);
    }

    /// The control: a csv line whose NID is not its name's hash names nothing under the NID it
    /// lists; its name is kept under its hash, and the line is counted.
    #[test]
    fn control_a_listed_nid_that_is_not_the_hash_names_nothing() {
        let wrong = nid("sceAtlasSomethingElse");
        let l = list(&[(
            "pairs.csv",
            &format!(
                "{wrong} sceAtlasInvented\n{} sceAtlasOther\n",
                nid("sceAtlasOther")
            ),
        )]);
        assert_eq!(None, l.name(&wrong));
        assert!(l.name(&nid("sceAtlasInvented")).is_some());
        assert_eq!(1, l.read[0].listed_differs);
    }

    #[test]
    fn the_first_file_naming_a_nid_is_kept() {
        let l = list(&[
            ("a_names.txt", "sceAtlasInvented\n"),
            (
                "pairs.csv",
                &format!("{} sceAtlasInvented\n", nid("sceAtlasInvented")),
            ),
        ]);
        assert_eq!(
            "a_names.txt",
            l.name(&nid("sceAtlasInvented")).expect("n").file
        );
        assert_eq!((1, 0), (l.read[0].kept, l.read[0].collisions));
        assert_eq!((0, 0), (l.read[1].kept, l.read[1].collisions));
    }
}
