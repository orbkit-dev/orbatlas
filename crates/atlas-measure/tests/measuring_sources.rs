// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-99: the measuring digest (build.rs) covers every module the ingest and the sweep
//! reach. The reach is derived from the code, the `crate::<module>` paths each reached module names
//! outside its tests and its string literals, and the `atlas_shared::`, `atlas_format::`,
//! `atlas_external::`, `atlas_image::` and `atlas_probe::` paths into the crates beside it, and a
//! module's parts in files of their own, so a module that starts to
//! decide a measurement cannot stay out of the digest. atlas-probe and atlas-image are hashed whole.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[allow(dead_code)]
#[path = "../build.rs"]
mod build;

/// Where the ingest, the corpora, the sweep, and the identity (ATL-100.5) and reach (atl-107.87)
/// kinds' files enter this crate.
const ROOTS: &[&str] = &["ingest", "ceilings", "corpus", "identity", "reach"];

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
            let item = lines
                .by_ref()
                .find(|line| !line.trim().starts_with("#["))
                .unwrap_or_default();
            assert!(
                item.starts_with("mod ") && (item.ends_with('{') || item.ends_with(';')),
                "a #[cfg(test)] item that is not a top-level mod: {item:?}"
            );
            if item.ends_with(';') {
                continue;
            }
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
    let listed_in_build: BTreeSet<String> =
        build::modules().iter().map(|m| m.to_string()).collect();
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
    let external_test = "#[cfg(test)]\n#[path = \"fixture.rs\"]\nmod fixture_temp;\n";
    assert!(outside_tests(external_test).trim().is_empty());
    // Control: without cfg(test), the module is part of production reach.
    let control = external_test.replace("#[cfg(test)]\n", "");
    assert!(outside_tests(&control).contains("mod fixture_temp;"));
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
fn copy_inputs(_what: &str) -> atlas_testkit::temp::TempDir {
    let root = root();
    let real = build::measure(&root, RUSTC).expect("the workspace");
    let copy = atlas_testkit::temp::TempDir::new().expect("fixture directory");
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

/// Each kind's digest this build makes its files at, by build.rs's name of it.
fn kind_digests() -> BTreeMap<String, String> {
    atlas_measure::ingest::KIND_DIGESTS
        .split(';')
        .filter_map(|e| e.split_once('='))
        .map(|(k, d)| (k.to_string(), d.to_string()))
        .collect()
}

/// decision-26: pins.toml pins each kind's digest (`[measuring]`): a change to the code a kind is
/// made from means regenerating measured/ and pinning the kind's new digest. The control: a pin of
/// one kind changed is not this build's.
#[test]
fn pins_toml_pins_each_kinds_digest() {
    let text = std::fs::read_to_string(root().join("pins.toml")).expect("pins.toml");
    let pins: toml::Table = text.parse().expect("pins.toml is TOML");
    let pinned: BTreeMap<String, String> = pins
        .get("measuring")
        .and_then(toml::Value::as_table)
        .expect("pins.toml has [measuring]")
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_string()))
        .collect();
    let built = kind_digests();
    assert_eq!(
        pinned, built,
        "[measuring] is not this build's digests: regenerate measured/ (measure --all regenerates \
         the kinds whose digest moved) and pin them"
    );
    let mut other = pinned.clone();
    other.insert("values".into(), "0".repeat(64));
    assert_ne!(other, built);
    // Every kind of a library's files and of a corpus's has its digest, and the identity kind's
    // (decision-31) and the reach kind's (atl-107.87), and nothing else does.
    let named: BTreeSet<String> = atlas_format::layout::LIBRARY_KINDS
        .iter()
        .map(|k| k.to_string())
        .chain(
            atlas_format::layout::CORPUS_KINDS
                .iter()
                .map(|k| format!("callers/{k}")),
        )
        .chain([
            atlas_format::identity::KIND.to_string(),
            atlas_format::reach::KIND.to_string(),
        ])
        .collect();
    assert_eq!(named, built.keys().cloned().collect::<BTreeSet<_>>());
}

