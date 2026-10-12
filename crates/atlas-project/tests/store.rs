//! The store (ps4-abi decision-32, ABI-132's tests carried over) over scratch stores filled from
//! inputs built by support, each check with its control.

mod support;

use atlas_project::store::{hash_file, Store};
use support::{as_is, elf, listed, param_json, param_sfo, says, self_file, write, Scratch};

#[test]
fn init_makes_an_empty_store_and_the_controls_refuse_a_second_and_a_full_directory() {
    let s = Scratch::new("init");
    let store = Store::init(&s.store()).expect("made");
    assert_eq!(
        "path\tsha256\tbytes\tfrom\n",
        std::fs::read_to_string(s.store().join("MANIFEST.tsv")).expect("a manifest")
    );
    assert_eq!(Ok(store.clone()), Store::open(&s.store()));
    // Controls: a store already there, and a directory that holds something, are refused.
    assert!(Store::init(&s.store())
        .expect_err("a second")
        .0
        .contains("a store already"));
    write(&s.0.join("full/file"), b"x");
    assert!(Store::init(&s.0.join("full")).is_err());
    assert!(!s.0.join("full/MANIFEST.tsv").exists());
    // And a directory with no manifest is not a store.
    assert!(Store::open(&s.0.join("full"))
        .expect_err("no manifest")
        .0
        .contains("is not a store"));
}

#[test]
fn a_store_is_located_by_the_variable_then_the_configuration_and_none_says_so() {
    let s = Scratch::new("locate");
    let config = s.home().join(".config/orbatlas/config.toml");
    let none = s.locator().locate().expect_err("nothing configured");
    assert!(none.0.contains("no store configured"), "{none}");
    assert!(none.0.contains(&config.display().to_string()), "{none}");
    // A directory the variable names that is not a store says so.
    let not = s
        .locator_with(&s.0.join("nothing"))
        .locate()
        .expect_err("no store");
    assert!(not.0.contains("is not a store"), "{not}");
    // Configured: the configuration file names it, keeping what else the file holds.
    write(&config, b"# mine\nlog = \"10.0.0.2:3232\"");
    let store = Store::init(&s.store()).expect("made");
    assert_eq!(Ok(config.clone()), s.locator().configure(&store));
    let text = std::fs::read_to_string(&config).expect("the configuration");
    assert!(
        text.starts_with("# mine\nlog = \"10.0.0.2:3232\"\n"),
        "{text}"
    );
    assert_eq!(Ok(store.clone()), s.locator().locate());
    // Configuring the same store again is no change.
    assert_eq!(Ok(config.clone()), s.locator().configure(&store));
    assert_eq!(text, std::fs::read_to_string(&config).expect("unchanged"));
    // Control: another store is refused, the file untouched; the variable still reads it.
    let other = Store::init(&s.0.join("other")).expect("made");
    assert!(s
        .locator()
        .configure(&other)
        .expect_err("another store")
        .0
        .contains("names another store"));
    assert_eq!(text, std::fs::read_to_string(&config).expect("unchanged"));
    assert_eq!(Ok(other.clone()), s.locator_with(&other.root).locate());
    // A HOME that is not set is said, never guessed.
    let homeless = atlas_project::Locator::default();
    assert!(homeless.locate().is_err());
}

