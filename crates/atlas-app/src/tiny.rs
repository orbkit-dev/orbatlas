// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The synthetic project atlas-fake's committed recording is asked of (ATL-5.10b, carried from
//! abi-serve's tests/support/repo.rs and fixtures.rs at ps4-abi f6c51e4): tiny.c's module in a store
//! of its own, measured with itself as its callers, a names file naming three of its functions and
//! holding one set of constants, a set of functions, a console run and a FreeBSD page written for one
//! of its functions. Everything a query answers is then chosen here, and no code of Sony's, no text
//! of FreeBSD's and no host path can reach the recording.
//!
//! The modules are built by the caller (atlas-testkit's `sce`, from tiny.c and tiny_caller.c with
//! the pinned LLVM): this crate compiles nothing. Laid out in a scratch directory: `repo/`, the
//! working directory while the project is open (so every path it shows is relative to it), and
//! beside it the store, the FreeBSD page and the caches, each named relative to `repo/`.
//!
//! ⚠ [`build`] and [`open`] change the process's working directory: call them from a process, or a
//! test binary, of their own.

use std::path::{Path, PathBuf};

use atlas_external::program::Program;

use atlas_api::{Atlas, BindTarget, Command, Edit, Family, FunctionId, SetKind, Source};
use atlas_shared::nid;

use crate::api::App;
use crate::launch::Inputs;
use crate::settings::Settings;

/// A separate synthetic project for image-aware reads; it does not change the recorded tiny project.
pub struct ImageReads {
    pub app: App,
    pub base: FunctionId,
    pub export: FunctionId,
    pub internal: FunctionId,
}

/// Locate the deliberately unowned tail in a `TINY_OUTSIDE_CODE` build.
/// The bytes are the marker chosen in synthetic/tiny.c, never an address from a console.
pub fn outside_stub(path: &Path) -> Result<(u64, u64), String> {
    let raw = std::fs::read(path).map_err(|e| e.to_string())?;
    let image = atlas_image::image::Image::read(atlas_image::sce::unwrap_self(raw)?)?;
    let marker = [0xb8, 0x68, 0x24, 0x57, 0x13, 0xc3];
    let start = image
        .module()
        .segments
        .iter()
        .filter(|s| s.executable)
        .find_map(|s| {
            s.data
                .windows(marker.len())
                .position(|bytes| bytes == marker)
                .map(|offset| s.vaddr + offset as u64)
        })
        .ok_or("synthetic tail marker missing")?;
    let following = image
        .unexported_starts()
        .filter(|&at| at > start)
        .min()
        .ok_or("synthetic following function missing")?;
    Ok((start, following))
}

/// Add a caller-built import module to an image-read fixture without another domain path.
pub fn image_import_caller(root: &Path, binary: &Path, settings: &Settings) -> Result<App, String> {
    let path = root.join("store/ps4/firmware/11.00/system/common/lib/libSceTinyCaller.sprx");
    std::fs::copy(binary, &path).map_err(|e| e.to_string())?;
    let measured = atlas_measure::ingest::ingest(
        &path,
        &atlas_measure::ingest::Options {
            library: TINY_CALLER.into(),
            ..Default::default()
        },
    )
    .map_err(|e| format!("{e:?}"))?;
    atlas_format::layout::write(
        &root.join("measured/ps4").join(TINY_CALLER),
        &measured,
        atlas_format::layout::Family::Library,
        &|_| "0".repeat(64),
        None,
    )?;
    let mut inputs = Inputs::new(root, root.join("store"), settings.clone());
    inputs.pinned_pages = false;
    App::opened(inputs, None, None, "synthetic navigation")
}

/// Lay out two caller-built tiny.c modules, measuring their exports together. The alternate must
/// export `fnBumps` and have an unwind index with an internal start absent from the base.
pub fn image_reads(
    root: &Path,
    base: &Path,
    alternate: &Path,
    settings: &Settings,
) -> Result<ImageReads, String> {
    image_reads_with_options(root, base, alternate, settings, false)
}

/// The image-read fixture with a fresh global scan owned by the alternate image.
/// Submission needs that measurement even when all referenced globals are left open.
pub fn image_reads_with_globals(
    root: &Path,
    base: &Path,
    alternate: &Path,
    settings: &Settings,
) -> Result<ImageReads, String> {
    image_reads_with_options(root, base, alternate, settings, true)
}

