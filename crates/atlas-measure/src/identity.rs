// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Functions identified by their code across images (decision-31; ATL-100, the plan's stage A):
//! which known function a function of an image is, as the same code as an export of some image of
//! the platform. [`body`] reads each function's body (ATL-100.2), [`classes`] puts every body of a
//! platform's images in its class of the same code (ATL-100.4), and [`file`] makes the identity
//! kind's files of a platform from the store's images of its firmware (ATL-100.5). Relations
//! between functions only: no byte, instruction or fingerprint of an image leaves memory (the
//! plan's section 6). The `identity` digest group (build.rs).

pub mod body;
pub mod classes;
pub mod file;

use std::collections::BTreeMap;

use atlas_image::callsites;
use atlas_image::image::Image;
use atlas_image::sce::{self, Platform, SceImage};

pub use body::{Body, NotRead, Reference, Target, MIN_BYTES, MIN_INSTRUCTIONS};
pub use classes::{classes, Classes};

/// One image's code as the classes read it: its function exports, the body of every function
/// `.eh_frame` bounds, and what could not be read.
#[derive(Debug, Clone)]
pub struct ImageCode {
    /// The image's name, as the caller gives it (decision-28 names an image by its file name).
    pub name: String,
    pub platform: Platform,
    /// Every function export by address, each `(nid, library)`, sorted.
    pub exports: BTreeMap<u64, Vec<(String, String)>>,
    /// How many extents `.eh_frame` lists.
    pub functions: usize,
    /// The body of each extent that reads, by its start.
    pub bodies: BTreeMap<u64, Body>,
    /// Each extent that gives no body, by its start, and why.
    pub not_read: BTreeMap<u64, NotRead>,
    /// Every function export at an address no extent starts at (all of a Mono AOT image's,
    /// decision-31 point 10): it has no body, so it is in no class and the index has none of it.
    pub no_extent_exports: Vec<u64>,
}

/// The code of the image `raw` (a plain ELF, or a decrypted SELF) named `name`: every extent of
/// `.eh_frame_hdr` read into a [`Body`]. Refused where the image does not read; an image without
/// `.eh_frame_hdr` reads with no function.
pub fn read(name: &str, raw: Vec<u8>) -> Result<ImageCode, String> {
    let elf = sce::unwrap_self(raw)?;
    let sce_image = SceImage::parse(&elf).map_err(|e| e.to_string())?;
    let extents = callsites::Image::parse(&elf)
        .map(|p| p.functions())
        .unwrap_or_default();
    let mut exports: BTreeMap<u64, Vec<(String, String)>> = BTreeMap::new();
    for e in sce_image.exports.iter().filter(|e| e.is_function) {
        exports
            .entry(e.address)
            .or_default()
            .push((e.nid.clone(), e.library.clone()));
    }
    for nids in exports.values_mut() {
        nids.sort();
        nids.dedup();
    }
    let image = Image::read(elf)?;
    let code = body::Code::new(&image);
    let (mut bodies, mut not_read) = (BTreeMap::new(), BTreeMap::new());
    for &(start, end) in &extents {
        match body::read(&code, start, end) {
            Ok(b) => {
                bodies.insert(start, b);
            }
            Err(why) => {
                not_read.insert(start, why);
            }
        }
    }
    let starts: std::collections::BTreeSet<u64> = extents.iter().map(|(s, _)| *s).collect();
    let no_extent_exports = exports
        .keys()
        .copied()
        .filter(|a| !starts.contains(a))
        .collect();
    Ok(ImageCode {
        name: name.to_string(),
        platform: sce_image.platform,
        exports,
        functions: extents.len(),
        bodies,
        not_read,
        no_extent_exports,
    })
}