#[test]
fn add_firmware_copies_every_elf_and_self_by_magic_and_the_controls_are_refused() {
    let s = Scratch::new("firmware");
    let store = Store::init(&s.store()).expect("made");
    let dump = s.0.join("dump");
    let lib = dump.join("system/common/lib");
    let module = elf(b"libSceTiny");
    write(&lib.join("libSceTiny.sprx"), &module);
    write(
        &dump.join("system/priv/lib/libSceSelf.sprx"),
        &self_file(64),
    );
    write(&lib.join("notes.txt"), b"not an executable");
    write(
        &dump.join("system/priv/lib/libFake.sprx"),
        b"a .sprx without the magic",
    );
    let added = store
        .add_firmware(&dump, "ps4", "1.00", &says("ps4", None))
        .expect("added");
    assert_eq!(
        vec![
            "ps4/firmware/1.00/system/common/lib/libSceTiny.sprx",
            "ps4/firmware/1.00/system/priv/lib/libSceSelf.sprx",
        ],
        listed(&s.store())
    );
    assert_eq!(s.store().join("ps4/firmware/1.00"), added.dest);
    assert_eq!(
        module,
        std::fs::read(
            s.store()
                .join("ps4/firmware/1.00/system/common/lib/libSceTiny.sprx")
        )
        .expect("the copy")
    );
    assert_eq!(
        hash_file(&lib.join("libSceTiny.sprx")).expect("hashed").0,
        added.copied[0].sha256
    );
    // The skipped files, largest first.
    assert_eq!(
        vec![
            ("system/priv/lib/libFake.sprx".to_string(), 25),
            ("system/common/lib/notes.txt".to_string(), 17),
        ],
        added.skipped
    );
    assert_eq!(Ok((2, vec![])), store.verify());
    // Controls: the same firmware again, an unknown platform, a firmware that is not a version,
    // and a dump not laid out as on the console. None records anything.
    assert!(store
        .add_firmware(&dump, "ps4", "1.00", &says("ps4", None))
        .expect_err("again")
        .0
        .contains("in the store already"));
    assert!(store
        .add_firmware(&dump, "ps3", "2.00", &says("ps4", None))
        .is_err());
    assert!(store
        .add_firmware(&dump, "ps4", "1", &says("ps4", None))
        .is_err());
    assert!(store
        .add_firmware(&lib, "ps4", "3.00", &says("ps4", None))
        .expect_err("flat")
        .0
        .contains("no system/"));
    // A dump with no executable in it.
    write(&s.0.join("empty/system/readme"), b"x");
    assert!(store
        .add_firmware(&s.0.join("empty"), "ps4", "4.00", &says("ps4", None))
        .is_err());
    assert_eq!(
        2,
        listed(&s.store()).len(),
        "a refused add recorded something"
    );
}

#[test]
fn a_cancelled_add_takes_back_every_file_it_copied_and_the_manifest_is_as_it_was() {
    let s = Scratch::new("cancelled");
    let store = Store::init(&s.store()).expect("made");
    let dump = s.0.join("dump");
    for name in ["a", "b", "c"] {
        write(
            &dump.join(format!("system/common/lib/{name}.sprx")),
            &elf(name.as_bytes()),
        );
    }
    let title = s.0.join("title");
    write(&title.join("eboot.bin"), &elf(b"eboot"));
    write(&title.join("lib.sprx"), &elf(b"lib"));
    // Something in the store already, which a cancelled add must leave as it is.
    store
        .add_hardware(&{
            let log = s.0.join("run.klog");
            write(&log, b"a line\n");
            log
        })
        .expect("a log");
    let manifest = std::fs::read(s.store().join("MANIFEST.tsv")).expect("the manifest");
    let seen = std::sync::Mutex::new(Vec::new());
    let stop_at = |n: usize| {
        let seen = &seen;
        move |i: usize, of: usize| {
            seen.lock().expect("lock").push((i, of));
            i < n
        }
    };
    let e = store
        .add_firmware_watched(&dump, "ps4", "1.00", &says("ps4", None), &stop_at(2))
        .expect_err("cancelled");
    assert!(e.0.contains("cancelled after 2 of 3"), "{}", e.0);
    assert_eq!(
        *seen.lock().expect("lock"),
        vec![(0, 3), (1, 3), (2, 3)],
        "the watch is told before each file"
    );
    assert!(!s.store().join("ps4/firmware/1.00").exists());
    let e = store
        .add_callers_watched(&title, Some("tinyapps"), None, &as_is, &stop_at(1))
        .expect_err("cancelled");
    assert!(e.0.contains("cancelled after 1 of 2"), "{}", e.0);
    assert!(!s.store().join("ps4/callers/tinyapps").exists());
    assert_eq!(
        manifest,
        std::fs::read(s.store().join("MANIFEST.tsv")).expect("the manifest")
    );
    assert_eq!(Ok((1, vec![])), store.verify());
    // Control: watched to the end, both are added and recorded, and can be no more added again.
    store
        .add_firmware_watched(
            &dump,
            "ps4",
            "1.00",
            &says("ps4", None),
            &stop_at(usize::MAX),
        )
        .expect("added");
    store
        .add_callers_watched(&title, Some("tinyapps"), None, &as_is, &stop_at(usize::MAX))
        .expect("added");
    assert_eq!(Ok((6, vec![])), store.verify());
    assert!(store
        .add_firmware(&dump, "ps4", "1.00", &says("ps4", None))
        .is_err());
}

