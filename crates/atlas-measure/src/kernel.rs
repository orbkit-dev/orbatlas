// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The kernel interfaces one image uses (ATL-88 stage 2): its syscall stubs and the direct calls
//! of them ([`stubs`]), over every function start of the image, exported or not; and every import
//! with its call sites counted by class ([`imports`]). [`record`] is a library's `kernel` record,
//! the file `measured/<platform>/<lib>/kernel.json` (decision-26), read from the image alone:
//! nothing is run. Numbers, addresses and NIDs only; what a number or an import does is not
//! measured here (decision-20).

pub mod arguments;
pub mod imports;
pub mod stubs;
pub mod watched;

use atlas_image::callsites;
use atlas_image::sce::SceImage;
use atlas_probe::Module;
use serde_json::{json, Map, Value};

use crate::wrappers::ARGUMENT_REGISTERS;

pub const TASK_STUBS: &str = "ATL-88.10";
pub const TASK_IMPORTS: &str = "ATL-88.11";

const M_STUBS: &str = "every function start of the image, each .eh_frame start and each function \
    export's address, read as an export's syscall stub is read (crate::wrappers::stub_number, \
    ATL-68): its first twelve bytes exactly 48 c7 c0 <imm32> 49 89 ca 0f 05 (mov rax,imm32; mov \
    r10,rcx; syscall), the number being the imm32 below 0x80000000. Read, not run";
const A_STUBS: &str = "that a function is entered at its start, so the syscall its stub makes is \
    the number it puts in rax. A stub at an address no start names, or of another encoding, is not \
    found. Only the number: which syscall it is, what it is named and how many arguments the \
    kernel reads for it are not measured here (decision-20)";
const M_STUB_CALLS: &str = "every function start of the image, read over its extent (its \
    .eh_frame range, else the export's st_size) as a library file reads an export's stub calls \
    (crate::wrappers::read_stub_calls, ps4-abi ABI-85): with no backward branch and no indirect \
    jump in it, every direct call whose target is a stub as stubs reads one, and the argument \
    registers that reach it unchanged in one of the two exact forms that reading names (untouched, \
    or saved in a callee-saved register and restored right before the call). A function with no \
    such call is not listed; one the reading refuses is listed in not_read with the first of its \
    rules it fails";
const A_STUB_CALLS: &str = "that the code is the function's and is entered at its start: the \
    shape is read, not run, so a path is any path and none is known to be taken. Every callee \
    keeps rbx and r12-r15 as the System V ABI requires. A register not listed as unchanged may \
    still arrive unchanged by a form not read here; a call of a stub in another image (through an \
    import) is not a stub call here, it is a site of imports";
const M_IMPORTS: &str = "every site atlas-image's call sites find of each import of the image (a \
    linear decode of each executable segment from its first byte), counted by class: call (a \
    direct call of its PLT entry), tail (a direct jmp to it), indirect (a call or jmp through its \
    GOT slot, or through a data word its relocation fills), ref (any other rip-relative reference \
    to one of those). An import with no site is listed with zeros";
const A_IMPORTS: &str = "a site in data the linear decode read as code is a false positive this \
    cannot rule out, and code past where the decode lost step may hold sites it does not see; what \
    is passed at a site is not read here, and which of an import's exports it reaches is the \
    exporting image's own measurement";

fn hex(v: u64) -> String {
    format!("{v:#x}")
}

/// A register of [`ARGUMENT_REGISTERS`] as a file writes it: `rdi` .. `r9`.
fn argument_name(r: iced_x86::Register) -> &'static str {
    const NAMES: [&str; 6] = ["rdi", "rsi", "rdx", "rcx", "r8", "r9"];
    ARGUMENT_REGISTERS
        .iter()
        .position(|a| *a == r)
        .map_or("?", |i| NAMES[i])
}

/// `nids` into `entry` where there are any.
fn with_nids(mut entry: Map<String, Value>, nids: &[String]) -> Value {
    if !nids.is_empty() {
        entry.insert("nids".into(), json!(nids));
    }
    Value::Object(entry)
}

/// What [`image_file`] makes of a file of the store's firmware.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageFile {
    /// The image's `kernel.json`.
    Made(String),
    /// Laid out for another platform: not read with this one's loader (ps4-abi decision-29 §6b).
    OtherPlatform(atlas_image::sce::Platform),
    /// No Sony image (a file the store's dump holds that does not read as one, kept as the dump had
    /// it), and why.
    NotAnImage(String),
}

