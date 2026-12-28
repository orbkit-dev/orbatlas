//! pins.toml read, held to the files that pin the same things, and a missing input an error.

use atlas_testkit::pins::{self, Cache, Pins};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    pins::workspace_root()
}

fn text() -> String {
    std::fs::read_to_string(root().join("pins.toml")).expect("pins.toml")
}

/// `root`'s rust-toolchain.toml and linker script copied under a scratch directory, for a control
/// to perturb.
fn copy_of_pinned_files(dir: &Path) {
    let p = Pins::workspace().expect("reads");
    std::fs::create_dir_all(dir.join(Path::new(&p.linker_script.0).parent().expect("a dir")))
        .expect("mkdir");
    for f in ["rust-toolchain.toml", p.linker_script.0.as_str()] {
        std::fs::copy(root().join(f), dir.join(f)).expect("copy");
    }
}

#[test]
fn pins_toml_agrees_with_everything_it_pins() {
    let p = Pins::workspace().expect("reads");
    assert_eq!(p.disagreements(&root()), Vec::<String>::new());
    assert_eq!(
        p.freebsd
            .iter()
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>(),
        ["11", "9"]
    );
    assert!(p.ps4libdoc.branches.contains_key("9.00"));
    assert!(pins::host().is_some_and(|h| p.llvm.archives.contains_key(h)));
}

/// The controls: a drifted channel, and a linker script changed by one byte, are each caught.
#[test]
fn control_a_pin_that_drifted_is_caught() {
    let p = Pins::workspace().expect("reads");
    let drifted = Pins::parse(&text().replace("channel = \"", "channel = \"9")).expect("reads");
    let found = drifted.disagreements(&root());
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("[rust]"), "{found:?}");

    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    copy_of_pinned_files(&dir);
    assert_eq!(
        p.disagreements(&dir),
        Vec::<String>::new(),
        "the copy agrees"
    );
    let script = dir.join(&p.linker_script.0);
    let mut bytes = std::fs::read(&script).expect("read");
    bytes.push(b'\n');
    std::fs::write(&script, bytes).expect("write");
    let found = p.disagreements(&dir);
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("[sce-linker-script]"), "{found:?}");
}

/// The controls of the reader: a short commit, a short sha256 and a missing key are refused, so
/// nothing is fetched at a guess.
#[test]
fn control_an_incomplete_pin_is_refused() {
    let t = text();
    let p = Pins::parse(&t).expect("reads");
    let short = t.replace(&p.freebsd[0].commit, &p.freebsd[0].commit[..12]);
    assert!(Pins::parse(&short)
        .expect_err("refused")
        .contains("[freebsd.11] commit"));
    let sla = t.replace(&p.ghidra.sla_sha256, "b847");
    assert!(Pins::parse(&sla)
        .expect_err("refused")
        .contains("sla_sha256"));
    let untagged = t.replace("tag = \"Ghidra", "tog = \"Ghidra");
    assert!(Pins::parse(&untagged)
        .expect_err("refused")
        .contains("[ghidra] has no tag"));
    let branch = t.replace(&p.ps4libdoc.branches["doc"], "8bff4863");
    assert!(Pins::parse(&branch).expect_err("refused").contains("doc"));
    // ATL-65: sce_symbols' commit whole, and a file to read.
    let names = t.replace(&p.sce_symbols.commit, &p.sce_symbols.commit[..12]);
    assert!(Pins::parse(&names)
        .expect_err("refused")
        .contains("[sce-symbols] commit"));
    let fileless = t.replace(
        "files = [\"ps4_names.txt\", \"ps5_names.txt\", \"aerolib.csv\"]",
        "files = []",
    );
    assert_ne!(fileless, t, "the plant took");
    assert!(Pins::parse(&fileless)
        .expect_err("refused")
        .contains("[sce-symbols] names no files"));
    // atl-107.78: ps5rs's commit and its file's digest whole.
    for (whole, field) in [(&p.ps5rs.commit, "commit"), (&p.ps5rs.sha256, "sha256")] {
        let short = t.replace(whole.as_str(), &whole[..12]);
        let why = Pins::parse(&short).expect_err("refused");
        assert!(why.contains("[ps5rs]") && why.contains(field), "{why}");
    }
    // decision-22: [reference] pins no commit; one written there is refused, not ignored.
    let reference = t.replace(
        &format!("path = {:?}\n", p.reference.path),
        &format!(
            "path = {:?}\ncommit = \"{}\"\n",
            p.reference.path,
            "0".repeat(40)
        ),
    );
    assert_ne!(reference, t, "the plant took");
    assert!(Pins::parse(&reference)
        .expect_err("refused")
        .contains("[reference] pins no commit"));
    let absolute = t.replace(
        &format!("path = {:?}", p.reference.path),
        &format!("path = \"/{}\"", p.reference.path),
    );
    assert_ne!(absolute, t, "the plant took");
    assert!(Pins::parse(&absolute)
        .expect_err("refused")
        .contains("[reference] path"));
}

/// ⚠ The pinned LLVM is there, or this fails: a test that needs it never skips.
#[test]
fn the_pinned_llvm_is_there() {
    let bin = pins::llvm_bin().unwrap_or_else(|e| panic!("{e}"));
    assert!(bin.join("clang").is_file());
}

/// The control: under a home that holds nothing, the LLVM is an error naming the command that
/// fetches it.
#[test]
fn control_a_missing_llvm_is_an_error() {
    let empty = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let p = Pins::workspace().expect("reads");
    let why = pins::llvm_bin_in(&p, &Cache::at(&empty)).expect_err("missing");
    assert!(why.contains("cargo xtask bootstrap"), "{why}");
    assert!(why.starts_with(&format!("no {}", empty.display())), "{why}");
}
