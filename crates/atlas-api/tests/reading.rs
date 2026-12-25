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
        verdict: atlas_api::Verdict::Accept,
        checks: vec![],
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
