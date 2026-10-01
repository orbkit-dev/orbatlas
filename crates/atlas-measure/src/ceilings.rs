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

/// How many imports each side of a call site [`Neighbours`] keeps (ps4-abi ABI-54).
pub const USAGE_WINDOW: usize = 3;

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

/// What the sweep has done, for a person watching it. Only ever written to stderr.
struct Progress {
    on: bool,
    total: usize,
    workers: usize,
    started: std::time::Instant,
    state: std::sync::Mutex<ProgressState>,
}

#[derive(Default)]
struct ProgressState {
    done: usize,
    sites: usize,
    functions: usize,
    running: BTreeMap<usize, (String, std::time::Instant)>,
    /// Seconds per finished image that imported something, with its name.
    timed: Vec<(f64, String)>,
}

impl Progress {
    fn new(total: usize, workers: usize, on: bool) -> Progress {
        if on {
            eprintln!("sweep: {total} caller image(s) on {workers} worker(s)");
        }
        Progress {
            on,
            total,
            workers,
            started: std::time::Instant::now(),
            state: Default::default(),
        }
    }

    fn start(&self, i: usize, path: &Path) {
        if let Ok(mut st) = self.state.lock() {
            st.running
                .insert(i, (display_name(path), std::time::Instant::now()));
        }
    }

    fn finish(&self, i: usize, found: &Result<ImageSweep, String>, cached: bool) {
        let Ok(mut st) = self.state.lock() else {
            return;
        };
        let Some((name, since)) = st.running.remove(&i) else {
            return;
        };
        let took = since.elapsed().as_secs_f64();
        st.done += 1;
        let (sites, functions) = match found {
            Ok(v) => (
                v.sites.len(),
                v.sites
                    .iter()
                    .map(|s| s.function)
                    .collect::<BTreeSet<_>>()
                    .len(),
            ),
            Err(_) => (0, 0),
        };
        st.sites += sites;
        st.functions += functions;
        if sites > 0 || found.is_err() {
            st.timed.push((took, name.clone()));
        }
        if !self.on || (sites == 0 && found.is_ok()) {
            return;
        }
        let elapsed = self.started.elapsed().as_secs_f64();
        let rate = st.done as f64 / elapsed.max(1e-9);
        let eta = (self.total - st.done) as f64 / rate.max(1e-9);
        let what = match found {
            Ok(_) if cached => format!("{sites} site(s) in {functions} function(s), from cache"),
            Ok(_) => format!("{sites} site(s) in {functions} function(s)"),
            Err(e) => format!("FAILED: {e}"),
        };
        eprintln!(
            "[{:>3}/{}] {took:>7.2}s  {name}: {what}  | {elapsed:.0}s elapsed, {rate:.1} image/s, \
             ~{eta:.0}s left, {} site(s) so far",
            st.done, self.total, st.sites
        );
    }

    /// Every 20 s while images remain: what is still running, and for how long. The slow tail is
    /// where the time goes, and this names it while it is happening.
    fn heartbeat(&self, alive: &std::sync::atomic::AtomicUsize) {
        let mut last = std::time::Instant::now();
        loop {
            std::thread::sleep(std::time::Duration::from_millis(250));
            let Ok(st) = self.state.lock() else { return };
            if st.done >= self.total || alive.load(std::sync::atomic::Ordering::Acquire) == 0 {
                return;
            }
            if !self.on || last.elapsed().as_secs() < 20 {
                continue;
            }
            last = std::time::Instant::now();
            let running: Vec<String> = st
                .running
                .values()
                .map(|(name, since)| format!("{name} {:.0}s", since.elapsed().as_secs_f64()))
                .collect();
            eprintln!(
                "  … {}/{} done, {:.0}s elapsed, running: {}",
                st.done,
                self.total,
                self.started.elapsed().as_secs_f64(),
                running.join(", ")
            );
        }
    }

