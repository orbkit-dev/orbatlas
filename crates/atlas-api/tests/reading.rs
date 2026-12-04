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
