// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! atl-107.79: an image with a word only the loader knows, the module's number a relocation of type
//! `R_X86_64_DTPMOD64` puts beside a thread-local variable's offset. tiny.c's `fnReadsExternal`
//! reads gTinyExternal's address from a word a relocation fills; the tests make that relocation
//! one of the loader's number, in a copy of the image, and choose what the file has there. The
//! clean image and the other choice are the controls.

use std::path::Path;

use atlas_image::callsites;
use atlas_image::sce::{nid, SceImage};
use atlas_probe::Module;
use serde_json::{json, Value};

const READS: &str = "fnReadsExternal";

/// The word [`READS`] loads the address from, where the file holds it, and where the file holds the
/// `r_info` of the relocation that fills it.
fn word(elf: &[u8]) -> (u64, usize, usize) {
    let image = SceImage::parse(elf).expect("parses");
    let export = image
        .exports
        .iter()
        .find(|e| e.nid == nid(READS))
        .expect("exported");
    let module = Module::parse_with(elf, &image.load_spec()).expect("parses");
    let code = module.bytes_from(export.address).expect("mapped");
    let at = iced_x86::Decoder::with_ip(
        64,
        &code[..export.size as usize],
        export.address,
        iced_x86::DecoderOptions::NONE,
    )
    .iter()
    .find(|i| i.is_ip_rel_memory_operand())
    .map(|i| i.ip_rel_memory_address())
    .expect("a rip-relative load");
    let u64_at = |i: usize| u64::from_le_bytes(elf[i..i + 8].try_into().expect("8 bytes"));
    let info: Vec<usize> = (0..elf.len() - 24)
        .filter(|&i| u64_at(i) == at)
        .map(|i| i + 8)
        .filter(|&i| {
            let copy = of_type(elf, i, 16);
            Module::parse_with(&copy, &image.load_spec())
                .is_ok_and(|m| atlas_image::sce::loader_words(&m) == [at])
        })
        .collect();
    let [info] = info[..] else {
        panic!("{info:?}: not one entry for the word at {at:#x}");
    };
    (at, file_at(elf, at), info)
}

/// Where the file holds the byte at `address`.
fn file_at(elf: &[u8], address: u64) -> usize {
    let u64_at = |i: usize| u64::from_le_bytes(elf[i..i + 8].try_into().expect("8 bytes"));
    let phoff = u64_at(0x20) as usize;
    (0..usize::from(elf[0x38]))
        .map(|i| phoff + i * 56)
        .filter(|&p| matches!(elf[p..p + 4], [1, 0, 0, 0] | [0x10, 0, 0, 0x61]))
        .map(|p| (u64_at(p + 8), u64_at(p + 16), u64_at(p + 32)))
        .find(|(_, vaddr, filesz)| (*vaddr..vaddr + filesz).contains(&address))
        .map(|(offset, vaddr, _)| (offset + address - vaddr) as usize)
        .expect("in the file")
}

/// `elf` with `value` written at `at`.
fn with(elf: &[u8], at: usize, value: u64) -> Vec<u8> {
    let mut out = elf.to_vec();
    out[at..at + 8].copy_from_slice(&value.to_le_bytes());
    out
}

/// `elf` with the relocation whose `r_info` is at `info` of type `r_type`, its symbol kept.
fn of_type(elf: &[u8], info: usize, r_type: u32) -> Vec<u8> {
    let mut out = elf.to_vec();
    out[info..info + 4].copy_from_slice(&r_type.to_le_bytes());
    out
}

/// The words the call sites of `elf` take for an import's address.
fn import_words(elf: &[u8]) -> Vec<u64> {
    let image = callsites::Image::parse(elf).expect("parses");
    image.imports.into_iter().flat_map(|i| i.data).collect()
}

fn ingested(dir: &Path, elf: &[u8]) -> Result<Value, String> {
    let path = dir.join("libSceTiny.sprx");
    std::fs::write(&path, elf).expect("written");
    let options = atlas_measure::ingest::Options {
        library: "libSceTiny".into(),
        firmware: Some("n/a: built from tests/synthetic/tiny.c".into()),
        source_path: Some("tests/synthetic/tiny.c".into()),
        ..Default::default()
    };
    atlas_measure::ingest::ingest(&path, &options).map_err(|e| e.to_string())
}