    fn summary(&self) {
        let Ok(st) = self.state.lock() else { return };
        if !self.on {
            return;
        }
        let elapsed = self.started.elapsed().as_secs_f64();
        let busy: f64 = st.timed.iter().map(|t| t.0).sum();
        let mut slowest = st.timed.clone();
        slowest.sort_by(|a, b| b.0.total_cmp(&a.0));
        let top: Vec<String> = slowest
            .iter()
            .take(5)
            .map(|(t, n)| format!("{n} {t:.1}s"))
            .collect();
        eprintln!(
            "sweep: {} image(s) in {elapsed:.1}s on {} worker(s), {} with call sites; {} site(s) in \
             {} function(s); {busy:.1}s of image time, {:.2}s per image that had sites; slowest: {}",
            st.done,
            self.workers,
            st.timed.len(),
            st.sites,
            st.functions,
            busy / (st.timed.len().max(1) as f64),
            top.join(", ")
        );
    }
}

/// Everything that decides an image's result: the measuring code and the emulator it runs on, the
/// library and the NIDs asked about, the image's own bytes, and the probe's configuration, all of
/// it, so a field added to [`ProbeConfig`] enters the key without anyone remembering to (ps4-abi ABI-99).
/// A change to any of them is a different key, so an entry written under another is never read.
fn cache_key(
    library: &str,
    targets: &BTreeSet<String>,
    base: &ProbeConfig,
    image_sha: &str,
    image_name: &str,
) -> String {
    // The name is in the key because a site carries it: the same bytes under another path are
    // another site.
    let material = format!(
        "ps4-abi sweep 15\n{}\n{}\n{library}\n{}\n{image_sha}\n{image_name}\n{base:?}",
        crate::ingest::MEASURING_DIGEST,
        atlas_probe::report::X86JIT_REVISION,
        targets.iter().cloned().collect::<Vec<_>>().join(","),
    );
    atlas_shared::sha256(material.as_bytes())
}

fn site_to_json(s: &Site) -> serde_json::Value {
    let mode = |m: Option<(usize, usize)>| m.map(|(a, b)| serde_json::json!([a, b]));
    serde_json::json!({
        "nid": s.nid, "image": s.image, "image_sha256": s.image_sha256, "function": s.function,
        "at": s.at, "modes": [mode(s.modes[0]), mode(s.modes[1])], "float_modes": s.float_modes, "stack_modes": s.stack_modes,
        "first_call": s.first_call, "planted": s.planted,
        "detail": s.detail.as_ref().map(detail_to_json),
        "shared": s.shared.iter().map(|x| serde_json::json!([x.position, x.nid, x.other_position, x.other_at, x.region])).collect::<Vec<_>>(),
        "neighbours": s.neighbours.as_ref().map(|n| serde_json::json!([n.before, n.after])),
        "constants": s.constants.iter().map(|c| serde_json::json!([c.position, c.value, c.bits, c.load])).collect::<Vec<_>>(),
    })
}

/// What `measured/` records of a corpus's incomplete relocations (ps4-abi ABI-95): every image whose
/// relocations the sandbox does not all apply, and what the sweep did with it.
pub fn incomplete_record(incomplete: &[Incomplete]) -> serde_json::Value {
    serde_json::json!({
        "task": "ABI-95",
        "method": "each caller image's relocations applied as probe-core applies them; a relocation of \
                   a type it does not apply, or of one it applies that lands nowhere (a symbol past \
                   its import region, or a target nothing maps), leaves the file's bytes where a \
                   loader would have written a word, and every run watches reads of those words",
        "rule": "an image with a relocation applied nowhere is not run; in one whose other \
                 relocations are all applied, a call site is left out when a run its readings come \
                 from read an unapplied relocation's word, and every other site counts",
        "images": incomplete.iter().map(incomplete_to_json).collect::<Vec<_>>(),
    })
}

