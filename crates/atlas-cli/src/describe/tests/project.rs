// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Real project and cache behavior over a byte-built module, never the owner's store.
use std::path::{Path, PathBuf};

use super::*;

const LIBRARY: &str = "libInvented";
const NIDS: [&str; 2] = ["AAAAAAAAAAA", "BBBBBBBBBBB"];

fn put(bytes: &mut [u8], at: usize, value: &[u8]) {
    bytes[at..at + value.len()].copy_from_slice(value);
}

/// Two exports of `mov eax, edi; ret` at 0x1000 and an unexported copy at 0x1010.
/// The program headers carry the loader tables and two unwind bounds; no input is copied.
fn module() -> Vec<u8> {
    let mut bytes = vec![0; 0x2500];
    put(&mut bytes, 0, b"\x7fELF\x02\x01\x01\x09");
    put(&mut bytes, 0x10, &0xfe18u16.to_le_bytes());
    put(&mut bytes, 0x12, &62u16.to_le_bytes());
    put(&mut bytes, 0x14, &1u32.to_le_bytes());
    put(&mut bytes, 0x20, &64u64.to_le_bytes());
    put(&mut bytes, 0x34, &64u16.to_le_bytes());
    put(&mut bytes, 0x36, &56u16.to_le_bytes());
    put(&mut bytes, 0x38, &5u16.to_le_bytes());
    for (i, (kind, flags, offset, size)) in [
        (1u32, 5u32, 0x1000u64, 0x20u64),
        (1, 6, 0x2000, 0x500),
        (2, 6, 0x2000, 7 * 16),
        (0x6100_0000, 4, 0x2100, 0x100),
        (0x6474_e550, 4, 0x2300, 0x80),
    ]
    .into_iter()
    .enumerate()
    {
        let at = 64 + i * 56;
        put(&mut bytes, at, &kind.to_le_bytes());
        put(&mut bytes, at + 4, &flags.to_le_bytes());
        for field in [8, 16, 24] {
            put(&mut bytes, at + field, &offset.to_le_bytes());
        }
        for field in [32, 40] {
            put(&mut bytes, at + field, &size.to_le_bytes());
        }
        put(&mut bytes, at + 48, &0x1000u64.to_le_bytes());
    }
    for start in [0x1000, 0x1010] {
        put(&mut bytes, start, &[0x89, 0xf8, 0xc3]);
    }
    let mut strings = format!("\0{LIBRARY}\0").into_bytes();
    for (i, nid) in NIDS.iter().enumerate() {
        let at = 0x2180 + (i + 1) * 24;
        put(&mut bytes, at, &(strings.len() as u32).to_le_bytes());
        strings.extend_from_slice(format!("{nid}#A#A\0").as_bytes());
        bytes[at + 4] = 0x12;
        put(&mut bytes, at + 6, &1u16.to_le_bytes());
        put(&mut bytes, at + 8, &0x1000u64.to_le_bytes());
        put(&mut bytes, at + 16, &3u64.to_le_bytes());
    }
    put(&mut bytes, 0x2100, &strings);
    for (i, (tag, value)) in [
        (0x6100_0035u64, 0u64),
        (0x6100_0037, strings.len() as u64),
        (0x6100_0039, 0x80),
        (0x6100_003f, 72),
        (0x6100_000d, 1),
        (0x6100_0013, 1),
        (0, 0),
    ]
    .into_iter()
    .enumerate()
    {
        put(&mut bytes, 0x2000 + i * 16, &tag.to_le_bytes());
        put(&mut bytes, 0x2008 + i * 16, &value.to_le_bytes());
    }
    put(&mut bytes, 0x2300, &[1, 0x1b, 3, 0x3b]);
    put(&mut bytes, 0x2308, &2u32.to_le_bytes());
    for (i, start) in [0x1000i32, 0x1010].into_iter().enumerate() {
        let fde = 0x2340 + i * 0x20;
        put(&mut bytes, 0x230c + i * 8, &(start - 0x2300).to_le_bytes());
        put(
            &mut bytes,
            0x2310 + i * 8,
            &((fde - 0x2300) as i32).to_le_bytes(),
        );
        put(&mut bytes, fde, &16u32.to_le_bytes());
        put(
            &mut bytes,
            fde + 8,
            &(start - (fde + 8) as i32).to_le_bytes(),
        );
        put(&mut bytes, fde + 12, &3u32.to_le_bytes());
    }
    bytes
}

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

