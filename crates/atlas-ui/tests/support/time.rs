//! Completion gates and virtual answer costs. Wall time is only a watchdog for broken tests.

use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use atlas_fake::Fake;
use atlas_ui::cache::{Cached, Views};

use super::probe::Probe;

#[derive(Default)]
struct Gate {
    held: bool,
    permits: usize,
    started: Vec<&'static str>,
}

struct Driven {
    now: Mutex<Instant>,
    cost: Duration,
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
            gate: Mutex::default(),
            release: Condvar::new(),
        }));
        let (mut probe, _) = Probe::new(fake, Duration::ZERO);
        probe.driven = Some(driver.clone());
        (probe, driver)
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
        gate.permits = 0;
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
        while gate.held && gate.permits == 0 {
            let (next, timeout) = self
                .0
                .release
                .wait_timeout(gate, Duration::from_secs(30))
                .unwrap();
            assert!(!timeout.timed_out(), "the test never released {name}");
            gate = next;
        }
        if gate.held {
            gate.permits -= 1;
        }
        *self.0.now.lock().unwrap() += self.0.cost;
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