/// An image's incomplete relocations, as `measured/` and the cache write them (ps4-abi ABI-95).
pub fn incomplete_to_json(i: &Incomplete) -> serde_json::Value {
    serde_json::json!({
        "image": i.image,
        "image_sha256": i.image_sha256,
        "not_applied_by_type": i.unsupported.iter().map(|(t, n)| (t.to_string(), serde_json::json!(n))).collect::<serde_json::Map<_, _>>(),
        "applied_nowhere": i.nowhere,
        "refused": i.refused,
        "excluded_sites": i.excluded.iter().map(|e| serde_json::json!({
            "site": e.site,
            "nid": e.nid,
            "read": e.read.iter().map(|a| format!("{a:#x}")).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
}

fn incomplete_from_json(v: &serde_json::Value) -> Option<Incomplete> {
    Some(Incomplete {
        image: v["image"].as_str()?.to_string(),
        image_sha256: v["image_sha256"].as_str()?.to_string(),
        unsupported: v["not_applied_by_type"]
            .as_object()?
            .iter()
            .map(|(t, n)| Some((t.parse().ok()?, n.as_u64()? as usize)))
            .collect::<Option<_>>()?,
        nowhere: v["applied_nowhere"].as_u64()? as usize,
        refused: v["refused"].as_bool()?,
        excluded: v["excluded_sites"]
            .as_array()?
            .iter()
            .map(|e| {
                Some(Excluded {
                    site: e["site"].as_str()?.to_string(),
                    nid: e["nid"].as_str()?.to_string(),
                    read: e["read"]
                        .as_array()?
                        .iter()
                        .map(hex_u64)
                        .collect::<Option<_>>()?,
                })
            })
            .collect::<Option<_>>()?,
    })
}

fn image_to_json(r: &ImageSweep) -> serde_json::Value {
    serde_json::json!({
        "sites": r.sites.iter().map(site_to_json).collect::<Vec<_>>(),
        "incomplete": r.incomplete.as_ref().map(incomplete_to_json),
    })
}

fn image_from_json(v: &serde_json::Value) -> Option<ImageSweep> {
    Some(ImageSweep {
        sites: v["sites"]
            .as_array()?
            .iter()
            .map(site_from_json)
            .collect::<Option<_>>()?,
        incomplete: match &v["incomplete"] {
            serde_json::Value::Null => None,
            i => Some(incomplete_from_json(i)?),
        },
    })
}

fn site_from_json(v: &serde_json::Value) -> Option<Site> {
    let mode = |m: &serde_json::Value| -> Option<Option<(usize, usize)>> {
        if m.is_null() {
            return Some(None);
        }
        Some(Some((m[0].as_u64()? as usize, m[1].as_u64()? as usize)))
    };
    let float_mode = |m: &serde_json::Value| -> Option<Option<usize>> {
        if m.is_null() {
            return Some(None);
        }
        Some(Some(m.as_u64()? as usize))
    };
    Some(Site {
        nid: v["nid"].as_str()?.to_string(),
        image: v["image"].as_str()?.to_string(),
        image_sha256: v["image_sha256"].as_str()?.to_string(),
        function: v["function"].as_u64()?,
        at: v["at"].as_u64()?,
        modes: [mode(&v["modes"][0])?, mode(&v["modes"][1])?],
        float_modes: [
            float_mode(&v["float_modes"][0])?,
            float_mode(&v["float_modes"][1])?,
        ],
        stack_modes: [
            float_mode(&v["stack_modes"][0])?,
            float_mode(&v["stack_modes"][1])?,
        ],
        first_call: v["first_call"].as_bool()?,
        planted: match &v["planted"] {
            serde_json::Value::Null => None,
            p => Some(p.as_str()?.to_string()),
        },
        detail: match &v["detail"] {
            serde_json::Value::Null => None,
            d => Some(detail_from_json(d)?),
        },
        shared: v["shared"]
            .as_array()?
            .iter()
            .map(|x| {
                Some(Shared {
                    position: u8::try_from(x[0].as_u64()?).ok()?,
                    nid: x[1].as_str()?.to_string(),
                    other_position: u8::try_from(x[2].as_u64()?).ok()?,
                    other_at: x[3].as_u64()?,
                    region: x[4].as_str()?.to_string(),
                })
            })
            .collect::<Option<Vec<_>>>()?,
        neighbours: match &v["neighbours"] {
            serde_json::Value::Null => None,
            n => {
                let list = |side: &serde_json::Value| {
                    side.as_array()?
                        .iter()
                        .map(|x| x.as_str().map(str::to_string))
                        .collect::<Option<Vec<_>>>()
                };
                Some(Neighbours {
                    before: list(&n[0])?,
                    after: list(&n[1])?,
                })
            }
        },
        constants: v["constants"]
            .as_array()?
            .iter()
            .map(|c| {
                Some(CallConstant {
                    position: u8::try_from(c[0].as_u64()?).ok()?,
                    value: c[1].as_u64()?,
                    bits: u8::try_from(c[2].as_u64()?).ok()?,
                    load: c[3].as_u64()?,
                })
            })
            .collect::<Option<Vec<_>>>()?,
    })
}

/// An image's sites from the cache when an entry for exactly this input exists, else computed and
/// written there at once. An unreadable entry is recomputed, never trusted; a failure is not kept.
fn cached_image(
    corpus: &Corpus,
    library: &str,
    targets: &BTreeSet<String>,
    base: &ProbeConfig,
    path: &Path,
) -> (Result<ImageSweep, String>, bool) {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => return (Err(e.to_string()), false),
    };
    // ⚠ A panic in one image — a defect in the probe, found by some function nobody has run
    // before — is that image's reported failure, never a lost worker and a hung sweep.
    let measure = || {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            sweep_image(library, targets, base, &corpus.label(path), &bytes)
        }))
        .unwrap_or_else(|p| {
            let why = p
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default();
            Err(format!("the probe panicked: {why}"))
        })
    };
    let Some(dir) = &corpus.cache else {
        return (measure(), false);
    };
    let key = cache_key(
        library,
        targets,
        base,
        &atlas_shared::sha256(&bytes),
        &corpus.label(path),
    );
    let file = dir.join(format!("{key}.json"));
    if let Some(found) = std::fs::read_to_string(&file)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| image_from_json(&v))
    {
        return (Ok(found), true);
    }
    let found = measure();
    if let Ok(found) = &found {
        let text = image_to_json(found).to_string();
        let tmp = dir.join(format!("{key}.tmp{}", std::process::id()));
        if std::fs::create_dir_all(dir).is_ok() && std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, &file);
        }
    }
    (found, false)
}

