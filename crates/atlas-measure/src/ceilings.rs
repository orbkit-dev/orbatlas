// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Arity ceilings from callers. ps4-abi ABI-7, under ps4-abi decision-7.
//!
//! Every caller image that imports the library is asked where it calls each measured function
//! (`callsites.rs`, ps4-abi ABI-19). The function containing each call site is run to it in
//! both `--import-return` modes, and the argument registers at the call are read:
//!
//! - **sound ceiling** = 1 + the highest position that does NOT hold a clobber marker. Only a marker
//!   is positive evidence that the caller did not set a register; everything else may be an
//!   argument, forwarded ones included. At a first call nothing is clobbered, so it is 6 and says
//!   nothing.
//! - **if nothing forwarded** = 1 + the highest position the caller wrote. Shown for a person, never
//!   taken as the ceiling: a forwarded argument above it would make it false.
//!
//! A later call is downstream of what an import returned, so its site counts only when both modes
//! reach it and agree.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use atlas_probe::report::hex_bytes;
use atlas_probe::{
    BufferWrite, CallBuffer, CallSeen, Extend, ImportReturn, Module, ProbeConfig, Prober,
    RegWriter, Region, ResultUse,
};

use atlas_image::callsites;
use atlas_image::sce;

// The parts of this module, each in a file of its own.
mod cache;
mod image;
mod progress;
mod readings;
use atlas_probe::values::compared::End;
use atlas_probe::values::walk::AfterCall;
pub use cache::*;
use image::*;
use progress::*;
pub use readings::*;

/// The caller images, and the orbsdk tool that finds call sites in them.
#[derive(Debug, Clone)]
pub struct Corpus {
    pub images: Vec<PathBuf>,
    /// The directory the images were found under. A call site names its image by the path below
    /// it, so two applications' `eboot.bin` stay apart (ps4-abi decision-10).
    pub root: PathBuf,
    /// How the corpus is named in the file: where the images came from.
    pub name: String,
    /// Report progress on stderr: a line per image, a heartbeat naming what is still running, and a
    /// summary. Never in the output file, which stays the same whatever is printed.
    pub progress: bool,
    /// A directory to keep each image's result in as soon as it is done, so an interrupted sweep
    /// resumes where it stopped. Keyed by everything that decides the result (see `cache_key`), so
    /// a stale entry cannot be read; `None` computes everything.
    pub cache: Option<PathBuf>,
    /// The platform its images are of, as the store files the corpus (`<store>/<platform>/callers`,
    /// `<platform>/firmware`): an image laid out for the other is refused, not mapped with this
    /// one's loader (ps4-abi decision-31, ATL-66.2). [`Corpus::scan`] makes it PS4's.
    pub platform: sce::Platform,
}

impl Corpus {
    /// Every image under `root`, at any depth: a module (`.sprx`, `.prx`) or an application's
    /// `eboot.bin`. Sorted by the path below `root`, which is also how each is named.
    pub fn scan(root: &Path, name: &str) -> Result<Corpus, String> {
        fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
            let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, out)?;
                } else if path.extension().is_some_and(|e| e == "sprx" || e == "prx")
                    || path.file_name().is_some_and(|n| n == "eboot.bin")
                {
                    out.push(path);
                }
            }
            Ok(())
        }
        let mut images = Vec::new();
        walk(root, &mut images)?;
        let mut corpus = Corpus {
            images: Vec::new(),
            root: root.to_path_buf(),
            name: name.to_string(),
            progress: false,
            cache: None,
            platform: sce::Platform::Ps4,
        };
        images.sort_by_key(|p| corpus.label(p));
        corpus.images = images;
        Ok(corpus)
    }

    /// How a call site names its image: the path below the corpus's root, with `/` between parts.
    pub fn label(&self, path: &Path) -> String {
        let below = path.strip_prefix(&self.root).unwrap_or(path);
        below
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/")
    }
}

