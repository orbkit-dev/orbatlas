// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The merged walk held to the enumeration it replaced (decision-30): at a site of a function,
//! the states the scan reads (`sites::states_at`, atlas-probe's `paths::states_to`) against the
//! states the paths of `paths::paths_to` (at most 64) each evaluate to, the way the scan read them
//! before; and the readings of a site's positions over both. Shared by the synthetic modules' test
//! (kernel_merged.rs) and the store's (store.rs).

#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::hash::{Hash, Hasher};

use atlas_image::callsites::{self, Class};
use atlas_image::sce::SceImage;
use atlas_measure::kernel::arguments::{arguments, Argument, Callee};
use atlas_measure::kernel::sites::{self, Function};
use atlas_measure::kernel::{stubs, watched};
use atlas_probe::values::held::{self, State};
use atlas_probe::values::paths::{paths_to, states_to, NoPaths, PATH_LIMIT, STATE_LIMIT};
use atlas_probe::Module;

/// The state before `f`'s instruction at `at` on each path [`paths_to`] gives (at most
/// [`PATH_LIMIT`]), each path evaluated from the entry: the enumeration as the scan read it.
pub fn enumerated(f: &Function, at: u64) -> Result<Vec<State>, NoPaths> {
    let to = f
        .flow
        .binary_search_by_key(&at, |(a, _)| *a)
        .map_err(|_| NoPaths::OutOfRange)?;
    let paths = paths_to(&f.flow, to, PATH_LIMIT)?;
    Ok(paths
        .iter()
        .map(|p| {
            let mut s = State::entry();
            for &i in &p[..p.len() - 1] {
                held::step(&mut s, &f.steps[i]);
            }
            s
        })
        .collect())
}

/// `states`, each once with how many times it is there.
pub fn grouped(states: &[State]) -> Vec<(State, u64)> {
    let mut out: Vec<(State, u64)> = Vec::new();
    for s in states {
        match out.iter_mut().find(|(t, _)| t == s) {
            Some((_, n)) => *n += 1,
            None => out.push((s.clone(), 1)),
        }
    }
    out
}

/// Whether two lists of states with their counts hold the same states with the same counts,
/// whatever their order; else what differs.
pub fn same(a: &[(State, u64)], b: &[(State, u64)]) -> Result<(), String> {
    let total = |l: &[(State, u64)]| l.iter().map(|(_, n)| n).sum::<u64>();
    if total(a) != total(b) {
        return Err(format!("{} paths against {}", total(a), total(b)));
    }
    if a.len() != b.len() {
        return Err(format!("{} distinct states against {}", a.len(), b.len()));
    }
    for (s, n) in a {
        match b.iter().find(|(t, _)| t == s) {
            Some((_, m)) if m == n => {}
            Some((_, m)) => return Err(format!("a state of {n} paths against {m}")),
            None => return Err("a state the other has not".into()),
        }
    }
    Ok(())
}

/// A state any two of which are equal: the merge broken, every path's state taken as one (the
/// control).
#[derive(Clone)]
pub struct Coarse(pub State);

impl PartialEq for Coarse {
    fn eq(&self, _: &Coarse) -> bool {
        true
    }
}
impl Eq for Coarse {}
impl Hash for Coarse {
    fn hash<H: Hasher>(&self, _: &mut H) {}
}

/// The merged walk over [`Coarse`] states: the control's states at `at`.
pub fn coarse(f: &Function, at: u64) -> Result<Vec<(State, u64)>, NoPaths> {
    let to = f
        .flow
        .binary_search_by_key(&at, |(a, _)| *a)
        .map_err(|_| NoPaths::OutOfRange)?;
    states_to(&f.flow, to, STATE_LIMIT, Coarse(State::entry()), |s, i| {
        held::step(&mut s.0, &f.steps[i])
    })
    .map(|l| l.into_iter().map(|(s, n)| (s.0, n)).collect())
}

/// What comparing one site found.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Tally {
    /// Sites the enumeration reads, and of them those whose states and readings agree.
    pub read: usize,
    pub agree: usize,
    /// Of those, the sites whose paths reach them in more than one distinct state, and of those the
    /// sites the control (every state taken as one) gives other states or readings at.
    pub several: usize,
    pub control_differs: usize,
    /// Sites the enumeration refuses as too many paths, and of them those the merged walk reads.
    pub too_many_paths: usize,
    pub recovered: usize,
}

impl std::ops::AddAssign for Tally {
    fn add_assign(&mut self, o: Tally) {
        self.read += o.read;
        self.agree += o.agree;
        self.several += o.several;
        self.control_differs += o.control_differs;
        self.too_many_paths += o.too_many_paths;
        self.recovered += o.recovered;
    }
}

