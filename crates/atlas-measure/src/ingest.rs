// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! One module in, `measured/<platform>/<lib>/` out (its kinds' files, decision-26), deterministically. ps4-abi ABI-1, ported in ps4-abi ABI-13.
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

// The format's names and spellings, which the validator holds a file to (decision-8).
use atlas_format::schema::{self, direction_name};

// The parts of this module, each in a file of its own.
mod caller_sdk;
mod callers;
mod constants;
mod derived;
mod field_flow;
mod flow;
mod gates;
mod ioctl;
mod objects;
mod paths;
mod record;
mod returned;
mod returns;
mod stack;
mod structures;
mod syscalls;
mod uses;
mod values;
pub use atlas_format::render::{render, SHORT_ARRAY};
pub(crate) use caller_sdk::*;
pub use callers::*;
pub(crate) use constants::*;
use derived::*;
use field_flow::*;
use flow::*;
use gates::*;
use ioctl::*;
use paths::*;
pub use record::*;
use returns::*;
use stack::*;
pub use structures::*;
use syscalls::*;
use uses::*;
use values::*;

// The digests of the measuring code, each kind's (decision-26).
pub use crate::digests::*;

/// `doc`, of `family`, as its kinds' files rendered, each at this build's digest of its kind.
pub fn files(
    doc: &Value,
    family: atlas_format::layout::Family,
) -> Result<BTreeMap<String, String>, IngestError> {
    atlas_format::layout::rendered(doc, family, &|k| kind_digest(family, k)).map_err(IngestError)
}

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
use atlas_format::conventions::{address, corroborated_floor};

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
    /// The platform the image is measured for, where the store files it (`<store>/<platform>/…`):
    /// an image laid out for the other is refused (ATL-66.3). `None`: the platform it is laid out
    /// for.
    pub platform: Option<sce::Platform>,
}

