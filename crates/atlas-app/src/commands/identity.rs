// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `identity` (ATL-100.5, decision-31): the identity kind's files of a platform read and listed,
//! read only. With no subject, every class of the class file, a line each: its id, its first
//! member and how many members it holds at each level. With `--library` or `--image`, every
//! function its file lists: its start, its NIDs, its class's first member and its level against
//! it, the references that keep it from the level above, or where it jumps. With `--class`, the
//! class's members by level. The files are held to the validator, to one another, before anything
//! is listed. 0 listed, 1 a file does not read or is refused.

use std::path::{Path, PathBuf};

use atlas_format::identity::{self as model, ClassList, Identity, Member, Target};

use super::Io;

/// What `identity` is asked.
#[derive(Debug, Clone, Default)]
pub struct Listing {
    /// measured/, `measured` unless given.
    pub measured: Option<PathBuf>,
    /// The platform, PS4 unless given.
    pub platform: Option<String>,
    pub library: Option<String>,
    /// An image no library reads, by its directory's name below `images/`.
    pub image: Option<String>,
    pub class: Option<u64>,
}

/// A member as a line says it: its image, its start, and its NIDs where it is exported.
fn member(m: &Member) -> String {
    let nids = &m.nids;
    if nids.is_empty() {
        format!("{} {}", m.image, m.at)
    } else {
        format!("{} {} {}", m.image, m.at, nids.join(","))
    }
}

/// A target as a line says it.
fn target(t: &Target) -> String {
    match t {
        Target::Import { nid, library } => match library {
            Some(l) => format!("import {nid} of {l}"),
            None => format!("import {nid}"),
        },
        Target::Export { nids, address } => format!("export {} at {address}", nids.join(",")),
        Target::Function(a) => format!("function {a}"),
        Target::String(a) => format!("string {a}"),
        Target::Data(a) => format!("data {a}"),
    }
}

/// The lines of `listing` over the platform's root `root`.
fn lines(listing: &Listing, root: &Path) -> Result<Vec<String>, String> {
    let faults = atlas_format::validate::check_identity_root(root);
    if let Some(f) = faults.first() {
        return Err(format!(
            "{}: {} fault(s), the first {}: {}: {}",
            root.display(),
            faults.len(),
            f.at,
            f.code,
            f.message
        ));
    }
    let classes = model::read(&model::classes_file(root))?;
    let list = ClassList::of(&classes[model::KIND])?;
    let mut out = Vec::new();
    let file = match (&listing.library, &listing.image) {
        (Some(l), _) => Some(model::library_file(root, l)),
        (None, Some(i)) => Some(model::image_file(root, i)),
        (None, None) => None,
    };
    if let Some(path) = file {
        let doc = model::read(&path)?;
        let record = Identity::of(&doc[model::KIND])?;
        let c = &record.counts;
        out.push(format!(
            "{}: {} function(s), {} read, {} under the floor, {} listed",
            record.image, c.functions, c.read, c.short, c.listed
        ));
        for f in &record.functions {
            let mut line = format!(
                "{} {}",
                f.start,
                if f.exported.is_empty() {
                    "-".to_string()
                } else {
                    f.exported.join(",")
                }
            );
            if let Some(class) = f.class.and_then(|id| list.classes.get(id as usize)) {
                let level = f.level().map_or("", model::Level::word);
                if class.first.image == record.image && class.first.at == f.start {
                    line.push_str(&format!(
                        " class {}: its first member, {} member(s)",
                        class.id,
                        class.members().count()
                    ));
                } else {
                    line.push_str(&format!(
                        " class {}: {level} to {}",
                        class.id,
                        member(&class.first)
                    ));
                }
            }
            if let Some(j) = &f.jump_only {
                line.push_str(&format!(" only jumps to {}", target(j)));
            }
            out.push(line);
            for d in &f.differs {
                out.push(format!(
                    "  at +{}: {} here, {} there",
                    d.offset,
                    target(&d.here),
                    target(&d.there)
                ));
            }
        }
        return Ok(out);
    }
    if let Some(id) = listing.class {
        let class = list
            .classes
            .get(id as usize)
            .ok_or_else(|| format!("no class {id}: the class file holds {}", list.classes.len()))?;
        out.push(format!(
            "class {id}: {} distinct NID set(s)",
            class.nid_sets
        ));
        for (m, level) in class.members() {
            out.push(format!(
                "  {} {}",
                level.map_or("first", model::Level::word),
                member(m)
            ));
        }
        return Ok(out);
    }
    out.push(format!(
        "{} firmware {}: {} class(es) of {} member(s) in {} image(s)",
        list.platform, list.firmware, list.counts.classes, list.counts.members, list.counts.images
    ));
    for class in &list.classes {
        let at: Vec<String> = model::ALL_LEVELS
            .iter()
            .map(|l| format!("{} {}", class.at(*l).len(), l.word()))
            .collect();
        out.push(format!(
            "class {}: {}; {}",
            class.id,
            member(&class.first),
            at.join(", ")
        ));
    }
    Ok(out)
}

/// `identity`: 0 listed, 1 a file does not read or is refused.
pub fn identity(listing: &Listing, io: &mut Io<'_>) -> i32 {
    let measured = listing
        .measured
        .clone()
        .unwrap_or_else(|| PathBuf::from("measured"));
    let platform = listing
        .platform
        .clone()
        .unwrap_or_else(|| atlas_format::conventions::DEFAULT_PLATFORM.to_string());
    let root = atlas_format::layout::root(&measured, &platform);
    match lines(listing, &root) {
        Ok(lines) => {
            for line in lines {
                io.out(&line);
            }
            0
        }
        Err(e) => {
            io.err(&format!("FAILED  {e}"));
            1
        }
    }
}