#[test]
fn add_callers_reads_the_id_from_param_sfo_copies_only_executables_and_lists_what_it_skipped() {
    let s = Scratch::new("callers");
    let store = Store::init(&s.store()).expect("made");
    let title = s.0.join("CUSA12345-app0");
    write(&title.join("eboot.bin"), &elf(b"eboot"));
    write(&title.join("sce_module/libc.prx"), &self_file(96));
    write(&title.join("sce_sys/param.sfo"), &param_sfo("CUSA12345"));
    write(&title.join("sce_sys/icon0.png"), &[0x89; 4000]);
    write(&title.join("data/level.prx"), &[0u8; 300]);
    let added = store
        .add_callers(&title, None, None, &as_is)
        .expect("added");
    assert_eq!(
        vec![
            "ps4/callers/cusa-12345/eboot.bin",
            "ps4/callers/cusa-12345/sce_module/libc.prx",
            "ps4/callers/cusa-12345/sce_sys/param.sfo",
        ],
        listed(&s.store())
    );
    assert_eq!(
        vec![
            ("sce_sys/icon0.png".to_string(), 4000),
            ("data/level.prx".to_string(), 300),
        ],
        added.skipped
    );
    // An id that disagrees with the param.sfo is refused.
    let other = store
        .add_callers(&title, Some("CUSA99999"), None, &as_is)
        .expect_err("disagrees");
    assert!(other.0.contains("cusa-99999"), "{other}");

    // Controls: no param.sfo is refused unless an id names the corpus.
    let apps = s.0.join("npxs");
    write(&apps.join("NPXS20001/eboot.bin"), &elf(b"npxs"));
    assert!(store
        .add_callers(&apps, None, None, &as_is)
        .expect_err("no id")
        .0
        .contains("give the corpus an id"));
    store
        .add_callers(&apps, Some("npxs"), None, &as_is)
        .expect("with an id");
    assert!(listed(&s.store()).contains(&"ps4/callers/npxs/NPXS20001/eboot.bin".to_string()));
    // A PPSA title is a PS5 caller unless the platform is given.
    let ps5 = s.0.join("PPSA01234");
    write(&ps5.join("eboot.bin"), &elf(b"ps5"));
    write(&ps5.join("sce_sys/param.sfo"), &param_sfo("PPSA01234"));
    store.add_callers(&ps5, None, None, &as_is).expect("added");
    assert!(listed(&s.store()).contains(&"ps5/callers/ppsa-01234/eboot.bin".to_string()));
    // A param.sfo alone is not a corpus.
    let bare = s.0.join("CUSA00001");
    write(&bare.join("sce_sys/param.sfo"), &param_sfo("CUSA00001"));
    assert!(store
        .add_callers(&bare, None, None, &as_is)
        .expect_err("no executable")
        .0
        .contains("no ELF or SELF"));
    assert_eq!(Ok((6, vec![])), store.verify());
}

#[test]
fn add_hardware_keeps_a_log_once_and_refuses_other_bytes_under_its_name() {
    let s = Scratch::new("hardware");
    let store = Store::init(&s.store()).expect("made");
    let log = s.0.join("2026-01-01-run.log");
    write(&log, b"<118>sce.run.begin x\n");
    let added = store.add_hardware(&log).expect("added");
    assert_eq!(1, added.copied.len());
    assert_eq!(vec!["hardware/2026-01-01-run.log"], listed(&s.store()));
    // The same bytes again are no change.
    assert_eq!(0, store.add_hardware(&log).expect("again").copied.len());
    assert_eq!(1, listed(&s.store()).len());
    // Control: other bytes under the same name are refused, and the kept capture is untouched.
    write(&log, b"<118>sce.run.begin y\n");
    assert!(store.add_hardware(&log).is_err());
    assert_eq!(
        b"<118>sce.run.begin x\n".to_vec(),
        std::fs::read(s.store().join("hardware/2026-01-01-run.log")).expect("kept")
    );
}

