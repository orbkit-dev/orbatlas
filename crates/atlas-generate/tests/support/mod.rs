// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What the tests pass atlas-generate as its inputs: the pinned FreeBSD trees, clang and mandoc from
//! atlas-testkit (decision-2), and the reference data (atlas_testkit::reference). ⚠ A missing input
//! is a failure, never a skip.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use atlas_external::Tree;
use atlas_generate::reader::Paths;
use atlas_generate::Pinned;

/// The pinned inputs, located once.
pub fn pinned() -> &'static Pinned {
    static PINNED: OnceLock<Pinned> = OnceLock::new();
    PINNED.get_or_init(|| {
        Pinned::new(
            atlas_testkit::pins::trees::<Tree>(),
            atlas_testkit::pins::llvm_bin().unwrap_or_else(|e| panic!("{e}")),
            atlas_testkit::pins::mandoc().unwrap_or_else(|e| panic!("{e}")),
        )
    })
}

/// Every file under `dir` at the reference commit, by its path relative to `dir`, as text.
pub fn committed_under(dir: &str) -> BTreeMap<String, String> {
    atlas_testkit::reference::under(dir)
        .into_iter()
        .map(|(p, b)| (p, String::from_utf8(b).expect("UTF-8")))
        .collect()
}

/// A scratch directory, removed when dropped.
pub struct Scratch(pub atlas_testkit::temp::TempDir);

impl Scratch {
    pub fn new(_name: &str) -> Self {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        Scratch(dir)
    }

    pub fn join(&self, p: &str) -> PathBuf {
        self.0.join(p)
    }
}

/// The trees of the reference data the generator reads (measured/, names/, external/, hardware/),
/// copied from [`root`] into a scratch directory, laid out as in the reference repository.
pub fn data() -> Scratch {
    let scratch = Scratch::new("data");
    for dir in ["measured", "names", "external", "hardware"] {
        let files = files_under(&root().join(dir))
            .into_iter()
            .map(|(p, b)| (format!("{dir}/{p}"), b))
            .collect();
        write_all(&scratch.0, files);
    }
    project_file(&scratch.0);
    scratch
}

/// The reference's `orbatlas.toml`, written into `dir`.
pub fn project_file(dir: &Path) {
    let text =
        atlas_testkit::reference::file(PROJECT_FILE).expect("the reference has orbatlas.toml");
    std::fs::write(dir.join(PROJECT_FILE), text).expect("written");
}

/// The project file a data repository holds (docs/project-file.md).
pub const PROJECT_FILE: &str = "orbatlas.toml";

/// Each of `files` (path → bytes) under `root`.
pub fn write_all(root: &Path, files: BTreeMap<String, Vec<u8>>) {
    for (path, bytes) in files {
        let to = root.join(&path);
        std::fs::create_dir_all(to.parent().expect("a parent")).expect("mkdir");
        std::fs::write(&to, bytes).expect("written");
    }
}

/// Every file under `dir`, at any depth, by its `/`-separated path relative to `dir`.
pub fn files_under(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(at) = pending.pop() {
        for entry in std::fs::read_dir(&at).expect("a directory").flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            let relative = path
                .strip_prefix(dir)
                .expect("under dir")
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            out.insert(relative, std::fs::read(&path).expect("read"));
        }
    }
    out
}

/// The paths where `ours` and `theirs` differ: different bytes, or a file in one only.
pub fn differing<V: PartialEq>(
    ours: &BTreeMap<String, V>,
    theirs: &BTreeMap<String, V>,
) -> Vec<String> {
    let mut out: Vec<String> = ours
        .iter()
        .filter(|(p, v)| theirs.get(*p) != Some(v))
        .map(|(p, _)| {
            if theirs.contains_key(p) {
                format!("{p}: differs")
            } else {
                format!("{p}: in the first only")
            }
        })
        .collect();
    out.extend(
        theirs
            .keys()
            .filter(|p| !ours.contains_key(*p))
            .map(|p| format!("{p}: in the second only")),
    );
    out
}

/// The reference data's directories (atlas_testkit::reference::root, orbdata at its HEAD,
/// decision-22) beside the outputs this generator writes from them, include/ (the headers,
/// availability.json, libc-report.md) and man/, as orbabi lays them out: a data repository holds no
/// outputs (ATL-9.6). Made once per run and shared by every test binary (ATL-26,
/// [`atlas_testkit::shared::dir`]): under target/tmp, named by [`key`], HEAD's commit, where
/// its extraction is and the generating code, so a changed generator or a new commit of the reference is generated again and a
/// binary never reads stale outputs. Its data directories link to the reference's extraction. That
/// they generate, and the same again, is parity.rs's to hold; they are recorded nowhere. ⚠ Read only: a
/// test that changes a file copies it into a [`Scratch`] first.
pub fn root() -> &'static Path {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| {
        let reference = atlas_testkit::reference::root();
        let parent = Path::new(env!("CARGO_TARGET_TMPDIR"));
        atlas_testkit::shared::dir(parent, "atlas-generate-outputs", &key(reference), |part| {
            for d in atlas_testkit::reference::DATA {
                if reference.join(d).is_dir() {
                    std::os::unix::fs::symlink(reference.join(d), part.join(d)).expect("a link");
                }
            }
            // The project file, whose orbatlas commit each header names (ATL-34), as a project
            // checked out of the reference has it.
            project_file(part);
            // Generated from the links, so the headers' stamp is read from this root.
            let paths = Paths {
                measured: part.join("measured"),
                names: part.join("names"),
                external: part.join("external/ps4libdoc"),
                freebsd_man: part.join("external/freebsd-man"),
                include: part.join("include"),
            };
            write_all(part, outputs(&paths));
        })
    })
}

