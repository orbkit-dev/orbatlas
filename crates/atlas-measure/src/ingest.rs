// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! One module in, `measured/<lib>.json` out, deterministically. ps4-abi ABI-1, ported in ps4-abi ABI-13.
//!
//! This loops, aggregates, attributes and writes. What it measures, `atlas-probe` measures: the SCE
//! knowledge reaches `atlas-probe` as a `LoadSpec` (`sce::load_spec`), never as constants inside it.
//! Carried from ps4-abi's `abi-core/src/ingest.rs` (ATL-5.7). ⚠ The text it writes (methods, notes,
//! the reproduce commands and the tool's name) is ps4-abi's, byte for byte, so measured/ reproduces;
//! only the revision, this build's measuring digest, differs.
//!
//! Determinism is the property that makes the output auditable: a reviewer reruns this and diffs.
//! So every collection is sorted, every path in the file is relative or a console path, and the
//! input's sha256 stands where a timestamp would otherwise be.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use atlas_probe::{disassemble, to_json, ImportReturn, Inputs, Module, ProbeConfig, Prober};
use serde_json::{json, Map, Value};

use crate::variadic;
use atlas_image::sce::{self, SceImage};

pub const SCHEMA: &str = "ps4-abi/4";

/// An ioctl command's direction as the files write it: `void`, `out`, `in` or `in_out`.
pub fn direction_name(direction: atlas_shared::ioccom::Direction) -> &'static str {
    use atlas_shared::ioccom::Direction;
    match direction {
        Direction::Void => "void",
        Direction::Out => "out",
        Direction::In => "in",
        Direction::InOut => "in_out",
    }
}

/// The sha256 of the sources that produce a number in the output, computed by `build.rs`. A content
/// digest rather than a git revision, so a file regenerated at a later commit that changed nothing
/// here is byte-identical.
pub const MEASURING_DIGEST: &str = env!("ORBATLAS_MEASURING_DIGEST");

/// What `build.rs` hashed into [`MEASURING_DIGEST`], `;`-separated: tests/measuring_sources.rs holds it to
/// the modules the ingest and the sweep reach.
pub const MEASURING_SOURCES: &str = env!("ORBATLAS_MEASURING_SOURCES");

// ⚠ Which task produced a number is provenance of the same kind as the method, and the generated
// header names it (ps4-abi ABI-4 AC3).
const TASK: &str = "ABI-1";
const TASK_VARIADIC: &str = "ABI-6";
const TASK_WRAPPER: &str = "ABI-5";

// --- the method strings. Every number in the output points at one of these -----------------------

const M_FLOOR: &str = "sigprobe run of the callee: the highest integer argument register seen in \
    use, plus one (see reproduce[])";
const M_WIDTH: &str =
    "sigprobe run of the callee: the width the use of the register showed (see reproduce[])";
const M_CLASS: &str =
    "sigprobe run of the callee: what a use showed the value being used as (see reproduce[])";
const M_ACCESS: &str =
    "sigprobe: one access through this pointer argument, aimed at a trapped region (reproduce)";
const M_EXTENT: &str = "write extent of the accesses above: the highest offset written plus the \
    width of that write. An extent, not a sizeof";

const A_FLOOR: &str = "the run followed one path through the function, so a register it never \
    reached is silence and not absence. Nothing about a kernel or a caller is assumed";
const A_FLOOR_KERNEL: &str = "the run followed one path through the function, so a register it \
    never reached is silence and not absence. ⚠ And an argument counted only because it reached a \
    syscall assumes the PS4 kernel reads as many arguments for that syscall number as FreeBSD's \
    sys/kern/syscalls.master says at the pinned commit (pins[], decision-4)";
const M_KERNEL_TABLE: &str = "the run's evidence per argument: own_floor is 1 + the highest \
    argument the function's own code was seen using (a dereference, a store, a return, a call \
    through it, a move before a call, a read as an operand, a store into memory passed on by \
    address), and each syscall is one whose row in FreeBSD's \
    sys/kern/syscalls.master at the pinned commit counted an argument at or above it (decision-4). \
    corroborated_by is an export of this image whose NID is the hash of the name that row gives the \
    number, bare or after _, __ or __sys_, and whose run and stub calls reach that number and no \
    other (decision-28)";
const A_KERNEL_TABLE: &str = "an argument counted only because it reached a syscall is read by \
    the PS4 kernel only if Sony kept FreeBSD's arity for that number, and Sony reused numbers for \
    calls of its own (ABI-7). An export named for FreeBSD's syscall that issues exactly that number \
    is Sony's own code calling the number by FreeBSD's name: evidence that the number is FreeBSD's \
    call, not that Sony kept its arguments";
const TASK_KERNEL_TABLE: &str = "ABI-89";

/// The part of a run's floor that FreeBSD's syscall table alone gave (ps4-abi ABI-89): the floor the
/// function's own uses give, and each syscall whose table row counted an argument at or above it.
/// None when the function's own uses give the whole floor. `freebsd_name` and `corroborated_by`
/// are filled once every export is measured ([`corroborate_kernel_floors`]).
fn kernel_table_fact(report: &Value) -> Option<Value> {
    if report["arity"]["kind"] != "at_least" {
        return None;
    }
    let value = report["arity"]["value"].as_u64()?;
    let ints = report["ints"].as_array()?;
    let own = ints
        .iter()
        .filter(|a| a["observed"] == true)
        .filter_map(|a| a["index"].as_u64())
        .max()
        .map(|i| i + 1);
    let from = own.unwrap_or(0);
    if value <= from {
        return None;
    }
    let mut by_nr: BTreeMap<u64, BTreeSet<u64>> = BTreeMap::new();
    for a in ints {
        let Some(i) = a["index"].as_u64().filter(|&i| i >= from) else {
            continue;
        };
        for e in a["evidence"].as_array().into_iter().flatten() {
            if let Some(nr) = e["nr"]
                .as_u64()
                .filter(|_| e["kind"] == "passed_to_syscall")
            {
                by_nr.entry(nr).or_default().insert(i);
            }
        }
    }
    if by_nr.is_empty() {
        return None;
    }
    let kernel_arity = |nr: u64| {
        report["syscalls"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|s| s["nr"].as_u64() == Some(nr))
            .map_or(Value::Null, |s| s["kernel_arity"].clone())
    };
    let syscalls: Vec<Value> = by_nr
        .into_iter()
        .map(|(nr, args)| {
            json!({"nr": nr, "kernel_arity": kernel_arity(nr), "arguments": args,
                   "freebsd_name": null, "corroborated_by": null})
        })
        .collect();
    Some(json!({
        "own_floor": own,
        "syscalls": syscalls,
        "method": M_KERNEL_TABLE,
        "assumes": A_KERNEL_TABLE,
        "task": TASK_KERNEL_TABLE,
    }))
}

const M_THROUGH_MEMORY: &str = "the run's evidence per argument: register_floor is 1 + the \
    highest argument the function's own code was seen using in a register or through a probe region \
    (a dereference, a store, a return, a call through it, a move before a call, a read as an \
    operand); each argument listed was seen only through memory: its planted value, or bits of it, written by the \
    function's own code at offset of the object whose address the receiving call (from the \
    function's own code) or syscall held in argument position, the object being the bytes the \
    function's own code wrote contiguously from that address, up to 512, when the receiver ran";
const A_THROUGH_MEMORY: &str = "that what receives the address reads the bytes the function \
    stored there; nothing ran past the call or the syscall to show it. A store of the value is a \
    read of the argument register by the function's own code either way. A pointer passed into \
    the middle of a larger object of the function's may be credited with a field of it";
const TASK_THROUGH_MEMORY: &str = "ABI-125";

/// 1 + the highest argument a use in a register or through a probe region showed: every observed
/// use but `stored_and_passed` (ps4-abi ABI-125).
fn register_floor(report: &Value) -> u64 {
    report["ints"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|a| {
            a["evidence"].as_array().into_iter().flatten().any(|e| {
                !matches!(
                    e["kind"].as_str(),
                    Some("stored_and_passed" | "passed_to_syscall" | "implied_by_position")
                )
            })
        })
        .filter_map(|a| a["index"].as_u64())
        .max()
        .map_or(0, |i| i + 1)
}

/// The arguments at or above `from` a use through memory showed (ps4-abi ABI-125), each with its uses as
/// the run recorded them.
fn through_memory_arguments(report: &Value, from: u64) -> Vec<Value> {
    report["ints"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            let index = a["index"].as_u64().filter(|&i| i >= from)?;
            let uses: Vec<Value> = a["evidence"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|e| e["kind"] == "stored_and_passed")
                .map(|e| {
                    json!({"offset": e["offset"], "position": e["position"], "bits": e["bits"],
                           "store_at": e["store_at"], "to": e["to"]})
                })
                .collect();
            (!uses.is_empty()).then(|| json!({"argument": index, "uses": uses}))
        })
        .collect()
}

/// The part of a run's floor that only uses through memory gave (ps4-abi ABI-125): the floor the uses in
/// registers give (or `at_least`, a floor another run of the function's own code gave), and each
/// argument at or above it that a store passed on by address showed. None when nothing through
/// memory reaches above it.
fn through_memory_fact(report: &Value, at_least: u64) -> Option<Value> {
    let from = register_floor(report).max(at_least);
    let arguments = through_memory_arguments(report, from);
    if arguments.is_empty() {
        return None;
    }
    Some(json!({
        "register_floor": from,
        "arguments": arguments,
        "method": M_THROUGH_MEMORY,
        "assumes": A_THROUGH_MEMORY,
        "task": TASK_THROUGH_MEMORY,
    }))
}

const M_THROUGH_OPERANDS: &str = "the run's evidence per argument: other_floor is 1 + the highest \
    argument the function's own code was seen using in any other way in a register or through a \
    probe region (a dereference, a store, a return, a call through it, a move before a call); each \
    argument listed was seen above it only as an operand: an instruction of the function's own code \
    that is not a move read the argument's value, in its own register or in a copy a move made, \
    before anything wrote the register it was read in. An operand of arithmetic or of a compare \
    counts, and so does the base or the index of an address. ⚠ A move is no read: mov, movzx, \
    movsx, movsxd, xchg, cmov, push and a move into a vector register copy a value without using \
    it, and the copy counts only once an instruction that is not a move reads it, which copied_at \
    names. A call or a syscall ends every copy held in a caller-saved register; a zeroing idiom (xor, \
    sub or sbb of a register with itself) reads nothing; an implicit operand (a rep count, a dividend) \
    is not counted";
const A_THROUGH_OPERANDS: &str = "that compiled code reads an argument register before writing it \
    only when the function takes that argument: a register the caller did not set holds nothing the \
    function could compute with. What breaks it is code that handles registers it was not passed, \
    and that code moves them — saves them to restore later, or passes them on — rather than \
    computing with them, which is why a move alone is not counted, a syscall wrapper's mov r10,rcx \
    among them. A function that computes with a register it was not passed would be counted all the \
    same, and nothing here tells it apart. The run followed one path, so a read it never reached is \
    silence and not absence";
const TASK_THROUGH_OPERANDS: &str = "ABI-130";

/// 1 + the highest argument a use in a register or through a probe region showed, other than a
/// read as an operand (ps4-abi ABI-130).
fn other_floor(report: &Value) -> u64 {
    report["ints"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|a| {
            a["evidence"].as_array().into_iter().flatten().any(|e| {
                !matches!(
                    e["kind"].as_str(),
                    Some(
                        "read_as_operand"
                            | "stored_and_passed"
                            | "passed_to_syscall"
                            | "implied_by_position"
                    )
                )
            })
        })
        .filter_map(|a| a["index"].as_u64())
        .max()
        .map_or(0, |i| i + 1)
}

/// The part of a run's floor that only reads as an operand gave (ps4-abi ABI-130): the floor every other
/// use in a register gives (or `at_least`, one another run gave), and each argument at or above it
/// that an operand read showed, with the first such read. None when no operand read reaches above.
fn through_operands_fact(report: &Value, at_least: u64) -> Option<Value> {
    let from = other_floor(report).max(at_least);
    let arguments: Vec<Value> = report["ints"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            let index = a["index"].as_u64().filter(|&i| i >= from)?;
            let read = a["evidence"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|e| e["kind"] == "read_as_operand")?;
            Some(
                json!({"argument": index, "at": read["at"], "bits": read["bits"],
                        "copied_at": read["copied_at"]}),
            )
        })
        .collect();
    if arguments.is_empty() {
        return None;
    }
    Some(json!({
        "other_floor": from,
        "arguments": arguments,
        "method": M_THROUGH_OPERANDS,
        "assumes": A_THROUGH_OPERANDS,
        "task": TASK_THROUGH_OPERANDS,
    }))
}

// The floor that rests on the function's own code: atlas-shared's (decision-3), which atlas-choices
// reads by.
pub use atlas_shared::measured::corroborated_floor;

/// The syscall numbers a function issues: what its run reached and what its stub calls read.
fn issued_numbers(record: &Value) -> BTreeSet<u64> {
    let run = record["syscalls"].as_array().into_iter().flatten();
    let read = record["stub_calls"]["calls"]
        .as_array()
        .into_iter()
        .flatten();
    run.chain(read).filter_map(|s| s["nr"].as_u64()).collect()
}

/// Names each syscall a floor's `kernel_table` holds by FreeBSD's row, and looks for the export that
/// corroborates it (ps4-abi decision-28): one whose NID hashes a form of that name and that issues that
/// number and no other.
fn corroborate_kernel_floors(functions: &mut Map<String, Value>, table: &KernelTable) {
    let issued: BTreeMap<String, BTreeSet<u64>> = functions
        .iter()
        .map(|(nid, r)| (nid.clone(), issued_numbers(r)))
        .collect();
    for record in functions.values_mut() {
        // pointer_mut, not IndexMut: indexing a missing key would insert it.
        let Some(syscalls) = record
            .pointer_mut("/arity/floor/kernel_table/syscalls")
            .and_then(Value::as_array_mut)
        else {
            continue;
        };
        for s in syscalls {
            let Some(nr) = s["nr"].as_u64() else {
                continue;
            };
            let row = table.rows.get(&nr);
            s["freebsd_name"] = row.and_then(|r| r.name()).map_or(Value::Null, |n| json!(n));
            let by = row
                .map(|r| r.export_names())
                .unwrap_or_default()
                .iter()
                .map(|n| atlas_image::sce::nid(n))
                .find(|nid| {
                    issued
                        .get(nid)
                        .is_some_and(|set| set.len() == 1 && set.contains(&nr))
                });
            s["corroborated_by"] = by.map_or(Value::Null, Value::String);
        }
    }
}

const A_EXTENT: &str = "the object begins at the pointer the function was given, and the call \
    wrote every field it had a value for. A field this call had no value for is not written and \
    does not extend the extent, so this bounds the structure from below";

const HOLE_NOTE: &str = "no access of any kind reached this range inside the written extent. It \
    may be padding, or a field this call had no value for, and nothing in this method can tell \
    those apart";

const NE_CEILING: &str = "no caller was examined: this file measures the callee side only, so \
    nothing in it bounds the arity from above. ABI-7 takes ceilings from callers";
const NE_VARIADIC: &str = "the prologue was not read for the eight-register discriminator, so \
    variadic or not is not established here. ABI-6";
const NE_ARITY: &str = "the run returned without a use of any integer argument register, so \
    nothing was established in either direction: arity unknown, which is a result, and not arity \
    zero";
const NE_FLOATS: &str = "no vector argument register was read before being written on the path \
    the run took. A path is not the function: a floor of nothing is no evidence that it takes no \
    float argument, which only a ceiling from its callers can give";
const NE_FLOATS_FORWARDED: &str = "these vector argument registers were still untouched when \
    control passed to something the probe does not run, an import or a tail call, which may read \
    them: silence about them, not absence";
const NE_FLOAT_CEILING: &str = "no caller was examined: nothing here bounds the float arguments \
    from above. ABI-38 takes float ceilings from callers";
const M_FLOAT_FLOOR: &str =
    "sigprobe run of the callee, xmm0-xmm7 planted: 1 + the highest vector \
    argument register an instruction read before anything wrote it, by the function or by a callee \
    it ran for real. A zeroing idiom and the upper bits a scalar operation keeps are no read";
const A_FLOAT_FLOOR: &str = "the run followed one path through the function, so a register it \
    never reached is silence and not absence. Nothing about a caller is assumed";
const M_FLOAT_CEILING: &str = "the caller run to each call site in both import-return modes, and \
    xmm0-xmm7 read at the call: 1 + the highest one not holding the clobber marker an earlier \
    emulated call left there (decision-7, applied to the vector registers). A later call counts \
    only when both modes reach it and agree; the ceiling is the lowest such site's";
const A_FLOAT_CEILING: &str = "each caller was compiled against Sony's prototype, so a vector \
    register it provably did not set since an earlier call is no argument. ⚠ An untouched register \
    proves only that the caller did not set it; that assumption is the whole of the ceiling. It \
    bounds the eight vector argument registers only: a ninth float argument would go on the stack";
const TASK_FLOATS: &str = "ABI-38";
const TASK_RETURN: &str = "ABI-18";
const M_RETURN: &str = "sigprobe run of the callee: at the ret that left the function, who last \
    wrote rax, eax, ax or al on the path the run took — an instruction of the function's own code \
    and the width of the register it wrote, or nothing since entry, or a call or syscall whose value \
    was passed through (see reproduce[])";
const A_RETURN: &str = "the run followed one path, and a return on another may write another \
    width. ⚠ A width of an instruction, not of the return type, in either direction: a 32-bit \
    write also returns a 64-bit value whose upper half is zero, and an int32_t may be returned by a \
    64-bit write whose upper half its caller ignores (a fixture compiled from tiny.c, ABI-18). Nothing here \
    tells a signed value from an unsigned one or a pointer from an integer. \
    Nor does it tell a return value from scratch: a void function that last used eax for something \
    else shows that width too. import_value says rax holds another module's value, as a \
    stack-protector check leaves it. The ret is the function's own only as far as the export's \
    st_size bounds it";
const NE_FIELDS: &str = "an offset absent from accesses was not accessed on the path this run \
    took; it may still exist";
const NE_READS: &str = "write_extent is how far the call wrote: a field the function only reads \
    does not extend it, and access_extent, which reads extend, is kept apart. A structure larger \
    than either is not excluded";
const NE_SIZE: &str = "no write through this argument was seen, so there is no write extent. \
    access_extent is a lower bound of the size and nothing here bounds it from above. A read \
    extent needs the page-boundary search (ABI-9)";
const M_ACCESS_EXTENT: &str = "access extent of the accesses above: the highest offset any access \
    reached, a read, a write or an execute, plus the width of that access. An extent, not a sizeof";
const A_ACCESS_EXTENT: &str = "the object begins at the pointer the function was given, and every \
    access the run made through it lies inside it, so this bounds the structure from below. ⚠ \
    Only from below: a read shows the object reaches that far, never where it ends, so this is \
    never asserted as a size";
const TASK_ACCESS_EXTENT: &str = "ABI-151";

/// Why an ingest stopped. Each is a refusal to write a file that would claim something false.
#[derive(Debug)]
pub struct IngestError(pub String);

impl fmt::Display for IngestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for IngestError {}

fn fail<T>(msg: impl Into<String>) -> Result<T, IngestError> {
    Err(IngestError(msg.into()))
}

/// What the caller tells the ingest. Everything the image cannot say about itself is here, and
/// the ingest refuses rather than invents what is missing.
#[derive(Debug, Clone, Default)]
pub struct Options {
    pub library: String,
    /// Defaults to the image's `DT_SCE_MODULE_INFO` name.
    pub module: Option<String>,
    /// The image's file name as recorded; defaults to the path's last component.
    pub image_name: Option<String>,
    pub firmware: Option<String>,
    pub source_path: Option<String>,
    pub import_return: ImportReturn,
    pub budget: Option<u64>,
    /// FreeBSD's syscall table, when a run should count an argument that only reaches a syscall
    /// (ps4-abi decision-4) and each function reaching one should get a thin-wrapper verdict (ps4-abi ABI-5).
    pub kernel_table: Option<KernelTable>,
    /// Caller images to take arity ceilings from (ps4-abi ABI-7, decision-7).
    pub callers: Option<crate::ceilings::Corpus>,
    /// Other images of the same library (ps4-abi ABI-149), each measured beside this one and compared with
    /// it, recorded under `other_images`; the file speaks for this image.
    pub other_images: Vec<PathBuf>,
    /// Other images of the same library loaded only by a system process (ps4-abi ABI-154), measured and
    /// compared as `other_images` are, recorded with the role `system`.
    pub system_images: Vec<PathBuf>,
}

impl Options {
    /// Every other image, with its role, in the order given: the variants, then the system images.
    fn others(&self) -> Vec<(&Path, crate::images::Role)> {
        use crate::images::Role;
        self.other_images
            .iter()
            .map(|p| (p.as_path(), Role::Variant))
            .chain(
                self.system_images
                    .iter()
                    .map(|p| (p.as_path(), Role::System)),
            )
            .collect()
    }
}

/// The flag that names an other image of `role` on the command line.
fn other_image_flag(role: crate::images::Role) -> &'static str {
    match role {
        crate::images::Role::Variant => "--other-image",
        crate::images::Role::System => "--system-image",
    }
}

/// `sys/kern/syscalls.master` at a pinned commit, as the ingest uses it. ⚠ Platform knowledge that
/// reaches `probe-core` only as `ProbeConfig::kernel_arity`.
#[derive(Debug, Clone, Default)]
pub struct KernelTable {
    pub arity: BTreeMap<u64, usize>,
    /// Each number's row, for the name FreeBSD gives it (ps4-abi ABI-89).
    pub rows: BTreeMap<u64, atlas_external::freebsd::Syscall>,
    /// The FreeBSD commit the file was read at.
    pub commit: String,
    /// The sha256 of the file itself.
    pub sha256: String,
}

impl KernelTable {
    pub fn read(path: &Path, commit: &str) -> Result<KernelTable, IngestError> {
        let text = std::fs::read_to_string(path)
            .or_else(|e| fail(format!("reading {}: {e}", path.display())))?;
        let table = atlas_external::freebsd::parse(&text);
        if table.is_empty() {
            return fail(format!("{}: no syscall with a prototype", path.display()));
        }
        Ok(KernelTable {
            arity: atlas_external::freebsd::kernel_arity(&table),
            rows: table.clone(),
            commit: commit.to_string(),
            sha256: sha256_hex(text.as_bytes()),
        })
    }
}

fn import_return_name(r: ImportReturn) -> &'static str {
    match r {
        ImportReturn::Placeholder => "placeholder",
        ImportReturn::Zero => "zero",
        ImportReturn::Negative => "negative",
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    atlas_shared::sha256(bytes)
}