fn display_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

fn sweep_image(
    library: &str,
    targets: &BTreeSet<String>,
    base: &ProbeConfig,
    name: &str,
    bytes: &[u8],
) -> Result<ImageSweep, String> {
    let sha = atlas_shared::sha256(bytes);
    let elf = sce::unwrap_self(bytes.to_vec())?;
    let bytes = elf.as_slice();
    let image = callsites::Image::parse(bytes)?;
    let module = Module::parse_with(bytes, &sce::load_spec()).map_err(|e| e.to_string())?;
    // ps4-abi ABI-95: an image with a relocation applied nowhere is not run; one whose relocations of a
    // type probe-core does not apply are incomplete is run, and a site is left out only where a run
    // that reached it read such a word.
    let gaps = sce::relocation_gaps(&module)?;
    let mut incomplete = (!gaps.complete()).then(|| Incomplete {
        image: name.to_string(),
        image_sha256: sha.clone(),
        unsupported: gaps.unsupported.clone(),
        nowhere: gaps.nowhere,
        refused: gaps.nowhere > 0,
        excluded: Vec::new(),
    });
    if gaps.nowhere > 0 {
        return Ok(ImageSweep {
            sites: Vec::new(),
            incomplete,
        });
    }
    let wanted: BTreeSet<usize> = image
        .imports
        .iter()
        .enumerate()
        .filter(|(_, e)| e.library.as_deref() == Some(library) && targets.contains(&e.nid))
        .map(|(i, _)| i)
        .collect();
    if wanted.is_empty() {
        return Ok(ImageSweep {
            sites: Vec::new(),
            incomplete,
        });
    }
    // Every import's call sites, of any library: the calls a run's window counts (ps4-abi ABI-54).
    let every: BTreeSet<usize> = (0..image.imports.len()).collect();
    let all_sites = image.sites(&every);
    let import_calls: BTreeMap<u64, String> = all_sites
        .iter()
        .filter(|s| matches!(s.class, callsites::Class::Call | callsites::Class::Indirect))
        .map(|s| (s.at, image.imports[s.import].nid.clone()))
        .collect();
    let listed: Vec<(String, u64, Option<u64>)> = all_sites
        .into_iter()
        .filter(|s| s.class == callsites::Class::Call && wanted.contains(&s.import))
        .map(|s| {
            (
                image.imports[s.import].nid.clone(),
                s.at,
                s.function.map(|f| f.0),
            )
        })
        .collect();
    let name = name.to_string();

    // Each containing function is run once per mode, and every site in it read from that run. A
    // site no ordinary run reached is tried again under each plant in turn (ps4-abi ABI-40).
    let functions: BTreeSet<u64> = listed.iter().filter_map(|s| s.2).collect();
    let mut calls: BTreeMap<(u64, usize, usize), Readings> = BTreeMap::new();
    // Keyed by the plant too: a site's detail comes from the run its readings come from (ps4-abi ABI-100).
    let mut details: BTreeMap<(u64, usize, usize, u64), Detail> = BTreeMap::new();
    // ps4-abi ABI-48: which listed calls were passed one object in one run, by site.
    let nids: BTreeMap<u64, String> = listed.iter().map(|s| (s.1, s.0.clone())).collect();
    let mut shared: BTreeMap<u64, BTreeSet<Shared>> = BTreeMap::new();
    // ps4-abi ABI-54: per run, as `details` keys it, each site's neighbouring imports.
    let mut windows: BTreeMap<(u64, usize, usize, u64), Neighbours> = BTreeMap::new();
    // ps4-abi ABI-160: per run, as `calls` keys it with the site, the constants in its argument registers.
    let mut constants: BTreeMap<(u64, usize, u64), BTreeSet<CallConstant>> = BTreeMap::new();
    // ps4-abi ABI-95: per run, as `calls` keys it, the unapplied relocations' words it read. Such a run
    // still says which sites it reached; nothing else of it is kept.
    let mut tainted: BTreeMap<(u64, usize, usize), Vec<u64>> = BTreeMap::new();
    let mut prober = Prober::new(&module);
    let mut run =
        |function: u64, plant: usize, calls: &mut BTreeMap<(u64, usize, usize), Readings>| {
            for (mode, import_return) in [ImportReturn::Placeholder, ImportReturn::Zero]
                .into_iter()
                .enumerate()
            {
                let mut config = ProbeConfig {
                    import_return,
                    trace_calls: true,
                    ..base.clone()
                };
                if let Some((_, apply)) = CALLER_PLANTS
                    .get(plant.wrapping_sub(1))
                    .filter(|_| plant > 0)
                {
                    apply(&mut config);
                }
                let Ok(sig) = prober.probe(function, &config) else {
                    continue;
                };
                let clean = sig.unapplied_reads.is_empty();
                if clean {
                    for (at, found) in shared_in_run(&sig.calls, &nids) {
                        shared.entry(at).or_default().extend(found);
                    }
                    for (at, n) in neighbours_in_run(&sig.calls, &import_calls) {
                        if nids.contains_key(&at) {
                            windows.entry((function, mode, plant, at)).or_insert(n);
                        }
                    }
                    for call in sig.calls.iter().filter(|c| nids.contains_key(&c.at)) {
                        constants
                            .entry((function, plant, call.at))
                            .or_default()
                            .extend(call_constants(call));
                    }
                } else {
                    tainted.insert((function, mode, plant), sig.unapplied_reads.clone());
                }
                let seen = calls.entry((function, mode, plant)).or_default();
                for call in &sig.calls {
                    let (sound, written) = readings(call);
                    if clean {
                        details
                            .entry((function, mode, plant, call.at))
                            .or_insert_with(|| Detail {
                                writers: call.writers,
                                buffers: call.buffers.clone(),
                                result: sig
                                    .call_results
                                    .iter()
                                    .find(|r| r.call_at == call.at)
                                    .map(|r| r.used),
                                address: caller_addresses(call),
                                zero: call.zero,
                            });
                    }
                    // ps4-abi ABI-100: probe-core's own record, not the clobber set, which a caller that
                    // rewrote all six registers after a call leaves empty.
                    let first = !call.after_emulated;
                    let float = float_reading(call);
                    let entry = seen.entry(call.at).or_insert((
                        sound,
                        written,
                        first,
                        float,
                        call.stack_written,
                    ));
                    // Several runs may reach one site: the highest reading is the sound one.
                    entry.0 = entry.0.max(sound);
                    entry.1 = entry.1.max(written);
                    entry.2 &= first;
                    entry.3 = entry.3.max(float);
                    entry.4 = entry.4.max(call.stack_written);
                }
            }
        };
    let reached = |calls: &BTreeMap<(u64, usize, usize), Readings>, function: u64, at: u64| {
        (0..=CALLER_PLANTS.len()).find(|&plant| {
            (0..2).any(|mode| {
                calls
                    .get(&(function, mode, plant))
                    .is_some_and(|m| m.contains_key(&at))
            })
        })
    };
    for &function in &functions {
        run(function, 0, &mut calls);
        for plant in 1..=CALLER_PLANTS.len() {
            let missing = listed
                .iter()
                .any(|s| s.2 == Some(function) && reached(&calls, function, s.1).is_none());
            if !missing {
                break;
            }
            run(function, plant, &mut calls);
        }
    }
    let mut out = Vec::new();
    for (nid, at, function) in listed {
        let Some(function) = function else { continue };
        let plant = reached(&calls, function, at).unwrap_or(0);
        let read = |mode: usize| {
            calls
                .get(&(function, mode, plant))
                .and_then(|m| m.get(&at))
                .copied()
        };
        let (placeholder, zero) = (read(0), read(1));
        // ps4-abi ABI-95: a run the readings come from read a word no loader left there.
        let words: BTreeSet<u64> = [(0, placeholder), (1, zero)]
            .iter()
            .filter(|(_, r)| r.is_some())
            .filter_map(|(mode, _)| tainted.get(&(function, *mode, plant)))
            .flatten()
            .copied()
            .collect();
        if !words.is_empty() {
            if let Some(incomplete) = incomplete.as_mut() {
                incomplete.excluded.push(Excluded {
                    site: format!("{name}:fn_{function:x}:{at:#x}"),
                    nid,
                    read: words.into_iter().collect(),
                });
            }
            continue;
        }
        let first_call = [placeholder, zero].iter().flatten().all(|r| r.2)
            && (placeholder.is_some() || zero.is_some());
        out.push(Site {
            nid,
            image: name.clone(),
            image_sha256: sha.clone(),
            function,
            at,
            modes: [placeholder.map(|r| (r.0, r.1)), zero.map(|r| (r.0, r.1))],
            float_modes: [placeholder.map(|r| r.3), zero.map(|r| r.3)],
            stack_modes: [placeholder.map(|r| r.4), zero.map(|r| r.4)],
            first_call,
            planted: (plant > 0).then(|| CALLER_PLANTS[plant - 1].0.to_string()),
            detail: details
                .get(&(function, 0, plant, at))
                .or_else(|| details.get(&(function, 1, plant, at)))
                .cloned(),
            shared: shared
                .get(&at)
                .map(|s| s.iter().cloned().collect())
                .unwrap_or_default(),
            // The run the readings come from: the placeholder mode's, else the zero mode's.
            neighbours: windows
                .get(&(function, 0, plant, at))
                .or_else(|| windows.get(&(function, 1, plant, at)))
                .cloned(),
            constants: constants
                .get(&(function, plant, at))
                .map(|c| c.iter().copied().collect())
                .unwrap_or_default(),
        });
    }
    Ok(ImageSweep {
        sites: out,
        incomplete,
    })
}

