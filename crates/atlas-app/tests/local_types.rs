// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ABI-166: a stack local typed as an array or as a structure of its image, mapped before the first
//! decompile, over locals.c's module; decomp's null printing on by default; overlapping forced
//! locals refused before decomp is asked. Each with its control. ⚠ A missing decomp, toolchain or
//! pinned FreeBSD tree is a failure, never a skip.

mod support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use atlas_app::code::Code;
use atlas_app::workbench::Workbench;
use atlas_app::{NamesPath, Session};
use atlas_choices::names::nid;

fn root() -> PathBuf {
    support::root().to_path_buf()
}

/// locals.c's module in a store under `dir`, measured, and its sha256.
fn placed(dir: &Path) -> (serde_json::Value, String) {
    let module = support::sce_module::build_locals(&dir.join("build")).expect("locals.c builds");
    let placed = dir.join("ps4/firmware/1.00/system/common/lib/libSceLocals.sprx");
    std::fs::create_dir_all(placed.parent().expect("a parent")).expect("mkdir");
    std::fs::copy(&module, &placed).expect("placed");
    let options = atlas_measure::ingest::Options {
        library: "libSceLocals".into(),
        firmware: Some("1.00".into()),
        source_path: Some("/system/common/lib/libSceLocals.sprx".into()),
        ..Default::default()
    };
    let measured = atlas_measure::ingest::ingest(&placed, &options).expect("ingests");
    let (sha, _) = atlas_project::store::hash_file(&placed).expect("hashed");
    (measured, sha)
}

/// The annotations file for the image `sha`: its `locals` and `structures` entries.
fn annotations(dir: &Path, sha: &str, locals: &[String], structures: &[String]) -> PathBuf {
    let file = dir.join("annotations/ps4/1.00/libSceLocals.yaml");
    std::fs::create_dir_all(file.parent().expect("a parent")).expect("mkdir");
    let mut text = format!(
        "schema: \"ps4-abi-annotations/1\"\nlibrary: \"libSceLocals\"\nimage: \
         {{\"path\":\"/system/common/lib/libSceLocals.sprx\",\"sha256\":\"{sha}\"}}\n"
    );
    for (section, list) in [("locals", locals), ("structures", structures)] {
        if !list.is_empty() {
            text.push_str(&format!("\n{section}:\n"));
            for l in list {
                text.push_str(&format!("- {l}\n"));
            }
        }
    }
    std::fs::write(&file, text).expect("written");
    file
}

/// The C of `function` over the annotations as they are now, and what of them it says; `options`
/// false sends decomp none of its print options (the control).
fn c_of(dir: &Path, measured: &serde_json::Value, function: &str, options: bool) -> String {
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    let path = NamesPath::new(dir.join("names/libSceLocals.yaml")).expect("a names path");
    let pins = root().join("pins.toml");
    let trees = support::pins::read_freebsd(&pins).expect("the trees");
    let page = "lib/libc/string/memcpy.3";
    let pages = dir.join("freebsd");
    std::fs::create_dir_all(pages.join("lib/libc/string")).expect("mkdir");
    let text = std::fs::read_to_string(trees[0].checkout().expect("a tree").join(page))
        .expect("run `cargo xtask bootstrap`");
    std::fs::write(pages.join(page), text).expect("write");
    let session = Session::from_parts(path, measured.clone(), None)
        .expect("opens")
        .with_annotations(&dir.join("annotations"))
        .expect("annotations/")
        .with_freebsd(&pages, &trees[0].label())
        .expect("the page")
        .with_freebsd_headers(trees, support::pins::llvm_bin(&pins).expect("LLVM"));
    let g = support::pins::ghidra(&pins).expect("the [ghidra] pin");
    assert!(g.binary.is_file(), "no decomp: run `cargo xtask bootstrap`");
    let names = BTreeMap::from([(nid("memcpy"), "memcpy".to_string())]);
    let mut code = Code::open(&dir.join("ps4/firmware"), session.measured())
        .with_names(names)
        .with_ghidra(g);
    if !options {
        code = code.without_print_options();
    }
    let mut wb = Workbench::new(session).with_code(code);
    let n = nid(function);
    let i = wb
        .marks()
        .rows
        .iter()
        .position(|r| r.nid == n)
        .expect("listed");
    wb.select(i);
    let p = wb.decompile_shown().expect("the C");
    let mut out: Vec<String> = p.annotations.clone();
    out.extend(p.lines.iter().map(|l| l.text()));
    out.join("\n")
}

fn source() -> &'static str {
    "[{\"for\":[\"name\",\"type\"],\"kind\":\"reading\",\"image\":\"libSceLocals.sprx\",\"at\":\"0x0\"}]"
}

/// A stack local of sceLocalsBuffer at -0x58.
fn local(measured: &serde_json::Value, name: &str, ty: &str, stack: &str) -> String {
    let at = measured["functions"][nid("sceLocalsBuffer")]["address"]
        .as_str()
        .expect("an address")
        .to_string();
    format!(
        "{{\"function\":\"{at}\",\"stack\":\"{stack}\",\"name\":\"{name}\",\"type\":\"{ty}\",\"sources\":{}}}",
        source()
    )
}

