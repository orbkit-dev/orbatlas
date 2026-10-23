// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

use atlas_api::{Atlas, Command, Edit, Refusal};
use atlas_fake::Fake;

fn run(a: &mut dyn Atlas, edit: Edit) -> Result<atlas_api::Applied, Refusal> {
    a.command(Command {
        against: a.revision(),
        edit,
    })
}

/// ATL-59.9: recorded choices combined make one history entry. Removing the second answer
/// refuses the whole command; submitting separately leaves the first choice after one Undo.
#[test]
fn recorded_edits_are_applied_and_undone_together() {
    let mut a = Fake::tiny();
    let batch = a
        .recording()
        .commands
        .iter()
        .find(|(e, r)| matches!(e, Edit::Batch { .. }) && r.is_ok())
        .map(|(e, _)| e.clone())
        .expect("a recorded batch");
    let Edit::Batch { edits } = &batch else {
        unreachable!()
    };
    let before = serde_json::to_value(a.recording()).expect("recording");
    let rev = a.revision();
    run(&mut a, batch.clone()).expect("both applied");
    assert_eq!(rev.0 + 1, a.revision().0);
    assert_eq!(1, a.history(a.revision()).expect("history").undo.len());
    assert!(!a.unsaved(a.revision()).expect("unsaved").is_empty());
    let after = serde_json::to_value(a.recording()).expect("recording");
    assert_ne!(before, after);
    run(&mut a, Edit::Undo).expect("undo both");
    assert_eq!(
        before,
        serde_json::to_value(a.recording()).expect("recording")
    );
    run(&mut a, Edit::Redo).expect("redo both");
    assert_eq!(
        after,
        serde_json::to_value(a.recording()).expect("recording")
    );
    assert!(matches!(
        a.command(Command {
            against: rev,
            edit: batch.clone()
        }),
        Err(Refusal::Stale { .. })
    ));

    let mut refused = Fake::tiny().recording().clone();
    let refusal = Refusal::Refused {
        field: Some("type".into()),
        why: "the choices conflict".into(),
    };
    for (e, answer) in &mut refused.commands {
        if *e == batch {
            *answer = Err(refusal.clone());
        }
    }
    let mut refused = Fake::new(refused);
    let rev = refused.revision();
    assert_eq!(Err(refusal), run(&mut refused, batch.clone()));
    assert_eq!(rev, refused.revision());

    let mut r = Fake::tiny().recording().clone();
    let refusal = Refusal::Refused {
        field: Some("type".into()),
        why: "the type is refused".into(),
    };
    for (e, answer) in &mut r.commands {
        if *e == edits[1] {
            *answer = Err(refusal.clone());
        }
    }
    r.unsaved.retain(|(e, _)| *e != edits[1]);
    let mut bad_type = Fake::new(r);
    let rev = bad_type.revision();
    assert_eq!(Err(refusal), run(&mut bad_type, batch.clone()));
    assert_eq!(rev, bad_type.revision());

    let mut r = Fake::tiny().recording().clone();
    r.commands.retain(|(e, _)| e != &edits[1]);
    let mut missing = Fake::new(r);
    let before = serde_json::to_value(missing.recording()).expect("recording");
    let rev = missing.revision();
    assert!(run(&mut missing, batch.clone()).is_err());
    assert_eq!(rev, missing.revision());
    assert!(missing.history(rev).expect("history").undo.is_empty());
    assert_eq!(
        before,
        serde_json::to_value(missing.recording()).expect("unchanged")
    );

    let mut r = Fake::tiny().recording().clone();
    let mut elsewhere = edits[1].clone();
    if let Edit::Param { function, .. } = &mut elsewhere {
        function.library = "libSyntheticElsewhere".into();
    }
    let mut left = r
        .unsaved
        .iter()
        .find(|(e, _)| *e == edits[1])
        .expect("unsaved type")
        .1
        .clone();
    for file in &mut left.files {
        file.library = "libSyntheticElsewhere".into();
    }
    r.commands
        .push((elsewhere.clone(), Ok("typed elsewhere".into())));
    r.unsaved.push((elsewhere.clone(), left));
    let mut other = Fake::new(r);
    let rev = other.revision();
    assert!(
        matches!(run(&mut other, Edit::Batch { edits: vec![edits[0].clone(), elsewhere] }),
        Err(Refusal::Refused { why, .. }) if why == "one edit changes one library")
    );
    assert_eq!(rev, other.revision());

    let mut separate = Fake::tiny();
    run(&mut separate, edits[0].clone()).expect("name alone");
    let named = serde_json::to_value(separate.recording()).expect("named");
    run(&mut separate, edits[1].clone()).expect("type alone");
    assert_eq!(
        2,
        separate
            .history(separate.revision())
            .expect("history")
            .undo
            .len()
    );
    run(&mut separate, Edit::Undo).expect("type undone");
    assert_eq!(
        named,
        serde_json::to_value(separate.recording()).expect("name kept")
    );
    for edit in [
        Edit::Batch { edits: vec![] },
        Edit::Batch {
            edits: vec![batch, Edit::Undo],
        },
    ] {
        let rev = separate.revision();
        assert!(run(&mut separate, edit).is_err());
        assert_eq!(rev, separate.revision());
    }
}

