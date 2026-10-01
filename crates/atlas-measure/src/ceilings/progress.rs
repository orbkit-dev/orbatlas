// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The sweep's progress, as the line it prints while the images are swept.

use super::*;

/// What the sweep has done, for a person watching it. Only ever written to stderr.
pub(super) struct Progress {
    on: bool,
    total: usize,
    workers: usize,
    started: std::time::Instant,
    state: std::sync::Mutex<ProgressState>,
}

#[derive(Default)]
pub(super) struct ProgressState {
    done: usize,
    sites: usize,
    functions: usize,
    running: BTreeMap<usize, (String, std::time::Instant)>,
    /// Seconds per finished image that imported something, with its name.
    timed: Vec<(f64, String)>,
}

impl Progress {
    pub(super) fn new(total: usize, workers: usize, on: bool) -> Progress {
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

    pub(super) fn start(&self, i: usize, path: &Path) {
        if let Ok(mut st) = self.state.lock() {
            st.running
                .insert(i, (display_name(path), std::time::Instant::now()));
        }
    }

    pub(super) fn finish(&self, i: usize, found: &Result<ImageSweep, String>, cached: bool) {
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
    pub(super) fn heartbeat(&self, alive: &std::sync::atomic::AtomicUsize) {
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

    pub(super) fn summary(&self) {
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