#[test]
fn a_local_typed_as_an_array_or_a_structure_reads_as_one_and_null_prints() {
    let dir = std::env::temp_dir().join(format!("ps4-abi-local-types-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (measured, sha) = placed(&dir);

    // The control: with no annotation decomp keeps the buffer as several locals.
    annotations(&dir, &sha, &[], &[]);
    let plain = c_of(&dir, &measured, "sceLocalsBuffer", true);
    assert!(plain.matches("Stack_").count() >= 4, "{plain}");

    // The array: one local, declared [64], read at + 4.
    annotations(
        &dir,
        &sha,
        &[local(&measured, "buf", "uint8_t [64]", "-0x58")],
        &[],
    );
    let array = c_of(&dir, &measured, "sceLocalsBuffer", true);
    assert!(array.contains("buf [64]"), "{array}");
    assert!(array.contains("buf + 4"), "{array}");
    assert!(!array.contains("Stack_"), "{array}");

    // A structure of the image: its field read by name, where the plain array read + 4.
    let req = format!(
        "{{\"name\":\"req\",\"size\":64,\"fields\":[{{\"offset\":0,\"size\":4,\"name\":\"hdr\",\"type\":\"uint32_t\",\"sources\":{s}}},{{\"offset\":4,\"size\":60,\"name\":\"data\",\"type\":\"uint8_t [60]\",\"sources\":{s}}}],\"sources\":{t}}}",
        s = source(),
        t = source().replace("\"name\",\"type\"", "\"structure\"")
    );
    let file = annotations(
        &dir,
        &sha,
        &[local(&measured, "r", "struct req", "-0x58")],
        std::slice::from_ref(&req),
    );
    let doc = atlas_choices::annotations::read(&std::fs::read_to_string(&file).expect("read"))
        .expect("reads");
    assert!(
        atlas_choices::annotations::check(&doc, None)
            .faults
            .is_empty(),
        "{:?}",
        atlas_choices::annotations::check(&doc, None).faults
    );
    let structure = c_of(&dir, &measured, "sceLocalsBuffer", true);
    assert!(structure.contains("r.data"), "{structure}");
    assert!(!structure.contains("+ 4"), "{structure}");

    // NULL for a null pointer, by default; the control, without the option, the cast zero.
    let null = c_of(&dir, &measured, "sceLocalsNull", true);
    assert!(null.contains("NULL"), "{null}");
    let bare = c_of(&dir, &measured, "sceLocalsNull", false);
    assert!(!bare.contains("NULL") && bare.contains("0x0"), "{bare}");

    // Overlapping forced locals: check refuses them, and the driver sends only the first, so the C
    // is there (decomp gives none for an overlap).
    let file = annotations(
        &dir,
        &sha,
        &[
            local(&measured, "buf", "uint8_t [64]", "-0x58"),
            local(&measured, "tail", "uint64_t", "-0x38"),
        ],
        &[],
    );
    let doc = atlas_choices::annotations::read(&std::fs::read_to_string(&file).expect("read"))
        .expect("reads");
    let faults = atlas_choices::annotations::check(&doc, None).faults;
    assert!(faults.iter().any(|f| f.code == "overlap"), "{faults:?}");
    let overlapped = c_of(&dir, &measured, "sceLocalsBuffer", true);
    assert!(overlapped.contains("overlaps"), "{overlapped}");
    assert!(overlapped.contains("buf [64]"), "{overlapped}");
    std::fs::remove_dir_all(&dir).ok();
}

/// A local's type naming a structure the file does not have is refused (the control: named, it is
/// not).
#[test]
fn a_local_typed_as_an_unknown_structure_is_refused() {
    let doc = |structures: &str| {
        let text = format!(
            "schema: \"ps4-abi-annotations/1\"\nlibrary: \"libSceLocals\"\nimage: \
             {{\"path\":\"/system/common/lib/libSceLocals.sprx\",\"sha256\":\"{}\"}}\n\nlocals:\n- \
             {{\"function\":\"0x10\",\"stack\":\"-0x58\",\"name\":\"r\",\"type\":\"struct req\",\"sources\":{}}}\n{structures}",
            "0".repeat(64),
            source()
        );
        atlas_choices::annotations::read(&text).expect("reads")
    };
    let faults = atlas_choices::annotations::check(&doc(""), None).faults;
    assert!(
        faults.iter().any(|f| f.code == "unknown-structure"),
        "{faults:?}"
    );
    let named = format!(
        "\nstructures:\n- {{\"name\":\"req\",\"size\":8,\"sources\":{}}}\n",
        source()
    );
    let faults = atlas_choices::annotations::check(&doc(&named), None).faults;
    assert!(
        !faults.iter().any(|f| f.code == "unknown-structure"),
        "{faults:?}"
    );
}