/// One call site of one measured function, and what running its caller showed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    pub nid: String,
    pub image: String,
    pub image_sha256: String,
    pub function: u64,
    pub at: u64,
    /// Per mode, placeholder then zero: the sound ceiling and the unforwarded reading, when the run
    /// reached the site.
    pub modes: [Option<(usize, usize)>; 2],
    /// Per mode, when the run reached the site: 1 + the highest vector argument register not
    /// holding the clobber marker (ps4-abi ABI-38).
    pub float_modes: [Option<usize>; 2],
    /// Per mode, when the run reached the site: how many eightbytes above rsp the caller wrote since
    /// its previous call (ps4-abi ABI-31).
    pub stack_modes: [Option<usize>; 2],
    /// Nothing the probe emulated returned before this call in any run read here (probe-core's
    /// `CallSeen::after_emulated`), so no import's return can have steered the path to it. Not read
    /// from the clobber set: a caller that rewrites every argument register after a call clears it.
    pub first_call: bool,
    /// What was planted in the run that reached this site, when no ordinary run did (ps4-abi ABI-40).
    pub planted: Option<String>,
    /// What the caller wrote before this call, from the first run to reach it, placeholder mode
    /// first (ps4-abi ABI-24).
    pub detail: Option<Detail>,
    /// Every other call to the library in one run of the caller that was passed the object this
    /// call was passed at some position (ps4-abi ABI-48), in any run that reached this site.
    pub shared: Vec<Shared>,
    /// The imports the run that reached this site called just before and just after it (ps4-abi ABI-54),
    /// from the same run the readings are taken from; `None` when no run reached it.
    pub neighbours: Option<Neighbours>,
    /// The constants the caller loaded into an argument register for this call (ps4-abi ABI-160), from
    /// every run the readings come from, either mode.
    pub constants: Vec<CallConstant>,
    /// What the caller compares the call's result with (ATL-86), read from its code after the call,
    /// not from the run: `None` where its function does not decode.
    pub compared: Option<atlas_probe::values::walk::AfterCall>,
}

/// A constant a caller loaded into an argument register for one call (ps4-abi ABI-160): probe-core's
/// [`atlas_probe::Constant`], with its position and the value the register held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct CallConstant {
    pub position: u8,
    pub value: u64,
    /// 32 or 64: the width the load wrote.
    pub bits: u8,
    /// Module address of the load.
    pub load: u64,
}

/// Every constant `call` holds in an argument register (ps4-abi ABI-160).
pub fn call_constants(call: &CallSeen) -> impl Iterator<Item = CallConstant> + '_ {
    (0..6).filter_map(move |p| {
        call.constants[p].map(|k| CallConstant {
            position: p as u8,
            value: call.values[p],
            bits: k.bits,
            load: k.at,
        })
    })
}

// How many imports each side of a call site [`Neighbours`] keeps (ps4-abi ABI-54).
use atlas_format::schema::USAGE_WINDOW;

/// The imports one run of a caller called around one call site, by NID, in run order: at most
/// [`USAGE_WINDOW`] each side, the nearest last in `before` and first in `after` (ps4-abi ABI-54).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Neighbours {
    pub before: Vec<String>,
    pub after: Vec<String>,
}

/// Per call site in one run, its first occurrence's neighbours among the imports that run called,
/// `imports` naming each import call site's NID. A call the run made that is no import's is not
/// counted, and does not end a window.
pub fn neighbours_in_run(
    calls: &[CallSeen],
    imports: &BTreeMap<u64, String>,
) -> BTreeMap<u64, Neighbours> {
    let order: Vec<(u64, &String)> = calls
        .iter()
        .filter_map(|c| imports.get(&c.at).map(|n| (c.at, n)))
        .collect();
    let mut out = BTreeMap::new();
    for (i, (at, _)) in order.iter().enumerate() {
        out.entry(*at).or_insert_with(|| Neighbours {
            before: order[i.saturating_sub(USAGE_WINDOW)..i]
                .iter()
                .map(|(_, n)| (*n).clone())
                .collect(),
            after: order[i + 1..order.len().min(i + 1 + USAGE_WINDOW)]
                .iter()
                .map(|(_, n)| (*n).clone())
                .collect(),
        });
    }
    out
}

