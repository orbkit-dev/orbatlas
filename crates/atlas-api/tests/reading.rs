use atlas_api::{FunctionId, Reading, ReadingItem, ReadingNeed};
#[test]
fn reasons_allow_submission_without_settling_a_reading() {
    let mut r = Reading {
        function: FunctionId {
            library: "synthetic".into(),
            function: "fn_10".into(),
        },
        image: "synthetic.sprx".into(),
        address: 16,
        items: vec![ReadingItem {
            key: "function:0x10".into(),
            label: "fn_10".into(),
            needs: vec![ReadingNeed::Name],
            left_open: None,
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
            function: FunctionId {
                library: "synthetic".into(),
                function: "fn_10".into(),
            },
            image: "synthetic.sprx".into(),
            address: 16,
            items: vec![ReadingItem {
                key: "variable:iVar1".into(),
                label: "chosen_local".into(),
                needs: vec![],
                left_open: Some("Needs a caller".into()),
            }],
        }],
    };
    assert_eq!(review.open_reading_items(), 0);
    // Control: keep the reason but take away the choice; it counts without a reason diff.
    review.readings[0].items[0].needs.push(ReadingNeed::Name);
    assert_eq!(review.open_reading_items(), 1);
    let encoded = serde_json::to_string(&review).unwrap();
    assert_eq!(
        serde_json::from_str::<atlas_api::Review>(&encoded).unwrap(),
        review
    );
}
