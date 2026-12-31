// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! atl-107.112: `include/orbabi/`, the headers that choose the console's own. Over two synthetic
//! platforms built from the test measurement of libSceIme (tests/ime), its library renamed; and,
//! where a test says so, over what the reference data generates. Each check with its control.

mod ime;
mod support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use atlas_generate::common::{FILE, SCHEMA, TREE};
use atlas_generate::platform::{Target, ORBIS, PROSPERO, TARGETS};
use atlas_generate::reader::Paths;
use serde_json::{json, Value};
use support::Scratch;

/// A library as a test measures it: its platform, the name it is exported under, and its file.
type Library = (Target, &'static str, &'static str);

/// What the tests generate from, one library of each case.
const LIBRARIES: &[Library] = &[
    (ORBIS, "libSceBoth", "libSceBoth.sprx"),
    (PROSPERO, "libSceBoth", "libSceBoth.sprx"),
    // PS5's native file under the library's plain name.
    (ORBIS, "libScePlain", "libScePlain.sprx"),
    (PROSPERO, "libScePlain", "libScePlain.native.sprx"),
    // Its two other ways to name the library.
    (ORBIS, "libSceOwn", "libSceOwn.sprx"),
    (PROSPERO, "libSceOwn_native", "libSceOwn.native.sprx"),
    (ORBIS, "libSceDot", "libSceDot.sprx"),
    (PROSPERO, "libSceDot.native", "libSceDot.native.sprx"),
    (ORBIS, "libSceOnlyFour", "libSceOnlyFour.sprx"),
    (PROSPERO, "libSceOnlyFive", "libSceOnlyFive.sprx"),
    // A name that ends as a native one does, from a file that is not one.
    (ORBIS, "libSceSuffix", "libSceSuffix.sprx"),
    (PROSPERO, "libSceSuffix_native", "libSceOther.sprx"),
    // A native file of PS5 alone.
    (PROSPERO, "libSceAlone_native", "libSceAlone.native.sprx"),
];

/// libSceIme's synthetic measurement as `library`'s.
fn measured((target, library, file): Library) -> Value {
    let mut doc = ime::measured();
    doc["library"] = json!(library);
    doc["module"] = json!(library);
    doc["image"]["name"] = json!(file);
    if !target.is_reference() {
        doc["image"]["platform"] = json!(target.platform);
    }
    doc
}

struct Data(Scratch);

impl Data {
    /// `libraries` measured, with a names file each, so each has a header.
    fn of(libraries: &[Library]) -> Data {
        let data = Data(Scratch::new("common"));
        let paths = data.paths();
        for l in libraries {
            data.put(*l, &measured(*l));
            let on = paths.on(l.0);
            std::fs::create_dir_all(&on.names).expect("names");
            std::fs::write(
                on.names.join(format!("{}.yaml", l.1)),
                format!(
                    "schema: \"{}\"\nlibrary: \"{}\"\n",
                    atlas_choices::names::SCHEMA,
                    l.1
                ),
            )
            .expect("a names file");
        }
        std::fs::create_dir_all(&paths.freebsd_man).expect("mkdir");
        let descriptions: Vec<_> = support::pinned()
            .trees
            .iter()
            .map(|tree| atlas_external::freebsd_doc::Description {
                name: "synthetic_function".into(),
                section: "3".into(),
                text: "a synthetic description".into(),
                page: "synthetic.3".into(),
                commit: tree.commit.clone(),
            })
            .collect();
        for (name, text) in atlas_external::freebsd_doc::descriptions_files(&descriptions) {
            std::fs::write(paths.freebsd_man.join(name), text).expect("descriptions");
        }
        data
    }

    fn put(&self, (target, ..): Library, doc: &Value) {
        support::write_library(&self.paths().on(target).measured, doc);
    }

    fn paths(&self) -> Paths {
        Paths {
            measured: self.0.join("measured"),
            names: self.0.join("names"),
            external: self.0.join("external/ps4libdoc"),
            freebsd_man: self.0.join("external/freebsd-man"),
            include: self.0.join("include"),
        }
    }

    fn generated(&self) -> Result<BTreeMap<String, String>, String> {
        atlas_generate::outputs::trees(
            &self.paths(),
            support::pinned(),
            atlas_format::firmware::ROWS,
        )
    }
}

/// What [`LIBRARIES`] generate, made once.
fn generated() -> &'static BTreeMap<String, String> {
    static ALL: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    ALL.get_or_init(|| {
        Data::of(LIBRARIES)
            .generated()
            .unwrap_or_else(|e| panic!("{e}"))
    })
}

