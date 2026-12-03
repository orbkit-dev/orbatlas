//! atl-107.1: constants keep model attribution through the application and API queries.
use atlas_api::Source;
use atlas_app::{api, constants, NamesPath, Session};
use serde_json::json;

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
