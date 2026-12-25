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

fn run(fake: &mut Fake, edit: Edit) {
    fake.command(Command {
        against: fake.revision(),
        edit,
    })
    .unwrap();
}

fn consecutive_edits() -> (Edit, Edit, Edit) {
    let fake = Fake::tiny();
    let local = fake
        .recording()
        .readings_after
        .iter()
        .find_map(|(e, _)| match e {
            Edit::Local(l) if l.name == "atlas_local_21" => Some(e.clone()),
            _ => None,
        })
        .expect("recorded local of fn_600");
    let Edit::Local(l) = &local else {
        unreachable!()
    };
    let reason = fake
        .recording()
        .commands
        .iter()
        .find_map(|(e, _)| match e {
            Edit::ReadingOpen {
                function,
                reason: Some(_),
                ..
            } if *function == l.local.function => Some(e.clone()),
            _ => None,
        })
        .expect("recorded reason for the same function");
    let label = fake
        .recording()
        .readings_after
        .iter()
        .find_map(|(e, _)| match e {
            Edit::Label { function, .. } if *function == l.local.function => Some(e.clone()),
            _ => None,
        })
        .expect("another recorded choice for the same function");
    (local, reason, label)
}

#[test]
fn a_reason_only_changes_its_reason_after_a_local_choice_and_in_reverse_order() {
    let (local, reason, _) = consecutive_edits();
    let Edit::Local(l) = &local else {
        unreachable!()
    };
    let l = l.clone();
    let Edit::ReadingOpen { item, .. } = &reason else {
        unreachable!()
    };
    let mut fake = Fake::tiny();
    let before = fake.reading(fake.revision(), &l.local.function).unwrap();
    run(&mut fake, local.clone());
    let named = fake.reading(fake.revision(), &l.local.function).unwrap();
    assert!(named.items.iter().any(|i| i.label == l.name && i.settled()));
    run(&mut fake, reason.clone());
    let reasoned = fake.reading(fake.revision(), &l.local.function).unwrap();
    let mut expected = named.clone();
    expected
        .items
        .iter_mut()
        .find(|i| i.key == *item)
        .unwrap()
        .left_open = match &reason {
        Edit::ReadingOpen { reason, .. } => reason.clone(),
        _ => unreachable!(),
    };
    assert_eq!(reasoned, expected);
    // Control: undo the choice too, and the same item needs a name again.
    run(&mut fake, Edit::Undo);
    assert_eq!(
        fake.reading(fake.revision(), &l.local.function).unwrap(),
        named
    );
    run(&mut fake, Edit::Undo);
    assert_eq!(
        fake.reading(fake.revision(), &l.local.function).unwrap(),
        before
    );
    run(&mut fake, reason);
    run(&mut fake, local);
    assert_eq!(
        fake.reading(fake.revision(), &l.local.function).unwrap(),
        reasoned
    );
}

#[test]
fn incompatible_consecutive_choice_snapshots_are_unavailable() {
    let (local, _, label) = consecutive_edits();
    let Edit::Local(l) = &local else {
        unreachable!()
    };
    let function = l.local.function.clone();
    let mut fake = Fake::tiny();
    run(&mut fake, local);
    run(&mut fake, label.clone());
    assert!(fake.reading(fake.revision(), &function).is_err());
    // Control: without the preceding choice the recorded transition is valid.
    let mut fake = Fake::tiny();
    run(&mut fake, label.clone());
    assert!(fake.reading(fake.revision(), &function).is_ok());
    let mut less = Fake::tiny().recording().clone();
    less.readings_before.retain(|(e, _)| *e != label);
    let mut less = Fake::new(less);
    run(&mut less, label);
    assert!(
        less.reading(less.revision(), &function).is_err(),
        "missing precondition cannot authorize a snapshot"
    );
}

