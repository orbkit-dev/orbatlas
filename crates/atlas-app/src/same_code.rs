// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-100.7 (decision-31 points 3 and 7): a function as the same code as a known one, read from
//! measured/'s identity kind (layout (e)) for the code view, the call's card and the facts.
//!
//! - **What is shown** ([`Read::same`]) is the exports of the platform's firmware in the function's
//!   class, each with its level against the function and, below identical, the references that
//!   keep it from the level above. What the files write is a member's level against its class's
//!   first member, so: a function that is not the first is shown the first, at its own level; one
//!   identical to the first, also each export of another image identical to the first (the same
//!   code is the same thing across images); the first itself, every other export, at its level
//!   and with its differences as that member's file writes them, here and there swapped.
//!   Differences between two other members are not written, and nothing derives them: what is
//!   not listed is counted (`more`). The class's distinct NID sets say when the match is
//!   ambiguous. A match never names the function (decision-31 point 3): nothing here proposes a
//!   name or makes an edit.
//! - **Across platforms** ([`code_there`]) the code of an export on two platforms is compared from
//!   both images when it is asked, never written (decision-31 point 7), as the identity kind
//!   compares two functions of one platform's images ([`atlas_format::identity::Target`]'s
//!   `names_the_same`, strings by their text), except that a function nothing exports is never
//!   shown the same across platforms: the classes of one platform say nothing of the other's.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use atlas_api::{CodeThere, FunctionId, SameAs, SameCode, SameDifference, SameLevel, SameTarget};
use atlas_format::identity::{self as model, ClassList, Identity, Level, Member, Target};

/// A name for a NID, where one is known: the library whose image exports it (where one is
/// measured from it) and the NID.
pub type NameOf<'a> = dyn FnMut(Option<&str>, &str) -> Option<String> + 'a;

/// What one platform's identity files say, read once each until a job or a selection.
#[derive(Default)]
struct Platform {
    /// The class file, or none where there is none or it does not read.
    classes: Option<Option<Arc<ClassList>>>,
    /// Each library's file, by the library.
    libraries: HashMap<String, Option<Arc<Identity>>>,
    /// Each image no library reads, its file, by the image's name.
    images: HashMap<String, Option<Arc<Identity>>>,
    /// Which library is measured from each image, by the image's name, as the libraries' files
    /// say: the one named as the image is, else the first.
    of_image: Option<Arc<BTreeMap<String, String>>>,
}

/// The identity files read, by platform root.
#[derive(Default)]
pub struct Read {
    platforms: HashMap<PathBuf, Platform>,
}

fn read(path: &Path) -> Option<Arc<Identity>> {
    let doc = model::read(path).ok()?;
    Identity::of(&doc[model::KIND]).ok().map(Arc::new)
}

impl Platform {
    fn classes(&mut self, root: &Path) -> Option<Arc<ClassList>> {
        self.classes
            .get_or_insert_with(|| {
                let doc = model::read(&model::classes_file(root)).ok()?;
                ClassList::of(&doc[model::KIND]).ok().map(Arc::new)
            })
            .clone()
    }

    fn library(&mut self, root: &Path, library: &str) -> Option<Arc<Identity>> {
        self.libraries
            .entry(library.to_string())
            .or_insert_with(|| read(&model::library_file(root, library)))
            .clone()
    }

    fn of_image(&mut self, root: &Path) -> Arc<BTreeMap<String, String>> {
        if let Some(m) = &self.of_image {
            return Arc::clone(m);
        }
        let mut out: BTreeMap<String, String> = BTreeMap::new();
        for library in atlas_format::layout::libraries(root) {
            let Some(file) = self.library(root, &library) else {
                continue;
            };
            let named = file
                .image
                .rsplit_once('.')
                .is_some_and(|(stem, _)| stem == library);
            if named || !out.contains_key(&file.image) {
                out.insert(file.image.clone(), library);
            }
        }
        let out = Arc::new(out);
        self.of_image = Some(Arc::clone(&out));
        out
    }

