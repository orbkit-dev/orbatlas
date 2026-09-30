// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ABI-162: a call of an import from libc itself (libSceLibcInternal), which nothing measures, gets
//! FreeBSD's page's prototype in the C, marked as not checked against a measurement. The controls:
//! the same import from another library, and a name for its NID that does not hash to it, keep
//! Ghidra's guess. ⚠ A missing decomp, the toolchain or the pinned FreeBSD tree is a failure, never
//! a skip.

mod support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use atlas_app::code::{Code, Said};
use atlas_app::workbench::Workbench;
use atlas_app::{NamesPath, Session};
use atlas_choices::names::nid;

fn root() -> PathBuf {
    support::root().to_path_buf()
}

const PAGE: &str = "lib/libc/string/memcpy.3";

/// libc_caller.c's module importing memcpy from `from`, measured, over the pinned tree's memcpy
/// page; the import named `name` (by ps4libdoc, as the workbench is given it).
fn wb(dir: &Path, from: &str, name: &str) -> Workbench {
    let _ = std::fs::remove_dir_all(dir);
    let module = support::sce_module::build_libc_caller(&dir.join("build"), from)
        .expect("libc_caller.c builds");
    let cache = dir.join("ps4/firmware");
    let placed = cache.join("1.00/system/common/lib/libSceLibcCaller.sprx");
    std::fs::create_dir_all(placed.parent().expect("a parent")).expect("mkdir");
    std::fs::copy(&module, &placed).expect("placed");
    let options = atlas_measure::ingest::Options {
        library: "libSceLibcCaller".into(),
        ..Default::default()
    };
    let measured = atlas_measure::ingest::ingest(&placed, &options).expect("ingests");
    let pins = root().join("pins.toml");
    let trees = support::pins::read_freebsd(&pins).expect("the trees");
    let page = trees[0].checkout().expect("a tree").join(PAGE);
    let text = std::fs::read_to_string(&page)
        .unwrap_or_else(|e| panic!("{}: {e}: run `cargo xtask bootstrap`", page.display()));
    let pages = dir.join("freebsd");
    std::fs::create_dir_all(pages.join("lib/libc/string")).expect("mkdir");
    std::fs::write(pages.join(PAGE), text).expect("write");
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    let path = NamesPath::new(dir.join("names/libSceLibcCaller.yaml")).expect("a names path");
    let session = Session::from_parts(path, measured, None)
        .expect("opens")
        .with_freebsd(&pages, &trees[0].label())
        .expect("the page")
        .with_freebsd_headers(trees, support::pins::llvm_bin(&pins).expect("LLVM"));
    let names = BTreeMap::from([(nid("memcpy"), name.to_string())]);
    let code = Code::open(&cache, session.measured())
        .with_names(names)
        .with_ghidra(support::pins::ghidra(&pins).expect("the [ghidra] pin"));
    let mut wb = Workbench::new(session).with_code(code);
    let copy = nid("sceLibcCallerCopy");
    let i = wb
        .session
        .functions()
        .iter()
        .position(|r| r.nid == copy)
        .expect("listed");
    wb.select(i);
    wb
}

/// What the C of sceLibcCallerCopy says memcpy's prototype rests on, and the C.
fn memcpy_said(wb: &Workbench, name: &str) -> (Said, String) {
    let c = wb.decompile_shown().expect("the C");
    let text: String = c
        .lines
        .iter()
        .map(|l| l.text())
        .collect::<Vec<_>>()
        .join("\n");
    let said = c
        .lines
        .iter()
        .flat_map(|l| l.calls.iter())
        .find(|k| k.name == name)
        .map(|k| k.said.clone())
        .unwrap_or_else(|| panic!("no call of {name} in {text}"));
    (said, text)
}

#[test]
fn an_import_of_memcpy_from_libc_gets_freebsds_page_unchecked() {
    let tmp = std::env::temp_dir();
    let dir = tmp.join(format!("ps4-abi-libc-import-{}", std::process::id()));
    let wb = wb(&dir, "libSceLibcInternal", "memcpy");
    let (said, text) = memcpy_said(&wb, "memcpy");
    assert_eq!("libc_unchecked", said.kind(), "{said:?}\n{text}");
    assert_eq!('◑', said.mark());
    assert!(
        said.words().contains("not checked against a measurement")
            && said
                .words()
                .contains("void *memcpy(void *dst, const void *src, size_t len)")
            && said.words().contains("memcpy.3:46")
            && said.words().contains("libSceLibcInternal"),
        "{}",
        said.words()
    );
    // The page's types reach the call's declaration, as decomp prints it.
    let c = wb.decompile_shown().expect("the C");
    assert!(
        c.lines.iter().any(|l| l.text().contains("memcpy(")),
        "{text}"
    );
    std::fs::remove_dir_all(&dir).ok();

    // The control: the same import from another library keeps Ghidra's guess.
    let dir = tmp.join(format!("ps4-abi-libc-import-other-{}", std::process::id()));
    let wb = self::wb(&dir, "libSceNotLibc", "memcpy");
    let (said, text) = memcpy_said(&wb, "memcpy");
    assert!(said.is_guess(), "{said:?}\n{text}");
    std::fs::remove_dir_all(&dir).ok();

    // The control: a name that does not hash to the import's NID is not used for a page.
    let dir = tmp.join(format!("ps4-abi-libc-import-hash-{}", std::process::id()));
    let wb = self::wb(&dir, "libSceLibcInternal", "memmove");
    let (said, text) = memcpy_said(&wb, "memmove");
    assert!(said.is_guess(), "{said:?}\n{text}");
    std::fs::remove_dir_all(&dir).ok();
}
