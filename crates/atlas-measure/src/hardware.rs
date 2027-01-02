// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Console runs, turned into `measured/<platform>/hardware/<lib>.json` (schema `ps4-abi-hw/1`). ps4-abi ABI-23,
//! ps4-abi decision-9; the format is `docs/hardware-schema.md`.
//!
//! A run is two files under `hardware/`: `<run>.klog`, the `sce.*` lines the harness printed, byte for
//! byte, and `<run>.json`, a person's record of how the run happened (harness commit, chain of custody,
//! which tag called which function) and of what cannot be read from the numbers (a void result and its
//! reason, a value that matches something the console logged elsewhere). Every number comes from the
//! log; the record only says what the numbers are of, and every claim in it that can be checked
//! against the log is.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::{json, Map, Value};

use atlas_format::conventions::DEFAULT_PLATFORM;
use atlas_format::firmware::{Root, Row};
use atlas_format::hardware::known::{known, KnownValue};
use atlas_format::hardware::{
    compare_steps, dump_string, hex32, hex8, hex_string, holds_user_id, is_console, mask_text,
    parse_dump, StepBytes,
};
use atlas_format::validate::is_sdk;
use atlas_shared::nid;

// decision-8: the schema, the bytes' spellings and a stepped record's changes are atlas-format's,
// which the validator (atlas_format::validate::hardware) computes a file by too.
use atlas_format::hardware::SCHEMA;
use atlas_format::runs::{
    harness_line, manifests, Layout, Manifest, MARK, PROSE, RUN_DIR_SCHEMA, RUN_LOG, RUN_RECORD,
    RUN_SCHEMA, UNTAGGED_MARK,
};

/// What the harness fills the buffer with before the first call and the second. A byte untouched in
/// both runs reads as these.
const FILL_A: u8 = 0xAA;
/// The provenance stamp a run prints before anything else (orbsdk ORB-91): which build wrote the log.
const STAMP: &str = "<118>stamp ";
/// What the console's klog puts before each line a program prints.
const KLOG_TAG: &str = "<118>";
/// A run's own markers and declarations (`run.begin`, `run.call`, `run.end`; ps4-abi decision-26), which a
/// program built by ps4-abi prints. docs/hardware-schema.md.
pub const RUN_MARK: &str = "<118>run.";

/// A flat run's record. `platform` (ps4-abi decision-29 §6) is the one whose runs lie where the record
/// does: absent means ps4, and a record under `hardware/ps5/` must say ps5.
const RUN_KEYS: &[&str] = &[
    "schema",
    "run",
    "log",
    "platform",
    "firmware",
    "title",
    "package",
    "harness",
    "custody",
    "raw_capture",
    "control",
    "targets",
    "void",
    "context",
    "corroboration",
    "expected",
    "values",
    "unread",
    "mark",
];
/// A directory run's record: a flat one's keys, the calls it made that measure nothing, the
/// guard-catch control that gates its floors (ps4-abi ABI-102), and, where recorded, the host process's SDK
/// and the console model (ps4-abi decision-29 §6; absent means not recorded).
/// `header` (ps4-abi ABI-126): which header the stamp was read from, `"opening"` or `"closing"`; absent is
/// the opening one. `transport` (ps4-abi ABI-127): `"klog"` or `"server"`; absent is the console's log.
const RUN_DIR_KEYS: &[&str] = &["calls", "guard", "sdk", "console", "header", "transport"];
const CALL_KEYS: &[&str] = &["function", "library", "module"];
const TARGET_KEYS: &[&str] = &[
    "function", "library", "module", "arg", "method", "call", "task", "input", "steps",
];
const CORROBORATION_KEYS: &[&str] = &["tag", "offset", "bytes", "reads_as", "matches", "source"];

const SIZE_METHOD: &str = "console, two fills: the buffer filled with 0xAA and the call made, then \
    filled with 0x55 and the call made again; the extent is one past the last byte either call \
    changed. A deterministic value cannot equal both fills, so a byte unchanged in both was not written";
const SIZE_ASSUMES: &str = "the object begins at the pointer the function was given, and the call \
    writes every field of what it fills. A trailing field the call had no value for would not be \
    written and would leave the extent short, so this is exact for the call as made and a lower bound \
    on the type";
/// What a size with an input before the first byte written assumes besides.
const INPUT_ASSUMES: &str = "The bytes before the first one written are an input the program set, \
    from the pointer on (see inputs), so they are of the object";