/// Measure every function `options.library` exports from the image at `path`.
pub fn ingest(path: &Path, options: &Options) -> Result<Value, IngestError> {
    let bytes =
        std::fs::read(path).or_else(|e| fail(format!("reading {}: {e}", path.display())))?;
    let elf = atlas_image::sce::unwrap_self(bytes.clone())
        .or_else(|e| fail(format!("{}: {e}", path.display())))?;
    let image = SceImage::parse(&elf).or_else(|e| fail(format!("{}: {e}", path.display())))?;
    let module_name = match (&options.module, &image.module) {
        (Some(m), _) | (None, Some(m)) => m.clone(),
        (None, None) => return fail(format!("{}: no DT_SCE_MODULE_INFO", path.display())),
    };
    if !image.libraries.contains(&options.library) {
        if let Some(doc) = measured_elsewhere(path, &bytes, &module_name, options)? {
            return Ok(doc);
        }
        return fail(format!(
            "{} exports {:?}, not {:?}",
            path.display(),
            image.libraries,
            options.library
        ));
    }

    let mut pins = Vec::new();
    // The firmware and the console path are facts about the user's dump: passed, or read from where
    // the image lies in the store, <store>/<platform>/firmware/<firmware>/<console path>
    // (ps4-abi ABI-50, decision-32). No database is read for them (ps4-abi decision-16).
    let (placed_firmware, placed_path) = placement(path);
    let firmware = options.firmware.clone().or(placed_firmware);
    let source_path = options.source_path.clone().or(placed_path);
    if options.firmware.is_none() && firmware.is_some() {
        pins.push(json!({
            "name": "module cache",
            "revision": format!("{}{}", firmware.as_deref().unwrap_or(""), source_path.as_deref().unwrap_or("")),
            "note": "the firmware and the console path of the image, from where it lies in the \
                     store: <platform>/firmware/<firmware>/<console path>",
        }));
    }
    if let Some(table) = &options.kernel_table {
        pins.push(json!({
            "name": "freebsd/sys/kern/syscalls.master",
            "revision": table.commit,
            "note": format!(
                "sha256:{}. The number of arguments the kernel reads per syscall number, passed to \
                 the probe, and the arity each thin-wrapper verdict compares its floor with. ⚠ \
                 FreeBSD's at this commit: whether Sony kept a syscall's behaviour behind its \
                 number is not measured by anything here",
                table.sha256
            ),
        }));
    }
    let Some(firmware) = firmware.filter(|f| !f.is_empty()) else {
        return fail(
            "no firmware for this image: the NID database has none, so pass --firmware. For an \
             image that is not a console module, say what it is instead",
        );
    };
    let Some(source_path) = source_path.filter(|s| !s.is_empty()) else {
        return fail(
            "no source path for this image: pass --source-path, or use a NID database that names it",
        );
    };

    // Sorted by address, then NID: the order the probe runs in, and the order a reviewer reads in.
    let mut targets: Vec<&sce::Export> = image
        .exports
        .iter()
        .filter(|e| e.is_function && e.library == options.library)
        .collect();
    targets.sort_by(|a, b| (a.address, &a.nid).cmp(&(b.address, &b.nid)));
    if targets.is_empty() {
        return fail(format!(
            "{}: {} exports no function",
            path.display(),
            options.library
        ));
    }

    let module = Module::parse_with(&elf, &sce::load_spec())
        .or_else(|e| fail(format!("{}: {e}", path.display())))?;
    sce::check_relocations(&module).or_else(|e| fail(format!("{}: {e}", path.display())))?;
    let mut config = ProbeConfig {
        import_return: options.import_return,
        ..ProbeConfig::default()
    };
    if let Some(budget) = options.budget {
        config.budget = budget;
    }
    if let Some(table) = &options.kernel_table {
        config.kernel_arity = table.arity.clone();
    }
    let import_return = import_return_name(options.import_return);

    let callees = Callees::of(&elf, &image, &options.library);
    let image_name = options.image_name.clone().unwrap_or_else(|| {
        path.file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    });
    let image_sha = sha256_hex(&bytes);
    // ps4-abi ABI-160: the constants each export's own run passed to another export of this image.
    let mut constants: Vec<ConstantSite> = Vec::new();
    let reader = SdkReader::of(&elf, &image);
    let mut functions = Map::new();
    let mut structures = Map::new();
    // One sandbox for the whole module, reset between runs (ps4-abi ABI-21).
    let mut prober = Prober::new(&module);
    for export in targets {
        let first = prober
            .probe(export.address, &config)
            .or_else(|e| fail(format!("{} at {:#x}: {e}", export.nid, export.address)))?;
        // ps4-abi ABI-112: a function whose run reaches an SDK gate is measured on the newest arm, the one
        // the headers declare (ps4-abi decision-29 §3), and each arm is run apart.
        let found = reader.read(&module, export, &first);
        let gated_config;
        let (sig, base) = if found.is_empty() {
            (first, &config)
        } else {
            let newest = *crate::gates::arms(&thresholds(&found))
                .last()
                .unwrap_or(&(None, None));
            gated_config = reader.planting(&config, crate::gates::planted(newest));
            let sig = prober
                .probe(export.address, &gated_config)
                .or_else(|e| fail(format!("{} at {:#x}: {e}", export.nid, export.address)))?;
            (sig, &gated_config)
        };
        let report = to_json(&sig, &Inputs::default());
        // ⚠ Variadic or not is read from the prologue, not from the run: it is the one signature
        // fact here that is neither a floor nor a ceiling (ps4-abi ABI-6). Code the disassembler cannot
        // list to an end gets no verdict, and not_established says the prologue was not read.
        let verdict = disassemble(&module, export.address, 10_000)
            .ok()
            .filter(|listing| !listing.is_empty())
            .map(|listing| {
                variadic::scan(
                    listing.iter().map(|i| (i.address, i.text.as_str())),
                    export.address,
                    Some(export.size),
                    variadic::INSTRUCTIONS,
                )
            });
        let mut record = function_record(
            &export.nid,
            &options.library,
            export.address,
            &report,
            import_return,
            verdict.as_ref(),
        );
        syscall_facts(&mut record, &report, options.kernel_table.is_some());
        flow_facts(&mut record, &report, &callees);
        constants.extend(internal_constants(
            &report,
            &callees,
            &image_name,
            &image_sha,
            export.address,
        ));
        derived_facts(&mut record, &report, &callees);
        ioctl_facts(&mut record, &report, &callees, None);
        use_facts(&mut record, &report);
        return_facts(&mut record, &report, export.address, export.size);
        floor_over_paths(&mut record, &mut prober, export.address, base, &callees)
            .or_else(|e| fail(format!("{} at {:#x}: {e}", export.nid, export.address)))?;
        // ps4-abi ABI-92: the failure path's function must be __error, by the NID one of its exports
        // carries, or `0x80020000 | errno` is not what the template returns.
        let errno_wrapper = crate::wrappers::recognise(&module, export.address).and_then(|w| {
            let at: Vec<&str> = image
                .exports
                .iter()
                .filter(|e| e.is_function && e.address == w.errno_function)
                .map(|e| e.nid.as_str())
                .collect();
            crate::wrappers::errno_function_nid(&at).map(|nid| (w, nid))
        });
        if let Some((w, errno_nid)) = errno_wrapper {
            // Every export at the callee's address, whatever library: an alias is the same code.
            let callee: Vec<&sce::Export> = image
                .exports
                .iter()
                .filter(|e| e.is_function && e.address == w.callee)
                .collect();
            record["errno_wrapper"] = json!({
                "callee": format!("{:#x}", w.callee),
                "callee_nid": callee.iter().find(|e| e.library == options.library).or(callee.first()).map(|e| e.nid.clone()),
                "errno_function": format!("{:#x}", w.errno_function),
                "errno_function_nid": errno_nid,
                "error": "0x80020000 | errno",
                "success": match w.success {
                    crate::wrappers::Success::CalleeResult => "the callee's result",
                    crate::wrappers::Success::Zero => "0",
                },
                "method": M_WRAPPER_TEMPLATE,
                "assumes": A_WRAPPER_TEMPLATE,
                "task": TASK_WRAPPER_TEMPLATE,
            });
            // The wrapper writes nothing above rsp before its call, so it passes its callee no
            // stack argument, and has none of its own to pass on.
            record["stack_arity"]["ceiling"] = json!({
                "value": 0, "callers": [],
                "source": format!("the errno-wrapper template at {:#x}", export.address),
                "assumes": A_WRAPPER_STACK, "method": M_WRAPPER_TEMPLATE,
                "task": TASK_WRAPPER_TEMPLATE, "via": "errno_wrapper",
            });
            if let Some(ne) = record["not_established"].as_object_mut() {
                ne.remove("stack_ceiling");
            }
        } else if let Some(f) = crate::wrappers::forwarder(&module, export.address) {
            let callee: Vec<&sce::Export> = image
                .exports
                .iter()
                .filter(|e| e.is_function && e.address == f.callee)
                .collect();
            record["forwarder"] = json!({
                "callee": format!("{:#x}", f.callee),
                "callee_nid": callee.iter().find(|e| e.library == options.library).or(callee.first()).map(|e| e.nid.clone()),
                "shape": f.shape.as_str(),
                "returns": match f.shape {
                    crate::wrappers::Shape::CallUd2 => "nothing: ud2 follows the call",
                    crate::wrappers::Shape::CallReturn => "the callee's result, rax unchanged",
                    crate::wrappers::Shape::TailJmp => "what the callee returns: it returns to the caller",
                    crate::wrappers::Shape::ErrnoReturn => "0 where the callee returned 0, else 0x80020000 | the errno the callee returned",
                },
                "method": M_FORWARDER,
                "assumes": A_FORWARDER,
                "task": TASK_FORWARDER,
            });
        }
        // ps4-abi ABI-130: SCE's conversion of errno wherever it is, outside the two shapes that already
        // say so; the errno function is __error by its NID, as in ps4-abi ABI-92.
        if record["errno_wrapper"].is_null() && record["forwarder"]["shape"] != "errno-return" {
            let error_nid = |address: u64| {
                let at: Vec<&str> = image
                    .exports
                    .iter()
                    .filter(|e| e.is_function && e.address == address)
                    .map(|e| e.nid.as_str())
                    .collect();
                crate::wrappers::errno_function_nid(&at)
            };
            let conversion =
                crate::wrappers::errno_conversion(&module, export.address, export.size, |target| {
                    error_nid(target).is_some()
                });
            if let Some(c) = conversion {
                record["errno_conversion"] = json!({
                    "errno_function": format!("{:#x}", c.errno_function),
                    "errno_function_nid": error_nid(c.errno_function),
                    "call": format!("{:#x}", c.call_at),
                    "read": format!("{:#x}", c.read_at),
                    "convert": format!("{:#x}", c.convert_at),
                    "ret": format!("{:#x}", c.ret_at),
                    "error": "0x80020000 | errno",
                    "method": M_ERRNO_CONVERSION,
                    "assumes": A_ERRNO_CONVERSION,
                    "task": TASK_ERRNO_CONVERSION,
                });
            }
        }
        // ps4-abi ABI-85: the direct calls to a syscall stub, read from the instruction stream. Beside the
        // run's `syscalls`, never merged with them: one was run, the other read (ps4-abi decision-27).
        if let Some(calls) = crate::wrappers::stub_calls(&module, export.address, export.size)
            .filter(|calls| !calls.is_empty())
        {
            let calls: Vec<Value> = calls
                .iter()
                .map(|c| {
                    let stub: Vec<&sce::Export> = image
                        .exports
                        .iter()
                        .filter(|e| e.is_function && e.address == c.stub)
                        .collect();
                    json!({
                        "at": format!("{:#x}", c.at),
                        "stub": format!("{:#x}", c.stub),
                        "stub_nid": stub.iter().find(|e| e.library == options.library).or(stub.first()).map(|e| e.nid.clone()),
                        "nr": c.nr,
                        "unchanged": c.unchanged.iter().map(|r| format!("{r:?}").to_lowercase()).collect::<Vec<_>>(),
                    })
                })
                .collect();
            record["stub_calls"] = json!({
                "calls": calls,
                "method": M_STUB_CALLS,
                "assumes": A_STUB_CALLS,
                "task": TASK_STUB_CALLS,
            });
        }
        if !found.is_empty() {
            let facts = sdk_gate_facts(&module, export, &found, &reader, &mut prober, &config)
                .or_else(|e| fail(format!("{} at {:#x}: {e}", export.nid, export.address)))?;
            record["assumptions"]["compiled_sdk_version"] = facts.1;
            record["sdk_gates"] = facts.0;
        }
        for (key, mut layout) in structure_records(&export.nid, &options.library, &report) {
            field_facts(&mut layout, &report, &callees);
            structures.insert(key, layout);
        }
        functions.insert(export.nid.clone(), record);
    }
    // ps4-abi ABI-89: before a wrapper takes its callee's floor, so the floor it takes is already named.
    if let Some(table) = &options.kernel_table {
        corroborate_kernel_floors(&mut functions, table);
    }

    let mut caller_relocations = None;
    let mut swept = None;
    if let Some(corpus) = &options.callers {
        let targets = functions.keys().cloned().collect();
        let s = crate::ceilings::sweep(&options.library, &targets, corpus, &config);
        let problems = &s.problems;
        caller_relocations = Some(crate::ceilings::incomplete_record(&s.incomplete));
        // ps4-abi ABI-121: at a gated function only the sites whose image's SDK selects the declared arm
        // count here; a system module has no process param, so its sites count toward no arm.
        let gated = gated_arms(&functions);
        let sdks = image_sdks(corpus, &gated_images(&s.sites, &gated));
        let split = split_by_arm(&s.sites, &gated, &sdks);
        let sites = &split.declared;
        apply_ceilings(&mut functions, sites, corpus);
        constants.extend(swept_constants(sites));
        apply_other_arms(&mut functions, &split, corpus);
        apply_caller_writes(&mut structures, sites, &options.library, corpus);
        pins.push(json!({
            "name": "caller corpus",
            "revision": format!("{} image(s)", corpus.images.len()),
            "note": format!(
                "{}. Every caller image is named with its own sha256 in the callers[] of each \
                 function it calls, and call sites are found by abi-core/src/callsites.rs. \
                 Image(s) that could not be read: {}",
                corpus.name,
                if problems.is_empty() { "none".to_string() } else { problems.join("; ") }
            ),
        }));
        swept = Some((split.declared, corpus));
    }
    apply_call_constants(&mut functions, constants);
    apply_wrappers(&mut functions);
    // ps4-abi ABI-100: what reads the floor runs once it is final, after the wrappers raised it.
    if let Some((sites, corpus)) = &swept {
        apply_all_caller_classes(&mut functions, sites, corpus);
        apply_shared_objects(&mut structures, &functions, sites, &options.library, corpus);
    }
    for record in functions.values_mut() {
        wrapper_verdict(record);
    }
    let budget = options
        .budget
        .map_or_else(String::new, |b| format!(" --budget {b}"));
    let kernel = options.kernel_table.as_ref().map_or_else(String::new, |t| {
        format!(
            " --kernel-arity-from <freebsd@{}>/sys/kern/syscalls.master --kernel-arity-commit {}",
            t.commit, t.commit
        )
    });
    let probe_kernel = if options.kernel_table.is_some() {
        " --kernel-arity <NR=N from syscalls.master>"
    } else {
        ""
    };
    let mut doc = json!({
        "schema": SCHEMA,
        "library": options.library,
        "module": module_name,
        "image": {
            "name": image_name,
            "source_path": source_path,
            "sha256": sha256_hex(&bytes),
            "firmware": firmware,
        },
        "tools": [
            {
                "name": "ps4-abi",
                "revision": format!("sha256:{MEASURING_DIGEST}"),
                "report_schema": atlas_probe::report::SCHEMA,
                "note": "every number in this file: probe-core runs each function, abi-core reads \
                         the SCE tables for the exports and their addresses, loops, aggregates and \
                         writes. The revision is the digest of those sources (abi-core/build.rs), \
                         not of a git tree",
            },
            {
                "name": "x86jit",
                "revision": atlas_probe::report::X86JIT_REVISION,
                "note": "the executor probe-core runs every function in",
            },
        ],
        "pins": pins,
        "reproduce": [
            {
                "name": "every arity, width, class, access and return below",
                "command": format!(
                    "ps4-abi probe <image> <name>=<address> --sce --json --import-return \
                     {import_return}{budget}{probe_kernel}"
                ),
            },
            {
                "name": "every variadic verdict below",
                "command": "ps4-abi disasm <image> <address>, scanned by abi-core/src/variadic.rs \
                            and bounded by the export's st_size",
            },
            {
                "name": "the whole file",
                "command": format!(
                    "ps4-abi ingest --image <image> --library {} --import-return \
                     {import_return}{budget}{kernel}",
                    options.library
                ),
            },
        ],
        "functions": functions,
        "structures": structures,
    });
    if let Some(record) = caller_relocations {
        doc["caller_relocations"] = record;
    }
    // ps4-abi ABI-152: the image's global state, read out of its instruction stream.
    if let Some(record) = crate::globals::record(&elf, &module, &image) {
        doc["globals"] = record;
    }
    // ps4-abi ABI-149: each other image of the library, and this one, from the callee alone, compared.
    let others = options.others();
    if !others.is_empty() {
        let callee_only = |image: &Path, source_path: Option<String>| {
            ingest(
                image,
                &Options {
                    library: options.library.clone(),
                    firmware: options.firmware.clone(),
                    source_path,
                    import_return: options.import_return,
                    budget: options.budget,
                    kernel_table: options.kernel_table.clone(),
                    ..Options::default()
                },
            )
        };
        let here = callee_only(path, options.source_path.clone())?;
        for (other, role) in &others {
            let there = callee_only(other, None)?;
            crate::images::record(&mut doc, &here, &there, *role);
        }
        name_others(&mut doc, &others);
    }
    Ok(doc)
}

/// Each other image on the command line that reproduces the whole file, by the flag of its role.
fn name_others(doc: &mut Value, others: &[(&Path, crate::images::Role)]) {
    if let Some(whole) = doc["reproduce"].as_array_mut().and_then(|r| r.last_mut()) {
        let mut command = whole["command"].as_str().unwrap_or("").to_string();
        for (p, role) in others {
            let name = p
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            command.push_str(&format!(" {} <{name}>", other_image_flag(*role)));
        }
        whole["command"] = json!(command);
    }
}

/// ps4-abi ABI-154: a library the base image at `path` does not export, and an other image does — the
/// system-only libkernel_devtoollog, which libkernel_sys.sprx ships and libkernel.sprx does not.
/// The first other image that exports it is ingested in full, with every option given, and the
/// file speaks for the base image with every record only in that image. `None` where no other
/// image exports it.
fn measured_elsewhere(
    path: &Path,
    bytes: &[u8],
    module: &str,
    options: &Options,
) -> Result<Option<Value>, IngestError> {
    let others = options.others();
    for (other, role) in &others {
        let raw =
            std::fs::read(other).or_else(|e| fail(format!("reading {}: {e}", other.display())))?;
        let elf = atlas_image::sce::unwrap_self(raw)
            .or_else(|e| fail(format!("{}: {e}", other.display())))?;
        let image = SceImage::parse(&elf).or_else(|e| fail(format!("{}: {e}", other.display())))?;
        if !image.libraries.contains(&options.library) {
            continue;
        }
        if others.len() > 1 {
            return fail(format!(
                "{} exports no {:?}: it is measured from the one other image that does, and \
                 comparing that image with a third is not supported",
                path.display(),
                options.library
            ));
        }
        let mut doc = ingest(
            other,
            &Options {
                other_images: Vec::new(),
                system_images: Vec::new(),
                firmware: None,
                source_path: None,
                image_name: None,
                module: None,
                ..options.clone()
            },
        )?;
        let (placed_firmware, placed_path) = placement(path);
        let (Some(firmware), Some(source_path)) = (
            options.firmware.clone().or(placed_firmware),
            options.source_path.clone().or(placed_path),
        ) else {
            return fail(format!(
                "{}: no firmware or source path for the base image: pass --firmware and \
                 --source-path, or read it from the store",
                path.display()
            ));
        };
        let base = json!({
            "name": options.image_name.clone().unwrap_or_else(|| path
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned())),
            "source_path": source_path,
            "sha256": sha256_hex(bytes),
            "firmware": firmware,
        });
        crate::images::elsewhere(&mut doc, base, module, *role);
        name_others(&mut doc, &[(other, *role)]);
        return Ok(Some(doc));
    }
    Ok(None)
}

// --- SDK gates (ps4-abi ABI-112, decision-29 §5) ---------------------------------------------------------

const TASK_GATES: &str = "ABI-112";
const M_GATES: &str = "read from the instruction stream over the function's extent (its st_size, or \
    for a function its run called, the .eh_frame entry starting there): lea rdi of a slot ([rbp+d], \
    [rsp+d] or a rip-relative word); a direct call to sceKernelGetCompiledSdkVersion (its export or \
    its PLT entry, by NID); cmp dword [slot],imm, or mov r32,[slot] and cmp r32,imm; then jb, jae, \
    ja or jbe. The compare is reached only through the call, and on every path from the call to it \
    nothing writes the slot but a store of an immediate (kept in substituted), takes its address \
    again, or moves the frame register (for a rip-relative slot: calls nothing). No indirect jump in \
    the function. A setcc or cmovcc on the same compare is not a gate here. This exact set and no \
    looser one";
const A_GATES: &str = "that the code is the function's and is entered at its address, and that no \
    callee writes the slot through an address the SDK function kept. The arms are the half-open \
    intervals of the raw 32-bit value the thresholds cut (decision-29 §5); no rule from a value to \
    an SDK's version string is claimed. Each arm is the function run with \
    sceKernelGetCompiledSdkVersion answered instead of run: planted stored through its first \
    argument, 0 returned. The record's own facts are the declared arm's, the newest (decision-29 \
    §3). A gate in a function the run called counts; one deeper does not, and one the run did not \
    reach is not read";
const M_ARMS: &str = "per arm, the run with that arm's value planted: its floor (over that run \
    and the paths of ABI-30 taken with the same value planted), the syscalls it reached and how it \
    ended; and the stub_calls of the function's own code (decision-27) that a path through that arm's side of each of its own gates reaches. differs names every one of these \
    that is not the same on every arm";

/// Where a call to the SDK function goes in this image, and the extents of its functions.
struct SdkReader {
    entries: BTreeSet<u64>,
    /// `[start, end)` of every function `.eh_frame` lists.
    functions: BTreeMap<u64, u64>,
    /// `st_size` of every export with one, by address.
    sizes: BTreeMap<u64, u64>,
}

impl SdkReader {
    fn of(elf: &[u8], image: &SceImage) -> SdkReader {
        let parsed = atlas_image::callsites::Image::parse(elf).ok();
        let entries = parsed
            .as_ref()
            .map(|p| crate::gates::sdk_entries(image, p))
            .unwrap_or_default();
        let functions = parsed
            .as_ref()
            .map(|p| p.functions().into_iter().collect())
            .unwrap_or_default();
        let sizes = image
            .exports
            .iter()
            .filter(|e| e.is_function && e.size > 0)
            .map(|e| (e.address, e.size))
            .collect();
        SdkReader {
            entries,
            functions,
            sizes,
        }
    }

