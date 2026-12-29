// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-46, doc-5 §4: the lookup of a measured image in a module cache laid out as the store's is
//! (carried from ps4-abi's abi-core/tests/listing.rs at f6c51e4): found where the measurement says
//! and its sha256 checked, a missing one and one of another sha256 each named, and a SELF read
//! through its unwrapping. Over tiny.c's module, built and placed by the test; never the store.

mod support;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use atlas_decomp::listing::{self, Line, Naming};
use atlas_measure::module_cache;
use atlas_shared::nid;
use serde_json::Value;

const FIRMWARE: &str = "1.00";
const CONSOLE_PATH: &str = "/system/common/lib/libSceTiny.sprx";

struct Fixture {
    /// A store holding tiny's module where the measurement says it lies.
    cache: atlas_testkit::temp::TempDir,
    raw: Vec<u8>,
    measured: Value,
}

fn build() -> Result<Fixture, String> {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let module = support::sce_module::build(&dir.join("build"), &[])?;
    let cache = dir;
    let placed = placed(&cache);
    std::fs::create_dir_all(placed.parent().ok_or("a parent")?).map_err(|e| e.to_string())?;
    std::fs::copy(&module, &placed).map_err(|e| e.to_string())?;
    let options = atlas_measure::ingest::Options {
        library: "libSceTiny".into(),
        ..Default::default()
    };
    // The firmware and the console path are read from where the image lies in the cache.
    let measured = atlas_measure::ingest::ingest(&placed, &options).map_err(|e| e.to_string())?;
    Ok(Fixture {
        raw: std::fs::read(&placed).map_err(|e| e.to_string())?,
        cache,
        measured,
    })
}

fn fixture() -> &'static Fixture {
    static F: OnceLock<Result<Fixture, String>> = OnceLock::new();
    match F.get_or_init(build) {
        Ok(f) => f,
        Err(why) => panic!("tiny.c's module could not be built and placed:\n{why}"),
    }
}

fn naming() -> Naming<'static> {
    Naming {
        image: atlas_image::image::Naming::default(),
        syscalls: &[],
        args: Vec::new(),
        errno: None,
        tables: None,
    }
}

fn show(lines: &[Line]) -> String {
    lines.iter().map(|l| l.text() + "\n").collect()
}

fn copy_cache(name: &str) -> PathBuf {
    let f = fixture();
    let cache = f.cache.join("copies").join(name);
    let placed = placed(&cache);
    std::fs::create_dir_all(placed.parent().expect("a parent")).expect("mkdir");
    std::fs::write(&placed, &f.raw).expect("written");
    cache
}

fn placed(cache: &Path) -> PathBuf {
    cache
        .join("ps4/firmware")
        .join(FIRMWARE)
        .join(CONSOLE_PATH.trim_start_matches('/'))
}

#[test]
fn the_image_is_found_where_the_measurement_says_and_its_sha256_checked() {
    let f = fixture();
    assert_eq!(FIRMWARE, f.measured["image"]["firmware"]);
    assert_eq!(CONSOLE_PATH, f.measured["image"]["source_path"]);
    assert_eq!(
        f.raw,
        module_cache::find(&f.cache, None, &f.measured).expect("found")
    );
}

#[test]
fn a_missing_image_gives_the_message_naming_firmware_path_and_hash() {
    let f = fixture();
    let cache = copy_cache("missing");
    std::fs::remove_file(placed(&cache)).expect("removed");
    let why = module_cache::find(&cache, None, &f.measured).expect_err("missing");
    let sha = f.measured["image"]["sha256"].as_str().expect("a sha256");
    for part in [
        "No libSceTiny.sprx for firmware 1.00",
        "system/common/lib/",
        sha,
        "atlas-cli store add-firmware <dir> --platform ps4 --firmware 1.00",
        "An image from another firmware is not used",
    ] {
        assert!(why.contains(part), "{part:?} in {why}");
    }
    assert!(module_cache::open(&cache, None, &f.measured).is_err());
}

#[test]
fn an_image_with_another_sha256_gives_the_message_naming_both_hashes() {
    let f = fixture();
    let cache = copy_cache("different");
    let mut changed = f.raw.clone();
    let last = changed.len() - 1;
    changed[last] ^= 0xff;
    std::fs::write(placed(&cache), &changed).expect("written");
    let why = module_cache::find(&cache, None, &f.measured).expect_err("refused");
    let sha = f.measured["image"]["sha256"].as_str().expect("a sha256");
    let other = atlas_testkit::sha256(&changed);
    assert_ne!(sha, other);
    for part in [
        "libSceTiny.sprx",
        "firmware 1.00",
        "system/common/lib/",
        sha,
        &other,
    ] {
        assert!(why.contains(part), "{part:?} in {why}");
    }
}