/// What is wrong with `groups` and `kinds` as build.rs cuts the code: a module in two groups or in
/// none of an existing file, a kind not made from base or from a group there is not, a kind read
/// before it is made, a group no kind is made from.
fn cut_faults(groups: &[(&str, &[&str])], kinds: &[(&str, &[&str], &[&str])]) -> Vec<String> {
    let mut faults = Vec::new();
    let mut seen: BTreeMap<&str, &str> = BTreeMap::new();
    for (g, modules) in groups {
        for m in modules.iter() {
            if let Some(other) = seen.insert(m, g) {
                faults.push(format!("{m} is in {other} and {g}"));
            }
            let (k, module) = m.split_once('/').expect("<crate>/<module>");
            if !root()
                .join("crates")
                .join(k)
                .join("src")
                .join(format!("{module}.rs"))
                .is_file()
            {
                faults.push(format!("{m}: no such module"));
            }
        }
    }
    let names: BTreeSet<&str> = groups.iter().map(|(g, _)| *g).collect();
    let mut made = BTreeSet::new();
    let mut used = BTreeSet::new();
    for (kind, of, reads) in kinds {
        if !of.contains(&"base") {
            faults.push(format!("{kind} is not made from base"));
        }
        for g in of.iter() {
            used.insert(*g);
            if !names.contains(g) {
                faults.push(format!("{kind} is made from {g}, no group"));
            }
        }
        for r in reads.iter() {
            if !made.contains(r) {
                faults.push(format!("{kind} reads {r} before it is made"));
            }
        }
        made.insert(*kind);
    }
    for g in names.difference(&used) {
        faults.push(format!("no kind is made from {g}"));
    }
    faults
}

/// decision-26: the groups cut the measuring code apart, a module in one group each, and every
/// kind is made from base and from groups there are. The control: a module put in a second group,
/// a kind not made from base, and a kind read before it is made are each caught.
#[test]
fn the_groups_cut_the_code_once_and_every_kind_is_made_from_base() {
    assert_eq!(
        cut_faults(build::GROUPS, build::KINDS),
        Vec::<String>::new()
    );
    let mut twice: Vec<(&str, &[&str])> = build::GROUPS.to_vec();
    twice.push(("twice", &["atlas-measure/ingest/values"]));
    let kinds: Vec<(&str, &[&str], &[&str])> = build::KINDS
        .iter()
        .copied()
        .chain([("twice", &["base", "twice"][..], &[][..])])
        .collect();
    assert_eq!(
        cut_faults(&twice, &kinds),
        vec!["atlas-measure/ingest/values is in values and twice".to_string()]
    );
    let no_base = [("core", &["core"][..], &[][..])];
    let only_core: Vec<(&str, &[&str])> = vec![("core", &["atlas-measure/variadic"][..])];
    assert_eq!(
        cut_faults(&only_core, &no_base),
        vec!["core is not made from base".to_string()]
    );
    let early = [
        ("callers/core", &["base"][..], &["core"][..]),
        ("core", &["base"][..], &[][..]),
    ];
    let base: Vec<(&str, &[&str])> = vec![("base", &["atlas-measure/ingest"][..])];
    assert_eq!(
        cut_faults(&base, &early),
        vec!["callers/core reads core before it is made".to_string()]
    );
}

/// The sweep's cache is keyed by what the sweep reaches (build.rs's SWEEP, and the whole crates):
/// an entry is read only by the code that wrote it. Derived from the code, so a module that
/// starts to decide a site's readings cannot stay out of the key; and nothing more, so an edit of
/// the ingest leaves the cache warm. The control: a reached module left out is caught, and so is
/// one listed that the sweep does not reach.
#[test]
fn the_sweeps_cache_key_is_what_the_sweep_reaches() {
    let reached = reach(
        &[("atlas-measure".to_string(), "ceilings".to_string())],
        &module,
    );
    let listed_in_build: BTreeSet<String> = build::SWEEP.iter().map(|m| m.to_string()).collect();
    assert_eq!(listed_in_build, listed(&reached));
    let mut fewer = listed_in_build.clone();
    fewer.remove("atlas-measure/ceilings/readings");
    assert_ne!(fewer, listed(&reached));
    let mut more = listed_in_build;
    more.insert("atlas-measure/ingest".to_string());
    assert_ne!(more, listed(&reached));
}

/// The digests of `copy` after `text` was appended to its file `rel`.
fn measured_with(copy: &Path, rel: &str, text: &str) -> build::Measuring {
    let path = copy.join(rel);
    let before = std::fs::read_to_string(&path).expect("read");
    std::fs::write(&path, format!("{before}{text}")).expect("write");
    let got = build::measure(copy, RUSTC).expect("the copy");
    std::fs::write(&path, before).expect("restore");
    got
}

