//! ATL-82: display spellings survive the recording, without changing symbols.
use atlas_api::{Atlas, CallAt, CallCard, FunctionId, ListGroup, ListQuery, ListRow, Summary};
use atlas_fake::{Fake, Recording};

#[test]
fn demangled_answers_are_replayed_and_absent_fields_stay_absent() {
    let f = FunctionId::base("libOrbTest", "invented-nid");
    let call = CallAt {
        function: f.clone(),
        line: 0,
        call: 0,
    };
    let q = ListQuery::of(&f.library);
    for extra in [Some("OrbTest::read(int)".to_string()), None] {
        let card = CallCard {
            callee: Some(f.clone()),
            library: f.library.clone(),
            function: f.function.clone(),
            name: "_ZN7OrbTest4readEi".into(),
            demangled: extra.clone(),
            state: "measured".into(),
            said: None,
            signature: None,
            doc: None,
            from: String::new(),
            follow: String::new(),
            followable: true,
            passed: false,
            same: None,
        };
        let summary = Summary {
            function: f.clone(),
            demangled: extra.clone(),
            sections: vec![],
            direct: None,
            same: None,
        };
        let row = ListRow {
            function: f.clone(),
            name: card.name.clone(),
            demangled: extra.clone(),
            description: None,
            named: true,
            listed: None,
            tag: None,
            permille: 0,
            contradiction: false,
            callers: None,
            left: vec![],
            conflict: None,
        };
        let mut r = Recording::default();
        r.cards.push((call.clone(), Ok(card.clone())));
        r.code_views
            .listing_cards
            .push((call.clone(), Ok(card.clone())));
        r.code_views
            .summaries
            .push((f.clone(), Ok(summary.clone())));
        r.function_views.lists.push((
            q.clone(),
            Ok(atlas_api::FunctionList {
                library: f.library.clone(),
                progress: String::new(),
                tally: Default::default(),
                sets: vec![],
                groups: vec![ListGroup {
                    group: "named".into(),
                    label: "named".into(),
                    rows: vec![row.clone()],
                }],
                libraries: vec![],
                unmeasured: vec![],
                unavailable_images: vec![],
            }),
        ));
        let json = serde_json::to_string(&r).expect("record");
        let fake = Fake::new(serde_json::from_str(&json).expect("replay"));
        let at = fake.revision();
        assert_eq!(fake.call_card(at, &call), Ok(card.clone()));
        assert_eq!(fake.listing_card(at, &call), Ok(card));
        assert_eq!(fake.summary(at, &f), Ok(summary));
        assert_eq!(
            fake.function_list(at, &q).expect("list").groups[0].rows[0],
            row
        );
        // Control: no demangled field is invented when the answer supplies none.
        assert_eq!(json.contains("OrbTest::read(int)"), extra.is_some());
        assert!(!json.contains("\"name\":\"OrbTest::read(int)\""));
    }
}