fn image_reads_with_options(
    root: &Path,
    base: &Path,
    alternate: &Path,
    settings: &Settings,
    globals: bool,
) -> Result<ImageReads, String> {
    const OTHER: &str = "libSceTiny_sys.sprx";
    let modules = root.join("store/ps4/firmware/11.00/system/common/lib");
    std::fs::create_dir_all(&modules).map_err(|e| e.to_string())?;
    let base_path = modules.join("libSceTiny.sprx");
    let other_path = modules.join(OTHER);
    std::fs::copy(base, &base_path).map_err(|e| e.to_string())?;
    std::fs::copy(alternate, &other_path).map_err(|e| e.to_string())?;
    let mut measured = atlas_measure::ingest::ingest(
        &base_path,
        &atlas_measure::ingest::Options {
            library: TINY.into(),
            system_images: vec![other_path.clone()],
            ..Default::default()
        },
    )
    .map_err(|e| format!("{e:?}"))?;
    if globals {
        let alternate = atlas_measure::ingest::ingest(
            &other_path,
            &atlas_measure::ingest::Options {
                library: TINY.into(),
                ..Default::default()
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        measured["globals"] = alternate["globals"].clone();
        measured["globals"]["only_in"] = OTHER.into();
    }
    atlas_format::layout::write(
        &root.join("measured/ps4").join(TINY),
        &measured,
        atlas_format::layout::Family::Library,
        &|_| "0".repeat(64),
        None,
    )?;
    let image = |path: &Path| -> Result<atlas_image::image::Image, String> {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        atlas_image::image::Image::read(atlas_image::sce::unwrap_self(bytes)?)
    };
    let base_image = image(&base_path)?;
    let other_image = image(&other_path)?;
    let start = other_image
        .unexported_starts()
        .find(|at| base_image.unexported(*at).is_none())
        .ok_or("synthetic alternate has no internal start absent from the base")?;
    let mut inputs = Inputs::new(root, root.join("store"), settings.clone());
    inputs.pinned_pages = false;
    inputs.review_cache = Some(root.join("reviews"));
    let app = App::opened(inputs, None, None, "synthetic image reads")?;
    Ok(ImageReads {
        app,
        base: FunctionId::base(TINY, nid("fnNoArgs")),
        export: FunctionId::in_image(TINY, nid("fnBumps"), OTHER),
        internal: FunctionId::in_image(TINY, format!("fn_{start:x}"), OTHER),
    })
}

/// The library, and its functions the recording is about.
pub const TINY: &str = "libSceTiny";
pub const TINY_FUNCTION: &str = "sceTinyPassesSecond";
pub const TINY_PAGE: &str = "sceTinyTakesPath";
pub const TINY_LAYOUT_FUNCTION: &str = "sceTinyPassesField";
/// The function whose C holds a variable decomp merged from two values (ps4-abi ABI-156).
pub const TINY_MERGED: &str = "sceTinyMergedValues";
/// The function whose C reads a data object tiny exports, and the object (ATL-16).
pub const TINY_OBJECT_READER: &str = "fnBumps";
pub const TINY_OBJECT: &str = "gTinyCounter";
/// The function whose C reads a datum tiny imports through its GOT slot (ATL-16).
pub const TINY_IMPORT_READER: &str = "fnReadsExternal";
/// The function whose C holds a local of a structure annotations/ lays out (ATL-23).
pub const TINY_STRUCTURE_LOCAL: &str = "sceTinyStoresPair";
/// The function whose C folds the stack protector into one line (ATL-24), and the guard and the
/// call it makes, which tiny exports as libkernel does.
pub const TINY_CANARY: &str = "sceTinyCanary";
pub const TINY_GUARD: &str = "__stack_chk_guard";
pub const TINY_CHK_FAIL: &str = "__stack_chk_fail";
/// The function whose C passes an unexported function by its address, and keeps it (ATL-25).
pub const TINY_PASSES: &str = "sceTinyPassesFunction";
/// ATL-29, ATL-30: the export that runs tiny's device init once by pthread_once and returns the
/// size it kept, and the functions the init calls by libc's names.
pub const TINY_DEVICE: &str = "sceTinyDeviceSize";
pub const TINY_DEVICE_CALLS: [&str; 5] = ["open", "snprintf", "ioctl", "exit", "pthread_once"];
/// ATL-45: the export whose C merges two values of one register into one variable, and the one
/// whose stack slot holds two things one after the other, its address passed to calls.
pub const TINY_SPLIT_REGISTER: &str = "sceTinySplitsRegister";
pub const TINY_SPLIT_SLOT: &str = "sceTinySplitsSlot";
/// The second library, importing tiny's exports.
pub const TINY_CALLER: &str = "libSceTinyCaller";
/// tiny.c's module again as a library nothing measures, and a measured caller importing from it.
pub const TINY_UNMEASURED: &str = "libSceTinyUnmeasured";
pub const TINY_OUTER: &str = "libSceTinyOuter";
/// ATL-100.7 (decision-31): tiny.c's code copied into another image of the firmware, no library
/// measured from it, which exports [`TINY_COPY_EXPORTS`] alone: what is known there of tiny's
/// code. tiny_errno_callee (fn_600) is the same code as its sceTinyErrnoCallee, identical;
/// tiny_device_init (fn_ba0) as its sceTinyDeviceInit, the same but for the globals it writes;
/// sceTinyDeviceSize as its own, the same instructions, the function it hands pthread_once
/// exported there and not here.
pub const TINY_COPY: &str = "libSceTinyCopy";
pub const TINY_COPY_EXPORTS: [&str; 8] = [
    "sceTinyErrnoCallee",
    "sceTinyDeviceInit",
    TINY_DEVICE,
    TINY_DEVICE_CALLS[0],
    TINY_DEVICE_CALLS[1],
    TINY_DEVICE_CALLS[2],
    TINY_DEVICE_CALLS[3],
    TINY_DEVICE_CALLS[4],
];
/// The unexported functions of libSceTiny the copy exports, by their start, and their names
/// there.
pub const TINY_COPY_ERRNO_CALLEE: (u64, &str) = (0x600, "sceTinyErrnoCallee");
pub const TINY_COPY_DEVICE_INIT: (u64, &str) = (0xba0, "sceTinyDeviceInit");
/// An export of tiny.c without the sce prefix: a function linked by libc (ps4-abi decision-17).
pub const TINY_LIBC: &str = "__error";
/// A synthetic libc-declared export with a parameter, built-in types only (ATL-107.35).
pub const TINY_LIBC_PARAMS: &str = "sigreturn";
/// Another, whose page declares its first parameter `clockid_t clock_id`, and callers pass it
/// constants no set names yet: the constants view's own case (ATL-15).
pub const TINY_CLOCK: &str = "clock_gettime";
/// The errno-wrapper (ps4-abi ABI-43), named, and the page written for it, matched by its name,
/// whose ERRORS it carries as the values it returns (decision-17, ATL-57).
pub const TINY_ERRNO: &str = "sceTinyErrnoWrapper";
pub const TINY_ERRNO_PAGE: &str = TINY_ERRNO;
/// ATL-76: the export a caller calls with no argument, measured exactly 0, named with its return
/// type and no list: its ready step offers to declare it (void).
pub const TINY_NO_ARGUMENTS: &str = "sceTinyStateGet";
/// ATL-86: the export whose code returns -22 or 0, and whose result sceTinyCallerRetries (in
/// libSceTinyCaller) compares with -22: the values a type of its own of its return is proposed.
pub const TINY_RESULT_VALUES: &str = "fnFlagsGate";
/// The set of functions written for it (ATL-74: two of libSceTiny and one of libSceTinyCaller, a
/// set across two libraries), and the console run.
pub const SET: &str = "tiny";
/// The set's member in libSceTinyCaller.
pub const SET_CALLER: &str = "sceTinyCallerOne";
pub const RUN: &str = "2026-09-28-tiny";
/// The set of constants its names file holds.
pub const CONSTANTS: &str = "clockid";
/// ATL-84: the caller corpus of the store, a retail title of an invented id whose eboot.bin is
/// tiny_caller.c's module, and what its measurement names it.
pub const TINY_TITLE: &str = "cusa-99999";
pub const TINY_TITLE_NAME: &str =
    "retail title CUSA99999, synthetic: tiny_caller.c as its eboot.bin";

/// The repository, inside the scratch directory; the store, the FreeBSD tree and the
/// cross-reference cache, relative to it.
pub const REPO: &str = "repo";
pub const STORE: &str = "../store";
pub const FREEBSD: &str = "../freebsd";
pub const XREFS: &str = "../cache/xrefs";
/// Where its reviews are fetched and laid out (ATL-51), relative to it.
pub const REVIEW_CACHE: &str = "../cache/review";

/// The label of the FreeBSD tree the pages are placed in.
pub const TINY_TREE: &str = "synthetic @ 000000000000";
/// ATL-59.14: a second tree, after it, that has the errno-wrapper's page alone and reads it
/// otherwise ([`TINY_ERRNO_PAGE_OLDER`]), so FreeBSD's page on demand has a tab for each.
pub const FREEBSD_OLDER: &str = "../freebsd-older";
pub const TINY_OLDER_TREE: &str = "synthetic older @ 111111111111";

/// decision-20: a synthetic sce_symbols list, relative to the repository, at an invented commit: a
/// name for [`TINY_LONE`], which no other list names, so its name step proposes it; one for
/// [`TINY_FUNCTION`], which ps4libdoc names first; one for [`TINY_NAMED_LISTED`], which names/
/// names, so nothing is proposed for it; and an aerolib.csv line listing [`TINY_LONE_MISLISTED`]'s
/// NID beside a name that does not hash to it, which is never proposed.
pub const SCE_SYMBOLS: &str = "../sce-symbols";
pub const TINY_SCE_SYMBOLS_COMMIT: &str = "5ce5000000000000000000000000000000000000";
pub const TINY_LONE: &str = "sceTinyLoneA";
pub const TINY_LONE_MISLISTED: &str = "sceTinyLoneB";
pub const TINY_NAMED_LISTED: &str = "sceTinyTakesMode";

/// ATL-59.5: the export whose name its image holds only in a log string (`-DTINY_LOGS_ITS_NAME`),
/// which no list names: its name step proposes the string.
pub const TINY_STRING_NAMED: &str = "sceTinyLogs";

/// tiny's sce_symbols checkout under `dir`: its files, as [`SCE_SYMBOLS`] says.
fn sce_symbols(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(io(dir.display()))?;
    std::fs::write(
        dir.join("ps4_names.txt"),
        format!("{TINY_LONE}\n{TINY_FUNCTION}\n{TINY_NAMED_LISTED}\n"),
    )
    .map_err(io("sce_symbols"))?;
    std::fs::write(
        dir.join("aerolib.csv"),
        format!("{} {TINY_LONE_MISLISTED}Typo\n", nid(TINY_LONE_MISLISTED)),
    )
    .map_err(io("sce_symbols"))
}

/// The checkout [`sce_symbols`] writes, as a session reads it: from the repository the working
/// directory is.
fn sce_symbols_at() -> atlas_external::sce_symbols::At {
    atlas_external::sce_symbols::At {
        dir: std::path::absolute(SCE_SYMBOLS).unwrap_or_else(|_| PathBuf::from(SCE_SYMBOLS)),
        commit: TINY_SCE_SYMBOLS_COMMIT.into(),
        files: vec!["ps4_names.txt".into(), "aerolib.csv".into()],
    }
}

/// The modules the project is made of, built by the caller.
#[derive(Debug, Clone)]
pub struct Modules {
    /// tiny.c built with [`flags`], exporting what they name.
    pub tiny: PathBuf,
    /// tiny_caller.c, importing tiny's exports from libSceTiny.
    pub caller: PathBuf,
    /// tiny.c as [`TINY_UNMEASURED`], and tiny_caller.c as [`TINY_OUTER`] importing from it.
    pub unmeasured: PathBuf,
    pub outer: PathBuf,
    /// tiny.c built as a PS5 module (ATL-66.5): where given, the store holds it as PS5 7.00 and
    /// the project holds PS5 beside PS4, nothing of it measured.
    pub ps5: Option<PathBuf>,
    /// ATL-100.7: tiny.c built as [`TINY_COPY`] with [`copy_flags`], exporting
    /// [`TINY_COPY_EXPORTS`]: where given, the store holds it in `system/priv/lib` and measured/
    /// holds the identity kind of PS4's firmware.
    pub copy: Option<PathBuf>,
    /// ATL-90, decision-25: a shell assembly (atlas-testkit's synthetic CIL) per platform, laid in
    /// [`SHELL_DIR`] of its firmware: its enum names tiny's error codes, [`TINY_SHELL`] and
    /// [`TINY_SHELL_PS5`].
    pub shells: Vec<(String, PathBuf)>,
}

/// The shell assembly's file and its enum of error codes, as the store's are (ATL-90).
pub const TINY_SHELL_FILE: &str = "Sce.Vsh.dll.sprx";
pub const TINY_SHELL_ENUM: (&str, &str) = ("Sce.Vsh.Common", "ErrorCode");
/// decision-25: the code sceTinyTakesBuffer's errors list holds without a name, which the errors
/// step proposes the name of.
pub const TINY_ERROR_ONE: (&str, u32) = ("SCE_TINY_ERROR_ONE", 0x80ff_0001);
/// The control: a code no function returns or lists, never proposed.
pub const TINY_ERROR_UNUSED: (&str, u32) = ("SCE_TINY_ERROR_UNUSED", 0x80ff_0009);
/// PS4's shell's codes.
pub const TINY_SHELL: &[(&str, u32)] = &[TINY_ERROR_ONE, TINY_ERROR_UNUSED];
/// PS5's: [`TINY_ERROR_ONE`]'s value by another name, which PS4's proposal says (decision-25 #6).
pub const TINY_SHELL_PS5: &[(&str, u32)] = &[("SCE_TINY_PS5_ERROR_ONE", 0x80ff_0001)];
/// Each platform's shell, as the caller builds [`Modules::shells`]: the platform, the enum's
/// namespace and name, and its members.
pub type Shell = (
    &'static str,
    &'static str,
    &'static str,
    &'static [(&'static str, u32)],
);
pub const SHELLS: [Shell; 2] = [
    ("ps4", TINY_SHELL_ENUM.0, TINY_SHELL_ENUM.1, TINY_SHELL),
    ("ps5", TINY_SHELL_ENUM.0, TINY_SHELL_ENUM.1, TINY_SHELL_PS5),
];
/// The function whose errors list [`TINY_ERROR_ONE`].
pub const TINY_ERRORS: &str = "sceTinyTakesBuffer";

/// Where tiny's store keeps a shell assembly, on either platform: one of the directories the
/// error codes are read from (`atlas_choices::error_codes::LIBRARY_DIRS`, PS5's on a console),
/// and one no measurement scans: the synthetic assembly is no Sony image a sweep reads, and the
/// store's system modules (`system/common/lib`) hold nothing that is not one.
pub const SHELL_DIR: &str = "system_ex/common_ex/lib";

/// The flags tiny.c is built with, and the exports it adds ([`Modules::tiny`]).
pub fn flags() -> (Vec<String>, Vec<&'static str>) {
    let sym = |which: &str, name: &str| format!("-DTINY_{which}_SYM=\"{}#A#A\"", nid(name));
    (
        vec![
            "-DTINY_ORDER_CALLER".to_string(),
            // ps4-abi ABI-156: a variable decomp merges from two values, which "name this value" splits.
            "-DTINY_MERGED_VALUES".into(),
            // ATL-15: clock_gettime, declared by a page as clockid_t's.
            "-DTINY_CLOCK_GETTIME".into(),
            "-DTINY_LIBC_PARAMS".into(),
            // ATL-24: a function with the stack protector.
            "-DTINY_CANARY".into(),
            // ATL-25: a function passed by its address.
            "-DTINY_PASSES_FUNCTION".into(),
            // ATL-29, ATL-30: an init function run by pthread_once, as libkernel's fn_16ff0.
            "-DTINY_DEVICE".into(),
            // ATL-45: a register and a stack slot reused, for the split.
            "-DTINY_SPLIT".into(),
            // ATL-59.5: sceTinyLogs logs its own name, which no list gives.
            "-DTINY_LOGS_ITS_NAME".into(),
            "-fasynchronous-unwind-tables".into(),
            "-Wl,--eh-frame-hdr".into(),
            sym("A", "fnTwoArgs"),
            sym("B", TINY_FUNCTION),
            sym("C", "fnSixArgs"),
        ],
        vec![
            TINY_MERGED,
            TINY_CLOCK,
            TINY_LIBC_PARAMS,
            TINY_OBJECT,
            TINY_CANARY,
            TINY_GUARD,
            TINY_CHK_FAIL,
            TINY_PASSES,
            TINY_DEVICE,
            TINY_DEVICE_CALLS[0],
            TINY_DEVICE_CALLS[1],
            TINY_DEVICE_CALLS[2],
            TINY_DEVICE_CALLS[3],
            TINY_DEVICE_CALLS[4],
            TINY_SPLIT_REGISTER,
            TINY_SPLIT_SLOT,
        ],
    )
}

/// ATL-100.7: the flags [`TINY_COPY`] is built with: tiny's own (so its code is tiny's), and
/// `-DTINY_COPY`, which names the two functions it exports that tiny keeps to itself.
pub fn copy_flags() -> Vec<String> {
    let (mut flags, _) = flags();
    flags.push("-DTINY_COPY".into());
    flags
}

/// The layout the layout views are about: the structure `sceTinyPassesField` is passed.
pub fn tiny_layout() -> String {
    format!("{TINY}:{}:arg0", nid(TINY_LAYOUT_FUNCTION))
}

fn io(what: impl std::fmt::Display) -> impl Fn(std::io::Error) -> String {
    move |e| format!("{what}: {e}")
}

fn write(path: &str, text: &str) -> Result<(), String> {
    let path = Path::new(path);
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(io(dir.display()))?;
    }
    std::fs::write(path, text).map_err(io(path.display()))
}

/// `doc`, of `family`, written as its kinds' files into the directory `dir` (decision-26), each at
/// this build's digest of its kind, as `measure` writes them.
pub fn write_measured(
    dir: &Path,
    doc: &serde_json::Value,
    family: atlas_format::layout::Family,
) -> Result<(), String> {
    let digest = |k: &str| atlas_measure::ingest::kind_digest(family, k);
    atlas_format::layout::write(dir, doc, family, &digest, None).map(|_| ())
}