    /// The file of the image `image`: its library's, else its own below `images/`.
    fn image(&mut self, root: &Path, image: &str) -> Option<Arc<Identity>> {
        if let Some(library) = self.of_image(root).get(image) {
            return self.library(root, library);
        }
        self.images
            .entry(image.to_string())
            .or_insert_with(|| read(&model::image_file(root, image)))
            .clone()
    }
}

/// `fn_<hex>`'s start; none for an export's NID, whose start its measurement says.
pub fn unexported_start(function: &str) -> Option<u64> {
    function
        .strip_prefix("fn_")
        .and_then(|h| u64::from_str_radix(h, 16).ok())
}

/// The API's level of a measured one.
pub fn level(l: Level) -> SameLevel {
    match l {
        Level::Identical => SameLevel::Identical,
        Level::SameReferences => SameLevel::SameReferences,
        Level::SameInstructions => SameLevel::SameInstructions,
    }
}

/// A target in the API's words, nothing named yet ([`named`] names it).
pub fn target(t: &Target) -> SameTarget {
    match t {
        Target::Import { nid, library } => SameTarget::Import {
            name: None,
            nid: nid.clone(),
            library: library.clone(),
        },
        Target::Export { nids, address } => SameTarget::Export {
            name: None,
            nids: nids.clone(),
            address: address.0,
        },
        Target::Function(a) => SameTarget::Function { address: a.0 },
        Target::String(a) => SameTarget::String { address: a.0 },
        Target::Data(a) => SameTarget::Data { address: a.0 },
    }
}

/// `t` named where `name` knows its NID: an import by the library it is imported from, an
/// export by `library`, the library measured from the image it is a target of.
fn name_target(t: &mut SameTarget, library: Option<&str>, name: &mut NameOf) {
    match t {
        SameTarget::Import {
            nid,
            library: from,
            name: n,
        } => *n = name(from.as_deref(), nid),
        SameTarget::Export { nids, name: n, .. } => {
            *n = nids.iter().find_map(|x| name(library, x));
        }
        _ => {}
    }
}

/// Each NID of `differs` named where `name` knows it: here `library`'s, there `theirs`.
fn name_differences(
    differs: &mut [SameDifference],
    library: Option<&str>,
    theirs: Option<&str>,
    name: &mut NameOf,
) {
    for d in differs {
        name_target(&mut d.here, library, name);
        name_target(&mut d.there, theirs, name);
    }
}

/// `code`, of a function of `library`, named where `name` knows a NID: each export with the same
/// code and each target of its differences.
pub fn named(code: &mut SameCode, library: &str, name: &mut NameOf) {
    for s in &mut code.same {
        s.name = s.nids.iter().find_map(|n| name(s.library.as_deref(), n));
        name_differences(&mut s.differs, Some(library), s.library.as_deref(), name);
    }
}

/// Each match of `code` made a link where the library measured from its image (`measured` its
/// measurement, as the generator reads it) measures one of its NIDs at its address: the code view
/// opens that function. Anywhere else the match stays evidence with no link: an image may export
/// a function under a NID its library does not measure, or one NID at two places.
pub fn opened(
    code: &mut SameCode,
    measured: &mut dyn FnMut(&str) -> Option<Arc<serde_json::Value>>,
) {
    for s in &mut code.same {
        s.opens = s.library.clone().and_then(|library| {
            let doc = measured(&library)?;
            let at = |n: &String| {
                doc["functions"][n.as_str()]["address"]
                    .as_str()
                    .and_then(|a| u64::from_str_radix(a.trim_start_matches("0x"), 16).ok())
            };
            let nid = s.nids.iter().find(|n| at(n) == Some(s.address))?;
            Some(FunctionId {
                library,
                function: nid.clone(),
            })
        });
    }
}

