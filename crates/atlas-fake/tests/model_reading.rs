//! atl-107.1: model provenance and the source gate's refusals are recorded, not invented.
use atlas_api::{Atlas, Command, Edit, Refusal, Source};
use atlas_fake::Fake;

#[test]
fn model_readings_and_missing_field_controls_are_recorded() {
    let fake = Fake::tiny();
    let commands = &fake.recording().commands;
    let doc = commands
        .iter()
        .find_map(|(e, a)| match e {
            Edit::Doc {
                source: Source::ModelReading { at, insn, .. },
                ..
            } if !at.is_empty() && !insn.is_empty() && a.is_ok() => Some(e.clone()),
            _ => None,
        })
        .expect("a model's names/ edit is recorded");
    assert!(commands.iter().any(
        |(e, a)| matches!(e, Edit::Local(l) if matches!(l.source, Source::ModelReading { .. }))
            && a.is_ok()
    ));
    for key in ["at", "insn"] {
        let mut bad = doc.clone();
        let Edit::Doc { source, .. } = &mut bad else {
            unreachable!()
        };
        let mut pick = source.pick();
        pick.insert(key.into(), String::new());
        *source = Source::from_pick(&pick).unwrap();
        assert!(matches!(
            fake.answer(&bad),
            Some(Err(Refusal::Refused { .. }))
        ));
        let mut replay = Fake::tiny();
        let revision = replay.revision();
        assert!(replay
            .command(Command {
                against: revision,
                edit: bad.clone()
            })
            .is_err());
        assert_eq!(replay.revision(), revision);
        // Control: removing the recorded refusal creates a gap in its answers.
        let mut less = fake.recording().clone();
        less.commands.retain(|(e, _)| e != &bad);
        assert!(Fake::new(less).answer(&bad).is_none());
    }
    let mut replay = Fake::tiny();
    let before = replay.revision();
    replay
        .command(Command {
            against: before,
            edit: doc,
        })
        .unwrap();
    assert!(replay.revision().0 > before.0);
}
