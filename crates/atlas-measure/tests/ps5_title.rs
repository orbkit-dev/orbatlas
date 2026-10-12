// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-69: a PS5 title's executable as the PS5 titles ship it, a plaintext PS5 ELF in PS4's SELF
//! container (`atlas_testkit::sce::in_self`), is swept by a PS5 corpus as the ELF itself is: the
//! same call sites at the same addresses. Built here from tiny.c and tiny_caller.c; no title's file
//! is read.

use std::path::PathBuf;

use atlas_measure::ceilings::Corpus;
use serde_json::Value;

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// Each function's callers, by NID, as `(image, site)` pairs.
fn sites(doc: &Value) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    for (nid, r) in doc["functions"].as_object().into_iter().flatten() {
        for c in r["callers"].as_array().into_iter().flatten() {
            let id = c["id"].as_str().unwrap_or("");
            let (image, at) = id.split_once(':').unwrap_or((id, ""));
            out.push((nid.clone(), image.to_string(), at.to_string()));
        }
    }
    out.sort();
    out
}

/// The SELF and the plain ELF give the same sites under two titles of one PS5 corpus, and nothing
/// is unreadable. The control: the same SELF with its inner ELF header no longer plaintext is
/// listed unreadable and gives no site, so the sites above are the container's reading.
#[test]
fn a_ps5_titles_self_is_swept_as_the_elf_inside_it() {
    let dir = std::env::temp_dir().join(format!("atlas-ps5-title-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let _scratch = Scratch(dir.clone());
    let tiny = atlas_testkit::sce::build_ps5(&dir.join("tiny"), &[]).expect("tiny builds, PS5");
    let options = atlas_measure::ingest::Options {
        library: "libSceTiny".into(),
        firmware: Some("n/a: built from tests/synthetic/tiny.c".into()),
        source_path: Some("tests/synthetic/tiny.c".into()),
        ..Default::default()
    };
    let measured = atlas_measure::ingest::ingest(&tiny, &options).expect("tiny ingests");
    let caller = std::fs::read(
        atlas_testkit::sce::build_caller_ps5(&dir.join("caller")).expect("caller, PS5"),
    )
    .expect("built");
    let wrapped = atlas_testkit::sce::in_self(&caller, [0x5a; 32]);
    let place = |root: &PathBuf, rel: &str, bytes: &[u8]| {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().expect("a parent")).expect("mkdir");
        std::fs::write(p, bytes).expect("written");
    };
    let sweep = |apps: &PathBuf| {
        let mut corpus = Corpus::scan(apps, "two PS5 test titles").expect("scans");
        corpus.platform = atlas_image::sce::Platform::Ps5;
        let request = atlas_measure::corpus::Request {
            id: "test-ps5-self",
            corpus: &corpus,
            budget: None,
        };
        atlas_measure::corpus::ingest(&measured, &request).expect("ingests")
    };

    let apps = dir.join("apps");
    place(&apps, "PPSA00001-app0/eboot.bin", &wrapped);
    place(&apps, "PPSA00002-app0/eboot.bin", &caller);
    let doc = sweep(&apps);
    assert_eq!(
        Vec::<atlas_format::validate::Fault>::new(),
        atlas_format::validate::check_corpus(&doc)
    );
    assert_eq!(Some(&vec![]), doc["corpus"]["unreadable"].as_array());
    let all = sites(&doc);
    let of = |title: &str| -> Vec<(String, String)> {
        all.iter()
            .filter(|(_, image, _)| image.starts_with(title))
            .map(|(nid, _, at)| (nid.clone(), at.clone()))
            .collect()
    };
    assert!(!of("PPSA00002-app0").is_empty(), "{doc:#}");
    assert_eq!(of("PPSA00002-app0"), of("PPSA00001-app0"));

    // The control.
    let mut sealed = wrapped.clone();
    let base = 0x20 + 0x20 * usize::from(u16::from_le_bytes([sealed[0x18], sealed[0x19]]));
    sealed[base] ^= 0xff;
    let other = dir.join("sealed");
    place(&other, "PPSA00001-app0/eboot.bin", &sealed);
    let doc = sweep(&other);
    let unreadable = doc["corpus"]["unreadable"].to_string();
    assert!(
        unreadable.contains("PPSA00001-app0/eboot.bin") && unreadable.contains("not plaintext"),
        "{unreadable}"
    );
    assert!(sites(&doc).is_empty(), "{doc:#}");
}
