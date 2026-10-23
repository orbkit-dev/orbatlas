// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-93: pointer queries are recorded answers, never inferred by the fake.

use atlas_api::{
    Atlas, FunctionId, PointerAccess, PointerTarget, Refusal, Revision, TokenAt, TouchKind, View,
};
use atlas_fake::{Fake, Recording};

#[test]
fn pointer_queries_replay_only_the_recorded_global_and_offset_at_the_current_revision() {
    let function = FunctionId {
        library: "libSynthetic".into(),
        function: "fn_1000".into(),
    };
    let token = TokenAt {
        function: function.clone(),
        line: 3,
        token: 2,
    };
    let target = PointerTarget {
        library: function.library.clone(),
        global: 0x8000,
        name: "g_context".into(),
        offset: 0x18,
    };
    let row = PointerAccess {
        function,
        name: "read_capacity".into(),
        at: 0x1010,
        width: 4,
        kind: TouchKind::Read,
    };
    let mut recording = Recording::default();
    recording
        .code_views
        .pointer_targets
        .push(((View::C, token.clone()), Ok(vec![target.clone()])));
    recording
        .code_views
        .pointer_accesses
        .push((target.clone(), Ok(vec![row.clone()])));
    let fake = Fake::new(recording.clone());
    assert!(!fake.gaps().iter().any(|g| g.contains("pointer")));
    let at = fake.revision();
    assert_eq!(
        vec![target.clone()],
        fake.pointer_targets(at, View::C, &token).unwrap()
    );
    assert_eq!(vec![row], fake.pointer_accesses(at, &target).unwrap());
    assert!(matches!(
        fake.pointer_accesses(Revision(at.0 + 1), &target),
        Err(Refusal::Stale { .. })
    ));
    assert!(matches!(
        fake.pointer_targets(at, View::Listing, &token),
        Err(Refusal::NotFound { .. })
    ));
    // The controls: a different offset, or removing either recorded answer, is refused.
    let elsewhere = PointerTarget {
        offset: 0x20,
        ..target.clone()
    };
    assert!(matches!(
        fake.pointer_accesses(at, &elsewhere),
        Err(Refusal::NotFound { .. })
    ));
    recording.code_views.pointer_accesses.clear();
    assert!(Fake::new(recording.clone())
        .gaps()
        .iter()
        .any(|g| g.contains("no pointer accesses")));
    recording.code_views.pointer_targets.clear();
    let fake = Fake::new(recording);
    assert!(matches!(
        fake.pointer_targets(at, View::C, &token),
        Err(Refusal::NotFound { .. })
    ));
    assert!(matches!(
        fake.pointer_accesses(at, &target),
        Err(Refusal::NotFound { .. })
    ));
}

#[test]
fn removing_a_recorded_tokens_pointer_origins_is_a_contract_gap() {
    let mut recording = Fake::tiny().recording().clone();
    assert!(!Fake::new(recording.clone())
        .gaps()
        .iter()
        .any(|g| g.contains("no pointer origins")));
    let _ = recording.code_views.pointer_targets.remove(0);
    assert!(Fake::new(recording)
        .gaps()
        .iter()
        .any(|g| g.contains("no pointer origins")));
}
