use atlas_api::{DataXrefsAsk, Refusal, MAX_DATA_XREFS};

#[test]
fn data_ranges_and_bounds_refuse_empty_overflowing_and_unbounded_requests() {
    let ask = DataXrefsAsk {
        library: "synthetic".into(),
        image: None,
        address: 0x8000,
        size: 8,
        limit: 3,
    };
    assert_eq!(ask.end().unwrap(), 0x8008);
    assert_eq!(
        serde_json::from_str::<DataXrefsAsk>(&serde_json::to_string(&ask).unwrap()).unwrap(),
        ask
    );
    // Controls remove the range, its representable end, or its bound.
    for (field, changed) in [
        (
            "size",
            DataXrefsAsk {
                size: 0,
                ..ask.clone()
            },
        ),
        (
            "size",
            DataXrefsAsk {
                address: u64::MAX - 3,
                ..ask.clone()
            },
        ),
        (
            "limit",
            DataXrefsAsk {
                limit: 0,
                ..ask.clone()
            },
        ),
        (
            "limit",
            DataXrefsAsk {
                limit: MAX_DATA_XREFS + 1,
                ..ask.clone()
            },
        ),
    ] {
        assert!(matches!(changed.end(), Err(Refusal::Refused {field: Some(f), ..}) if f == field));
    }
    assert_eq!(
        DataXrefsAsk {
            address: u64::MAX - 8,
            ..ask
        }
        .end()
        .unwrap(),
        u64::MAX
    );
}