#[test]
fn verify_accepts_a_hand_made_manifest_and_fails_on_each_planted_fault() {
    let s = Scratch::new("verify");
    // A store written by hand in the owner's shape, as ps4-abi left it.
    let root = s.store();
    let bytes = self_file(128);
    let file = root.join("ps4/callers/npxs/NPXS1/eboot.bin");
    write(&file, &bytes);
    let (sha, _) = hash_file(&file).expect("hashed");
    let row = format!("ps4/callers/npxs/NPXS1/eboot.bin\t{sha}\t128\t/some/where/eboot.bin\n");
    write(
        &root.join("MANIFEST.tsv"),
        format!("path\tsha256\tbytes\tfrom\n{row}").as_bytes(),
    );
    let store = Store::open(&root).expect("a store");
    assert_eq!(Ok((1, vec![])), store.verify());
    assert_eq!(
        Ok(vec!["ps4/callers/npxs\t1 file(s)\t128 bytes".to_string()]),
        store.list()
    );
    // Control: one byte changed, same size.
    let mut changed = bytes.clone();
    changed[100] ^= 1;
    write(&file, &changed);
    let (_, faults) = store.verify().expect("verified");
    assert_eq!(1, faults.len());
    assert!(faults[0].starts_with("ps4/callers/npxs/NPXS1/eboot.bin: sha256"));
    // Another size.
    write(&file, &bytes[..100]);
    assert_eq!(
        Ok((
            1,
            vec!["ps4/callers/npxs/NPXS1/eboot.bin: 100 bytes, the manifest says 128".to_string()]
        )),
        store.verify()
    );
    // A file the manifest does not list.
    write(&file, &bytes);
    write(&root.join("stray.bin"), b"x");
    assert_eq!(
        Ok((
            1,
            vec!["stray.bin: in the store and not in the manifest".to_string()]
        )),
        store.verify()
    );
    std::fs::remove_file(root.join("stray.bin")).expect("removed");
    // A row given twice.
    write(
        &root.join("MANIFEST.tsv"),
        format!("path\tsha256\tbytes\tfrom\n{row}{row}").as_bytes(),
    );
    assert_eq!(
        Ok((
            2,
            vec!["ps4/callers/npxs/NPXS1/eboot.bin: listed twice".to_string()]
        )),
        store.verify()
    );
    // A listed file that is gone.
    std::fs::remove_file(&file).expect("removed");
    let (_, faults) = store.verify().expect("verified");
    assert!(
        faults.iter().any(|f| f.ends_with("listed and missing")),
        "{faults:?}"
    );
    // A manifest of another shape is refused.
    write(&root.join("MANIFEST.tsv"), b"path\tsha\n");
    assert!(store.verify().is_err());
}

#[test]
fn a_project_is_configured_beside_the_store_and_the_controls_refuse_what_is_not_a_path() {
    let s = Scratch::new("configured-project");
    let config = s.home().join(".config/orbatlas/config.toml");
    // No file, then a file that names only a store: no project.
    assert_eq!(Ok(None), s.locator().configured_project());
    write(&config, b"store = \"/a/store\"\n");
    assert_eq!(Ok(None), s.locator().configured_project());
    // Named beside the store, each read as its own key.
    write(&config, b"store = \"/a/store\"\nproject = \"/a/project\"\n");
    assert_eq!(
        Ok(Some("/a/project".into())),
        s.locator().configured_project()
    );
    assert_eq!(Ok(Some("/a/store".into())), s.locator().configured());
    // Control: an empty string is unset, a number is refused and says how to write it.
    write(&config, b"project = \"\"\n");
    assert_eq!(Ok(None), s.locator().configured_project());
    write(&config, b"project = 7\n");
    let refused = s.locator().configured_project().expect_err("not a string");
    assert!(
        refused
            .0
            .contains("project is not a string (`project = \"<path>\"`)"),
        "{refused}"
    );
    // And configuring a store keeps the project.
    write(&config, b"project = \"/a/project\"\n");
    let store = Store::init(&s.store()).expect("made");
    s.locator().configure(&store).expect("configured");
    assert_eq!(
        Ok(Some("/a/project".into())),
        s.locator().configured_project()
    );
    // A home that is not set is an error, not none.
    assert!(atlas_project::Locator::default()
        .configured_project()
        .is_err());
}

