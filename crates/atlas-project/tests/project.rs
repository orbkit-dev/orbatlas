//! The project file (docs/project-file.md): creating, opening and checking a project, over scratch
//! repositories and stores, each check with its control.

mod support;

use std::path::Path;

use atlas_project::project::{Needs, FORMAT};
use atlas_project::{Finding, Pin, Project, ProjectFile, Store, Tool, PROJECT_FILE};
use support::{elf, says, write, Scratch};

fn tool(digest: char) -> Tool {
    Tool {
        commit: "a".repeat(40),
        measuring_digest: digest.to_string().repeat(64),
    }
}

/// A project file the way orbdata's will look: every section filled.
const FULL: &str = r#"
format = 1

[orbatlas]
commit = "1a80b8a0000000000000000000000000000000aa"
measuring_digest = "559afa7d3f0883c9d8c701d68ab98fb873e3a3332aacc5b243cfc9f7fc0a9159"

[data]
measured = "measured"
external = "external"
names = "names"
annotations = "annotations"
sets = "sets"
hardware = "hardware"

[store]
needs = ["ps4/firmware/1.00", "ps5/firmware/7.00", "ps4/callers/npxs", "hardware"]

[pins.freebsd-11]
source = "https://github.com/freebsd/freebsd-src"
commit = "5ed7eb0d97ba4436218e810f61bd059acba984c2"
note = "stable/11"

[pins.ps4libdoc]
source = "https://github.com/idc/ps4libdoc"
commits = "external/ps4libdoc/source.json"
"#;

fn parse(text: &str) -> Result<ProjectFile, String> {
    ProjectFile::parse(Path::new(PROJECT_FILE), text).map_err(|e| e.0)
}

#[test]
fn create_writes_the_file_and_the_directories_and_open_reads_back_the_same() {
    let s = Scratch::new("create");
    let root = s.0.join("orbdata");
    // An existing data tree is kept.
    write(&root.join("names/libkernel.yaml"), b"x: 1\n");
    let made = Project::create(&root, tool('b')).expect("made");
    for dir in [
        "measured",
        "external",
        "names",
        "annotations",
        "sets",
        "hardware",
    ] {
        assert!(root.join(dir).is_dir(), "{dir}");
    }
    assert_eq!(
        b"x: 1\n".to_vec(),
        std::fs::read(root.join("names/libkernel.yaml")).expect("kept")
    );
    let opened = Project::open(&root).expect("opened");
    assert_eq!(made, opened);
    assert_eq!(FORMAT, opened.file.format);
    assert_eq!(Some(root.join("measured")), opened.dir("measured"));
    assert_eq!(None, opened.dir("include"));
    // Controls: a second create is refused and the file untouched; a directory with no project
    // file is not a project.
    let before = std::fs::read(root.join(PROJECT_FILE)).expect("the file");
    assert!(Project::create(&root, tool('c'))
        .expect_err("again")
        .0
        .contains("a project already"));
    assert_eq!(
        before,
        std::fs::read(root.join(PROJECT_FILE)).expect("unchanged")
    );
    assert!(Project::open(&s.0)
        .expect_err("not a project")
        .0
        .contains("is not a project"));
    // A tool that is not a commit and a digest makes no project.
    let bad = Tool {
        commit: "HEAD".into(),
        measuring_digest: "b".repeat(64),
    };
    assert!(Project::create(&s.0.join("bad"), bad).is_err());
    assert!(!s.0.join("bad").join(PROJECT_FILE).exists());
}

#[test]
fn a_full_file_parses_and_saves_to_text_that_parses_to_the_same() {
    let file = parse(FULL).expect("parses");
    assert_eq!(4, file.store.needs.len());
    assert_eq!(
        Some("external/ps4libdoc/source.json"),
        file.pins["ps4libdoc"].commits.as_deref()
    );
    let text = file.to_toml().expect("written");
    assert_eq!(Ok(file), parse(&text));
}

