// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! atlas-probe holds no platform knowledge (ps4-abi's rule, docs/architecture.md rule 4): no word
//! that names the platform, its vendor or its identifiers appears in its sources or its manifest.
//! What it needs about an image arrives as a `LoadSpec`. Its tests may name the functions their
//! fixtures imitate; the crate may not.

use std::path::{Path, PathBuf};

/// The words, lower case, matched against every run of alphanumeric characters (`PlayStation`) and
/// against its parts at each lower-to-upper case change (`sceKernelOpen` is `sce`, `Kernel`, `Open`).
const PLATFORM: &[&str] = &["sce", "nid", "nids", "playstation", "sony", "orbis"];

/// Each alphanumeric run of `text`, lower case, and its case-change parts where there are several.
fn words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for run in text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|r| !r.is_empty())
    {
        out.push(run.to_lowercase());
        let mut parts = Vec::new();
        let mut part = String::new();
        let mut prev_lower = false;
        for c in run.chars() {
            if prev_lower && c.is_uppercase() {
                parts.push(std::mem::take(&mut part).to_lowercase());
            }
            part.push(c);
            prev_lower = c.is_lowercase();
        }
        if !parts.is_empty() {
            parts.push(part.to_lowercase());
            out.extend(parts);
        }
    }
    out
}

/// Every `file:line: word` of `PLATFORM` in `files`.
fn platform_words(files: &[PathBuf]) -> Vec<String> {
    let mut found = Vec::new();
    for f in files {
        let text = std::fs::read_to_string(f).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        for (n, line) in text.lines().enumerate() {
            for w in words(line) {
                if PLATFORM.contains(&w.as_str()) {
                    found.push(format!("{}:{}: {w}", f.display(), n + 1));
                }
            }
        }
    }
    found
}

/// The crate's manifest and every file under `src`.
fn sources(root: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, into: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
            let path = e.expect("a directory entry").path();
            if path.is_dir() {
                walk(&path, into);
            } else {
                into.push(path);
            }
        }
    }
    let mut files = vec![root.join("Cargo.toml")];
    walk(&root.join("src"), &mut files);
    files.sort();
    files
}

#[test]
fn no_platform_word_in_the_crate() {
    let files = sources(Path::new(env!("CARGO_MANIFEST_DIR")));
    assert!(
        files.iter().any(|f| f.ends_with("src/probe.rs")),
        "{files:?}"
    );
    assert_eq!(platform_words(&files), Vec::<String>::new());
}

#[test]
fn control_a_planted_platform_word_is_found() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("platform-free");
    std::fs::create_dir_all(dir.join("src")).expect("mkdir");
    std::fs::copy(root.join("Cargo.toml"), dir.join("Cargo.toml")).expect("copy");
    let probe = std::fs::read_to_string(root.join("src/probe.rs")).expect("probe.rs");
    for planted in [
        "const X: u32 = 0; // sceKernelOpen",
        "// SCE_KERNEL_ERROR",
        "/// a NID's hash",
        "// PlayStation",
        "// Sony's layout",
    ] {
        std::fs::write(dir.join("src/probe.rs"), format!("{probe}\n{planted}\n")).expect("write");
        let found = platform_words(&sources(&dir));
        assert_eq!(found.len(), 1, "{planted}: {found:?}");
    }
    // And a word that merely contains one is not one.
    std::fs::write(
        dir.join("src/probe.rs"),
        format!("{probe}\n// unidentified scenes\n"),
    )
    .expect("write");
    assert_eq!(platform_words(&sources(&dir)), Vec::<String>::new());
}