/// ATL-66.2: the dump is read before anything is copied, and what it says of itself is held to what
/// was given: another platform, or a firmware a row states other than the one given, is refused
/// naming both, and a reader that fails refuses the add; none records anything. The reader is told
/// the files that would be copied. The controls: the same platform and firmware are added, and so
/// is a dump whose firmware no row states, the firmware given standing, its notes kept.
#[test]
fn add_firmware_holds_what_the_dump_says_to_what_was_given() {
    use std::path::{Path, PathBuf};
    let s = Scratch::new("read-first");
    let store = Store::init(&s.store()).expect("made");
    let dump = s.0.join("dump");
    write(
        &dump.join("system/common/lib/libSceTiny.sprx"),
        &elf(b"tiny"),
    );
    write(&dump.join("system/common/lib/notes.txt"), b"not read");
    let e = store
        .add_firmware(&dump, "ps4", "7.00", &says("ps5", Some("7.00")))
        .expect_err("another platform");
    assert!(
        e.0.contains("its images are laid out for ps5, and the platform given is ps4"),
        "{e}"
    );
    let e = store
        .add_firmware(&dump, "ps4", "9.00", &says("ps4", Some("11.00")))
        .expect_err("another firmware");
    assert!(
        e.0.contains("states of ps4 11.00, and the firmware given is 9.00"),
        "{e}"
    );
    let fails = |_: &Path, _: &[PathBuf]| -> Result<atlas_project::Dumped, String> {
        Err("no image of it reads".into())
    };
    let e = store
        .add_firmware(&dump, "ps4", "9.00", &fails)
        .expect_err("unread");
    assert!(e.0.contains("no image of it reads"), "{e}");
    assert!(
        listed(&s.store()).is_empty(),
        "a refused add recorded something"
    );
    // The controls.
    let told = std::sync::Mutex::new(Vec::new());
    let read = |_: &Path, keep: &[PathBuf]| {
        told.lock().expect("lock").extend(keep.iter().cloned());
        Ok(atlas_project::Dumped {
            platform: "ps4".into(),
            firmware: None,
            notes: vec!["no row states what it carries".into()],
        })
    };
    let added = store
        .add_firmware(&dump, "ps4", "9.00", &read)
        .expect("added");
    assert_eq!(
        vec![PathBuf::from("system/common/lib/libSceTiny.sprx")],
        *told.lock().expect("lock")
    );
    assert_eq!(
        vec!["no row states what it carries".to_string()],
        added.notes
    );
    let other = s.0.join("other");
    write(
        &other.join("system/common/lib/libSceTiny.sprx"),
        &elf(b"tiny2"),
    );
    store
        .add_firmware(&other, "ps4", "11.00", &says("ps4", Some("11.00")))
        .expect("added");
    assert_eq!(2, listed(&s.store()).len());
}

/// ATL-69: a PS5 title has no param.sfo; its `sce_sys/param.json` names it by `titleId`, is copied
/// with its images, and files it as a PS5 caller. An id given must agree with it, and so must a
/// param.sfo beside it. The controls: a param.json that is no JSON object, or names no title id, is
/// refused naming the file; the same JSON under another name gives no id, so the add asks for one.
#[test]
fn a_ps5_title_is_named_by_its_param_json_where_it_has_no_param_sfo() {
    let s = Scratch::new("param-json");
    let store = Store::init(&s.store()).expect("made");
    let title = s.0.join("PPSA00001-app0");
    write(&title.join("eboot.bin"), &self_file(96));
    write(&title.join("sce_module/libc.prx"), &self_file(64));
    write(&title.join("sce_sys/param.json"), &param_json("PPSA00001"));
    write(&title.join("sce_sys/icon0.png"), &[0x89; 100]);
    let e = store
        .add_callers(&title, Some("PPSA00002"), None, &as_is)
        .expect_err("disagrees");
    assert!(
        e.0.contains("param.json says ppsa-00001, and the id given says ppsa-00002"),
        "{e}"
    );
    write(&title.join("sce_sys/param.sfo"), &param_sfo("PPSA00003"));
    let e = store
        .add_callers(&title, None, None, &as_is)
        .expect_err("the two params disagree");
    assert!(
        e.0.contains("param.sfo says ppsa-00003, and")
            && e.0.contains("param.json says ppsa-00001"),
        "{e}"
    );
    std::fs::remove_file(title.join("sce_sys/param.sfo")).expect("removed");
    assert!(
        listed(&s.store()).is_empty(),
        "a refused add recorded something"
    );
    let added = store
        .add_callers(&title, None, None, &as_is)
        .expect("added");
    assert_eq!(s.store().join("ps5/callers/ppsa-00001"), added.dest);
    assert_eq!(
        vec![
            "ps5/callers/ppsa-00001/eboot.bin",
            "ps5/callers/ppsa-00001/sce_module/libc.prx",
            "ps5/callers/ppsa-00001/sce_sys/param.json",
        ],
        listed(&s.store())
    );
    assert_eq!(vec![("sce_sys/icon0.png".to_string(), 100)], added.skipped);

    // The controls.
    for (n, (bytes, says)) in [
        (b"[1, 2]".to_vec(), "not a param.json"),
        (b"{\"titleId\": ".to_vec(), "not a param.json"),
        (b"{\"contentId\": \"x\"}".to_vec(), "no titleId"),
        (b"{\"titleId\": 1341}".to_vec(), "titleId is not text"),
        (b"{\"titleId\": \"PPSA1\"}".to_vec(), "is not a title id"),
    ]
    .into_iter()
    .enumerate()
    {
        let bad = s.0.join(format!("bad{n}"));
        write(&bad.join("eboot.bin"), &self_file(96));
        write(&bad.join("sce_sys/param.json"), &bytes);
        let e = store
            .add_callers(&bad, None, None, &as_is)
            .expect_err("refused");
        assert!(
            e.0.contains("param.json: ") && e.0.contains(says),
            "{says}: {e}"
        );
    }
    let elsewhere = s.0.join("elsewhere");
    write(&elsewhere.join("eboot.bin"), &self_file(96));
    write(
        &elsewhere.join("sce_sys/param2.json"),
        &param_json("PPSA00004"),
    );
    let e = store
        .add_callers(&elsewhere, None, None, &as_is)
        .expect_err("no id");
    assert!(e.0.contains("give the corpus an id"), "{e}");
    assert_eq!(Ok((3, vec![])), store.verify());
}