/// One object passed to two calls in one run of their caller (ps4-abi ABI-48): at `position` of this call,
/// and at `other_position` of the call to `nid` at `other_at`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Shared {
    pub position: u8,
    pub nid: String,
    pub other_position: u8,
    pub other_at: u64,
    /// Where the object is: `stack`, `module`, or `argument` (memory the caller was given).
    pub region: String,
}

/// The probe slot a caller plant points reads at (ps4-abi ABI-40). Every read through a pointer returns it
/// under that plant, so two calls passed it share nothing of the caller's own.
const PLANTED_OBJECT_SLOT: u64 = 7;

/// Whether `value` points into the object a plant made up (ps4-abi ABI-40): a value every read returned,
/// not one the caller computed, so it is evidence of nothing about the call (ps4-abi ABI-100).
fn planted_object(value: u64) -> bool {
    atlas_probe::sandbox::Sandbox::probe_slot(value)
        .is_some_and(|(slot, _)| slot == PLANTED_OBJECT_SLOT)
}

/// Per position: an address the caller passed, the planted object's excepted (ps4-abi ABI-100).
pub fn caller_addresses(call: &CallSeen) -> [bool; 6] {
    std::array::from_fn(|p| call.address[p] && !planted_object(call.values[p]))
}

/// Where the object at `position` of `call` is, when it is one a caller can pass twice (ps4-abi ABI-48): an
/// address of the stack, the module, or memory the caller was given. Not a string in the module,
/// which is text rather than an object with a layout; not the thread's block, an import's value, or
/// the object a plant made up.
fn object_region(call: &CallSeen, position: usize) -> Option<&'static str> {
    use atlas_probe::sandbox::{Sandbox, STACK_BASE, STACK_SIZE};
    if !call.address[position]
        || call.thread[position]
        || call.imports[position].is_some()
        || call.strings[position].is_some()
    {
        return None;
    }
    let value = call.values[position];
    if planted_object(value) {
        return None;
    }
    match Sandbox::probe_slot(value) {
        Some(_) => Some("argument"),
        None if (STACK_BASE..STACK_BASE + STACK_SIZE).contains(&value) => Some("stack"),
        None => Some("module"),
    }
}

/// Per call site of `nids` in one run: every other such call passed the same object (ps4-abi ABI-48). A
/// position paired with itself at the same site is not a pair.
fn shared_in_run(
    calls: &[CallSeen],
    nids: &BTreeMap<u64, String>,
) -> BTreeMap<u64, BTreeSet<Shared>> {
    let objects: Vec<(u64, u8, u64, &'static str)> = calls
        .iter()
        .filter(|c| nids.contains_key(&c.at))
        .flat_map(|c| {
            (0..6).filter_map(move |p| {
                object_region(c, p).map(|region| (c.at, p as u8, c.values[p], region))
            })
        })
        .collect();
    let mut out: BTreeMap<u64, BTreeSet<Shared>> = BTreeMap::new();
    for a in &objects {
        for b in &objects {
            if a.2 != b.2 || (a.0, a.1) == (b.0, b.1) {
                continue;
            }
            let Some(nid) = nids.get(&b.0) else { continue };
            out.entry(a.0).or_default().insert(Shared {
                position: a.1,
                nid: nid.clone(),
                other_position: b.1,
                other_at: b.0,
                region: a.3.to_string(),
            });
        }
    }
    out
}

/// Which instruction last wrote each argument register, and what was written where a pointer
/// argument points, when a caller made one call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detail {
    pub writers: [Option<RegWriter>; 6],
    pub buffers: Vec<CallBuffer>,
    /// What the caller first did with the value the call left in `rax` (ps4-abi ABI-28), when the run showed it.
    pub result: Option<ResultUse>,
    /// Per position: an address of the stack, the module or a probe region was there (ps4-abi ABI-41), never
    /// one into the object a plant made up, which every read returned (ps4-abi ABI-100).
    pub address: [bool; 6],
    /// Per position: zero was there.
    pub zero: [bool; 6],
}

impl Site {
    pub fn id(&self) -> String {
        format!("{}:fn_{:x}:{:#x}", self.image, self.function, self.at)
    }

