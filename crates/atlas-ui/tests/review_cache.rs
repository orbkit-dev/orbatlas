//! External PR state is revalidated at the same local revision, in both cache modes.
mod support;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use atlas_api::Atlas;
use atlas_fake::Fake;
use atlas_ui::cache::Cached;
use support::probe::Probe;

#[test]
fn refresh_reasks_external_publications_corrections_and_closures_at_the_same_revision() {
    for background in [false, true] {
        let published = Fake::review()
            .recording()
            .pull_requests
            .clone()
            .unwrap()
            .unwrap();
        let external = Arc::new(Mutex::new(Vec::new()));
        let (mut probe, _) = Probe::new(Fake::review(), Duration::ZERO);
        probe.pulls = Some(external.clone());
        let cached = if background {
            Cached::background(Box::new(probe), None, Duration::ZERO)
        } else {
            Cached::inline(Box::new(probe))
        };
        let views = cached.views();
        let at = cached.revision();
        let query = || {
            let start = Instant::now();
            loop {
                views.frame();
                let got = cached.pull_requests(at);
                views.drawn();
                match got {
                    Err(atlas_api::Refusal::Loading)
                        if start.elapsed() < Duration::from_secs(10) =>
                    {
                        std::thread::sleep(Duration::from_millis(1))
                    }
                    answer => break answer.unwrap(),
                }
            }
        };
        assert!(query().is_empty());
        *external.lock().unwrap() = published.clone();
        // Control: merely drawing again keeps the answer, since no local edit occurred.
        assert!(query().is_empty());
        views.refresh_pull_requests();
        assert_eq!(query(), published);
        let mut corrected = published.clone();
        corrected[0].pull_request.head = "synthetic-corrected-head".into();
        corrected[0].functions[0].head = "synthetic-corrected-function".into();
        *external.lock().unwrap() = corrected.clone();
        assert_eq!(query(), published);
        views.refresh_pull_requests();
        assert_eq!(query(), corrected);
        external.lock().unwrap().clear();
        assert_eq!(query(), corrected);
        views.refresh_pull_requests();
        assert!(query().is_empty());
        assert_eq!(cached.revision(), at);
    }
}

#[test]
fn refresh_during_an_in_flight_list_discards_the_older_answer() {
    let external = Arc::new(Mutex::new(Vec::new()));
    let (mut probe, asked) = Probe::new(Fake::review(), Duration::from_millis(30));
    probe.pulls = Some(external.clone());
    let cached = Cached::background(Box::new(probe), None, Duration::ZERO);
    let views = cached.views();
    let at = cached.revision();
    views.frame();
    assert!(matches!(
        cached.pull_requests(at),
        Err(atlas_api::Refusal::Loading)
    ));
    views.drawn();
    let start = Instant::now();
    while asked.load(std::sync::atomic::Ordering::SeqCst) == 0 {
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(1));
    }
    let published = Fake::review()
        .recording()
        .pull_requests
        .clone()
        .unwrap()
        .unwrap();
    *external.lock().unwrap() = published.clone();
    views.refresh_pull_requests();
    loop {
        views.frame();
        let answer = cached.pull_requests(at);
        views.drawn();
        match answer {
            Err(atlas_api::Refusal::Loading) => {
                assert!(start.elapsed() < Duration::from_secs(10));
                std::thread::sleep(Duration::from_millis(1));
            }
            answer => {
                assert_eq!(answer.unwrap(), published);
                break;
            }
        }
    }
}
