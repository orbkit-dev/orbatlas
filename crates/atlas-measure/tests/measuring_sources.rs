// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-99: the measuring digest (build.rs) covers every module the ingest and the sweep
//! reach. The reach is derived from the code, the `crate::<module>` paths each reached module names
//! outside its tests and its string literals, and the `atlas_shared::`, `atlas_format::`,
//! `atlas_external::`, `atlas_image::` and `atlas_probe::` paths into the crates beside it, and a
//! module's parts in files of their own, so a module that starts to
//! decide a measurement cannot stay out of the digest. atlas-probe and atlas-image are hashed whole.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[allow(dead_code)]
#[path = "../build.rs"]
mod build;

/// Where the ingest, the corpora and the sweep enter this crate.
const ROOTS: &[&str] = &["ingest", "ceilings", "corpus"];

/// The crates of ours a path may name, as written in code and as a directory.
const CRATES: &[(&str, &str)] = &[
    ("atlas_shared", "atlas-shared"),
    ("atlas_format", "atlas-format"),
    ("atlas_external", "atlas-external"),
    ("atlas_image", "atlas-image"),
    ("atlas_probe", "atlas-probe"),
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the workspace")
}

/// `source` without its comments, its string literals and its `#[cfg(test)] mod … { … }` blocks.
fn outside_tests(source: &str) -> String {
    let mut code = String::new();
    let mut lines = source.lines();
    while let Some(line) = lines.next() {
        if line.trim() == "#[cfg(test)]" {
            let item = lines.next().unwrap_or_default();
            assert!(
                item.starts_with("mod ") && item.ends_with('{'),
                "a #[cfg(test)] item that is not a top-level mod: {item:?}"
            );
            for inner in lines.by_ref() {
                if inner == "}" {
                    break;
                }
            }
            continue;
        }
        code.push_str(line);
        code.push('\n');
    }
    // Strings and comments, skipped as the lexer would: a string's text is not a path.
    let (mut out, mut chars) = (String::new(), code.chars().peekable());
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                while let Some(d) = chars.next() {
                    match d {
                        '\\' => {
                            chars.next();
                        }
                        '"' => break,
                        _ => {}
                    }
                }
            }
            '\'' if chars.peek() == Some(&'"') => {
                chars.next();
                chars.next();
            }
            '/' if chars.peek() == Some(&'/') => {
                for d in chars.by_ref() {
                    if d == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            _ => out.push(c),
        }
    }
    out
}

/// A module as `(crate directory, module)`, `lib` for the crate's root.
type Module = (String, String);

/// Whether `module` is a file of `krate`'s `src/`, by its exact name.
fn is_module(krate: &str, module: &str) -> bool {
    std::fs::read_dir(root().join("crates").join(krate).join("src"))
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| e.file_name().to_string_lossy() == format!("{module}.rs"))
}

/// The modules `source`, a module of `krate`, names.
fn named(krate: &str, source: &str) -> BTreeSet<Module> {
    let code = outside_tests(source);
    assert!(!code.contains("crate::{"), "a grouped crate:: import");
    for m in ["include_bytes!", "include_str!", "include!"] {
        assert!(
            !code.contains(m),
            "{m} reads a file the digest does not list"
        );
    }
    let mut out = BTreeSet::new();
    let prefixes = std::iter::once(("crate", krate)).chain(CRATES.iter().copied());
    for (path, dir) in prefixes {
        let token = format!("{path}::");
        for (i, _) in code.match_indices(&token) {
            let before = code[..i].chars().next_back();
            if before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') {
                continue;
            }
            let name: String = code[i + token.len()..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            let module = if is_module(dir, &name) {
                name
            } else {
                "lib".to_string()
            };
            out.insert((dir.to_string(), module));
        }
    }
    out
}

