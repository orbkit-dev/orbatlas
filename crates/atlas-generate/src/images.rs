// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A library shipped as more than one image (ABI-149): libSceGnmDriverForNeoMode.sprx exports the
//! libraries libSceGnmDriver.sprx does, by the same NIDs. The header speaks for the base image; each
//! other image is measured beside it on every regeneration, and every fact compared, and recorded in
//! the base file under `other_images`. ⚠ A difference is recorded as one and never merged into the
//! base image's facts.
//!
//! Both sides are measured from the callee alone, with no caller corpus: what callers show is a fact
//! about the callers and the NID, not about either image, so it is not what differs between them.
//!
//! An other image has a [`Role`] (ABI-154): a variant, loaded in place of the base image in some
//! mode (the Neo driver), or a system image, loaded only by a system process (libkernel_sys.sprx).
//! What only a system image exports is declared in a header of its own
//! ([`crate::roots::system_image`]).
//!
//! This is the generator's side: what a measured file records of its other images, read. Measuring
//! and recording them is the ingest's (atlas-measure).

use serde_json::Value;

/// What an other image is to a program (ABI-154), which decides where a function only it exports is
/// declared. Stated by whoever runs the ingest (`--other-image`, `--system-image`), like the
/// firmware, and recorded with the image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Loaded in place of the base image in some mode: what only it exports is declared in the base
    /// image's header, saying so.
    Variant,
    /// Loaded only by a system process, or a process given root: what only it exports is declared
    /// in a header of its own, [`crate::roots::system_header`], which no program includes by default.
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
    /// Each fact the other image measured otherwise, as [`atlas_choices::facts::differences`] words it.
    Differs(Vec<String>),
    /// The base image exports the function, or accessed the layout, and this one does not.
    Absent,
}

/// What each other image shows of `record` (a function's or a layout's), in the order of their
/// names; empty for a library of one image. A record only another image has is `Differs` nowhere:
/// [`only_in`] says so.
pub fn verdicts(record: &Value) -> Vec<(String, Verdict)> {
    record["other_images"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(image, v)| {
            let verdict = if v["exported"] == false || v["accessed"] == false {
                Verdict::Absent
            } else if v["equal"] == true {
                Verdict::Same
            } else {
                Verdict::Differs(
                    v["differs"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect(),
                )
            };
            (image.clone(), verdict)
        })
        .collect()
}

/// The image a record comes from when the base image lacks it.
pub fn only_in(record: &Value) -> Option<&str> {
    record["only_in"].as_str()
}

/// The role `measured` records for its other image `image`; a variant where none is recorded.
pub fn role(measured: &Value, image: &str) -> Role {
    measured["other_images"][image]["role"]
        .as_str()
        .and_then(Role::of)
        .unwrap_or(Role::Variant)
}
