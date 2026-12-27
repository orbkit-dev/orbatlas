// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! atl-107.73: the recorded answers of code in pairs are replayed, for the function, platform and
//! revision they were made for alone, and a recording without them says so.

use atlas_api::{Atlas, CodeBeside, Refusal, Revision};
use atlas_fake::Fake;

#[test]
fn code_in_pairs_is_replayed_as_recorded_with_a_removed_answer_control() {
    let fake = Fake::both();
    let at = fake.revision();
    let recorded = &fake.recording().code_pairs;
    assert!(recorded.iter().any(|(_, a)| {
        a.as_ref()
            .is_ok_and(|p| matches!(p.code, CodeBeside::Paired { .. }))
    }));
    for ((function, other), answer) in recorded {
        assert_eq!(*answer, fake.code_pairs(at, function, other));
        assert!(matches!(
            fake.code_pairs(at, function, "ps6"),
            Err(Refusal::NotFound { .. })
        ));
        assert!(matches!(
            fake.code_pairs(Revision(at.0 + 1), function, other),
            Err(Refusal::Stale { .. })
        ));
    }
    let missing = |f: &Fake| f.gaps().iter().any(|g| g.starts_with("no code in pairs"));
    assert!(!missing(&fake));
    let mut removed = fake.recording().clone();
    let ((function, other), _) = removed.code_pairs[0].clone();
    removed.code_pairs.clear();
    let removed = Fake::new(removed);
    assert!(missing(&removed));
    assert!(removed.code_pairs(at, &function, &other).is_err());
}
