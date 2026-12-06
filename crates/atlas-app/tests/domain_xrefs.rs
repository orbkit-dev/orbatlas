// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-65: cross-references over two modules built here — tiny.c's, and tiny_caller.c's, which imports
//! tiny's exports by NID — laid out as a module cache and a caller corpus. Every site asserted is
//! chosen in the two C files; fnNoArgs, which nothing calls, is the control.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

mod support;

use atlas_image::callsites::Class;
use atlas_measure::xrefs::{self, Index, Run};
use atlas_shared::nid;
use serde_json::Value;

const FIRMWARE: &str = "1.00";

struct Fixture {
    dir: atlas_testkit::temp::TempDir,
    /// tiny_caller's export addresses, by name.
    caller_exports: BTreeMap<String, u64>,
    /// tiny's measurement, its callers swept over the system modules.
    measured: Value,
}

fn lib_dir(dir: &Path) -> PathBuf {
    dir.join("ps4/firmware")
        .join(FIRMWARE)
        .join("system/common/lib")
}

fn build() -> Result<Fixture, String> {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    // .eh_frame_hdr, so a site lies in a function: the index and the sweep need one.
    let tiny = support::sce_module::build(
        &dir.join("build"),
        &["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"],
    )?;
    let caller = support::sce_module::build_caller(&dir.join("build"))?;
    let lib = lib_dir(&dir);
    std::fs::create_dir_all(&lib).map_err(|e| e.to_string())?;
    std::fs::copy(&tiny, lib.join("libSceTiny.sprx")).map_err(|e| e.to_string())?;
    std::fs::copy(&caller, lib.join("libSceTinyCaller.sprx")).map_err(|e| e.to_string())?;
    // The same caller as an application of a corpus: a site names its image by the path below it.
    let app = dir.join("ps4/callers/npxs/NPXS99999");
    std::fs::create_dir_all(&app).map_err(|e| e.to_string())?;
    std::fs::copy(&caller, app.join("eboot.bin")).map_err(|e| e.to_string())?;

    let raw = std::fs::read(&caller).map_err(|e| e.to_string())?;
    let sce = atlas_image::sce::SceImage::parse(&raw).map_err(|e| e.to_string())?;
    let mut caller_exports = BTreeMap::new();
    for name in ["sceTinyCallerOne", "sceTinyCallerTwo"] {
        let e = sce
            .exports
            .iter()
            .find(|e| e.nid == nid(name))
            .ok_or(format!("{name} is not exported"))?;
        caller_exports.insert(name.to_string(), e.address);
    }
    let options = atlas_measure::ingest::Options {
        library: "libSceTiny".into(),
        callers: Some(atlas_measure::ceilings::Corpus::scan(
            &lib,
            "the test's system modules",
        )?),
        ..Default::default()
    };
    let measured = atlas_measure::ingest::ingest(&lib.join("libSceTiny.sprx"), &options)
        .map_err(|e| e.to_string())?;
    Ok(Fixture {
        dir,
        caller_exports,
        measured,
    })
}

fn fixture() -> &'static Fixture {
    static F: OnceLock<Result<Fixture, String>> = OnceLock::new();
    match F.get_or_init(build) {
        Ok(f) => f,
        Err(why) => panic!("the test modules could not be built and placed:\n{why}"),
    }
}

fn index(cache: &Path) -> Index {
    let f = fixture();
    let sources = xrefs::sources(
        &f.dir,
        atlas_image::sce::Platform::Ps4,
        FIRMWARE,
        Some(&f.dir),
    )
    .expect("sources");
    Index::build(&sources, Some(cache))
}

/// (corpus, image, function start, class, own) of each site of `name`.
fn seen(
    index: &Index,
    name: &str,
    library: Option<&str>,
) -> Vec<(String, String, u64, Class, bool)> {
    index
        .of(&nid(name), library)
        .into_iter()
        .map(|s| {
            let image = &index.images[s.image as usize];
            (
                image.corpus.clone(),
                image.label.clone(),
                s.function().map_or(0, |f| f.0),
                s.class,
                s.own,
            )
        })
        .collect()
}