#[test]
fn each_break_of_the_format_is_refused_and_named() {
    assert!(parse(FULL).is_ok(), "the control: the unbroken file parses");
    let cases: &[(&str, &str, &str)] = &[
        ("format = 1", "format = 2", "format 2 is not 1"),
        ("[store]", "[stores]", "unknown field"),
        ("note = \"stable/11\"", "notes = \"x\"", "unknown field"),
        ("hardware = \"hardware\"\n", "", "missing field"),
        (
            "commit = \"1a80b8a",
            "commit = \"1A80B8A",
            "orbatlas.commit",
        ),
        (
            "measuring_digest = \"559a",
            "measuring_digest = \"59a",
            "measuring_digest",
        ),
        ("sets = \"sets\"", "sets = \"../sets\"", "data.sets"),
        ("sets = \"sets\"", "sets = \"/sets\"", "data.sets"),
        ("sets = \"sets\"", "sets = \"names\"", "named twice"),
        (
            "\"hardware\"]",
            "\"hardware\", \"hardware\"]",
            "given twice",
        ),
        (
            "\"ps4/callers/npxs\"",
            "\"ps4/callers/npxs/x\"",
            "store.needs",
        ),
        (
            "commit = \"5ed7",
            "commit = \"5ed",
            "pins.freebsd-11.commit",
        ),
        (
            "commits = \"external",
            "commits = \"/external",
            "pins.ps4libdoc.commits",
        ),
        (
            "commit = \"5ed7eb0d97ba4436218e810f61bd059acba984c2\"\n",
            "",
            "pins.freebsd-11 pins nothing",
        ),
        ("[pins.freebsd-11]", "[pins.FreeBSD]", "a pin's name"),
    ];
    for (from, to, said) in cases {
        let broken = FULL.replacen(from, to, 1);
        assert_ne!(broken, FULL, "the plant {from:?} took");
        let e = parse(&broken).expect_err(&format!("{from:?} -> {to:?} is refused"));
        assert!(e.contains(said), "{from:?} -> {to:?}: {e}");
    }
}

/// A project that needs `ps4/firmware/1.00` and one pin's file, with a store configured in the
/// scratch home that holds it.
fn checked(s: &Scratch) -> (Project, Store) {
    let root = s.0.join("orbdata");
    let mut p = Project::create(&root, tool('b')).expect("made");
    p.file.store = Needs {
        needs: vec!["ps4/firmware/1.00".into()],
        ..Needs::default()
    };
    p.file.pins.insert(
        "ps4libdoc".into(),
        Pin {
            source: "https://github.com/idc/ps4libdoc".into(),
            commits: Some("external/ps4libdoc/source.json".into()),
            ..Pin::default()
        },
    );
    p.save().expect("saved");
    write(&root.join("external/ps4libdoc/source.json"), b"{}\n");
    let store = Store::init(&s.store()).expect("made");
    s.locator().configure(&store).expect("configured");
    write(
        &s.0.join("dump/system/common/lib/libSceTiny.sprx"),
        &elf(b"tiny"),
    );
    store
        .add_firmware(&s.0.join("dump"), "ps4", "1.00", &says("ps4", None))
        .expect("added");
    (Project::open(&root).expect("opened"), store)
}

