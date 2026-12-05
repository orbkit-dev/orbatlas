// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

use atlas_api::{Atlas, Command};
use atlas_fake::Fake;

#[test]
fn queue_replays_app_answers_and_refuses_removed_or_stale_snapshots() {
    let mut fake = Fake::tiny();
    let scope = vec!["libSceTiny".into(), "libSceTinyCaller".into()];
    let at = fake.revision();
    let answer = fake.next_function(at, &scope).unwrap();
    assert!(!answer.functions.is_empty());
    assert_eq!(
        fake.next_function(at, &[scope[1].clone(), scope[0].clone(), scope[1].clone()])
            .unwrap(),
        answer
    );
    let mut less = fake.recording().clone();
    less.next_functions.clear();
    assert!(Fake::new(less).next_function(at, &scope).is_err());
    let edit = fake
        .recording()
        .commands
        .iter()
        .find(|(_, result)| result.is_ok())
        .unwrap()
        .0
        .clone();
    fake.command(Command { against: at, edit }).unwrap();
    assert!(fake.next_function(at, &scope).is_err());
    assert!(
        fake.next_function(fake.revision(), &scope).is_err(),
        "an edit needs a newly recorded queue, never stale work"
    );
}