/// The `kernel.json` of the image at `path`, one no measured library reads, as its directory `dir`
/// below `images/` names it (ATL-88 stage 2, owner 2026-10-18; atlas-format's `image_kernel`): its
/// [`record`], named by its file name and the sha256 of its bytes, made as a library's is from the
/// image laid out for `platform`, at the `kernel` kind's digest. Nothing is run, so the image's
/// relocations are not held to what a run needs. A file that does not read as a Sony image, or one
/// laid out for another platform, is said so ([`ImageFile`]). Refused where the image reads and its
/// record cannot be made.
pub fn image_file(
    path: &std::path::Path,
    dir: &str,
    platform: atlas_image::sce::Platform,
) -> Result<ImageFile, String> {
    let at = |e: String| format!("{}: {e}", path.display());
    let bytes = std::fs::read(path).map_err(|e| at(e.to_string()))?;
    let read = atlas_image::sce::unwrap_self(bytes.clone()).and_then(|elf| {
        SceImage::parse(&elf)
            .map(|i| (elf, i))
            .map_err(|e| e.to_string())
    });
    let (elf, image) = match read {
        Ok(r) => r,
        Err(why) => return Ok(ImageFile::NotAnImage(why)),
    };
    if image.platform != platform {
        return Ok(ImageFile::OtherPlatform(image.platform));
    }
    let module = Module::parse_with(&elf, &image.load_spec()).map_err(|e| at(e.to_string()))?;
    let name = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let kernel = record(&elf, &module, &image, &name, &atlas_shared::sha256(&bytes)).map_err(at)?;
    let digest = crate::digests::kind_digest(atlas_format::layout::Family::Library, "kernel");
    atlas_format::image_kernel::render(dir, &kernel, &digest).map(ImageFile::Made)
}

/// The `kernel` record of the image `elf` (parsed as `module` and `image`), named by its file name
/// `name` and its `sha256`: the image read, which for a library measured from another of its images
/// (`measured_elsewhere`) is that image, not the one its `core` names. Its `stubs`, its
/// `stub_calls` and its `imports`, each with its method, what it assumes and its task. Refused where
/// the image's tables of functions and imports do not read: an empty list would claim the image has
/// none.
pub fn record(
    elf: &[u8],
    module: &Module,
    image: &SceImage,
    name: &str,
    sha256: &str,
) -> Result<Value, String> {
    let parsed = callsites::Image::parse(elf)?;
    let starts = stubs::starts(&parsed.functions(), &image.exports);
    let found: Vec<Value> = stubs::stubs(module, &starts)
        .into_iter()
        .map(|s| {
            let mut e = Map::new();
            e.insert("address".into(), json!(hex(s.address)));
            e.insert("nr".into(), json!(s.nr));
            with_nids(e, &s.nids)
        })
        .collect();
    let (read, not_read) = stubs::stub_calls(module, &starts);
    let functions: Vec<Value> = read
        .into_iter()
        .map(|f| {
            let calls: Vec<Value> = f
                .calls
                .iter()
                .map(|c| {
                    let unchanged: Vec<&str> =
                        c.unchanged.iter().map(|r| argument_name(*r)).collect();
                    json!({
                        "at": hex(c.at),
                        "stub": hex(c.stub),
                        "nr": c.nr,
                        "unchanged": unchanged,
                    })
                })
                .collect();
            let mut e = Map::new();
            e.insert("function".into(), json!(hex(f.start.address)));
            e.insert("calls".into(), json!(calls));
            with_nids(e, &f.start.nids)
        })
        .collect();
    let not_read: Vec<Value> = not_read
        .into_iter()
        .map(|(start, why)| {
            let mut e = Map::new();
            e.insert("function".into(), json!(hex(start.address)));
            e.insert("reason".into(), json!(why.word()));
            with_nids(e, &start.nids)
        })
        .collect();
    let uses: Vec<Value> = imports::imports(&parsed)
        .into_iter()
        .map(|u| {
            let mut e = Map::new();
            e.insert("nid".into(), json!(u.nid));
            if let Some(l) = &u.library {
                e.insert("library".into(), json!(l));
            }
            if let Some(m) = &u.module {
                e.insert("module".into(), json!(m));
            }
            e.insert("call".into(), json!(u.call));
            e.insert("tail".into(), json!(u.tail));
            e.insert("indirect".into(), json!(u.indirect));
            e.insert("ref".into(), json!(u.refs));
            Value::Object(e)
        })
        .collect();
    Ok(json!({
        "image": name,
        "sha256": sha256,
        "stubs": {
            "method": M_STUBS,
            "assumes": A_STUBS,
            "task": TASK_STUBS,
            "found": found,
        },
        "stub_calls": {
            "method": M_STUB_CALLS,
            "assumes": A_STUB_CALLS,
            "task": TASK_STUBS,
            "functions": functions,
            "not_read": not_read,
        },
        "imports": {
            "method": M_IMPORTS,
            "assumes": A_IMPORTS,
            "task": TASK_IMPORTS,
            "found": uses,
        },
    }))
}
