// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `include/orbabi/` (atl-107.112): one header per library that has a header on either platform. It
//! declares nothing: it includes the header of the console that is compiled for, and stops the
//! build where there is none. [`FILE`] beside them lists each one's real names on each platform.
//!
//! ⚠ No two declarations are ever merged here: a library's functions and structures differ between
//! the platforms, so the compiler reads the platform's own header.
//!
//! **Two names of one library.** A library has one common name where both platforms export it under
//! one name. PS5's native build of a library may export it under a name of its own
//! (`libSceSaveData_native`, `libSceMsgDialog.native`). The pair is taken from two measured facts,
//! never from the library's name: PS5's image is the file `<X>.native.sprx`, which PS5's
//! libSceSysmodule loads in place of `<X>.sprx` (docs/measure.md), and it shares an export with the
//! other platform's library `<X>`. A NID is a hash of the function's name, so another library does
//! not have it. Without both facts a library keeps its own name.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use atlas_format::firmware::NATIVE;
use atlas_format::images::Role;
use atlas_format::layout;
use atlas_format::measured::{Image, OtherImage};
use serde::{Deserialize, Serialize};

use crate::generate::{comment_lines, Stamp, UNPREFIXED};
use crate::platform::{guard_of, Target, TARGETS};

/// The directory of the common headers under include/, as `#include` names it.
pub const TREE: &str = "orbabi";
/// The file in [`TREE`] that lists every common header with the real names behind it.
pub const FILE: &str = "libraries.json";
/// [`FILE`]'s schema (docs/guide/generated.md).
pub const SCHEMA: &str = "orbatlas-common-headers/1";

/// What a common header stands for on one platform.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Real {
    /// The platform's own header, as `#include` names it.
    pub header: String,
    /// The libraries it has a section for, by the names a program links them by. One, but for a system
    /// image's header, which has one for each library with functions that only the image exports.
    pub libraries: Vec<String>,
    /// The module those libraries are measured from.
    pub module: Option<String>,
    /// The file of that module.
    pub image: Option<String>,
}

/// One measured library, as far as its common header asks.
#[derive(Debug, Clone, Deserialize)]
struct Library {
    #[serde(default)]
    module: Option<String>,
    #[serde(default)]
    image: Image,
    #[serde(default)]
    functions: BTreeMap<String, Export>,
    #[serde(default)]
    other_images: BTreeMap<String, OtherImage>,
}

#[derive(Debug, Clone, Deserialize)]
struct Export {
    #[serde(default)]
    only_in: Option<String>,
}

/// One platform's tree: its measured libraries and the headers that were written for them.
#[derive(Debug, Clone)]
pub struct Tree {
    target: Target,
    libraries: BTreeMap<String, Library>,
    headers: BTreeSet<String>,
}

impl Tree {
    /// The libraries of `target` measured in `root`, its newest root, and `written`, its tree's
    /// files by name ([`crate::outputs::headers`]).
    pub fn read(
        target: Target,
        root: &Path,
        written: &BTreeMap<String, String>,
    ) -> Result<Tree, String> {
        let mut libraries = BTreeMap::new();
        for name in layout::libraries(root) {
            let path = layout::file(&layout::library_dir(root, &name), "core");
            let text =
                std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let library =
                serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
            libraries.insert(name, library);
        }
        Ok(Tree {
            target,
            libraries,
            headers: written.keys().cloned().collect(),
        })
    }

    /// `file` of this tree with what it stands for, where it was written.
    fn real(&self, file: &str, library: &str, module: Option<&str>, image: &Image) -> Option<Real> {
        self.headers.contains(file).then(|| Real {
            header: self.target.header(file),
            libraries: vec![library.to_string()],
            module: module.map(str::to_string),
            image: image.name.clone(),
        })
    }
}

/// The common name of `library`, one of `tree`'s, beside `trees` (see the module's comment).
fn common_name<'a>(trees: &[Tree], tree: &'a Tree, library: &'a str) -> &'a str {
    let own = &tree.libraries[library];
    let plain = own
        .image
        .name
        .as_deref()
        .and_then(|file| file.strip_suffix(NATIVE));
    let Some(plain) = plain else { return library };
    let same = trees
        .iter()
        .filter(|t| t.target != tree.target)
        .filter_map(|t| t.libraries.get(plain))
        .any(|other| {
            own.functions
                .keys()
                .any(|nid| other.functions.contains_key(nid))
        });
    if same {
        plain
    } else {
        library
    }
}