/// `code`, of an export of `library` here and on the other platform, named where `name` knows a
/// NID.
pub fn named_there(code: &mut CodeThere, library: &str, name: &mut NameOf) {
    name_differences(&mut code.differs, Some(library), Some(library), name);
}

impl Read {
    /// Every file read forgotten: measured/ changed.
    pub fn clear(&mut self) {
        self.platforms.clear();
    }

    /// The known functions with the same code as the function at `start` of `library`'s image,
    /// from the identity files of the platform root `root`, nothing named yet ([`named`]); none
    /// where it is in no class with another export, or the files do not say. By its start, never
    /// by a NID: an image may export one NID at two places, for two of its libraries.
    pub fn same(&mut self, root: &Path, library: &str, start: u64) -> Option<SameCode> {
        let p = self.platforms.entry(root.to_path_buf()).or_default();
        let file = p.library(root, library)?;
        let f = file.functions.iter().find(|f| f.start.0 == start)?;
        let classes = p.classes(root)?;
        let class = classes
            .classes
            .get(f.class? as usize)
            .filter(|c| Some(c.id) == f.class)?;
        let of_image = p.of_image(root);
        let here = (file.image.as_str(), f.start);
        let as_same = |m: &Member, l: Level, differs: Vec<SameDifference>| {
            let library = of_image.get(&m.image).cloned();
            SameAs {
                name: None,
                nids: m.nids.clone(),
                // Set by [`opened`], against what the library measures.
                opens: None,
                library,
                image: m.image.clone(),
                address: m.at.0,
                level: level(l),
                differs,
            }
        };
        let mut same: Vec<SameAs> = Vec::new();
        if class.first.key() != here {
            let l = f.level().unwrap_or(Level::Identical);
            let differs = f
                .differs
                .iter()
                .map(|d| SameDifference {
                    offset: d.offset.0,
                    here: target(&d.here),
                    there: target(&d.there),
                })
                .collect();
            same.push(as_same(&class.first, l, differs));
            if l == Level::Identical {
                for m in class
                    .at(Level::Identical)
                    .iter()
                    .filter(|m| !m.nids.is_empty() && m.image != file.image)
                {
                    same.push(as_same(m, Level::Identical, Vec::new()));
                }
            }
        } else {
            for (m, l) in class.members().skip(1) {
                let Some(l) = l.filter(|_| !m.nids.is_empty()) else {
                    continue;
                };
                let differs = match l {
                    Level::Identical => Vec::new(),
                    _ => p
                        .image(root, &m.image)
                        .and_then(|file| {
                            let r = file.functions.iter().find(|r| r.start == m.at)?;
                            Some(
                                r.differs
                                    .iter()
                                    .map(|d| SameDifference {
                                        offset: d.offset.0,
                                        here: target(&d.there),
                                        there: target(&d.here),
                                    })
                                    .collect(),
                            )
                        })
                        .unwrap_or_default(),
                };
                same.push(as_same(m, l, differs));
            }
        }
        if same.is_empty() {
            return None;
        }
        same.sort_by(|a, b| (a.level, &a.image, a.address).cmp(&(b.level, &b.image, b.address)));
        let more = (class.members().count() - 1).saturating_sub(same.len()) as u64;
        Some(SameCode {
            same,
            more,
            nid_sets: class.nid_sets,
        })
    }
}

