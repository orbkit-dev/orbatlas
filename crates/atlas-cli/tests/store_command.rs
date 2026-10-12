// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `atlas-cli store` over scratch stores filled from inputs built here (carried from ps4-abi's
//! probe-cli/tests/store_command.rs at f6c51e4): files carrying an ELF's and a SELF's magic, a
//! param.sfo written by the test, so what each command must copy, skip and refuse is known by
//! construction. Every run has HOME in the scratch directory and ORBATLAS_STORE removed, so nothing
//! reads the person's store or configuration.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("atlas-cli-store-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(dir.join("home")).expect("a scratch directory");
        Scratch(std::fs::canonicalize(dir).expect("canonical"))
    }

    fn home(&self) -> PathBuf {
        self.0.join("home")
    }

    fn store(&self) -> PathBuf {
        self.0.join("store")
    }

    /// `atlas-cli <args>` with HOME here; `store` as ORBATLAS_STORE when given.
    fn run(&self, args: &[&str], store: Option<&Path>) -> Output {
        let mut c = Command::new(env!("CARGO_BIN_EXE_atlas-cli"));
        c.args(args)
            .current_dir(&self.0)
            .env("HOME", self.home())
            .env_remove("ORBATLAS_STORE");
        if let Some(s) = store {
            c.env("ORBATLAS_STORE", s);
        }
        c.output().expect("the binary runs")
    }

    /// A store made by `store init`, configured in HOME.
    fn init(&self) {
        let s = self.store().to_string_lossy().into_owned();
        let out = self.run(&["store", "init", &s], None);
        assert_eq!(Some(0), out.status.code(), "{}", text(&out));
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn write(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("mkdir");
    std::fs::write(path, bytes).expect("written");
}

/// A file that starts with an ELF's magic, `len` bytes long: what the store copies by its first
/// four bytes, whatever follows.
fn elf_file(len: usize) -> Vec<u8> {
    let mut b = b"\x7fELF\x02\x01\x01".to_vec();
    b.resize(len, 0xa5);
    b
}

/// The least of a PS4 module that reads as one (ATL-66.2: `add-firmware` reads a dump's platform
/// from its images before it copies them), `len` bytes long: an ELF header, a `PT_DYNAMIC` of one
/// `DT_NULL` and an empty `PT_SCE_DYNLIBDATA`, which is what tells a PS4 image; no code of anyone's.
fn ps4_module(len: usize) -> Vec<u8> {
    let mut b = vec![0u8; len.max(0x120)];
    b[..8].copy_from_slice(b"ELF	");
    b[0x10..0x12].copy_from_slice(&0xfe18u16.to_le_bytes());
    b[0x12..0x14].copy_from_slice(&62u16.to_le_bytes());
    b[0x20..0x28].copy_from_slice(&64u64.to_le_bytes());
    b[0x36..0x38].copy_from_slice(&56u16.to_le_bytes());
    b[0x38..0x3a].copy_from_slice(&2u16.to_le_bytes());
    for (i, (kind, offset, size)) in [(2u32, 0x100u64, 16u64), (0x6100_0000, 0x110, 0)]
        .into_iter()
        .enumerate()
    {
        let at = 64 + i * 56;
        b[at..at + 4].copy_from_slice(&kind.to_le_bytes());
        b[at + 8..at + 16].copy_from_slice(&offset.to_le_bytes());
        b[at + 32..at + 40].copy_from_slice(&size.to_le_bytes());
    }
    b
}

/// A file that starts with a SELF's magic, `len` bytes long.
fn self_file(len: usize) -> Vec<u8> {
    let mut b = vec![0x4f, 0x15, 0x3d, 0x1d];
    b.resize(len, 0x5a);
    b
}

/// A param.sfo holding CATEGORY and TITLE_ID, laid out as the format is: header, index, keys, data.
fn param_sfo(title: &str) -> Vec<u8> {
    let entries: [(&str, &[u8]); 2] = [("CATEGORY", b"gd\0\0"), ("TITLE_ID", title.as_bytes())];
    let mut keys = Vec::new();
    let mut data = Vec::new();
    let mut index = Vec::new();
    for (key, value) in entries {
        let key_at = keys.len() as u16;
        keys.extend_from_slice(key.as_bytes());
        keys.push(0);
        let data_at = data.len() as u32;
        let mut v = value.to_vec();
        v.push(0);
        let max = v.len().next_multiple_of(4);
        index.extend_from_slice(&key_at.to_le_bytes());
        index.extend_from_slice(&0x0204u16.to_le_bytes());
        index.extend_from_slice(&(v.len() as u32).to_le_bytes());
        index.extend_from_slice(&(max as u32).to_le_bytes());
        index.extend_from_slice(&data_at.to_le_bytes());
        v.resize(max, 0);
        data.extend_from_slice(&v);
    }
    keys.resize(keys.len().next_multiple_of(4), 0);
    let keys_at = 20 + index.len();
    let data_at = keys_at + keys.len();
    let mut out = b"\0PSF".to_vec();
    out.extend_from_slice(&0x0101u32.to_le_bytes());
    out.extend_from_slice(&(keys_at as u32).to_le_bytes());
    out.extend_from_slice(&(data_at as u32).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    out.extend(index);
    out.extend(keys);
    out.extend(data);
    out
}

fn manifest(store: &Path) -> String {
    std::fs::read_to_string(store.join("MANIFEST.tsv")).expect("a manifest")
}

fn listed(store: &Path) -> Vec<String> {
    manifest(store)
        .lines()
        .skip(1)
        .map(|l| l.split('\t').next().unwrap_or("").to_string())
        .collect()
}

#[test]
fn init_makes_an_empty_store_and_names_it_and_the_control_refuses_a_second() {
    let s = Scratch::new("init");
    s.init();
    assert_eq!("path\tsha256\tbytes\tfrom\n", manifest(&s.store()));
    let config = std::fs::read_to_string(s.home().join(".config/orbatlas/config.toml"))
        .expect("the configuration");
    assert!(
        config.contains(&format!("store = \"{}\"", s.store().display())),
        "{config}"
    );
    let path = s.run(&["store", "path"], None);
    assert_eq!(
        format!("{}\n", s.store().display()),
        String::from_utf8_lossy(&path.stdout)
    );
    // Controls: a store already there, and a directory that holds something, are refused.
    let again = s.run(&["store", "init", &s.store().to_string_lossy()], None);
    assert_eq!(Some(1), again.status.code(), "{}", text(&again));
    write(&s.0.join("full/file"), b"x");
    let full = s.run(
        &["store", "init", &s.0.join("full").to_string_lossy()],
        None,
    );
    assert_eq!(Some(1), full.status.code(), "{}", text(&full));
    assert!(!s.0.join("full/MANIFEST.tsv").exists());
}

#[test]
fn with_no_store_configured_the_readers_fail_naming_the_configuration() {
    let s = Scratch::new("none");
    let config = s.home().join(".config/orbatlas/config.toml");
    for line in [
        &["store", "verify"][..],
        &["store", "list"],
        &["store", "path"],
    ] {
        let out = s.run(line, None);
        let said = text(&out);
        assert_eq!(Some(1), out.status.code(), "{line:?}: {said}");
        assert!(said.contains("no store configured"), "{line:?}: {said}");
        assert!(
            said.contains(&config.display().to_string()),
            "{line:?}: {said}"
        );
    }
    // A directory named by ORBATLAS_STORE that is not a store says so.
    let out = s.run(&["store", "verify"], Some(&s.0.join("nothing")));
    assert!(text(&out).contains("is not a store"), "{}", text(&out));
    // Control: once a store is made, the same line passes.
    s.init();
    let out = s.run(&["store", "verify"], None);
    assert_eq!(Some(0), out.status.code(), "{}", text(&out));
}

#[test]
fn add_firmware_copies_every_elf_and_self_by_magic_and_the_controls_are_refused() {
    let s = Scratch::new("firmware");
    s.init();
    let dump = s.0.join("dump");
    let lib = dump.join("system/common/lib");
    let elf = ps4_module(400);
    write(&lib.join("libSceTiny.sprx"), &elf);
    write(
        &dump.join("system/priv/lib/libSceSelf.sprx"),
        &self_file(64),
    );
    write(&lib.join("notes.txt"), b"not an executable");
    write(
        &dump.join("system/priv/lib/libFake.sprx"),
        b"a .sprx without the magic",
    );
    let args = |fw: &'static str, platform: &'static str| {
        vec![
            "store".to_string(),
            "add-firmware".into(),
            dump.to_string_lossy().into_owned(),
            "--platform".into(),
            platform.into(),
            "--firmware".into(),
            fw.into(),
        ]
    };
    let run = |a: Vec<String>| s.run(&a.iter().map(String::as_str).collect::<Vec<_>>(), None);
    let out = run(args("1.00", "ps4"));
    assert_eq!(Some(0), out.status.code(), "{}", text(&out));
    assert_eq!(
        vec![
            "ps4/firmware/1.00/system/common/lib/libSceTiny.sprx",
            "ps4/firmware/1.00/system/priv/lib/libSceSelf.sprx",
        ],
        listed(&s.store())
    );
    assert_eq!(
        elf,
        std::fs::read(
            s.store()
                .join("ps4/firmware/1.00/system/common/lib/libSceTiny.sprx")
        )
        .expect("the copy")
    );
    let said = text(&out);
    assert!(said.contains("skipped 2 file(s)"), "{said}");
    assert!(said.contains("system/priv/lib/libFake.sprx"), "{said}");
    // The SELF does not read (it is only a magic), and is copied all the same, and said.
    assert!(
        said.contains(
            "1 image(s) do not read and are copied unread: system/priv/lib/libSceSelf.sprx"
        ),
        "{said}"
    );
    // What the store holds is what verify accepts.
    assert_eq!(Some(0), s.run(&["store", "verify"], None).status.code());
    // Controls: the same firmware again, an unknown platform, a firmware that is not a version, a
    // platform its images are not laid out for (ATL-66.2), and a dump not laid out as on the console.
    let other = run(args("5.00", "ps5"));
    assert_eq!(Some(1), other.status.code(), "{}", text(&other));
    assert!(
        text(&other).contains("its images are laid out for ps4, and the platform given is ps5"),
        "{}",
        text(&other)
    );
    for bad in [args("1.00", "ps4"), args("2.00", "ps3"), args("1", "ps4")] {
        let out = run(bad.clone());
        assert_eq!(Some(1), out.status.code(), "{bad:?}: {}", text(&out));
    }
    let mut flat = args("3.00", "ps4");
    flat[2] = lib.to_string_lossy().into_owned();
    assert_eq!(Some(1), run(flat).status.code());
    assert_eq!(
        2,
        listed(&s.store()).len(),
        "a refused add recorded something"
    );
    // A flag the subcommand does not take, and a missing one, are usage errors.
    let mut missing = args("4.00", "ps4");
    missing.truncate(5);
    assert_eq!(Some(2), run(missing).status.code());
}

#[test]
fn add_callers_reads_the_id_from_param_sfo_copies_only_executables_and_lists_what_it_skipped() {
    let s = Scratch::new("title");
    s.init();
    let title = s.0.join("CUSA12345-app0");
    write(&title.join("eboot.bin"), &elf_file(100));
    write(&title.join("sce_module/libc.prx"), &self_file(96));
    write(&title.join("sce_sys/param.sfo"), &param_sfo("CUSA12345"));
    write(&title.join("sce_sys/icon0.png"), &vec![0x89; 4000]);
    write(&title.join("data/level.prx"), &[0u8; 300]);
    let t = title.to_string_lossy().into_owned();
    let out = s.run(&["store", "add-callers", &t], None);
    let said = text(&out);
    assert_eq!(Some(0), out.status.code(), "{said}");
    assert_eq!(
        vec![
            "ps4/callers/cusa-12345/eboot.bin",
            "ps4/callers/cusa-12345/sce_module/libc.prx",
            "ps4/callers/cusa-12345/sce_sys/param.sfo",
        ],
        listed(&s.store())
    );
    // The skipped files, largest first.
    let icon = said.find("sce_sys/icon0.png").expect("the icon is listed");
    let level = said
        .find("data/level.prx")
        .expect("the data file is listed");
    assert!(icon < level, "{said}");
    assert!(said.contains("skipped 2 file(s), 4300 bytes"), "{said}");
    // An --id that does not agree with the param.sfo is refused.
    let other = s.run(&["store", "add-callers", &t, "--id", "CUSA99999"], None);
    assert_eq!(Some(1), other.status.code(), "{}", text(&other));
    assert!(text(&other).contains("cusa-99999"));

    // Controls: no param.sfo is refused unless --id names the corpus.
    let apps = s.0.join("npxs");
    write(&apps.join("NPXS20001/eboot.bin"), &elf_file(100));
    let a = apps.to_string_lossy().into_owned();
    let refused = s.run(&["store", "add-callers", &a], None);
    assert_eq!(Some(1), refused.status.code());
    assert!(
        text(&refused).contains("give the corpus an id"),
        "{}",
        text(&refused)
    );
    let given = s.run(&["store", "add-callers", &a, "--id", "npxs"], None);
    assert_eq!(Some(0), given.status.code(), "{}", text(&given));
    assert!(listed(&s.store()).contains(&"ps4/callers/npxs/NPXS20001/eboot.bin".to_string()));
    // A PPSA title is a PS5 caller unless --platform says otherwise (ps4-abi decision-31).
    let ps5 = s.0.join("PPSA01234");
    write(&ps5.join("eboot.bin"), &elf_file(100));
    write(&ps5.join("sce_sys/param.sfo"), &param_sfo("PPSA01234"));
    let out = s.run(&["store", "add-callers", &ps5.to_string_lossy()], None);
    assert_eq!(Some(0), out.status.code(), "{}", text(&out));
    assert!(listed(&s.store()).contains(&"ps5/callers/ppsa-01234/eboot.bin".to_string()));
    assert_eq!(Some(0), s.run(&["store", "verify"], None).status.code());
}

#[test]
fn add_hardware_keeps_a_log_once_and_refuses_other_bytes_under_its_name() {
    let s = Scratch::new("capture");
    s.init();
    let log = s.0.join("2026-01-01-run.log");
    write(&log, b"<118>sce.run.begin x\n");
    let l = log.to_string_lossy().into_owned();
    let out = s.run(&["store", "add-hardware", &l], None);
    assert_eq!(Some(0), out.status.code(), "{}", text(&out));
    assert_eq!(vec!["hardware/2026-01-01-run.log"], listed(&s.store()));
    // The same bytes again are no change.
    assert_eq!(
        Some(0),
        s.run(&["store", "add-hardware", &l], None).status.code()
    );
    assert_eq!(1, listed(&s.store()).len());
    // Control: other bytes under the same name are refused, and the kept capture is untouched.
    write(&log, b"<118>sce.run.begin y\n");
    let out = s.run(&["store", "add-hardware", &l], None);
    assert_eq!(Some(1), out.status.code(), "{}", text(&out));
    assert_eq!(
        b"<118>sce.run.begin x\n".to_vec(),
        std::fs::read(s.store().join("hardware/2026-01-01-run.log")).expect("kept")
    );
    // A flag another subcommand takes is a usage error here.
    let out = s.run(&["store", "add-hardware", &l, "--firmware", "1.00"], None);
    assert_eq!(Some(2), out.status.code(), "{}", text(&out));
}

#[test]
fn verify_accepts_a_hand_made_manifest_and_fails_on_a_planted_changed_byte() {
    let s = Scratch::new("verify");
    // A store written by hand in the owner's shape: path, sha256, bytes, where it came from.
    let store = s.store();
    let bytes = self_file(128);
    write(&store.join("ps4/callers/npxs/NPXS1/eboot.bin"), &bytes);
    let sha = {
        use sha2::Digest;
        sha2::Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    };
    write(
        &store.join("MANIFEST.tsv"),
        format!(
            "path\tsha256\tbytes\tfrom\nps4/callers/npxs/NPXS1/eboot.bin\t{sha}\t128\t/some/where/eboot.bin\n"
        )
        .as_bytes(),
    );
    let st = Some(store.as_path());
    let out = s.run(&["store", "verify"], st);
    assert_eq!(Some(0), out.status.code(), "{}", text(&out));
    let list = s.run(&["store", "list"], st);
    assert!(
        String::from_utf8_lossy(&list.stdout).contains("ps4/callers/npxs\t1 file(s)\t128 bytes"),
        "{}",
        text(&list)
    );
    // Control: one byte changed, same size.
    let mut changed = bytes.clone();
    changed[100] ^= 1;
    write(&store.join("ps4/callers/npxs/NPXS1/eboot.bin"), &changed);
    let out = s.run(&["store", "verify"], st);
    assert_eq!(Some(1), out.status.code());
    assert!(
        text(&out).contains("ps4/callers/npxs/NPXS1/eboot.bin: sha256"),
        "{}",
        text(&out)
    );
    // And a file the manifest does not list, and a listed file that is gone.
    write(&store.join("ps4/callers/npxs/NPXS1/eboot.bin"), &bytes);
    write(&store.join("stray.bin"), b"x");
    let out = s.run(&["store", "verify"], st);
    assert!(text(&out).contains("stray.bin: in the store and not in the manifest"));
    std::fs::remove_file(store.join("stray.bin")).expect("removed");
    std::fs::remove_file(store.join("ps4/callers/npxs/NPXS1/eboot.bin")).expect("removed");
    let out = s.run(&["store", "verify"], st);
    assert_eq!(Some(1), out.status.code());
    assert!(text(&out).contains("listed and missing"), "{}", text(&out));
}

/// ATL-69: a PS5 title with no param.sfo is named by its `sce_sys/param.json`, which is copied with
/// its images; the `.esbak` beside its eboot.bin is not copied, and is listed as skipped with why.
/// The control: the same title without its param.json is refused for want of an id.
#[test]
fn add_callers_names_a_ps5_title_by_its_param_json_and_leaves_its_esbak() {
    let s = Scratch::new("ps5-title");
    s.init();
    let title = s.0.join("PPSA00001-app0");
    write(&title.join("eboot.bin"), &self_file(96));
    write(&title.join("eboot.bin.esbak"), &elf_file(100));
    let t = title.to_string_lossy().into_owned();
    let refused = s.run(&["store", "add-callers", &t], None);
    assert_eq!(Some(1), refused.status.code(), "{}", text(&refused));
    assert!(
        text(&refused).contains("give the corpus an id"),
        "{}",
        text(&refused)
    );
    write(
        &title.join("sce_sys/param.json"),
        b"{\"titleId\": \"PPSA00001\", \"contentVersion\": \"01.000.000\"}",
    );
    let out = s.run(&["store", "add-callers", &t], None);
    let said = text(&out);
    assert_eq!(Some(0), out.status.code(), "{said}");
    assert_eq!(
        vec![
            "ps5/callers/ppsa-00001/eboot.bin",
            "ps5/callers/ppsa-00001/sce_sys/param.json",
        ],
        listed(&s.store())
    );
    assert!(
        said.contains("eboot.bin.esbak (a backup: no SELF eboot.bin beside it says what it is)"),
        "{said}"
    );
    assert_eq!(Some(0), s.run(&["store", "verify"], None).status.code());
}
