// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The identity kind's files of one platform (ATL-100.5, decision-31 point 1 as revised, layout
//! (e); decision-28's names): every image of the platform's firmware in the store read
//! ([`super::read`], in parallel), their classes made ([`super::classes`]), and written as
//! atlas-format's `identity` writes them, at the `identity` kind's digest:
//!
//! - `identity/classes.json`, every class once;
//! - `<library>/identity.json` for each library measured from an image (the image its `kernel.json`
//!   was read from), the same record in each where two libraries are measured from one image;
//! - `images/<image>/identity.json` for every other image, its directory named by
//!   atlas-format's `image_kernel::dir_names` (decision-28 point 1).
//!
//! An image laid out for the other platform (decision-28 point 3) and a file that is no Sony image
//! are each said in a note and read into no class. Every image's name in the files is its
//! directory's name, one each. Refused where an image of the platform does not read.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use atlas_format::identity::{self as model, ClassCounts, ClassList, Identity, Owner};
use atlas_format::layout::Family;
use atlas_image::sce::{self, Platform, SceImage};

use super::{classes, ImageCode};

/// What each image's record was made by.
pub const TASK: &str = "ATL-100.5";

/// What every listed function of an image's file was found by: the floor's constants named.
pub fn method() -> String {
    format!(
        "Every .eh_frame extent of every image of the platform's firmware, the PLT left out, \
         decoded straight through (iced-x86), each near branch's displacement and each \
         rip-relative disp32 masked and an inside target kept as its offset: the functions of one \
         masked shape, at least {} bytes and {} instructions (MIN_BYTES, MIN_INSTRUCTIONS), two \
         or more of them one an export, are a class; a function of one is listed with the \
         class's id and, where it is not identical to the class's first member (the export first \
         by image and address), its level and the references that keep it from the level above. \
         The level: identical when every outside reference names the same thing (the same \
         address in one image; across images the same import by NID and library, an export of the \
         same NIDs, a read-only string of the same text, an unexported function of one settled \
         class, refined until no class splits, at most {} rounds), same-references when every \
         import and export named is the same, same-instructions else. A function that is one jmp \
         is listed with where it goes, whatever its length. Shorter functions are counted by \
         length.",
        model::MIN_BYTES,
        model::MIN_INSTRUCTIONS,
        classes::MAX_ROUNDS
    )
}

/// What every listed function's level assumes.
pub const ASSUMES: &str = "An .eh_frame extent is one function. Two functions of one masked shape \
     whose outside references name the same things are the same code: what a reference names is \
     what the image's own tables say (its PLT and GOT, its exports, its .eh_frame starts, its \
     read-only strings). A datum is never the same across images. A class still splitting after \
     the bound is not settled, and what it decides is at most same-references.";

/// What the class file was made by.
pub fn classes_method() -> String {
    format!(
        "Every class of the same code of the platform's firmware images, each once: its first \
         member, the export first by image and address, and every other member by its level \
         against it. {}",
        method()
    )
}

/// The files of one platform, each by its path below the platform's root with `/`, and what was
/// seen and not read.
#[derive(Debug, Clone, Default)]
pub struct Made {
    /// Each file's text: `identity/classes.json`, `<library>/identity.json`,
    /// `images/<image>/identity.json`.
    pub files: BTreeMap<String, String>,
    /// An image laid out for another platform, or a file that is no Sony image.
    pub notes: Vec<String>,
    /// How many images were read into the classes.
    pub images: usize,
}

/// The class file's path below a platform's root.
pub fn classes_rel() -> String {
    format!("{}/{}.json", model::DIR, model::CLASSES_FILE)
}

/// The library's file's path below a platform's root.
pub fn library_rel(library: &str) -> String {
    format!("{library}/{}.json", model::KIND)
}

/// The image's file's path below a platform's root, `dir` its directory's name.
pub fn image_rel(dir: &str) -> String {
    format!(
        "{}/{dir}/{}.json",
        atlas_format::image_kernel::DIR,
        model::KIND
    )
}

/// One file of the firmware read: its image's code and its file's sha256, or why it is not read.
enum Read {
    Code(Box<ImageCode>, String),
    Note(String),
}

