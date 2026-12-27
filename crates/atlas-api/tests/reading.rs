use atlas_api::{FunctionId, Reading, ReadingItem, ReadingNeed};
#[test]
fn reasons_allow_submission_without_settling_a_reading() {
    let mut r = Reading {
        function: FunctionId::base("synthetic", "fn_10"),
        image: "synthetic.sprx".into(),
        address: 16,
        items: vec![ReadingItem {
            key: "function:0x10".into(),
            label: "fn_10".into(),
            needs: vec![ReadingNeed::Name],
            left_open: None,
            stale: None,
        }],
        unlisted_reasons: vec![],
    };
    assert!(!r.complete());
    assert!(!r.may_submit());
    r.items[0].left_open = Some("Needs a caller".into());
    assert!(!r.complete());
    assert!(r.may_submit());
    assert_eq!(r.open(), 1);
    // Control: a blank reason cannot satisfy the submit gate.
    r.items[0].left_open = Some("  ".into());
    assert!(!r.may_submit());
    r.items[0].needs.clear();
    assert!(r.complete());
    assert!(r.may_submit());
    assert_eq!(r.open(), 0);
    r.items[0].needs.push(ReadingNeed::Prototype);
    assert!(!r.complete());
    let json = serde_json::to_string(&r).unwrap();
    assert_eq!(serde_json::from_str::<Reading>(&json).unwrap(), r);
}

#[test]
fn review_counts_current_needs_even_when_a_settled_item_keeps_its_reason() {
    let mut review = atlas_api::Review {
        pr: "synthetic".into(),
        head: "head".into(),
        base: "base".into(),
        against: "main".into(),
        verdict: atlas_api::Verdict::Accept,
        checks: vec![],
        pending: vec![],
        readings_pending: false,
        readings_unread: None,
        changes: vec![],
        files: vec![],
        summary: String::new(),
        mine: None,
        merged: false,
        readings: vec![Reading {
            function: FunctionId::base("synthetic", "fn_10"),
            image: "synthetic.sprx".into(),
            address: 16,
            items: vec![ReadingItem {
                key: "variable:iVar1".into(),
                label: "chosen_local".into(),
                needs: vec![],
                left_open: Some("Needs a caller".into()),
                stale: None,
            }],
            unlisted_reasons: vec![],
        }],
    };
    assert_eq!(review.open_reading_items(), 0);
    // Control: keep the reason but take away the choice; it counts without a reason diff.
    review.readings[0].items[0].needs.push(ReadingNeed::Name);
    assert_eq!(review.open_reading_items(), 1);
    // A stale reason is open too, with or without a missing choice; without it nothing is.
    let item = &mut review.readings[0].items[0];
    (item.needs, item.left_open) = (vec![], None);
    item.stale = Some(atlas_api::StaleReadingOpen {
        status: atlas_api::ReadingOpenStatus::Orphan,
        reason: "Needs a caller".into(),
    });
    assert!(review.readings[0].has_reasons());
    assert_eq!(review.open_reading_items(), 1);
    review.readings[0].items[0].stale = None;
    assert!(!review.readings[0].has_reasons());
    assert_eq!(review.open_reading_items(), 0);
    let encoded = serde_json::to_string(&review).unwrap();
    assert_eq!(
        serde_json::from_str::<atlas_api::Review>(&encoded).unwrap(),
        review
    );
}

#[test]
fn stale_reasons_never_settle_or_grant_submission_even_after_the_need_disappears() {
    use atlas_api::{ReadingOpenStatus as Status, StaleReadingOpen};
    let mut reading = Reading {
        function: FunctionId::base("synthetic", "fn_10"),
        image: "synthetic.sprx".into(),
        address: 16,
        items: vec![ReadingItem {
            key: "variable:uVar1".into(),
            label: "uVar1".into(),
            needs: vec![],
            left_open: Some("Old reason".into()),
            stale: None,
        }],
        unlisted_reasons: vec![],
    };
    assert!(reading.complete() && reading.may_submit());
    for status in [Status::Orphan, Status::Moved, Status::Unverified] {
        reading.items[0].stale = Some(StaleReadingOpen {
            status,
            reason: "Old reason".into(),
        });
        assert!(!reading.complete());
        assert!(!reading.may_submit());
        assert_eq!(reading.open(), 1);
        let words = atlas_api::words::reading_reason(&reading.items[0]).unwrap();
        assert!(
            words.contains("Stale reason")
                && words.contains(status.words())
                && words.contains("Old reason")
        );
        let encoded = serde_json::to_string(&reading).unwrap();
        assert_eq!(serde_json::from_str::<Reading>(&encoded).unwrap(), reading);
    }
    // Control: the exact same row with the stale mark removed grants submission again.
    reading.items[0].stale = None;
    assert!(reading.complete() && reading.may_submit());
}

#[test]
fn a_saved_reason_of_any_kind_that_can_leave_may_go_stale_listed_or_not() {
    let reading = |key: &str, reason: Option<&str>, unlisted: &[&str]| Reading {
        function: FunctionId::base("synthetic", "fn_10"),
        image: "synthetic.sprx".into(),
        address: 16,
        items: vec![ReadingItem {
            key: key.into(),
            label: key.into(),
            needs: vec![],
            left_open: reason.map(str::to_string),
            stale: None,
        }],
        unlisted_reasons: unlisted.iter().map(|k| k.to_string()).collect(),
    };
    let local = "local:stack:-0x28";
    let keys = ["variable:uVar1", local, "global:0x40", "function:0x40"];
    for key in keys {
        assert!(reading(key, Some("Old reason"), &[]).may_go_stale());
        // Controls: nothing saved, and then one no item says.
        assert!(!reading(key, None, &[]).may_go_stale());
        assert!(reading(key, None, &[local]).may_go_stale());
        assert!(reading(key, None, &["step:doc"]).may_go_stale());
    }
    // Control: a part of a choice stops being an item once it has a source, and is there still.
    let other = reading("taken:function:doc", Some("Old reason"), &[]);
    assert!(other.has_reasons() && !other.may_go_stale());
}

#[test]
fn a_key_that_is_no_item_any_more_is_labelled_by_what_it_names() {
    use atlas_api::words::{gone_label, step_key_of};
    assert_eq!(gone_label(&step_key_of("param", Some(5))), "argument 6");
    assert_eq!(gone_label(&step_key_of("doc", None)), "description");
    assert_eq!(gone_label("function:0x40"), "fn_40");
    assert_eq!(gone_label("global:0x40"), "global 0x40");
    assert_eq!(gone_label("local:stack:-0x28"), "stack:-0x28");
}

/// Control: each of the three things a step needs, taken away alone.
#[test]
fn only_an_open_step_with_a_form_takes_a_reason() {
    use atlas_api::{Step, StepState};
    let step = |kind: &str, form, state| -> Step {
        let mut step: Step = serde_json::from_value(serde_json::json!({
            "label": kind, "text": "", "state": "todo", "why": "", "kind": kind, "form": form
        }))
        .unwrap();
        step.state = state;
        step
    };
    for state in [
        StepState::Todo,
        StepState::Current,
        StepState::Waiting,
        StepState::Unsourced,
    ] {
        assert!(step("doc", true, state).takes_reason(), "{state:?}");
        assert!(!step("libc", false, state).takes_reason(), "{state:?}");
        assert!(!step("ready", true, state).takes_reason(), "{state:?}");
    }
    assert!(!step("doc", true, StepState::Done).takes_reason());
}
