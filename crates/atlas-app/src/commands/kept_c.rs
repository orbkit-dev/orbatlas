// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-84: a caller's C kept on the person's machine across runs, since a caller corpus image's
//! code changes seldom and decompiling it takes seconds. One file per function,
//! `<dir>/<image sha256>/<address>.json`, in the app's cache (`~/.cache/orbatlas-c`), never in a
//! project, orbdata or a repository: it holds a title's or Sony's code, read from the person's
//! own store, and stays local.
//!
//! An entry is keyed by the image's sha256 and the function's address, and holds the digest of
//! the code that made it ([`Kept::digest`]: atlas-decomp's sources, atlas-app's code.rs, the
//! decompiler's pinned path) and what decomp was told of the image when it was made (`told`,
//! the code view's digest of the image's XML, the facts the libraries' names, prototypes, types
//! and constant sets give it, and its annotations). An entry of another code digest is never
//! read; one told otherwise than the image is now is shown as stale while it is decompiled again
//! ([`crate::code::Code`]). A file that does not read is ignored and said once
//! ([`Kept::said`]). Each entry is written when it is made, and whatever was not written is
//! written again when the app closes.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use atlas_decomp::c::Pseudo;
use serde::{Deserialize, Serialize};

/// The first field of every entry; a change to what an entry holds changes it.
pub const SCHEMA: &str = "orbatlas-kept-c/1";

/// The directory under the home where callers' C is kept.
pub const CACHE: &str = ".cache/orbatlas-c";

/// One entry as its file holds it.
#[derive(Serialize, Deserialize)]
struct File {
    schema: String,
    /// [`Kept::digest`] of the code that made it.
    decomp: String,
    image_sha256: String,
    address: u64,
    /// What decomp was told of the image ([`crate::code`]'s `told`).
    told: u64,
    /// Where the image lay and what the file was when it was made, so it is found again without
    /// hashing the image ([`Kept::get_at`]).
    #[serde(default)]
    place: Option<Place>,
    c: Pseudo,
}

/// Where an image of a caller corpus lies, as the code names it, and what its file is now: its
/// size and when it was last written. A kept C is shown at once by it, before the image is read
/// and hashed; that one is still the same image is then checked by its sha256
/// ([`crate::code::Code::kept_current`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub library: String,
    pub platform: String,
    pub size: u64,
    pub modified_ns: u128,
}

impl Place {
    /// The place of `library` (`corpus:<id>/<image>`) of `platform`, its file at `path`, as the
    /// file is now; `None` where it cannot be read.
    pub fn of(path: &Path, library: &str, platform: &str) -> Option<Place> {
        let m = std::fs::metadata(path).ok()?;
        let modified = m
            .modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?;
        Some(Place {
            library: library.to_string(),
            platform: platform.to_string(),
            size: m.len(),
            modified_ns: modified.as_nanos(),
        })
    }
}

struct Entry {
    told: u64,
    place: Option<Place>,
    c: Arc<Pseudo>,
    written: bool,
}

/// The callers' C kept, read at start from `dir`.
#[derive(Default)]
pub struct Kept {
    dir: Option<PathBuf>,
    digest: String,
    entries: BTreeMap<(String, u64), Entry>,
    said: Option<String>,
    dropped: usize,
}

/// The digest of the code that makes a C from decomp's answer: atlas-decomp's sources, this
/// crate's code.rs (which shapes it), and the decompiler's path, which names its pinned commit
/// (`~/.cache/ps4-abi-ghidra/<commit>`).
pub fn digest(decompiler: &Path) -> String {
    let material = format!(
        "{}\n{}\n{}",
        atlas_decomp::code_digest(),
        atlas_shared::sha256(include_bytes!("../code.rs")),
        decompiler.display()
    );
    atlas_shared::sha256(material.as_bytes())
}

fn file_of(dir: &Path, sha256: &str, address: u64) -> PathBuf {
    dir.join(sha256).join(format!("{address:016x}.json"))
}

impl Kept {
    /// Nothing kept, nothing written: a project opened with no cache.
    pub fn none() -> Kept {
        Kept::default()
    }