/// On either platform's image: the file names the word; the function that reads it is recorded as
/// ended there, with no return; nothing measured changes with what the file has at the word; and
/// every other function is as the clean image's. The controls: the clean image names no word and
/// its function returns, and the same entry of another unknown type (18, `R_X86_64_TPOFF64`)
/// refuses the image.
#[test]
fn a_function_that_reads_a_word_only_the_loader_knows_is_measured_up_to_it() {
    for ps5 in [false, true] {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let build = if ps5 {
            atlas_testkit::sce::build_ps5
        } else {
            atlas_testkit::sce::build
        };
        let elf = std::fs::read(build(&dir.join("build"), &[]).expect("builds")).expect("read");
        let (at, held, info) = word(&elf);
        let clean = ingested(&dir, &elf).expect("ingests");
        assert!(clean["image"].get("loader_words").is_none());
        let returned = &clean["functions"][nid(READS)];
        assert!(returned["not_established"].get("end").is_none());
        assert!(returned.get("returns").is_some(), "{returned:#}");

        let planted = of_type(&elf, info, 16);
        // The call sites take the word for no import's, though the entry names a symbol.
        let mut others = import_words(&elf);
        assert!(others.contains(&at), "{others:x?}");
        others.retain(|w| *w != at);
        assert_eq!(others, import_words(&planted));
        let doc = ingested(&dir, &with(&planted, held, 0)).expect("ingests");
        assert_eq!(
            json!([format!("{at:#x}")]),
            doc["image"]["loader_words"]["addresses"]
        );
        let ended = &doc["functions"][nid(READS)];
        let why = ended["not_established"]["end"].as_str().expect("an end");
        assert!(
            why.contains(&format!("reads the word at {at:#x}")) && why.contains("DTPMOD64"),
            "{why}"
        );
        assert!(ended.get("returns").is_none(), "{ended:#}");

        // What the file has there reaches nothing: an address of the image, which a run would read
        // through, gives the same file but for the image's own sha256.
        let mut other = ingested(&dir, &with(&planted, held, at)).expect("ingests");
        assert_ne!(doc["image"]["sha256"], other["image"]["sha256"]);
        other["image"]["sha256"] = doc["image"]["sha256"].clone();
        other["kernel"]["sha256"] = doc["kernel"]["sha256"].clone();
        assert_eq!(doc, other);

        // Every other function, as the clean image's.
        let mut same = doc["functions"].clone();
        same[nid(READS)] = returned.clone();
        assert_eq!(clean["functions"], same);
        assert_eq!(clean["structures"], doc["structures"]);

        let why = ingested(&dir, &of_type(&elf, info, 18)).expect_err("refused");
        assert!(why.contains("1 of type 18"), "{why}");

        validated(&doc);
    }
}

/// The record is held to its schema: addresses, ascending, at least one.
fn validated(doc: &Value) {
    let faults = |d: &Value| -> Vec<String> {
        atlas_format::validate::check_value(d, false)
            .into_iter()
            .filter(|f| f.at.starts_with("image"))
            .map(|f| format!("{}: {}", f.at, f.code))
            .collect()
    };
    assert_eq!(Vec::<String>::new(), faults(doc));
    for (addresses, fault) in [
        (json!([]), "image.loader_words.addresses: empty-array"),
        (
            json!(["word"]),
            "image.loader_words.addresses[0]: bad-format",
        ),
        (
            json!(["0x20", "0x10"]),
            "image.loader_words.addresses: bad-order",
        ),
    ] {
        let mut wrong = doc.clone();
        wrong["image"]["loader_words"]["addresses"] = addresses;
        assert_eq!(vec![fault.to_string()], faults(&wrong));
    }
}

/// Every run of an export ends before the word, the planted paths' too (ps4-abi ABI-30): a function
/// that reads it only where its first argument is 0, and uses its second where the word is not 0,
/// has the same facts whatever the file has there. The control: in the clean image, whose
/// relocation fills the word, the run that plants 0 goes on to the second argument.
#[test]
fn a_planted_paths_run_ends_before_the_word_too() {
    const PLANTED: &str = "fnTwoArgs";
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let built = atlas_testkit::sce::build(&dir.join("build"), &[]).expect("builds");
    let elf = std::fs::read(built).expect("read");
    let (at, held, info) = word(&elf);
    let image = SceImage::parse(&elf).expect("parses");
    let export = image
        .exports
        .iter()
        .find(|e| e.nid == nid(PLANTED))
        .expect("exported");
    let mut code = vec![0x48, 0x85, 0xff, 0x75, 0x12]; // test rdi, rdi; jne out
    code.extend([0x48, 0x8b, 0x05]); // mov rax, [rip + word]
    code.extend(((at as i64 - export.address as i64 - 12) as i32).to_le_bytes());
    code.extend([0x48, 0x85, 0xc0, 0x74, 0x06]); // test rax, rax; je out
    code.extend([0xc7, 0x06, 1, 0, 0, 0, 0xc3]); // mov dword [rsi], 1; out: ret
    assert!(code.len() as u64 <= export.size, "{} bytes", export.size);
    let mut elf = elf.clone();
    let from = file_at(&elf, export.address);
    elf[from..from + code.len()].copy_from_slice(&code);

    let floor = |doc: &Value| doc["functions"][nid(PLANTED)]["arity"]["floor"]["value"].clone();
    let clean = ingested(&dir, &elf).expect("ingests");
    assert_eq!(
        json!(2),
        floor(&clean),
        "{:#}",
        clean["functions"][nid(PLANTED)]
    );
    let planted = of_type(&elf, info, 16);
    let function = |value: u64| {
        let doc = ingested(&dir, &with(&planted, held, value)).expect("ingests");
        doc["functions"][nid(PLANTED)].clone()
    };
    let (zero, one) = (function(0), function(1));
    assert_eq!(zero, one);
    assert_ne!(json!(2), zero["arity"]["floor"]["value"]);
}
