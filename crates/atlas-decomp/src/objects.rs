// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The data objects an image exports or imports, named for decomp (ATL-16). An exported object is
//! an entry of the SCE symbol table that is no function and lies in a data segment of the image;
//! an imported one is an import whose relocations fill only data words (the GOT slot a load reads
//! it through), which [`atlas_image::ghidra_image::BinaryImage::data_imports`] already lays at a
//! synthetic address. Each is named as a function is, by its NID: a person's name in names/ first,
//! then ps4libdoc's, which hashes to it, else the NID itself, which claims nothing.
//!
//! ⚠ This lives here and not in atlas-image, whose sources the measuring digest hashes whole: what
//! the decompiler is told is a reading aid and decides no number of `measured/`.

use std::collections::BTreeMap;

use atlas_choices::annotations::Global;
use atlas_image::image::Image;
use atlas_image::sce::SceImage;

use crate::c::Said;
use crate::ghidra_facts::{global_commands, Facts};

/// A data object the image exports: its address, its size by the symbol table (0 where it does
/// not say), and every NID exported there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exported {
    pub address: u64,
    pub size: u64,
    pub nids: Vec<String>,
}

/// Every data object the image `elf` (`image` read from it) exports, by address: an export that
/// is no function (`STT_FUNC`) and lies in a segment that is not executable, which leaves out a
/// thread-local's offset. Empty where the SCE tables do not read.
pub fn exported(elf: &[u8], image: &Image) -> Vec<Exported> {
    let Ok(sce) = SceImage::parse(elf) else {
        return Vec::new();
    };
    let data = |at: u64| {
        image
            .module()
            .segments
            .iter()
            .any(|s| !s.executable && s.contains(at))
    };
    let mut by: BTreeMap<u64, Exported> = BTreeMap::new();
    for e in sce
        .exports
        .iter()
        .filter(|e| !e.is_function && data(e.address))
    {
        let o = by.entry(e.address).or_insert_with(|| Exported {
            address: e.address,
            size: 0,
            nids: Vec::new(),
        });
        o.size = o.size.max(e.size);
        if !o.nids.contains(&e.nid) {
            o.nids.push(e.nid.clone());
        }
    }
    by.into_values()
        .map(|mut o| {
            o.nids.sort();
            o
        })
        .collect()
}

/// Where an object's name comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameFrom {
    /// A person's, in names/: the file it is in.
    Names(String),
    /// The named list's (ps4libdoc's, ps5rs's), which hashes to the NID (decision-8).
    Known(&'static str),
    /// None is known: the NID itself.
    Nid,
}

/// One object decomp is told of, and the C marks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Object {
    /// An export's address, or an import's synthetic address in the XML.
    pub address: u64,
    /// In bytes, where the image's table says.
    pub size: Option<u64>,
    pub nid: String,
    /// An import of another library's, not an export of this image.
    pub imported: bool,
    /// The library an import is imported from, where the image names one.
    pub imported_from: Option<String>,
    /// An import's data words in the image, which its relocations fill with its address (the GOT
    /// slot a load reads it through); empty for an export.
    pub words: Vec<u64>,
    /// As the C prints it: the name, or the NID made an identifier.
    pub name: String,
    /// A person's type for it, as names/ spells types.
    pub ty: Option<String>,
    pub from: NameFrom,
}

impl Object {
    /// What its name rests on, as the C marks it.
    pub fn said(&self) -> Said {
        let what = match (self.imported, &self.imported_from) {
            (true, Some(l)) => format!("an object imported from {l}"),
            (true, None) => "an imported object".to_string(),
            (false, _) => "an object this image exports".to_string(),
        };
        match &self.from {
            NameFrom::Names(path) => Said::Object {
                named: true,
                words: format!(
                    "{what}, NID {}: named by a person in {path}, which wins over ps4libdoc's",
                    self.nid
                ),
            },
            NameFrom::Known(list) => Said::Object {
                named: true,
                words: format!(
                    "{what}, NID {}: {list}'s name, which hashes to it (decision-8)",
                    self.nid
                ),
            },
            NameFrom::Nid => Said::Object {
                named: false,
                words: format!("{what}, NID {}: no name is known, so its NID", self.nid),
            },
        }
    }
}

/// `name` as decomp parses an identifier: every other character `_`, and `_` before a digit.
pub fn identifier(name: &str) -> String {
    crate::decomp::identifier(name)
}