fn fixture(
    name: &str,
) -> (
    Scratch,
    atlas_app::commands::Locator,
    atlas_app::settings::Settings,
) {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("atlas-cli-describe-{name}-{}", std::process::id())),
    );
    std::fs::remove_dir_all(&scratch.0).ok();
    let root = scratch.0.join("project");
    std::fs::create_dir_all(&root).unwrap();
    let locator = atlas_app::commands::Locator {
        home: Some(scratch.0.join("home")),
        store_var: Some(scratch.0.join("store").into_os_string()),
    };
    let mut output = Vec::new();
    let mut err = Vec::new();
    let mut io = Io {
        out: &mut output,
        err: &mut err,
    };
    use atlas_app::commands::store::{store, StoreCommand};
    assert_eq!(
        store(
            &StoreCommand::Init(scratch.0.join("store")),
            &locator,
            &mut io
        ),
        0
    );
    let title = scratch.0.join("title");
    std::fs::create_dir_all(&title).unwrap();
    std::fs::write(title.join("eboot.bin"), module()).unwrap();
    assert_eq!(
        store(
            &StoreCommand::AddCallers {
                dir: title,
                id: Some("cusa-99999".into()),
                platform: Some("ps4".into()),
            },
            &locator,
            &mut io
        ),
        0
    );
    let image = scratch.0.join("dump/system/common/lib/libInvented.sprx");
    std::fs::create_dir_all(image.parent().unwrap()).unwrap();
    std::fs::write(&image, module()).unwrap();
    assert_eq!(
        store(
            &StoreCommand::AddFirmware {
                dump: scratch.0.join("dump"),
                platform: "ps4".into(),
                firmware: "1.00".into()
            },
            &locator,
            &mut io
        ),
        0
    );
    std::fs::write(
        root.join("orbatlas.toml"),
        format!(
            r#"format = 1
[orbatlas]
commit = "{}"
measuring_digest = "{}"
[data]
measured = "measured"
external = "external"
names = "names"
annotations = "annotations"
sets = "sets"
hardware = "hardware"
[store]
needs = ["ps4/firmware/1.00"]
"#,
            "a".repeat(40),
            atlas_app::commands::project::running().measuring_digest
        ),
    )
    .unwrap();
    let mut settings = atlas_app::settings::Settings::located().unwrap();
    // SCE symbol hints are irrelevant here; no personal list is consulted.
    settings.sce_symbols.dir = scratch.0.join("no-symbol-hints");
    let code = atlas_app::commands::measure::measure(
        &atlas_app::commands::measure::Measure {
            image,
            library: LIBRARY.into(),
            firmware: Some("1.00".into()),
            source_path: Some("/system/common/lib/libInvented.sprx".into()),
            out: Some(root.join("measured/ps4/libInvented")),
            ..Default::default()
        },
        &mut io,
    );
    assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));
    (scratch, locator, settings)
}

/// Paths and file bytes, including newly created cache files. Symlinks are not followed.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn visit(root: &Path, at: &Path, files: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in std::fs::read_dir(at).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                visit(root, &entry.path(), files);
            } else {
                files.insert(
                    entry.path().strip_prefix(root).unwrap().to_path_buf(),
                    std::fs::read(entry.path()).unwrap(),
                );
            }
        }
    }
    let mut files = BTreeMap::new();
    visit(root, root, &mut files);
    files
}

struct FromContext {
    refuse: bool,
    calls: RefCell<usize>,
}
impl Transport for FromContext {
    fn complete(&self, request: &Value) -> Result<String, transport::Failure> {
        *self.calls.borrow_mut() += 1;
        let context: Value = serde_json::from_str(
            request["messages"][1]["content"]
                .as_str()
                .unwrap()
                .strip_prefix("FUNCTION_CONTEXT\n")
                .unwrap(),
        )
        .unwrap();
        let listing = serde_json::from_value(context["assembly"].clone()).unwrap();
        let mut answer = sample(&instructions(&listing));
        if self.refuse {
            answer.as_object_mut().unwrap().remove("return");
        }
        Ok(completion(&answer).to_string())
    }
}

