//! Which functions take the structure a field is of, and in which register (atl-107.96).
use super::*;

fn names(functions: Value, structure: Value) -> Map<String, Value> {
    let doc = json!({
        "library": "libSceTiny",
        "functions": functions,
        "structures": [structure],
        "constants": [{"set": "SceTinyMode", "kind": "flags", "base": "uint32_t", "values": []}],
    });
    doc.as_object().unwrap().clone()
}

/// A structure with a field of the set at +4, laid over the layouts `keys`.
fn structure(keys: &[&str]) -> Value {
    json!({
        "structure": "SceTinyData",
        "measured": keys,
        "size": 24,
        "fields": [
            {"offset": 0, "name": "size", "type": "uint32_t"},
            {"offset": 4, "name": "mode", "type": "SceTinyMode"},
        ],
    })
}

fn takers(names: &Map<String, Value>) -> Vec<(String, u8)> {
    let uses = field_uses(names, &Value::Null, "SceTinyMode", |_| true);
    let of = uses.into_iter().flat_map(|u| u.field.takers);
    of.collect()
}

#[test]
fn a_structure_is_taken_in_the_register_its_pointer_is_passed_in() {
    let nid = atlas_shared::nid("sceTinyTakes");
    let of = |types: &[&str]| {
        let params: Vec<_> = types.iter().map(|ty| json!({"type": ty})).collect();
        let functions = json!([{"function": "sceTinyTakes", "params": params}]);
        takers(&names(functions, structure(&[])))
    };
    let taken = |argument: u8| vec![(nid.clone(), argument)];
    assert_eq!(of(&["int32_t", "SceTinyData *"]), taken(1));
    // A float is passed in none of the registers that a pointer is.
    assert_eq!(of(&["float", "SceTinyData *"]), taken(0));
    assert_eq!(of(&["double", "int32_t", "const SceTinyData *"]), taken(1));
    assert_eq!(of(&["struct SceTinyData *"]), taken(0));
    // Behind a parameter whose registers are not known, no place is.
    assert_eq!(of(&["SceTinyUnknown", "SceTinyData *"]), []);
    for other in ["SceTinyData", "SceTinyData **", "SceTinyDataOther *"] {
        assert_eq!(of(&[other]), [], "{other}");
    }
}

#[test]
fn a_layout_says_the_function_and_the_argument_it_is_of() {
    let nid = atlas_shared::nid("sceTinyTakes");
    let of = |key: String| takers(&names(json!([]), structure(&[&key])));
    assert_eq!(
        of(format!("libSceTiny:{nid}:arg2")),
        [(nid.clone(), 2)],
        "the layout's own"
    );
    for key in ["libSceOther:N:arg2", "libSceTiny:N:returns"] {
        assert_eq!(of(key.replace('N', &nid)), []);
    }
}

/// A structure of another version is no use of the set, and neither is one that has it nowhere.
#[test]
fn a_set_is_used_by_the_structures_of_the_version_read() {
    let nid = atlas_shared::nid("sceTinyTakes");
    let key = format!("libSceTiny:{nid}:arg0");
    let mut names = names(json!([]), structure(&[&key]));
    let uses = |names: &Map<String, Value>, set: &str, applies: bool| {
        field_uses(names, &Value::Null, set, |_| applies).len()
    };
    assert_eq!(uses(&names, "SceTinyMode", true), 1);
    assert_eq!(uses(&names, "SceTinyMode", false), 0);
    assert_eq!(uses(&names, "SceTinyOther", true), 0);

    assert!(only_fields(&names, "SceTinyMode"));
    names["functions"] = json!([{"function": "sceTinyTakes", "params": [{"type": "SceTinyMode"}]}]);
    assert!(!only_fields(&names, "SceTinyMode"));
}