/// The commands that give decomp each exported object of `objects` (an import is laid by the XML's
/// data imports, [`imported_type`] typing it), and a line for each not sent: one a person's global
/// of annotations/ covers, whose layout wins (decision-38), one of no size and no type, or one
/// whose type decomp cannot take.
pub fn commands(
    objects: &[Object],
    person: &[Global],
    facts: &Facts,
) -> (Vec<String>, Vec<String>) {
    let (mut out, mut notes) = (Vec::new(), Vec::new());
    for o in objects.iter().filter(|o| !o.imported) {
        let size = o.size.filter(|s| *s > 0);
        let end = o.address.saturating_add(size.unwrap_or(1));
        if let Some(g) = person
            .iter()
            .find(|g| g.at < end && o.address < g.at.saturating_add(g.size))
        {
            notes.push(format!(
                "not applied: the exported object {} at {:#x}: a person's {} of annotations/ \
                 covers it",
                o.name, o.address, g.name
            ));
            continue;
        }
        match object_command(o, size, facts) {
            Ok(c) => out.push(c),
            Err(why) => notes.push(format!(
                "not applied: the exported object {}: {why}",
                o.name
            )),
        }
    }
    for o in objects.iter().filter(|o| o.imported) {
        if let Some(c) = imported_type(o, facts) {
            out.push(c);
        }
    }
    (out, notes)
}

/// `map addr` of an exported object: of a person's type, else `xunknownN` of its size, else bytes.
fn object_command(o: &Object, size: Option<u64>, facts: &Facts) -> Result<String, String> {
    let scalar = |ty: Option<String>, size: u64| Global::scalar(&o.name, o.address, size, ty);
    if let Some(ty) = &o.ty {
        let size = size
            .or_else(|| atlas_shared::types::type_size(ty, &BTreeMap::new()))
            .unwrap_or(0);
        if let Ok(mut c) = global_commands(&scalar(Some(ty.clone()), size), facts) {
            return Ok(c.remove(0));
        }
    }
    match size {
        Some(1 | 2 | 4 | 8) => {
            global_commands(&scalar(None, size.unwrap_or(8)), facts).map(|mut c| c.remove(0))
        }
        Some(n) => Ok(format!(
            "map addr r{:#x} xunknown1 {}[{n}]",
            o.address, o.name
        )),
        None => Err("the symbol table gives it no size, and nobody a type".into()),
    }
}

/// `map addr` of an import a person typed, at its synthetic address; `None` for an untyped one,
/// which the XML's data imports lay as a word of no known type.
fn imported_type(o: &Object, facts: &Facts) -> Option<String> {
    let ty = o.ty.as_ref()?;
    let size = atlas_shared::types::type_size(ty, &BTreeMap::new())?;
    let g = Global::scalar(&o.name, o.address, size, Some(ty.clone()));
    global_commands(&g, facts).ok().map(|mut c| c.remove(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(size: Option<u64>, ty: Option<&str>) -> Object {
        Object {
            address: 0x61410,
            size,
            nid: "f7uOxY9mM1U".into(),
            imported: false,
            imported_from: None,
            words: Vec::new(),
            name: "__stack_chk_guard".into(),
            ty: ty.map(str::to_string),
            from: NameFrom::Known("ps4libdoc"),
        }
    }

    /// An export is mapped at its address as a word of its size, a person's type over it, and
    /// bytes where its size is no word. The controls: a person's global over it, and an object of
    /// no size, are not sent, each said why.
    #[test]
    fn an_exported_object_is_mapped_at_its_address() {
        let f = Facts::default();
        let (c, n) = commands(&[object(Some(8), None)], &[], &f);
        assert_eq!(
            vec!["map addr r0x61410 xunknown8 __stack_chk_guard".to_string()],
            c,
            "{n:?}"
        );
        let (c, _) = commands(&[object(Some(8), Some("uint64_t"))], &[], &f);
        assert_eq!(1, c.len());
        assert!(c[0].starts_with("map addr r0x61410 ") && c[0].ends_with("__stack_chk_guard"));
        assert_ne!("map addr r0x61410 xunknown8 __stack_chk_guard", c[0]);
        let (c, _) = commands(&[object(Some(16), None)], &[], &f);
        assert_eq!(vec!["map addr r0x61410 xunknown1 __stack_chk_guard[16]"], c);
        let person = Global {
            name: "TinyState".into(),
            structure: "TinyState".into(),
            at: 0x613f0,
            size: 40,
            fields: Vec::new(),
            scalar: false,
            ty: None,
            count: 1,
        };
        let (c, n) = commands(&[object(Some(8), None)], &[person], &f);
        assert!(c.is_empty());
        assert!(n[0].contains("TinyState"), "{n:?}");
        let (c, n) = commands(&[object(None, None)], &[], &f);
        assert!(c.is_empty());
        assert!(n[0].contains("no size"), "{n:?}");
    }

    /// A person's name is said to be a person's; the controls: ps4libdoc's and the NID are not.
    #[test]
    fn an_objects_name_says_where_it_came_from() {
        let mut o = object(Some(8), None);
        o.from = NameFrom::Names("names/libkernel.yaml".into());
        assert!(o
            .said()
            .words()
            .contains("by a person in names/libkernel.yaml"));
        for (list, other) in [("ps4libdoc", "ps5rs"), ("ps5rs", "ps4libdoc")] {
            o.from = NameFrom::Known(list);
            let said = o.said();
            assert!(said.words().contains(&format!("{list}'s name")));
            assert!(!said.words().contains(other));
        }
        o.from = NameFrom::Nid;
        assert!(o.said().words().contains("no name is known"));
        assert_eq!('○', o.said().mark());
    }
}
