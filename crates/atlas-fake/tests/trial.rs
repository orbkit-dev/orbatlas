// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

use atlas_api::{Atlas, Edit, Refusal, TrialAsk};
use atlas_fake::Fake;

/// Each kind is an answer from the backend, and no trial mutates the fake. The control removes
/// that answer: the fake refuses it rather than changing the original C or guessing a preview.
#[test]
fn pending_names_replay_without_applying_them() {
    let recording = Fake::tiny().recording().clone();
    let mut kinds = [false; 3];
    for (ask, answer) in &recording.code_views.trials {
        let TrialAsk::Edits { function, edit } = ask else {
            continue;
        };
        let kind = match edit.as_ref() {
            Edit::Batch { .. } => 0,
            Edit::SplitLocal { .. } => 1,
            Edit::Value { .. } => 2,
            _ => continue,
        };
        let Ok(lines) = answer else { continue };
        let a = Fake::new(recording.clone());
        let at = a.revision();
        let Ok(before) = a.function_c(at, function) else {
            continue;
        };
        if before.lines == *lines {
            continue;
        }
        let history = a.history(at).expect("history");
        let unsaved = a.unsaved(at).expect("unsaved");
        assert_eq!(a.trial(at, ask).expect("recorded trial"), *lines);
        assert_eq!(a.function_c(at, function).expect("unchanged C"), before);
        assert_eq!(a.history(at).expect("unchanged history"), history);
        assert_eq!(a.unsaved(at).expect("unchanged edits"), unsaved);
        assert!(matches!(
            a.trial(atlas_api::Revision(at.0 + 1), ask),
            Err(Refusal::Stale { .. })
        ));
        let mut missing = recording.clone();
        missing.code_views.trials.retain(|(key, _)| key != ask);
        let control = Fake::new(missing);
        assert!(matches!(
            control.trial(at, ask),
            Err(Refusal::NotFound { .. })
        ));
        kinds[kind] = true;
    }
    assert_eq!(kinds, [true; 3], "each kind has a trial that changes the C");
}