    /// The gates in the function's own code and in every function of this image its run called
    /// directly, sorted.
    fn read(
        &self,
        module: &Module,
        export: &sce::Export,
        run: &atlas_probe::Signature,
    ) -> Vec<crate::gates::Gate> {
        if self.entries.is_empty() {
            return Vec::new();
        }
        let mut extents = BTreeMap::from([(export.address, export.size)]);
        for target in run.calls.iter().filter_map(|c| c.target) {
            if self.entries.contains(&target) {
                continue;
            }
            let size = self.sizes.get(&target).copied().or_else(|| {
                self.functions
                    .get(&target)
                    .map(|end| end.saturating_sub(target))
            });
            if let Some(size) = size {
                extents.entry(target).or_insert(size);
            }
        }
        let mut out: Vec<crate::gates::Gate> = extents
            .iter()
            .filter_map(|(&at, &size)| crate::gates::gates(module, at, size, &self.entries))
            .flatten()
            .collect();
        out.sort_by_key(|g| (g.function, g.compare, g.call));
        out
    }

    /// `base` with every call to the SDK function answered: `value` stored through its pointer, 0
    /// returned.
    fn planting(&self, base: &ProbeConfig, value: u32) -> ProbeConfig {
        let answer = atlas_probe::Answer {
            store: Some((4, u64::from(value))),
            rax: 0,
        };
        ProbeConfig {
            answers: self.entries.iter().map(|&a| (a, answer)).collect(),
            ..base.clone()
        }
    }
}

fn thresholds(gates: &[crate::gates::Gate]) -> BTreeSet<u32> {
    gates.iter().map(|g| g.threshold).collect()
}

fn arm_key(arm: (Option<u32>, Option<u32>)) -> Value {
    json!({
        "from": arm.0.map(atlas_shared::measured::hex32),
        "below": arm.1.map(atlas_shared::measured::hex32),
    })
}