/// One site compared: `readings` read over each list of states (none for a syscall, whose `rax`
/// the states hold whole). A difference is pushed to `faults`, named by `what`.
pub fn compare(
    f: &Function,
    at: u64,
    readings: &[(u8, watched::Reading)],
    module: &Module,
    calls: &BTreeMap<u64, Callee>,
    what: &str,
    faults: &mut Vec<String>,
) -> Tally {
    let mut t = Tally::default();
    let merged = sites::states_at(f, at);
    let bytes = atlas_image::strings::Strings::new(module);
    let read = |l: &[(State, u64)]| -> Vec<Argument> { arguments(l, readings, &bytes, calls) };
    match enumerated(f, at) {
        Ok(paths) => {
            t.read = 1;
            let old = grouped(&paths);
            // The readings as the scan made them: each path's state once.
            let old_args = read(&paths.iter().map(|s| (s.clone(), 1)).collect::<Vec<_>>());
            match &merged {
                Ok((states, n)) => {
                    let agree = same(&old, states)
                        .and_then(|()| {
                            (*n == paths.len() as u64)
                                .then_some(())
                                .ok_or(format!("{n} paths, the enumeration {}", paths.len()))
                        })
                        .and_then(|()| {
                            (read(states) == old_args)
                                .then_some(())
                                .ok_or("other readings".to_string())
                        });
                    match agree {
                        Ok(()) => t.agree = 1,
                        Err(e) => faults.push(format!("{what}: {e}")),
                    }
                }
                Err(e) => faults.push(format!("{what}: the merged walk refuses it: {e:?}")),
            }
            if old.len() > 1 {
                t.several = 1;
                let control = coarse(f, at).expect("the control reads what the enumeration reads");
                if same(&old, &control).is_err() || read(&control) != old_args {
                    t.control_differs = 1;
                }
            }
        }
        Err(NoPaths::TooMany { .. }) => {
            t.too_many_paths = 1;
            if merged.is_ok() {
                t.recovered = 1;
            }
        }
        Err(_) => {}
    }
    t
}

/// Every watched call site and every syscall instruction of the image, each compared
/// ([`compare`]), as the scan finds them (`kernel::record`): a function that does not decode is
/// skipped, as the scan refuses it before any path.
pub fn image(elf: &[u8], module: &Module, image: &SceImage, faults: &mut Vec<String>) -> Tally {
    let parsed = callsites::Image::parse(elf).expect("the call sites read");
    let every: BTreeSet<usize> = (0..parsed.imports.len()).collect();
    let own = sites::watched_exports(image);
    let (all, direct) = parsed.sites_and_direct(&every, &own);
    let imports = sites::import_callees(&parsed, &all);
    let mut decoded = sites::Decoded::of(&parsed);
    let mut watched_at: BTreeMap<u64, ((u64, u64), &'static watched::Watched)> = BTreeMap::new();
    for s in all.iter().filter(|s| s.class != Class::Ref) {
        if let (Some(row), Some(e)) = (watched::row_of(&parsed.imports[s.import].nid), s.function) {
            watched_at.entry(s.at).or_insert((e, row));
        }
    }
    for d in direct.iter().filter(|d| d.class != Class::Ref) {
        let row = image
            .exports
            .iter()
            .filter(|e| e.is_function && e.address == d.target)
            .find_map(|e| watched::row_of(&e.nid));
        if let (Some(row), Some(e)) = (row, d.function) {
            watched_at.entry(d.at).or_insert((e, row));
        }
    }
    let mut t = Tally::default();
    for (at, (extent, row)) in watched_at {
        let Ok(f) = decoded.get(module, extent) else {
            continue;
        };
        let calls = sites::callees(&imports, f);
        let what = format!("{} {at:#x}", row.name);
        t += compare(
            f,
            at,
            &watched::readings(row),
            module,
            &calls,
            &what,
            faults,
        );
    }
    for start in stubs::starts(&parsed.functions(), &image.exports) {
        let Some(size) = start.size else { continue };
        let end = start.address.saturating_add(size);
        let Ok(f) = decoded.get(module, (start.address, end)) else {
            continue;
        };
        for at in syscall_instructions(module, f) {
            let what = format!("syscall {at:#x}");
            t += compare(f, at, &[], module, &BTreeMap::new(), &what, faults);
        }
    }
    t
}

/// The addresses of `f`'s `syscall` instructions.
fn syscall_instructions(module: &Module, f: &Function) -> Vec<u64> {
    let Ok(seg) = module.segment_at(f.start) else {
        return Vec::new();
    };
    let from = (f.start - seg.vaddr) as usize;
    let to = (f.end - seg.vaddr) as usize;
    let Some(bytes) = seg.data.get(from..to) else {
        return Vec::new();
    };
    iced_x86::Decoder::with_ip(64, bytes, f.start, iced_x86::DecoderOptions::NONE)
        .into_iter()
        .filter(|i| i.mnemonic() == iced_x86::Mnemonic::Syscall)
        .map(|i| i.ip())
        .collect()
}