/// A register's last writer, as `measured/` and the cache write it.
pub fn writer_to_json(w: &RegWriter) -> serde_json::Value {
    match *w {
        RegWriter::Instruction {
            at,
            bits,
            source_bits,
        } => {
            serde_json::json!({"by": "instruction", "at": format!("{at:#x}"), "bits": bits, "source_bits": source_bits})
        }
        RegWriter::Callee { call_at } => {
            serde_json::json!({"by": "callee", "call_at": format!("{call_at:#x}")})
        }
        RegWriter::Emulated => serde_json::json!({"by": "emulated_call"}),
    }
}

fn hex_u64(v: &serde_json::Value) -> Option<u64> {
    u64::from_str_radix(v.as_str()?.strip_prefix("0x")?, 16).ok()
}

fn writer_from_json(v: &serde_json::Value) -> Option<RegWriter> {
    Some(match v["by"].as_str()? {
        "instruction" => RegWriter::Instruction {
            at: hex_u64(&v["at"])?,
            bits: u8::try_from(v["bits"].as_u64()?).ok()?,
            source_bits: match &v["source_bits"] {
                serde_json::Value::Null => None,
                b => Some(u8::try_from(b.as_u64()?).ok()?),
            },
        },
        "callee" => RegWriter::Callee {
            call_at: hex_u64(&v["call_at"])?,
        },
        "emulated_call" => RegWriter::Emulated,
        _ => return None,
    })
}

