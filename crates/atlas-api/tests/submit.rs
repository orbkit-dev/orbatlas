use atlas_api::*;

#[test]
fn structured_submission_refusals_keep_every_identity_and_source_on_the_wire() {
    let source = Source::ModelReading {
        model: "synthetic/model".into(),
        image: "synthetic.sprx".into(),
        at: "0x10".into(),
        insn: "ret".into(),
    };
    let items = vec![
        SubmitItem::Step {
            kind: "param".into(),
            position: Some(0),
        },
        SubmitItem::Reading {
            key: "function:0x10".into(),
        },
        SubmitItem::Edit {
            path: vec![1, 2],
            field: Some("source".into()),
        },
    ]
    .into_iter()
    .map(|item| SubmitIssue {
        item,
        label: "synthetic item".into(),
        why: "still open".into(),
        source: Some(source.clone()),
    })
    .collect();
    let refusal = SubmitRefusal::Items { items };
    let json = serde_json::to_string(&refusal).unwrap();
    assert_eq!(
        serde_json::from_str::<SubmitRefusal>(&json).unwrap(),
        refusal
    );
    // Control: losing the source or a nested path changes the structured reply.
    let mut less = serde_json::to_value(&refusal).unwrap();
    less["items"][2]["item"]["path"] = serde_json::json!([1]);
    assert_ne!(
        serde_json::from_value::<SubmitRefusal>(less).unwrap(),
        refusal
    );
    let mut less = serde_json::to_value(&refusal).unwrap();
    less["items"][2]["source"] = serde_json::Value::Null;
    assert_ne!(
        serde_json::from_value::<SubmitRefusal>(less).unwrap(),
        refusal
    );
}