#[test]
fn every_site_of_an_export_is_found_in_its_own_image_the_system_and_a_corpus() {
    let f = fixture();
    let cache = f.dir.join("xrefs-a");
    let index = index(&cache);
    assert!(index.problems.is_empty(), "{:?}", index.problems);
    assert_eq!(3, index.images.len());

    let one = f.caller_exports["sceTinyCallerOne"];
    let two = f.caller_exports["sceTinyCallerTwo"];
    let passes = |n: &str| -> u64 {
        let a = f.measured["functions"][nid(n)]["address"]
            .as_str()
            .expect("an address");
        u64::from_str_radix(a.trim_start_matches("0x"), 16).expect("hex")
    };
    let takes = seen(&index, "sceTinyTakesPath", Some("libSceTiny"));
    let call = |c: &str, i: &str, f: u64, own| (c.to_string(), i.to_string(), f, Class::Call, own);
    assert_eq!(
        vec![
            // tiny itself: sceTinyPassesSecond and sceTinyPassesComputed call it directly.
            call(
                "system",
                "libSceTiny.sprx",
                passes("sceTinyPassesSecond"),
                true
            ),
            call(
                "system",
                "libSceTiny.sprx",
                passes("sceTinyPassesComputed"),
                true
            ),
            call("system", "libSceTinyCaller.sprx", one, false),
            call("system", "libSceTinyCaller.sprx", two, false),
            call("npxs", "NPXS99999/eboot.bin", one, false),
            call("npxs", "NPXS99999/eboot.bin", two, false),
        ],
        {
            let mut t = takes.clone();
            t.sort_by_key(|s| (s.0 != "system", s.1.clone(), s.2));
            t
        }
    );
    assert_eq!(
        vec![
            call("system", "libSceTinyCaller.sprx", two, false),
            call("npxs", "NPXS99999/eboot.bin", two, false),
        ],
        seen(&index, "sceTinyPassesSecond", Some("libSceTiny"))
    );
    // The controls: an export nothing calls has no site, and a site of another library's export of
    // the same NID is not this one's.
    assert!(seen(&index, "fnNoArgs", Some("libSceTiny")).is_empty());
    assert!(seen(&index, "sceTinyTakesPath", Some("libSceOther")).is_empty());
    // Every site of the caller is in an image the index recorded with its sha256.
    for s in index.of(&nid("sceTinyTakesPath"), None) {
        assert_eq!(64, index.images[s.image as usize].sha256.len());
    }
}

/// Every site of the index, by NID, as the index shows it: the same whatever order images finished.
type Flat = Vec<(String, String, String, Option<String>, u64, Class, bool)>;
fn flat(index: &Index) -> Flat {
    let mut out = Vec::new();
    for nid in index.sites.keys() {
        for s in index.of(nid, None) {
            let image = &index.images[s.image as usize];
            out.push((
                nid.clone(),
                image.corpus.clone(),
                image.label.clone(),
                index.library(s).map(str::to_string),
                s.at,
                s.class,
                s.own,
            ));
        }
    }
    out
}

#[test]
fn the_index_is_cached_by_image_sha256_and_a_changed_entry_is_recomputed() {
    let cache = fixture().dir.join("xrefs-b");
    // A cache left by an earlier run over other images would hold stale entries beside these.
    let _ = std::fs::remove_dir_all(&cache);
    let first = index(&cache);
    assert_eq!((0, 3), (first.cached, first.computed));
    let again = index(&cache);
    assert_eq!((3, 0), (again.cached, again.computed));
    assert_eq!(flat(&first), flat(&again));
    // The control: an entry that does not name exactly its image is not read, and is written anew.
    let entries: Vec<PathBuf> = std::fs::read_dir(&cache)
        .expect("the cache")
        .flatten()
        .map(|e| e.path())
        .collect();
    assert_eq!(3, entries.len());
    let text = std::fs::read_to_string(&entries[0]).expect("an entry");
    let wrong: String = text.replacen("\t", "\tx", 2);
    std::fs::write(&entries[0], wrong).expect("written");
    let third = index(&cache);
    assert_eq!((2, 1), (third.cached, third.computed));
    assert_eq!(flat(&first), flat(&third));
}