/// What [`root`]'s outputs are made of: the reference's HEAD commit, the path of its extraction
/// `reference`, which they link to and which this process therefore keeps in use, and the digest of the generating code,
/// atlas-generate and every crate of ours it depends on, this file (which calls it), Cargo.lock and
/// the pins (atlas_testkit::shared::code_digest).
pub fn key(reference: &Path) -> String {
    let krate = Path::new(env!("CARGO_MANIFEST_DIR"));
    let code = atlas_testkit::shared::code_digest(
        &atlas_testkit::pins::workspace_root(),
        krate,
        &[&krate.join("tests/support/mod.rs")],
    );
    let commit = atlas_testkit::reference::commit();
    atlas_testkit::sha256(format!("{commit}\n{}\n{code}\n", reference.display()).as_bytes())
}

/// include/ and man/ as this generator writes them from `paths`, by path under the repository
/// orbabi lays out: each platform's headers and availability.json under include/<tree>,
/// include/libc-report.md, and each platform's manual pages under man/<tree>/, each lint-clean.
pub fn outputs(paths: &Paths) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let headers = atlas_generate::outputs::trees(paths, pinned(), atlas_format::firmware::ROWS)
        .unwrap_or_else(|e| panic!("{e}"));
    for (name, text) in headers {
        out.insert(format!("include/{name}"), text.into_bytes());
    }
    let report =
        atlas_generate::outputs::libc_report(paths, pinned()).unwrap_or_else(|e| panic!("{e}"));
    out.insert("include/libc-report.md".into(), report.into_bytes());
    let (pages, lint) =
        atlas_generate::outputs::manual_trees(paths, pinned()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(lint, Vec::<String>::new());
    for (path, text) in pages {
        out.insert(format!("man/{path}"), text.into_bytes());
    }
    out
}

/// Every contradiction of `names` with `measured`, as `ps4-abi check` found them: the pinned trees
/// looked up, no console run and no corpus beside.
pub fn check(
    names: &serde_json::Map<String, serde_json::Value>,
    measured: &serde_json::Value,
) -> Vec<atlas_choices::names::Fault> {
    atlas_choices::names::check_all(names, Some(measured), None, &[], pinned().headers())
}

/// What `ps4-abi check` says of `names`, with the progress checklist assessing what an entry marked
/// ready still misses, as ps4-abi's `names::report` did.
pub fn report(
    names: &serde_json::Map<String, serde_json::Value>,
    measured: Option<&serde_json::Value>,
    hardware: Option<&serde_json::Value>,
    corpora: &[serde_json::Value],
) -> atlas_choices::names::Report {
    let families = atlas_choices::names::FamiliesOf(pinned().headers());
    atlas_choices::names::report_all(
        names,
        measured,
        hardware,
        corpora,
        pinned().headers(),
        &atlas_generate::progress::Checklist {
            families: &families,
        },
    )
}

/// `doc`, a library's measurement, written into the platform's root `root` as its directory of
/// kinds' files (decision-26), at no measuring digest: what a fixture writes in place of
/// `measured/<lib>.json`.
pub fn write_library(root: &Path, doc: &serde_json::Value) {
    let library = doc["library"].as_str().expect("a library");
    // ps4-abi's recordings name its schema: the model's, as a reader takes it (decision-11).
    let mut doc = doc.clone();
    if doc.get("schema").is_none()
        || atlas_format::schema::accepts(
            doc["schema"].as_str().unwrap_or(""),
            atlas_format::schema::MEASURED,
        )
    {
        doc["schema"] = serde_json::json!(atlas_format::schema::MEASURED);
    }
    atlas_format::layout::write(
        &atlas_format::layout::library_dir(root, library),
        &doc,
        atlas_format::layout::Family::Library,
        &atlas_format::layout::unmeasured,
        None,
    )
    .unwrap_or_else(|e| panic!("{library}: {e}"));
}

/// `doc`, what a caller corpus shows of a library, written into the platform's root `root` as
/// `callers/<id>/<lib>/`'s files (decision-26), `id` the corpus.
pub fn write_corpus(root: &Path, id: &str, doc: &serde_json::Value) {
    let library = doc["library"].as_str().expect("a library");
    let mut doc = doc.clone();
    if doc.get("schema").is_none()
        || atlas_format::schema::accepts(
            doc["schema"].as_str().unwrap_or(""),
            atlas_format::schema::CALLERS,
        )
    {
        doc["schema"] = serde_json::json!(atlas_format::schema::CALLERS);
    }
    atlas_format::layout::write(
        &atlas_format::layout::corpus_dir(root, id, library),
        &doc,
        atlas_format::layout::Family::Corpus,
        &atlas_format::layout::unmeasured,
        None,
    )
    .unwrap_or_else(|e| panic!("{id}/{library}: {e}"));
}

/// The text of a measurement as a fixture holds it, parsed.
pub fn parsed(text: &str) -> serde_json::Value {
    serde_json::from_str(text).expect("a measurement's JSON")
}

/// ps5rs's file beside ps4libdoc's directory `external`, naming `names` (atl-107.78).
pub fn write_ps5rs(external: &std::path::Path, names: &[&str]) {
    let dir = atlas_external::ps5rs::beside(external);
    let names: serde_json::Map<String, serde_json::Value> = names
        .iter()
        .map(|n| (atlas_shared::nid(n), (*n).into()))
        .collect();
    std::fs::create_dir_all(&dir).expect("mkdir");
    std::fs::write(
        dir.join(atlas_external::ps5rs::FILE),
        serde_json::json!({"commit": "955".to_string() + &"0".repeat(37), "names": names})
            .to_string(),
    )
    .expect("write");
}