impl Options {
    /// Every other image, with its role, in the order given: the variants, then the system images.
    fn others(&self) -> Vec<(&Path, atlas_format::images::Role)> {
        use atlas_format::images::Role;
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
fn other_image_flag(role: atlas_format::images::Role) -> &'static str {
    match role {
        atlas_format::images::Role::Variant => "--other-image",
        atlas_format::images::Role::System => "--system-image",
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
            sha256: atlas_shared::sha256(text.as_bytes()),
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

/// Measure every function `options.library` exports from the image at `path`.
pub fn ingest(path: &Path, options: &Options) -> Result<Value, IngestError> {
    let bytes =
        std::fs::read(path).or_else(|e| fail(format!("reading {}: {e}", path.display())))?;
    let elf = atlas_image::sce::unwrap_self(bytes.clone())
        .or_else(|e| fail(format!("{}: {e}", path.display())))?;
    let image = SceImage::parse(&elf).or_else(|e| fail(format!("{}: {e}", path.display())))?;
    // ATL-66.3: each platform's image is measured with its own loader (ps4-abi decision-29 §6b); one
    // filed under the other platform (the 7.00 dump's store.prx, a PS4 image) is refused, never
    // measured as that platform's.
    if let Some(filed) = options.platform.filter(|p| *p != image.platform) {
        return fail(format!(
            "{}: laid out for {}, measured here as {}'s: not measured with {}'s loader \
             (ps4-abi decision-29 §6b)",
            path.display(),
            image.platform.name(),
            filed.name(),
            filed.name()
        ));
    }
    // decision-20: PS5 carries no syscall table until its dump shows its FreeBSD base, so none is
    // passed to the probe for it, and what the table would give is recorded as not established.
    if image.platform != sce::Platform::Ps4 && options.kernel_table.is_some() {
        return fail(format!(
            "{}: a {} image is measured with no kernel syscall table: FreeBSD's is PS4's \
             (decision-20)",
            path.display(),
            image.platform.name()
        ));
    }
    let module_name = match (&options.module, &image.module) {
        (Some(m), _) | (None, Some(m)) => m.clone(),
        (None, None) => return fail(format!("{}: no DT_SCE_MODULE_INFO", path.display())),
    };
    if !image.libraries.contains(&options.library) {
        if let Some(doc) = measured_elsewhere(path, &bytes, &module_name, options, image.platform)?
        {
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
    let (firmware, source_path) = provenance(path, options, &mut pins)?;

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

    let module = Module::parse_with(&elf, &image.load_spec())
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
    // atl-107.79: a run of an export ends before it reads a word only the loader knows, so no fact
    // rests on what the file has there. The caller sweep keeps its own rule: it runs on, and leaves
    // out the sites of a run that read one (ps4-abi ABI-95).
    let own_config = ProbeConfig {
        stop_at_unapplied: true,
        ..config.clone()
    };

    let callees = Callees::of(&elf, &image, &options.library);
    let image_name = options.image_name.clone().unwrap_or_else(|| {
        path.file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    });
    let image_sha = atlas_shared::sha256(&bytes);
    // ps4-abi ABI-160: the constants each export's own run passed to another export of this image.
    let mut constants: Vec<ConstantSite> = Vec::new();
    let reader = SdkReader::of(&elf, &image);
    let mut functions = Map::new();
    let mut structures = Map::new();
    // One sandbox for the whole module, reset between runs (ps4-abi ABI-21).
    let mut prober = Prober::new(&module);
    let measuring = Measuring {
        module: &module,
        image: &image,
        reader: &reader,
        callees: &callees,
        config: &own_config,
        library: &options.library,
        kernel_table: options.kernel_table.is_some(),
        import_return,
        image_name: &image_name,
        image_sha: &image_sha,
    };
    for export in targets {
        let record = measure_export(
            &measuring,
            &mut prober,
            export,
            &mut constants,
            &mut structures,
        )?;
        functions.insert(export.nid.clone(), record);
    }
    // ps4-abi ABI-89: before a wrapper takes its callee's floor, so the floor it takes is already named.
    if let Some(table) = &options.kernel_table {
        corroborate_kernel_floors(&mut functions, table);
    }

    let mut caller_relocations = None;
    let mut swept = None;
    // ps4-abi decision-31: the callers of a platform's module are images of that platform, mapped
    // with its loader; one laid out for the other is refused by the sweep, never run.
    let callers = options.callers.as_ref().map(|c| crate::ceilings::Corpus {
        platform: image.platform,
        ..c.clone()
    });
    if let Some(corpus) = &callers {
        let (record, declared) = sweep_callers(
            corpus,
            &options.library,
            &config,
            Measured {
                functions: &mut functions,
                structures: &mut structures,
                constants: &mut constants,
                pins: &mut pins,
            },
        );
        caller_relocations = Some(record);
        swept = Some((declared, corpus));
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
    let mut doc = json!({
        "schema": schema::MEASURED,
        "library": options.library,
        "module": module_name,
        "image": {
            "name": image_name,
            "source_path": source_path,
            "sha256": atlas_shared::sha256(&bytes),
            "firmware": firmware,
        },
        "tools": [
            {
                "name": "orbatlas",
                "revision": format!(
                    "sha256:{}",
                    atlas_format::layout::combined(&digests(atlas_format::layout::Family::Library))
                ),
                "report_schema": atlas_probe::report::SCHEMA,
                "note": "every number in this file: atlas-probe runs each function, atlas-image \
                         reads the SCE tables for the exports and their addresses, atlas-measure \
                         loops, aggregates and writes. Each file records the digest of the sources \
                         that make its kind of fact and of the files it reads \
                         (crates/atlas-measure/build.rs), not of a git tree; the revision is its \
                         files' digests together",
            },
            {
                "name": "x86jit",
                "revision": atlas_probe::report::X86JIT_REVISION,
                "note": "the executor atlas-probe runs every function in",
            },
        ],
        "pins": pins,
        "reproduce": reproduce(options, import_return, image.platform),
        "functions": functions,
        "structures": structures,
    });
    // ps4-abi decision-29 §6b: absent means PS4, so a PS4 file keeps its bytes.
    if image.platform != sce::Platform::Ps4 {
        doc["image"]["platform"] = json!(image.platform.name());
    }
    if let Some(record) = loader_words_record(&module) {
        doc["image"]["loader_words"] = record;
    }
    if let Some(record) = caller_relocations {
        doc["caller_relocations"] = record;
    }
    // ps4-abi ABI-152: the image's global state, read out of its instruction stream.
    if let Some(record) = crate::globals::record(&elf, &module, &image) {
        doc["globals"] = record;
    }
    // ATL-59.24: the data objects it exports, with their sizes.
    if let Some(record) = objects::objects_record(&image, &options.library) {
        doc["objects"] = record;
    }
    // ATL-88 stage 2: the kernel interfaces the image uses, its stubs, stub calls and import sites.
    doc["kernel"] = crate::kernel::record(&elf, &module, &image, &image_name, &image_sha)
        .or_else(|e| fail(format!("{}: {e}", path.display())))?;
    // decision-18: what an export hands out, laid out from the globals scan.
    returned::return_layouts(&mut doc);
    compare_others(&mut doc, path, options, image.platform)?;
    Ok(doc)
}

/// The image's firmware and console path, and what they and the kernel's table come from, into
/// `pins`.
fn provenance(
    path: &Path,
    options: &Options,
    pins: &mut Vec<Value>,
) -> Result<(String, String), IngestError> {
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
    Ok((firmware, source_path))
}

/// ps4-abi ABI-149: each other image of the library, and this one, from the callee alone,
/// compared, into `doc`.
fn compare_others(
    doc: &mut Value,
    path: &Path,
    options: &Options,
    platform: sce::Platform,
) -> Result<(), IngestError> {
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
                    platform: Some(platform),
                    ..Options::default()
                },
            )
        };
        let here = callee_only(path, options.source_path.clone())?;
        for (other, role) in &others {
            let there = callee_only(other, None)?;
            crate::images::record(doc, &here, &there, *role).or_else(fail)?;
        }
        name_others(doc, &others);
    }
    Ok(())
}

/// What measuring each export of one image reads beside the export.
struct Measuring<'a> {
    module: &'a Module,
    image: &'a SceImage,
    reader: &'a SdkReader,
    callees: &'a Callees,
    config: &'a ProbeConfig,
    library: &'a str,
    /// Whether the kernel's arities were passed.
    kernel_table: bool,
    import_return: &'a str,
    image_name: &'a str,
    image_sha: &'a str,
}

/// The record of `export`, run by `prober`: the constants its run passed to another export into
/// `constants`, and the layouts reached through its arguments into `structures`.
fn measure_export(
    m: &Measuring,
    prober: &mut Prober,
    export: &sce::Export,
    constants: &mut Vec<ConstantSite>,
    structures: &mut Map<String, Value>,
) -> Result<Value, IngestError> {
    let first = prober
        .probe(export.address, m.config)
        .or_else(|e| fail(format!("{} at {:#x}: {e}", export.nid, export.address)))?;
    // ps4-abi ABI-112: a function whose run reaches an SDK gate is measured on the newest arm, the one
    // the headers declare (ps4-abi decision-29 §3), and each arm is run apart.
    let found = m.reader.read(m.module, export);
    let gated_config;
    let (sig, base) = if found.is_empty() {
        (first, m.config)
    } else {
        let newest = *crate::gates::arms(&thresholds(&found))
            .last()
            .unwrap_or(&(None, None));
        gated_config = m.reader.planting(m.config, crate::gates::planted(newest));
        let sig = prober
            .probe(export.address, &gated_config)
            .or_else(|e| fail(format!("{} at {:#x}: {e}", export.nid, export.address)))?;
        (sig, &gated_config)
    };
    let report = to_json(&sig, &Inputs::default());
    // ⚠ Variadic or not is read from the prologue, not from the run: it is the one signature
    // fact here that is neither a floor nor a ceiling (ps4-abi ABI-6). Code the disassembler cannot
    // list to an end gets no verdict, and not_established says the prologue was not read.
    let verdict = disassemble(m.module, export.address, 10_000)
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
        m.library,
        export.address,
        &report,
        m.import_return,
        verdict.as_ref(),
    );
    syscall_facts(&mut record, &report, m.kernel_table);
    no_kernel_table(&mut record, m.image.platform);
    syscall_stub(&mut record, m.module, export.address, m.image.platform);
    flow_facts(&mut record, &report, m.callees);
    constants.extend(internal_constants(
        &report,
        m.callees,
        m.image_name,
        m.image_sha,
        export.address,
    ));
    derived_facts(&mut record, &report, m.callees);
    ioctl_facts(&mut record, &report, m.callees, None);
    use_facts(&mut record, &report);
    return_facts(&mut record, &report, export.address, export.size);
    returned_values(&mut record, m.module, export, m.reader);
    floor_over_paths(&mut record, prober, export.address, base, m.callees)
        .or_else(|e| fail(format!("{} at {:#x}: {e}", export.nid, export.address)))?;
    shape_facts(&mut record, m.module, m.image, export, m.library);
    if !found.is_empty() {
        let facts = sdk_gate_facts(m.module, export, &found, m.reader, prober, m.config)
            .or_else(|e| fail(format!("{} at {:#x}: {e}", export.nid, export.address)))?;
        record["assumptions"]["compiled_sdk_version"] = facts.1;
        record["sdk_gates"] = facts.0;
    }
    for (key, mut layout) in structure_records(&export.nid, m.library, &report) {
        field_facts(&mut layout, &report, m.callees);
        structures.insert(key, layout);
    }
    Ok(record)
}