/// The submodules `source`, a module other than a crate's root, declares in a file of their own
/// (`mod gates;` in ingest.rs is ingest/gates.rs): a part of the module, reached with it. A crate
/// root's are not, since each is reached only by a path that names it.
fn parts((krate, m): &Module, source: &str) -> Vec<Module> {
    if m == "lib" {
        return Vec::new();
    }
    outside_tests(source)
        .lines()
        .filter_map(|l| {
            let l = l.trim();
            let l = l
                .strip_prefix("pub(crate) ")
                .or(l.strip_prefix("pub "))
                .unwrap_or(l);
            let name = l.strip_prefix("mod ")?.strip_suffix(';')?;
            Some((krate.clone(), format!("{m}/{name}")))
        })
        .collect()
}

/// Every module reached from `roots`, reading each module's source through `read`.
fn reach(roots: &[Module], read: &dyn Fn(&Module) -> String) -> BTreeSet<Module> {
    let mut seen = BTreeSet::new();
    let mut todo: Vec<Module> = roots.to_vec();
    while let Some(m) = todo.pop() {
        if seen.insert(m.clone()) {
            let source = read(&m);
            todo.extend(parts(&m, &source));
            todo.extend(named(&m.0, &source));
        }
    }
    seen
}

fn module((krate, m): &Module) -> String {
    let path = root()
        .join("crates")
        .join(krate)
        .join("src")
        .join(format!("{m}.rs"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn roots() -> Vec<Module> {
    ROOTS
        .iter()
        .map(|r| ("atlas-measure".to_string(), r.to_string()))
        .collect()
}

/// The reached modules, as build.rs lists them: those of the crates not hashed whole.
fn listed(reached: &BTreeSet<Module>) -> BTreeSet<String> {
    reached
        .iter()
        .filter(|(k, _)| !build::CRATES_WHOLE.contains(&k.as_str()))
        .map(|(k, m)| format!("{k}/{m}"))
        .collect()
}

fn collect(dir: &Path, into: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            collect(&path, into);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let rel = path.strip_prefix(root()).expect("under the root");
            into.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

/// The reached modules and whole crates' sources that `hashed` leaves out.
fn uncovered(reached: &BTreeSet<Module>, hashed: &[&str]) -> Vec<String> {
    let mut want: Vec<String> = reached
        .iter()
        .filter(|(k, _)| !build::CRATES_WHOLE.contains(&k.as_str()))
        .map(|(k, m)| format!("crates/{k}/src/{m}.rs"))
        .collect();
    for krate in build::CRATES_WHOLE {
        collect(&root().join("crates").join(krate).join("src"), &mut want);
    }
    want.into_iter()
        .filter(|w| !hashed.contains(&w.as_str()))
        .collect()
}

fn hashed() -> Vec<&'static str> {
    atlas_measure::ingest::MEASURING_SOURCES
        .split(';')
        .collect()
}

#[test]
fn the_digest_hashes_every_module_the_ingest_and_the_sweep_reach() {
    let reached = reach(&roots(), &module);
    // Not vacuous: modules of every kind are reached, and the validator and the klog are not.
    for (k, m) in [
        ("atlas-measure", "hints"),
        ("atlas-external", "freebsd_man"),
        ("atlas-shared", "lib"),
        ("atlas-image", "callsites"),
        ("atlas-probe", "probe"),
    ] {
        assert!(
            reached.contains(&(k.to_string(), m.to_string())),
            "{k}/{m} not reached: {reached:?}"
        );
    }
    for m in ["validate", "hardware"] {
        assert!(
            !reached.contains(&("atlas-measure".to_string(), m.to_string())),
            "{reached:?}"
        );
    }
    let missing = uncovered(&reached, &hashed());
    assert!(missing.is_empty(), "build.rs does not hash {missing:?}");
    // And build.rs hashes nothing it does not need to, so a validator edit does not move the digest.
    let listed_in_build: BTreeSet<String> = build::MODULES.iter().map(|m| m.to_string()).collect();
    assert_eq!(listed_in_build, listed(&reached));
}

/// The control: each reached module taken out of what was hashed is caught, and a whole crate's
/// file too.
#[test]
fn a_reached_module_left_out_of_the_digest_is_caught() {
    let reached = reach(&roots(), &module);
    let all = hashed();
    for (k, m) in reached
        .iter()
        .filter(|(k, _)| !build::CRATES_WHOLE.contains(&k.as_str()))
    {
        let path = format!("crates/{k}/src/{m}.rs");
        let fewer: Vec<&str> = all.iter().copied().filter(|h| *h != path).collect();
        assert_eq!(uncovered(&reached, &fewer), vec![path]);
    }
    for path in [
        "crates/atlas-probe/src/probe.rs",
        "crates/atlas-image/src/image.rs",
    ] {
        let fewer: Vec<&str> = all.iter().copied().filter(|h| *h != path).collect();
        assert_eq!(uncovered(&reached, &fewer), vec![path.to_string()]);
    }
}

/// The derivation follows paths through modules and crates, and a module's parts in files of their
/// own, and ignores those in tests, comments and strings.
#[test]
fn the_reach_follows_code_and_not_tests_comments_or_strings() {
    let files = |m: &Module| -> String {
        match (m.0.as_str(), m.1.as_str()) {
            ("atlas-measure", "ingest") => {
                "use crate::ceilings;\n// crate::corpus\nconst S: &str = \"crate::gates\";\n\
                 #[cfg(test)]\nmod tests {\n    use crate::hints;\n}\n"
            }
            ("atlas-measure", "ceilings") => {
                "mod cache;\nfn f() { atlas_shared::nid(\"x\"); }\n#[cfg(test)]\nmod tests {\n    mod t;\n}\n"
            }
            ("atlas-measure", "ceilings/cache") => "fn g() { crate::variadic::f(); }\n",
            _ => "",
        }
        .to_string()
    };
    let got = reach(
        &[("atlas-measure".to_string(), "ingest".to_string())],
        &files,
    );
    let want: BTreeSet<Module> = [
        ("atlas-measure", "ingest"),
        ("atlas-measure", "ceilings"),
        ("atlas-measure", "ceilings/cache"),
        ("atlas-measure", "variadic"),
        ("atlas-shared", "lib"),
    ]
    .iter()
    .map(|(k, m)| (k.to_string(), m.to_string()))
    .collect();
    assert_eq!(got, want);
}

/// The digest covers the pinned crates and the compiler, and a listed file that is missing fails.
#[test]
fn the_digest_covers_crates_and_compiler_and_refuses_a_missing_file() {
    let root = root();
    let rustc = "release: 1.95.0\ncommit-hash: 59807616e1fa2540724bd5b6a39b8f5ec8a2ac1d";
    let real = build::measure(&root, rustc).expect("the workspace");
    for name in build::CRATES {
        assert!(
            real.sources
                .iter()
                .any(|s| s.starts_with(&format!("Cargo.lock:{name} "))),
            "{name}"
        );
    }
    // What this build hashed is what build.rs lists for this workspace.
    let files = |s: &str| {
        s.split(';')
            .filter(|p| !p.starts_with("Cargo.lock:") && *p != "rustc")
            .map(str::to_string)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        files(&real.sources.join(";")),
        files(atlas_measure::ingest::MEASURING_SOURCES)
    );
    let other = build::measure(&root, &rustc.replace("1.95.0", "1.96.0")).expect("the workspace");
    assert_ne!(real.digest, other.digest);
    assert!(build::toolchain("rustc 1.95.0\nhost: x").is_err());
    assert_eq!(
        build::toolchain("rustc 1.95.0\nbinary: rustc\ncommit-hash: c\nhost: x\nrelease: 1.95.0\n"),
        Ok("commit-hash: c\nrelease: 1.95.0".to_string())
    );

    // A copy of the workspace's measured inputs, then one of them taken away.
    let copy = copy_inputs("missing");
    let copied = build::measure(&copy, rustc).expect("the copy");
    assert_eq!(
        copied.digest, real.digest,
        "the digest depends on where the checkout lives"
    );
    let lock = std::fs::read_to_string(root.join("Cargo.lock")).expect("Cargo.lock");
    std::fs::write(
        copy.join("Cargo.lock"),
        lock.replace("name = \"object\"", "name = \"other\""),
    )
    .expect("write");
    let err = build::measure(&copy, rustc)
        .err()
        .expect("an unpinned crate fails");
    assert!(err.contains("object"), "{err}");
    std::fs::write(copy.join("Cargo.lock"), lock).expect("write");
    std::fs::remove_file(copy.join("crates/atlas-measure/src/hints.rs")).expect("rm");
    let err = build::measure(&copy, rustc)
        .err()
        .expect("a missing file fails");
    assert!(err.contains("hints.rs"), "{err}");
    let _ = std::fs::remove_dir_all(&copy);
}

const RUSTC: &str = "release: 1.95.0\ncommit-hash: 59807616e1fa2540724bd5b6a39b8f5ec8a2ac1d";

/// A copy of the workspace's measured inputs (the hashed files, Cargo.lock and the workspace's
/// Cargo.toml) in a directory of its own, `what` naming it.
fn copy_inputs(what: &str) -> PathBuf {
    let root = root();
    let real = build::measure(&root, RUSTC).expect("the workspace");
    let copy = std::env::temp_dir().join(format!(
        "atlas-measure-digest-{what}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&copy);
    let copy_file = |rel: &str| {
        let to = copy.join(rel);
        std::fs::create_dir_all(to.parent().expect("a parent")).expect("mkdir");
        std::fs::copy(root.join(rel), to).expect("copy");
    };
    for s in &real.sources {
        if !s.starts_with("Cargo.lock:") && s != "rustc" {
            copy_file(s);
        }
    }
    copy_file("Cargo.lock");
    copy_file("Cargo.toml");
    copy
}

/// The digest of `copy` after `edit` appended `text` to its file `rel`.
fn digest_with(copy: &Path, rel: &str, text: &str) -> String {
    let path = copy.join(rel);
    let before = std::fs::read_to_string(&path).expect("read");
    std::fs::write(&path, format!("{before}{text}")).expect("write");
    let digest = build::measure(copy, RUSTC).expect("the copy").digest;
    std::fs::write(&path, before).expect("restore");
    digest
}

/// decision-7: what the compiler does not read leaves the digest alone. A source loses its comments
/// and its whitespace runs, and keeps its strings' and literals' text whole.
#[test]
fn a_source_is_hashed_without_its_comments() {
    let cases = [
        ("a  /* x /* nested */ y */\tb // c\n  d", "a b d"),
        ("/// doc\n//! inner\nfn f() {}\n", "fn f() {}"),
        ("let s = \"a // b /* c\";", "let s = \"a // b /* c\";"),
        ("let s = \"q\\\" // x\"; // y", "let s = \"q\\\" // x\";"),
        ("r#\"a \" // b\"# // c", "r#\"a \" // b\"#"),
        ("br\"//\" b\"/*\"", "br\"//\" b\"/*\""),
        ("let c = '\"'; // \"", "let c = '\"';"),
        ("let c = '\\''; // x", "let c = '\\'';"),
        ("fn f<'a>(x: &'a str) // x\n{}", "fn f<'a>(x: &'a str) {}"),
        ("let s = \"two  spaces\n\";", "let s = \"two  spaces\n\";"),
    ];
    for (source, want) in cases {
        assert_eq!(build::code(source).as_deref(), Ok(want), "{source:?}");
    }
    // The control: a comment that never ends, a string that never ends, are refused, not hashed as
    // whatever was read of them.
    assert!(build::code("a /* b").is_err());
    assert!(build::code("a \"b").is_err());
}

/// decision-7: a comment-only edit of a hashed source keeps the digest, and a reindent too. The
/// control: a code edit moves it, and so does an edit inside a string that looks like a comment.
#[test]
fn a_comment_only_edit_keeps_the_digest_and_a_code_edit_moves_it() {
    let copy = copy_inputs("comments");
    let rel = "crates/atlas-measure/src/hints.rs";
    let base = build::measure(&copy, RUSTC).expect("the copy").digest;
    assert_eq!(
        digest_with(
            &copy,
            rel,
            "\n// a comment\n/* a block\n comment */\n/// doc\n\n\n"
        ),
        base
    );
    let probe = "crates/atlas-probe/src/probe.rs";
    assert_eq!(digest_with(&copy, probe, "  // ps4-abi ABI-1\n"), base);
    assert_ne!(digest_with(&copy, rel, "\nconst _X: u8 = 0;\n"), base);
    assert_ne!(digest_with(&copy, probe, "\nconst _X: u8 = 0;\n"), base);
    assert_ne!(
        digest_with(&copy, rel, "\nconst _S: &str = \"a // b\";\n"),
        digest_with(&copy, rel, "\nconst _S: &str = \"a \";\n"),
    );
    let _ = std::fs::remove_dir_all(&copy);
}

/// ATL-7.7: of a whole-hashed crate's Cargo.toml only `[package] edition` and `[dependencies]` are
/// hashed. A dev-dependency added, or a comment, keeps the digest; the control: a normal dependency
/// added moves it, an edition changed moves it, and a table the digest does not know is refused.
#[test]
fn a_dev_dependency_keeps_the_digest_and_a_dependency_moves_it() {
    let copy = copy_inputs("manifest");
    let rel = "crates/atlas-probe/Cargo.toml";
    let base = build::measure(&copy, RUSTC).expect("the copy").digest;
    let path = copy.join(rel);
    let text = std::fs::read_to_string(&path).expect("read");
    let with = |edited: String| {
        std::fs::write(&path, edited).expect("write");
        let got = build::measure(&copy, RUSTC);
        std::fs::write(&path, &text).expect("restore");
        got
    };
    assert!(text.contains("\n[dev-dependencies]\n") && text.contains("\n[dependencies]\n"));
    let dev = text.replace(
        "\n[dev-dependencies]\n",
        "\n[dev-dependencies]\nitoa = \"1\"\n",
    );
    assert_eq!(with(dev).expect("dev").digest, base);
    assert_eq!(
        with(format!("# a comment\n{text}"))
            .expect("comment")
            .digest,
        base
    );
    let normal = text.replace("\n[dependencies]\n", "\n[dependencies]\nitoa = \"1\"\n");
    assert_ne!(with(normal).expect("normal").digest, base);
    let edition = text.replace("edition.workspace = true", "edition = \"2024\"");
    assert_ne!(edition, text);
    assert_ne!(with(edition).expect("edition").digest, base);
    let err = with(format!("{text}\n[features]\nx = []\n"))
        .err()
        .expect("an unknown table");
    assert!(err.contains("[features]"), "{err}");
    let _ = std::fs::remove_dir_all(&copy);
}

/// pins.toml pins this build's measuring digest (`[orbatlas] measuring_digest`): a change to the
/// measuring code means regenerating measured/ and pinning the new digest. The control: ps4-abi's
/// digest, which the sources differ from, is not this build's.
#[test]
fn pins_toml_pins_this_builds_measuring_digest() {
    let text = std::fs::read_to_string(root().join("pins.toml")).expect("pins.toml");
    let pins: toml::Table = text.parse().expect("pins.toml is TOML");
    let pinned = pins
        .get("orbatlas")
        .and_then(|t| t.get("measuring_digest"))
        .and_then(toml::Value::as_str)
        .expect("pins.toml has [orbatlas] measuring_digest");
    assert_eq!(
        pinned,
        atlas_measure::ingest::MEASURING_DIGEST,
        "[orbatlas] measuring_digest is not this build's: regenerate measured/ and pin it"
    );
    assert_ne!(
        "559afa7d3f0883c9d8c701d68ab98fb873e3a3332aacc5b243cfc9f7fc0a9159",
        atlas_measure::ingest::MEASURING_DIGEST
    );
}
