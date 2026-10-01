// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A library shipped as more than one image (ps4-abi ABI-149, ABI-154), as a measured file records
//! it: what an other image is to a program ([`Role`], [`role`]) and what it showed of a function or a
//! layout ([`verdicts`]). atlas-measure records them and atlas-generate declares
//! from them (decision-8); measuring and recording is atlas-measure's `images`.

use std::collections::BTreeMap;

use crate::measured;

/// What an other image is to a program (ps4-abi ABI-154), which decides where a function only it exports is
/// declared. Stated by whoever runs the ingest (`--other-image`, `--system-image`), like the
/// firmware, and recorded with the image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Loaded in place of the base image in some mode: what only it exports is declared in the base
    /// image's header, saying so.
    Variant,
    /// Loaded only by a system process, or a process given root: what only it exports is declared
    /// in a header of its own, atlas-generate's `roots::system_header`, which no program includes by default.
    System,
}

impl Role {
    pub fn word(self) -> &'static str {
        match self {
            Role::Variant => "variant",
            Role::System => "system",
        }
    }

    pub fn of(word: &str) -> Option<Role> {
        [Role::Variant, Role::System]
            .into_iter()
            .find(|r| r.word() == word)
    }
}

/// What one other image shows of a function or a layout, against the base image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Every fact both measured agrees.
    Same,
    /// Each fact the other image measured otherwise, as [`crate::facts::differences`] words it.
    Differs(Vec<String>),
    /// The base image exports the function, or accessed the layout, and this one does not.
    Absent,
}

/// What each other image shows of a function's or a layout's record, from its `other_images`, in
/// the order of their names; empty for a library of one image. A record only another image has is
/// `Differs` nowhere: its `only_in` says so.
pub fn verdicts(
    other_images: Option<&BTreeMap<String, measured::Verdict>>,
) -> Vec<(String, Verdict)> {
    other_images
        .into_iter()
        .flatten()
        .map(|(image, v)| {
            let verdict = if v.exported == Some(false) || v.accessed == Some(false) {
                Verdict::Absent
            } else if v.equal == Some(true) {
                Verdict::Same
            } else {
                Verdict::Differs(v.differs.clone().unwrap_or_default())
            };
            (image.clone(), verdict)
        })
        .collect()
}

/// The role a measured file records for an other image; a variant where none is recorded, or the
/// image is not one of the file's.
pub fn role(other: Option<&measured::OtherImage>) -> Role {
    other
        .and_then(|o| o.role.as_deref())
        .and_then(Role::of)
        .unwrap_or(Role::Variant)
}