/// [`FILE`] of `files`, its `headers`.
fn listed(files: &BTreeMap<String, String>) -> BTreeMap<String, Value> {
    let doc: Value = serde_json::from_str(&files[&format!("{TREE}/{FILE}")]).expect("JSON");
    assert_eq!(doc["schema"], SCHEMA);
    serde_json::from_value(doc["headers"].clone()).expect("headers")
}

/// The headers of `files` in include/orbabi/, by path under include/.
fn common(files: &BTreeMap<String, String>) -> Vec<String> {
    files
        .keys()
        .filter(|f| f.starts_with("orbabi/") && f.ends_with(".h"))
        .cloned()
        .collect()
}

/// `files`, by path under include/, written, with a sysroot of the pinned FreeBSD 11's headers.
struct Compiler {
    dir: Scratch,
    freebsd: PathBuf,
    resource: PathBuf,
}

impl Compiler {
    fn over<'a>(files: impl IntoIterator<Item = (&'a String, &'a [u8])>) -> Compiler {
        let dir = Scratch::new("compile");
        let files = files.into_iter();
        support::write_all(
            &dir.join("include"),
            files.map(|(n, t)| (n.clone(), t.to_vec())).collect(),
        );
        let freebsd = support::pinned()
            .tree("11")
            .expect("pins.toml pins FreeBSD 11")
            .dir
            .clone();
        atlas_external::freebsd_layout::sysroot(&freebsd, &dir.join("usr/include"))
            .expect("a sysroot");
        let resource = Command::new(support::pinned().bin.join("clang"))
            .arg("-print-resource-dir")
            .output()
            .expect("the pinned clang runs");
        let resource = PathBuf::from(String::from_utf8_lossy(&resource.stdout).trim());
        Compiler {
            dir,
            freebsd,
            resource,
        }
    }

    /// One file that includes `headers`, compiled for the console with `macros` defined as 1: the
    /// errors where it does not compile.
    fn run(&self, headers: &[&str], macros: &[String], cxx: bool) -> Result<(), String> {
        let name = format!(
            "{}-{}.{}",
            headers.join("-").replace('/', "_"),
            macros.join("-"),
            if cxx { "cc" } else { "c" }
        );
        let mut source: String = headers
            .iter()
            .map(|h| format!("#include <{h}>\n"))
            .collect();
        source.push_str("typedef int orbabi_translation_unit;\n");
        let file = self.dir.join(&name);
        std::fs::write(&file, source).expect("written");
        let system = |p: &Path| ["-isystem".to_string(), p.display().to_string()];
        let out = Command::new(
            support::pinned()
                .bin
                .join(if cxx { "clang++" } else { "clang" }),
        )
        .arg(format!("--target={}", atlas_generate::compile::TARGET))
        .arg(if cxx { "-std=c++17" } else { "-std=c11" })
        .args(["-nostdinc", "-Wall", "-Wextra", "-Werror", "-pedantic"])
        .args(["-ferror-limit=0", "-fsyntax-only"])
        .args(system(&self.resource.join("include")))
        .args(system(&self.dir.join("usr/include")))
        .args(system(&self.freebsd.join("include")))
        .arg("-I")
        .arg(self.dir.join("include"))
        .args(macros.iter().map(|m| format!("-D{m}=1")))
        .arg(&file)
        .output()
        .expect("the pinned clang runs");
        match out.status.success() {
            true => Ok(()),
            false => Err(String::from_utf8_lossy(&out.stderr).into_owned()),
        }
    }

    /// The one error that including `header` alone gives, as C and as C++.
    fn refused(&self, header: &str, macros: &[String]) -> String {
        let [c, cxx] = [false, true].map(|cxx| {
            let said = self
                .run(&[header], macros, cxx)
                .expect_err(&format!("{header} compiles with {macros:?}"));
            let errors: Vec<&str> = said
                .lines()
                .filter_map(|l| l.split_once("error: ").map(|(_, e)| e))
                .collect();
            assert_eq!(1, errors.len(), "{said}");
            errors[0].to_string()
        });
        assert_eq!(c, cxx);
        c
    }

    /// What does not hold of `files`' common headers: each compiles as C and as C++ on each platform
    /// it exists on, with the platform's own header after it in the same file, and stops
    /// on the platform that lacks it.
    fn faults(&self, listed: &BTreeMap<String, Value>) -> Vec<String> {
        let mut out = Vec::new();
        for (header, on) in listed {
            for t in TARGETS {
                let macros = [t.defined()];
                let Some(real) = on.get(t.platform) else {
                    let said = self.refused(header, &macros);
                    if !said.contains(&format!("for {}, only <", t.os)) {
                        out.push(format!("{header} on {}: {said}", t.os));
                    }
                    continue;
                };
                let real = real["header"].as_str().expect("a header");
                for cxx in [false, true] {
                    if let Err(e) = self.run(&[header, real], &macros, cxx) {
                        out.push(format!("{header} with {real} on {}: {e}", t.os));
                    }
                }
            }
        }
        out
    }
}