/// decision-26: a change to the code of one group moves the digest of each kind made from it and
/// no other's, and the sweep's only where the sweep reaches it. The control: a change to base's
/// code moves every kind's digest.
#[test]
fn a_change_to_one_groups_code_moves_only_the_kinds_made_from_it() {
    let copy = copy_inputs("groups");
    let base = build::measure(&copy, RUSTC).expect("the copy");
    let all: BTreeSet<String> = base.kinds.keys().cloned().collect();
    let moved = |rel: &str| -> (BTreeSet<String>, bool) {
        let m = measured_with(&copy, rel, "\nconst _X: u8 = 0;\n");
        let kinds = m
            .kinds
            .iter()
            .filter(|(k, d)| base.kinds.get(*k) != Some(*d))
            .map(|(k, _)| k.clone())
            .collect();
        (kinds, m.sweep != base.sweep)
    };
    let set = |ks: &[&str]| ks.iter().map(|k| k.to_string()).collect::<BTreeSet<_>>();
    assert_eq!(
        moved("crates/atlas-measure/src/ingest/values.rs"),
        (set(&["values", "callers/values"]), false)
    );
    // The walk is the identity kind's too: a body's one jump is read by its flow.
    assert_eq!(
        moved("crates/atlas-probe/src/values/walk.rs"),
        (set(&["values", "callers/values", "identity"]), true)
    );
    // decision-31: the identity kind's own code moves its digest alone.
    for rel in [
        "crates/atlas-measure/src/identity.rs",
        "crates/atlas-measure/src/identity/body.rs",
        "crates/atlas-measure/src/identity/classes.rs",
        "crates/atlas-measure/src/identity/file.rs",
        "crates/atlas-format/src/identity.rs",
    ] {
        assert_eq!(moved(rel), (set(&["identity"]), false), "{rel}");
    }
    // atl-107.87: so does the reach kind's.
    for rel in [
        "crates/atlas-measure/src/reach.rs",
        "crates/atlas-measure/src/reach/ceiling.rs",
        "crates/atlas-measure/src/reach/copy.rs",
        "crates/atlas-measure/src/reach/file.rs",
        "crates/atlas-measure/src/reach/value.rs",
        "crates/atlas-measure/src/reach/walk.rs",
        "crates/atlas-format/src/reach.rs",
    ] {
        assert_eq!(moved(rel), (set(&["reach"]), false), "{rel}");
    }
    assert_eq!(
        moved("crates/atlas-measure/src/globals.rs"),
        (set(&["globals", "structures"]), false)
    );
    assert_eq!(
        moved("crates/atlas-measure/src/corpus.rs"),
        (
            set(&["callers/core", "callers/structures", "callers/values"]),
            false
        )
    );
    // ATL-88 stage 2: the kernel kind's own code moves its digest, and the identity kind's, whose
    // bodies' strings are read by the kernel group's atlas-image strings (decision-31), and no
    // other's.
    for rel in [
        "crates/atlas-measure/src/kernel.rs",
        "crates/atlas-measure/src/kernel/stubs.rs",
        "crates/atlas-measure/src/kernel/imports.rs",
    ] {
        assert_eq!(moved(rel), (set(&["kernel", "identity"]), false), "{rel}");
    }
    // atlas-image is hashed whole, so the sweep, which may run any of it, moves with its strings.
    assert_eq!(
        moved("crates/atlas-image/src/strings.rs"),
        (set(&["kernel", "identity"]), true)
    );
    // core's code moves the kernel kind too: its stubs and stub calls are core's wrappers' readings;
    // and the reach kind, which reads the core files (atl-107.87).
    let core = set(&[
        "core",
        "gates",
        "kernel",
        "reach",
        "structures",
        "callers/core",
        "callers/structures",
        "callers/values",
    ]);
    assert_eq!(
        moved("crates/atlas-measure/src/variadic.rs"),
        (core.clone(), false)
    );
    assert_eq!(moved("crates/atlas-measure/src/wrappers.rs"), (core, false));
    // The ingest is base's: every kind moves, and the sweep, which does not reach it, keeps its key.
    assert_eq!(
        moved("crates/atlas-measure/src/ingest.rs"),
        (all.clone(), false)
    );
    assert_eq!(
        moved("crates/atlas-measure/src/ceilings/image.rs"),
        (
            set(&[
                "core",
                "structures",
                "values",
                "reach",
                "callers/core",
                "callers/structures",
                "callers/values"
            ]),
            true
        )
    );
    assert_eq!(moved("crates/atlas-probe/src/probe.rs"), (all, true));
    let _ = std::fs::remove_dir_all(&copy);
}