/// `doc`, of `family`, written as its kinds' files into `dir` at a digest no code makes: what the
/// test writes, which `measure --all` makes again rather than keeps (decision-26). tiny's
/// measurements are made by the ingest, but over inputs of the test's own (its corpus named
/// otherwise, its bounds written by hand), so none is what `measure --all` keeps as its own.
fn write_by_hand(
    dir: &Path,
    doc: &serde_json::Value,
    family: atlas_format::layout::Family,
) -> Result<(), String> {
    atlas_format::layout::write(dir, doc, family, &atlas_format::layout::unmeasured, None)
        .map(|_| ())
}

/// The names file: three of its functions named, each parameter from a reading of the image, and
/// the structure [`tiny_layout`] is, its bytes before and after the field read at +4 left as
/// filler.
pub fn tiny_names() -> String {
    let reading = "{\"for\": [\"name\", \"type\"], \"kind\": \"reading\", \"image\": \
                   \"libSceTiny.sprx\", \"at\": \"0x0\"}";
    let filler = |from: u64, to: u64| {
        format!(
            "  - {{\"offset\": {from}, \"name\": \"unmeasured{from}\", \"type\": \"uint8_t[{}]\", \
             \"sources\": [{{\"for\": [\"name\", \"type\"], \"kind\": \"measurement\", \"fact\": \
             \"bytes {from} to {to} reached by no access this layout names\"}}]}}\n",
            to - from
        )
    };
    format!(
        "{}\nstructures:\n- structure: \"TinyObject\"\n  id: \"str_a4204edf9fb4f43d8d2220bec5a50c85d2a914f0fe7e22dac7a33614c69ab0fa\"\n  measured: \"{}\"\n  fields:\n{}  - \
         {{\"offset\": 4, \"name\": \"mode\", \"type\": \"int32_t\", \"sources\": [{reading}]}}\n\
         {}  sources:\n  - {{\"for\": [\"structure\"], \"kind\": \"reading\", \"image\": \
         \"libSceTiny.sprx\", \"at\": \"0x0\"}}\n",
        tiny_functions(),
        tiny_layout(),
        filler(0, 4),
        filler(8, 24),
    )
}

/// The structure the local of [`TINY_STRUCTURE_LOCAL`] is, as a person lays it out over tiny.c's
/// `struct TinyPair` (ATL-23).
pub const TINY_PAIR: &str = "TinyPair";

/// tiny's annotations/ (ATL-23): a structure of the image, [`TINY_PAIR`], and the stack local of
/// [`TINY_STRUCTURE_LOCAL`] it types, each from a reading of the image; for the image `measured`
/// names.
pub fn tiny_annotations(measured: &serde_json::Value) -> Result<String, String> {
    let reading = |parts: &str| {
        serde_json::json!([{"for": serde_json::from_str::<serde_json::Value>(parts)
            .unwrap_or_default(), "kind": "reading", "image": "libSceTiny.sprx", "at": "0x0"}])
    };
    let mut doc = atlas_choices::annotations::empty(
        TINY,
        measured["image"]["source_path"].as_str().unwrap_or(""),
        measured["image"]["sha256"]
            .as_str()
            .ok_or("tiny's measurement records no sha256")?,
    );
    let field = |offset: u64, name: &str| {
        serde_json::json!({"offset": offset, "size": 8, "name": name, "type": "uint64_t",
                           "sources": reading("[\"name\", \"type\"]")})
    };
    doc.insert(
        "structures".into(),
        serde_json::json!([{"id":"str_ab100bbf39ea73a79a8f33565201aa27a7d1086ce873e117b122f49e305b47b4", "name": TINY_PAIR, "size": 16,
                            "fields": [field(0, "first"), field(8, "second")],
                            "sources": reading("[\"structure\"]")}]),
    );
    let at = measured["functions"][nid(TINY_STRUCTURE_LOCAL)]["address"]
        .as_str()
        .ok_or("tiny's measurement records no address of sceTinyStoresPair")?;
    doc.insert(
        "locals".into(),
        serde_json::json!([{"function": at, "stack": "-0x18", "name": "pair",
                            "type": format!("struct {TINY_PAIR}"),
                            "sources": reading("[\"name\", \"type\"]")}]),
    );
    Ok(atlas_choices::annotations::write(
        &doc,
        &atlas_choices::annotations::default_preamble(TINY),
    ))
}

fn tiny_functions() -> String {
    let entry = |function: &str, name: &str, ty: &str| {
        format!(
            "- function: \"{function}\"\n  returns: \"int32_t\"\n  params:\n  - {{\"name\": \
             \"{name}\", \"type\": \"{ty}\", \"sources\": [{{\"for\": [\"name\", \"type\"], \
             \"kind\": \"reading\", \"image\": \"libSceTiny.sprx\", \"at\": \"0x0\"}}]}}\n  \
             sources:\n  - {{\"for\": [\"returns\"], \"kind\": \"measurement\", \"fact\": \"the \
             synthetic module's own source\"}}\n"
        )
    };
    // The errno-wrapper, matched by its name to the page written for it (decision-17).
    let wrapper = entry(TINY_ERRNO, "x", "int32_t");
    // ATL-76: no list, though it is measured with no argument.
    let none = format!(
        "- function: \"{TINY_NO_ARGUMENTS}\"\n  returns: \"int32_t\"\n  sources:\n  - {{\"for\": \
         [\"returns\"], \"kind\": \"measurement\", \"fact\": \"the synthetic module's own \
         source\"}}\n"
    );
    // ATL-78 follow-up: no list either, its integer count measured 0 and its stack count open
    // (build's ceilings): the count is the person's to choose.
    let device = format!(
        "- function: \"{TINY_DEVICE}\"\n  returns: \"uint64_t\"\n  sources:\n  - {{\"for\": \
         [\"returns\"], \"kind\": \"measurement\", \"fact\": \"the synthetic module's own \
         source\"}}\n"
    );
    // decision-25: an error code listed with a text of the person's and no name yet, which Sony's
    // image (the store's synthetic shell) names.
    let errors = format!(
        "{}  - {{\"for\": [\"errors\"], \"kind\": \"reading\", \"image\": \"libSceTiny.sprx\", \
         \"at\": \"0x0\"}}\n  errors:\n  - {{\"code\": \"{}\", \"text\": \"The buffer is \
         busy.\"}}\n",
        entry(TINY_ERRORS, "buffer", "const char *"),
        atlas_choices::names::error_code(TINY_ERROR_ONE.1),
    );
    format!(
        "schema: \"{}\"\nlibrary: \"{TINY}\"\n\nfunctions:\n{}{}{}{}{}{}",
        atlas_choices::names::SCHEMA,
        entry(TINY_PAGE, "path", "const char *"),
        entry("sceTinyTakesMode", "mode", "int32_t"),
        errors,
        wrapper,
        none,
        device,
    )
}

/// The page written for [`TINY_ERRNO`], ours as [`TINY_PAGE_TEXT`] is: an ERRORS of three entries,
/// the last naming a parameter the function lacks.
pub const TINY_ERRNO_PAGE_TEXT: &str = r#".\" Written for orbatlas's recording (ATL-57); no text of FreeBSD's. Permission to redistribute this synthetic page is granted.
.Dd October 9, 2026
.Dt SCETINYERRNOWRAPPER 2
.Os
.Sh NAME
.Nm sceTinyErrnoWrapper
.Nd a synthetic call that fails, of the fixtures' test module
.Sh LIBRARY
.Lb libc
.Sh SYNOPSIS
.Ft int
.Fn sceTinyErrnoWrapper "int32_t x"
.Sh DESCRIPTION
The
.Fn sceTinyErrnoWrapper
function of the synthetic test module returns
.Fa x
where it is not negative.
.Sh RETURN VALUES
.Rv -std sceTinyErrnoWrapper
.Sh ERRORS
The
.Fn sceTinyErrnoWrapper
function fails if:
.Bl -tag -width Er
.It Bq Er EINVAL
The
.Fa x
argument is negative.
.It Bq Er EAGAIN
The synthetic module is busy.
.It Bq Er EFAULT
The
.Fa y
argument points outside the process.
.El
"#;

/// The errno-wrapper's page as the older tree reads it (ATL-59.14): the same page without its
/// last error, as an older release lists fewer.
pub fn tiny_errno_page_older() -> String {
    let last = ".It Bq Er EFAULT\nThe\n.Fa y\nargument points outside the process.\n";
    TINY_ERRNO_PAGE_TEXT.replace(last, "")
}

/// The FreeBSD page written for [`TINY_PAGE`]: ours, in mdoc, so no answer carries text of
/// FreeBSD's. Its prototype agrees with what tiny.c's function is measured to be. Its DESCRIPTION
/// has three paragraphs (atl-108.8): the second links another page inside its prose, which SEE
/// ALSO links too, and the third names a parameter the function lacks, so it is left out of what
/// is carried by default.
pub const TINY_PAGE_TEXT: &str = r#".\" Written for ps4-abi's serve fixtures (ABI-136.14); no text of FreeBSD's. Permission to redistribute this synthetic page is granted.
.Dd September 28, 2026
.Dt SCETINYTAKESPATH 2
.Os
.Sh NAME
.Nm sceTinyTakesPath
.Nd a synthetic function of the fixtures' test module
.Sh LIBRARY
.Lb libc
.Sh SYNOPSIS
.Ft int
.Fn sceTinyTakesPath "const char *path"
.Sh DESCRIPTION
The
.Fn sceTinyTakesPath
function of the synthetic test module reads the first byte of
.Fa path .
.Pp
The byte is read once, as
.Xr sceTinyErrnoWrapper 2
reads its argument, and never written.
.Pp
The
.Fa mode
argument chose the byte read in an older module.
.Sh RETURN VALUES
It returns that byte plus five.
.Sh SEE ALSO
.Xr sceTinyErrnoWrapper 2
"#;

/// The page written for [`TINY_LIBC`], ours as [`TINY_PAGE_TEXT`] is.
pub const TINY_LIBC_PAGE_TEXT: &str = r#".\" Written for ps4-abi's serve fixtures (ABI-159); no text of FreeBSD's. Permission to redistribute this synthetic page is granted.
.Dd September 29, 2026
.Dt __ERROR 2
.Os
.Sh NAME
.Nm __error
.Nd a synthetic libc function of the fixtures' test module
.Sh LIBRARY
.Lb libc
.Sh SYNOPSIS
.Ft "int *"
.Fn __error void
.Sh DESCRIPTION
The
.Fn __error
function of the synthetic test module returns where its error number is kept.
"#;

/// A page written for the synthetic export, never copied from a console or a manual.
pub const TINY_LIBC_PARAMS_PAGE_TEXT: &str = r#".\" Written for orbatlas's reading fixture (ATL-107.35).
.Dd December 17, 2026
.Dt SIGRETURN 2
.Os
.Sh NAME
.Nm sigreturn
.Nd read a synthetic context value
.Sh LIBRARY
.Lb libc
.Sh SYNOPSIS
.Ft int
.Fn sigreturn "void *scp"
.Sh DESCRIPTION
Read an integer from the synthetic context.
"#;

/// The page written for [`TINY_CLOCK`], ours as [`TINY_PAGE_TEXT`] is: its first parameter a
/// typedef the pinned headers declare.
pub const TINY_CLOCK_PAGE_TEXT: &str = r#".\" Written for orbatlas's recording (ATL-15); no text of FreeBSD's. Permission to redistribute this synthetic page is granted.
.Dd October 1, 2026
.Dt CLOCK_GETTIME 2
.Os
.Sh NAME
.Nm clock_gettime
.Nd a synthetic clock of the fixtures' test module
.Sh LIBRARY
.Lb libc
.Sh SYNOPSIS
.Ft int
.Fn clock_gettime "clockid_t clock_id" "struct timespec *tp"
.Sh DESCRIPTION
The
.Fn clock_gettime
function of the synthetic test module stores
.Fa clock_id
in the first word of
.Fa tp .
"#;

