//! Completion gates and virtual answer costs. Wall time is only a watchdog for broken tests.

use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use atlas_fake::Fake;
use atlas_ui::cache::{Cached, Views};
use atlas_ui::AtlasUi;
use egui_kittest::Harness;

use super::probe::Probe;

#[derive(Default)]
struct Gate {
    held: bool,
    query: Option<&'static str>,
    permits: usize,
    started: Vec<&'static str>,
}

struct Driven {
    now: Mutex<Instant>,
    cost: Duration,
    /// The queries whose answers cost other than `cost`.
    named: Mutex<Vec<(&'static str, Duration)>>,
    gate: Mutex<Gate>,
    release: Condvar,
}

#[derive(Clone)]
pub struct Driver(Arc<Driven>);

impl Driver {
    pub fn new(fake: Fake, cost: Duration) -> (Probe, Self) {
        let driver = Self(Arc::new(Driven {
            now: Mutex::new(Instant::now()),
            cost,
            named: Mutex::default(),
            gate: Mutex::default(),
            release: Condvar::new(),
        }));
        let (mut probe, _) = Probe::new(fake);
        probe.driven = Some(driver.clone());
        (probe, driver)
    }

    /// What each answer of the query `name` costs from here on.
    pub fn costs_of(&self, name: &'static str, cost: Duration) {
        let mut named = self.0.named.lock().unwrap();
        named.retain(|(n, _)| *n != name);
        named.push((name, cost));
    }

    pub fn cached(&self, probe: Probe) -> Cached {
        let clock = self.clone();
        Cached::background_with_clock(
            Box::new(probe),
            None,
            Duration::ZERO,
            Arc::new(move || *clock.0.now.lock().unwrap()),
        )
    }

    pub fn hold(&self) {
        let mut gate = self.0.gate.lock().unwrap();
        gate.held = true;
        gate.query = None;
        gate.permits = 0;
    }

    /// Hold just this query while unrelated answers can still complete.
    pub fn hold_query(&self, query: &'static str) {
        let mut gate = self.0.gate.lock().unwrap();
        gate.held = true;
        gate.query = Some(query);
        gate.permits = 0;
    }

    pub fn ui(&self, probe: Probe) -> AtlasUi {
        AtlasUi::in_background(Box::new(probe), None, Duration::ZERO)
    }

    /// The family-panel control intentionally commands while its query is held. Release at
    /// command entry, after the UI captured the missing source, before waiting on that worker.
    pub fn release_on_command(&self, app: &mut AtlasUi) {
        let cached = std::mem::replace(&mut app.atlas, Box::new(Fake::tiny()));
        let (mut probe, _) = Probe::wrap(cached);
        probe.release_on_command = Some(self.clone());
        app.atlas = Box::new(probe);
    }

    pub fn release(&self) {
        self.0.gate.lock().unwrap().held = false;
        self.0.release.notify_all();
    }

    pub fn step(&self) {
        self.0.gate.lock().unwrap().permits += 1;
        self.0.release.notify_all();
    }

    pub fn started(&self, name: &str) -> usize {
        self.0
            .gate
            .lock()
            .unwrap()
            .started
            .iter()
            .filter(|n| **n == name)
            .count()
    }

    pub fn wait_started(&self, name: &str, count: usize) {
        wait_for(|| self.started(name) >= count);
    }

    pub fn answer(&self, name: &'static str) {
        let mut gate = self.0.gate.lock().unwrap();
        gate.started.push(name);
        while gate.held && gate.query.is_none_or(|query| query == name) && gate.permits == 0 {
            let (next, timeout) = self
                .0
                .release
                .wait_timeout(gate, Duration::from_secs(30))
                .unwrap();
            assert!(!timeout.timed_out(), "the test never released {name}");
            gate = next;
        }
        if gate.held && gate.query.is_none_or(|query| query == name) {
            gate.permits -= 1;
        }
        let named = self.0.named.lock().unwrap();
        let own = named.iter().find(|(n, _)| *n == name).map(|(_, c)| *c);
        let cost = own.unwrap_or(self.0.cost);
        *self.0.now.lock().unwrap() += cost;
    }
}

pub fn wait_for(mut ready: impl FnMut() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(start.elapsed() < Duration::from_secs(30), "never completed");
        std::thread::yield_now();
    }
}

/// No frames age while the worker drains; drawing complete frames also ends edit settling.
pub fn drain(views: &Views) {
    wait_for(|| {
        views.drawn();
        !views.pending()
    });
}

/// Finish every query discovered by a frame before advancing to the next one. This also
/// serves controls whose UI deliberately keeps saying Loading after their click was lost.
pub fn settle_queries(h: &mut Harness<'_, AtlasUi>, driver: &Driver) {
    let mut idle_frames = 0;
    wait_for(|| {
        let before = driver.0.gate.lock().unwrap().started.len();
        h.run_steps(1);
        drain(h.state().views().expect("asked on a worker"));
        let after = driver.0.gate.lock().unwrap().started.len();
        // A completed answer can change the next frame's selection or open a queued panel.
        // Require successive frames that discover no new queries, after draining every one.
        idle_frames = if before == after { idle_frames + 1 } else { 0 };
        idle_frames >= 3
    });
}

/// Draw the actual completed answers, including queries discovered by those answers.
pub fn settle(h: &mut Harness<'_, AtlasUi>, driver: &Driver) {
    wait_for(|| {
        settle_queries(h, driver);
        !super::has(h, "Loading…") && !super::has(h, atlas_ui::UPDATING)
    });
}