#[test]
fn check_passes_when_everything_agrees_and_names_each_disagreement() {
    let s = Scratch::new("check");
    let (p, store) = checked(&s);
    assert_eq!(Vec::<Finding>::new(), p.check(&tool('b'), &s.locator()));
    // Another commit with the same measuring code is no finding: the commit is provenance.
    let later = Tool {
        commit: "c".repeat(40),
        ..tool('b')
    };
    assert_eq!(Vec::<Finding>::new(), p.check(&later, &s.locator()));
    // Another measuring digest is.
    assert_eq!(
        vec![Finding::Digest {
            recorded: "b".repeat(64),
            running: "d".repeat(64),
        }],
        p.check(&tool('d'), &s.locator())
    );
    // A data directory gone.
    std::fs::remove_dir(p.root.join("sets")).expect("removed");
    assert_eq!(
        vec![Finding::MissingDirectory {
            role: "sets".into(),
            path: p.root.join("sets"),
        }],
        p.check(&tool('b'), &s.locator())
    );
    std::fs::create_dir(p.root.join("sets")).expect("back");
    // ATL-13: no annotations/ is no annotations, and no finding.
    std::fs::remove_dir_all(p.root.join("annotations")).expect("removed");
    assert_eq!(Vec::<Finding>::new(), p.check(&tool('b'), &s.locator()));
    // Control: annotations/ that is a file is one.
    write(&p.root.join("annotations"), b"");
    assert_eq!(
        vec![Finding::MissingDirectory {
            role: "annotations".into(),
            path: p.root.join("annotations"),
        }],
        p.check(&tool('b'), &s.locator())
    );
    std::fs::remove_file(p.root.join("annotations")).expect("removed");
    std::fs::create_dir(p.root.join("annotations")).expect("back");
    // A pin's file gone.
    let pinned = p.root.join("external/ps4libdoc/source.json");
    std::fs::remove_file(&pinned).expect("removed");
    assert_eq!(
        vec![Finding::MissingPinFile {
            pin: "ps4libdoc".into(),
            path: pinned.clone(),
        }],
        p.check(&tool('b'), &s.locator())
    );
    write(&pinned, b"{}\n");
    // No store located: the configuration is named.
    let homeless = support::Scratch::new("check-homeless");
    let found = p.check(&tool('b'), &homeless.locator());
    assert!(
        matches!(found.as_slice(), [Finding::NoStore(why)] if why.contains("no store configured")),
        "{found:?}"
    );
    // A store that lacks what is needed.
    let empty = Store::init(&s.0.join("empty")).expect("made");
    assert_eq!(
        vec![Finding::StoreLacks {
            group: "ps4/firmware/1.00".into(),
            store: empty.root.clone(),
        }],
        p.check(&tool('b'), &s.locator_with(&empty.root))
    );
    // A store whose file changed under it.
    let image = store
        .root
        .join("ps4/firmware/1.00/system/common/lib/libSceTiny.sprx");
    let mut bytes = std::fs::read(&image).expect("the copy");
    bytes[66] ^= 1;
    std::fs::write(&image, bytes).expect("planted");
    let found = p.check(&tool('b'), &s.locator());
    assert!(
        matches!(found.as_slice(), [Finding::StoreFault(f)] if f.contains("libSceTiny.sprx: sha256")),
        "{found:?}"
    );
    assert!(found[0].to_string().starts_with("the store: "));
}

#[test]
fn a_project_that_needs_no_store_is_checked_without_one() {
    let s = Scratch::new("nostore");
    let p = Project::create(&s.0.join("orbdata"), tool('b')).expect("made");
    assert_eq!(Vec::<Finding>::new(), p.check(&tool('b'), &s.locator()));
    // Control: once it needs one, the missing store is found.
    let mut p = p;
    p.file.store.needs.push("hardware".into());
    assert!(matches!(
        p.check(&tool('b'), &s.locator()).as_slice(),
        [Finding::NoStore(_)]
    ));
}

#[test]
fn firmware_notes_round_trip_and_only_name_firmware_groups() {
    let mut file = parse(FULL).expect("older files need no notes");
    assert!(file.store.notes.is_empty());
    file.store.notes.insert(
        "ps5/firmware/8.00".into(),
        vec!["the firmware given stands".into()],
    );
    assert_eq!(parse(&file.to_toml().unwrap()).unwrap(), file);
    for invalid in [
        "ps3/firmware/8.00",
        "ps5/callers/ppsa-12345",
        "hardware",
        "ps5/firmware/8",
    ] {
        let mut broken = file.clone();
        broken
            .store
            .notes
            .insert(invalid.into(), vec!["note".into()]);
        assert!(
            broken.problems().iter().any(|p| p.contains("store.notes")),
            "{invalid}"
        );
    }
    assert!(file.problems().is_empty(), "valid firmware notes accepted");
}