fn compiler(files: &BTreeMap<String, String>) -> Compiler {
    Compiler::over(files.iter().map(|(n, t)| (n, t.as_bytes())))
}

/// Every library with a header has one common header, and the file beside them says the real names.
/// PS5's native library is paired by its file and a shared export; each control loses the pair when
/// one of the two facts is taken away.
#[test]
fn a_library_has_one_common_name_taken_from_what_is_measured() {
    let files = generated();
    assert_eq!(
        common(files),
        [
            "orbabi/libSceAlone_native.h",
            "orbabi/libSceBoth.h",
            "orbabi/libSceDot.h",
            "orbabi/libSceOnlyFive.h",
            "orbabi/libSceOnlyFour.h",
            "orbabi/libSceOwn.h",
            "orbabi/libScePlain.h",
            "orbabi/libSceSuffix.h",
            "orbabi/libSceSuffix_native.h",
        ]
    );
    let listed = listed(files);
    assert_eq!(listed.keys().cloned().collect::<Vec<_>>(), common(files));
    assert_eq!(
        listed["orbabi/libSceDot.h"],
        json!({
            "ps4": {"header": "orbis/libSceDot.h", "libraries": ["libSceDot"],
                    "module": "libSceDot", "image": "libSceDot.sprx"},
            "ps5": {"header": "prospero/libSceDot.native.h", "libraries": ["libSceDot.native"],
                    "module": "libSceDot.native", "image": "libSceDot.native.sprx"},
        })
    );
    assert_eq!(
        listed["orbabi/libSceOwn.h"]["ps5"]["libraries"],
        json!(["libSceOwn_native"])
    );
    assert_eq!(listed["orbabi/libSceOnlyFour.h"].get("ps5"), None);

    let own: &[Library] = &[LIBRARIES[4], LIBRARIES[5]];
    let names = |change: &dyn Fn(&mut Value)| {
        let data = Data::of(own);
        let mut five = measured(own[1]);
        change(&mut five);
        data.put(own[1], &five);
        common(&data.generated().unwrap_or_else(|e| panic!("{e}")))
    };
    let apart = ["orbabi/libSceOwn.h", "orbabi/libSceOwn_native.h"];
    assert_eq!(names(&|_| ()), ["orbabi/libSceOwn.h"], "control");
    assert_eq!(
        names(&|d| d["image"]["name"] = json!("libSceOwn_native.sprx")),
        apart,
        "a file that is not the native one"
    );
    assert_eq!(
        names(&|d| {
            let functions = d["functions"].as_object_mut().expect("functions");
            let renamed = std::mem::take(functions)
                .into_iter()
                .map(|(nid, f)| (atlas_shared::nid(&nid), f))
                .collect();
            *functions = renamed;
            d["structures"] = json!({});
        }),
        apart,
        "no export of the other platform's library"
    );
}

/// Each common header stands for the console's own, as C and as C++. The control takes the
/// platform's header away, and the same check finds it.
#[test]
fn each_common_header_compiles_with_the_console_s_own() {
    let files = generated();
    let listed = listed(files);
    assert_eq!(compiler(files).faults(&listed), Vec::<String>::new());

    let mut broken = files.clone();
    broken.remove("prospero/libSceDot.native.h");
    let faults = compiler(&broken).faults(&listed);
    assert!(
        faults.len() == 2 && faults.iter().all(|f| f.contains("libSceDot.native.h")),
        "{faults:?}"
    );
}