#[test]
fn real_project_dry_run_preserves_files_and_cache_with_planted_write_controls() {
    let (scratch, locator, settings) = fixture("no-writes");
    let root = scratch.0.join("project");
    let f = FunctionId {
        library: LIBRARY.into(),
        function: NIDS[0].into(),
    };
    let before = snapshot(&scratch.0);
    for refuse in [false, true] {
        let transport = FromContext {
            refuse,
            calls: RefCell::new(0),
        };
        let result = project_dry_run(
            &root,
            &locator,
            Ok(settings.clone()),
            &f,
            "invented/model",
            &transport,
            &mut Io {
                out: &mut Vec::new(),
                err: &mut Vec::new(),
            },
        );
        assert_eq!(result.is_ok(), !refuse, "{result:?}");
        assert_eq!(*transport.calls.borrow(), 1);
        assert_eq!(snapshot(&scratch.0), before);
    }
    // A caller corpus is refused (it supplies no SDK image identity), after reading its C.
    // That read is precisely where ordinary open would persist a decompiler cache file.
    let caller = FunctionId {
        library: "corpus:cusa-99999/eboot.bin".into(),
        function: "fn_1010".into(),
    };
    let transport = FromContext {
        refuse: false,
        calls: RefCell::new(0),
    };
    let refusal = project_dry_run(
        &root,
        &locator,
        Ok(settings.clone()),
        &caller,
        "invented/model",
        &transport,
        &mut Io {
            out: &mut Vec::new(),
            err: &mut Vec::new(),
        },
    )
    .unwrap_err();
    assert!(refusal.contains("same image"), "{refusal}");
    assert_eq!(*transport.calls.borrow(), 0);
    assert_eq!(snapshot(&scratch.0), before);
    // Control at the exact boundary the command uses: the ordinary open keeps that C.
    let opened =
        atlas_app::commands::project::open(&root, None, &locator, Ok(settings.clone())).unwrap();
    let refusal = dry_run(
        &opened.app,
        &caller,
        "invented/model",
        &FromContext {
            refuse: false,
            calls: RefCell::new(0),
        },
        &mut Io {
            out: &mut Vec::new(),
            err: &mut Vec::new(),
        },
    )
    .unwrap_err();
    assert!(refusal.contains("same image"), "{refusal}");
    let written = snapshot(&scratch.0);
    assert_ne!(
        written, before,
        "control: replacing read-only open with ordinary open must fail the snapshot"
    );
    assert!(
        written
            .keys()
            .any(|path| !before.contains_key(path) && path.starts_with("home/.cache")),
        "control exercises a real cache write"
    );
    let planted = root.join("names/planted.yaml");
    std::fs::create_dir_all(planted.parent().unwrap()).unwrap();
    std::fs::write(&planted, "invented write").unwrap();
    assert_ne!(
        snapshot(&scratch.0),
        written,
        "control: a project write also fails the same check"
    );
}

#[test]
fn export_aliases_come_from_the_real_image_with_removal_control() {
    let (scratch, locator, settings) = fixture("aliases");
    let opened = atlas_app::commands::project::open_read_only(
        &scratch.0.join("project"),
        &locator,
        Ok(settings),
    )
    .unwrap();
    let f = FunctionId {
        library: LIBRARY.into(),
        function: NIDS[0].into(),
    };
    let ctx = context(&opened.app, &f).unwrap();
    assert_eq!(ctx.nids, NIDS);
    let mut r = Fake::tiny().recording().clone();
    let original = function(&Fake::tiny(), "sceTinyTakesPath");
    let listing = r
        .code_views
        .listings
        .iter_mut()
        .find(|(id, _)| id == &original)
        .unwrap()
        .1
        .as_mut()
        .unwrap();
    listing.exports = NIDS.map(str::to_string).to_vec();
    assert_eq!(
        context(&Fake::new(r.clone()), &original).unwrap().nids,
        NIDS
    );
    r.code_views
        .listings
        .iter_mut()
        .find(|(id, _)| id == &original)
        .unwrap()
        .1
        .as_mut()
        .unwrap()
        .exports
        .pop();
    assert_ne!(
        context(&Fake::new(r), &original).unwrap().nids,
        NIDS,
        "control: omitting the alias fails the complete-set check"
    );
}