    /// The sound ceiling this site gives, when it counts: reached in both modes and agreeing, or a
    /// first call, which no import's return can reach.
    pub fn accepted(&self) -> Option<usize> {
        match self.modes {
            [Some((a, _)), Some((b, _))] if a == b => Some(a),
            [Some((a, _)), _] | [_, Some((a, _))] if self.first_call => Some(a),
            _ => None,
        }
    }

    /// The float ceiling this site gives, when it counts, by the same rule as [`Self::accepted`].
    pub fn float_accepted(&self) -> Option<usize> {
        match self.float_modes {
            [Some(a), Some(b)] if a == b => Some(a),
            [Some(a), _] | [_, Some(a)] if self.first_call => Some(a),
            _ => None,
        }
    }

    /// The stack ceiling this site gives, when it counts: both modes reached it and agree, or only
    /// one did at a first call.
    pub fn stack_accepted(&self) -> Option<usize> {
        match self.stack_modes {
            [Some(a), Some(b)] if a == b => Some(a),
            [Some(a), _] | [_, Some(a)] if self.first_call => Some(a),
            _ => None,
        }
    }

    pub fn reached(&self) -> bool {
        self.modes.iter().any(Option::is_some)
    }

    /// Both modes reached it and gave the same sound ceiling; `None` when fewer than two reached it.
    pub fn modes_agree(&self) -> Option<bool> {
        match self.modes {
            [Some((a, _)), Some((b, _))] => Some(a == b),
            _ => None,
        }
    }

    pub fn sound(&self) -> Option<usize> {
        self.modes.iter().flatten().map(|m| m.0).max()
    }

    pub fn if_nothing_forwarded(&self) -> Option<usize> {
        self.modes.iter().flatten().map(|m| m.1).max()
    }
}

/// 1 + the highest position not holding a clobber marker, and 1 + the highest position written.
pub fn readings(call: &CallSeen) -> (usize, usize) {
    let sound = (0..6)
        .rev()
        .find(|&p| !call.clobbered[p])
        .map_or(0, |p| p + 1);
    let written = (0..6).rev().find(|&p| call.set[p]).map_or(0, |p| p + 1);
    (sound, written)
}

/// 1 + the highest vector argument register not holding a clobber marker (ps4-abi ABI-38).
pub fn float_reading(call: &CallSeen) -> usize {
    (0..8)
        .rev()
        .find(|&j| !call.xmm_clobbered[j])
        .map_or(0, |j| j + 1)
}

/// What a caller run plants when the ordinary runs reach none of a function's call sites
/// (ps4-abi ABI-40), tried in this order until every site is reached. A game's code tests the state of the
/// object it is a method of before calling out, and a read through a pointer argument returns 0
/// in an ordinary run: planting another value takes the other arm.
type Plant = (&'static str, fn(&mut ProbeConfig));
pub const CALLER_PLANTS: &[Plant] = &[
    ("reads through a pointer argument return 1", |c| {
        c.probe_read_value = 1
    }),
    ("reads through a pointer argument return all ones", |c| {
        c.probe_read_value = u64::MAX
    }),
    (
        "reads through a pointer argument return a pointer to another object, whose methods \
         return 0",
        |c| c.probe_read_value = atlas_probe::sandbox::Sandbox::probe_pointer(PLANTED_OBJECT_SLOT),
    ),
];

/// A caller image whose relocations the sandbox does not all apply, and what the sweep did about it
/// (ps4-abi ABI-95). Recorded for every such image of the corpus, whether or not it calls the library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Incomplete {
    pub image: String,
    pub image_sha256: String,
    /// Relocations of a type probe-core does not apply, by type.
    pub unsupported: BTreeMap<u32, usize>,
    /// Relocations of a type it applies that were applied nowhere.
    pub nowhere: usize,
    /// Not run at all: it has a relocation applied nowhere.
    pub refused: bool,
    /// Call sites of the library left out because a run that reached them read an unapplied
    /// relocation's word: the site's id, its NID, and the words' module addresses.
    pub excluded: Vec<Excluded>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Excluded {
    pub site: String,
    pub nid: String,
    pub read: Vec<u64>,
}

/// One image's part of a sweep: its call sites, and its relocations when some were not applied.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImageSweep {
    pub sites: Vec<Site>,
    pub incomplete: Option<Incomplete>,
}

