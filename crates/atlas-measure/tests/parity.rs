// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-5.7's first criterion: measured/ regenerated from the owner's store equals ps4-abi's committed
//! measured/ at [`COMMIT`] byte for byte, but for the measuring tool's revision (this build's
//! measuring digest where ps4-abi's was 559afa7d). The regeneration is ps4-abi's regen script
//! translated to this crate's API: every library of `measured/*.json` from firmware 11.00's
//! /system/common/lib with the system modules as callers (libkernel and libkernel_devtoollog with
//! FreeBSD's table and libkernel_sys.sprx, libSceGnmDriver with its Neo variant), every caller corpus
//! of `measured/callers/<id>/<lib>.json` read back from that file, and `measured/hardware/` from
//! ps4-abi's cut klogs and run records. Every file is validated as ps4-abi's `validate --measured`
//! and `ingest-klog` validate it. The output goes to a temporary directory, never into ps4-abi.
//!
//! The klogs are also checked against the raw captures in the store with the user-id rule
//! ([`atlas_measure::hardware::mask_user_ids`]): ps4-abi's klogs, cut before the rule, are refused,
//! and the same klogs masked by it are what the cut gives, byte for byte.
//!
//! ⚠ Ignored: it reads the store (`$ORBATLAS_STORE`, default `~/ps4-abi-store`, read only) and, with a
//! cold sweep cache (`$ORBATLAS_SWEEP_CACHE`, default `~/.cache/ps4-abi-sweep`, keyed by the
//! measuring digest), takes about half an hour. Run it after every change to the measuring code:
//! `cargo test --release -p atlas-measure --test parity -- --ignored --nocapture`. A missing input
//! fails it.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use atlas_measure::ceilings::Corpus;
use atlas_measure::ingest::{ingest, render, KernelTable, Options};
use serde_json::Value;

/// ps4-abi's data commit (2026-09-30) whose measured/ the ingest is held to.
const COMMIT: &str = "b2e04c4";
/// Its measuring digest, which its files name as the tool's revision.
const THEIR_DIGEST: &str = "559afa7d3f0883c9d8c701d68ab98fb873e3a3332aacc5b243cfc9f7fc0a9159";
const FIRMWARE: &str = "11.00";
const CALLERS_NAME: &str = "system modules, /system/common/lib, firmware 11.00";

fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").expect("HOME"))
}

fn ps4_abi() -> PathBuf {
    std::env::var_os("ORBATLAS_PS4_ABI")
        .map_or_else(|| home().join("src/orbis-ports/ps4-abi"), PathBuf::from)
}

fn store() -> PathBuf {
    let dir = std::env::var_os("ORBATLAS_STORE")
        .map_or_else(|| home().join("ps4-abi-store"), PathBuf::from);
    assert!(dir.is_dir(), "{}: no store", dir.display());
    dir
}

fn sweep_cache() -> PathBuf {
    std::env::var_os("ORBATLAS_SWEEP_CACHE")
        .map_or_else(|| home().join(".cache/ps4-abi-sweep"), PathBuf::from)
}

/// `git` in the ps4-abi checkout, every GIT_* variable cleared.
fn git(args: &[&str]) -> Vec<u8> {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(ps4_abi()).args(args);
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().starts_with("GIT_") {
            cmd.env_remove(k);
        }
    }
    let out = cmd.output().expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

/// ps4-abi's measured/, hardware/ and external/ps4libdoc at [`COMMIT`], unpacked under `into`.
fn committed(into: &Path) {
    std::fs::create_dir_all(into).expect("mkdir");
    let tar = git(&[
        "archive",
        "--format=tar",
        COMMIT,
        "measured",
        "hardware",
        "external/ps4libdoc",
    ]);
    let tar_path = into.join("committed.tar");
    std::fs::write(&tar_path, tar).expect("write the archive");
    let status = Command::new("tar")
        .arg("-xf")
        .arg(&tar_path)
        .arg("-C")
        .arg(into)
        .status()
        .expect("tar runs");
    assert!(status.success());
    std::fs::remove_file(&tar_path).ok();
}