    /// Every entry `dir` holds whose code digest is `digest`; the others dropped, a file that
    /// does not read ignored and counted in [`Self::said`]. Never fails: a missing directory
    /// holds nothing.
    pub fn load(dir: &Path, digest: &str) -> Kept {
        let mut kept = Kept::default();
        kept.dir = Some(dir.to_path_buf());
        kept.digest = digest.to_string();
        let Ok(images) = std::fs::read_dir(dir) else {
            return kept;
        };
        let (mut bad, mut first) = (0usize, None::<String>);
        for image in images.flatten() {
            let Ok(files) = std::fs::read_dir(image.path()) else {
                continue;
            };
            for file in files.flatten() {
                let path = file.path();
                if path.extension().is_none_or(|e| e != "json") {
                    continue;
                }
                let read = std::fs::read(&path)
                    .map_err(|e| e.to_string())
                    .and_then(|b| serde_json::from_slice::<File>(&b).map_err(|e| e.to_string()))
                    .and_then(|f| {
                        if f.schema != SCHEMA {
                            Err(format!("schema {}, not {SCHEMA}", f.schema))
                        } else if file_of(dir, &f.image_sha256, f.address) != path {
                            Err("its image and address are not its name".into())
                        } else {
                            Ok(f)
                        }
                    });
                match read {
                    Ok(f) if f.decomp != kept.digest => kept.dropped += 1,
                    Ok(f) => {
                        kept.entries.insert(
                            (f.image_sha256, f.address),
                            Entry {
                                told: f.told,
                                place: f.place,
                                c: Arc::new(f.c),
                                written: true,
                            },
                        );
                    }
                    Err(e) => {
                        bad += 1;
                        first.get_or_insert_with(|| format!("{}: {e}", path.display()));
                    }
                }
            }
        }
        if let Some(first) = first {
            kept.said = Some(format!(
                "{bad} file(s) of the callers' C kept in {} do not read and were ignored; the \
                 C is decompiled again when asked ({first})",
                dir.display()
            ));
        }
        kept
    }

    /// What reading the cache found wrong, said once: the files ignored.
    pub fn said(&self) -> Option<&str> {
        self.said.as_deref()
    }

    /// How many entries were kept by other code, so never read.
    pub fn dropped(&self) -> usize {
        self.dropped
    }

    /// How many entries are kept.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The C kept of the function at `address` of the image `sha256`, and what decomp was told
    /// of the image when it was made.
    pub fn get(&self, sha256: &str, address: u64) -> Option<(u64, Arc<Pseudo>)> {
        self.entries
            .get(&(sha256.to_string(), address))
            .map(|e| (e.told, Arc::clone(&e.c)))
    }

    /// Where the image of the entry for `address` of `sha256` lay when it was kept.
    pub fn place(&self, sha256: &str, address: u64) -> Option<Place> {
        self.entries
            .get(&(sha256.to_string(), address))
            .and_then(|e| e.place.clone())
    }

    /// The C kept of the function at `address` of the image at `place`, found without the
    /// image's sha256, and that sha256 as it was then.
    pub fn get_at(&self, place: &Place, address: u64) -> Option<(String, Arc<Pseudo>)> {
        self.entries
            .iter()
            .find(|((_, a), e)| *a == address && e.place.as_ref() == Some(place))
            .map(|((sha, _), e)| (sha.clone(), Arc::clone(&e.c)))
    }

    /// `c` kept for the function at `address` of the image `sha256`, decomp told `told`, and
    /// written at once (again at close where that fails).
    pub fn put(
        &mut self,
        sha256: &str,
        address: u64,
        told: u64,
        place: Option<Place>,
        c: Arc<Pseudo>,
    ) {
        let key = (sha256.to_string(), address);
        self.entries.insert(
            key.clone(),
            Entry {
                told,
                place,
                c,
                written: false,
            },
        );
        self.write(&key);
    }

    /// Every entry not written yet written: what closing the app does.
    pub fn flush(&mut self) {
        let unwritten: Vec<(String, u64)> = self
            .entries
            .iter()
            .filter(|(_, e)| !e.written)
            .map(|(k, _)| k.clone())
            .collect();
        for key in unwritten {
            self.write(&key);
        }
    }

    fn write(&mut self, key: &(String, u64)) {
        let Some(dir) = self.dir.clone() else {
            return;
        };
        let Some(entry) = self.entries.get_mut(key) else {
            return;
        };
        let file = File {
            schema: SCHEMA.into(),
            decomp: self.digest.clone(),
            image_sha256: key.0.clone(),
            address: key.1,
            told: entry.told,
            place: entry.place.clone(),
            c: (*entry.c).clone(),
        };
        let path = file_of(&dir, &key.0, key.1);
        let done = (|| -> Result<(), String> {
            let text = serde_json::to_vec(&file).map_err(|e| e.to_string())?;
            let parent = path.parent().ok_or("no directory")?;
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            // Whole or not at all: a crash while writing leaves the entry before, or none.
            let partial = path.with_extension(format!("json.{}", std::process::id()));
            std::fs::write(&partial, text).map_err(|e| e.to_string())?;
            std::fs::rename(&partial, &path).map_err(|e| e.to_string())
        })();
        entry.written = done.is_ok();
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        self.flush();
    }
}