/// What a sweep found: the call sites, the images that could not be read, and the images whose
/// relocations were incomplete (ps4-abi ABI-95).
#[derive(Debug, Clone, Default)]
pub struct Swept {
    pub sites: Vec<Site>,
    pub problems: Vec<String>,
    pub incomplete: Vec<Incomplete>,
}

/// Every call site of `targets` in the corpus, run and read. Errors reading one image are that
/// image's, returned with it, rather than the sweep's.
pub fn sweep(
    library: &str,
    targets: &BTreeSet<String>,
    corpus: &Corpus,
    base: &ProbeConfig,
) -> Swept {
    // Images are independent, so they run on every core; results are gathered back in image order,
    // which keeps the output the same whatever the scheduling.
    // ⚠ Each worker holds one probe-core sandbox, a flat 1 GiB guest space, so the worker count is
    // what bounds memory: six keeps the peak near 6 GB on a machine with more cores than that.
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get().min(6));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut results: Results = vec![None; corpus.images.len()];
    let slots = std::sync::Mutex::new(&mut results);
    let progress = Progress::new(corpus.images.len(), workers, corpus.progress);
    let alive = std::sync::atomic::AtomicUsize::new(workers);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                sweep_worker(corpus, library, targets, base, &next, &slots, &progress);
                alive.fetch_sub(1, std::sync::atomic::Ordering::Release);
            });
        }
        scope.spawn(|| progress.heartbeat(&alive));
    });
    progress.summary();
    let mut swept = Swept::default();
    for (path, result) in corpus.images.iter().zip(results) {
        match result {
            Some(Ok(found)) => {
                swept.sites.extend(found.sites);
                swept.incomplete.extend(found.incomplete);
            }
            Some(Err(e)) => swept.problems.push(format!("{}: {e}", corpus.label(path))),
            None => swept
                .problems
                .push(format!("{}: not examined", corpus.label(path))),
        }
    }
    swept
}

/// Each image's result, by its index in the corpus, filled in by whichever worker took it.
type Results = Vec<Option<Result<ImageSweep, String>>>;

/// What running one containing function showed at each call site in it, by site address: the
/// sound ceiling, the unforwarded reading, whether nothing had been clobbered yet, the float
/// ceiling, and the stack eightbytes written.
type Readings = BTreeMap<u64, (usize, usize, bool, usize, usize)>;

