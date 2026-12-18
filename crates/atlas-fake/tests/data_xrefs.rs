use atlas_api::{Atlas, Command, DataXrefsAsk, Edit, Refusal, Revision};
use atlas_fake::Fake;

#[test]
fn data_xrefs_replay_exact_recorded_ranges_with_stale_and_removed_answer_controls() {
    let fake = Fake::tiny();
    let at = fake.revision();
    let (ask, answer) = fake
        .recording()
        .code_views
        .data_xrefs
        .iter()
        .find(|(_, answer)| answer.as_ref().is_ok_and(|a| a.total > 0))
        .expect("synthetic global accesses recorded");
    assert_eq!(fake.data_xrefs(at, ask), *answer);
    assert!(!fake
        .gaps()
        .iter()
        .any(|g| g.contains("no data cross-references")));
    assert!(matches!(
        fake.data_xrefs(Revision(at.0 + 1), ask),
        Err(Refusal::Stale { .. })
    ));
    for changed in [
        DataXrefsAsk {
            address: ask.address + 1,
            ..ask.clone()
        },
        DataXrefsAsk {
            size: ask.size + 1,
            ..ask.clone()
        },
        DataXrefsAsk {
            image: Some("unrecorded.sprx".into()),
            ..ask.clone()
        },
        DataXrefsAsk {
            limit: atlas_api::MAX_DATA_XREFS,
            ..ask.clone()
        },
    ] {
        assert!(matches!(
            fake.data_xrefs(at, &changed),
            Err(Refusal::NotFound { .. })
        ));
    }
    // Control: removing the answer refuses this query and exposes a contract gap.
    let mut less = fake.recording().clone();
    less.code_views.data_xrefs.retain(|(key, _)| key != ask);
    let less = Fake::new(less);
    assert!(matches!(
        less.data_xrefs(at, ask),
        Err(Refusal::NotFound { .. })
    ));
    assert!(less
        .gaps()
        .iter()
        .any(|g| g.contains("no data cross-references")));
}

#[test]
fn edits_invalidate_recorded_data_names_and_undo_restores_the_snapshot() {
    let mut fake = Fake::tiny();
    let ask = fake.recording().code_views.data_xrefs[0].0.clone();
    let before = fake.data_xrefs(fake.revision(), &ask).unwrap();
    let edit = fake
        .recording()
        .commands
        .iter()
        .find(|(edit, answer)| matches!(edit, Edit::Label { .. }) && answer.is_ok())
        .expect("recorded function label edit")
        .0
        .clone();
    fake.command(Command {
        against: fake.revision(),
        edit,
    })
    .unwrap();
    assert!(matches!(
        fake.data_xrefs(fake.revision(), &ask),
        Err(Refusal::NotFound { .. })
    ));
    // Control: restoring the choices also restores the recorded names, at the new revision.
    fake.command(Command {
        against: fake.revision(),
        edit: Edit::Undo,
    })
    .unwrap();
    assert_eq!(fake.data_xrefs(fake.revision(), &ask).unwrap(), before);
}
