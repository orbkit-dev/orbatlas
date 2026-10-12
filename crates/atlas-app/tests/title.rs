// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-69: a PS5 title read before the store copies it (`commands::store::read_title`), over a
//! title built here: tiny_caller built as a PS5 module, in the SELF the PS5 titles ship it in
//! (`atlas_testkit::sce::in_self`), a `.esbak` beside it of the ELF it was made from or of another,
//! so what each file is said to be is known by construction. No title's file is read.

use std::path::{Path, PathBuf};

use atlas_app::commands::store::read_title;
use atlas_image::sce::self_digest;
use atlas_project::store::sha256_hex;

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn scratch(name: &str) -> Scratch {
    let dir = std::env::temp_dir().join(format!("atlas-app-title-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    Scratch(dir)
}

fn write(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("mkdir");
    std::fs::write(path, bytes).expect("written");
}

fn digest_of(bytes: &[u8]) -> [u8; 32] {
    let hex = sha256_hex(bytes);
    let mut out = [0u8; 32];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).expect("hex");
    }
    out
}

/// The SELF records the sha256 of the ELF it was made from, where the PS5 titles' SELFs hold it;
/// it reads back as given, and the ELF inside unwraps and reads as PS5's. The controls: a plain ELF
/// and a SELF cut short record none.
#[test]
fn a_self_records_the_sha256_of_the_elf_it_was_made_from() {
    let s = scratch("digest");
    let ps5 = std::fs::read(
        atlas_testkit::sce::build_caller_ps5(&s.0.join("caller")).expect("the PS5 caller builds"),
    )
    .expect("built");
    let wrapped = atlas_testkit::sce::in_self(&ps5, digest_of(&ps5));
    assert_eq!(Some(sha256_hex(&ps5)), self_digest(&wrapped));
    let elf = atlas_image::sce::unwrap_self(wrapped.clone()).expect("unwraps");
    assert_eq!(
        Ok(atlas_image::sce::Platform::Ps5),
        atlas_image::sce::platform(&elf)
    );
    let read = atlas_image::sce::SceImage::parse(&elf).expect("reads");
    assert_eq!(
        atlas_image::sce::SceImage::parse(&ps5)
            .expect("reads")
            .imports,
        read.imports
    );
    assert!(!read.imports.is_empty());
    // The controls.
    assert_eq!(None, self_digest(&ps5), "a plain ELF");
    let header = 0x20 + 0x20 * usize::from(wrapped[0x18]);
    assert_eq!(None, self_digest(&wrapped[..header + 0x40]), "cut short");
}

/// What each file of a title is said to be. A `.esbak` is never copied; why is said by what it is:
/// the ELF its SELF was made from, an image other than the one its SELF holds (a note names both,
/// their sha256 and their param words), or a backup with no SELF of its name. An image laid out for
/// another platform and one that does not read are copied and named. The controls are the cases
/// themselves: the same `.esbak` beside a SELF that records another sha256 is said to be another
/// image, and the PS5 image filed under PS4 is named as laid out for PS5.
#[test]
fn a_titles_backups_are_left_and_said_what_they_are() {
    let s = scratch("read");
    let ps5 = std::fs::read(
        atlas_testkit::sce::build_caller_ps5(&s.0.join("caller")).expect("the PS5 caller builds"),
    )
    .expect("built");
    let ps4 = std::fs::read(
        atlas_testkit::sce::build_caller(&s.0.join("caller4")).expect("the PS4 caller builds"),
    )
    .expect("built");
    let title = s.0.join("PPSA00001-app0");
    write(
        &title.join("eboot.bin"),
        &atlas_testkit::sce::in_self(&ps5, digest_of(&ps5)),
    );
    write(&title.join("eboot.bin.esbak"), &ps5);
    // libc.prx's SELF holds the image it was made from, and the .esbak beside it is another.
    let mut other = ps5.clone();
    *other.last_mut().expect("bytes") ^= 0xff;
    write(
        &title.join("sce_module/libc.prx"),
        &atlas_testkit::sce::in_self(&ps5, digest_of(&ps5)),
    );
    write(&title.join("sce_module/libc.prx.esbak"), &other);
    write(&title.join("sce_sys/about/right.sprx.esbak"), &ps5);
    write(&title.join("sce_module/ps4.prx"), &ps4);
    let mut unread = vec![0x4f, 0x15, 0x3d, 0x1d];
    unread.resize(64, 0);
    write(&title.join("sce_module/cut.prx"), &unread);
    write(
        &title.join("sce_sys/param.json"),
        b"{\"titleId\": \"PPSA00001\"}",
    );
    let keep: Vec<PathBuf> = [
        "eboot.bin",
        "eboot.bin.esbak",
        "sce_module/cut.prx",
        "sce_module/libc.prx",
        "sce_module/libc.prx.esbak",
        "sce_module/ps4.prx",
        "sce_sys/about/right.sprx.esbak",
        "sce_sys/param.json",
    ]
    .into_iter()
    .map(PathBuf::from)
    .collect();
    let titled = read_title(&title, &keep, "ps5").expect("reads");
    let left: Vec<(String, String)> = titled
        .left
        .iter()
        .map(|(p, why)| (p.display().to_string(), why.clone()))
        .collect();
    assert_eq!(
        vec![
            (
                "eboot.bin.esbak".to_string(),
                "the ELF eboot.bin was made from: eboot.bin records its sha256".to_string()
            ),
            (
                "sce_module/libc.prx.esbak".to_string(),
                "not the ELF sce_module/libc.prx holds: see the note".to_string()
            ),
            (
                "sce_sys/about/right.sprx.esbak".to_string(),
                "a backup: no SELF sce_sys/about/right.sprx beside it says what it is".to_string()
            ),
        ],
        left
    );
    let notes = titled.notes.join("\n");
    assert!(
        notes.contains(&format!(
            "sce_module/libc.prx holds an image other than sce_module/libc.prx.esbak: \
             sce_module/libc.prx records sha256 {}, sce_module/libc.prx.esbak has {}",
            sha256_hex(&ps5),
            sha256_hex(&other)
        )),
        "{notes}"
    );
    assert!(
        notes.contains("sce_module/libc.prx's param holds 0x")
            && notes.contains("libc.prx is copied, as the title holds it"),
        "{notes}"
    );
    assert!(
        notes.contains("1 image(s) do not read and are copied unread: sce_module/cut.prx"),
        "{notes}"
    );
    assert!(
        notes.contains(
            "1 image(s) are laid out for another platform than ps5: sce_module/ps4.prx (ps4)"
        ),
        "{notes}"
    );
    // The control: filed under PS4, the PS5 images are the ones named.
    let as_ps4 = read_title(&title, &keep, "ps4").expect("reads");
    assert!(
        as_ps4
            .notes
            .iter()
            .any(|n| n.contains("eboot.bin (ps5)") && n.contains("sce_module/libc.prx (ps5)")),
        "{:?}",
        as_ps4.notes
    );
}