/// Each common name with what it stands for on each platform, by [`Target::platform`].
type Rows = BTreeMap<String, BTreeMap<&'static str, Real>>;

/// `real` as `name`'s on `target`; refused where another header of that platform has the name.
fn add(rows: &mut Rows, name: String, target: Target, real: Real) -> Result<(), String> {
    let row = rows.entry(name.clone()).or_default();
    let Some(there) = row.get_mut(target.platform) else {
        row.insert(target.platform, real);
        return Ok(());
    };
    if there.header != real.header {
        return Err(format!(
            "{TREE}/{name}.h: on {} it would stand for both {} ({}) and {} ({}), and a common \
             header names one library of each platform",
            target.os,
            there.libraries.join(", "),
            there.header,
            real.libraries.join(", "),
            real.header
        ));
    }
    there.libraries.extend(real.libraries);
    Ok(())
}

fn rows(trees: &[Tree]) -> Result<Rows, String> {
    let mut rows = Rows::new();
    for tree in trees {
        for (library, l) in &tree.libraries {
            let common = common_name(trees, tree, library);
            // The names headers and types.h are not here: a program includes the console's own.
            for part in [String::new(), format!(".{UNPREFIXED}")] {
                let file = format!("{library}{part}.h");
                if let Some(real) = tree.real(&file, library, l.module.as_deref(), &l.image) {
                    add(&mut rows, format!("{common}{part}"), tree.target, real)?;
                }
            }
            for (file, other) in &l.other_images {
                let own = |e: &Export| e.only_in.as_deref() == Some(file.as_str());
                if other.role() != Role::System || !l.functions.values().any(own) {
                    continue;
                }
                let stem = crate::roots::stem(file);
                let module = other.image.rest.get("module").and_then(|m| m.as_str());
                if let Some(real) = tree.real(&format!("{stem}.h"), library, module, &other.image) {
                    add(&mut rows, stem.to_string(), tree.target, real)?;
                }
            }
        }
    }
    Ok(rows)
}

/// The files of `include/orbabi/` over every platform's tree, by path under include/: a header for
/// each common name and [`FILE`]. Refused where two libraries of a platform have one common name.
pub fn files(trees: &[Tree], stamp: &Stamp) -> Result<BTreeMap<String, String>, String> {
    #[derive(Serialize)]
    struct Doc<'a> {
        schema: &'a str,
        generated_by: &'a str,
        headers: BTreeMap<String, &'a BTreeMap<&'static str, Real>>,
    }
    let rows = rows(trees)?;
    let mut out: BTreeMap<String, String> = rows
        .iter()
        .map(|(name, row)| (format!("{TREE}/{name}.h"), header(name, row, stamp)))
        .collect();
    let doc = Doc {
        schema: SCHEMA,
        generated_by: "atlas-cli generate (atl-107.112): do not edit",
        headers: rows
            .iter()
            .map(|(name, row)| (format!("{TREE}/{name}.h"), row))
            .collect(),
    };
    let text = serde_json::to_string_pretty(&doc).map_err(|e| format!("{TREE}/{FILE}: {e}"))?;
    out.insert(format!("{TREE}/{FILE}"), text + "\n");
    Ok(out)
}

