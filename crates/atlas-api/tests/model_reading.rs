//! atl-107.1: provenance is data, including after a commit's history has gone.
use atlas_api::{Origin, Source};

fn reading() -> Source {
    Source::ModelReading {
        model: "example/model".into(),
        image: "synthetic.sprx".into(),
        at: "0x10".into(),
        insn: "mov eax, 1".into(),
    }
}

#[test]
fn model_reading_round_trips_and_missing_address_or_instruction_is_refused() {
    let source = reading();
    let json = serde_json::to_value(&source).unwrap();
    assert_eq!(json["kind"], "model-reading");
    assert_eq!(
        serde_json::from_value::<Source>(json.clone()).unwrap(),
        source
    );
    assert_eq!(Source::from_pick(&source.pick()).unwrap(), source);
    assert_eq!(
        source.words(),
        "model-reading example/model synthetic.sprx 0x10 mov eax, 1"
    );
    // Controls: each required field removed from otherwise identical JSON and picks.
    for key in ["model", "image", "at", "insn"] {
        let mut missing = json.clone();
        missing.as_object_mut().unwrap().remove(key);
        assert!(serde_json::from_value::<Source>(missing).is_err(), "{key}");
        let mut pick = source.pick();
        pick.remove(key);
        assert_eq!(Source::from_pick(&pick).unwrap_err().field, key);
    }
}

#[test]
fn model_reading_has_its_own_origin() {
    assert_eq!(Origin::of(&reading()), Origin::Model);
    assert_eq!(Origin::of_kind("model-reading"), Origin::Model);
    // Control: replacing the model's source by a person's changes who says so.
    let person = Source::Reading {
        corpus: None,
        image: "synthetic.sprx".into(),
        at: "0x10".into(),
    };
    assert_eq!(Origin::of(&person), Origin::Person);
    assert_ne!(Origin::of(&person), Origin::of(&reading()));
}