/// decision-31 point 7: the function at `there_at` of `there` (another platform's image of the
/// library) against the one at `here_at` of `here`: its level, or none where its instructions are
/// not the same, and below identical the references that differ. `None` where either image gives
/// no body there.
pub fn code_there(
    here: &atlas_measure::identity::ImageCode,
    here_at: u64,
    there: &atlas_measure::identity::ImageCode,
    there_at: u64,
) -> Option<CodeThere> {
    let (a, b) = (here.bodies.get(&here_at)?, there.bodies.get(&there_at)?);
    if a.shape != b.shape || a.references.len() != b.references.len() {
        return Some(CodeThere {
            level: None,
            differs: Vec::new(),
        });
    }
    let mut differs = Vec::new();
    let mut named = false;
    for (x, y) in a.references.iter().zip(&b.references) {
        let alike = match (&x.target, &y.target) {
            (Target::String(_), Target::String(_)) => {
                let (s, t) = (a.text(&x.target), b.text(&y.target));
                s.is_some() && s == t
            }
            (Target::Function(_), Target::Function(_)) => false,
            (h, t) => h.names_the_same(t),
        };
        if !alike {
            named |= x.target.is_named() || y.target.is_named();
            differs.push(SameDifference {
                offset: u64::from(x.offset),
                here: target(&x.target),
                there: target(&y.target),
            });
        }
    }
    let level = if differs.is_empty() {
        SameLevel::Identical
    } else if named {
        SameLevel::SameInstructions
    } else {
        SameLevel::SameReferences
    };
    Some(CodeThere {
        level: Some(level),
        differs,
    })
}

