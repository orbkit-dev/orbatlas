// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Every import of one image with its call sites counted by class (ATL-88.11, the plan's K2c), as
//! atlas-image's call sites find them.

use std::collections::{BTreeMap, BTreeSet};

use atlas_image::callsites::{self, Class};

/// One import and its sites, by class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportUse {
    pub nid: String,
    pub library: Option<String>,
    pub module: Option<String>,
    pub call: u64,
    pub tail: u64,
    pub indirect: u64,
    pub refs: u64,
}

/// Every import of `image`, with its sites counted by class, sorted by (library, NID), each once:
/// two imports of one NID and library are summed, an import with no site is listed with zeros.
pub fn imports(image: &callsites::Image<'_>) -> Vec<ImportUse> {
    let all: BTreeSet<usize> = (0..image.imports.len()).collect();
    count(image, &image.sites(&all))
}

/// [`imports`] counted from `sites`, every site of every import of `image` (one decode of the image
/// for this and the watched calls).
pub fn count(image: &callsites::Image<'_>, sites: &[callsites::Site]) -> Vec<ImportUse> {
    let mut by: BTreeMap<(Option<String>, String), ImportUse> = BTreeMap::new();
    for i in &image.imports {
        by.entry((i.library.clone(), i.nid.clone()))
            .or_insert_with(|| ImportUse {
                nid: i.nid.clone(),
                library: i.library.clone(),
                module: i.module.clone(),
                call: 0,
                tail: 0,
                indirect: 0,
                refs: 0,
            });
    }
    for site in sites {
        let i = &image.imports[site.import];
        let Some(u) = by.get_mut(&(i.library.clone(), i.nid.clone())) else {
            continue;
        };
        match site.class {
            Class::Call => u.call += 1,
            Class::Tail => u.tail += 1,
            Class::Indirect => u.indirect += 1,
            Class::Ref => u.refs += 1,
        }
    }
    by.into_values().collect()
}
