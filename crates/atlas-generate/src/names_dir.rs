// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! names/ as the generator reads it (ATL-17): the directory, and the files a session holds edited,
//! each as the text its save would write. An edited file is read in place of the one on disk, by
//! the same reader, so what is generated from it is what the same command generates after the save.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Map, Value};

use atlas_choices::names;

/// Each edited names file by its library, as the text its save would write.
pub type Edited = BTreeMap<String, String>;

/// names/: a directory, and the files edited in place of those in it.
#[derive(Clone, Copy, Debug)]
pub struct NamesDir<'a> {
    pub dir: &'a Path,
    pub edited: Option<&'a Edited>,
}

impl<'a> From<&'a Path> for NamesDir<'a> {
    fn from(dir: &'a Path) -> NamesDir<'a> {
        NamesDir { dir, edited: None }
    }
}

impl<'a> From<&'a std::path::PathBuf> for NamesDir<'a> {
    fn from(dir: &'a std::path::PathBuf) -> NamesDir<'a> {
        NamesDir {
            dir: dir.as_path(),
            edited: None,
        }
    }
}

impl<'a> NamesDir<'a> {
    /// `dir`, with `edited` read in place of its files.
    pub fn with(dir: &'a Path, edited: &'a Edited) -> NamesDir<'a> {
        NamesDir {
            dir,
            edited: Some(edited),
        }
    }

    fn edit(&self, library: &str) -> Option<&'a str> {
        self.edited?.get(library).map(String::as_str)
    }

    /// Whether `library` has a names file: on disk, or edited.
    pub fn has(&self, library: &str) -> bool {
        self.edit(library).is_some() || self.dir.join(format!("{library}.yaml")).is_file()
    }

    /// The libraries with a names file, sorted: the directory's, and those edited.
    pub fn libraries(&self) -> Vec<String> {
        let mut out: std::collections::BTreeSet<String> = std::fs::read_dir(self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                name.strip_suffix(".yaml").map(str::to_string)
            })
            .collect();
        out.extend(self.edited.into_iter().flat_map(|e| e.keys().cloned()));
        out.into_iter().collect()
    }

    /// `library`'s names file as text, edited or on disk; `None` where it has none.
    pub fn text(&self, library: &str) -> Result<Option<String>, String> {
        if let Some(text) = self.edit(library) {
            return Ok(Some(text.to_string()));
        }
        let path = self.dir.join(format!("{library}.yaml"));
        match std::fs::read_to_string(&path) {
            Ok(text) => Ok(Some(text)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    /// `library`'s names document, read by `names::read`, an error prefixed by `shown`; `None`
    /// where it has no file.
    pub fn read(&self, library: &str, shown: &str) -> Result<Option<Map<String, Value>>, String> {
        match self.text(library)? {
            Some(text) => parsed(text).map(Some).map_err(|e| format!("{shown}{e}")),
            None => Ok(None),
        }
    }
}

/// How many texts [`parsed`] keeps what it made of.
const PARSED: usize = 64;

/// What `names::read` makes of `text`: read once for the same text (ATL-38), so that a save or a
/// preview that reads every names file reads again only those that changed.
fn parsed(text: String) -> Result<Map<String, Value>, String> {
    use std::sync::{Arc, Mutex};
    type Kept = Vec<(String, Arc<Map<String, Value>>)>;
    static KEPT: Mutex<Kept> = Mutex::new(Vec::new());
    let lock = || KEPT.lock().unwrap_or_else(|e| e.into_inner());
    {
        let mut kept = lock();
        if let Some(i) = kept.iter().position(|(t, _)| *t == text) {
            let hit = kept.remove(i);
            let doc = hit.1.as_ref().clone();
            kept.push(hit);
            return Ok(doc);
        }
    }
    let doc = names::read(&text).map_err(|e| e.to_string())?;
    let mut kept = lock();
    if kept.len() == PARSED {
        kept.remove(0);
    }
    kept.push((text, Arc::new(doc.clone())));
    Ok(doc)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An edited file is read in place of the one on disk, and a library edited with no file on
    /// disk has one; the control, the same directory with nothing edited, reads the disk's.
    #[test]
    fn an_edited_file_is_read_in_place_of_the_disk() {
        let dir = std::env::temp_dir().join(format!("atlas-names-dir-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a directory");
        std::fs::write(dir.join("libA.yaml"), "on disk").expect("written");
        let mut edited = Edited::new();
        edited.insert("libA".into(), "edited".into());
        edited.insert("libB".into(), "new".into());
        let with = NamesDir::with(&dir, &edited);
        assert_eq!(with.text("libA").expect("reads").as_deref(), Some("edited"));
        assert_eq!(with.libraries(), vec!["libA".to_string(), "libB".into()]);
        assert!(with.has("libB"));
        let plain = NamesDir::from(dir.as_path());
        assert_eq!(
            plain.text("libA").expect("reads").as_deref(),
            Some("on disk")
        );
        assert_eq!(plain.libraries(), vec!["libA".to_string()]);
        assert!(!plain.has("libB"));
        assert_eq!(plain.text("libB").expect("reads"), None);
        std::fs::remove_dir_all(&dir).ok();
    }
}