/// What [`ingest`] has measured so far, which the caller corpus adds to.
struct Measured<'a> {
    functions: &'a mut Map<String, Value>,
    structures: &'a mut Map<String, Value>,
    constants: &'a mut Vec<ConstantSite>,
    pins: &'a mut Vec<Value>,
}

/// The caller corpus swept for `library`'s functions in `m`, its ceilings, constants and writes
/// applied, and pinned: the record of its relocations, and the sites of the declared arm.
fn sweep_callers(
    corpus: &crate::ceilings::Corpus,
    library: &str,
    config: &ProbeConfig,
    m: Measured,
) -> (Value, Vec<crate::ceilings::Site>) {
    let targets = m.functions.keys().cloned().collect();
    let s = crate::ceilings::sweep(library, &targets, corpus, config);
    let problems = &s.problems;
    let record = crate::ceilings::incomplete_record(&s.incomplete);
    // ps4-abi ABI-121: at a gated function only the sites whose image's SDK selects the declared arm
    // count here; a system module has no process param, so its sites count toward no arm.
    let gated = gated_arms(m.functions);
    let sdks = image_sdks(corpus, &gated_images(&s.sites, &gated));
    let split = split_by_arm(&s.sites, &gated, &sdks);
    let sites = &split.declared;
    apply_ceilings(m.functions, sites, corpus);
    m.constants.extend(swept_constants(sites));
    apply_other_arms(m.functions, &split, corpus);
    apply_caller_writes(m.structures, sites, library, corpus);
    m.pins.push(json!({
        "name": "caller corpus",
        "revision": format!("{} image(s)", corpus.images.len()),
        "note": format!(
            "{}. Every caller image is named with its own sha256 in the callers[] of each \
             function it calls, and call sites are found by crates/atlas-image/src/callsites.rs. \
             Image(s) that could not be read: {}",
            corpus.name,
            if problems.is_empty() { "none".to_string() } else { problems.join("; ") }
        ),
    }));
    (record, split.declared)
}

