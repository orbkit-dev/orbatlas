//! atl-107.1: constants keep model attribution through the application and API queries.
use atlas_api::Source;
use atlas_app::{api, constants, NamesPath, Session};
use serde_json::json;

/// A source on either a value or a binding can back either part. Controls: a person's
/// reading remains reusable, and removing the source removes its reuse chip.
#[test]
fn constant_forms_reuse_model_readings_without_offering_manual_entry() {
    for holder in ["value", "binding"] {
        for model in [true, false] {
            let mut source = json!({"for": [holder], "kind": "reading",
                "image": "synthetic.sprx", "at": "0x10"});
            if model {
                source["kind"] = json!("model-reading");
                source["model"] = json!("example/model");
                source["insn"] = json!("mov eax, 1");
            }
            for present in [true, false] {
                let sources = if present {
                    vec![source.clone()]
                } else {
                    vec![]
                };
                let mut doc = json!({"schema": "orbatlas-names/1", "library": "libSceTiny",
                    "constants": [{"set": "TinyMode", "kind": "enum", "base": "int32_t",
                        "values": [{"value": 0, "name": "TINY_NONE", "sources": []}]}],
                    "bindings": [{"set": "TinyMode", "type": "int32_t", "sources": []}]});
                if holder == "value" {
                    doc["constants"][0]["values"][0]["sources"] = json!(sources);
                } else {
                    doc["bindings"][0]["sources"] = json!(sources);
                }
                let text = atlas_choices::names::write(doc.as_object().unwrap(), "");
                let session = Session::from_parts(
                    NamesPath::new(
                        std::env::temp_dir()
                            .join("atlas-model-constant-forms/names/libSceTiny.yaml"),
                    )
                    .unwrap(),
                    json!({"schema": "orbatlas/1", "library": "libSceTiny",
                        "image": {"name": "synthetic.sprx", "firmware": "1.00"},
                        "functions": {}}),
                    Some(&text),
                )
                .unwrap();
                for part in ["value", "binding"] {
                    let form = session.constant_source_form("TinyMode", part).unwrap();
                    assert_eq!(
                        form.reuse.len(),
                        usize::from(present),
                        "{holder}, {model}, {part}"
                    );
                    if present {
                        let reused = &form.reuse[0];
                        let (written, _) = session
                            .source_of(part, &[], &reused.set, &|_| None)
                            .unwrap();
                        let mut expected = source.clone();
                        expected["for"] = json!([part]);
                        assert_eq!(written, expected);
                        assert_eq!(reused.cited.kind, source["kind"].as_str().unwrap());
                        assert_eq!(
                            reused.backs,
                            [if holder == "value" {
                                "TINY_NONE"
                            } else {
                                "a binding"
                            }]
                        );
                    }
                    let level = &form
                        .kinds
                        .iter()
                        .find(|k| k.kind == "model-reading")
                        .expect("model readings can be reused")
                        .level;
                    assert_eq!(level.label, "model");
                    assert!(level.choices.is_empty());
                    assert!(level.typed.is_none());
                    assert_eq!(
                        level.none.as_deref(),
                        Some(
                            "A model records its source with its choice; reuse one already given."
                        )
                    );
                    // Control: a person can still enter a new reading's image and address.
                    let reading = &form
                        .kinds
                        .iter()
                        .find(|k| k.kind == "reading")
                        .unwrap()
                        .level;
                    assert_eq!(reading.label, "image");
                    let address = reading.choices[0].next.as_ref().unwrap();
                    assert_eq!(address.typed.as_ref().unwrap().key, "at");
                }
            }
        }
    }
}

#[test]
fn constants_queries_distinguish_model_and_person_sources() {
    for model in [true, false] {
        let source = if model {
            json!({"for": ["name"], "kind": "model-reading", "model": "example/model",
                "image": "synthetic.sprx", "at": "0x10", "insn": "mov eax, 1"})
        } else {
            json!({"for": ["name"], "kind": "reading", "image": "synthetic.sprx", "at": "0x10"})
        };
        let doc = json!({"schema": "orbatlas-names/1", "library": "libSceTiny",
            "constants": [{"set": "TinyMode", "kind": "enum", "base": "int32_t",
                "values": [{"value": 0, "name": "TINY_NONE", "note": "An authored note.",
                    "sources": [source.clone()]}]}]});
        let text = atlas_choices::names::write(doc.as_object().unwrap(), "");
        let session = Session::from_parts(
            NamesPath::new(
                std::env::temp_dir().join("atlas-model-constants/names/libSceTiny.yaml"),
            )
            .unwrap(),
            json!({"schema": "orbatlas/1", "library": "libSceTiny", "functions": {}}),
            Some(&text),
        )
        .unwrap();
        let view = constants::set_view(&session, "libSceTiny", "TinyMode").unwrap();
        let api = api::constants::set("libSceTiny", &view, &|_| None, vec![]).unwrap();
        let value = &api.values[0];
        let who = if model { "model" } else { "yours" };
        assert_eq!(value.origin, who);
        assert_eq!(value.note.as_deref(), Some("An authored note."));
        assert_eq!(view.values[0].sources, vec![source]);
        assert_eq!(value.sources.len(), 1);
        assert_eq!(
            matches!(value.sources[0], Source::ModelReading { .. }),
            model
        );
        assert_eq!(value.from.contains("a model's"), model);
        assert_eq!(value.from.contains("a person's"), !model);
        assert_eq!(api.source.contains("a model named"), model);
        if model {
            for detail in ["example/model", "synthetic.sprx", "0x10", "mov eax, 1"] {
                assert!(value.from.contains(detail), "{}", value.from);
            }
        }
        let list = api::constants::list(&constants::list(&session));
        let row = list
            .groups
            .iter()
            .flat_map(|g| &g.rows)
            .find(|r| r.name == "TinyMode")
            .unwrap();
        assert_eq!(row.badge, who);
    }
}