/// A console run that called `sceTinyPassesSecond`, as the harness records one: its summary line
/// only.
fn run() -> (String, String) {
    let record = serde_json::json!({
        "schema": atlas_format::runs::RUN_SCHEMA,
        "run": RUN,
        "log": format!("{RUN}.klog"),
        "firmware": "11.00",
        "title": "TEST00000",
        "custody": "written for serve's fixtures: no console ran it",
        "targets": {
            "second": {
                "function": TINY_FUNCTION,
                "library": TINY,
                "module": "/system/common/lib/libSceTiny.sprx",
                "arg": 1,
                "method": "two-fills",
                "call": "sceTinyPassesSecond(1, path)",
                "task": "ABI-136.14"
            }
        }
    });
    let log = "10:00:00.000 <118>sce.second  rc 0/0, wrote [0, 4) = 4 bytes; 0 hole(s) totalling \
               0 bytes   <- a test's line\n";
    (
        serde_json::to_string_pretty(&record).unwrap_or_default(),
        log.to_string(),
    )
}

/// FreeBSD's descriptions as external/ holds them: one row of ours for each pinned tree, so the
/// summary of the project reads every pinned tree (a set's family is held to them), and no text
/// of FreeBSD's.
fn descriptions(settings: &Settings) -> String {
    let mut out = format!("{}\n", atlas_external::freebsd_doc::COLUMNS);
    for t in &settings.trees {
        out.push_str(&format!(
            "{TINY_PAGE}\t2\ta synthetic function of the fixtures' test module\t\
             lib/libc/sys/{TINY_PAGE}.2\t{}\n",
            t.commit
        ));
    }
    out
}

/// What the project reads: the pinned tools but no pinned FreeBSD tree's pages, so no page but
/// the ones written here is read (the constant families and the check's headers are read from the
/// pinned trees, as they are everywhere).
pub fn inputs(settings: &Settings) -> Inputs {
    let mut settings = settings.clone();
    settings.sce_symbols = sce_symbols_at();
    Inputs {
        // ATL-84: the store's caller corpora indexed beside its modules, as a project's are.
        corpora: Some(PathBuf::from(STORE)),
        xrefs_cache: Some(PathBuf::from(XREFS)),
        freebsd_pages: vec![
            (PathBuf::from(FREEBSD), TINY_TREE.to_string()),
            (PathBuf::from(FREEBSD_OLDER), TINY_OLDER_TREE.to_string()),
        ],
        pinned_pages: false,
        review_cache: Some(PathBuf::from(REVIEW_CACHE)),
        ..Inputs::new(".", STORE, settings)
    }
}

/// The project at `scratch`, which must have been built by [`build`], open: the working directory
/// becomes `scratch/repo`.
pub fn open(scratch: &Path, settings: &Settings) -> Result<App, String> {
    let repo = scratch.join(REPO);
    std::env::set_current_dir(&repo).map_err(io(repo.display()))?;
    App::open(inputs(settings), Some(PathBuf::from(STORE)), TINY, "tiny")
}

/// Seeded readings cite an actual function start in this build's measured image. The raw
/// documents remain usable by tests that have no image; a built project has no placeholder at.
fn seed_readings(
    text: &str,
    measured: &serde_json::Value,
    function: &str,
) -> Result<String, String> {
    let address = measured["functions"][nid(function)]["address"]
        .as_str()
        .ok_or_else(|| format!("tiny's {function} has no measured address"))?;
    Ok(text.replace("\"at\": \"0x0\"", &format!("\"at\": \"{address}\"")))
}

/// The synthetic project in `scratch`, which must not exist or be empty, from `modules`; the working
/// directory is `scratch/repo` when it returns.
pub fn build(scratch: &Path, modules: &Modules, settings: &Settings) -> Result<(), String> {
    std::fs::create_dir_all(scratch).map_err(io(scratch.display()))?;
    std::env::set_current_dir(scratch).map_err(io(scratch.display()))?;
    let dump = Path::new("dump/system/common/lib");
    std::fs::create_dir_all(dump).map_err(io(dump.display()))?;
    std::fs::copy(&modules.tiny, dump.join("libSceTiny.sprx")).map_err(io("the dump"))?;
    std::fs::copy(&modules.caller, dump.join(format!("{TINY_CALLER}.sprx")))
        .map_err(io("the dump"))?;
    let private = Path::new("dump/system/priv/lib");
    std::fs::create_dir_all(private).map_err(io(private.display()))?;
    std::fs::copy(
        &modules.unmeasured,
        private.join(format!("{TINY_UNMEASURED}.sprx")),
    )
    .map_err(io("the dump"))?;
    std::fs::copy(&modules.outer, private.join(format!("{TINY_OUTER}.sprx")))
        .map_err(io("the dump"))?;
    if let Some(copy) = &modules.copy {
        std::fs::copy(copy, private.join(format!("{TINY_COPY}.sprx"))).map_err(io("the dump"))?;
    }
    // ATL-90, decision-25: each platform's shell assembly, where its dump keeps it.
    for (platform, shell) in &modules.shells {
        let root = if platform == "ps5" { "dump5" } else { "dump" };
        let dir = Path::new(root).join(SHELL_DIR);
        std::fs::create_dir_all(&dir).map_err(io(dir.display()))?;
        std::fs::copy(shell, dir.join(TINY_SHELL_FILE)).map_err(io("a shell assembly"))?;
    }
    let store = atlas_project::Store::init(Path::new("store")).map_err(|e| e.to_string())?;
    store
        .add_firmware(
            Path::new("dump"),
            "ps4",
            "11.00",
            &crate::commands::store::read_dump,
        )
        .map_err(|e| e.to_string())?;
    // ATL-66.5: PS5 7.00 beside it, tiny.c's PS5 module, which nothing measures.
    if let Some(ps5) = &modules.ps5 {
        let dump5 = Path::new("dump5/system/common/lib");
        std::fs::create_dir_all(dump5).map_err(io(dump5.display()))?;
        std::fs::copy(ps5, dump5.join("libSceTiny.sprx")).map_err(io("the PS5 dump"))?;
        store
            .add_firmware(
                Path::new("dump5"),
                "ps5",
                "7.00",
                &crate::commands::store::read_dump,
            )
            .map_err(|e| e.to_string())?;
    }
    // ATL-84: a retail title's corpus, its eboot.bin tiny_caller.c's module (synthetic), added as
    // `store add-callers` adds one.
    let title = Path::new("title");
    std::fs::create_dir_all(title).map_err(io(title.display()))?;
    std::fs::copy(&modules.caller, title.join("eboot.bin")).map_err(io("the title"))?;
    store
        .add_callers(
            title,
            Some(TINY_TITLE),
            Some("ps4"),
            &crate::commands::store::read_title,
        )
        .map_err(|e| e.to_string())?;
    let pages = Path::new("freebsd/lib/libc/sys");
    std::fs::create_dir_all(pages).map_err(io(pages.display()))?;
    std::fs::write(pages.join("sceTinyTakesPath.2"), TINY_PAGE_TEXT).map_err(io("a page"))?;
    std::fs::write(pages.join("__error.2"), TINY_LIBC_PAGE_TEXT).map_err(io("a page"))?;
    std::fs::write(pages.join("clock_gettime.2"), TINY_CLOCK_PAGE_TEXT).map_err(io("a page"))?;
    std::fs::write(pages.join("sigreturn.2"), TINY_LIBC_PARAMS_PAGE_TEXT).map_err(io("a page"))?;
    std::fs::write(
        pages.join(format!("{TINY_ERRNO_PAGE}.2")),
        TINY_ERRNO_PAGE_TEXT,
    )
    .map_err(io("a page"))?;
    let older = Path::new("freebsd-older/lib/libc/sys");
    std::fs::create_dir_all(older).map_err(io(older.display()))?;
    std::fs::write(
        older.join(format!("{TINY_ERRNO_PAGE}.2")),
        tiny_errno_page_older(),
    )
    .map_err(io("a page"))?;

    sce_symbols(Path::new("sce-symbols"))?;

    std::fs::create_dir_all(REPO).map_err(io(REPO))?;
    std::env::set_current_dir(REPO).map_err(io(REPO))?;
    let lib = format!("{STORE}/ps4/firmware/11.00/system/common/lib");
    let corpus = || atlas_measure::ceilings::Corpus::scan(Path::new(&lib), "test system");
    let options = atlas_measure::ingest::Options {
        library: TINY.into(),
        callers: Some(corpus()?),
        ..Default::default()
    };
    let image = format!("{lib}/libSceTiny.sprx");
    let mut measured =
        atlas_measure::ingest::ingest(Path::new(&image), &options).map_err(|e| format!("{e:?}"))?;
    // No caller of tiny's bounds sceTinyTakesPath's arguments from above; tiny.c gives them by
    // construction, so its one-parameter list is exact.
    let bound = |v: u64| {
        serde_json::json!({"value": v, "callers": ["tiny.c"], "source": "tiny.c, by construction",
                           "assumes": "tiny.c declares it", "method": "written by the test",
                           "task": "ABI-97"})
    };
    let r = &mut measured["functions"][nid(TINY_PAGE)];
    r["arity"]["ceiling"] = bound(1);
    r["float_arity"] = serde_json::json!({"ceiling": bound(0)});
    r["stack_arity"] = serde_json::json!({"ceiling": bound(0)});
    // ATL-78 follow-up: sceTinyDeviceSize (void), bounded as a caller corpus may bound such a
    // function: no integer and no float argument, at most 3 on the stack (a caller's own locals
    // above rsp raise that bound, ABI-31), and no floor of any kind. The integer count is so
    // measured 0 and the stack count is not: a person's to choose.
    let ceiling = |v: u64| {
        serde_json::json!({"value": v, "callers": ["tiny.c"], "source": "written by the test",
                           "assumes": "a caller's locals above rsp count too",
                           "method": "written by the test", "task": "ATL-78"})
    };
    let d = &mut measured["functions"][nid(TINY_DEVICE)];
    d["arity"] = serde_json::json!({"ceiling": ceiling(0)});
    d["float_arity"] = serde_json::json!({"ceiling": ceiling(0)});
    d["stack_arity"] = serde_json::json!({"ceiling": ceiling(3)});
    // decision-17: sceTinyErrnoWrapper is the errno-wrapper template, whose failure path reads a
    // hidden errno of tiny.c's own (ABI-74's control), which the measurement admits only as __error
    // (ABI-92). The record the template gives where it is __error, written by the test.
    let w = &mut measured["functions"][nid(TINY_ERRNO)];
    w["errno_wrapper"] = serde_json::json!({
        "callee_nid": serde_json::Value::Null, "errno_function_nid": nid(TINY_LIBC), "error": "0x80020000 | errno",
        "success": "the callee's result",
        "method": "written by the test: tiny.c's template reads its own hidden errno",
        "assumes": "tiny.c's failure path, by construction", "task": "ATL-57"});
    // What callers pass sceTinyTakesMode's mode, as tiny.c's own calls would record it: 15, which
    // FreeBSD's CLOCK_* names, and 99, which it does not.
    let site = |at: &str| {
        serde_json::json!({"id": format!("libSceTiny.sprx:fn_0:{at}"), "internal": true,
                           "image_sha256": "0".repeat(64), "bits": 32, "load": at})
    };
    measured["functions"][nid("sceTinyTakesMode")]["call_constants"] = serde_json::json!({
        "arguments": [{"position": 0, "values": [
            {"value": "0xf", "sites": [site("0x10"), site("0x20")]},
            {"value": "0x63", "sites": [site("0x30")]},
        ]}],
        "method": "written by the test", "assumes": "tiny.c's calls, by construction",
        "task": "ABI-136.21",
    });
    // What callers pass clock_gettime's clock_id (ATL-15): 0, 4 and 12, which FreeBSD's CLOCK_*
    // names, and 19, which no name covers, as libkernel's callers pass it 0, 4 and 12 to 19.
    measured["functions"][nid(TINY_CLOCK)]["call_constants"] = serde_json::json!({
        "arguments": [{"position": 0, "values": [
            {"value": "0x0", "sites": [site("0x40"), site("0x50")]},
            {"value": "0x4", "sites": [site("0x60")]},
            {"value": "0xc", "sites": [site("0x70")]},
            {"value": "0x13", "sites": [site("0x80")]},
        ]}],
        "method": "written by the test", "assumes": "tiny.c's calls, by construction",
        "task": "ATL-15",
    });
    let library = atlas_format::layout::Family::Library;
    write_by_hand(
        Path::new(&format!("measured/ps4/{TINY}")),
        &measured,
        library,
    )?;
    // ATL-84: the title's callers of tiny, measured as `measure --all` measures a corpus.
    let title = atlas_measure::ceilings::Corpus::scan(
        Path::new(&format!("{STORE}/ps4/callers/{TINY_TITLE}")),
        TINY_TITLE_NAME,
    )?;
    let callers = atlas_measure::corpus::ingest(
        &measured,
        &atlas_measure::corpus::Request {
            id: TINY_TITLE,
            corpus: &title,
            budget: None,
        },
    )?;
    write_by_hand(
        Path::new(&format!("measured/ps4/callers/{TINY_TITLE}/{TINY}")),
        &callers,
        atlas_format::layout::Family::Corpus,
    )?;
    let options = atlas_measure::ingest::Options {
        library: TINY_CALLER.into(),
        callers: Some(corpus()?),
        ..Default::default()
    };
    let image = format!("{lib}/{TINY_CALLER}.sprx");
    let callers =
        atlas_measure::ingest::ingest(Path::new(&image), &options).map_err(|e| format!("{e:?}"))?;
    write_by_hand(
        Path::new(&format!("measured/ps4/{TINY_CALLER}")),
        &callers,
        library,
    )?;
    let options = atlas_measure::ingest::Options {
        library: TINY_OUTER.into(),
        ..Default::default()
    };
    let image = format!("{STORE}/ps4/firmware/11.00/system/priv/lib/{TINY_OUTER}.sprx");
    let outer =
        atlas_measure::ingest::ingest(Path::new(&image), &options).map_err(|e| format!("{e:?}"))?;
    write_by_hand(
        Path::new(&format!("measured/ps4/{TINY_OUTER}")),
        &outer,
        library,
    )?;
    // ATL-100.7 (decision-31): the identity kind of PS4's firmware, as `measure --all` makes it
    // from every image of the store's.
    if modules.copy.is_some() {
        identity()?;
    }
    write(
        &format!("names/{TINY}.yaml"),
        &seed_readings(&tiny_names(), &measured, TINY_PAGE)?,
    )?;
    write(
        &format!("annotations/ps4/11.00/{TINY}.yaml"),
        &seed_readings(&tiny_annotations(&measured)?, &measured, TINY_PAGE)?,
    )?;
    write(&format!("sets/{SET}.list"), &set_list(true))?;
    let (record, log) = run();
    write(&format!("hardware/{RUN}.json"), &record)?;
    write(&format!("hardware/{RUN}.klog"), &log)?;
    write(
        &format!(
            "{}/{}",
            atlas_external::freebsd_doc::DIR,
            atlas_external::freebsd_doc::FILE
        ),
        &descriptions(settings),
    )?;
    // ps4libdoc as external/ holds it: no export table, and two known names: the function the
    // views are asked about, so its declaration is ps4-abi decision-14's from the measurement, and the one
    // libc declares.
    for dir in [
        "external/ps4libdoc/system",
        "external/ps4libdoc/system_ex",
        "include/orbis",
    ] {
        std::fs::create_dir_all(dir).map_err(io(dir))?;
    }
    let known = serde_json::json!({
        "schema": atlas_external::ps4libdoc::SCHEMA,
        "source": "none: written for the recording",
        "path": "none",
        "names": {
            nid(TINY_FUNCTION): TINY_FUNCTION,
            nid(TINY_LIBC): TINY_LIBC,
            nid(TINY_LIBC_PARAMS): TINY_LIBC_PARAMS,
            nid(TINY_CLOCK): TINY_CLOCK,
            nid(TINY_CANARY): TINY_CANARY,
            nid(TINY_PASSES): TINY_PASSES,
            nid(TINY_DEVICE): TINY_DEVICE,
            nid(TINY_DEVICE_CALLS[0]): TINY_DEVICE_CALLS[0],
            nid(TINY_DEVICE_CALLS[1]): TINY_DEVICE_CALLS[1],
            nid(TINY_DEVICE_CALLS[2]): TINY_DEVICE_CALLS[2],
            nid(TINY_DEVICE_CALLS[3]): TINY_DEVICE_CALLS[3],
            nid(TINY_DEVICE_CALLS[4]): TINY_DEVICE_CALLS[4],
            // ATL-24: __stack_chk_fail is left by its NID, which is what the fold rests on.
            nid(TINY_GUARD): TINY_GUARD,
            // ATL-100.7: what the copy alone exports.
            nid(TINY_COPY_ERRNO_CALLEE.1): TINY_COPY_ERRNO_CALLEE.1,
            nid(TINY_COPY_DEVICE_INIT.1): TINY_COPY_DEVICE_INIT.1,
        },
    });
    write(
        "external/ps4libdoc/known-names.json",
        &serde_json::to_string_pretty(&known).map_err(|e| e.to_string())?,
    )?;
    // ATL-12: a project file, so the jobs find the store and the firmware it measures at.
    write(
        atlas_project::PROJECT_FILE,
        &project_file(
            &crate::commands::project::running().measuring_digest,
            modules.ps5.is_some(),
        )?,
    )?;
    constants(scratch, settings)
}