fn files(dir: &Path, root: &Path, out: &mut BTreeSet<String>) {
    for entry in std::fs::read_dir(dir).expect("a directory") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            files(&path, root, out);
        } else {
            let rel = path.strip_prefix(root).expect("under the root");
            out.insert(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

fn read_json(path: &Path) -> Value {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn system_ingest(lib: &Path, library: &str, kernel: Option<&KernelTable>) -> String {
    let image = lib.join(if library.starts_with("libkernel") {
        "libkernel.sprx".to_string()
    } else {
        format!("{library}.sprx")
    });
    let mut options = Options {
        library: library.to_string(),
        callers: Some(Corpus {
            progress: true,
            cache: Some(sweep_cache()),
            ..Corpus::scan(lib, CALLERS_NAME).expect("the system modules")
        }),
        ..Options::default()
    };
    if library.starts_with("libkernel") {
        options.kernel_table = kernel.cloned();
        options.system_images = vec![lib.join("libkernel_sys.sprx")];
    }
    if library == "libSceGnmDriver" {
        options.other_images = vec![lib.join("libSceGnmDriverForNeoMode.sprx")];
    }
    let doc = ingest(&image, &options).unwrap_or_else(|e| panic!("{library}: {e}"));
    render(&doc)
}

/// `text` with this build's digest written as ps4-abi's: the one field allowed to differ.
fn as_theirs(text: &str) -> String {
    text.replace(
        &format!("sha256:{}", atlas_measure::ingest::MEASURING_DIGEST),
        &format!("sha256:{THEIR_DIGEST}"),
    )
}

#[test]
#[ignore = "reads the owner's store and runs the caller sweep; run by hand with --ignored"]
fn measured_regenerated_from_the_store_is_ps4_abis_byte_for_byte() {
    let scratch = std::env::var_os("ORBATLAS_PARITY_DIR").map_or_else(
        || std::env::temp_dir().join(format!("atlas-measure-parity-{}", std::process::id())),
        PathBuf::from,
    );
    let _ = std::fs::remove_dir_all(&scratch);
    let theirs = scratch.join("ps4-abi");
    committed(&theirs);
    let ours = scratch.join("orbatlas");
    let measured = ours.join("measured");
    std::fs::create_dir_all(&measured).expect("mkdir");
    eprintln!(
        "parity: into {}, measuring digest {}",
        ours.display(),
        atlas_measure::ingest::MEASURING_DIGEST
    );

    let store = store();
    let lib = store
        .join("ps4/firmware")
        .join(FIRMWARE)
        .join("system/common/lib");
    let freebsd = atlas_testkit::pins::freebsd("11").unwrap_or_else(|e| panic!("{e}"));
    let kernel = KernelTable::read(&freebsd.join("sys/kern/syscalls.master"), "5ed7eb0d97ba")
        .expect("FreeBSD 11's syscall table");

    // The system modules' measurements, every library ps4-abi measured.
    let mut libraries: Vec<String> = std::fs::read_dir(theirs.join("measured"))
        .expect("measured/")
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.strip_suffix(".json").map(str::to_string)
        })
        .collect();
    libraries.sort();
    assert!(libraries.len() > 20, "{libraries:?}");
    for library in &libraries {
        let text = system_ingest(&lib, library, Some(&kernel));
        std::fs::write(measured.join(format!("{library}.json")), text).expect("write");
        eprintln!("parity: measured/{library}.json");
    }

    // Every caller corpus, each read back from its committed file (ps4-abi's --regenerate).
    let mut committed_callers = BTreeSet::new();
    files(
        &theirs.join("measured/callers"),
        &theirs.join("measured"),
        &mut committed_callers,
    );
    for rel in &committed_callers {
        let spec = read_json(&theirs.join("measured").join(rel));
        let library = spec["library"].as_str().expect("library");
        let id = spec["corpus"]["id"].as_str().expect("corpus.id");
        let mut corpus = Corpus::scan(
            &store.join("ps4/callers").join(id),
            spec["corpus"]["name"].as_str().expect("corpus.name"),
        )
        .expect("the corpus");
        corpus.progress = true;
        corpus.cache = Some(sweep_cache());
        let callee = read_json(&measured.join(format!("{library}.json")));
        let request = atlas_measure::corpus::Request {
            id,
            corpus: &corpus,
            budget: spec["budget"].as_u64(),
        };
        let doc = atlas_measure::corpus::ingest(&callee, &request)
            .unwrap_or_else(|e| panic!("{rel}: {e}"));
        let faults = atlas_measure::validate::check_corpus(&doc);
        assert!(faults.is_empty(), "{rel}: {faults:?}");
        let out = measured.join(rel);
        std::fs::create_dir_all(out.parent().expect("a parent")).expect("mkdir");
        std::fs::write(&out, render(&doc)).expect("write");
        eprintln!("parity: measured/{rel}");
    }

    // A console's runs, from ps4-abi's cut klogs and records.
    let roots = atlas_measure::hardware::ingest_roots(
        &theirs.join("hardware"),
        &theirs.join("external/ps4libdoc"),
        atlas_measure::firmware::ROWS,
    )
    .expect("ingest-klog");
    assert_eq!(
        roots.keys().collect::<Vec<_>>(),
        vec![&String::new()],
        "only the reference root"
    );
    let hardware = measured.join("hardware");
    std::fs::create_dir_all(&hardware).expect("mkdir");
    for (name, text) in &roots[""] {
        let doc: Value = serde_json::from_str(text).expect("JSON");
        let faults = atlas_measure::hardware::validate_at(&doc, atlas_measure::firmware::REFERENCE);
        assert!(faults.is_empty(), "hardware/{name}: {faults:?}");
        std::fs::write(hardware.join(name), text).expect("write");
    }

    // ps4-abi's `validate --measured measured/*.json`.
    for library in &libraries {
        let faults = atlas_measure::validate::check_file(
            &measured.join(format!("{library}.json")),
            Some(true),
        );
        assert!(faults.is_empty(), "{library}: {faults:?}");
    }

    // Byte for byte, but for the revision. measured/README.md is a person's, not an output.
    let (mut want, mut got) = (BTreeSet::new(), BTreeSet::new());
    files(
        &theirs.join("measured"),
        &theirs.join("measured"),
        &mut want,
    );
    files(&measured, &measured, &mut got);
    want.remove("README.md");
    assert_eq!(
        want, got,
        "the files regenerated are not the files committed"
    );
    let mut differ = Vec::new();
    for rel in &want {
        let a = std::fs::read_to_string(theirs.join("measured").join(rel)).expect("theirs");
        let b = std::fs::read_to_string(measured.join(rel)).expect("ours");
        if a != as_theirs(&b) {
            differ.push(rel.clone());
        }
    }
    assert!(
        differ.is_empty(),
        "differ from ps4-abi's (under {}): {differ:?}",
        scratch.display()
    );
    eprintln!(
        "parity: {} file(s) identical but for the revision",
        want.len()
    );

    // The raw captures: ps4-abi's klogs predate the user-id rule, so the cut refuses them; masked by
    // the rule, each is what the cut gives.
    let raw = store.join("hardware");
    let err = atlas_measure::hardware::verify_raw(&theirs.join("hardware"), &raw)
        .expect_err("ps4-abi's klogs hold the console's user id, which the cut masks");
    assert!(err.contains("filtered to"), "{err}");
    let masked = scratch.join("masked-hardware");
    copy_masked(&theirs.join("hardware"), &masked);
    let n = atlas_measure::hardware::verify_raw(&masked, &raw)
        .unwrap_or_else(|e| panic!("the masked klogs: {e}"));
    eprintln!("parity: {n} klog(s) are what their raw capture holds, masked");
    let _ = std::fs::remove_dir_all(&scratch);
}

/// `from` copied to `to`, every klog masked by the user-id rule of its run's record.
fn copy_masked(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("mkdir");
    for entry in std::fs::read_dir(from).expect("hardware/") {
        let path = entry.expect("an entry").path();
        let dest = to.join(path.file_name().expect("a name"));
        if path.is_dir() {
            copy_masked(&path, &dest);
        } else {
            std::fs::copy(&path, &dest).expect("copy");
        }
    }
    for entry in std::fs::read_dir(to).expect("the copy") {
        let path = entry.expect("an entry").path();
        if path.extension().is_some_and(|e| e == "json") && !path.is_dir() {
            let record = read_json(&path);
            let Some(log) = record["log"].as_str() else {
                continue;
            };
            let klog = to.join(log);
            let text = std::fs::read_to_string(&klog).expect("the klog");
            let tags = atlas_measure::hardware::user_id_tags(&record);
            std::fs::write(&klog, atlas_measure::hardware::mask_user_ids(&text, &tags))
                .expect("write");
        }
    }
}
