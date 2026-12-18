//! The fake replays assembly ranges verbatim; removing the answer removes the read.
use atlas_api::{Atlas, Command, Edit, Refusal, Revision};
use atlas_fake::Fake;

#[test]
fn assembly_range_replays_and_missing_or_stale_requests_refuse() {
    let fake = Fake::tiny();
    let (range, expected) = fake
        .recording()
        .code_views
        .assembly_ranges
        .iter()
        .find(|(_, result)| result.is_ok())
        .expect("range query recorded");
    assert_eq!(fake.assembly_range(fake.revision(), range), *expected);
    let mut recording = fake.recording().clone();
    recording.code_views.assembly_ranges.clear();
    let missing = Fake::new(recording);
    assert!(matches!(
        missing.assembly_range(missing.revision(), range),
        Err(Refusal::NotFound { .. })
    ));
    assert!(matches!(
        fake.assembly_range(Revision(fake.revision().0 + 1), range),
        Err(Refusal::Stale { .. })
    ));
    let mut other = range.clone();
    other.image = Some("unrecorded.sprx".into());
    assert!(matches!(
        fake.assembly_range(fake.revision(), &other),
        Err(Refusal::NotFound { .. })
    ));
    for (range, expected) in &fake.recording().code_views.assembly_ranges {
        assert_eq!(fake.assembly_range(fake.revision(), range), *expected);
    }
}

#[test]
fn assembly_range_is_invalidated_by_an_edit_and_restored_by_undo() {
    let mut fake = Fake::tiny();
    let (range, expected) = fake
        .recording()
        .code_views
        .assembly_ranges
        .iter()
        .find(|(_, result)| result.is_ok())
        .unwrap()
        .clone();
    let edit = fake
        .recording()
        .commands
        .iter()
        .find(|(edit, answer)| matches!(edit, Edit::Note { .. }) && answer.is_ok())
        .expect("a note command is recorded")
        .0
        .clone();
    fake.command(Command {
        against: fake.revision(),
        edit,
    })
    .unwrap();
    assert!(matches!(
        fake.assembly_range(fake.revision(), &range),
        Err(Refusal::NotFound { .. })
    ));
    fake.command(Command {
        against: fake.revision(),
        edit: Edit::Undo,
    })
    .unwrap();
    assert_eq!(fake.assembly_range(fake.revision(), &range), expected);
}