const FLOOR_METHOD: &str = "console, page-boundary search: the structure placed so that only its \
    first N bytes are readable, a PROT_NONE page after them, every call inside a SIGSEGV handler; the \
    floor is the smallest N at which the call returned instead of faulting";
/// A ps4-abi run's search made by the runtime's guarded probe (ps4-abi ABI-87), which its first line names.
const GUARD_FLOOR_METHOD: &str = "console, page-boundary search by the runtime's guarded \
    probe (ps4abi_guard_probe): the structure placed so that only its first N bytes are readable, at \
    the end of a page mapped by raw mmap (477) whose next page raw mprotect (74) made PROT_NONE; a \
    SIGSEGV and SIGBUS handler installed through libkernel's sigaction export; a fault there caught \
    by the handler, which restores a context saved before the call (ps4abi_setjmp/ps4abi_longjmp, \
    no sigreturn), after which the probe unblocks both signals through libkernel's sigprocmask \
    export; the floor is the smallest N at which the call returned instead of faulting";
/// A ps4-abi run's search whose probe the experiment supplied: the runtime cannot say what it did.
const OWN_FLOOR_METHOD: &str = "console, page-boundary search by the runtime with a probe \
    the experiment supplied: how the readable prefix, the unreadable page and the catch were made is \
    the experiment's source (the run's harness.source), not the runtime's; the floor is the smallest \
    N at which the call returned instead of faulting";
/// What a ps4-abi search's first line names as its probe (ps4abi.h's PS4ABI_PROBE_GUARD and
/// PS4ABI_PROBE_OWN), and the method each stands for.
const PROBES: &[(&str, &str)] = &[
    ("ps4abi_guard_probe", GUARD_FLOOR_METHOD),
    ("supplied by the experiment", OWN_FLOOR_METHOD),
];
const FLOOR_ASSUMES: &str = "the call reads a prefix of the structure on the path its values select. \
    A different value set may take a path that reads further, so this is a floor on the read extent \
    and never the structure's size";
/// A stepped run (ps4-abi ABI-55): docs/hardware-schema.md, "Stepped runs".
const STEP_METHOD: &str = "console, stepped: each step of the experiment's table prompted in the \
    console's log, then waited for; at the end of the wait the buffer filled with 0xAA and the call \
    made once, and the whole buffer dumped. Each step's bytes are compared with the first step's, a \
    control, and the bytes a later control step changed with nothing done are listed apart. \
    waited_ms is the payload's own clock (sceKernelGetProcessTime) from the prompt to the read, \
    divided by 1000; received_ms is the same span as the host received the lines, which the \
    console's log delivers in batches, so it may be 0 or far off";
const STEP_ASSUMES: &str =
    "the person did what each prompt asked, during its wait, and held it until \
    the read; nothing else changed between steps except what the control steps show changing by \
    themselves. A byte that changed is a byte: which field it belongs to, what it means and what \
    type it has is a person's reading, which cites this run. That sceKernelGetProcessTime counts \
    microseconds is not measured: a waited_ms close to each stated wait_ms supports it and \
    sceKernelUsleep's unit together";
const STEP_FIELDS: &str = "no field is named here: a changed byte says where the call's output \
    followed the step, and the name a person gives it lives in names/ and cites the run";

// --- what one run observed, which every part reads ----------------------------------------------

/// A target's observation in one run, and the key it belongs under.
struct Observed {
    key: String,
    library: String,
    kind: Kind,
    from: Value,
    task: String,
    value: Value,
    /// What was known of its dump without reading it, by offset (atl-107.94).
    known: Vec<(u64, KnownValue)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Structure,
    Floor,
    Void,
    /// A stepped run's per-step bytes (ps4-abi ABI-55).
    Stepped,
    /// A number beside what a person did or saw (atl-107.119).
    Value,
    /// The lines with such a field's number that no observation has.
    Unread,
}

struct Run {
    id: String,
    /// The root its facts go to (ps4-abi decision-29 §6).
    root: Root,
    record: Value,
    observed: Vec<Observed>,
    /// Libraries the run's targets belong to, so a run that yielded nothing is still listed in them.
    libraries: BTreeSet<String>,
}

// --- the parts, a module each --------------------------------------------------------------------

mod expected;
mod exports;
mod fills;
mod log;
mod module_file;
mod records;
mod run;
mod sources;
mod stepped;
mod user_id;
mod values;
use fills::*;
pub use log::*;
pub use module_file::verify_images;
pub use records::*;
pub use run::*;
use stepped::*;
pub use user_id::*;
pub use values::numbers_shown;