/// ATL-100.7 (decision-31): the identity kind's files of PS4 11.00 into measured/ps4, made by
/// atlas-measure from every image of the store's firmware, each library's of the image it is
/// measured from, as `measure --all` makes them.
fn identity() -> Result<(), String> {
    let firmware = atlas_measure::module_cache::firmware_dir(Path::new(STORE), "ps4", "11.00");
    let firmware = firmware.as_path();
    let paths = crate::commands::in_project::store_files(firmware);
    let libraries: std::collections::BTreeMap<String, std::collections::BTreeSet<String>> = [
        ("common", TINY),
        ("common", TINY_CALLER),
        ("priv", TINY_OUTER),
    ]
    .into_iter()
    .map(|(dir, library)| {
        (
            format!("system/{dir}/lib/{library}.sprx"),
            [library.to_string()].into(),
        )
    })
    .collect();
    let made = atlas_measure::identity::file::platform(
        firmware,
        &paths,
        atlas_image::sce::Platform::Ps4,
        "11.00",
        &libraries,
    )?;
    for (rel, text) in &made.files {
        let path = Path::new("measured/ps4").join(rel);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(io(dir.display()))?;
        }
        std::fs::write(&path, text).map_err(io(path.display()))?;
    }
    Ok(())
}

/// tiny's orbatlas.toml: made with `digest`, needing firmware 11.00 of the store, and PS5 7.00
/// where the store holds it (ATL-66.5).
fn project_file(digest: &str, ps5: bool) -> Result<String, String> {
    let mut file = atlas_project::ProjectFile::new(atlas_project::Tool {
        commit: "0".repeat(40),
        measuring_digest: digest.into(),
    });
    file.store.needs = vec!["ps4/firmware/11.00".into()];
    if ps5 {
        file.store.needs.push("ps5/firmware/7.00".into());
    }
    file.to_toml().map_err(|e| e.to_string())
}

/// The directory of tiny's stale project below the scratch directory (ATL-12).
pub const STALE: &str = "stale";

/// What tiny's stale project is shown as.
pub const STALE_ROOT: &str = "tiny-stale";

/// A copy of each file below `from` at the same place below `to`.
fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(io(to.display()))?;
    for entry in std::fs::read_dir(from).map_err(io(from.display()))? {
        let path = entry.map_err(io(from.display()))?.path();
        let dest = to.join(path.file_name().unwrap_or_default());
        if path.is_dir() {
            copy_tree(&path, &dest)?;
        } else {
            std::fs::copy(&path, &dest).map_err(io(path.display()))?;
        }
    }
    Ok(())
}

/// tiny's project made again at `<scratch>/stale` from the one [`build`] made there (ATL-12):
/// its measured/ made with another measuring digest (orbatlas.toml records zeros), and with
/// neither libSceTinyCaller's file, so a library of the store is not measured, nor
/// libSceTinyOuter's, which no image of the store's system/common/lib exports, nor tiny's console
/// run, which is no record `measure --all` reads; beside it the
/// store, the dump and a title (`apps/`, the caller) to add. Made afresh each time.
pub fn stale(scratch: &Path) -> Result<PathBuf, String> {
    let to = scratch.join(STALE);
    if to.exists() {
        std::fs::remove_dir_all(&to).map_err(io(to.display()))?;
    }
    for dir in [
        REPO,
        "store",
        "freebsd",
        "freebsd-older",
        "sce-symbols",
        "dump",
    ] {
        copy_tree(&scratch.join(dir), &to.join(dir))?;
    }
    let apps = to.join("apps");
    std::fs::create_dir_all(&apps).map_err(io(apps.display()))?;
    std::fs::copy(
        scratch.join(format!("dump/system/common/lib/{TINY_CALLER}.sprx")),
        apps.join("caller.sprx"),
    )
    .map_err(io("the title"))?;
    let repo = to.join(REPO);
    for lib in [TINY_CALLER, TINY_OUTER] {
        let path = repo.join(format!("measured/ps4/{lib}"));
        std::fs::remove_dir_all(&path).map_err(io(path.display()))?;
    }
    // The set names what is measured: libSceTinyCaller's member left out with its measurement.
    let set = repo.join(format!("sets/{SET}.list"));
    std::fs::write(&set, set_list(false)).map_err(io(set.display()))?;
    // No console run: tiny's run is no record measure --all regenerates hardware/ from.
    let hardware = repo.join("hardware");
    std::fs::remove_dir_all(&hardware).map_err(io(hardware.display()))?;
    std::fs::create_dir_all(&hardware).map_err(io(hardware.display()))?;
    let file = repo.join(atlas_project::PROJECT_FILE);
    std::fs::write(&file, project_file(&"0".repeat(64), false)?).map_err(io(file.display()))?;
    Ok(to)
}

/// tiny's stale project opened as the desktop opens a project: with what opening it noticed
/// (`Project::check`), the digest's note the one Regenerate sets right.
pub fn open_stale(stale: &Path, settings: &Settings) -> Result<App, String> {
    let repo = stale.join(REPO);
    std::env::set_current_dir(&repo).map_err(io(repo.display()))?;
    let project = atlas_project::Project::open(Path::new(".")).map_err(|e| e.to_string())?;
    let locator = atlas_project::Locator {
        home: None,
        store_var: Some(STORE.into()),
    };
    let found = project.check(&crate::commands::project::running(), &locator);
    let note = found
        .iter()
        .position(|f| matches!(f, atlas_project::Finding::Digest { .. }));
    let notes = found.iter().map(|f| f.to_string()).collect();
    Ok(App::open(
        inputs(settings),
        Some(PathBuf::from(STORE)),
        TINY,
        STALE_ROOT,
    )?
    .noted(notes)
    .regenerable(note))
}