#[test]
fn object_choices_use_recorded_reading_transitions_and_require_their_preconditions() {
    let recording = Fake::tiny().recording().clone();
    let (edit, after) = recording
        .readings_after
        .iter()
        .find(|(e, a)| matches!(e, Edit::Object { .. }) && !a.is_empty())
        .expect("object choices have recorded readings")
        .clone();
    let mut fake = Fake::new(recording.clone());
    run(&mut fake, edit.clone());
    for r in &after {
        assert_eq!(fake.reading(fake.revision(), &r.function).unwrap(), *r);
    }
    let mut less = recording;
    less.readings_before.retain(|(e, _)| *e != edit);
    let mut less = Fake::new(less);
    run(&mut less, edit);
    for r in after {
        assert!(less.reading(less.revision(), &r.function).is_err());
    }
}

#[test]
fn libc_parameter_names_replay_the_recorded_settlement_and_declaration_source() {
    let fake = Fake::tiny();
    let expected = fake
        .recording()
        .readings
        .iter()
        .find(|r| r.items.iter().any(|i| i.label.starts_with("scp (libc's `")))
        .expect("libc parameters recorded")
        .clone();
    let item = expected
        .items
        .iter()
        .find(|i| i.label.starts_with("scp (libc's `"))
        .unwrap();
    assert!(item.settled());
    assert!(item.label.contains("sigreturn.2:"));
    assert_eq!(
        fake.reading(fake.revision(), &expected.function).unwrap(),
        expected
    );
    // Control: a missing recording is refused rather than inventing libc's answer.
    let mut less = fake.recording().clone();
    less.readings.retain(|r| r.function != expected.function);
    let less = Fake::new(less);
    assert!(less.reading(less.revision(), &expected.function).is_err());
}

#[test]
fn stale_reading_data_is_replayed_without_fake_validation_or_losing_the_old_reason() {
    use atlas_api::{ReadingOpenStatus as Status, StaleReadingOpen};
    let mut recording = Fake::tiny().recording().clone();
    let function = recording.readings[0].function.clone();
    for status in [Status::Orphan, Status::Moved, Status::Unverified] {
        let row = &mut recording.readings[0].items[0];
        row.stale = Some(StaleReadingOpen {
            status,
            reason: "Earlier synthetic reason".into(),
        });
        row.left_open = None;
        let fake = Fake::new(recording.clone());
        let answer = fake.reading(fake.revision(), &function).unwrap();
        assert_eq!(answer, recording.readings[0]);
        assert!(!answer.may_submit());
    }
    // A recorded reason given again replaces the stale one, as atlas-app's reading does.
    let edit = recording
        .commands
        .iter()
        .find_map(|(e, a)| (matches!(e, Edit::ReadingOpen { .. }) && a.is_ok()).then(|| e.clone()))
        .expect("a recorded reading reason");
    let Edit::ReadingOpen {
        function: of,
        item,
        reason,
        ..
    } = &edit
    else {
        unreachable!()
    };
    let row = |fake: &Fake| {
        let read = fake.reading(fake.revision(), of).unwrap();
        read.items.into_iter().find(|i| i.key == *item).unwrap()
    };
    let mut stale = recording.clone();
    stale
        .readings
        .iter_mut()
        .find(|r| r.function == *of)
        .unwrap()
        .items
        .iter_mut()
        .find(|i| i.key == *item)
        .unwrap()
        .stale = Some(StaleReadingOpen {
        status: Status::Unverified,
        reason: "Earlier synthetic reason".into(),
    });
    let mut fake = Fake::new(stale);
    assert!(row(&fake).stale.is_some());
    fake.command(Command {
        against: fake.revision(),
        edit: edit.clone(),
    })
    .unwrap();
    assert!(row(&fake).stale.is_none());
    assert_eq!(row(&fake).left_open, *reason);
    recording.readings[0].items[0].stale = None;
    let fake = Fake::new(recording.clone());
    let answer = fake.reading(fake.revision(), &function).unwrap();
    assert!(
        answer.items[0].stale.is_none(),
        "control: removing the mark removes the diagnosis"
    );
    assert_eq!(answer, recording.readings[0]);
}