/// The `sdk_gates` fact, and the value the record's own run planted (the newest arm's).
fn sdk_gate_facts(
    module: &Module,
    export: &sce::Export,
    found: &[crate::gates::Gate],
    reader: &SdkReader,
    prober: &mut Prober,
    config: &ProbeConfig,
) -> Result<(Value, Value), String> {
    // Every address a gate's call goes to is the SDK function's export or its import's PLT entry.
    let sdk_nid = sce::nid(crate::gates::SDK_FUNCTION);
    let gates: Vec<Value> = found
        .iter()
        .map(|g| {
            json!({
                "in": format!("{:#x}", g.function),
                "call": format!("{:#x}", g.call),
                "callee": format!("{:#x}", g.callee),
                "callee_nid": sdk_nid,
                "at": format!("{:#x}", g.compare),
                "branch": format!("{:#x}", g.branch),
                "condition": g.condition,
                "constant": atlas_shared::measured::hex32(g.constant),
                "threshold": atlas_shared::measured::hex32(g.threshold),
                "substituted": g.substituted.iter().map(|(at, v)| json!({
                    "at": format!("{at:#x}"), "value": atlas_shared::measured::hex32(*v),
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    let own: Vec<&crate::gates::Gate> = found
        .iter()
        .filter(|g| g.function == export.address)
        .collect();
    let stubs =
        crate::wrappers::stub_calls(module, export.address, export.size).unwrap_or_default();
    let arms = crate::gates::arms(&thresholds(found));
    let mut out = Vec::new();
    for arm in &arms {
        let value = crate::gates::planted(*arm);
        let planting = reader.planting(config, value);
        let sig = prober
            .probe(export.address, &planting)
            .map_err(|e| e.to_string())?;
        // The floor over the arm's run and the paths of ps4-abi ABI-30 taken on it.
        let mut floor = match sig.arity {
            atlas_probe::Arity::AtLeast(n) => Some(n),
            _ => None,
        };
        // The run that gave the floor, for the part of it only a use through memory gave (ps4-abi ABI-125).
        let mut floor_report = to_json(&sig, &Inputs::default());
        for (_, path) in paths(&planting) {
            let path_sig = prober
                .probe(export.address, &path)
                .map_err(|e| e.to_string())?;
            if let atlas_probe::Arity::AtLeast(n) = path_sig.arity {
                if Some(n) > floor {
                    floor = Some(n);
                    floor_report = to_json(&path_sig, &Inputs::default());
                }
            }
        }
        let through_memory: Vec<Value> = through_memory_fact(&floor_report, 0)
            .map(|t| t["arguments"].as_array().cloned().unwrap_or_default())
            .unwrap_or_default()
            .iter()
            .map(|a| a["argument"].clone())
            .collect();
        let syscalls: BTreeSet<u64> = sig.syscalls.iter().map(|s| s.nr).collect();
        let report = to_json(&sig, &Inputs::default());
        let end = match report["end"]["kind"].as_str() {
            Some("returned") => "returned".to_string(),
            kind => format!(
                "{} at {}",
                kind.unwrap_or("somewhere"),
                [&report["end"]["at"], &report["end"]["addr"]]
                    .into_iter()
                    .find_map(|v| v.as_str())
                    .unwrap_or("an address the report names")
            ),
        };
        // Which side of each of the function's own gates this arm takes.
        let upper: Vec<bool> = own.iter().map(|g| value >= g.threshold).collect();
        let sites: Vec<u64> = stubs.iter().map(|c| c.at).collect();
        let reached =
            crate::gates::on_arm(module, export.address, export.size, &own, &upper, &sites)
                .unwrap_or(sites);
        let stub_nrs: BTreeSet<u64> = stubs
            .iter()
            .filter(|c| reached.contains(&c.at))
            .map(|c| c.nr)
            .collect();
        let mut entry = json!({
            "sdk": arm_key(*arm),
            "planted": atlas_shared::measured::hex32(value),
            "floor": floor,
            "syscalls": syscalls,
            "stub_calls": stub_nrs,
            "end": end,
        });
        if !through_memory.is_empty() {
            entry["floor_through_memory"] = json!(through_memory);
        }
        out.push(entry);
    }
    // A fact differs only where two arms both measured it (atlas_shared::measured::measured_differ).
    let differs = crate::gates::arms_differ(&out, &["floor", "syscalls", "stub_calls", "end"]);
    let newest = arms.last().copied().unwrap_or((None, None));
    Ok((
        json!({
            "gates": gates,
            "arms": out,
            "differs": differs,
            "declared": arm_key(newest),
            "method": M_GATES,
            "arms_method": M_ARMS,
            "assumes": A_GATES,
            "task": TASK_GATES,
        }),
        json!(atlas_shared::measured::hex32(crate::gates::planted(newest))),
    ))
}

// --- callers by SDK arm (ps4-abi ABI-121, decision-29 §5) --------------------------------------------------

const TASK_CALLER_SDK: &str = "ABI-121";
const M_ARM_CALLERS: &str = "each caller image's SDK read from its process param as libkernel's \
    sceKernelGetCompiledSdkVersion reads it (the block PT_SCE_PROCPARAM maps: a size of at least \
    0x14, ORBI at +8, a word other than 0 at +0xc, the SDK at +0x10); a site counts toward the arm \
    whose interval holds its image's SDK, and each arm's ceiling is decision-7's over its own sites \
    alone. The record's own callers and ceilings are the declared arm's";
const A_ARM_CALLERS: &str =
    "that a process runs the arm its own image's SDK selects. A module has \
    no process param: it runs in whichever process loaded it, so its sites count toward no arm";

/// A half-open interval of the raw SDK value, `None` for an open end (ps4-abi decision-29 §5).
pub(crate) type Arm = (Option<u32>, Option<u32>);

fn sdk_bound(v: &Value) -> Option<u32> {
    v.as_str()?
        .strip_prefix("0x")
        .and_then(|h| u32::from_str_radix(h, 16).ok())
}

/// The arms of every gated function, lowest first, from its `sdk_gates` (ps4-abi ABI-112).
pub(crate) fn gated_arms(functions: &Map<String, Value>) -> BTreeMap<String, Vec<Arm>> {
    functions
        .iter()
        .filter_map(|(nid, r)| {
            let arms: Vec<Arm> = r["sdk_gates"]["arms"]
                .as_array()?
                .iter()
                .map(|a| (sdk_bound(&a["sdk"]["from"]), sdk_bound(&a["sdk"]["below"])))
                .collect();
            (!arms.is_empty()).then(|| (nid.clone(), arms))
        })
        .collect()
}

/// The SDK of each caller image `labels` names, by its label: read from its process param
/// ([`crate::gates::process_param_sdk`]), `None` where it has none or cannot be read.
pub(crate) fn image_sdks(
    corpus: &crate::ceilings::Corpus,
    labels: &BTreeSet<&str>,
) -> BTreeMap<String, Option<u32>> {
    corpus
        .images
        .iter()
        .filter_map(|path| {
            let label = corpus.label(path);
            labels.contains(label.as_str()).then(|| {
                let sdk = std::fs::read(path)
                    .ok()
                    .and_then(|raw| atlas_image::sce::unwrap_self(raw).ok())
                    .and_then(|elf| crate::gates::process_param_sdk(&elf));
                (label, sdk)
            })
        })
        .collect()
}

/// The sites of a sweep, those at a gated function divided by the arm their image's SDK selects.
pub(crate) struct Split {
    /// Every site of an ungated function, and at a gated one those of its declared (newest) arm.
    pub declared: Vec<crate::ceilings::Site>,
    /// Per gated function, each arm below the declared one with its sites, lowest first.
    pub arms: BTreeMap<String, Vec<(Arm, Vec<crate::ceilings::Site>)>>,
    /// Per gated function, the sites whose image has no process param.
    pub none: BTreeMap<String, Vec<crate::ceilings::Site>>,
}

/// The labels of the images holding a site of a gated function: those whose SDK a split reads.
pub(crate) fn gated_images<'s>(
    sites: &'s [crate::ceilings::Site],
    gated: &BTreeMap<String, Vec<Arm>>,
) -> BTreeSet<&'s str> {
    sites
        .iter()
        .filter(|s| gated.contains_key(&s.nid))
        .map(|s| s.image.as_str())
        .collect()
}

/// `sites` divided by arm; `sdks` holds the SDK of every image [`gated_images`] names.
pub(crate) fn split_by_arm(
    sites: &[crate::ceilings::Site],
    gated: &BTreeMap<String, Vec<Arm>>,
    sdks: &BTreeMap<String, Option<u32>>,
) -> Split {
    let mut split = Split {
        declared: Vec::new(),
        arms: gated
            .iter()
            .map(|(nid, arms)| {
                let below = arms[..arms.len().saturating_sub(1)]
                    .iter()
                    .map(|a| (*a, Vec::new()))
                    .collect();
                (nid.clone(), below)
            })
            .collect(),
        none: BTreeMap::new(),
    };
    for site in sites {
        let Some(arms) = gated.get(&site.nid) else {
            split.declared.push(site.clone());
            continue;
        };
        let Some(v) = sdks.get(&site.image).copied().flatten() else {
            split
                .none
                .entry(site.nid.clone())
                .or_default()
                .push(site.clone());
            continue;
        };
        let i = arms
            .iter()
            .position(|a| a.0.is_none_or(|f| v >= f) && a.1.is_none_or(|b| v < b));
        match i {
            Some(i) if i + 1 < arms.len() => {
                if let Some(arm) = split.arms.get_mut(&site.nid).and_then(|a| a.get_mut(i)) {
                    arm.1.push(site.clone());
                }
            }
            _ => split.declared.push(site.clone()),
        }
    }
    split
}

/// Each gated function's arms below the declared one, with their own callers and ceiling, and the
/// sites that count toward no arm (ps4-abi ABI-121).
pub(crate) fn apply_other_arms(
    functions: &mut Map<String, Value>,
    split: &Split,
    corpus: &crate::ceilings::Corpus,
) {
    for (nid, arms) in &split.arms {
        let declared = split.declared.iter().any(|s| &s.nid == nid);
        let any = declared
            || split.none.contains_key(nid)
            || arms.iter().any(|(_, sites)| !sites.is_empty());
        let Some(record) = functions.get_mut(nid).filter(|_| any) else {
            continue;
        };
        if !declared {
            record["not_established"]["ceiling"] = json!(format!(
                "SDK-gated (sdk_gates): no call site of {} is in an image whose SDK selects the \
                 declared arm, so nothing bounds the declared arm's arity from above; the other \
                 sites are under sdk_arms",
                corpus.name
            ));
        }
        let mut out = Vec::new();
        for (arm, sites) in arms {
            let mut stub = json!({"not_established": {}, "assumptions": {}});
            if record["arity"]["floor"].is_object() {
                stub["arity"] = json!({"floor": record["arity"]["floor"]});
            }
            let mut temp = Map::from_iter([(nid.clone(), stub)]);
            apply_ceilings(&mut temp, sites, corpus);
            let t = &temp[nid.as_str()];
            out.push(json!({
                "sdk": arm_key(*arm),
                "callers": sites.iter().map(|s| s.id()).collect::<Vec<_>>(),
                "ceiling": t["arity"]["ceiling"],
                "not_established": t["not_established"]["ceiling"],
            }));
        }
        let none: Vec<String> = split
            .none
            .get(nid)
            .into_iter()
            .flatten()
            .map(|s| s.id())
            .collect();
        record["sdk_arms"] = json!({
            "arms": out,
            "no_arm": none,
            "method": M_ARM_CALLERS,
            "assumes": A_ARM_CALLERS,
            "task": TASK_CALLER_SDK,
        });
        if !none.is_empty() {
            record["not_established"]["sdk_arm"] = json!(format!(
                "{} call site(s) of {} are in images with no process param (a module has none), so \
                 they count toward no SDK arm of this gated function and bound nothing here \
                 (decision-29 §5): sdk_arms.no_arm",
                none.len(),
                corpus.name
            ));
        }
    }
}

// --- argument flow (ps4-abi ABI-53) -----------------------------------------------------------------------

const TASK_FLOW: &str = "ABI-53";
const M_FLOW: &str = "sigprobe run of the callee: at each call and syscall the run reached, which \
planted argument arrived in which of the callee's argument registers, and at what width; a call's \
target read from the instruction, and named by the PLT entry it is (an import) or the export at that \
address (an internal call)";
const A_FLOW: &str = "the run followed one path, and another may pass an argument elsewhere. A value \
arriving whole is the caller's argument unchanged; what the callee does with it, and whether the role \
is the same at both ends, is not measured. ⚠ moved: false is a value still in its own register, which \
this function may never have touched: it shows the callee could read it, not that it was passed";

/// What a call's target is: an import by its PLT entry, or an export of this image by its address.
struct Callees {
    plt: BTreeMap<u64, (String, Option<String>)>,
    exports: BTreeMap<u64, Vec<String>>,
}

impl Callees {
    /// Name what a call edge reaches at `target`: an import by its PLT entry, else the exports of
    /// this image there.
    fn name(&self, edge: &mut Value, target: u64) {
        if let Some((nid, library)) = self.plt.get(&target) {
            edge["to"] = json!("import");
            edge["nid"] = json!(nid);
            edge["library"] = json!(library);
        } else {
            edge["to"] = json!("internal");
            edge["nids"] = json!(self.exports.get(&target).cloned().unwrap_or_default());
        }
    }

    fn of(elf: &[u8], image: &SceImage, library: &str) -> Callees {
        let mut plt = BTreeMap::new();
        if let Ok(parsed) = atlas_image::callsites::Image::parse(elf) {
            let entries = parsed.plt_entries();
            for import in &parsed.imports {
                for slot in &import.slots {
                    for entry in entries.get(slot).into_iter().flatten() {
                        plt.insert(*entry, (import.nid.clone(), import.library.clone()));
                    }
                }
            }
        }
        let mut exports: BTreeMap<u64, Vec<String>> = BTreeMap::new();
        for e in image
            .exports
            .iter()
            .filter(|e| e.is_function && e.library == library)
        {
            exports.entry(e.address).or_default().push(e.nid.clone());
        }
        for nids in exports.values_mut() {
            nids.sort();
            nids.dedup();
        }
        Callees { plt, exports }
    }
}

/// Where each argument went on the run, whole or narrowed: to a syscall's argument, an import's or
/// another function's of this image (ps4-abi ABI-53). The facts a name proposal follows; never a name.
fn flow_facts(record: &mut Value, report: &Value, callees: &Callees) {
    let mut edges: Vec<Value> = Vec::new();
    for s in report["syscalls"].as_array().into_iter().flatten() {
        for (p, c) in s["carried"].as_array().into_iter().flatten().enumerate() {
            let Some(arg) = c["arg"].as_u64() else {
                continue;
            };
            edges.push(json!({"position": arg, "to": "syscall", "nr": s["nr"],
                              "callee_position": p, "at": s["at"],
                              "moved": arg != p as u64}));
        }
    }
    for c in report["calls"].as_array().into_iter().flatten() {
        let Some(target) = c["target"]
            .as_str()
            .and_then(|t| u64::from_str_radix(t.trim_start_matches("0x"), 16).ok())
        else {
            continue;
        };
        for (p, pos) in c["positions"].as_array().into_iter().flatten().enumerate() {
            let Some(arg) = pos["arg"].as_u64() else {
                continue;
            };
            // ⚠ Unmoved, a value in its own register may never have been touched: it shows the
            // callee could read it, not that this function passed it.
            let moved = arg != p as u64 || pos["bits"].as_u64().is_some_and(|b| b < 64);
            let mut edge = json!({"position": arg, "callee_position": p, "bits": pos["bits"],
                                  "at": c["at"], "target": c["target"], "moved": moved});
            callees.name(&mut edge, target);
            edges.push(edge);
        }
    }
    if edges.is_empty() {
        return;
    }
    let key = |e: &Value| {
        (
            e["position"].as_u64(),
            e["at"].as_str().map(str::to_string),
            e["callee_position"].as_u64(),
        )
    };
    edges.sort_by_key(key);
    edges.dedup();
    record["flows"] =
        json!({"edges": edges, "method": M_FLOW, "assumes": A_FLOW, "task": TASK_FLOW});
}

// --- the constants callers pass (ps4-abi ABI-160) ------------------------------------------------------------

const TASK_CONSTANTS: &str = "ABI-160";
const M_CONSTANTS: &str = "the caller run to each call site, as for callers[] and flows: at the \
call, an integer argument register the caller's own code loaded with a constant (a mov of an \
immediate, or a zeroing xor or sub of the register with itself, at 32 or 64 bits, or a mov from a \
register holding one) and nothing wrote since. The value is the register's at the call; bits is the \
width the load wrote, and a 32-bit load zero-extends";
const A_CONSTANTS: &str = "the run followed one path, so a constant another path passes is not \
seen. A value computed, read from memory, passed on or narrower than 32 bits is no constant here \
and is not recorded: an argument with no value listed is silence, not a claim that it varies. What \
the value means is not measured";

/// One constant one call site passed at one position of one function (ps4-abi ABI-160).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ConstantSite {
    pub nid: String,
    pub position: u8,
    pub value: u64,
    /// The site's id, `<image>:fn_<function>:<address>`, as callers[] names it.
    pub id: String,
    pub image_sha256: String,
    /// The call is this image's own, to another of its exports, found by the caller's own run; not
    /// one of callers[].
    pub internal: bool,
    pub bits: u8,
    pub load: u64,
}

fn hex_field(v: &Value) -> Option<u64> {
    u64::from_str_radix(v.as_str()?.strip_prefix("0x")?, 16).ok()
}

/// The constants `report`'s run passed to another export of this image (ps4-abi ABI-160): every call whose
/// target is an export, each NID at that address, each position holding a constant.
fn internal_constants(
    report: &Value,
    callees: &Callees,
    image: &str,
    image_sha256: &str,
    function: u64,
) -> Vec<ConstantSite> {
    let mut out = Vec::new();
    for c in report["calls"].as_array().into_iter().flatten() {
        let (Some(target), Some(at)) = (hex_field(&c["target"]), hex_field(&c["at"])) else {
            continue;
        };
        let Some(nids) = callees.exports.get(&target) else {
            continue;
        };
        for (p, pos) in c["positions"].as_array().into_iter().flatten().enumerate() {
            let k = &pos["constant"];
            let (Some(value), Some(bits), Some(load)) = (
                hex_field(&k["value"]),
                k["bits"].as_u64(),
                hex_field(&k["at"]),
            ) else {
                continue;
            };
            for nid in nids {
                out.push(ConstantSite {
                    nid: nid.clone(),
                    position: p as u8,
                    value,
                    id: format!("{image}:fn_{function:x}:{at:#x}"),
                    image_sha256: image_sha256.to_string(),
                    internal: true,
                    bits: bits as u8,
                    load,
                });
            }
        }
    }
    out
}

/// The constants the caller corpus's reached sites passed (ps4-abi ABI-160).
pub(crate) fn swept_constants(sites: &[crate::ceilings::Site]) -> Vec<ConstantSite> {
    sites
        .iter()
        .filter(|s| s.reached())
        .flat_map(|s| {
            s.constants.iter().map(|c| ConstantSite {
                nid: s.nid.clone(),
                position: c.position,
                value: c.value,
                id: s.id(),
                image_sha256: s.image_sha256.clone(),
                internal: false,
                bits: c.bits,
                load: c.load,
            })
        })
        .collect()
}

/// Per function and argument, the distinct constants passed, each with the sites that passed it
/// (ps4-abi ABI-160). A function no site passed a constant gets no record.
pub(crate) fn apply_call_constants(
    functions: &mut Map<String, Value>,
    mut sites: Vec<ConstantSite>,
) {
    sites.sort();
    sites.dedup();
    type ByValue<'s> = BTreeMap<u64, Vec<&'s ConstantSite>>;
    let mut by: BTreeMap<&str, BTreeMap<u8, ByValue>> = BTreeMap::new();
    for s in &sites {
        by.entry(s.nid.as_str())
            .or_default()
            .entry(s.position)
            .or_default()
            .entry(s.value)
            .or_default()
            .push(s);
    }
    for (nid, positions) in by {
        let Some(record) = functions.get_mut(nid) else {
            continue;
        };
        let arguments: Vec<Value> = positions
            .iter()
            .map(|(position, values)| {
                json!({
                    "position": position,
                    "values": values.iter().map(|(value, at)| json!({
                        "value": format!("{value:#x}"),
                        "sites": at.iter().map(|s| json!({
                            "id": s.id, "image_sha256": s.image_sha256, "internal": s.internal,
                            "bits": s.bits, "load": format!("{:#x}", s.load),
                        })).collect::<Vec<_>>(),
                    })).collect::<Vec<_>>(),
                })
            })
            .collect();
        record["call_constants"] = json!({
            "arguments": arguments,
            "method": M_CONSTANTS,
            "assumes": A_CONSTANTS,
            "task": TASK_CONSTANTS,
        });
    }
}

// --- an argument reaching a call after arithmetic (ps4-abi ABI-144) ---------------------------------------

const TASK_DERIVED: &str = "ABI-144";
const M_DERIVED: &str = "sigprobe run of the callee: data-flow taint from each integer argument \
register, propagated through every instruction the run executed by the general registers and the \
memory bytes it read and wrote; at each call and syscall the run reached, each argument register \
whose value an instruction other than a move computed from one or more arguments (args), with the \
first instructions that transformed it (via, at most 4; more says there were others); the call's \
target named as for flows (ABI-53)";
const A_DERIVED: &str = "data flow only, on the one path the run took: a value a branch on an \
argument chose carries nothing, and the flags carry nothing (a compare passes no taint). An address \
a load is computed from does not taint what the load reads; a lea computes a value from it and does. \
Implicit register operands (a mul's accumulator, a div's dividend) count like explicit ones; a write \
narrower than 32 bits keeps what the register held. The string instructions and the vector registers \
carry nothing, and a call the probe answered (an import) or a syscall returns a value that carries \
nothing. A derived value is computed from the argument: what it is to the callee (an address, a size, \
a descriptor) is the callee's, and never a name for the argument. ⚠ Weaker than an unmoved flow";

/// Where each argument reached a call or a syscall after arithmetic (ps4-abi ABI-144): one edge per argument
/// a derived value came from. Facts that give an argument class context; never a name.
fn derived_facts(record: &mut Value, report: &Value, callees: &Callees) {
    let mut edges: Vec<Value> = Vec::new();
    let mut add = |taint: &Value, base: Value| {
        if taint["derived"] != true {
            return;
        }
        for arg in taint["args"].as_array().into_iter().flatten() {
            let mut edge = base.clone();
            edge["position"] = arg.clone();
            edge["args"] = taint["args"].clone();
            edge["via"] = taint["via"].clone();
            edge["more"] = taint["more"].clone();
            edges.push(edge);
        }
    };
    for s in report["syscalls"].as_array().into_iter().flatten() {
        for (p, c) in s["carried"].as_array().into_iter().flatten().enumerate() {
            add(
                &c["taint"],
                json!({"to": "syscall", "nr": s["nr"], "callee_position": p, "at": s["at"]}),
            );
        }
    }
    for c in report["calls"].as_array().into_iter().flatten() {
        let Some(target) = c["target"]
            .as_str()
            .and_then(|t| u64::from_str_radix(t.trim_start_matches("0x"), 16).ok())
        else {
            continue;
        };
        for (p, pos) in c["positions"].as_array().into_iter().flatten().enumerate() {
            let mut base = json!({"callee_position": p, "at": c["at"], "target": c["target"]});
            callees.name(&mut base, target);
            add(&pos["taint"], base);
        }
    }
    if edges.is_empty() {
        return;
    }
    let key = |e: &Value| {
        (
            e["position"].as_u64(),
            e["at"].as_str().map(str::to_string),
            e["callee_position"].as_u64(),
        )
    };
    edges.sort_by_key(key);
    edges.dedup();
    record["derived_flows"] =
        json!({"edges": edges, "method": M_DERIVED, "assumes": A_DERIVED, "task": TASK_DERIVED});
}

// --- an argument stored into what an ioctl reads (ps4-abi ABI-144) ---------------------------------------

const M_IOCTL: &str = "sigprobe run of the callee: a planted argument the function's own code \
stored, unchanged, into memory whose address a call it made then held in its third argument \
register (stored_and_passed, ABI-125), where that call is ioctl — its callee is an import or an \
export whose NID is ioctl's, or it reached FreeBSD's ioctl syscall (54) with the same address — and \
its second argument register held a constant the function's own code loaded (ABI-160): the command, \
decoded by sys/sys/ioccom.h (ABI-165). Each field is the argument's offset and width in the \
structure of the command's length, and the command's direction";
const A_IOCTL: &str = "that the bytes the function stored at that address are the structure the \
command describes, as ioccom.h's length says, and nothing ran past the call to show the kernel read \
them. The run followed one path; a command computed, read from memory or passed on is not decoded \
and the store is not recorded here. ⚠ A flow through memory, apart from flows: it proposes a field \
of the structure, not a name for the argument";
const TASK_IOCTL: &str = "ABI-144";
/// FreeBSD's `SYS_ioctl` in sys/kern/syscalls.master.
const SYS_IOCTL: u64 = 54;

/// Where each argument was stored into the structure an ioctl call passed (ps4-abi ABI-144), from `report`,
/// the run named by `run` (`None` for the ordinary one). Nothing when no such store was seen.
fn ioctl_facts(record: &mut Value, report: &Value, callees: &Callees, run: Option<&str>) {
    let ioctl = sce::nid("ioctl");
    let mut fields: Vec<Value> = Vec::new();
    for a in report["ints"].as_array().into_iter().flatten() {
        let Some(index) = a["index"].as_u64() else {
            continue;
        };
        let stores: Vec<&Value> = a["evidence"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|e| e["kind"] == "stored_and_passed" && e["position"] == 2)
            .collect();
        for e in &stores {
            let Some(call) = e["to"]["call"].as_str() else {
                continue;
            };
            let target = e["to"]["target"]
                .as_str()
                .and_then(|t| u64::from_str_radix(t.trim_start_matches("0x"), 16).ok());
            let mut callee = json!({});
            if let Some(t) = target {
                callees.name(&mut callee, t);
            }
            let named = callee["nid"] == ioctl.as_str()
                || callee["nids"]
                    .as_array()
                    .is_some_and(|n| n.iter().any(|n| n == ioctl.as_str()));
            let reached = stores.iter().any(|s| {
                s["to"]["syscall"].as_u64() == Some(SYS_IOCTL)
                    && s["store_at"] == e["store_at"]
                    && s["offset"] == e["offset"]
            });
            if !named && !reached {
                continue;
            }
            let Some(command) = report["calls"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|c| c["at"].as_str() == Some(call))
                .and_then(|c| c["positions"][1]["constant"]["value"].as_str())
                .and_then(|v| u64::from_str_radix(v.trim_start_matches("0x"), 16).ok())
            else {
                continue;
            };
            let Some(decoded) = atlas_shared::ioccom::decode(command) else {
                continue;
            };
            let (offset, bits) = (e["offset"].as_u64().unwrap_or(0), e["bits"].as_u64());
            let inside = bits.is_some_and(|b| offset + b / 8 <= u64::from(decoded.length));
            if decoded.direction == atlas_shared::ioccom::Direction::Void || !inside {
                continue;
            }
            let mut field = json!({
                "position": index,
                "offset": offset,
                "bits": bits,
                "store_at": e["store_at"],
                "call": call,
                "target": e["to"]["target"],
                "command": format!("{command:#x}"),
                "decoded": decoded.text(),
                "size": decoded.length,
                "direction": direction_name(decoded.direction),
            });
            for key in ["to", "nid", "nids", "library"] {
                if let Some(v) = callee.get(key) {
                    field[key] = v.clone();
                }
            }
            if !fields.contains(&field) {
                fields.push(field);
            }
        }
    }
    if fields.is_empty() {
        return;
    }
    fields.sort_by_key(|f| (f["position"].as_u64(), f["offset"].as_u64()));
    record["ioctl_fields"] = json!({
        "fields": fields,
        "run": run,
        "method": M_IOCTL,
        "assumes": A_IOCTL,
        "task": TASK_IOCTL,
    });
}

// --- where a field's contents go (ps4-abi ABI-77) ------------------------------------------------------------

const TASK_FIELD_FLOW: &str = "ABI-77";
const M_FIELD_FLOW: &str = "sigprobe run of the callee: at each call and syscall the run reached, \
which argument register held what a load through this pointer argument read, carried there by moves \
alone, and at what width; the call's target named as for flows (ABI-53)";
const A_FIELD_FLOW: &str = "the run followed one path, and read every field as 0, so a path taken \
only for another value is not seen. A value that went through the stack, or through arithmetic, is \
not followed: an absent edge is silence. What the callee does with the value is its own measurement, \
not this one";
const M_FIELD_LOG: &str =
    "sigprobe run of the callee: a call passing a printf-style format string \
from the module, and in the argument a conversion of it consumes, a field's contents as for \
field_flows; the word written before that conversion";
const A_FIELD_LOG: &str = "as field_flows. The word is text in the string beside the conversion \
that prints the field, not a name anything checked: that a log names what it prints is how \
people write logs, not a measurement";

/// Where each field of the layout went on the run (ps4-abi ABI-77): to a syscall's, an import's or another
/// function's parameter, and under which word a log printed it. Facts a name proposal follows.
fn field_facts(layout: &mut Value, report: &Value, callees: &Callees) {
    let Some(arg) = layout["from"]["arg"].as_u64() else {
        return;
    };
    if layout["kind"] == "below_pointer" {
        return;
    }
    let ours = |f: &Value| f["arg"].as_u64() == Some(arg) && f["offset"].as_i64() >= Some(0);
    let head = |f: &Value, at: &Value| {
        json!({"offset": f["offset"], "width": f["width"], "bits": f["bits"],
               "read_at": f["read_at"], "at": at})
    };
    let mut edges: Vec<Value> = Vec::new();
    let mut logs: Vec<Value> = Vec::new();
    for s in report["syscalls"].as_array().into_iter().flatten() {
        for (p, c) in s["carried"].as_array().into_iter().flatten().enumerate() {
            let f = &c["field"];
            if !ours(f) {
                continue;
            }
            let mut e = head(f, &s["at"]);
            e["to"] = json!("syscall");
            e["nr"] = s["nr"].clone();
            e["callee_position"] = json!(p);
            edges.push(e);
        }
    }
    for c in report["calls"].as_array().into_iter().flatten() {
        let positions: Vec<&Value> = c["positions"].as_array().into_iter().flatten().collect();
        let target = c["target"]
            .as_str()
            .and_then(|t| u64::from_str_radix(t.trim_start_matches("0x"), 16).ok());
        for (p, pos) in positions.iter().enumerate() {
            let f = &pos["field"];
            if !ours(f) {
                continue;
            }
            let Some(target) = target else { continue };
            let mut e = head(f, &c["at"]);
            e["callee_position"] = json!(p);
            e["target"] = c["target"].clone();
            if let Some((nid, library)) = callees.plt.get(&target) {
                e["to"] = json!("import");
                e["nid"] = json!(nid);
                e["library"] = json!(library);
            } else {
                e["to"] = json!("internal");
                e["nids"] = json!(callees.exports.get(&target).cloned().unwrap_or_default());
            }
            edges.push(e);
        }
        for (fmt_pos, pos) in positions.iter().enumerate() {
            let Some(format) = pos["string"].as_str() else {
                continue;
            };
            for (k, word) in crate::hints::conversions(format).into_iter().enumerate() {
                let Some(value) = positions.get(fmt_pos + 1 + k) else {
                    break;
                };
                let f = &value["field"];
                if !ours(f) {
                    continue;
                }
                let mut l = head(f, &c["at"]);
                l["string"] = json!(format);
                l["string_position"] = json!(fmt_pos);
                l["value_position"] = json!(fmt_pos + 1 + k);
                l["word"] = json!(word);
                logs.push(l);
            }
        }
    }
    let key = |e: &Value| {
        (
            e["offset"].as_u64(),
            e["at"].as_str().map(str::to_string),
            e["callee_position"].as_u64(),
            e["value_position"].as_u64(),
        )
    };
    for (name, list, method, assumes, items) in [
        (
            "field_flows",
            &mut edges,
            M_FIELD_FLOW,
            A_FIELD_FLOW,
            "edges",
        ),
        ("field_logs", &mut logs, M_FIELD_LOG, A_FIELD_LOG, "logs"),
    ] {
        if list.is_empty() {
            continue;
        }
        list.sort_by_key(key);
        list.dedup();
        let mut record = Map::new();
        record.insert(items.into(), Value::Array(std::mem::take(list)));
        record.insert("method".into(), json!(method));
        record.insert("assumes".into(), json!(assumes));
        record.insert("task".into(), json!(TASK_FIELD_FLOW));
        layout[name] = Value::Object(record);
    }
}

// --- where each argument was used (ps4-abi ABI-46) ---------------------------------------------------------

const TASK_USES: &str = "ABI-46";
const M_USES: &str = "sigprobe run of the callee: every instruction the run tied to an argument \
register's planted value. A read or a write through it as a pointer (the field's instruction), a \
move of it into another argument register before a call (the call), its arrival at a syscall (the \
syscall), the first instruction other than a move that read its value, in its own register or a copy \
a move made (ABI-130), and for a vector register the instruction that read it before anything wrote \
it";
const A_USES: &str = "the run followed one path, so an instruction it never reached is silence, not \
absence. ⚠ The probe's report keeps no order between these, so which of them came first is not \
recorded here: the sites are sorted by address, which is not the order they ran in. A value arriving \
at a syscall unmoved is counted only where FreeBSD's table says the syscall reads that position, \
and even then the function itself may never have touched it";

/// The instructions where the run saw each argument used (ps4-abi ABI-46): the addresses the probe's
/// evidence already carries, gathered per register so a listing can mark them. Never a name.
fn use_facts(record: &mut Value, report: &Value) {
    const INT: [&str; 6] = ["rdi", "rsi", "rdx", "rcx", "r8", "r9"];
    let int_reg = |i: u64| INT.get(i as usize).copied();
    // (file order, position, at, how): file order puts the integer registers before the vectors.
    let mut sites: BTreeSet<(u64, u64, u64, String, &'static str)> = BTreeSet::new();
    let parse = |v: &Value| {
        v.as_str()
            .and_then(|s| s.strip_prefix("0x"))
            .and_then(|h| u64::from_str_radix(h, 16).ok())
    };
    for f in report["fields"].as_array().into_iter().flatten() {
        let (Some(arg), Some(at)) = (f["arg"].as_u64(), parse(&f["at"])) else {
            continue;
        };
        let how = if f["access"] == "write" {
            "written through"
        } else {
            "read through"
        };
        if let Some(reg) = int_reg(arg) {
            sites.insert((0, arg, at, reg.to_string(), how));
        }
    }
    for a in report["ints"].as_array().into_iter().flatten() {
        let Some(arg) = a["index"].as_u64() else {
            continue;
        };
        for e in a["evidence"].as_array().into_iter().flatten() {
            let how = match e["kind"].as_str() {
                Some("moved_before_call") => "moved to a call",
                Some("read_as_operand") => "read as an operand",
                _ => continue,
            };
            if let (Some(at), Some(reg)) = (parse(&e["at"]), int_reg(arg)) {
                sites.insert((0, arg, at, reg.to_string(), how));
            }
        }
    }
    for s in report["syscalls"].as_array().into_iter().flatten() {
        let Some(at) = parse(&s["at"]) else { continue };
        let read = s["kernel_arity"].as_u64().unwrap_or(0);
        for (p, c) in s["carried"].as_array().into_iter().flatten().enumerate() {
            // A value still in its own register counts only where the kernel's table says the
            // syscall reads that position, as the probe's own evidence does (ps4-abi decision-4).
            if c["moved"] != true && p as u64 >= read {
                continue;
            }
            if let Some(reg) = c["arg"].as_u64().and_then(|arg| Some((arg, int_reg(arg)?))) {
                sites.insert((0, reg.0, at, reg.1.to_string(), "reached a syscall"));
            }
        }
    }
    for a in report["floats"].as_array().into_iter().flatten() {
        let Some(index) = a["index"].as_u64() else {
            continue;
        };
        for e in a["evidence"].as_array().into_iter().flatten() {
            if e["kind"] != "read_before_write" || e["in_callee"] == true {
                continue;
            }
            if let Some(at) = parse(&e["at"]) {
                sites.insert((1, index, at, format!("xmm{index}"), "read before written"));
            }
        }
    }
    if sites.is_empty() {
        return;
    }
    let sites: Vec<Value> = sites
        .into_iter()
        .map(|(_, position, at, register, how)| {
            json!({"register": register, "position": position, "at": format!("{at:#x}"), "how": how})
        })
        .collect();
    record["uses"] =
        json!({"sites": sites, "method": M_USES, "assumes": A_USES, "task": TASK_USES});
}

/// The report's `returns` as records (ps4-abi ABI-18): only a `ret` inside the export's own extent is the
/// function's, since a jump into another function that then returns is a tail call. What was left
/// out, and why, is said in `not_established`.
fn return_facts(record: &mut Value, report: &Value, address: u64, size: u64) {
    let parse = |v: &Value| {
        v.as_str()
            .and_then(|s| s.strip_prefix("0x"))
            .and_then(|h| u64::from_str_radix(h, 16).ok())
    };
    let seen = report["returns"].as_array().cloned().unwrap_or_default();
    let mut kept = Vec::new();
    let mut outside = Vec::new();
    for r in &seen {
        let ret_at = &r["at"];
        let inside = parse(ret_at).is_some_and(|a| a >= address && a - address < size);
        if !inside {
            outside.push(ret_at.as_str().unwrap_or("?").to_string());
            continue;
        }
        let w = &r["writer"];
        let mut fact = match w["by"].as_str() {
            None => json!({"by": "none"}),
            Some("instruction") => json!({
                "by": "instruction", "at": w["at"], "bits": w["bits"], "source_bits": w["source_bits"],
            }),
            Some(by @ ("callee" | "emulated_call")) => json!({"by": by, "call_at": w["call_at"]}),
            Some(by) => json!({"by": by, "at": w["at"]}),
        };
        fact["ret_at"] = ret_at.clone();
        fact["import_value"] = json!(r["import"] == true);
        fact["thread_value"] = json!(r["thread"] == true);
        fact["method"] = json!(M_RETURN);
        fact["assumes"] = json!(A_RETURN);
        fact["task"] = json!(TASK_RETURN);
        kept.push(fact);
    }
    let returned = report["end"]["kind"] == "returned";
    let why = if !kept.is_empty() {
        None
    } else if !outside.is_empty() && size == 0 {
        Some(format!(
            "the run returned by the ret at {}, and the export's st_size is 0, so nothing bounds the \
             function to say whether that ret is its own or a tail callee's: no return is recorded",
            outside.join(", ")
        ))
    } else if !outside.is_empty() {
        Some(format!(
            "the run returned by the ret at {}, outside the export's st_size of {size:#x} bytes: the \
             function reached it by a tail call, and the value is the tail callee's",
            outside.join(", ")
        ))
    } else if returned {
        Some(
            "the run left the function by a jump to something the probe does not run, which it \
             answered as a call: a tail call, whose value is the tail callee's"
                .to_string(),
        )
    } else {
        Some(
            "the run did not return (see end), so no ret was reached and nothing was seen of what \
             the function returns"
                .to_string(),
        )
    };
    let width = kept.iter().any(|f| f["by"] == "instruction");
    if !kept.is_empty() {
        record["returns"] = Value::Array(kept);
    }
    match why {
        Some(why) => record["not_established"]["returns"] = json!(why),
        None if !width => {
            record["not_established"]["return_width"] = json!(
                "on the path the run took, the function's own code did not write rax after the \
                 last call, syscall or entry: what it returns is passed through or nothing, and \
                 its width is not measured"
            )
        }
        None => {}
    }
}

/// The firmware and the console path of an image in the store, from its place (ps4-abi decision-32):
/// `.../ps4/firmware/11.00/system/common/lib/libkernel.sprx` is firmware `11.00` and
/// `/system/common/lib/libkernel.sprx`. Anywhere else, neither. Only what lies below the platform
/// is read, so where the store is never reaches a measurement.
pub fn placement(path: &Path) -> (Option<String>, Option<String>) {
    let parts: Vec<String> = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    let Some(at) = parts
        .windows(2)
        .rposition(|w| (w[0] == "ps4" || w[0] == "ps5") && w[1] == "firmware")
        .map(|at| at + 1)
    else {
        return (None, None);
    };
    let Some(firmware) = parts.get(at + 1).filter(|f| {
        f.split('.').count() == 2
            && f.split('.')
                .all(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
    }) else {
        return (None, None);
    };
    let rest = &parts[at + 2..];
    if rest.is_empty() {
        return (None, None);
    }
    (Some(firmware.clone()), Some(format!("/{}", rest.join("/"))))
}

fn function_record(
    nid: &str,
    library: &str,
    address: u64,
    report: &Value,
    import_return: &str,
    verdict: Option<&variadic::Scan>,
) -> Value {
    let mut ne = Map::new();
    ne.insert("ceiling".into(), json!(NE_CEILING));
    ne.insert("fields".into(), json!(NE_FIELDS));
    ne.insert(
        "import_return_modes".into(),
        json!(format!(
            "only import_call_returns={import_return} was run, so nothing here has been diffed \
             across the other mode. A value that depends on which arm a call through an import \
             returned is not distinguished from one that does not"
        )),
    );
    let unseen = &report["not_established"]["int_registers_unseen"];
    if unseen.as_array().is_some_and(|u| !u.is_empty()) {
        ne.insert("int_registers_unseen".into(), unseen.clone());
        ne.insert(
            "note_registers".into(),
            report["not_established"]["note_registers"].clone(),
        );
    }
    let float_highest = report["floats"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a["index"].as_u64())
        .max();
    let float_arity = float_highest.map(|h| {
        json!({"floor": {
            "value": h + 1,
            "source": format!("the callee itself at {address:#x}"),
            "assumes": A_FLOAT_FLOOR,
            "method": M_FLOAT_FLOOR,
            "task": TASK_FLOATS,
        }})
    });
    if float_highest.is_none() {
        ne.insert("float_arguments".into(), json!(NE_FLOATS));
    }
    let forwarded = &report["floats_forwarded"];
    if forwarded.as_array().is_some_and(|f| !f.is_empty()) {
        ne.insert("float_registers_forwarded".into(), forwarded.clone());
        ne.insert("note_float_forwarded".into(), json!(NE_FLOATS_FORWARDED));
    }
    ne.insert("float_ceiling".into(), json!(NE_FLOAT_CEILING));
    let end = &report["end"];
    if end["kind"] != "returned" {
        let at = [&end["at"], &end["addr"]]
            .into_iter()
            .find_map(|v| v.as_str())
            .unwrap_or("an address the report names");
        ne.insert(
            "end".into(),
            json!(format!(
                "the run did not return: it ended {} at {at}. Nothing past that point was \
                 reached, so every absence below is also bounded by where the run stopped",
                end["kind"].as_str().unwrap_or("somewhere")
            )),
        );
    }
    let sizes = report["static_sizes"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if !sizes.is_empty() {
        let listed: Vec<String> = sizes
            .iter()
            .map(|s| {
                format!(
                    "arg{} size {} width {} at {}",
                    s["arg"],
                    s["size"],
                    s["width"],
                    s["at"].as_str().unwrap_or("?")
                )
            })
            .collect();
        ne.insert(
            "static_size_pattern".into(),
            json!(format!(
                "sigprobe reported a size read out of the instruction stream rather than watched \
                 happening ({}). This schema carries observed extents only, and plan.md records \
                 that a callee validating a size field is not how this API is built: 0 of 56 in \
                 libSceIme",
                listed.join("; ")
            )),
        );
    }

    let mut record = Map::new();
    if let Some(f) = float_arity {
        record.insert("float_arity".into(), f);
    }
    record.insert("nid".into(), json!(nid));
    record.insert("library".into(), json!(library));
    record.insert("address".into(), json!(format!("{address:#x}")));
    // No ceiling is taken here at all, so the question of a first call does not arise.
    record.insert(
        "assumptions".into(),
        json!({"import_call_returns": import_return, "ceiling_from_first_call": null}),
    );
    match verdict {
        None => {
            ne.insert("variadic".into(), json!(NE_VARIADIC));
        }
        Some(scan) => {
            let (mut v, limits) = variadic::measured_record(scan);
            v.insert("task".into(), json!(TASK_VARIADIC));
            record.insert("variadic".into(), Value::Object(v));
            for (key, text) in limits {
                ne.insert(key.into(), json!(text));
            }
        }
    }
    let via_syscall = report["ints"].as_array().into_iter().flatten().any(|a| {
        a["evidence"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|e| e["kind"] == "passed_to_syscall")
    });
    if report["arity"]["kind"] == "at_least" {
        let mut floor = json!({
            "value": report["arity"]["value"],
            "source": format!("the callee itself at {address:#x}"),
            "assumes": if via_syscall { A_FLOOR_KERNEL } else { A_FLOOR },
            "method": M_FLOOR,
            "task": TASK,
        });
        if let Some(table) = kernel_table_fact(report) {
            floor["kernel_table"] = table;
        }
        if let Some(memory) = through_memory_fact(report, 0) {
            floor["through_memory"] = memory;
        }
        if let Some(operands) = through_operands_fact(report, 0) {
            floor["through_operands"] = operands;
        }
        record.insert("arity".into(), json!({ "floor": floor }));
    } else {
        ne.insert("arity".into(), json!(NE_ARITY));
    }

    let ints = report["ints"].as_array().cloned().unwrap_or_default();
    let observed = || ints.iter().filter(|a| a["observed"] == true);
    let mut widths: Vec<&Value> = observed().filter(|a| !a["bits"].is_null()).collect();
    widths.sort_by_key(|a| a["index"].as_u64());
    let widths: Vec<Value> = widths
        .into_iter()
        .map(
            |a| json!({"position": a["index"], "bits": a["bits"], "method": M_WIDTH, "task": TASK}),
        )
        .collect();
    if !widths.is_empty() {
        record.insert("widths".into(), Value::Array(widths));
    }
    let mut classes: Vec<&Value> = observed().filter(|a| a["class"] != "unknown").collect();
    classes.sort_by_key(|a| a["index"].as_u64());
    let classes: Vec<Value> = classes
        .into_iter()
        .map(|a| {
            json!({"position": a["index"], "class": a["class"], "method": M_CLASS, "task": TASK})
        })
        .collect();
    if !classes.is_empty() {
        record.insert("classes".into(), Value::Array(classes));
    }
    stack_floor(&mut record, &mut ne, report, address);
    record.insert("not_established".into(), Value::Object(ne));
    Value::Object(record)
}

const M_STACK_FLOOR: &str = "sigprobe run of the callee, the sixteen eightbytes above the return \
    address planted: 1 + the highest one the function's own code read before writing it";
const A_STACK_FLOOR: &str = "the run followed one path through the function, so a slot it never \
    reached is silence and not absence. ⚠ An eightbyte, not an integer argument: a seventh integer, \
    a ninth float and a structure passed by value all arrive there";
const NE_STACK: &str =
    "no eightbyte above the return address was read before being written on the \
    path the run took; a floor of nothing is not a finding that nothing is passed on the stack";
const NE_STACK_VARIADIC: &str = "variadic: its reads above the return address are the overflow \
    area va_arg walks, not a fixed stack argument, so they give no floor";
const NE_STACK_CEILING: &str = "no caller was examined: nothing here bounds the stack arguments \
    from above. ABI-31 takes stack ceilings from callers";
const M_STACK_CEILING: &str = "the caller run to each call site in both import-return modes, and \
    the eightbytes above rsp at the call that the caller's own code wrote since its previous call, \
    pushes included: 1 + the highest. A later call counts only when both modes reach it and agree; \
    the ceiling is the lowest such site's";
const A_STACK_CEILING: &str = "each caller was compiled against Sony's prototype, and a callee may \
    overwrite its stack arguments, so a caller writes them again before every call: an eightbyte \
    it did not write since its previous call is no argument. ⚠ A local the caller wrote there counts \
    too, which only raises the bound";
const TASK_STACK: &str = "ABI-31";

/// The stack floor of ps4-abi ABI-31, in eightbytes, from the slots the callee read before writing them.
fn stack_floor(
    record: &mut Map<String, Value>,
    ne: &mut Map<String, Value>,
    report: &Value,
    address: u64,
) {
    ne.insert("stack_ceiling".into(), json!(NE_STACK_CEILING));
    let highest = report["stack_args"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s["slot"].as_u64())
        .max();
    if record.get("variadic").is_some_and(|v| v["value"] == true) {
        ne.insert("stack_arity".into(), json!(NE_STACK_VARIADIC));
        return;
    }
    let Some(h) = highest else {
        ne.insert("stack_arity".into(), json!(NE_STACK));
        return;
    };
    record.insert(
        "stack_arity".into(),
        json!({"floor": {
            "value": h + 1,
            "source": format!("the callee itself at {address:#x}"),
            "assumes": A_STACK_FLOOR,
            "method": M_STACK_FLOOR,
            "task": TASK_STACK,
        }}),
    );
}

/// The stack ceiling of ps4-abi ABI-31, by the rule of the other two: the lowest reading among the sites
/// that count, never below the floor.
fn apply_stack_ceiling(
    record: &mut Value,
    reached: &[&crate::ceilings::Site],
    corpus: &crate::ceilings::Corpus,
) {
    // The errno-wrapper template already bounds it at 0, the lowest a ceiling can be (ps4-abi ABI-43).
    if record["stack_arity"]["ceiling"]["via"] == "errno_wrapper" {
        return;
    }
    let accepted: Vec<(usize, &crate::ceilings::Site)> = reached
        .iter()
        .filter_map(|s| Some((s.stack_accepted()?, *s)))
        .collect();
    let floor = record["stack_arity"]["floor"]["value"].as_u64();
    let lowest = accepted.iter().map(|(v, _)| *v).min();
    let why = match lowest {
        _ if reached.is_empty() => format!(
            "no call site in the caller corpus ({}) was reached: nothing bounds the stack \
             arguments from above",
            corpus.name
        ),
        None => format!(
            "{} call site(s) reached, and none counted: a later call must be reached in both \
             import-return modes and agree",
            reached.len()
        ),
        Some(v) if floor.is_some_and(|f| (v as u64) < f) => format!(
            "⚠ contradiction: call sites bound the stack arguments at {v} eightbyte(s), below the \
             measured stack floor of {}. Reported, not recorded as a ceiling",
            floor.unwrap_or(0)
        ),
        Some(_) => String::new(),
    };
    if !why.is_empty() {
        record["not_established"]["stack_ceiling"] = json!(why);
        return;
    }
    let value = lowest.unwrap_or(0);
    let agreeing: Vec<&crate::ceilings::Site> = accepted
        .iter()
        .filter(|(v, _)| *v == value)
        .map(|(_, s)| *s)
        .collect();
    let images: BTreeSet<&str> = agreeing.iter().map(|s| s.image.as_str()).collect();
    record["stack_arity"]["ceiling"] = json!({
        "value": value,
        "callers": agreeing.iter().map(|s| s.id()).collect::<Vec<_>>(),
        "source": format!(
            "{} call site(s) in {} caller image(s) of {}",
            agreeing.len(), images.len(), corpus.name
        ),
        "assumes": A_STACK_CEILING,
        "method": M_STACK_CEILING,
        "task": TASK_STACK,
    });
    if let Some(ne) = record["not_established"].as_object_mut() {
        ne.remove("stack_ceiling");
    }
}

const M_SYSCALL: &str = "sigprobe run of the callee: a syscall instruction reached, its number \
    from rax, and which planted argument arrived whole in each syscall argument register (see \
    reproduce[])";
const M_WRAPPER: &str = "the syscalls above, the arity floor above, and that syscall number's \
    arity in FreeBSD's sys/kern/syscalls.master at the pinned commit (pins[]). Three conditions, \
    each recorded: exactly one syscall reached, every argument reaching it unmoved, and the floor \
    equal to the syscall's arity (ABI-5)";
const A_WRAPPER: &str = "that this syscall number on the PS4 is FreeBSD's syscall of that \
    number at all: Sony reused numbers for its own calls (99, 113 and 532 upward among them), and \
    nothing here tells a reused number from FreeBSD's, so the verdict says a function has the SHAPE \
    of a thin wrapper, and only a name that matches the table's says which one. ⚠ The floor was \
    counted with the same table's arity, so floor-equals-arity catches a function that reads more \
    or fewer registers than the syscall, and is not independent evidence of the arity: a caller's \
    ceiling is (ABI-7). And an agreeing arity is evidence about shape, not behaviour: whether Sony \
    changed what the syscall does behind the same number is not measured";

/// The syscalls a run reached, as facts, and — when the kernel's table was given — whether the
/// function is a thin wrapper over one of them. Every condition is recorded, passing or not.
fn syscall_facts(record: &mut Value, report: &Value, with_table: bool) {
    let reached = report["syscalls"].as_array().cloned().unwrap_or_default();
    if reached.is_empty() {
        return;
    }
    // ⚠ No per-syscall `moved` (ps4-abi ABI-96): computed over the arguments that arrived, it said "unmoved"
    // of a syscall an argument never reached whole (ps4-abi ABI-88). flows[] has each arrival, and
    // wrapper.passthrough says it of every argument.
    record["syscalls"] = Value::Array(
        reached
            .iter()
            .map(|s| {
                json!({
                    "nr": s["nr"], "at": s["at"], "kernel_arity": s["kernel_arity"],
                    "method": M_SYSCALL, "task": TASK_WRAPPER,
                })
            })
            .collect(),
    );
    if !with_table {
        return;
    }
    let moved_any = |s: &Value| {
        s["carried"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|c| c["moved"] == true)
    };
    let moved_before_call = report["ints"].as_array().into_iter().flatten().any(|a| {
        a["evidence"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|e| e["kind"] == "moved_before_call")
    });
    let passthrough = !moved_before_call && !reached.iter().any(moved_any);
    // The rest of the verdict waits for the final floor (ps4-abi ABI-100): see wrapper_verdict.
    record["wrapper"] = json!({"passthrough": passthrough});
}

/// Whether a function is a thin wrapper over one syscall (ps4-abi ABI-5), from the syscalls its run reached,
/// whether they carried its arguments unmoved, and its floor. Called once the floor is final — after
/// the paths of ps4-abi ABI-30 and the wrappers of ps4-abi ABI-43 raised it — because floor-equals-arity is one of
/// the three conditions (ps4-abi ABI-100).
fn wrapper_verdict(record: &mut Value) {
    let Some(passthrough) = record["wrapper"]["passthrough"].as_bool() else {
        return;
    };
    let reached = record["syscalls"].as_array().cloned().unwrap_or_default();
    let numbers: std::collections::BTreeSet<u64> =
        reached.iter().filter_map(|s| s["nr"].as_u64()).collect();
    let one_syscall = numbers.len() == 1;
    let floor = record["arity"]["floor"]["value"].as_u64();
    let arity = one_syscall
        .then(|| reached[0]["kernel_arity"].as_u64())
        .flatten();
    let floor_equals_arity = matches!((floor, arity), (Some(f), Some(a)) if f == a);
    let mut failing = Vec::new();
    if !one_syscall {
        failing.push(format!(
            "reaches {} distinct syscalls ({}): the first a function reaches is not its purpose, \
             so it is not a thin wrapper over any one of them",
            numbers.len(),
            numbers
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if !passthrough {
        failing.push(
            "moves an argument before the syscall: a function that marshals is not a thin wrapper"
                .to_string(),
        );
    }
    if one_syscall && !floor_equals_arity {
        failing.push(match (floor, arity) {
            (_, None) => format!(
                "syscall {} is in no row of syscalls.master (a vendor number, or one without a \
                 prototype), so no table gives its arity",
                reached[0]["nr"]
            ),
            (None, Some(a)) => format!(
                "no arity floor was established, against the syscall's arity of {a}: silence is \
                 not agreement"
            ),
            (Some(f), Some(a)) => format!(
                "the floor is {f} and the syscall reads {a}: the function takes arguments the \
                 syscall does not, or the reverse"
            ),
        });
    }
    record["wrapper"] = json!({
        "value": failing.is_empty(),
        "syscall": if one_syscall { reached[0]["nr"].clone() } else { Value::Null },
        "one_syscall": one_syscall,
        "passthrough": passthrough,
        "floor_equals_arity": floor_equals_arity,
        "failing": failing,
        "assumes": A_WRAPPER,
        "method": M_WRAPPER,
        "task": TASK_WRAPPER,
    });
}

const M_WRAPPER_TEMPLATE: &str = "the prologue and the failure path read from the instruction \
    stream: push rbp; mov rbp,rsp; a direct call with no argument register written first; test \
    eax,eax; js to a call of the errno function, mov ecx,[rax], lea eax,[rcx-0x7ffe0000], test \
    ecx,ecx, cmove eax,ecx. This exact shape and no looser one, and the errno function an export \
    whose NID is __error's (ABI-92)";
const A_WRAPPER_TEMPLATE: &str = "that the code is this function's: the shape is read, not run, \
    and a function jumped into past its prologue would not be seen. The callee receives every \
    argument register as the wrapper received it, so the two take the same integer and vector \
    arguments";
const A_WRAPPER_STACK: &str = "a caller writes a callee's stack arguments before every call, and \
    this wrapper writes nothing above rsp before its only call: whatever stack argument it was \
    given, its callee does not receive it, so its prototype has none";
const TASK_WRAPPER_TEMPLATE: &str = "ABI-43";

const M_ERRNO_CONVERSION: &str = "the function read from the instruction stream, within its \
    export's extent: from a direct call to the errno function, an export whose NID is __error's \
    (ABI-92), along every path to a ret (an unconditional jump taken, a conditional branch both \
    ways, any other call, jump or trap ending the path), each register followed: errno is a \
    32-bit load through the pointer the call returned, 0x80020000 | errno is lea r32,[errno - \
    0x7ffe0000] or or r32,0x80020000 of it, a 32-bit register move carries either, a cmov of errno \
    into the converted register keeps it converted, and any other write forgets what a register \
    held. Recorded where eax holds 0x80020000 | errno at the ret; call, read, convert and ret name \
    the four instructions, whatever the shape around them. Not looked for where the errno-wrapper \
    template (ABI-43) or an errno-return forwarder (ABI-71) already says so";
const A_ERRNO_CONVERSION: &str = "that the code is this function's and the path read is one it \
    can take: the path is read, not run, and whether it is reached, on which failure, is not \
    measured. It shows how a failure that sets errno is returned, not which failures there are, nor \
    that every failure is returned this way: another path may return another value";
const TASK_ERRNO_CONVERSION: &str = "ABI-130";

const M_FORWARDER: &str = "the function read from the instruction stream to its only direct call \
    or jump: before it, nothing but a frame (push of rbp or a callee-saved register, mov rbp,rsp, \
    sub rsp) and its undoing; after a call, ud2, or the frame undone and ret, with at most SCE's \
    errno conversion right after the call (lea ecx,[rax-0x7ffe0000]; test eax,eax; cmovne eax,ecx, \
    shape errno-return). No other instruction of that set writes an argument register, integer or \
    vector, or rax. This exact set and no looser one";
const A_FORWARDER: &str = "that the code is this function's: the shape is read, not run, and a \
    function jumped into past its entry would not be seen. The callee receives every argument \
    register as the forwarder received it, so the two take the same integer and vector register \
    arguments; stack arguments are not claimed";
const TASK_FORWARDER: &str = "ABI-71";

const M_STUB_CALLS: &str = "the function read from the instruction stream over its st_size bytes, \
    with no backward branch and no indirect jump in them: every direct call whose target is exactly \
    mov rax,imm32; mov r10,rcx; syscall, and the argument registers that reach it unchanged in one \
    of two exact forms: untouched (no instruction and no call before it writes the register), or \
    saved and restored (mov S,A with S callee-saved before the first branch or call and A not yet \
    written, S not written again before the call, and mov A,S in the run of register moves right \
    before it, which no branch enters past its start). This exact set and no looser one";
const A_STUB_CALLS: &str = "that the code is this function's and is entered at its address: the \
    shape is read, not run, so a path is any path, and none is known to be taken. Every callee \
    keeps rbx and r12-r15 as the System V ABI requires. A register not listed as unchanged may \
    still arrive unchanged by a form not read here; what the kernel reads of it is not measured";
const TASK_STUB_CALLS: &str = "ABI-85";

/// A wrapper (ps4-abi ABI-43) or a forwarder (ps4-abi ABI-71) and its callee take the same arguments: each takes
/// the other's floor where that is higher, the other's ceiling where that is lower, and the other's
/// class of a position it has none for, marked `via`, and keeps its own source. Where the
/// combination would put a floor above a ceiling, nothing moves and the contradiction is recorded
/// on the wrapper.
fn apply_wrappers(functions: &mut Map<String, Value>) {
    let pairs: Vec<(String, String, &str, &str)> = functions
        .iter()
        .filter_map(|(nid, r)| {
            let (kind, task) = [
                ("errno_wrapper", TASK_WRAPPER_TEMPLATE),
                ("forwarder", TASK_FORWARDER),
            ]
            .into_iter()
            .find(|(k, _)| r[*k]["callee_nid"].is_string())?;
            let callee = r[kind]["callee_nid"].as_str()?;
            (functions.contains_key(callee) && callee != nid)
                .then(|| (nid.clone(), callee.to_string(), kind, task))
        })
        .collect();
    for (wrapper, callee, kind, task) in pairs {
        let fact = |nid: &str, key: &str| {
            functions[nid]["arity"]
                .get(key)
                .filter(|f| f.is_object())
                .cloned()
        };
        let value = |f: &Option<Value>| f.as_ref().and_then(|f| f["value"].as_u64());
        let floors = [fact(&wrapper, "floor"), fact(&callee, "floor")];
        let ceilings = [fact(&wrapper, "ceiling"), fact(&callee, "ceiling")];
        let floor = floors.iter().filter_map(value).max();
        let ceiling = ceilings.iter().filter_map(value).min();
        if let (Some(f), Some(c)) = (floor, ceiling) {
            if f > c {
                functions[&wrapper]["not_established"][kind] = json!(format!(
                    "⚠ contradiction: the {} and its callee {callee} together give a floor of \
                     {f} above a ceiling of {c}. Reported; neither's arity nor classes were taken \
                     by the other",
                    if kind == "forwarder" {
                        "forwarder"
                    } else {
                        "wrapper"
                    }
                ));
                continue;
            }
        }
        let classes = [&wrapper, &callee].map(|nid| {
            functions[nid.as_str()]["classes"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        });
        for (me, other, i) in [(&wrapper, &callee, 1usize), (&callee, &wrapper, 0usize)] {
            let has = |c: &Value| {
                classes[1 - i]
                    .iter()
                    .any(|m| m["position"] == c["position"])
            };
            let taken: Vec<Value> = classes[i]
                .iter()
                .filter(|c| !has(c))
                .map(|c| {
                    let mut c = c.clone();
                    c["via"] = json!(format!(
                        "{kind}: the class {other} measured, which takes the same arguments"
                    ));
                    c["task"] = json!(task);
                    c
                })
                .collect();
            if !taken.is_empty() {
                let mut all = classes[1 - i].clone();
                all.extend(taken);
                all.sort_by_key(|c| c["position"].as_u64());
                functions[me.as_str()]["classes"] = Value::Array(all);
            }
            // Of two equal floors, the one that rests less on FreeBSD's table (ps4-abi ABI-89).
            let rests = |f: &Option<Value>| f.as_ref().and_then(corroborated_floor);
            if value(&floors[i]) > value(&floors[1 - i])
                || (value(&floors[i]) == value(&floors[1 - i])
                    && rests(&floors[i]) > rests(&floors[1 - i]))
            {
                let mut f = floors[i].clone().unwrap_or_default();
                f["via"] = json!(format!(
                    "{kind}: the floor of {other}, which takes the same arguments"
                ));
                f["task"] = json!(task);
                functions[me.as_str()]["arity"]["floor"] = f;
                if let Some(ne) = functions[me.as_str()]["not_established"].as_object_mut() {
                    ne.remove("arity");
                }
            }
            let lower = match (value(&ceilings[i]), value(&ceilings[1 - i])) {
                (Some(a), Some(b)) => a < b,
                (Some(_), None) => true,
                _ => false,
            };
            if lower {
                let mut c = ceilings[i].clone().unwrap_or_default();
                c["via"] = json!(format!(
                    "{kind}: the ceiling of {other}, which takes the same arguments"
                ));
                functions[me.as_str()]["arity"]["ceiling"] = c;
                if let Some(ne) = functions[me.as_str()]["not_established"].as_object_mut() {
                    ne.remove("ceiling");
                }
            }
        }
    }
}

const M_CEILING: &str = "the caller run to each call site in both import-return modes, and the \
    argument registers read at the call: 1 + the highest position not holding the clobber marker \
    an earlier emulated call left (decision-7). A later call counts only when both modes reach it \
    and agree; the ceiling is the lowest such site's";
const A_CEILING: &str = "each caller was compiled against Sony's prototype and type-checked \
    against it, so a register it provably did not set since an earlier call is no argument. ⚠ An \
    untouched register proves only that the caller did not set it; that assumption is the whole \
    of the ceiling. It bounds the integer register arguments only: a seventh argument would go on \
    the stack, which nothing here reads";
const TASK_CEILING: &str = "ABI-7";

/// Ceilings per ps4-abi decision-7, and every examined site recorded in `callers[]`.
pub(crate) fn apply_ceilings(
    functions: &mut Map<String, Value>,
    sites: &[crate::ceilings::Site],
    corpus: &crate::ceilings::Corpus,
) {
    let mut by_nid: BTreeMap<&str, Vec<&crate::ceilings::Site>> = BTreeMap::new();
    for site in sites {
        by_nid.entry(site.nid.as_str()).or_default().push(site);
    }
    for (nid, record) in functions.iter_mut() {
        let found = by_nid.get(nid.as_str()).cloned().unwrap_or_default();
        let reached: Vec<&crate::ceilings::Site> =
            found.iter().copied().filter(|s| s.reached()).collect();
        let accepted: Vec<(usize, &crate::ceilings::Site)> = reached
            .iter()
            .filter_map(|s| Some((s.accepted()?, *s)))
            .collect();
        let floor = record["arity"]["floor"]["value"].as_u64();
        // ps4-abi ABI-144: a floor from a run that answered calls is held to the callers: a ceiling below it
        // is recorded beside it, and the validator reports the two as a contradiction
        // (`answered-floor-above-ceiling`), so the floor is neither dropped nor used.
        let answered = record["arity"]["floor"]["answered_calls"].is_array();
        let lowest = accepted.iter().map(|(v, _)| *v).min();
        let why = match lowest {
            _ if found.is_empty() => format!(
                "no call site in the caller corpus ({}): nothing bounds the arity from above",
                corpus.name
            ),
            None => format!(
                "{} call site(s) examined, {} reached, and none counted: a later call must be \
                 reached in both import-return modes and agree (decision-7)",
                found.len(),
                reached.len()
            ),
            Some(6) => format!(
                "{} call site(s) counted and none bounds the register arguments below 6: at a \
                 first call nothing is clobbered, and a register that may hold a forwarded \
                 argument is not evidence against one (decision-7)",
                accepted.len()
            ),
            Some(v) if !answered && floor.is_some_and(|f| (v as u64) < f) => format!(
                "⚠ contradiction: call sites bound the arity at {v}, below the measured floor of \
                 {}. Reported, not recorded as a ceiling",
                floor.unwrap_or(0)
            ),
            Some(_) => String::new(),
        };
        if !reached.is_empty() {
            record["callers"] = Value::Array(
                reached
                    .iter()
                    .map(|s| {
                        json!({
                            "id": s.id(), "image_sha256": s.image_sha256,
                            "first_call": s.first_call, "sound_ceiling": s.sound(),
                            "float_sound_ceiling": s.float_modes.iter().flatten().max(),
                            "stack_written": s.stack_modes.iter().flatten().max(),
                            "planted": s.planted,
                            "if_nothing_forwarded": s.if_nothing_forwarded(),
                            "modes_agree": s.modes_agree(), "accepted": s.accepted().is_some(),
                            "arg_writers": s.detail.as_ref().map(|d| d.writers.iter()
                                .map(|w| w.as_ref().map(crate::ceilings::writer_to_json))
                                .collect::<Vec<_>>()),
                            "result_use": s.detail.as_ref()
                                .and_then(|d| d.result.as_ref())
                                .map(crate::ceilings::result_to_json),
                            "arg_address": s.detail.as_ref().map(|d| d.address),
                            "arg_zero": s.detail.as_ref().map(|d| d.zero),
                            "before": s.neighbours.as_ref().map(|n| &n.before),
                            "after": s.neighbours.as_ref().map(|n| &n.after),
                        })
                    })
                    .collect(),
            );
        }
        if why.is_empty() {
            let value = lowest.unwrap_or(6);
            let agreeing: Vec<&crate::ceilings::Site> = accepted
                .iter()
                .filter(|(v, _)| *v == value)
                .map(|(_, s)| *s)
                .collect();
            let images: BTreeSet<&str> = agreeing.iter().map(|s| s.image.as_str()).collect();
            record["arity"]["ceiling"] = json!({
                "value": value,
                "callers": agreeing.iter().map(|s| s.id()).collect::<Vec<_>>(),
                "source": format!(
                    "{} call site(s) in {} caller image(s) of {}",
                    agreeing.len(), images.len(), corpus.name
                ),
                "assumes": A_CEILING,
                "method": M_CEILING,
                "task": TASK_CEILING,
            });
            record["assumptions"]["ceiling_from_first_call"] =
                json!(agreeing.iter().any(|s| s.first_call));
            if let Some(ne) = record["not_established"].as_object_mut() {
                ne.remove("ceiling");
            }
        } else {
            record["not_established"]["ceiling"] = json!(why);
        }
        apply_float_ceiling(record, &reached, corpus);
        apply_stack_ceiling(record, &reached, corpus);
        if let Some(uses) = return_use(&reached, corpus) {
            record["return_use"] = uses;
        }
        if let Some(protocol) = usage(&reached, corpus) {
            record["usage"] = protocol;
        }
    }
}

/// The float ceiling of ps4-abi ABI-38, by ps4-abi decision-7's rule over the vector registers: the lowest reading
/// among the sites that count, and never below the callee's float floor.
fn apply_float_ceiling(
    record: &mut Value,
    reached: &[&crate::ceilings::Site],
    corpus: &crate::ceilings::Corpus,
) {
    let accepted: Vec<(usize, &crate::ceilings::Site)> = reached
        .iter()
        .filter_map(|s| Some((s.float_accepted()?, *s)))
        .collect();
    let floor = record["float_arity"]["floor"]["value"].as_u64();
    let lowest = accepted.iter().map(|(v, _)| *v).min();
    let why = match lowest {
        _ if reached.is_empty() => format!(
            "no call site in the caller corpus ({}) was reached: nothing bounds the float \
             arguments from above",
            corpus.name
        ),
        None => format!(
            "{} call site(s) reached, and none counted: a later call must be reached in both \
             import-return modes and agree (decision-7)",
            reached.len()
        ),
        Some(8) => format!(
            "{} call site(s) counted and none bounds the vector argument registers below 8: at a \
             first call nothing is clobbered, and an untouched register may hold a forwarded \
             argument",
            accepted.len()
        ),
        Some(v) if floor.is_some_and(|f| (v as u64) < f) => format!(
            "⚠ contradiction: call sites bound the float arguments at {v}, below the measured \
             float floor of {}. Reported, not recorded as a ceiling",
            floor.unwrap_or(0)
        ),
        Some(_) => String::new(),
    };
    if !why.is_empty() {
        record["not_established"]["float_ceiling"] = json!(why);
        return;
    }
    let value = lowest.unwrap_or(8);
    let agreeing: Vec<&crate::ceilings::Site> = accepted
        .iter()
        .filter(|(v, _)| *v == value)
        .map(|(_, s)| *s)
        .collect();
    let images: BTreeSet<&str> = agreeing.iter().map(|s| s.image.as_str()).collect();
    record["float_arity"]["ceiling"] = json!({
        "value": value,
        "callers": agreeing.iter().map(|s| s.id()).collect::<Vec<_>>(),
        "source": format!(
            "{} call site(s) in {} caller image(s) of {}",
            agreeing.len(), images.len(), corpus.name
        ),
        "assumes": A_FLOAT_CEILING,
        "method": M_FLOAT_CEILING,
        "task": TASK_FLOATS,
    });
    if let Some(ne) = record["not_established"].as_object_mut() {
        ne.remove("float_ceiling");
    }
}

const M_CALLER_CLASS: &str = "each caller run to its call site, and each argument register read at \
    the call below the callee's floor: an address of the caller's stack, its module or a pointer it \
    was given is a pointer; a value other than zero that the caller's own code last wrote narrower \
    than 64 bits is an integer. Zero decides nothing, since xor edi, edi is how a NULL pointer is \
    passed";
const A_CALLER_CLASS: &str =
    "each caller was compiled against Sony's prototype, so what it passes \
    is of the parameter's type. ⚠ A pointer to memory the probe did not map is not recognised, and \
    an integer written at 64 bits is not told from a pointer";
const TASK_CALLER_CLASS: &str = "ABI-41";

/// The callers' classes of every function, over the call sites each reached (ps4-abi ABI-41). Run once the
/// floor is final, after [`apply_wrappers`], since only positions below it are read (ps4-abi ABI-100).
pub(crate) fn apply_all_caller_classes(
    functions: &mut Map<String, Value>,
    sites: &[crate::ceilings::Site],
    corpus: &crate::ceilings::Corpus,
) {
    let mut by_nid: BTreeMap<&str, Vec<&crate::ceilings::Site>> = BTreeMap::new();
    for site in sites.iter().filter(|s| s.reached()) {
        by_nid.entry(site.nid.as_str()).or_default().push(site);
    }
    for (nid, record) in functions.iter_mut() {
        if let Some(reached) = by_nid.get(nid.as_str()) {
            apply_caller_classes(record, reached, corpus);
        }
    }
}

/// The class a use in the function showed at `position`, `pointer` or `int`, own or `via` a wrapper.
fn callee_class(record: &Value, position: usize) -> Option<&str> {
    record["classes"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|c| c["position"].as_u64() == Some(position as u64))
        .and_then(|c| c["class"].as_str())
        .filter(|c| matches!(*c, "pointer" | "int"))
}

/// What callers passed at each position below the callee's floor, when their evidence agrees
/// (ps4-abi ABI-41): a class the callee's own run did not show. Only what the caller set counts, never the
/// object a plant made up (`Detail::address`, ps4-abi ABI-100). A class that contradicts the callee's is
/// kept, marked with `callee_class`, and said in `not_established.class_disagreement`.
fn apply_caller_classes(
    record: &mut Value,
    reached: &[&crate::ceilings::Site],
    corpus: &crate::ceilings::Corpus,
) {
    let floor = record["arity"]["floor"]["value"].as_u64().unwrap_or(0) as usize;
    let mut classes = Vec::new();
    let mut disagree = Vec::new();
    let mut against_callee = Vec::new();
    for p in 0..floor.min(6) {
        let (mut pointer, mut int) = (0, 0);
        for d in reached.iter().filter_map(|s| s.detail.as_ref()) {
            if d.address[p] {
                pointer += 1;
            } else if !d.zero[p]
                && matches!(
                    d.writers[p],
                    Some(atlas_probe::trace::RegWriter::Instruction { bits, .. }) if bits < 64
                )
            {
                int += 1;
            }
        }
        let class = match (pointer, int) {
            (0, 0) => continue,
            (_, 0) => "pointer",
            (0, _) => "int",
            _ => {
                disagree.push(format!(
                    "position {p}: {pointer} site(s) passed an address and {int} a non-zero value \
                     written narrower than 64 bits"
                ));
                continue;
            }
        };
        let mut entry = json!({
            "position": p,
            "class": class,
            "sites": pointer + int,
            "source": format!("{} call site(s) of {}", pointer + int, corpus.name),
            "method": M_CALLER_CLASS,
            "assumes": A_CALLER_CLASS,
            "task": TASK_CALLER_CLASS,
        });
        if let Some(own) = callee_class(record, p).filter(|own| *own != class) {
            entry["callee_class"] = json!(own);
            against_callee.push(format!(
                "position {p}: a use in the function showed {own}, and {} call site(s) passed {}",
                pointer + int,
                if class == "pointer" {
                    "an address"
                } else {
                    "a non-zero value written narrower than 64 bits"
                }
            ));
        }
        classes.push(entry);
    }
    if !classes.is_empty() {
        record["caller_classes"] = Value::Array(classes);
    }
    if !disagree.is_empty() {
        record["not_established"]["caller_classes"] = json!(disagree.join("; "));
    }
    if !against_callee.is_empty() {
        record["not_established"]["class_disagreement"] = json!(format!(
            "⚠ the callee's class and its callers' disagree, so neither is taken as the \
             parameter's type (ABI-100): {}",
            against_callee.join("; ")
        ));
    }
}

const M_RETURN_USE: &str = "each caller run to its call site, the call emulated, and the caller's \
    own code followed to its first use of rax: a read (its width, whether sign- or zero-extended, \
    whether as an address), a write before any read, a return with it unread, or another call first. \
    Counted over the call sites reached";
const A_RETURN_USE: &str = "each caller was compiled against Sony's prototype. ⚠ A read shows the \
    width this caller uses, and a caller may use fewer bits than the callee returns; the widest read \
    bounds the return from below and never gives its type. An extension is one compiler's reading of \
    one caller's declaration, and an address use says the caller treats it as a pointer";

/// ps4-abi ABI-28: what callers do with a function's return value, counted, never collapsed into a type.
fn return_use(sites: &[&crate::ceilings::Site], corpus: &crate::ceilings::Corpus) -> Option<Value> {
    use atlas_probe::{Extend, ResultUse};
    let uses: Vec<&ResultUse> = sites
        .iter()
        .filter_map(|s| s.detail.as_ref()?.result.as_ref())
        .collect();
    if uses.is_empty() {
        return None;
    }
    let mut reads: BTreeMap<String, usize> = BTreeMap::new();
    let (mut address, mut sign, mut zero) = (0, 0, 0);
    let (mut overwritten, mut returned, mut call_before) = (0, 0, 0);
    let mut widest = None;
    for u in &uses {
        match u {
            ResultUse::Read {
                bits,
                extend,
                address: a,
                ..
            } => {
                if *a {
                    address += 1;
                } else {
                    *reads.entry(bits.to_string()).or_default() += 1;
                    widest = widest.max(Some(*bits));
                }
                match extend {
                    Some(Extend::Sign) => sign += 1,
                    Some(Extend::Zero) => zero += 1,
                    None => {}
                }
            }
            ResultUse::Overwritten { .. } => overwritten += 1,
            ResultUse::Returned { .. } => returned += 1,
            ResultUse::CallBefore { .. } => call_before += 1,
        }
    }
    Some(json!({
        "sites": uses.len(),
        "reads": reads,
        "widest_read": widest,
        "address": address,
        "sign_extended": sign,
        "zero_extended": zero,
        "overwritten": overwritten,
        "returned": returned,
        "call_before": call_before,
        "source": format!("{} call site(s) of {}", uses.len(), corpus.name),
        "method": M_RETURN_USE,
        "assumes": A_RETURN_USE,
        "task": "ABI-28",
    }))
}

/// How many predecessors and successors `usage` lists each side, most common first (ps4-abi ABI-54).
pub const USAGE_TOP: usize = 8;

const M_USAGE: &str = "each caller run to its call site, every call through one of the caller's \
    imports recorded in run order; per site, the imports its run called just before and just after \
    it, within the window. Aggregated over the corpus's call sites: per NID, how many sites had it in \
    their window, and the first such site";
const A_USAGE: &str = "the run takes one path through each caller, the one the probe's emulated \
    returns and any plant led it down, so an import on another path is missing and one the probe's \
    values alone led to may be present. A window counts imports the caller and what it called in its \
    own image did, by NID; a call through a pointer the probe could not follow is not in it. A \
    neighbour is order in one run, not a dependency between the two functions";

/// What Sony's callers call around the function (ps4-abi ABI-54): per side, the NIDs most often in a
/// reached site's window, each with how many sites and a sample site. `None` when no site was
/// reached.
pub fn usage(sites: &[&crate::ceilings::Site], corpus: &crate::ceilings::Corpus) -> Option<Value> {
    let windows: Vec<(&crate::ceilings::Site, &crate::ceilings::Neighbours)> = sites
        .iter()
        .filter_map(|s| Some((*s, s.neighbours.as_ref()?)))
        .collect();
    if windows.is_empty() {
        return None;
    }
    let side = |pick: fn(&crate::ceilings::Neighbours) -> &Vec<String>| {
        // NID → (sites, the first site's id), each site counted once.
        let mut seen: BTreeMap<&str, (usize, String)> = BTreeMap::new();
        for (site, n) in &windows {
            let unique: BTreeSet<&str> = pick(n).iter().map(String::as_str).collect();
            for nid in unique {
                seen.entry(nid).or_insert((0, site.id())).0 += 1;
            }
        }
        let distinct = seen.len();
        let mut ranked: Vec<(&str, (usize, String))> = seen.into_iter().collect();
        ranked.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then(a.0.cmp(b.0)));
        let listed: Vec<Value> = ranked
            .into_iter()
            .take(USAGE_TOP)
            .map(|(nid, (count, sample))| json!({"nid": nid, "count": count, "sample": sample}))
            .collect();
        (listed, distinct)
    };
    let (before, before_distinct) = side(|n| &n.before);
    let (after, after_distinct) = side(|n| &n.after);
    let images: BTreeSet<&str> = windows.iter().map(|(s, _)| s.image.as_str()).collect();
    Some(json!({
        "window": crate::ceilings::USAGE_WINDOW,
        "sites": windows.len(),
        "before": before,
        "after": after,
        "distinct": {"before": before_distinct, "after": after_distinct},
        "source": format!(
            "{} call site(s) in {} caller image(s) of {}",
            windows.len(), images.len(), corpus.name
        ),
        "method": M_USAGE,
        "assumes": A_USAGE,
        "task": "ABI-54",
    }))
}

const M_CALLER_WRITES: &str = "each caller run to its call site with every instruction's writes \
    recorded; for an argument register pointing at the caller's stack or module, every write into \
    the 512 bytes after the pointer that no later write wholly covered, as the bytes held it at the \
    call. Aggregated over call sites by offset and width";
const A_CALLER_WRITES: &str = "what a caller wrote before passing a pointer is what that caller \
    passes, on the path the run took. ⚠ A neighbouring local of the caller's is indistinguishable \
    from a field, so a write here may belong to another object; one many callers agree on is \
    stronger. Never a size: nothing here says where the object ends";
const TASK_CALLER_WRITES: &str = "ABI-24";

/// For each measured function's pointer arguments, what its callers wrote there before the call:
/// `structures.<lib>:<nid>:arg<N>.caller_writes` (ps4-abi ABI-24). A record is made for a position no
/// callee access reached, because the callers alone say something about it.
pub(crate) fn apply_caller_writes(
    structures: &mut Map<String, Value>,
    sites: &[crate::ceilings::Site],
    library: &str,
    corpus: &crate::ceilings::Corpus,
) {
    // (nid, position) → sites examined, sites whose log was incomplete, (offset, width) → (sites,
    // values, any by a callee)
    type Writes = BTreeMap<(u64, usize), (usize, BTreeSet<String>, bool, bool)>;
    let mut by_key: BTreeMap<(String, u8), (usize, usize, Writes)> = BTreeMap::new();
    for site in sites {
        let Some(detail) = &site.detail else { continue };
        for buffer in &detail.buffers {
            let entry = by_key
                .entry((site.nid.clone(), buffer.position))
                .or_default();
            entry.0 += 1;
            entry.1 += usize::from(buffer.incomplete);
            let mut here = BTreeSet::new();
            for w in &buffer.writes {
                let k = (w.offset, w.bytes.len());
                let slot = entry.2.entry(k).or_default();
                if here.insert(k) {
                    slot.0 += 1;
                }
                if slot.1.len() < 4 {
                    slot.1.insert(atlas_probe::report::hex_bytes(&w.bytes));
                }
                slot.2 |= w.in_callee;
                slot.3 |= w.import;
            }
        }
    }
    for ((nid, position), (examined, incomplete, writes)) in by_key {
        let key = format!("{library}:{nid}:arg{position}");
        let record = structures.entry(key).or_insert_with(|| {
            json!({
                "from": {"function_nid": nid, "arg": position},
                "accesses": [],
                "holes": [],
                "not_established": {
                    "size": "no access through this argument was seen in the callee, so nothing bounds its size; caller_writes lists what callers wrote there",
                    "fields_complete": "an offset absent from accesses was not accessed on the path this run took; it may still exist",
                },
            })
        });
        let mut list: Vec<Value> = writes
            .into_iter()
            .map(|((offset, width), (n, values, by_callee, import))| {
                let mut w = json!({
                    "offset": offset, "width": width, "sites": n,
                    "values": values.into_iter().collect::<Vec<_>>(),
                });
                if by_callee {
                    w["by_callee"] = json!(true);
                }
                if import {
                    w["import_value"] = json!(true);
                }
                w
            })
            .collect();
        list.sort_by_key(|w| (w["offset"].as_u64(), w["width"].as_u64()));
        record["caller_writes"] = json!({
            "sites": examined,
            "writes": list,
            "method": M_CALLER_WRITES,
            "assumes": format!("{A_CALLER_WRITES}. Callers: {}", corpus.name),
            "task": TASK_CALLER_WRITES,
        });
        if incomplete > 0 {
            record["caller_writes"]["incomplete_sites"] = json!(incomplete);
        }
    }
}

const M_SHARED: &str = "each caller run to its call sites of this library's functions, the argument \
    registers read at every call: two positions of two calls, or of one call, that held one address \
    of the caller's stack, of its module, or of memory it was given, in the same run";
const A_SHARED: &str = "one address passed to both is one object, which both functions take. ⚠ A \
    compiler may give two locals whose lifetimes do not overlap one stack slot, and an object may \
    begin with another: an address says where both begin, not that both are one type. Only \
    positions within each callee's measured floor count, since a register left over from an \
    earlier call reaches a callee whether or not it is an argument";
const TASK_SHARED: &str = "ABI-48";
/// How many call sites a pair lists; `sites` counts them all.
const SHARED_LISTED: usize = 8;

/// The record of the layout at `key`, made when no callee access made one: the callers alone say
/// something about the argument.
fn layout_record<'m>(
    structures: &'m mut Map<String, Value>,
    key: String,
    nid: &str,
    position: u8,
) -> &'m mut Value {
    structures.entry(key).or_insert_with(|| {
        json!({
            "from": {"function_nid": nid, "arg": position},
            "accesses": [],
            "holes": [],
            "not_established": {
                "size": "no access through this argument was seen in the callee, so nothing bounds its size",
                "fields_complete": "an offset absent from accesses was not accessed on the path this run took; it may still exist",
            },
        })
    })
}

/// For each pair of pointer parameters of this library's functions, the call sites where one caller
/// passed both the same object in one run: `structures.<lib>:<nid>:arg<N>.shared_objects` on each
/// (ps4-abi ABI-48). A position at or above its callee's measured floor is left out.
pub fn apply_shared_objects(
    structures: &mut Map<String, Value>,
    functions: &Map<String, Value>,
    sites: &[crate::ceilings::Site],
    library: &str,
    corpus: &crate::ceilings::Corpus,
) {
    let within = |nid: &str, position: u8| {
        functions
            .get(nid)
            .and_then(|r| r["arity"]["floor"]["value"].as_u64())
            .is_some_and(|floor| u64::from(position) < floor)
    };
    // (nid, position) → other key → (caller, other, region) call sites
    type Pairs = BTreeMap<String, BTreeSet<(String, String, String)>>;
    let mut by_key: BTreeMap<(String, u8), Pairs> = BTreeMap::new();
    for site in sites {
        for s in &site.shared {
            if !within(&site.nid, s.position) || !within(&s.nid, s.other_position) {
                continue;
            }
            if (site.nid.as_str(), s.position) == (s.nid.as_str(), s.other_position) {
                continue;
            }
            let other = format!("{library}:{}:arg{}", s.nid, s.other_position);
            // The other call is in the same function of the same image: its id, as Site::id.
            let other_id = format!("{}:fn_{:x}:{:#x}", site.image, site.function, s.other_at);
            by_key
                .entry((site.nid.clone(), s.position))
                .or_default()
                .entry(other)
                .or_default()
                .insert((site.id(), other_id, s.region.clone()));
        }
    }
    for ((nid, position), pairs) in by_key {
        let key = format!("{library}:{nid}:arg{position}");
        let with: Vec<Value> = pairs
            .into_iter()
            .map(|(other, found)| {
                json!({
                    "key": other,
                    "sites": found.len(),
                    "call_sites": found.iter().take(SHARED_LISTED).map(|(caller, other, region)| {
                        json!({"caller": caller, "other": other, "region": region})
                    }).collect::<Vec<_>>(),
                })
            })
            .collect();
        layout_record(structures, key, &nid, position)["shared_objects"] = json!({
            "with": with,
            "method": M_SHARED,
            "assumes": format!("{A_SHARED}. Callers: {}", corpus.name),
            "task": TASK_SHARED,
        });
    }
}

const A_FLOOR_PATH: &str = "the run that established it planted the values named in `planted`, so \
    it followed the path the function takes for them; a register it never reached is silence and \
    not absence, and the overridden register itself is seen only where an instruction read it as an \
    operand (ABI-130), and is otherwise implied by position";
const TASK_PATHS: &str = "ABI-30";
/// How many calls in a row a run that ended inside a callee answers instead (ps4-abi ABI-144).
const ANSWERED_CALLS: usize = 4;
const A_FLOOR_ANSWERED: &str = "⚠ and the run that established it answered calls the function's \
    own code made instead of running them (`answered_calls`), each because the run before ended \
    inside that callee (a trap, a fault, the budget): each returned 0 and did nothing, so what it \
    would have written or returned is not the run's. It assumes each answered callee preserves the \
    callee-saved registers (rbx, rbp, r12 to r15, System V), and that the path after a 0 return is \
    one the function can take (ABI-144)";

/// The runs besides the ordinary one (ps4-abi ABI-30): imports returning success, and each argument in turn
/// set to 0 and to 1 with imports returning success. A function that validates an argument, or
/// takes its failure arm when an import returns non-zero, returns early in the ordinary run and never
/// reaches its later arguments.
fn paths(base: &ProbeConfig) -> Vec<(String, ProbeConfig)> {
    let zero = ProbeConfig {
        import_return: ImportReturn::Zero,
        ..base.clone()
    };
    let mut out = vec![("imports return 0".to_string(), zero.clone())];
    for position in 0..6 {
        for value in [0u64, 1] {
            let mut config = zero.clone();
            config.plant[position] = Some(value);
            out.push((format!("arg{position}={value}, imports return 0"), config));
        }
    }
    out
}

/// The floor over every path: the ordinary run's, unless another run established a higher one, in
/// which case the record says which run and what it planted. Nothing else in the record changes:
/// widths, classes and accesses stay the ordinary run's.
fn floor_over_paths(
    record: &mut Value,
    prober: &mut Prober,
    address: u64,
    base: &ProbeConfig,
    callees: &Callees,
) -> Result<(), String> {
    let ordinary = record["arity"]["floor"]["value"].as_u64().unwrap_or(0);
    // What the function's own code gave on the ordinary run: all of its floor, unless FreeBSD's
    // table raised part of it.
    let ordinary_own = match record["arity"]["floor"].get("kernel_table") {
        Some(t) if t.is_object() => t["own_floor"].as_u64().unwrap_or(0),
        _ => ordinary,
    };
    // And what its uses in registers gave, below any use through memory (ps4-abi ABI-125).
    let ordinary_register = match record["arity"]["floor"].get("through_memory") {
        Some(t) if t.is_object() => t["register_floor"].as_u64().unwrap_or(0),
        _ => ordinary_own,
    };
    // And what its uses other than reads as an operand gave (ps4-abi ABI-130).
    let ordinary_other = match record["arity"]["floor"].get("through_operands") {
        Some(t) if t.is_object() => t["other_floor"].as_u64().unwrap_or(0),
        _ => ordinary_register,
    };
    // The floor, the run that gave it, via a syscall, the calls it answered, the report.
    type Best = (u64, String, bool, Vec<(u64, u64)>, Value);
    let mut best: Option<Best> = None;
    let mut consider = |sig: &atlas_probe::Signature, name: String, answered: &[(u64, u64)]| {
        let atlas_probe::Arity::AtLeast(n) = sig.arity else {
            return;
        };
        let n = n as u64;
        if n > ordinary && best.as_ref().is_none_or(|b| n > b.0) {
            let report = to_json(sig, &Inputs::default());
            let via_syscall = report["ints"].as_array().into_iter().flatten().any(|a| {
                a["evidence"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|e| e["kind"] == "passed_to_syscall")
            });
            best = Some((n, name, via_syscall, answered.to_vec(), report));
        }
    };
    let mut ended = None;
    for (k, (name, config)) in paths(base).into_iter().enumerate() {
        let sig = prober.probe(address, &config).map_err(|e| e.to_string())?;
        if k == 0 {
            ended = sig.ended_in_call.map(|c| (c, config.clone()));
        }
        consider(&sig, name, &[]);
    }
    // ps4-abi ABI-144: the imports-return-0 run ended inside a callee of the function's own code: that call
    // answered instead of run, and the next such, so the code after it is reached.
    let mut answered_calls: Vec<(u64, u64)> = Vec::new();
    while let Some((
        atlas_probe::EndedInCall {
            at,
            target: Some(target),
        },
        mut config,
    )) = ended.take()
    {
        if target == address
            || config.answers.contains_key(&target)
            || answered_calls.len() >= ANSWERED_CALLS
        {
            break;
        }
        config.answers.insert(
            target,
            atlas_probe::Answer {
                store: None,
                rax: 0,
            },
        );
        answered_calls.push((at, target));
        let each: Vec<String> = answered_calls
            .iter()
            .map(|(at, target)| {
                format!("the call at {at:#x} to {target:#x} answered, returning 0 without running")
            })
            .collect();
        let sig = prober.probe(address, &config).map_err(|e| e.to_string())?;
        consider(
            &sig,
            format!("{}, imports return 0", each.join("; ")),
            &answered_calls,
        );
        ended = sig.ended_in_call.map(|c| (c, config));
    }
    let Some((value, planted, via_syscall, answered, report)) = best else {
        return Ok(());
    };
    // ps4-abi ABI-144: what an ioctl the ordinary run never reached passes, from the run that reached it.
    if record.get("ioctl_fields").is_none() {
        ioctl_facts(record, &report, callees, Some(&planted));
    }
    let table = kernel_table_fact(&report);
    let memory = through_memory_fact(&report, ordinary_register);
    let operands = through_operands_fact(&report, ordinary_other);
    let mut assumes = if via_syscall {
        format!("{A_FLOOR_PATH}. {A_FLOOR_KERNEL}")
    } else {
        A_FLOOR_PATH.to_string()
    };
    if !answered.is_empty() {
        assumes = format!("{assumes}. {A_FLOOR_ANSWERED}");
    }
    record["arity"]["floor"] = json!({
        "value": value,
        "source": format!("the callee itself at {address:#x}, on the path its planted values select"),
        "assumes": assumes,
        "method": M_FLOOR,
        "planted": planted,
        "ordinary_run": if ordinary == 0 { Value::Null } else { json!(ordinary) },
        "task": TASK_PATHS,
    });
    if let Some(table) = table.and_then(|t| keep_own_floor(t, ordinary_own)) {
        record["arity"]["floor"]["kernel_table"] = table;
    }
    if let Some(memory) = memory {
        record["arity"]["floor"]["through_memory"] = memory;
    }
    if let Some(operands) = operands {
        record["arity"]["floor"]["through_operands"] = operands;
    }
    if !answered.is_empty() {
        record["arity"]["floor"]["answered_calls"] = answered
            .iter()
            .map(|(at, target)| json!({"at": format!("{at:#x}"), "target": format!("{target:#x}")}))
            .collect();
    }
    if let Some(ne) = record["not_established"].as_object_mut() {
        ne.remove("arity");
    }
    Ok(())
}

/// A path's `kernel_table` with the function's own floor from the ordinary run kept (ps4-abi ABI-100): the
/// higher of the two runs' own floors, and only the arguments the table counted at or above it.
/// `None` when the function's own code gives the whole floor.
fn keep_own_floor(mut table: Value, ordinary_own: u64) -> Option<Value> {
    let own = table["own_floor"].as_u64().unwrap_or(0).max(ordinary_own);
    if own == 0 {
        return Some(table);
    }
    table["own_floor"] = json!(own);
    let syscalls: Vec<Value> = table["syscalls"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let args: Vec<u64> = s["arguments"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_u64)
                .filter(|&a| a >= own)
                .collect();
            (!args.is_empty()).then(|| {
                let mut s = s.clone();
                s["arguments"] = json!(args);
                s
            })
        })
        .collect();
    if syscalls.is_empty() {
        return None;
    }
    table["syscalls"] = Value::Array(syscalls);
    Some(table)
}

/// Every range in `[0, extent)` that no access reached. ⚠ A read counts as touching: a hole is
/// what nothing at all was seen at, which is narrower than the gaps between the writes.
pub fn holes(accesses: &[(u64, u64)], extent: u64) -> Vec<(u64, u64)> {
    let mut touched = vec![false; usize::try_from(extent).unwrap_or(0)];
    for &(offset, width) in accesses {
        for i in offset..offset.saturating_add(width).min(extent) {
            if let Some(t) = usize::try_from(i).ok().and_then(|i| touched.get_mut(i)) {
                *t = true;
            }
        }
    }
    let mut out = Vec::new();
    let mut start = None;
    for (i, &hit) in touched.iter().chain(std::iter::once(&true)).enumerate() {
        let i = i as u64;
        match (hit, start) {
            (false, None) => start = Some(i),
            (true, Some(s)) => {
                out.push((s, i - s));
                start = None;
            }
            _ => {}
        }
    }
    out
}

/// One record per pointer argument the run accessed through, keyed by where it was observed. ⚠ The
/// key is not a type name: a type name is a choice and lives in names/ (ps4-abi decision-1).
///
/// ⚠ A pointer argument accessed BELOW the pointer gets no record: the object does not begin at
/// the pointer (rfork_thread's stack argument, written at -8, is a stack top), and a record here
/// would invite a layout for it. What was seen is returned instead, for the function's
/// not_established, raw enough that ps4-abi ABI-17 can turn it into a record later.
fn structure_records(nid: &str, library: &str, report: &Value) -> Vec<(String, Value)> {
    let mut by_arg: BTreeMap<u64, Vec<&Value>> = BTreeMap::new();
    for field in report["fields"].as_array().into_iter().flatten() {
        let arg = field["arg"].as_u64().unwrap_or(u64::MAX);
        by_arg.entry(arg).or_default().push(field);
    }
    let extents: BTreeMap<u64, u64> = report["written_extents"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| Some((e["arg"].as_u64()?, e["bytes"].as_u64()?)))
        .collect();
    let mut out = Vec::new();
    for (arg, fields) in by_arg {
        if fields
            .iter()
            .any(|f| f["offset"].as_i64().is_some_and(|o| o < 0))
        {
            out.push((
                format!("{library}:{nid}:arg{arg}"),
                below_pointer_record(nid, arg, &fields),
            ));
            continue;
        }
        let mut accesses: Vec<Value> = fields
            .iter()
            .map(|f| {
                json!({
                    "offset": f["offset"], "width": f["width"], "access": f["access"],
                    "zero": f["zero"], "evidence": f["evidence"], "at": f["at"],
                    "method": M_ACCESS, "task": TASK,
                })
            })
            .collect();
        accesses.sort_by(|a, b| {
            let key = |v: &Value| {
                (
                    v["offset"].as_u64(),
                    v["access"].as_str().map(str::to_string),
                    v["width"].as_u64(),
                    // As a string, the way the Python this reproduces compared it.
                    v["at"].as_str().map(str::to_string),
                )
            };
            key(a).cmp(&key(b))
        });
        let mut record = Map::new();
        record.insert("from".into(), json!({"function_nid": nid, "arg": arg}));
        let mut ne = Map::new();
        ne.insert("fields_complete".into(), json!(NE_FIELDS));
        let mut found_holes = Vec::new();
        // ps4-abi ABI-151: how far any access reached, reads included, apart from how far the call wrote.
        if let Some(reach) = accesses
            .iter()
            .filter_map(|a| a["offset"].as_u64()?.checked_add(a["width"].as_u64()?))
            .max()
        {
            record.insert(
                "access_extent".into(),
                json!({"bytes": reach, "method": M_ACCESS_EXTENT, "assumes": A_ACCESS_EXTENT,
                       "task": TASK_ACCESS_EXTENT}),
            );
        }
        if let Some(&extent) = extents.get(&arg) {
            record.insert(
                "write_extent".into(),
                json!({"bytes": extent, "method": M_EXTENT, "assumes": A_EXTENT, "task": TASK}),
            );
            let spans: Vec<(u64, u64)> = accesses
                .iter()
                .filter_map(|a| Some((a["offset"].as_u64()?, a["width"].as_u64()?)))
                .collect();
            found_holes = holes(&spans, extent)
                .into_iter()
                .map(|(offset, bytes)| json!({"offset": offset, "bytes": bytes, "note": HOLE_NOTE}))
                .collect();
            ne.insert("reads".into(), json!(NE_READS));
        } else {
            ne.insert("write_extent".into(), json!(NE_SIZE));
        }
        record.insert("accesses".into(), Value::Array(accesses));
        record.insert("holes".into(), Value::Array(found_holes));
        record.insert("not_established".into(), Value::Object(ne));
        out.push((format!("{library}:{nid}:arg{arg}"), Value::Object(record)));
    }
    out
}

const NE_BELOW: &str =
    "the argument was accessed below the pointer, so what it points to does not \
    begin at the pointer: a stack top, an interior pointer, or something else nothing here tells \
    apart. There is no size and no layout, and names/ may not declare a structure over it";

/// ps4-abi ABI-17: an argument accessed at a negative offset, as a record of its own kind. The accesses keep
/// their signed offsets, and there is no size and no hole: an extent from zero would be false.
fn below_pointer_record(nid: &str, arg: u64, fields: &[&Value]) -> Value {
    let mut accesses: Vec<Value> = fields
        .iter()
        .map(|f| {
            json!({
                "offset": f["offset"], "width": f["width"], "access": f["access"],
                "zero": f["zero"], "evidence": f["evidence"], "at": f["at"],
                "method": M_ACCESS, "task": TASK,
            })
        })
        .collect();
    accesses.sort_by_key(|a| {
        (
            a["offset"].as_i64(),
            a["access"].as_str().map(str::to_string),
            a["width"].as_u64(),
            a["at"].as_str().map(str::to_string),
        )
    });
    json!({
        "from": {"function_nid": nid, "arg": arg},
        "kind": "below_pointer",
        "accesses": accesses,
        "holes": [],
        "not_established": {"size": NE_BELOW, "fields_complete": NE_FIELDS},
    })
}

/// The longest array of scalars, in bytes of its one-line form, that [`render`] writes on one line.
pub const SHORT_ARRAY: usize = 100;

/// Sorted keys, two-space indent, one trailing newline, UTF-8, and a short array of scalars on one
/// line (ps4-abi ABI-96): `[null, null, null, null, null, null]` rather than eight lines. Everything else is
/// serde_json's pretty form. The same document twice gives the same bytes; that is what lets a
/// reviewer rerun this and diff.
pub fn render(doc: &Value) -> String {
    // serde_json's map is ordered by key unless `preserve_order` is enabled, and nothing in this
    // workspace enables it; abi-core/tests/render.rs holds that true.
    let mut text = String::new();
    render_into(&mut text, doc, 0);
    text.push('\n');
    text
}

fn render_into(out: &mut String, value: &Value, depth: usize) {
    let indent = |out: &mut String, depth: usize| {
        for _ in 0..depth {
            out.push_str("  ");
        }
    };
    match value {
        Value::Object(map) if !map.is_empty() => {
            out.push_str("{\n");
            for (i, (key, v)) in map.iter().enumerate() {
                if i > 0 {
                    out.push_str(",\n");
                }
                indent(out, depth + 1);
                out.push_str(&Value::String(key.clone()).to_string());
                out.push_str(": ");
                render_into(out, v, depth + 1);
            }
            out.push('\n');
            indent(out, depth);
            out.push('}');
        }
        Value::Array(items) if !items.is_empty() => {
            if items.iter().all(|v| !v.is_array() && !v.is_object()) {
                let one: Vec<String> = items.iter().map(Value::to_string).collect();
                let line = format!("[{}]", one.join(", "));
                if line.len() <= SHORT_ARRAY {
                    out.push_str(&line);
                    return;
                }
            }
            out.push_str("[\n");
            for (i, v) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(",\n");
                }
                indent(out, depth + 1);
                render_into(out, v, depth + 1);
            }
            out.push('\n');
            indent(out, depth);
            out.push(']');
        }
        // An empty object or array, and every scalar, as serde_json writes it.
        other => out.push_str(&other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(syscalls: Value, ints: Value) -> Value {
        json!({"syscalls": syscalls, "ints": ints})
    }

    fn sc(nr: u64, arity: Option<u64>, moved: bool) -> Value {
        json!({"nr": nr, "at": "0x10", "kernel_arity": arity,
               "carried": [{"register": "rdi", "arg": 0, "moved": moved}]})
    }

    fn verdict(floor: Option<u64>, report: &Value) -> Value {
        let mut record = json!({"not_established": {}});
        if let Some(f) = floor {
            record["arity"] = json!({"floor": {"value": f}});
        }
        syscall_facts(&mut record, report, true);
        wrapper_verdict(&mut record);
        record["wrapper"].clone()
    }

    #[test]
    fn a_passthrough_to_one_syscall_with_a_matching_floor_is_a_wrapper() {
        let w = verdict(
            Some(2),
            &report(json!([sc(188, Some(2), false)]), json!([])),
        );
        assert_eq!(true, w["value"]);
        assert_eq!(188, w["syscall"]);
        assert_eq!(json!([]), w["failing"]);
    }

    #[test]
    fn each_condition_fails_on_its_own_and_says_so() {
        let moved = verdict(Some(2), &report(json!([sc(188, Some(2), true)]), json!([])));
        assert_eq!(false, moved["passthrough"]);
        assert!(moved["failing"][0]
            .as_str()
            .unwrap()
            .contains("moves an argument"));

        let marshals = verdict(
            Some(2),
            &report(
                json!([sc(188, Some(2), false)]),
                json!([{"evidence": [{"kind": "moved_before_call"}]}]),
            ),
        );
        assert_eq!(false, marshals["passthrough"]);

        let two = verdict(
            Some(0),
            &report(
                json!([sc(20, Some(0), false), sc(4, Some(3), false)]),
                json!([]),
            ),
        );
        assert_eq!(false, two["one_syscall"]);
        assert_eq!(Value::Null, two["syscall"]);

        let mismatch = verdict(
            Some(1),
            &report(json!([sc(362, Some(0), false)]), json!([])),
        );
        assert_eq!(false, mismatch["floor_equals_arity"]);
        assert!(mismatch["failing"][0]
            .as_str()
            .unwrap()
            .contains("the floor is 1"));

        let silent = verdict(None, &report(json!([sc(20, Some(0), false)]), json!([])));
        assert!(silent["failing"][0]
            .as_str()
            .unwrap()
            .contains("silence is not agreement"));

        let vendor = verdict(Some(2), &report(json!([sc(601, None, false)]), json!([])));
        assert!(vendor["failing"][0]
            .as_str()
            .unwrap()
            .contains("no row of syscalls.master"));
        for w in [moved, marshals, two, mismatch, silent, vendor] {
            assert_eq!(false, w["value"]);
        }
    }

    #[test]
    fn without_the_table_syscalls_are_facts_and_there_is_no_verdict() {
        let mut record = json!({"not_established": {}});
        syscall_facts(
            &mut record,
            &report(json!([sc(188, None, false)]), json!([])),
            false,
        );
        assert_eq!(188, record["syscalls"][0]["nr"]);
        assert!(record.get("wrapper").is_none());
    }

    #[test]
    fn a_pointer_accessed_below_itself_is_a_record_of_its_own_kind() {
        let report = json!({"fields": [
            {"arg": 1, "offset": -8, "width": 8, "access": "write", "zero": false,
             "evidence": "observed", "at": "0x496"},
            {"arg": 2, "offset": 0, "width": 4, "access": "write", "zero": false,
             "evidence": "observed", "at": "0x4a0"}],
            "written_extents": [{"arg": 2, "bytes": 4}]});
        let layouts: BTreeMap<String, Value> =
            structure_records("bSDxEpGzmUE", "libkernel", &report)
                .into_iter()
                .collect();
        let below = &layouts["libkernel:bSDxEpGzmUE:arg1"];
        assert_eq!(below["kind"], "below_pointer");
        assert_eq!(below["accesses"][0]["offset"], -8);
        assert!(below.get("write_extent").is_none(), "no extent from zero");
        assert!(below.get("access_extent").is_none(), "no extent from zero");
        // The control: the argument accessed at zero is an ordinary record, with its extents.
        let plain = &layouts["libkernel:bSDxEpGzmUE:arg2"];
        assert!(plain.get("kind").is_none());
        assert_eq!(plain["write_extent"]["bytes"], 4);
        assert_eq!(plain["access_extent"]["bytes"], 4);
    }

    /// ps4-abi ABI-151: a read past what the call wrote extends the access extent and not the write extent.
    #[test]
    fn a_read_past_the_writes_extends_the_access_extent_only() {
        let report = json!({"fields": [
            {"arg": 0, "offset": 0, "width": 8, "access": "write", "zero": false,
             "evidence": "observed", "at": "0x10"},
            {"arg": 0, "offset": 8, "width": 8, "access": "read", "zero": null,
             "evidence": "observed", "at": "0x14"},
            {"arg": 1, "offset": 40, "width": 8, "access": "read", "zero": null,
             "evidence": "observed", "at": "0x18"}],
            "written_extents": [{"arg": 0, "bytes": 8}]});
        let layouts: BTreeMap<String, Value> =
            structure_records("x", "lib", &report).into_iter().collect();
        let both = &layouts["lib:x:arg0"];
        assert_eq!(both["write_extent"]["bytes"], 8);
        assert_eq!(both["access_extent"]["bytes"], 16);
        let read = &layouts["lib:x:arg1"];
        assert!(read.get("write_extent").is_none(), "nothing was written");
        assert_eq!(read["access_extent"]["bytes"], 48);
    }

    /// A site whose caller left `address` and `zero` at each position, each written by its own code
    /// at `bits`.
    fn passing(address: [bool; 6], zero: [bool; 6], bits: u8) -> crate::ceilings::Site {
        use atlas_probe::trace::RegWriter;
        let mut s = at("n", 0x120, [Some((3, 3)), Some((3, 3))]);
        s.detail = Some(crate::ceilings::Detail {
            writers: [Some(RegWriter::Instruction {
                at: 0x110,
                bits,
                source_bits: None,
            }); 6],
            buffers: Vec::new(),
            result: None,
            address,
            zero,
        });
        s
    }

    /// ps4-abi ABI-43: a wrapper and its callee take the same arguments, so the wrapper's ceiling from its
    /// callers and the callee's floor from its own run make an exact arity for both, each marked
    /// with where it came from. The control: a floor above the ceiling moves nothing and is named.
    #[test]
    fn a_wrapper_and_its_callee_share_their_floor_and_ceiling() {
        let pair = |ceiling: u64, floor: u64| {
            let mut functions = Map::new();
            functions.insert(
                "W".into(),
                json!({"errno_wrapper": {"callee_nid": "C"}, "not_established": {"arity": "x"},
                       "arity": {"ceiling": {"value": ceiling, "callers": ["a:fn_1:0x2"], "source": "callers"}}}),
            );
            functions.insert(
                "C".into(),
                json!({"not_established": {"ceiling": "x"},
                       "arity": {"floor": {"value": floor, "source": "the callee itself"}}}),
            );
            apply_wrappers(&mut functions);
            functions
        };
        let f = pair(1, 1);
        for nid in ["W", "C"] {
            assert_eq!(f[nid]["arity"]["floor"]["value"], 1, "{nid}");
            assert_eq!(f[nid]["arity"]["ceiling"]["value"], 1, "{nid}");
        }
        assert!(f["W"]["arity"]["floor"]["via"]
            .as_str()
            .is_some_and(|v| v.contains("C")));
        assert!(f["C"]["arity"]["ceiling"]["via"]
            .as_str()
            .is_some_and(|v| v.contains("W")));
        assert_eq!(f["W"]["arity"]["floor"]["source"], "the callee itself");
        assert!(f["W"]["not_established"].get("arity").is_none());
        let f = pair(1, 2);
        assert!(f["W"]["arity"].get("floor").is_none());
        assert!(f["C"]["arity"].get("ceiling").is_none());
        assert!(f["W"]["not_established"]["errno_wrapper"]
            .as_str()
            .is_some_and(|s| s.contains("contradiction")));
    }

    /// ps4-abi ABI-71: a forwarder shares with its callee as a wrapper does, and their classes too, each
    /// marked `via` the forwarder. The controls: a class the forwarder has of its own is kept, not
    /// replaced; and a floor above the ceiling moves neither arity nor class.
    #[test]
    fn a_forwarder_and_its_callee_share_floor_ceiling_and_classes() {
        let class = |position: u64, class: &str| json!({"position": position, "class": class, "method": "a run", "task": "ABI-1"});
        let pair = |ceiling: u64, floor: u64| {
            let mut functions = Map::new();
            functions.insert(
                "W".into(),
                json!({"forwarder": {"callee_nid": "C", "shape": "call-ud2"},
                       "not_established": {"arity": "x"},
                       "classes": [class(1, "int")],
                       "arity": {"ceiling": {"value": ceiling, "callers": ["a:fn_1:0x2"], "source": "callers"}}}),
            );
            functions.insert(
                "C".into(),
                json!({"not_established": {"ceiling": "x"},
                       "classes": [class(0, "pointer"), class(1, "pointer")],
                       "arity": {"floor": {"value": floor, "source": "the callee itself"}}}),
            );
            apply_wrappers(&mut functions);
            functions
        };
        let f = pair(2, 2);
        for nid in ["W", "C"] {
            assert_eq!(f[nid]["arity"]["floor"]["value"], 2, "{nid}");
            assert_eq!(f[nid]["arity"]["ceiling"]["value"], 2, "{nid}");
        }
        assert!(f["W"]["arity"]["floor"]["via"]
            .as_str()
            .is_some_and(|v| v.starts_with("forwarder:") && v.contains("C")));
        assert_eq!(f["W"]["arity"]["floor"]["task"], "ABI-71");
        let w = f["W"]["classes"].as_array().expect("classes");
        assert_eq!(w.len(), 2);
        assert_eq!(
            (&w[0]["position"], &w[0]["class"]),
            (&json!(0), &json!("pointer"))
        );
        assert!(w[0]["via"]
            .as_str()
            .is_some_and(|v| v.starts_with("forwarder:")));
        assert_eq!((&w[1]["class"], w[1].get("via")), (&json!("int"), None));
        assert_eq!(f["C"]["classes"].as_array().map(Vec::len), Some(2));
        let f = pair(1, 2);
        assert!(f["W"]["arity"].get("floor").is_none());
        assert_eq!(f["W"]["classes"].as_array().map(Vec::len), Some(1));
        assert!(f["W"]["not_established"]["forwarder"]
            .as_str()
            .is_some_and(|s| s.contains("contradiction")));
    }

    /// ps4-abi ABI-31: a variadic function's reads above the return address give no stack floor; the same
    /// reads in a function that is not variadic do, which is the control.
    #[test]
    fn a_variadic_functions_stack_reads_are_not_a_floor() {
        let report = json!({"stack_args": [{"slot": 0, "offset": 8, "bits": 64},
                                             {"slot": 2, "offset": 24, "bits": 64}]});
        for (variadic, floor) in [(true, None), (false, Some(3))] {
            let mut record = Map::new();
            record.insert("variadic".into(), json!({"value": variadic}));
            let mut ne = Map::new();
            stack_floor(&mut record, &mut ne, &report, 0x10);
            assert_eq!(
                floor,
                record
                    .get("stack_arity")
                    .and_then(|s| s["floor"]["value"].as_u64())
            );
            assert_eq!(variadic, ne.contains_key("stack_arity"));
        }
    }

    /// ps4-abi ABI-41: an address is a pointer, a non-zero value written narrower than 64 bits an integer,
    /// and zero nothing. Only positions below the floor count.
    #[test]
    fn callers_show_a_pointer_an_integer_and_nothing_for_zero() {
        let mut record = json!({"arity": {"floor": {"value": 3}}, "not_established": {}});
        let site = passing(
            [true, false, false, false, false, false],
            [false, false, true, false, false, false],
            32,
        );
        apply_caller_classes(&mut record, &[&site], &corpus());
        let classes = record["caller_classes"].as_array().expect("classes");
        assert_eq!(2, classes.len(), "{classes:?}");
        assert_eq!(
            (0, "pointer"),
            (
                classes[0]["position"].as_u64().unwrap(),
                classes[0]["class"].as_str().unwrap()
            )
        );
        assert_eq!(
            (1, "int"),
            (
                classes[1]["position"].as_u64().unwrap(),
                classes[1]["class"].as_str().unwrap()
            )
        );
        // Position 3 and above are not arguments the floor established: nothing there counts.
        assert!(classes.iter().all(|c| c["position"].as_u64() < Some(3)));
        // A 64-bit write that is not an address decides nothing.
        let mut wide = json!({"arity": {"floor": {"value": 2}}, "not_established": {}});
        let site = passing([false; 6], [false; 6], 64);
        apply_caller_classes(&mut wide, &[&site], &corpus());
        assert!(wide.get("caller_classes").is_none());
    }

    /// The control: two callers disagreeing at one position give no class, and say why.
    #[test]
    fn callers_that_disagree_give_no_class() {
        let mut record = json!({"arity": {"floor": {"value": 1}}, "not_established": {}});
        let pointer = passing([true, false, false, false, false, false], [false; 6], 64);
        let int = passing([false; 6], [false; 6], 32);
        apply_caller_classes(&mut record, &[&pointer, &int], &corpus());
        assert!(record.get("caller_classes").is_none());
        assert!(record["not_established"]["caller_classes"]
            .as_str()
            .is_some_and(|s| s.contains("position 0")));
    }

    /// ps4-abi ABI-100: a caller class that contradicts the class a use in the callee showed is kept, marked
    /// with the callee's, and said in not_established. The control: agreeing classes say nothing.
    #[test]
    fn a_caller_class_against_the_callees_is_recorded() {
        let site = passing([true, false, false, false, false, false], [false; 6], 64);
        for (own, disagrees) in [("int", true), ("pointer", false)] {
            let mut record = json!({"arity": {"floor": {"value": 1}}, "not_established": {},
                                    "classes": [{"position": 0, "class": own}]});
            apply_caller_classes(&mut record, &[&site], &corpus());
            let c = &record["caller_classes"][0];
            assert_eq!("pointer", c["class"]);
            assert_eq!(disagrees, c.get("callee_class").is_some(), "{record:#}");
            assert_eq!(
                disagrees,
                record["not_established"]["class_disagreement"]
                    .as_str()
                    .is_some_and(|s| s.contains("position 0") && s.contains("int")),
                "{record:#}"
            );
        }
    }

    /// ps4-abi ABI-111: the disagreement is one sentence per position, with no run of spaces a lost line
    /// continuation leaves. The control: the text as it read before, which the same check refuses.
    #[test]
    fn a_class_disagreement_reads_as_one_sentence() {
        let site = passing([true, false, false, false, false, false], [false; 6], 64);
        let mut record = json!({"arity": {"floor": {"value": 1}}, "not_established": {},
                                "classes": [{"position": 0, "class": "int"}]});
        apply_caller_classes(&mut record, &[&site], &corpus());
        let text = record["not_established"]["class_disagreement"]
            .as_str()
            .expect("a disagreement");
        let reads = |s: &str| {
            s.ends_with(
                "position 0: a use in the function showed int, and 1 call site(s) passed an address",
            ) && !s.contains("  ")
        };
        assert!(reads(text), "{text}");
        let before = text.replace("passed an address", "passed                  an address");
        assert!(!reads(&before), "control: {before}");
    }

    /// ps4-abi ABI-100: caller classes read the floor as it stands when they run, so the ingest runs them
    /// after the wrappers raised it. A wrapper whose floor its callee raised to 2 gets a class at
    /// position 1; the control, the floor of 1 it had before, gets none there.
    #[test]
    fn caller_classes_read_the_floor_a_wrapper_raised() {
        let mut s = passing([false, true, false, false, false, false], [false; 6], 64);
        s.nid = "W".into();
        let run = |raised: bool| {
            let mut functions = Map::new();
            functions.insert(
                "W".into(),
                json!({"errno_wrapper": {"callee_nid": "C"}, "not_established": {},
                       "arity": {"floor": {"value": 1, "source": "own"}}}),
            );
            functions.insert(
                "C".into(),
                json!({"not_established": {},
                       "arity": {"floor": {"value": 2, "source": "the callee itself"}}}),
            );
            if raised {
                apply_wrappers(&mut functions);
            }
            apply_all_caller_classes(&mut functions, std::slice::from_ref(&s), &corpus());
            functions["W"].clone()
        };
        assert_eq!(1, run(true)["caller_classes"][0]["position"]);
        assert!(run(false).get("caller_classes").is_none());
    }

    /// ps4-abi ABI-100: the wrapper verdict reads the floor it is given, so the ingest gives it the final
    /// one. A floor the paths raised to the syscall's arity makes a wrapper; the control, the
    /// ordinary run's lower floor, does not.
    #[test]
    fn the_wrapper_verdict_reads_the_final_floor() {
        let report = report(json!([sc(188, Some(2), false)]), json!([]));
        let mut record = json!({"not_established": {}, "arity": {"floor": {"value": 1}}});
        syscall_facts(&mut record, &report, true);
        let mut raised = record.clone();
        raised["arity"]["floor"]["value"] = json!(2);
        wrapper_verdict(&mut record);
        wrapper_verdict(&mut raised);
        assert_eq!(false, record["wrapper"]["value"]);
        assert_eq!(true, raised["wrapper"]["value"]);
    }

    /// ps4-abi ABI-100: a path's kernel table keeps the ordinary run's own floor where it is higher, and
    /// only the arguments the table counted at or above it. The control: a lower ordinary floor
    /// leaves the path's table as it was.
    #[test]
    fn a_paths_kernel_table_keeps_the_functions_own_floor() {
        let table = json!({"own_floor": 1, "syscalls": [{"nr": 136, "arguments": [1, 2, 3]},
                                                         {"nr": 4, "arguments": [1]}]});
        let kept = keep_own_floor(table.clone(), 2).expect("the table still raised the floor");
        assert_eq!(2, kept["own_floor"]);
        assert_eq!(json!([{"nr": 136, "arguments": [2, 3]}]), kept["syscalls"]);
        assert_eq!(Some(table.clone()), keep_own_floor(table.clone(), 1));
        assert_eq!(Some(table.clone()), keep_own_floor(table.clone(), 0));
        // Own code reaching every argument the table counted leaves it nothing to explain.
        assert_eq!(None, keep_own_floor(table, 4));
    }

    fn corpus() -> crate::ceilings::Corpus {
        crate::ceilings::Corpus {
            images: Vec::new(),
            root: std::path::PathBuf::new(),
            name: "a test corpus".into(),
            progress: false,
            cache: None,
        }
    }

    fn at(nid: &str, at: u64, modes: [Option<(usize, usize)>; 2]) -> crate::ceilings::Site {
        crate::ceilings::Site {
            nid: nid.into(),
            image: "a.sprx".into(),
            image_sha256: "0".repeat(64),
            function: 0x100,
            at,
            modes,
            float_modes: [None; 2],
            stack_modes: [None; 2],
            first_call: false,
            planted: None,
            detail: None,
            shared: Vec::new(),
            neighbours: None,
            constants: Vec::new(),
        }
    }

    fn functions(floor: Option<u64>) -> Map<String, Value> {
        let mut record = json!({"not_established": {"ceiling": "none yet"},
                                "assumptions": {"ceiling_from_first_call": null}});
        if let Some(f) = floor {
            record["arity"] = json!({"floor": {"value": f}});
        }
        let mut m = Map::new();
        m.insert("N".into(), record);
        m
    }

    #[test]
    fn the_ceiling_is_the_lowest_counted_site_and_names_the_sites_that_gave_it() {
        let mut f = functions(Some(2));
        let sites = [
            at("N", 0x10, [Some((2, 2)), Some((2, 2))]),
            at("N", 0x20, [Some((3, 1)), Some((3, 1))]),
            at("N", 0x30, [Some((1, 1)), Some((4, 1))]), // modes disagree: not counted
        ];
        apply_ceilings(&mut f, &sites, &corpus());
        let r = &f["N"];
        assert_eq!(2, r["arity"]["ceiling"]["value"]);
        assert_eq!(
            json!(["a.sprx:fn_100:0x10"]),
            r["arity"]["ceiling"]["callers"]
        );
        assert_eq!(3, r["callers"].as_array().unwrap().len());
        assert_eq!(false, r["callers"][2]["accepted"]);
        assert!(r["not_established"].get("ceiling").is_none());
        assert_eq!(false, r["assumptions"]["ceiling_from_first_call"]);
    }

    #[test]
    fn a_ceiling_below_the_floor_is_reported_and_not_recorded() {
        let mut f = functions(Some(3));
        apply_ceilings(
            &mut f,
            &[at("N", 0x10, [Some((2, 2)), Some((2, 2))])],
            &corpus(),
        );
        assert!(f["N"]["arity"].get("ceiling").is_none());
        assert!(f["N"]["not_established"]["ceiling"]
            .as_str()
            .unwrap()
            .contains("contradiction"));
    }

    #[test]
    fn a_bound_of_six_is_no_ceiling() {
        let mut f = functions(Some(1));
        let mut s = at("N", 0x10, [Some((6, 1)), None]);
        s.first_call = true;
        apply_ceilings(&mut f, &[s], &corpus());
        assert!(f["N"]["arity"].get("ceiling").is_none());
        assert!(f["N"]["not_established"]["ceiling"]
            .as_str()
            .unwrap()
            .contains("below 6"));
    }
}

#[cfg(test)]
mod kernel_table_tests {
    use super::*;

    /// A run's report: a floor of `floor`, argument 0 used by the function's own code when `own`,
    /// and every argument below `floor` counted at syscall `nr` by the table.
    fn run(floor: u64, own: bool, nr: u64) -> Value {
        let ints: Vec<Value> = (0..floor)
            .map(|i| {
                let mut evidence =
                    vec![json!({"kind": "passed_to_syscall", "nr": nr, "position": i})];
                if own && i == 0 {
                    evidence.push(json!({"kind": "dereferenced", "offset": 0, "width": 8}));
                }
                json!({"index": i, "observed": own && i == 0, "evidence": evidence})
            })
            .collect();
        json!({"arity": {"kind": "at_least", "value": floor}, "ints": ints,
               "syscalls": [{"nr": nr, "kernel_arity": floor}]})
    }

    /// FreeBSD 11's rows for the numbers below: 136 is mkdir; 538 is bindat, which Sony reused
    /// for an event-flag call (ps4-abi ABI-7).
    fn table() -> KernelTable {
        let text = "136\tAUE_MKDIR\tSTD\t{ int mkdir(char *path, int mode); }\n\
                    538\tAUE_BINDAT\tSTD\t{ int bindat(int fd, int s, caddr_t name, int namelen); }\n";
        let rows = atlas_external::freebsd::parse(text);
        KernelTable {
            arity: atlas_external::freebsd::kernel_arity(&rows),
            rows,
            ..KernelTable::default()
        }
    }

    fn record(floor: u64, own: bool, nr: u64) -> Value {
        let report = run(floor, own, nr);
        let mut floor = json!({ "value": floor });
        if let Some(t) = kernel_table_fact(&report) {
            floor["kernel_table"] = t;
        }
        json!({"arity": {"floor": floor}, "syscalls": [{"nr": nr}]})
    }

    #[test]
    fn a_floor_only_the_table_gives_records_the_syscall_and_the_own_floor() {
        let t = kernel_table_fact(&run(2, false, 136)).expect("raised by the table");
        assert_eq!(Value::Null, t["own_floor"]);
        assert_eq!(136, t["syscalls"][0]["nr"]);
        assert_eq!(json!([0, 1]), t["syscalls"][0]["arguments"]);
        // Own code reaching argument 0 leaves only argument 1 to the table.
        let t = kernel_table_fact(&run(2, true, 136)).expect("raised by the table");
        assert_eq!(1, t["own_floor"]);
        assert_eq!(json!([1]), t["syscalls"][0]["arguments"]);
    }

    /// The control: a floor the function's own code gives whole owes the table nothing.
    #[test]
    fn a_floor_the_functions_own_code_gives_has_no_kernel_table() {
        assert_eq!(None, kernel_table_fact(&run(1, true, 136)));
    }

    /// ps4-abi ABI-89 AC2: a planted Sony-reused number, 538, has no export named for FreeBSD's row, so the
    /// floor it raised stays uncorroborated. The control, 136, has `mkdir` issuing it and nothing
    /// else, and is corroborated.
    #[test]
    fn a_reused_number_is_uncorroborated_and_an_export_named_for_the_row_corroborates() {
        let mut functions = Map::new();
        functions.insert("reused".into(), record(2, false, 538));
        functions.insert("wrapper".into(), record(2, false, 136));
        let mkdir = atlas_image::sce::nid("mkdir");
        functions.insert(mkdir.clone(), json!({"syscalls": [{"nr": 136}]}));
        corroborate_kernel_floors(&mut functions, &table());

        let reused = &functions["reused"]["arity"]["floor"];
        let s = &reused["kernel_table"]["syscalls"][0];
        assert_eq!("bindat", s["freebsd_name"]);
        assert_eq!(Value::Null, s["corroborated_by"]);
        assert_eq!(Some(0), corroborated_floor(reused));

        let wrapper = &functions["wrapper"]["arity"]["floor"];
        assert_eq!(
            json!(mkdir),
            wrapper["kernel_table"]["syscalls"][0]["corroborated_by"]
        );
        assert_eq!(Some(2), corroborated_floor(wrapper));
    }

    /// A record with no floor, or a floor the table did not raise, is left as it was.
    #[test]
    fn corroboration_touches_only_a_floor_the_table_raised() {
        let mut functions = Map::new();
        functions.insert("none".into(), json!({"syscalls": [{"nr": 136}]}));
        functions.insert("own".into(), json!({"arity": {"floor": {"value": 1}}}));
        let before = functions.clone();
        corroborate_kernel_floors(&mut functions, &table());
        assert_eq!(before, functions);
    }

    /// The control on the export: `mkdir` issuing a second number is not a stub for 136.
    #[test]
    fn an_export_named_for_the_row_that_issues_another_number_too_does_not_corroborate() {
        let mut functions = Map::new();
        functions.insert("wrapper".into(), record(2, false, 136));
        functions.insert(
            atlas_image::sce::nid("mkdir"),
            json!({"syscalls": [{"nr": 136}], "stub_calls": {"calls": [{"nr": 4}]}}),
        );
        corroborate_kernel_floors(&mut functions, &table());
        let floor = &functions["wrapper"]["arity"]["floor"];
        assert_eq!(
            Value::Null,
            floor["kernel_table"]["syscalls"][0]["corroborated_by"]
        );
        assert_eq!(Some(0), corroborated_floor(floor));
    }
}

#[cfg(test)]
mod through_memory_tests {
    use super::*;

    fn stored(position: u64) -> Value {
        json!({"kind": "stored_and_passed", "store_at": "0x10", "offset": 8 * position,
               "position": 0, "bits": 64, "to": {"syscall": 240, "at": "0x20"}})
    }

    /// Argument 0 used in a register when `register`, and arguments 1 and 2 only through memory.
    fn run(register: bool) -> Value {
        let mut first = vec![stored(0)];
        if register {
            first.push(json!({"kind": "dereferenced", "offset": 0, "width": 8}));
        }
        json!({"arity": {"kind": "at_least", "value": 3}, "ints": [
            {"index": 0, "observed": true, "evidence": first},
            {"index": 1, "observed": true, "evidence": [stored(1)]},
            {"index": 2, "observed": true, "evidence": [stored(2)]},
        ]})
    }

    #[test]
    fn the_part_of_a_floor_only_memory_gave_is_recorded_apart() {
        let t = through_memory_fact(&run(true), 0).expect("raised through memory");
        assert_eq!(1, t["register_floor"]);
        let args: Vec<u64> = t["arguments"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a["argument"].as_u64().unwrap())
            .collect();
        assert_eq!(vec![1, 2], args);
        assert_eq!(240, t["arguments"][0]["uses"][0]["to"]["syscall"]);
        assert_eq!(8, t["arguments"][0]["uses"][0]["offset"]);
        // Without the use in a register, argument 0 is owed to memory too.
        let t = through_memory_fact(&run(false), 0).expect("raised through memory");
        assert_eq!(0, t["register_floor"]);
        assert_eq!(3, t["arguments"].as_array().unwrap().len());
    }

    /// The controls: a floor another run's registers already give, and a run with no use through
    /// memory, owe memory nothing.
    #[test]
    fn a_floor_the_registers_give_has_no_through_memory() {
        assert_eq!(None, through_memory_fact(&run(true), 3));
        let plain = json!({"ints": [{"index": 0, "observed": true,
            "evidence": [{"kind": "dereferenced", "offset": 0, "width": 8}]}]});
        assert_eq!(None, through_memory_fact(&plain, 0));
    }
}