/// The jobs recorded of tiny's stale project, in order, each of the project the ones before it
/// left: refusals naming each field, a firmware and a title added, the library the store holds
/// unmeasured measured, and measured/ regenerated.
pub fn stale_jobs() -> Vec<atlas_api::Job> {
    use atlas_api::Job;
    let firmware = |dump: &str, platform: &str, firmware: &str| Job::AddFirmware {
        dump: dump.into(),
        platform: platform.into(),
        firmware: firmware.into(),
    };
    let measure = |library: &str, firmware: Option<&str>| Job::Measure {
        library: library.into(),
        firmware: firmware.map(str::to_string),
        platform: None,
    };
    vec![
        firmware("../nowhere", "ps4", "9.00"),
        firmware("../dump", "ps3", "9.00"),
        firmware("../dump", "ps4", "9"),
        firmware("../dump", "ps4", "11.00"),
        firmware("../dump", "ps4", "9.00"),
        Job::AddTitle {
            dir: "../nowhere".into(),
            id: Some("tinyapps".into()),
        },
        Job::AddTitle {
            dir: "../apps".into(),
            id: Some("NOT AN ID".into()),
        },
        Job::AddTitle {
            dir: "../apps".into(),
            id: None,
        },
        Job::AddTitle {
            dir: "../apps".into(),
            id: Some("tinyapps".into()),
        },
        measure("libSceTinyNothing", None),
        measure(TINY_CALLER, Some("8.00")),
        measure(TINY_CALLER, None),
        Job::Regenerate,
    ]
}

/// The set of constants [`CONSTANTS`], made through the application and saved as a person makes
/// it: its base `int32_t` (decision-24), FreeBSD 11's `CLOCK_*` taken, a value of the person's on top, bound to `sceTinyTakesMode`'s
/// mode by a reading of the image. Not to the type `clockid_t`, so [`TINY_CLOCK`]'s clock_id is
/// an argument no set names yet (ATL-15).
fn constants(scratch: &Path, settings: &Settings) -> Result<(), String> {
    let mut app = open(scratch, settings)?;
    let mode = atlas_api::FunctionId::base(TINY, atlas_shared::nid(TINY_NAMED_LISTED));
    let listing = app
        .listing(app.revision(), &mode)
        .map_err(|e| e.to_string())?;
    let address = listing
        .lines
        .iter()
        .find_map(|line| line.address)
        .ok_or("tiny's mode has no instruction")?;
    let reading = Source::Reading {
        corpus: None,
        image: "libSceTiny.sprx".into(),
        at: format!("{address:#x}"),
    };
    let (library, name) = (TINY.to_string(), CONSTANTS.to_string());
    let edits = vec![
        Edit::ConstantNew {
            library: library.clone(),
            set: name.clone(),
            kind: SetKind::Enum,
            // decision-24: a set is a type, a typedef of its base; mode is an int32_t.
            base: Some("int32_t".into()),
        },
        Edit::ConstantFrom {
            library: library.clone(),
            set: name.clone(),
            from: Some(Family {
                tree: "11".into(),
                header: "sys/sys/time.h".into(),
                prefix: "CLOCK_".into(),
            }),
        },
        Edit::ConstantValue {
            library: library.clone(),
            set: name.clone(),
            value: 16,
            name: "SCE_CLOCK_EXAMPLE".into(),
            source: reading.clone(),
            name_source: None,
            note: None,
            was: None,
        },
        Edit::ConstantBind {
            library,
            set: name,
            target: BindTarget::Param {
                function: FunctionId::base(TINY, nid("sceTinyTakesMode")),
                param: 0,
            },
            source: reading,
        },
        Edit::Save { confirmed: vec![] },
    ];
    for edit in edits {
        let what = edit.family();
        app.command(Command {
            against: app.revision(),
            edit,
        })
        .map_err(|r| format!("the set of constants: {what} refused: {r}"))?;
    }
    Ok(())
}

/// The directory of tiny's review project below the scratch directory (ATL-51), and what it is
/// shown as.
pub const REVIEW: &str = "review";
pub const REVIEW_ROOT: &str = "tiny-review";

/// The pull requests of tiny's review project, each a branch of its repository off the one commit
/// of `main`:
/// - [`PR_NAME`] names sceTinyTakesPath's parameter anew, every check passing;
/// - [`PR_CONTRADICTION`] adds a function no export's NID is the hash of;
/// - [`PR_MEASURED`] changes a measured file by hand, so it does not reproduce, and
///   [`PR_REGENERATED`] makes measured/ again, so it does;
/// - [`PR_UNMASKED`] adds a console run whose klog holds a user id, and [`PR_MASKED`] the same run
///   cut as the cut masks it;
/// - [`PR_LINK`] adds a names file that is a symbolic link out of the repository;
/// - [`PR_NEW_FILES`] adds [`TINY_CALLER`]'s names/ and annotations/, each a new file with the
///   same own keys (`schema`, `library`), the annotations holding a structure of the image named
///   [`REVIEW_LONG`].
pub const PR_NAME: &str = "pr/name";
/// atl-107.1: a model's source replaces a person's source, with the choice unchanged.
pub const PR_MODEL: &str = "pr/model-reading";
/// A local renamed through the ordinary gate, for the function review's C comparison.
pub const PR_ANNOTATIONS: &str = "pr/annotations";
pub const PR_CONTRADICTION: &str = "pr/contradiction";
pub const PR_MEASURED: &str = "pr/measured";
pub const PR_REGENERATED: &str = "pr/regenerated";
pub const PR_UNMASKED: &str = "pr/unmasked-id";
pub const PR_MASKED: &str = "pr/masked-id";
pub const PR_LINK: &str = "pr/link";
pub const PR_NEW_FILES: &str = "pr/new-files";
/// The structure of the image [`PR_NEW_FILES`] adds: a name longer than the queue column is wide.
pub const REVIEW_LONG: &str = "TinyCallerStateKeptAcrossEverySecondCall";

/// The name [`PR_NAME`] gives sceTinyTakesPath's parameter, and the function
/// [`PR_CONTRADICTION`] adds.
pub const REVIEW_PARAM: &str = "src";
pub const REVIEW_NO_SUCH: &str = "sceTinyNoSuchFunction";
/// The console run the run's pull requests add, and the invented user id its klog prints.
pub const REVIEW_RUN: &str = "2026-10-07-review";
pub const REVIEW_USER_ID: &str = "1234567890";