/// ATL-69: the title is read before anything is copied. A file the reader leaves (a `.esbak`
/// beside the SELF it was made from) is not copied and is listed as skipped with the reader's why;
/// its notes are the add's; the reader is told what would be copied and the platform it is filed
/// under; a reader that fails refuses the add and nothing is recorded. The control: read as it is,
/// the `.esbak` is an ELF and is copied, by its magic.
#[test]
fn what_the_title_reader_leaves_is_not_copied_and_a_failing_reader_refuses_the_add() {
    use std::path::{Path, PathBuf};
    let s = Scratch::new("read-title");
    let store = Store::init(&s.store()).expect("made");
    let title = s.0.join("PPSA00001-app0");
    write(&title.join("eboot.bin"), &self_file(96));
    write(
        &title.join("eboot.bin.esbak"),
        &elf(b"the ELF it was made from"),
    );
    write(&title.join("sce_sys/param.json"), &param_json("PPSA00001"));
    let fails = |_: &Path, _: &[PathBuf], _: &str| -> Result<atlas_project::Titled, String> {
        Err("eboot.bin does not read".into())
    };
    let e = store
        .add_callers(&title, None, None, &fails)
        .expect_err("refused");
    assert!(e.0.contains("eboot.bin does not read"), "{e}");
    assert!(
        listed(&s.store()).is_empty(),
        "a refused add recorded something"
    );
    let told = std::sync::Mutex::new(Vec::new());
    let read = |_: &Path, keep: &[PathBuf], platform: &str| {
        told.lock()
            .expect("lock")
            .push((keep.to_vec(), platform.to_string()));
        Ok(atlas_project::Titled {
            left: vec![(PathBuf::from("eboot.bin.esbak"), "what it is".into())],
            notes: vec!["a note".into()],
        })
    };
    let added = store.add_callers(&title, None, None, &read).expect("added");
    assert_eq!(
        vec![(
            vec![
                PathBuf::from("eboot.bin"),
                PathBuf::from("eboot.bin.esbak"),
                PathBuf::from("sce_sys/param.json"),
            ],
            "ps5".to_string()
        )],
        *told.lock().expect("lock")
    );
    assert_eq!(
        vec![
            "ps5/callers/ppsa-00001/eboot.bin",
            "ps5/callers/ppsa-00001/sce_sys/param.json",
        ],
        listed(&s.store())
    );
    assert_eq!(
        vec![("eboot.bin.esbak (what it is)".to_string(), 88)],
        added.skipped
    );
    assert_eq!(vec!["a note".to_string()], added.notes);
    // The control.
    let again = s.0.join("PPSA00002-app0");
    write(&again.join("eboot.bin"), &self_file(96));
    write(
        &again.join("eboot.bin.esbak"),
        &elf(b"the ELF it was made from"),
    );
    write(&again.join("sce_sys/param.json"), &param_json("PPSA00002"));
    store
        .add_callers(&again, None, None, &as_is)
        .expect("added");
    assert!(listed(&s.store()).contains(&"ps5/callers/ppsa-00002/eboot.bin.esbak".to_string()));
}
