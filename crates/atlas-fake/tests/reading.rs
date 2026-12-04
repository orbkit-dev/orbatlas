use atlas_api::{Atlas, Command, Edit};
use atlas_fake::Fake;

#[test]
fn reading_queries_and_edits_replay_the_app_and_missing_answers_are_refused() {
    let mut fake = Fake::tiny();
    let r = fake
        .recording()
        .readings
        .first()
        .expect("reading recorded")
        .clone();
    assert_eq!(fake.reading(fake.revision(), &r.function).unwrap(), r);
    let mut less = fake.recording().clone();
    less.readings.retain(|i| i.function != r.function);
    let less = Fake::new(less);
    assert!(less.reading(less.revision(), &r.function).is_err());
    assert!(less.gaps().iter().any(|g| g.starts_with("no reading of ")));
    let (edit, after) = fake
        .recording()
        .readings_after
        .iter()
        .find(|(e, _)| matches!(e, Edit::ReadingOpen { .. }))
        .expect("reason recorded after edit")
        .clone();
    let function = after[0].function.clone();
    let before = fake.reading(fake.revision(), &function).unwrap();
    let old = fake.revision();
    fake.command(Command { against: old, edit }).unwrap();
    assert_eq!(fake.reading(fake.revision(), &function).unwrap(), after[0]);
    assert_eq!(before.open(), after[0].open());
    assert!(fake.reading(old, &function).is_err());
    fake.command(Command {
        against: fake.revision(),
        edit: Edit::Undo,
    })
    .unwrap();
    assert_eq!(fake.reading(fake.revision(), &function).unwrap(), before);
}

#[test]
fn a_missing_post_edit_reading_never_replays_the_old_answer_as_current() {
    let r = Fake::tiny().recording().clone();
    let (edit, after) = r
        .readings_after
        .iter()
        .find(|(e, a)| matches!(e, Edit::Local(_)) && !a.is_empty())
        .unwrap()
        .clone();
    let function = after[0].function.clone();
    let mut full = Fake::new(r.clone());
    full.command(Command {
        against: full.revision(),
        edit: edit.clone(),
    })
    .unwrap();
    assert_eq!(full.reading(full.revision(), &function).unwrap(), after[0]);
    let mut less = r;
    less.readings_after.retain(|(e, _)| e != &edit);
    let mut less = Fake::new(less);
    less.command(Command {
        against: less.revision(),
        edit,
    })
    .unwrap();
    assert!(less.reading(less.revision(), &function).is_err());
}
