// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! One caller image swept: every call site of the library's imports run to.

use super::*;

pub(super) fn display_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

pub(super) fn sweep_image(
    library: &str,
    targets: &BTreeSet<String>,
    base: &ProbeConfig,
    platform: sce::Platform,
    name: &str,
    bytes: &[u8],
) -> Result<ImageSweep, String> {
    let sha = atlas_shared::sha256(bytes);
    let elf = sce::unwrap_self(bytes.to_vec())?;
    let bytes = elf.as_slice();
    // ps4-abi decision-31: an image is mapped only with the loader of the platform its corpus is of; one
    // laid out for the other platform (a PS5 title among PS4 callers, a PS4 image in a PS5 firmware)
    // is refused, never run under the other's spec.
    let laid_out = sce::platform(bytes).map_err(|e| e.to_string())?;
    if laid_out != platform {
        return Err(format!(
            "laid out for {}, in a corpus of {} images: not mapped with {}'s loader \
             (ps4-abi decision-31)",
            laid_out.name(),
            platform.name(),
            platform.name()
        ));
    }
    let image = callsites::Image::parse(bytes)?;
    let module = Module::parse_with(bytes, &platform.load_spec()).map_err(|e| e.to_string())?;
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
    // ATL-86: each containing function's extent, which the reading after a call walks.
    let extents: BTreeMap<u64, u64> = all_sites.iter().filter_map(|s| s.function).collect();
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
    // ps4-abi ABI-48: which listed calls were passed one object in one run, by site.
    let nids: BTreeMap<u64, String> = listed.iter().map(|s| (s.1, s.0.clone())).collect();
    let mut runs = Runs::default();
    let mut prober = Prober::new(&module);
    for &function in &functions {
        runs.run(&mut prober, base, &nids, &import_calls, function, 0);
        for plant in 1..=CALLER_PLANTS.len() {
            let missing = listed
                .iter()
                .any(|s| s.2 == Some(function) && runs.reached(function, s.1).is_none());
            if !missing {
                break;
            }
            runs.run(&mut prober, base, &nids, &import_calls, function, plant);
        }
    }
    let Runs {
        calls,
        details,
        shared,
        windows,
        constants,
        tainted,
    } = &runs;
    let mut out = Vec::new();
    for (nid, at, function) in listed {
        let Some(function) = function else { continue };
        let plant = runs.reached(function, at).unwrap_or(0);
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
            compared: extents.get(&function).and_then(|end| {
                atlas_probe::values::walk::after_call(
                    &module,
                    function,
                    end.saturating_sub(function),
                    at,
                )
            }),
        });
    }
    Ok(ImageSweep {
        sites: out,
        incomplete,
    })
}

/// What the runs of one image's functions read. Each containing function is run once per mode, and
/// every site in it read from that run. A site no ordinary run reached is tried again under each
/// plant in turn (ps4-abi ABI-40).
#[derive(Default)]
struct Runs {
    calls: BTreeMap<(u64, usize, usize), Readings>,
    /// Keyed by the plant too: a site's detail comes from the run its readings come from (ps4-abi
    /// ABI-100).
    details: BTreeMap<(u64, usize, usize, u64), Detail>,
    /// ps4-abi ABI-48: which listed calls were passed one object in one run, by site.
    shared: BTreeMap<u64, BTreeSet<Shared>>,
    /// ps4-abi ABI-54: per run, as `details` keys it, each site's neighbouring imports.
    windows: BTreeMap<(u64, usize, usize, u64), Neighbours>,
    /// ps4-abi ABI-160: per run, as `calls` keys it with the site, the constants in its argument
    /// registers.
    constants: BTreeMap<(u64, usize, u64), BTreeSet<CallConstant>>,
    /// ps4-abi ABI-95: per run, as `calls` keys it, the unapplied relocations' words it read. Such a
    /// run still says which sites it reached; nothing else of it is kept.
    tainted: BTreeMap<(u64, usize, usize), Vec<u64>>,
}

impl Runs {
    /// `function` run in each mode under `plant` (0: none), what it read kept; `nids` are the
    /// listed calls by site, `import_calls` every import's call by site.
    fn run(
        &mut self,
        prober: &mut Prober,
        base: &ProbeConfig,
        nids: &BTreeMap<u64, String>,
        import_calls: &BTreeMap<u64, String>,
        function: u64,
        plant: usize,
    ) {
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
                for (at, found) in shared_in_run(&sig.calls, nids) {
                    self.shared.entry(at).or_default().extend(found);
                }
                for (at, n) in neighbours_in_run(&sig.calls, import_calls) {
                    if nids.contains_key(&at) {
                        self.windows.entry((function, mode, plant, at)).or_insert(n);
                    }
                }
                for call in sig.calls.iter().filter(|c| nids.contains_key(&c.at)) {
                    self.constants
                        .entry((function, plant, call.at))
                        .or_default()
                        .extend(call_constants(call));
                }
            } else {
                self.tainted
                    .insert((function, mode, plant), sig.unapplied_reads.clone());
            }
            let seen = self.calls.entry((function, mode, plant)).or_default();
            for call in &sig.calls {
                let (sound, written) = readings(call);
                if clean {
                    self.details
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
    }

    /// The first plant (0: none) under which a run of `function` reached the site `at`.
    fn reached(&self, function: u64, at: u64) -> Option<usize> {
        (0..=CALLER_PLANTS.len()).find(|&plant| {
            (0..2).any(|mode| {
                self.calls
                    .get(&(function, mode, plant))
                    .is_some_and(|m| m.contains_key(&at))
            })
        })
    }
}