/// The start of the export `nid` of `library` in `image`, else of `nid` for any library of it;
/// none where it exports no `nid`.
pub fn export_at(
    image: &atlas_measure::identity::ImageCode,
    nid: &str,
    library: &str,
) -> Option<u64> {
    let at = |of: &dyn Fn(&(String, String)) -> bool| {
        image
            .exports
            .iter()
            .find(|(_, nids)| nids.iter().any(of))
            .map(|(at, _)| *at)
    };
    at(&|(n, l)| n == nid && l == library).or_else(|| at(&|(n, _)| n == nid))
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_format::identity::Address;
    use atlas_measure::identity::{Body, ImageCode, Reference};
    use std::collections::BTreeMap;

    /// An image of one function at 0x100, of `shape`, with `refs` and the strings' texts.
    fn image(shape: u8, refs: Vec<Target>, strings: &[(u64, &str)]) -> ImageCode {
        let body = Body {
            start: 0x100,
            end: 0x140,
            instructions: 12,
            shape: [shape; 32],
            references: refs
                .into_iter()
                .enumerate()
                .map(|(i, target)| Reference {
                    offset: 4 * i as u32,
                    target,
                })
                .collect(),
            strings: strings.iter().map(|(a, t)| (*a, t.to_string())).collect(),
            jump_only: None,
        };
        ImageCode {
            name: "libSceInvented.sprx".into(),
            platform: atlas_image::sce::Platform::Ps4,
            exports: BTreeMap::from([(
                0x100,
                vec![("AAAAAAAAAAA".into(), "libSceInvented".into())],
            )]),
            functions: 1,
            bodies: BTreeMap::from([(0x100, body)]),
            not_read: BTreeMap::new(),
            no_extent_exports: Vec::new(),
        }
    }

    fn import(nid: &str) -> Target {
        Target::Import {
            nid: nid.into(),
            library: Some("libkernel".into()),
        }
    }

    fn level(a: &ImageCode, b: &ImageCode) -> Option<CodeThere> {
        code_there(a, 0x100, b, 0x100)
    }

    /// The same import and a string of the same text: identical. The controls: an import of
    /// another NID is the same instructions only, and a string of another text is not the same.
    #[test]
    fn across_platforms_the_code_is_compared_as_the_identity_kind_compares_it() {
        let here = image(
            1,
            vec![import("BBBBBBBBBBB"), Target::String(Address(0x9000))],
            &[(0x9000, "invented")],
        );
        let same = image(
            1,
            vec![import("BBBBBBBBBBB"), Target::String(Address(0x7000))],
            &[(0x7000, "invented")],
        );
        let c = level(&here, &same).expect("both read");
        assert_eq!((Some(SameLevel::Identical), 0), (c.level, c.differs.len()));
        let other = image(
            1,
            vec![import("CCCCCCCCCCC"), Target::String(Address(0x7000))],
            &[(0x7000, "invented")],
        );
        let c = level(&here, &other).expect("both read");
        assert_eq!(Some(SameLevel::SameInstructions), c.level);
        assert_eq!(0, c.differs[0].offset);
        let text = image(
            1,
            vec![import("BBBBBBBBBBB"), Target::String(Address(0x7000))],
            &[(0x7000, "other")],
        );
        let c = level(&here, &text).expect("both read");
        assert_eq!(Some(SameLevel::SameReferences), c.level);
        assert_eq!(4, c.differs[0].offset);
    }

    /// A function nothing exports is never the same across platforms: the same references at
    /// best, as data is. The control: an export of the same NIDs is.
    #[test]
    fn a_function_nothing_exports_is_never_the_same_across_platforms() {
        let f = |a: u64| image(1, vec![Target::Function(Address(a))], &[]);
        let c = level(&f(0x200), &f(0x200)).expect("both read");
        assert_eq!(Some(SameLevel::SameReferences), c.level);
        let d = |a: u64| image(1, vec![Target::Data(Address(a))], &[]);
        assert_eq!(
            Some(SameLevel::SameReferences),
            level(&d(0x8), &d(0x8)).and_then(|c| c.level)
        );
        let e = |a: u64| {
            image(
                1,
                vec![Target::Export {
                    nids: vec!["DDDDDDDDDDD".into()],
                    address: Address(a),
                }],
                &[],
            )
        };
        assert_eq!(
            Some(SameLevel::Identical),
            level(&e(0x200), &e(0x300)).and_then(|c| c.level)
        );
    }

    /// A match is a link only where its library measures one of its NIDs at its address. The
    /// controls: a NID its library does not measure, the NID measured at another address, and an
    /// image no library is measured from give none.
    #[test]
    fn a_match_opens_only_a_function_its_library_measures_there() {
        let code = |library: Option<&str>| SameCode {
            same: vec![SameAs {
                name: None,
                nids: vec!["EEEEEEEEEEE".into(), "FFFFFFFFFFF".into()],
                library: library.map(str::to_string),
                image: "libSceInvented.sprx".into(),
                address: 0x18a0,
                level: SameLevel::Identical,
                differs: Vec::new(),
                opens: None,
            }],
            more: 0,
            nid_sets: 1,
        };
        let doc = |nid: &str, at: &str| {
            Arc::new(serde_json::json!({"functions": {nid: {"address": at}}}))
        };
        let open = |c: &mut SameCode, d: Arc<serde_json::Value>| {
            opened(c, &mut |_| Some(Arc::clone(&d)));
            c.same[0].opens.clone()
        };
        let mut c = code(Some("libSceInvented"));
        assert_eq!(
            Some(FunctionId {
                library: "libSceInvented".into(),
                function: "FFFFFFFFFFF".into()
            }),
            open(&mut c, doc("FFFFFFFFFFF", "0x18a0"))
        );
        assert_eq!(None, open(&mut c, doc("GGGGGGGGGGG", "0x18a0")));
        assert_eq!(None, open(&mut c, doc("FFFFFFFFFFF", "0x1610")));
        assert_eq!(None, open(&mut code(None), doc("FFFFFFFFFFF", "0x18a0")));
    }

    /// Other instructions are said so, with no level. The controls: the same instructions have
    /// one, and a function with no body there is compared with nothing.
    #[test]
    fn other_instructions_have_no_level() {
        let (a, b) = (image(1, Vec::new(), &[]), image(2, Vec::new(), &[]));
        assert_eq!(None, level(&a, &b).expect("both read").level);
        assert_eq!(
            Some(SameLevel::Identical),
            level(&a, &a).and_then(|c| c.level)
        );
        assert_eq!(None, code_there(&a, 0x100, &b, 0x180));
    }
}