/// git in `dir` as the review project's commits are made: every GIT_* of this process cleared, no
/// configuration of the person's read, one author at one date, so every commit is the same commit
/// on every machine.
fn review_git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let mut c = atlas_shared::git::git();
    c.arg("-C").arg(dir);
    for setting in [
        "core.hooksPath=/dev/null",
        "commit.gpgsign=false",
        "user.name=orbatlas",
        "user.email=orbatlas@example.invalid",
        "init.defaultBranch=main",
        "core.autocrlf=false",
    ] {
        c.arg("-c").arg(setting);
    }
    let date = "2026-10-07T12:00:00+00:00";
    c.env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_DATE", date)
        .env("GIT_COMMITTER_DATE", date);
    let out = c.args(args).answered().map_err(|e| format!("git: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// `edit` applied to the file `rel` of `repo`, as text.
fn edit_text(repo: &Path, rel: &str, edit: impl Fn(&str) -> String) -> Result<(), String> {
    let path = repo.join(rel);
    let text = std::fs::read_to_string(&path).map_err(io(path.display()))?;
    let after = edit(&text);
    if after == text {
        return Err(format!("{rel}: the edit changed nothing"));
    }
    std::fs::write(&path, after).map_err(io(path.display()))
}

/// A measurement of `repo` as `edit` leaves it, its files written as the measurement writes them but
/// at a digest no code makes (decision-26): an edit by hand is no file `measure --all` keeps, so it
/// makes it again.
fn edit_measured(
    repo: &Path,
    library: &str,
    edit: impl Fn(&mut serde_json::Value),
) -> Result<(), String> {
    let path = repo.join(format!("measured/ps4/{library}"));
    let mut doc = atlas_format::layout::read_library(&path)?;
    edit(&mut doc);
    write_by_hand(&path, &doc, atlas_format::layout::Family::Library)
}

/// sceTinyTakesPath's arity bounded from above, as tiny.c gives it by construction: what
/// [`build`] writes into measured/, and nothing measure --all gives.
fn bounded(doc: &mut serde_json::Value, function: &str) {
    let bound = |v: u64| {
        serde_json::json!({"value": v, "callers": ["tiny.c"], "source": "tiny.c, by construction",
                           "assumes": "tiny.c declares it", "method": "written by the test",
                           "task": "ABI-97"})
    };
    let r = &mut doc["functions"][nid(function)];
    r["arity"]["ceiling"] = bound(1);
    r["float_arity"] = serde_json::json!({"ceiling": bound(0)});
    r["stack_arity"] = serde_json::json!({"ceiling": bound(0)});
}

/// The review run's record and its klog, the user id as `id` writes it.
fn review_run(id: &str) -> (String, String) {
    let record = serde_json::json!({
        "schema": atlas_format::runs::RUN_SCHEMA,
        "run": REVIEW_RUN,
        "log": format!("{REVIEW_RUN}.klog"),
        "firmware": "11.00",
        "title": "TEST00000",
        "custody": "written for the review's tests: no console ran it",
        "targets": {
            "second": {
                "function": TINY_FUNCTION,
                "library": TINY,
                "module": "/system/common/lib/libSceTiny.sprx",
                "arg": 1,
                "method": "two-fills",
                "call": "sceTinyPassesSecond(1, path)",
                "task": "ATL-51"
            }
        }
    });
    let log = format!(
        "10:00:00.000 <118>sce.second  rc 0/0, wrote [0, 4) = 4 bytes; 0 hole(s) totalling 0 \
         bytes   <- a test's line\n10:00:00.001 <118>sce.second  scePadInit rc 0x00000000, user \
         id {id}, handle 3\n"
    );
    (
        serde_json::to_string_pretty(&record).unwrap_or_default(),
        log,
    )
}

/// tiny's project made again at `<scratch>/review` from the one [`build`] made there, as a git
/// repository with pull requests to review (ATL-51): its one commit on `main` is tiny's project
/// with measured/ made by `measure --all` from its store (libSceTinyOuter's file, which no image
/// of the store's system/common/lib exports, and the console run, which measure --all does not
/// read, left out) but for sceTinyTakesPath's arity bounded by hand as [`build`] bounds it; each
/// pull request a branch off it ([`PR_NAME`] and the others). Made afresh each time; the working
/// directory is the review repository when it returns.
pub fn review(scratch: &Path) -> Result<PathBuf, String> {
    let to = scratch.join(REVIEW);
    if to.exists() {
        std::fs::remove_dir_all(&to).map_err(io(to.display()))?;
    }
    for dir in [REPO, "store", "freebsd", "freebsd-older", "sce-symbols"] {
        copy_tree(&scratch.join(dir), &to.join(dir))?;
    }
    let repo = to.join(REPO);
    std::fs::remove_dir_all(repo.join(format!("measured/ps4/{TINY_OUTER}")))
        .map_err(io("libSceTinyOuter's measurement"))?;
    let hardware = repo.join("hardware");
    std::fs::remove_dir_all(&hardware).map_err(io(hardware.display()))?;
    std::fs::create_dir_all(&hardware).map_err(io(hardware.display()))?;
    std::fs::write(hardware.join(".keep"), "").map_err(io(hardware.display()))?;
    std::env::set_current_dir(&repo).map_err(io(repo.display()))?;
    let regenerate = |repo: &Path| -> Result<(), String> {
        let place = crate::commands::jobs::Place::new(repo, Some(&repo.join(STORE)), None, None);
        let mut ctx = place.context()?;
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = crate::commands::jobs::regenerate(
            &mut ctx,
            &mut crate::commands::Io {
                out: &mut out,
                err: &mut err,
            },
        );
        if code != 0 {
            return Err(format!(
                "measure --all over the review project: {}",
                String::from_utf8_lossy(&err)
            ));
        }
        Ok(())
    };
    regenerate(&repo)?;
    edit_measured(&repo, TINY, |d| bounded(d, TINY_PAGE))?;
    review_git(&repo, &["init", "--quiet"])?;
    review_git(&repo, &["add", "--all"])?;
    review_git(&repo, &["commit", "--quiet", "-m", "tiny's project"])?;
    let branch = |name: &str, make: &dyn Fn(&Path) -> Result<(), String>| -> Result<(), String> {
        review_git(&repo, &["checkout", "--quiet", "-b", name, "main"])?;
        make(&repo)?;
        review_git(&repo, &["add", "--all"])?;
        let message = if name == PR_MODEL {
            let run = atlas_api::ModelRun {
                model: "example/model".into(),
                escalations: vec![
                    atlas_api::ModelEscalation {
                        model: "example/first".into(),
                        reason: atlas_api::ModelEscalationReason::LowConfidence {
                            confidence: "0.4".into(),
                            threshold: "0.7".into(),
                        },
                    },
                    atlas_api::ModelEscalation {
                        model: "example/second".into(),
                        reason: atlas_api::ModelEscalationReason::Refusals {
                            count: 2,
                            items: vec!["description".into(), "argument 1".into()],
                        },
                    },
                ],
            };
            format!(
                "data: {TINY} {}\n\nModel: example/model\nPlatform: ps4\nFirmware: 11.00\n{}",
                nid(TINY_PAGE),
                crate::model_batch::model_run_trailer(&run)?
            )
        } else {
            name.into()
        };
        review_git(&repo, &["commit", "--quiet", "-m", &message])?;
        review_git(&repo, &["checkout", "--quiet", "main"])?;
        Ok(())
    };
    let names = format!("names/{TINY}.yaml");
    branch(PR_NAME, &|r| {
        edit_text(r, &names, |t| {
            t.replacen(
                "\"name\": \"path\"",
                &format!("\"name\": \"{REVIEW_PARAM}\""),
                1,
            )
        })
    })?;
    branch(PR_MODEL, &|r| {
        let path = r.join(&names);
        let text = std::fs::read_to_string(&path).map_err(io(path.display()))?;
        let mut doc = atlas_choices::names::read(&text).map_err(|e| e.to_string())?;
        let source = &mut doc["functions"][0]["params"][0]["sources"][0];
        source["kind"] = serde_json::json!("model-reading");
        source["model"] = serde_json::json!("example/model");
        let measured = atlas_format::layout::read_library(&r.join(format!("measured/ps4/{TINY}")))?;
        let session = crate::Session::from_parts(
            crate::NamesPath::new(path.clone())?,
            measured.clone(),
            Some(&text),
        )?;
        let code = crate::code::Code::open(&r.join(STORE), &measured);
        let lines = code.lines(&session, &nid(TINY_PAGE))?;
        let line = lines
            .iter()
            .find(|line| line.address.is_some())
            .ok_or("tiny's model source has no instruction")?;
        source["at"] = serde_json::json!(format!("{:#x}", line.address.unwrap()));
        source["insn"] = serde_json::json!(crate::reading::instruction(line));
        std::fs::write(&path, atlas_choices::names::write(&doc, "")).map_err(io(path.display()))
    })?;
    branch(PR_ANNOTATIONS, &|_| {
        let settings = Settings::located().map_err(|e| e.to_string())?;
        let mut app = App::open(
            inputs(&settings),
            Some(PathBuf::from(STORE)),
            TINY,
            REVIEW_ROOT,
        )?;
        let function = FunctionId::base(TINY, nid(TINY_MERGED));
        let code = app
            .function_c(app.revision(), &function)
            .map_err(|e| e.to_string())?;
        let storage = code
            .lines
            .iter()
            .flat_map(|l| &l.tokens)
            .find_map(|t| match &t.subject {
                Some(atlas_api::Subject::Local { storage }) => Some(storage.clone()),
                _ => None,
            })
            .ok_or("tiny's annotation review has no local")?;
        let local = atlas_api::LocalId {
            function: function.clone(),
            storage,
        };
        let form = app
            .customize_form(app.revision(), &local)
            .map_err(|e| e.to_string())?;
        app.command(Command {
            against: app.revision(),
            edit: Edit::Local(atlas_api::CustomizeLocal {
                local,
                name: "review_counter".into(),
                ty: form.ty,
                array: form.array,
                source: Source::Reading {
                    corpus: None,
                    image: code.image.clone().ok_or("tiny's C has no image")?,
                    at: format!("{:#x}", code.address),
                },
            }),
        })
        .map_err(|e| e.to_string())?;
        let reading = app
            .reading(app.revision(), &function)
            .map_err(|e| e.to_string())?;
        let item = reading
            .items
            .iter()
            .find(|item| !item.settled())
            .ok_or("tiny's annotation review has no open reading item")?;
        app.command(Command {
            against: app.revision(),
            edit: Edit::ReadingOpen {
                function,
                item: item.key.clone(),
                reason: Some("A caller is needed to explain this item.".into()),
                source: Source::Reading {
                    corpus: None,
                    image: code.image.ok_or("tiny's C has no image")?,
                    at: format!("{:#x}", code.address),
                },
            },
        })
        .map_err(|e| e.to_string())?;
        app.command(Command {
            against: app.revision(),
            edit: Edit::Save { confirmed: vec![] },
        })
        .map_err(|e| e.to_string())?;
        Ok(())
    })?;
    branch(PR_CONTRADICTION, &|r| {
        edit_text(r, &names, |t| {
            t.replacen(
                "functions:\n",
                &format!(
                    "functions:\n- function: \"{REVIEW_NO_SUCH}\"\n  returns: \"int32_t\"\n  \
                     sources:\n  - {{\"for\": [\"returns\"], \"kind\": \"measurement\", \"fact\": \
                     \"the synthetic module's own source\"}}\n"
                ),
                1,
            )
        })
    })?;
    branch(PR_MEASURED, &|r| {
        edit_measured(r, TINY, |d| bounded(d, "sceTinyTakesMode"))
    })?;
    branch(PR_REGENERATED, &|r| regenerate(r))?;
    for (pr, id) in [
        (PR_UNMASKED, REVIEW_USER_ID),
        (PR_MASKED, atlas_format::hardware::USER_TOKEN),
    ] {
        branch(pr, &|r| {
            let (record, log) = review_run(id);
            write(
                &r.join(format!("hardware/{REVIEW_RUN}.json"))
                    .display()
                    .to_string(),
                &record,
            )?;
            write(
                &r.join(format!("hardware/{REVIEW_RUN}.klog"))
                    .display()
                    .to_string(),
                &log,
            )
        })?;
    }
    branch(PR_LINK, &|r| {
        let link = r.join("names/libSceTinyLink.yaml");
        #[cfg(unix)]
        std::os::unix::fs::symlink("/etc/hosts", &link).map_err(io(link.display()))?;
        Ok(())
    })?;
    branch(PR_NEW_FILES, &|r| new_files(r))?;
    // ATL-72: the person's own identity, in the repository's configuration, which a commit from
    // the review is made as; and where its first commit is, which opening it puts back.
    review_git(&repo, &["config", "user.name", MINE_AUTHOR_NAME])?;
    review_git(&repo, &["config", "user.email", MINE_AUTHOR_EMAIL])?;
    review_git(&repo, &["update-ref", MINE_START, "HEAD"])?;
    std::fs::create_dir_all(to.join(MINE_HOME)).map_err(io(MINE_HOME))?;
    Ok(to)
}

/// [`PR_NEW_FILES`]: [`TINY_CALLER`]'s names/, its own keys alone, and its annotations/ for the
/// image its measurement names, a structure of the image named [`REVIEW_LONG`] read in it.
fn new_files(repo: &Path) -> Result<(), String> {
    write(
        &repo
            .join(format!("names/{TINY_CALLER}.yaml"))
            .display()
            .to_string(),
        &format!(
            "schema: \"{}\"\nlibrary: \"{TINY_CALLER}\"\n",
            atlas_choices::names::SCHEMA
        ),
    )?;
    let measured =
        atlas_format::layout::read_library(&repo.join(format!("measured/ps4/{TINY_CALLER}")))?;
    let mut doc = atlas_choices::annotations::empty(
        TINY_CALLER,
        measured["image"]["source_path"].as_str().unwrap_or(""),
        measured["image"]["sha256"]
            .as_str()
            .ok_or("the caller's measurement records no sha256")?,
    );
    let reading = |parts: &str| {
        serde_json::json!([{"for": serde_json::from_str::<serde_json::Value>(parts)
            .unwrap_or_default(), "kind": "reading", "image": format!("{TINY_CALLER}.sprx"),
            "at": "0x0"}])
    };
    doc.insert(
        "structures".into(),
        serde_json::json!([{"id":"str_6a27a12b5fc9a0da9f147202a3021a65ce83cdf9e28ae890bbcc3bd59939dbff", "name": REVIEW_LONG, "size": 8,
                            "fields": [{"offset": 0, "size": 8, "name": "state",
                                        "type": "uint64_t",
                                        "sources": reading("[\"name\", \"type\"]")}],
                            "sources": reading("[\"structure\"]")}]),
    );
    write(
        &repo
            .join(format!("annotations/ps4/11.00/{TINY_CALLER}.yaml"))
            .display()
            .to_string(),
        &seed_readings(
            &atlas_choices::annotations::write(
                &doc,
                &atlas_choices::annotations::default_preamble(TINY_CALLER),
            ),
            &measured,
            SET_CALLER,
        )?,
    )
}

/// ATL-72: where the review project's first commit is kept, which [`open_review`] puts `main`
/// back at; the home git is given for a commit from the review (no configuration of the
/// machine's read), its date, and the identity the repository says.
pub const MINE_START: &str = "refs/tiny/start";
pub const MINE_HOME: &str = "home";
pub const MINE_DATE: &str = "2026-10-12T12:00:00+00:00";
pub const MINE_AUTHOR_NAME: &str = "Tiny Owner";
pub const MINE_AUTHOR_EMAIL: &str = "tiny-owner@example.invalid";
/// What the working tree of the review project changes, saved and not committed (ATL-72):
/// sceTinyTakesPath's parameter named [`MINE_PARAM`], an entry taken out of sets/, and a file
/// outside the data that is not tracked ([`MINE_UNTRACKED`]), which the review does not read.
pub const MINE_PARAM: &str = "from_path";
pub const MINE_UNTRACKED: &str = "notes-of-mine.txt";

/// The review project's working tree as [`open_review`] leaves it: `main` at its first commit,
/// every tracked file as that commit has it and nothing untracked under the data, then what the
/// working tree changes (ATL-72) written.
pub fn mine(repo: &Path) -> Result<(), String> {
    review_git(repo, &["checkout", "--quiet", "main"])?;
    review_git(repo, &["reset", "--quiet", "--hard", MINE_START])?;
    let mut clean = vec!["clean", "-q", "-f", "-d", "--"];
    clean.extend(
        crate::commands::review::git::DATA
            .iter()
            .map(|d| d.trim_end_matches('/')),
    );
    review_git(repo, &clean)?;
    edit_text(repo, &format!("names/{TINY}.yaml"), |t| {
        t.replacen(
            "\"name\": \"path\"",
            &format!("\"name\": \"{MINE_PARAM}\""),
            1,
        )
    })?;
    edit_text(repo, &format!("sets/{SET}.list"), |t| {
        t.lines()
            .filter(|l| !l.starts_with(&format!("{TINY}:{TINY_PAGE} ")))
            .map(|l| format!("{l}\n"))
            .collect()
    })?;
    write(
        &repo.join(MINE_UNTRACKED).display().to_string(),
        "a note of the person's, never read by the review\n",
    )
}

/// tiny's review project opened as the desktop opens a project, its working tree as [`mine`]
/// leaves it, a commit from its review given its own home and date.
pub fn open_review(review: &Path, settings: &Settings) -> Result<App, String> {
    let repo = review.join(REPO);
    mine(&repo)?;
    std::env::set_current_dir(&repo).map_err(io(repo.display()))?;
    let home = review
        .join(MINE_HOME)
        .canonicalize()
        .map_err(io(MINE_HOME))?
        .display()
        .to_string();
    let mut inputs = inputs(settings);
    inputs.git_env = vec![
        ("HOME".into(), home.clone()),
        ("XDG_CONFIG_HOME".into(), home),
        ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
        ("GIT_AUTHOR_DATE".into(), MINE_DATE.into()),
        ("GIT_COMMITTER_DATE".into(), MINE_DATE.into()),
    ];
    App::open(inputs, Some(PathBuf::from(STORE)), TINY, REVIEW_ROOT)
        .map(|app| app.with_pull_requests(ReviewPullRequests::default()))
}

/// The review fixture's PR service: local branches stand in for GitHub's open requests.
#[derive(Default)]
pub struct ReviewPullRequests {
    closed: std::collections::BTreeSet<String>,
}

impl crate::model_batch::PullRequests for ReviewPullRequests {
    fn create(&mut self, _: &crate::model_batch::PullRequest) -> Result<String, String> {
        Err("the review fixture opens no new pull request".into())
    }

    fn list(
        &mut self,
        project: &Path,
        _: &dyn Fn() -> bool,
    ) -> Result<Vec<atlas_api::PullRequestHead>, String> {
        [
            PR_NAME,
            PR_MODEL,
            PR_ANNOTATIONS,
            PR_CONTRADICTION,
            PR_NEW_FILES,
        ]
        .into_iter()
        .map(|pr| {
            Ok(atlas_api::PullRequestHead {
                pr: pr.into(),
                title: pr.trim_start_matches("pr/").replace('-', " "),
                head: review_git(project, &["rev-parse", pr])?.trim().to_string(),
                base: String::new(),
                branch: String::new(),
            })
        })
        .collect()
    }
    fn merge(&mut self, project: &Path, pr: &str, head: &str) -> Result<String, String> {
        if !self
            .list(project, &|| false)?
            .iter()
            .any(|p| p.pr == pr && p.head == head)
        {
            return Err("the synthetic pull request head moved or is closed".into());
        }
        self.closed.insert(pr.into());
        Ok(format!("Merged pull request {pr}"))
    }
}

/// The jobs recorded of tiny's review project: a pull request every check passes, one that adds
/// a contradiction, one that adds a library's files, and one named as no pull request is; the working tree reviewed (ATL-72), and
/// committed from its review (each after a review of it, `atlas_fake::replay::ask_jobs`): whole,
/// one commit per library, and with a message whose first line is empty, which is refused.
pub fn review_jobs() -> Vec<atlas_api::Job> {
    use atlas_api::Job;
    vec![
        Job::Review {
            pr: "--upload-pack=x".into(),
        },
        Job::Review { pr: PR_NAME.into() },
        Job::Review {
            pr: PR_MODEL.into(),
        },
        Job::Review {
            pr: PR_ANNOTATIONS.into(),
        },
        Job::Review {
            pr: PR_CONTRADICTION.into(),
        },
        Job::Review {
            pr: PR_NEW_FILES.into(),
        },
        Job::ReviewChanges,
        Job::Commit {
            per_library: false,
            edited: Vec::new(),
        },
        Job::Commit {
            per_library: true,
            edited: Vec::new(),
        },
        Job::Commit {
            per_library: false,
            edited: vec![(0, String::new())],
        },
    ]
}

/// The directory of tiny's project measured on both platforms below the scratch directory
/// (ATL-66.7), and what it is shown as.
pub const BOTH: &str = "both";
pub const BOTH_ROOT: &str = "tiny-both";

/// The function whose PS4 entry PS5's measurement refuses (ATL-66.7), and the floor of integer
/// arguments the test writes into PS5's measurement of it.
pub const TAKE_REFUSED: &str = "sceTinyTakesMode";
pub const TAKE_REFUSED_FLOOR: u64 = 2;
/// The function PS5 names and PS4 does not, which PS4 takes (ATL-66.7).
pub const TAKE_FROM_PS5: &str = "sceTinyStateSet";
/// The function PS5's measurement exports alone (ATL-66.8): a record the test writes there, a
/// copy of [`TAKE_FROM_PS5`]'s, so the platforms' comparison has a function on PS5 only.
pub const ONLY_ON_PS5: &str = "sceTinyOnlyOnPs5";
/// The function PS5 took from PS4 before PS4's entry changed (ATL-70, a take is a copy): PS5's
/// entry is PS4's as ATL-66.7's take wrote it, but for its parameter's name, which PS4's entry
/// changed since.
pub const TAKE_CHANGED: &str = TINY_ERRNO;
/// The parameter's name PS4's entry of [`TAKE_CHANGED`] had when PS5 took it.
pub const TAKE_CHANGED_WAS: &str = "y";

/// tiny's PS5 names (ATL-66.7): [`TAKE_FROM_PS5`], which PS4 has no entry of, and
/// sceTinyTakesBuffer with a parameter of its own name, which PS4 names otherwise, and
/// [`TAKE_CHANGED`] as taken from PS4, in the shape today's take writes it.
fn tiny_ps5_names() -> String {
    let entry = |function: &str, name: &str, ty: &str| {
        format!(
            "- function: \"{function}\"\n  returns: \"int32_t\"\n  params:\n  - {{\"name\": \
             \"{name}\", \"type\": \"{ty}\", \"sources\": [{{\"for\": [\"name\", \"type\"], \
             \"kind\": \"reading\", \"image\": \"libSceTiny.sprx\", \"at\": \"0x0\"}}]}}\n  \
             note: \"PS5's own words\"\n  sources:\n  - {{\"for\": [\"returns\"], \"kind\": \
             \"reading\", \"image\": \"libSceTiny.sprx\", \"at\": \"0x0\"}}\n"
        )
    };
    // ATL-70: PS4's entry as it was taken, `from` after the name, its note and readiness not taken.
    let changed = format!(
        "- function: \"{TAKE_CHANGED}\"\n  from: \"ps4\"\n  returns: \"int32_t\"\n  params:\n  - \
         {{\"name\": \"{TAKE_CHANGED_WAS}\", \"type\": \"int32_t\", \"sources\": [{{\"for\": [\"name\", \
         \"type\"], \"kind\": \"reading\", \"image\": \"libSceTiny.sprx\", \"at\": \"0x0\"}}]}}\n  \
         sources:\n  - {{\"for\": [\"returns\"], \"kind\": \"measurement\", \"fact\": \"the \
         synthetic module's own source\"}}\n"
    );
    format!(
        "schema: \"{}\"\nlibrary: \"{TINY}\"\n\nfunctions:\n{}{}{changed}",
        atlas_choices::names::SCHEMA,
        entry("sceTinyTakesBuffer", "data", "const char *"),
        entry(TAKE_FROM_PS5, "v", "int32_t"),
    )
}

/// tiny's project made again at `<scratch>/both` from the one [`build`] made there, which must
/// hold PS5 7.00 (ATL-66.7, decision-20): libSceTiny measured on PS5 too, from the store's PS5
/// image (no callers), [`TAKE_REFUSED`]'s floor there written by the test as
/// [`TAKE_REFUSED_FLOOR`], [`ONLY_ON_PS5`] measured there alone (ATL-66.8), and PS5's names
/// ([`tiny_ps5_names`]) beside PS4's. Made afresh each time.
pub fn both(scratch: &Path) -> Result<PathBuf, String> {
    let to = scratch.join(BOTH);
    if to.exists() {
        std::fs::remove_dir_all(&to).map_err(io(to.display()))?;
    }
    for dir in [
        REPO,
        "store",
        "freebsd",
        "freebsd-older",
        "sce-symbols",
        "dump",
        "dump5",
    ] {
        copy_tree(&scratch.join(dir), &to.join(dir))?;
    }
    let repo = to.join(REPO);
    let image = to.join("store/ps5/firmware/7.00/system/common/lib/libSceTiny.sprx");
    let options = atlas_measure::ingest::Options {
        library: TINY.into(),
        firmware: Some("7.00".into()),
        ..Default::default()
    };
    let mut measured =
        atlas_measure::ingest::ingest(&image, &options).map_err(|e| format!("{e:?}"))?;
    measured["functions"][nid(TAKE_REFUSED)]["arity"]["floor"] = serde_json::json!({
        "value": TAKE_REFUSED_FLOOR, "source": "tiny.c, by construction",
        "method": "written by the test", "assumes": "PS5's build, as the take's refusal needs it",
        "task": "ATL-66.7"});
    // ATL-66.8: one function on PS5 only, written by the test.
    let mut copy = measured["functions"][nid(TAKE_FROM_PS5)].clone();
    copy["nid"] = nid(ONLY_ON_PS5).into();
    measured["functions"][nid(ONLY_ON_PS5)] = copy;
    write_by_hand(
        &repo.join(format!("measured/ps5/{TINY}")),
        &measured,
        atlas_format::layout::Family::Library,
    )?;
    let file = repo.join(format!("names/ps5/{TINY}.yaml"));
    std::fs::create_dir_all(repo.join("names/ps5")).map_err(io("names/ps5"))?;
    std::fs::write(
        &file,
        seed_readings(&tiny_ps5_names(), &measured, TINY_PAGE)?,
    )
    .map_err(io(file.display()))?;
    Ok(to)
}

/// tiny's project measured on both platforms, open on PS4.
pub fn open_both(both: &Path, settings: &Settings) -> Result<App, String> {
    let repo = both.join(REPO);
    std::env::set_current_dir(&repo).map_err(io(repo.display()))?;
    App::open(
        inputs(settings),
        Some(PathBuf::from(STORE)),
        TINY,
        BOTH_ROOT,
    )
}

/// The set tiny's file (ATL-74): two functions of libSceTiny and, `across` two libraries, one of
/// libSceTinyCaller.
fn set_list(across: bool) -> String {
    let mut text = format!(
        "schema {}\n{TINY}:{TINY_FUNCTION}  written for the recording\n\
         {TINY}:{TINY_PAGE}  written for the recording\n",
        atlas_choices::sets::SCHEMA,
    );
    if across {
        text.push_str(&format!(
            "{TINY_CALLER}:{SET_CALLER}  written for the recording\n"
        ));
    }
    text
}