/// Whether the export at `export` is a wrapper: the errno template (ps4-abi ABI-92), a forwarder,
/// SCE's conversion of errno (ps4-abi ABI-130), and its direct calls to a syscall stub (ps4-abi
/// ABI-85), each into `record`.
fn shape_facts(
    record: &mut Value,
    module: &Module,
    image: &SceImage,
    export: &sce::Export,
    library: &str,
) {
    // ps4-abi ABI-92: the failure path's function must be __error, by the NID one of its exports
    // carries, or `0x80020000 | errno` is not what the template returns.
    let errno_wrapper = crate::wrappers::recognise(module, export.address).and_then(|w| {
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
            "callee_nid": callee.iter().find(|e| e.library == library).or(callee.first()).map(|e| e.nid.clone()),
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
    } else if let Some(f) = crate::wrappers::forwarder(module, export.address) {
        let callee: Vec<&sce::Export> = image
            .exports
            .iter()
            .filter(|e| e.is_function && e.address == f.callee)
            .collect();
        record["forwarder"] = json!({
            "callee": format!("{:#x}", f.callee),
            "callee_nid": callee.iter().find(|e| e.library == library).or(callee.first()).map(|e| e.nid.clone()),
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
            crate::wrappers::errno_conversion(module, export.address, export.size, |target| {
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
    if let Some(calls) = crate::wrappers::stub_calls(module, export.address, export.size)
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
                    "stub_nid": stub.iter().find(|e| e.library == library).or(stub.first()).map(|e| e.nid.clone()),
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
}

/// How every fact of the file is reproduced, by the options it was measured with.
fn reproduce(options: &Options, import_return: &str, platform: sce::Platform) -> Value {
    // ATL-66.3: the loader the probe ran the image under, its platform's.
    let loader = match platform {
        sce::Platform::Ps4 => "atlas_image::sce::load_spec",
        sce::Platform::Ps5 => {
            "atlas_image::sce::Platform::Ps5's load_spec (PT_LOAD, DT_RELA and DT_JMPREL)"
        }
    };
    let budget = options
        .budget
        .map_or_else(String::new, |b| format!(" --budget {b}"));
    let kernel = options.kernel_table.as_ref().map_or_else(String::new, |t| {
        format!(
            " --kernel-arity-from <freebsd@{}>/sys/kern/syscalls.master --kernel-arity-commit {}",
            t.commit, t.commit
        )
    });
    let probe_budget = options
        .budget
        .map_or_else(String::new, |b| format!(", a budget of {b} instructions"));
    let probe_kernel = if options.kernel_table.is_some() {
        ", the kernel's arities from FreeBSD's syscalls.master"
    } else {
        ""
    };
    json!([
        {
            "name": "every arity, width, class, access and return below",
            "command": format!(
                "atlas_probe::probe of <image> loaded by {loader}, at <name>=<address>, import \
                 return {import_return}{probe_budget}{probe_kernel}"
            ),
        },
        {
            "name": "every variadic verdict below",
            "command": "atlas_probe::disassemble of <image> at <address>, scanned by \
                        crates/atlas-measure/src/variadic.rs and bounded by the export's \
                        st_size",
        },
        {
            "name": "the whole file",
            "command": format!(
                "atlas-cli measure --image <image> --library {} --import-return \
                 {import_return}{budget}{kernel}",
                options.library
            ),
        },
    ])
}

/// Each other image on the command line that reproduces the whole file, by the flag of its role.
fn name_others(doc: &mut Value, others: &[(&Path, atlas_format::images::Role)]) {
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
    platform: sce::Platform,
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
                platform: Some(platform),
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
        let mut base = json!({
            "name": options.image_name.clone().unwrap_or_else(|| path
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned())),
            "source_path": source_path,
            "sha256": atlas_shared::sha256(bytes),
            "firmware": firmware,
        });
        if platform != sce::Platform::Ps4 {
            base["platform"] = json!(platform.name());
        }
        crate::images::elsewhere(&mut doc, base, module, *role);
        name_others(&mut doc, &[(other, *role)]);
        return Ok(Some(doc));
    }
    Ok(None)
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
            platform: atlas_image::sce::Platform::Ps4,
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
            compared: None,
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

    /// The floor `v` as the model reads it, corroborated.
    fn exact(v: &Value) -> Option<u64> {
        atlas_format::measured::read(v).map(|f| corroborated_floor(&f))
    }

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
        assert_eq!(Some(0), exact(reused));

        let wrapper = &functions["wrapper"]["arity"]["floor"];
        assert_eq!(
            json!(mkdir),
            wrapper["kernel_table"]["syscalls"][0]["corroborated_by"]
        );
        assert_eq!(Some(2), exact(wrapper));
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
        assert_eq!(Some(0), exact(floor));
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