fn detail_to_json(d: &Detail) -> serde_json::Value {
    serde_json::json!({
        "result": d.result.as_ref().map(result_to_json),
        "address": d.address,
        "zero": d.zero,
        "writers": d.writers.iter().map(|w| w.as_ref().map(writer_to_json)).collect::<Vec<_>>(),
        "buffers": d.buffers.iter().map(|b| serde_json::json!({
            "position": b.position,
            "region": match b.region { Region::Stack => "stack", Region::Module => "module" },
            "incomplete": b.incomplete,
            "writes": b.writes.iter().map(|w| serde_json::json!([w.offset, hex_bytes(&w.bytes), w.at, w.in_callee, w.import])).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
}

fn detail_from_json(v: &serde_json::Value) -> Option<Detail> {
    let list = v["writers"].as_array()?;
    if list.len() != 6 {
        return None;
    }
    let mut writers = [None; 6];
    for (slot, w) in writers.iter_mut().zip(list) {
        *slot = match w {
            serde_json::Value::Null => None,
            w => Some(writer_from_json(w)?),
        };
    }
    let mut buffers = Vec::new();
    for b in v["buffers"].as_array()? {
        let mut writes = Vec::new();
        for w in b["writes"].as_array()? {
            let text = w[1].as_str()?;
            let bytes = (0..text.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
                .collect::<Option<Vec<u8>>>()?;
            writes.push(BufferWrite {
                offset: w[0].as_u64()?,
                bytes,
                at: w[2].as_u64()?,
                in_callee: w[3].as_bool()?,
                import: w[4].as_bool()?,
            });
        }
        buffers.push(CallBuffer {
            position: u8::try_from(b["position"].as_u64()?).ok()?,
            region: match b["region"].as_str()? {
                "stack" => Region::Stack,
                "module" => Region::Module,
                _ => return None,
            },
            incomplete: b["incomplete"].as_bool()?,
            writes,
        });
    }
    let result = match &v["result"] {
        serde_json::Value::Null => None,
        r => Some(result_from_json(r)?),
    };
    let flags = |key: &str| -> Option<[bool; 6]> {
        let list = v[key].as_array()?;
        let mut out = [false; 6];
        for (slot, b) in out.iter_mut().zip(list) {
            *slot = b.as_bool()?;
        }
        (list.len() == 6).then_some(out)
    };
    Some(Detail {
        writers,
        buffers,
        result,
        address: flags("address")?,
        zero: flags("zero")?,
    })
}

/// A call's value's first use, as `measured/` and the cache write it (ps4-abi ABI-28).
pub fn result_to_json(u: &ResultUse) -> serde_json::Value {
    match *u {
        ResultUse::Read {
            at,
            bits,
            extend,
            address,
        } => serde_json::json!({
            "by": "read", "at": format!("{at:#x}"), "bits": bits,
            "extend": extend.map(|e| match e { Extend::Sign => "sign", Extend::Zero => "zero" }),
            "address": address,
        }),
        ResultUse::Overwritten { at } => {
            serde_json::json!({"by": "overwritten", "at": format!("{at:#x}")})
        }
        ResultUse::Returned { at } => {
            serde_json::json!({"by": "returned", "at": format!("{at:#x}")})
        }
        ResultUse::CallBefore { call_at } => {
            serde_json::json!({"by": "call_before", "call_at": format!("{call_at:#x}")})
        }
    }
}

fn result_from_json(v: &serde_json::Value) -> Option<ResultUse> {
    Some(match v["by"].as_str()? {
        "read" => ResultUse::Read {
            at: hex_u64(&v["at"])?,
            bits: u8::try_from(v["bits"].as_u64()?).ok()?,
            extend: match v["extend"].as_str() {
                None => None,
                Some("sign") => Some(Extend::Sign),
                Some("zero") => Some(Extend::Zero),
                Some(_) => return None,
            },
            address: v["address"].as_bool()?,
        },
        "overwritten" => ResultUse::Overwritten {
            at: hex_u64(&v["at"])?,
        },
        "returned" => ResultUse::Returned {
            at: hex_u64(&v["at"])?,
        },
        "call_before" => ResultUse::CallBefore {
            call_at: hex_u64(&v["call_at"])?,
        },
        _ => return None,
    })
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
        ] {
            assert_ne!(
                key,
                cache_key("libkernel", &targets, &other, "sha", "a.sprx")
            );
        }
    }
}