fn read_one(path: &Path, name: &str, platform: Platform) -> Result<Read, String> {
    let at = |e: String| format!("{}: {e}", path.display());
    let bytes = std::fs::read(path).map_err(|e| at(e.to_string()))?;
    let sha256 = atlas_shared::sha256(&bytes);
    let parsed = sce::unwrap_self(bytes.clone())
        .and_then(|elf| SceImage::parse(&elf).map_err(|e| e.to_string()));
    match parsed {
        Err(why) => return Ok(Read::Note(format!("{name} is no Sony image ({why})"))),
        Ok(image) if image.platform != platform => {
            return Ok(Read::Note(format!(
                "{name} is laid out for {}; not read as {}'s (decision-28 point 3)",
                image.platform.name(),
                platform.name()
            )))
        }
        Ok(_) => {}
    }
    let code = super::read(name, bytes).map_err(at)?;
    Ok(Read::Code(Box::new(code), sha256))
}

/// The identity kind's files of `platform`'s firmware `firmware` (its name, as the class file
/// records it), whose images are `paths` below the directory `dir` (every file of the firmware's
/// directory in the store, by its path there with `/`); `libraries` the libraries measured from an
/// image, by its path. Each file at the `identity` kind's digest.
pub fn platform(
    dir: &Path,
    paths: &[String],
    platform: Platform,
    firmware: &str,
    libraries: &BTreeMap<String, BTreeSet<String>>,
) -> Result<Made, String> {
    let names = atlas_format::image_kernel::dir_names(paths);
    let next = AtomicUsize::new(0);
    let done: Mutex<Vec<(usize, Result<Read, String>)>> = Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get());
    std::thread::scope(|scope| {
        for _ in 0..workers.min(paths.len().max(1)) {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(path) = paths.get(i) else { break };
                let got = read_one(&dir.join(path), &names[path], platform);
                done.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push((i, got));
            });
        }
    });
    let mut done = done.into_inner().unwrap_or_else(|e| e.into_inner());
    done.sort_by_key(|(i, _)| *i);
    let mut made = Made::default();
    let mut images: Vec<ImageCode> = Vec::new();
    let mut sha256s: Vec<String> = Vec::new();
    let mut of: Vec<&String> = Vec::new();
    for (i, got) in done {
        match got? {
            Read::Code(code, sha256) => {
                images.push(*code);
                sha256s.push(sha256);
                of.push(&paths[i]);
            }
            Read::Note(note) => made.notes.push(note),
        }
    }
    let unread: Vec<&String> = libraries.keys().filter(|p| !of.contains(p)).collect();
    if let Some(p) = unread.first() {
        return Err(format!(
            "{p}: a library is measured from it, and it is not read as {}'s image",
            platform.name()
        ));
    }
    let digest = crate::digests::kind_digest(Family::Library, model::KIND);
    let c = classes::classes(&images);
    let method = method();
    for (i, image) in images.iter().enumerate() {
        let mut record = Identity {
            image: image.name.clone(),
            sha256: sha256s[i].clone(),
            method: method.clone(),
            assumes: ASSUMES.to_string(),
            task: TASK.to_string(),
            counts: c.counts(i).ok_or("an image read has counts")?,
            functions: c.listed(i),
            rest: Default::default(),
        };
        record.sort();
        let value = record.to_value()?;
        match libraries.get(of[i]) {
            Some(libs) => {
                for library in libs {
                    let text = model::render(Owner::Library(library), &value, &digest)?;
                    made.files.insert(library_rel(library), text);
                }
            }
            None => {
                let text = model::render(Owner::Image(&image.name), &value, &digest)?;
                made.files.insert(image_rel(&image.name), text);
            }
        }
    }
    let mut list = ClassList {
        platform: platform.name().to_string(),
        firmware: firmware.to_string(),
        method: classes_method(),
        assumes: ASSUMES.to_string(),
        task: TASK.to_string(),
        counts: ClassCounts {
            images: images.len() as u64,
            classes: 0,
            members: 0,
        },
        classes: c.class_list(),
        rest: Default::default(),
    };
    list.sort();
    let text = model::render(Owner::Platform(platform.name()), &list.to_value()?, &digest)?;
    made.files.insert(classes_rel(), text);
    made.images = images.len();
    Ok(made)
}