#[test]
fn what_the_ceiling_run_saw_at_a_call_is_shown_and_no_run_otherwise() {
    let f = fixture();
    let index = index(&f.dir.join("xrefs-c"));
    let takes = nid("sceTinyTakesPath");
    let files = vec![(
        xrefs::SYSTEM.to_string(),
        "measured/ps4/libSceTiny".to_string(),
        f.measured.clone(),
    )];
    let sites = index.of(&takes, Some("libSceTiny"));
    let in_fn = |corpus: &str, own: bool, function: Option<u64>| {
        sites
            .iter()
            .find(|s| {
                index.images[s.image as usize].corpus == corpus
                    && s.own == own
                    && function.is_none_or(|f| s.function().map(|x| x.0) == Some(f))
            })
            .copied()
            .expect("a site")
    };
    let by = |corpus: &str, own: bool| in_fn(corpus, own, None);
    // The calls in libSceTinyCaller: the sweep ran each caller and recorded what it wrote.
    // sceTinyCallerTwo passes `p` again after another call, so it writes rdi; sceTinyCallerOne
    // passes its own first argument on untouched, the control.
    let shown_at = |function: &str| {
        let site = in_fn("system", false, Some(f.caller_exports[function]));
        let id = index.id(site).expect("in a function");
        let run = xrefs::run_at(&index, site, &takes, &files);
        let Run::Reached { caller, .. } = &run else {
            panic!("{run:?}")
        };
        assert_eq!(id, caller["id"]);
        xrefs::describe(&run, &id).join("\n")
    };
    let two = shown_at("sceTinyCallerTwo");
    assert!(two.contains("arg0 rdi: written at 0x"), "{two}");
    assert!(two.contains("sound ceiling"), "{two}");
    let one = shown_at("sceTinyCallerOne");
    assert!(one.contains("arg0 rdi: not written since entry"), "{one}");
    let site = by("system", false);
    // No run reached: a call inside tiny (the sweep asks callers through imports only), and a call in
    // a corpus nothing was measured over.
    for s in [by("system", true), by("npxs", false)] {
        let run = xrefs::run_at(&index, s, &takes, &files);
        let text = xrefs::describe(&run, &index.id(s).unwrap_or_default()).join("\n");
        assert!(text.starts_with("no run reached it"), "{text}");
    }
    // The control: the same entry under another sha256 is not this image's.
    let mut other = f.measured.clone();
    for c in other["functions"][&takes]["callers"]
        .as_array_mut()
        .expect("callers")
    {
        c["image_sha256"] = Value::from("0".repeat(64));
    }
    let other = vec![(xrefs::SYSTEM.to_string(), "x".to_string(), other)];
    let run = xrefs::run_at(&index, site, &takes, &other);
    assert!(
        matches!(&run, Run::NotReached(why) if why.contains("another sha256") || why.contains("with sha256")),
        "{run:?}"
    );
}

/// The caller's code at the call: its function listed over the range `.eh_frame` gives it, with the
/// call to sceTinyTakesPath in it at the site's address.
#[test]
fn a_callers_function_lists_with_the_call_at_the_site() {
    let f = fixture();
    let index = index(&f.dir.join("xrefs-d"));
    let takes = nid("sceTinyTakesPath");
    let site = index
        .of(&takes, Some("libSceTiny"))
        .into_iter()
        .find(|s| index.images[s.image as usize].label == "libSceTinyCaller.sprx")
        .copied()
        .expect("a site");
    let (start, end) = site.function().expect("in a function");
    let raw = std::fs::read(lib_dir(&f.dir).join("libSceTinyCaller.sprx")).expect("the caller");
    let image = atlas_image::image::Image::read(raw).expect("reads");
    let naming = atlas_decomp::listing::Naming {
        image: atlas_image::image::Naming {
            names: BTreeMap::from([(takes.clone(), "sceTinyTakesPath".to_string())]),
            ..Default::default()
        },
        ..Default::default()
    };
    let lines = atlas_decomp::listing::list_range(&image, start, end, &naming).expect("lists");
    let at = lines
        .iter()
        .find(|l| l.address == Some(site.at))
        .expect("the site is a line");
    assert!(
        at.text().contains("call") && at.text().contains("sceTinyTakesPath"),
        "{}",
        at.text()
    );
    // The control: the range ends where the function does, so no line lies past it.
    assert!(lines.iter().flat_map(|l| l.address).all(|a| a < end));
}