/// The Module state queue reads image_structures, not the old range's label.
/// Control: omit the second edit and its structure must stay absent.
#[test]
fn two_stretches_are_listed_after_a_batch_and_both_undone() {
    use atlas_fake::typed;
    let mut a = Fake::tiny();
    let edits: Vec<_> = [(0x10030, typed::GLOBAL), (0x10034, typed::GLOBAL_FIELD)]
        .into_iter()
        .map(|(address, label)| {
            a.recording()
                .commands
                .iter()
                .find_map(|(e, answer)| match e {
                    Edit::Global { at, name, size, .. }
                        if *at == address
                            && name == label
                            && *size == if address == 0x10030 { 4 } else { 12 }
                            && answer.is_ok() =>
                    {
                        Some(e.clone())
                    }
                    _ => None,
                })
                .expect("recorded stretch")
        })
        .collect();
    let Edit::Global { function, .. } = &edits[0] else {
        unreachable!()
    };
    let function = function.clone();
    let before = a.image_structures(a.revision(), &function).expect("list");
    run(
        &mut a,
        Edit::Batch {
            edits: edits.clone(),
        },
    )
    .expect("both named");
    let after = a
        .image_structures(a.revision(), &function)
        .expect("list after");
    for (name, address, size) in [
        (typed::GLOBAL, 0x10030, 4),
        (typed::GLOBAL_FIELD, 0x10034, 12),
    ] {
        assert!(after
            .structures
            .iter()
            .any(|s| s.name == name && s.size == size && s.instances == 1));
        assert!(after.globals.iter().any(|g| g.name == name
            && g.at == address
            && g.size == size
            && g.structure.as_deref() == Some(name)));
        let table = a
            .image_structure(
                a.revision(),
                &atlas_api::StructureAt {
                    function: function.clone(),
                    name: name.into(),
                },
            )
            .expect("new structure's table");
        assert_eq!(size, table.size);
        assert!(table.instances.iter().any(|i| i.at == address));
    }
    assert_eq!(1, a.history(a.revision()).expect("history").undo.len());
    run(&mut a, Edit::Undo).expect("both undone");
    assert_eq!(
        before,
        a.image_structures(a.revision(), &function)
            .expect("list restored")
    );
    run(&mut a, Edit::Redo).expect("both redone");
    assert_eq!(
        after,
        a.image_structures(a.revision(), &function)
            .expect("list redone")
    );
    let mut control = Fake::tiny();
    run(&mut control, edits[0].clone()).expect("first only");
    let list = control
        .image_structures(control.revision(), &function)
        .expect("control list");
    assert!(list.structures.iter().any(|s| s.name == typed::GLOBAL));
    assert!(!list
        .structures
        .iter()
        .any(|s| s.name == typed::GLOBAL_FIELD));
}