/// The build stops with one error, which says why. The controls: the other headers and macros of
/// this file, which compile.
#[test]
fn a_common_header_stops_where_it_cannot_choose() {
    let compiler = compiler(generated());
    let (four, five) = (ORBIS.defined(), PROSPERO.defined());
    assert_eq!(
        (four.as_str(), five.as_str()),
        ("__ORBIS__", "__PROSPERO__")
    );
    let both = "orbabi/libSceBoth.h";
    assert_eq!(
        compiler.refused(both, &[]),
        "\"orbabi/libSceBoth.h: neither __ORBIS__ (PS4) nor __PROSPERO__ (PS5) is defined\""
    );
    // The names that other toolchains define choose nothing. (The target itself defines
    // __FreeBSD__, so every compile here is with it.)
    let others = ["__PS4__", "ORBIS", "PS4"].map(str::to_string);
    assert!(compiler
        .refused(both, &others)
        .contains("neither __ORBIS__"));
    assert_eq!(
        compiler.refused(both, &[four.clone(), five.clone()]),
        "\"orbabi/libSceBoth.h: __ORBIS__ (PS4) and __PROSPERO__ (PS5) are both defined, and a \
         program is for one console\""
    );
    assert_eq!(
        compiler.refused("orbabi/libSceOnlyFive.h", std::slice::from_ref(&four)),
        "\"orbabi/libSceOnlyFive.h: there is no header of libSceOnlyFive for PS4, only \
         <prospero/libSceOnlyFive.h>\""
    );
    assert_eq!(
        compiler.refused("orbabi/libSceOnlyFour.h", std::slice::from_ref(&five)),
        "\"orbabi/libSceOnlyFour.h: there is no header of libSceOnlyFour for PS5, only \
         <orbis/libSceOnlyFour.h>\""
    );
    for one in [four, five] {
        assert_eq!(compiler.run(&[both], &[one], false), Ok(()), "control");
    }
}

/// It declares nothing, and opens as every other generated header does. The control is the
/// platform's own header.
#[test]
fn a_common_header_declares_nothing_and_says_what_it_is_made_from() {
    let files = generated();
    let code = |text: &str| -> Vec<String> {
        let (_, after) = text.split_once("*/\n").expect("one block first");
        after
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(str::to_string)
            .collect()
    };
    let opens = |name: &str| {
        let first: String = files[name].lines().take(4).collect::<Vec<_>>().join(" ");
        first.starts_with(&format!(
            "/* include/{name} -- generated by orbatlas from orbdata at no commit"
        )) && first.replace(" * ", "").contains("measured by an orbatlas")
    };
    for name in common(files) {
        assert_eq!(code(&files[&name]), Vec::<String>::new(), "{name}");
        assert!(opens(&name), "{}", files[&name]);
    }
    assert!(!code(&files["orbis/libSceBoth.h"]).is_empty(), "control");
    assert!(opens("orbis/libSceBoth.h"));
}

/// Two libraries of one platform never get one common name: PS5's plain build measured beside its
/// native one is refused, both named. The control is either alone.
#[test]
fn two_libraries_with_one_common_name_are_refused() {
    let plain = (PROSPERO, "libSceOwn", "libSceOwn.sprx");
    let (four, native) = (LIBRARIES[4], LIBRARIES[5]);
    let why = Data::of(&[four, native, plain])
        .generated()
        .expect_err("refused");
    assert!(
        why.contains("orbabi/libSceOwn.h: on PS5 it would stand for both")
            && why.contains("prospero/libSceOwn.h")
            && why.contains("prospero/libSceOwn_native.h"),
        "{why}"
    );
    for one in [native, plain] {
        let files = Data::of(&[four, one]).generated();
        let files = files.unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(common(&files), ["orbabi/libSceOwn.h"], "control");
    }
}

/// Over the reference: every header of a library on either platform has a common one, each compiles
/// where it exists, and none stands for a names header, types.h or the kernel errors. The control
/// is a planted header of a platform, which has none.
#[test]
fn the_reference_s_common_headers_compile() {
    let files = support::files_under(&support::root().join("include"));
    let json: Value = serde_json::from_slice(&files[&format!("{TREE}/{FILE}")]).expect("JSON");
    let listed: BTreeMap<String, Value> =
        serde_json::from_value(json["headers"].clone()).expect("headers");
    let without = |names: &mut dyn Iterator<Item = String>| -> Vec<String> {
        let stood: Vec<&str> = listed
            .values()
            .flat_map(|on| on.as_object().expect("platforms").values())
            .map(|r| r["header"].as_str().expect("a header"))
            .collect();
        names
            .filter(|n| TARGETS.iter().any(|t| n.starts_with(&t.header(""))))
            .filter(|n| n.ends_with(".h") && !n.ends_with(".names.h"))
            .filter(|n| !n.ends_with("/types.h") && !n.ends_with("/kernel_error.h"))
            .filter(|n| !stood.contains(&n.as_str()))
            .collect()
    };
    assert!(listed.len() > 20, "{}", listed.len());
    assert_eq!(without(&mut files.keys().cloned()), Vec::<String>::new());
    assert_eq!(
        without(&mut ["orbis/libScePlanted.h".to_string()].into_iter()),
        ["orbis/libScePlanted.h"],
        "control"
    );
    let compiler = Compiler::over(files.iter().map(|(n, b)| (n, b.as_slice())));
    assert_eq!(compiler.faults(&listed), Vec::<String>::new());
}
