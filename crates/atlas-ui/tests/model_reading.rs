//! atl-107.1: evidence says which model read which instruction, apart from a person.
use atlas_api::{By, Source};
use atlas_ui::{
    components::source::source_kind_of,
    theme::{SourceKind, Tokens},
    words,
};

#[test]
fn evidence_words_and_badges_distinguish_model_and_person_readings() {
    let model = Source::ModelReading {
        model: "example/model".into(),
        image: "synthetic.sprx".into(),
        at: "0x10".into(),
        insn: "mov eax, 1".into(),
    };
    let attribution = By::ModelReading {
        model: "example/model".into(),
        image: "synthetic.sprx".into(),
        at: "0x10".into(),
        insn: "mov eax, 1".into(),
    };
    for text in [
        words::source_said(&model),
        words::pick_words(&model.pick()),
        words::by(&attribution),
    ] {
        for detail in [
            "model",
            "example/model",
            "synthetic.sprx",
            "0x10",
            "mov eax, 1",
        ] {
            assert!(text.contains(detail), "{text}");
        }
    }
    assert_eq!(source_kind_of(&model), SourceKind::Model);
    assert_eq!(SourceKind::Model.words(), "model");
    // Control: a person's reading has different words and a different badge.
    let person = Source::Reading {
        corpus: None,
        image: "synthetic.sprx".into(),
        at: "0x10".into(),
    };
    assert_ne!(words::source_said(&model), words::source_said(&person));
    assert_ne!(source_kind_of(&model), source_kind_of(&person));
    let theme = Tokens::default();
    assert_ne!(
        theme.source(source_kind_of(&model)),
        theme.source(source_kind_of(&person))
    );
}