/// One worker: images off the shared counter until none remain.
fn sweep_worker(
    corpus: &Corpus,
    library: &str,
    targets: &BTreeSet<String>,
    base: &ProbeConfig,
    next: &std::sync::atomic::AtomicUsize,
    slots: &std::sync::Mutex<&mut Results>,
    progress: &Progress,
) {
    loop {
        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let Some(path) = corpus.images.get(i) else {
            break;
        };
        progress.start(i, path);
        let (found, cached) = cached_image(corpus, library, targets, base, path);
        progress.finish(i, &found, cached);
        if let Ok(mut slots) = slots.lock() {
            slots[i] = Some(found);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(set: [bool; 6], clobbered: [bool; 6]) -> CallSeen {
        CallSeen {
            at: 0x10,
            target: None,
            carried: [None; 6],
            set,
            imports: [None; 6],
            clobbered,
            after_emulated: false,
            address: [false; 6],
            thread: [false; 6],
            values: [0; 6],
            strings: Default::default(),
            fields: [None; 6],
            zero: [false; 6],
            xmm_clobbered: [false; 8],
            stack_written: 0,
            writers: [None; 6],
            constants: [None; 6],
            buffers: Vec::new(),
            taint: [None; 6],
        }
    }

    /// ps4-abi ABI-100: the object a plant made up is no address the caller passed; one of the caller's
    /// own arguments, its stack or its module is. The control is the same call with the plant's
    /// pointer replaced by the caller's first argument's.
    #[test]
    fn the_planted_object_is_no_address_a_caller_passed() {
        use atlas_probe::sandbox::{Sandbox, STACK_BASE};
        let mut c = call([true; 6], [false; 6]);
        c.address = [true, true, true, false, false, false];
        c.values = [
            Sandbox::probe_pointer(PLANTED_OBJECT_SLOT),
            Sandbox::probe_pointer(PLANTED_OBJECT_SLOT) + 0x10,
            STACK_BASE + 0x100,
            0,
            0,
            0,
        ];
        assert_eq!(
            [false, false, true, false, false, false],
            caller_addresses(&c)
        );
        c.values[0] = Sandbox::probe_pointer(0);
        assert_eq!(
            [true, false, true, false, false, false],
            caller_addresses(&c)
        );
    }

    #[test]
    fn only_a_clobber_lowers_the_sound_ceiling() {
        // A first call, rdi and rsi written: sound 6, unforwarded 2.
        assert_eq!(
            (6, 2),
            readings(&call([true, true, false, false, false, false], [false; 6]))
        );
        // A later call, rdi and rsi written, rdx..r9 clobbered: sound 2.
        let c = call(
            [true, true, false, false, false, false],
            [false, false, true, true, true, true],
        );
        assert_eq!((2, 2), readings(&c));
        // ⚠ A forwarded rdx (neither set nor clobbered) keeps the bound at 3.
        let f = call(
            [true, true, false, false, false, false],
            [false, false, false, true, true, true],
        );
        assert_eq!((3, 2), readings(&f));
        assert_eq!((0, 0), readings(&call([false; 6], [true; 6])));
    }

    /// ps4-abi ABI-38: the float reading is 1 + the highest vector register not holding the marker, and a
    /// site counts only as the integer reading does.
    #[test]
    fn the_float_reading_is_bounded_by_the_highest_register_not_clobbered() {
        let mut c = call([false; 6], [true; 6]);
        c.xmm_clobbered = [true; 8];
        assert_eq!(0, float_reading(&c));
        c.xmm_clobbered[1] = false;
        assert_eq!(2, float_reading(&c));
        // The control: nothing clobbered, as at a first call, bounds nothing below 8.
        c.xmm_clobbered = [false; 8];
        assert_eq!(8, float_reading(&c));
        let mut s = site([Some((0, 0)), Some((0, 0))], false);
        s.float_modes = [Some(0), Some(0)];
        assert_eq!(Some(0), s.float_accepted());
        s.float_modes = [Some(0), Some(2)];
        assert_eq!(None, s.float_accepted(), "modes that disagree do not count");
        s.float_modes = [Some(0), None];
        assert_eq!(
            None,
            s.float_accepted(),
            "one mode counts only at a first call"
        );
    }

    fn site(modes: [Option<(usize, usize)>; 2], first_call: bool) -> Site {
        Site {
            nid: "n".into(),
            image: "a.sprx".into(),
            image_sha256: "0".repeat(64),
            function: 0x100,
            at: 0x120,
            modes,
            float_modes: [None; 2],
            stack_modes: [None; 2],
            first_call,
            planted: None,
            detail: None,
            shared: Vec::new(),
            neighbours: None,
            constants: Vec::new(),
            compared: None,
        }
    }

    /// ps4-abi ABI-54: A, B, C, D, E, F, G called in one run: D's window is the three before and the three
    /// after, A's has nothing before, and a call to no import neither counts nor ends a window. The
    /// control: the same calls in another order give other windows.
    #[test]
    fn a_sites_neighbours_are_the_imports_the_run_called_around_it_within_the_window() {
        let at = |a: u64| {
            let mut c = call([false; 6], [false; 6]);
            c.at = a;
            c
        };
        let imports: BTreeMap<u64, String> = (0..7u64)
            .map(|i| (0x10 * (i + 1), ((b'A' + i as u8) as char).to_string()))
            .collect();
        let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let mut calls: Vec<CallSeen> = (1..=7u64).map(|i| at(0x10 * i)).collect();
        calls.insert(2, at(0x999));
        let found = neighbours_in_run(&calls, &imports);
        assert_eq!(7, found.len());
        assert_eq!(v(&["A", "B", "C"]), found[&0x40].before);
        assert_eq!(v(&["E", "F", "G"]), found[&0x40].after);
        assert_eq!(v(&[]), found[&0x10].before);
        assert_eq!(v(&["B", "C", "D"]), found[&0x10].after);
        assert_eq!(v(&["A"]), found[&0x20].before, "0x999 is no import's");
        assert!(!found.contains_key(&0x999));
        // A site called again keeps its first occurrence's window.
        calls.push(at(0x10));
        assert_eq!(v(&[]), neighbours_in_run(&calls, &imports)[&0x10].before);
        // The control: reversed, D's neighbours swap sides.
        calls.reverse();
        let found = neighbours_in_run(&calls, &imports);
        assert_eq!(v(&["G", "F", "E"]), found[&0x40].before);
        assert_eq!(v(&["C", "B", "A"]), found[&0x40].after);
    }

    #[test]
    fn a_later_call_counts_only_when_both_modes_reach_it_and_agree() {
        assert_eq!(
            Some(2),
            site([Some((2, 2)), Some((2, 2))], false).accepted()
        );
        assert_eq!(None, site([Some((2, 2)), Some((3, 2))], false).accepted());
        assert_eq!(None, site([Some((2, 2)), None], false).accepted());
        // A first call is immune to what an import returned: one mode is enough.
        assert_eq!(Some(6), site([Some((6, 1)), None], true).accepted());
        assert_eq!(None, site([None, None], false).accepted());
    }

    #[test]
    fn a_cached_site_reads_back_as_itself() {
        for s in [
            site([Some((2, 2)), Some((2, 1))], false),
            site([None, Some((6, 0))], true),
            Site {
                detail: Some(Detail {
                    writers: [
                        Some(RegWriter::Instruction {
                            at: 0x12,
                            bits: 32,
                            source_bits: Some(8),
                        }),
                        Some(RegWriter::Callee { call_at: 0x10 }),
                        Some(RegWriter::Emulated),
                        None,
                        None,
                        None,
                    ],
                    buffers: vec![CallBuffer {
                        position: 1,
                        region: Region::Stack,
                        incomplete: true,
                        writes: vec![BufferWrite {
                            offset: 2,
                            bytes: vec![0x11, 0x22],
                            at: 0x14,
                            in_callee: true,
                            import: true,
                        }],
                    }],
                    result: Some(ResultUse::Read {
                        at: 0x16,
                        bits: 32,
                        extend: Some(Extend::Sign),
                        address: false,
                    }),
                    address: [true, false, false, false, false, false],
                    zero: [false, false, true, false, false, false],
                }),
                shared: vec![Shared {
                    position: 1,
                    nid: "m".into(),
                    other_position: 0,
                    other_at: 0x140,
                    region: "stack".into(),
                }],
                neighbours: Some(Neighbours {
                    before: vec!["a".into(), "b".into()],
                    after: Vec::new(),
                }),
                ..site([Some((6, 2)), None], true)
            },
        ] {
            assert_eq!(Some(s.clone()), site_from_json(&site_to_json(&s)));
        }
        assert_eq!(None, site_from_json(&serde_json::json!({"nid": "x"})));
    }

    /// ps4-abi ABI-48: one stack address at two calls' positions in one run is a pair, both ways; the same
    /// call's position with itself is not. The controls: two addresses, a string, the thread's
    /// block, the plant's object and a call to another library pair nothing.
    #[test]
    fn one_object_at_two_calls_in_one_run_is_a_pair() {
        let stack = atlas_probe::sandbox::STACK_BASE + 0x100;
        let passing = |at: u64, values: [u64; 6], address: [bool; 6]| {
            let mut c = call([true; 6], [false; 6]);
            c.at = at;
            c.values = values;
            c.address = address;
            c
        };
        let one = [true, false, false, false, false, false];
        let two = [false, true, false, false, false, false];
        let nids: BTreeMap<u64, String> = [(0x10, "init".into()), (0x20, "open".into())].into();
        let found = shared_in_run(
            &[
                passing(0x10, [stack, 0, 0, 0, 0, 0], one),
                passing(0x20, [7, stack, 0, 0, 0, 0], two),
            ],
            &nids,
        );
        let pair = |position, nid: &str, other_position, other_at| Shared {
            position,
            nid: nid.into(),
            other_position,
            other_at,
            region: "stack".into(),
        };
        assert_eq!(
            Some(&BTreeSet::from([pair(0, "open", 1, 0x20)])),
            found.get(&0x10)
        );
        assert_eq!(
            Some(&BTreeSet::from([pair(1, "init", 0, 0x10)])),
            found.get(&0x20)
        );
        // Two buffers.
        let found = shared_in_run(
            &[
                passing(0x10, [stack, 0, 0, 0, 0, 0], one),
                passing(0x20, [7, stack + 0x40, 0, 0, 0, 0], two),
            ],
            &nids,
        );
        assert!(found.is_empty(), "{found:?}");
        // The same value that is no object of the caller's, and a call nothing lists.
        let plant = atlas_probe::sandbox::Sandbox::probe_pointer(PLANTED_OBJECT_SLOT);
        for (mark, value) in [
            ("thread", stack),
            ("string", stack),
            ("plant", plant),
            ("unlisted", stack),
        ] {
            let mut a = passing(0x10, [value, 0, 0, 0, 0, 0], one);
            let mut b = passing(0x20, [7, value, 0, 0, 0, 0], two);
            match mark {
                "thread" => (a.thread[0], b.thread[1]) = (true, true),
                "string" => (a.strings[0], b.strings[1]) = (Some("s".into()), Some("s".into())),
                "unlisted" => b.at = 0x30,
                _ => {}
            }
            assert!(shared_in_run(&[a, b], &nids).is_empty(), "{mark}");
        }
        // A position with itself at one site, in two iterations of a loop, is no pair.
        let found = shared_in_run(
            &[
                passing(0x10, [stack, 0, 0, 0, 0, 0], one),
                passing(0x10, [stack, 1, 0, 0, 0, 0], one),
            ],
            &nids,
        );
        assert!(found.is_empty(), "{found:?}");
    }

    /// ⚠ The key is the whole of the cache's safety: each thing that decides a result moves it.
    #[test]
    fn every_input_that_decides_a_result_changes_the_key() {
        let targets: BTreeSet<String> = ["a".to_string()].into();
        let base = ProbeConfig::default();
        let key = cache_key("libkernel", &targets, &base, "sha", "a.sprx");
        assert_eq!(
            key,
            cache_key("libkernel", &targets, &base, "sha", "a.sprx")
        );
        assert_ne!(
            key,
            cache_key("libSceIme", &targets, &base, "sha", "a.sprx")
        );
        assert_ne!(
            key,
            cache_key(
                "libkernel",
                &["b".to_string()].into(),
                &base,
                "sha",
                "a.sprx"
            )
        );
        assert_ne!(
            key,
            cache_key("libkernel", &targets, &base, "other", "a.sprx")
        );
        assert_ne!(
            key,
            cache_key("libkernel", &targets, &base, "sha", "B/a.sprx")
        );
        let budget = ProbeConfig {
            budget: 7,
            ..ProbeConfig::default()
        };
        assert_ne!(
            key,
            cache_key("libkernel", &targets, &budget, "sha", "a.sprx")
        );
        let mut arity = ProbeConfig::default();
        arity.kernel_arity.insert(188, 2);
        assert_ne!(
            key,
            cache_key("libkernel", &targets, &arity, "sha", "a.sprx")
        );
        let off = ProbeConfig {
            clobber_argument_registers: false,
            ..ProbeConfig::default()
        };
        assert_ne!(key, cache_key("libkernel", &targets, &off, "sha", "a.sprx"));
        // ps4-abi ABI-99: the plant decides the run with no caller plant (see `run` in sweep_image).
        let mut plant = ProbeConfig::default();
        plant.plant[1] = Some(0);
        assert_ne!(
            key,
            cache_key("libkernel", &targets, &plant, "sha", "a.sprx")
        );
        for other in [
            ProbeConfig {
                probe_read_value: 7,
                ..ProbeConfig::default()
            },
            ProbeConfig {
                thread_block: !ProbeConfig::default().thread_block,
                ..ProbeConfig::default()
            },
            ProbeConfig {
                stop_at_unapplied: true,
                ..ProbeConfig::default()
            },
        ] {
            assert_ne!(
                key,
                cache_key("libkernel", &targets, &other, "sha", "a.sprx")
            );
        }
    }
}