/// Wraps an ELF the way a decrypted SELF carries it (as atlas-testkit's sce does).
fn wrap_in_self(elf: &[u8]) -> Vec<u8> {
    let u16_at = |at: usize| usize::from(u16::from_le_bytes([elf[at], elf[at + 1]]));
    let u64_at = |at: usize| u64::from_le_bytes(elf[at..at + 8].try_into().unwrap()) as usize;
    let (phoff, phentsize, phnum) = (u64_at(0x20), u16_at(0x36), u16_at(0x38));
    let segments: Vec<(usize, usize, usize)> = (0..phnum)
        .map(|i| {
            let at = phoff + i * phentsize;
            (i, u64_at(at + 0x08), u64_at(at + 0x20))
        })
        .filter(|s| s.2 > 0)
        .collect();
    let base = 0x20 + segments.len() * 0x20;
    let headers = phoff + phnum * phentsize;
    let mut out = vec![0u8; base];
    out[..4].copy_from_slice(&0x1d3d_154fu32.to_le_bytes());
    out[0x18..0x1a].copy_from_slice(&(segments.len() as u16).to_le_bytes());
    out.extend_from_slice(&elf[..headers]);
    for (n, &(id, offset, size)) in segments.iter().enumerate() {
        let at = out.len();
        out.extend_from_slice(&elf[offset..offset + size]);
        let entry = 0x20 + n * 0x20;
        let flags = (1u64 << 11) | ((id as u64) << 20);
        for (k, v) in [flags, at as u64, size as u64, size as u64]
            .iter()
            .enumerate()
        {
            out[entry + k * 8..entry + k * 8 + 8].copy_from_slice(&v.to_le_bytes());
        }
    }
    out
}

/// A SELF is read through its unwrapping: the measured sha256 is the container's, and the listing
/// is the ELF's. The control: the same SELF with its inner ELF header garbled does not open.
#[test]
fn a_self_container_is_read_through_unwrap_self() {
    let f = fixture();
    let passes = nid("sceTinyPassesSecond");
    let plain = module_cache::open(&f.cache, None, &f.measured).expect("the ELF opens");
    let from_elf = listing::list(&plain, &passes, &f.measured, &naming()).expect("lists");
    let wrapped = wrap_in_self(&f.raw);
    let cache = copy_cache("self");
    std::fs::write(placed(&cache), &wrapped).expect("written");
    let mut measured = f.measured.clone();
    measured["image"]["sha256"] = Value::String(atlas_testkit::sha256(&wrapped));
    let image = module_cache::open(&cache, None, &measured).expect("the SELF opens");
    let listed = listing::list(&image, &passes, &measured, &naming()).expect("lists");
    assert!(!from_elf.is_empty());
    assert_eq!(show(&from_elf), show(&listed));

    let mut garbled = wrapped.clone();
    let base = 0x20 + usize::from(u16::from_le_bytes([wrapped[0x18], wrapped[0x19]])) * 0x20;
    garbled[base] = 0;
    std::fs::write(placed(&cache), &garbled).expect("written");
    measured["image"]["sha256"] = Value::String(atlas_testkit::sha256(&garbled));
    let why = module_cache::open(&cache, None, &measured)
        .err()
        .expect("refused");
    assert!(why.contains("decrypt"), "{why}");
}

/// ATL-66.2: the image is looked for under the platform the measured file's image names: a PS5
/// file at `<store>/ps5/firmware/<firmware>/…`, and the advice names `--platform ps5`. The control:
/// the same file with no platform (PS4) is found where tiny's PS4 module lies, and the PS5 one is
/// not found there.
#[test]
fn the_image_is_looked_for_under_the_platform_its_file_names() {
    let f = fixture();
    let mut ps5 = f.measured.clone();
    ps5["image"]["platform"] = Value::String("ps5".into());
    let why = module_cache::find(&f.cache, None, &ps5).expect_err("not under ps5");
    assert!(
        why.contains("ps5/firmware/1.00/system/common/lib/"),
        "{why}"
    );
    assert!(why.contains("--platform ps5 --firmware 1.00"), "{why}");
    let store = copy_cache("ps5");
    let under = store.join("ps5/firmware/1.00/system/common/lib/libSceTiny.sprx");
    std::fs::create_dir_all(under.parent().expect("a parent")).expect("mkdir");
    std::fs::rename(placed(&store), &under).expect("moved");
    assert_eq!(
        f.raw,
        module_cache::find(&store, None, &ps5).expect("found")
    );
    assert!(module_cache::find(&store, None, &f.measured).is_err());
    assert_eq!(
        f.raw,
        module_cache::find(&f.cache, None, &f.measured).expect("found")
    );
}