/// `include/orbabi/<name>.h`: the header of the platform that is compiled for, by the macro that
/// orbsdk's compiler for it defines, or why the build stops.
fn header(name: &str, row: &BTreeMap<&'static str, Real>, stamp: &Stamp) -> String {
    let said = |t: &Target| match row.get(t.platform) {
        Some(r) => format!(
            "On {} ({}) it includes <{}>, of {}.",
            t.os,
            t.defined(),
            r.header,
            r.libraries.join(" and ")
        ),
        None => format!(
            "On {} ({}) it is an error: there is no header of it for that console.",
            t.os,
            t.defined()
        ),
    };
    let mut out = comment_lines(&[
        format!("include/{TREE}/{name}.h — {}.", stamp.made_from()),
        format!(
            "It declares nothing: it includes the header of the console that is compiled for, \
             whose first lines say what it was measured from. {} The compiler for each console \
             defines its macro. Do not edit: regenerate with atlas-cli generate.",
            TARGETS.iter().map(said).collect::<Vec<_>>().join(" ")
        ),
    ]);
    let guard = guard_of("ORBABI", name, None);
    let each = |f: &dyn Fn(&Target) -> String, by: &str| {
        TARGETS.iter().map(f).collect::<Vec<_>>().join(by)
    };
    let macros = |by: &str| each(&|t| format!("{} ({})", t.defined(), t.os), by);
    out.push(format!("#ifndef {guard}"));
    out.push(format!("#define {guard}"));
    out.push(String::new());
    out.push(format!(
        "#if {}",
        each(&|t| format!("defined({})", t.defined()), " && ")
    ));
    out.push(format!(
        "#error \"{TREE}/{name}.h: {} are both defined, and a program is for one console\"",
        macros(" and ")
    ));
    for t in TARGETS {
        out.push(format!("#elif defined({})", t.defined()));
        out.push(match row.get(t.platform) {
            Some(r) => format!("#include <{}>", r.header),
            None => format!(
                "#error \"{TREE}/{name}.h: there is no header of {name} for {}, only {}\"",
                t.os,
                row.values()
                    .map(|r| format!("<{}>", r.header))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        });
    }
    out.push("#else".into());
    out.push(format!(
        "#error \"{TREE}/{name}.h: neither {} is defined\"",
        macros(" nor ")
    ));
    out.push("#endif".into());
    out.push(String::new());
    out.push(format!("#endif /* {guard} */"));
    crate::ascii::plain(&(out.join("\n") + "\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{ORBIS, PROSPERO};
    use serde_json::json;

    /// A tree of `target` with libTiny and libTinyLog, both of whose module has a system image with
    /// an export of its own, and `files` written.
    fn tree(target: Target, files: &[&str]) -> Tree {
        let library = |nid: &str| {
            serde_json::from_value(json!({
                "module": "libTiny",
                "image": {"name": "libTiny.sprx"},
                "functions": {
                    (nid): {}, (format!("{nid}-system")): {"only_in": "libTiny_sys.sprx"},
                    (format!("{nid}-variant")): {"only_in": "libTinyMode.sprx"},
                },
                "other_images": {
                    "libTiny_sys.sprx":
                        {"name": "libTiny_sys.sprx", "module": "libTiny", "role": "system"},
                    "libTinyMode.sprx": {"name": "libTinyMode.sprx", "role": "variant"},
                    "libTiny_none.sprx": {"name": "libTiny_none.sprx", "role": "system"},
                },
            }))
            .expect("a library")
        };
        Tree {
            target,
            libraries: [("libTiny", library("a")), ("libTinyLog", library("b"))]
                .map(|(n, l)| (n.to_string(), l))
                .into(),
            headers: files.iter().map(|f| f.to_string()).collect(),
        }
    }

    /// The unprefixed header and a system image's have a common header like a library's own, on the
    /// platforms that have them; no other file of a tree has one. The controls: libTinyLog, whose
    /// own header is not written, and files that stand beside the headers.
    #[test]
    fn each_kind_of_header_a_program_includes_has_a_common_one() {
        let beside = [
            "types.h",
            "kernel_error.h",
            "libTiny.names.h",
            "libTiny_sys.names.h",
            "libTinyLog.names.h",
            "libTinyMode.h",
            "libTiny_none.h",
        ];
        let four = ["libTiny.h", "libTiny.unprefixed.h", "libTiny_sys.h"];
        let trees = [
            tree(ORBIS, &[&four[..], &beside].concat()),
            tree(PROSPERO, &[&["libTiny.h"][..], &beside].concat()),
        ];
        let rows = rows(&trees).expect("rows");
        let on: Vec<(&str, Vec<&str>)> = rows
            .iter()
            .map(|(n, r)| (n.as_str(), r.keys().copied().collect()))
            .collect();
        assert_eq!(
            on,
            [
                ("libTiny", vec!["ps4", "ps5"]),
                ("libTiny.unprefixed", vec!["ps4"]),
                ("libTiny_sys", vec!["ps4"]),
            ]
        );
        assert_eq!(
            rows["libTiny_sys"]["ps4"],
            Real {
                header: "orbis/libTiny_sys.h".into(),
                libraries: vec!["libTiny".into(), "libTinyLog".into()],
                module: Some("libTiny".into()),
                image: Some("libTiny_sys.sprx".into()),
            }
        );
        let files = files(&trees, &crate::generate::NO_STAMP).expect("files");
        assert!(files["orbabi/libTiny.unprefixed.h"].contains(
            "#include <orbis/libTiny.unprefixed.h>\n#elif defined(__PROSPERO__)\n#error"
        ));
    }
}
