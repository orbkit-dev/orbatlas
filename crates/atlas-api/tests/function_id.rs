//! Image identity and the legacy wire shape, using invented function and image names only.
use std::collections::{BTreeSet, HashSet};

use atlas_api::FunctionId;

#[test]
fn base_function_ids_round_trip_with_unchanged_bytes() {
    for function in ["inventedNid", "fn_100"] {
        let legacy = format!(r#"{{"library":"libSynthetic","function":"{function}"}}"#);
        let base: FunctionId = serde_json::from_str(&legacy).unwrap();
        assert_eq!(base, FunctionId::base("libSynthetic", function));
        assert_eq!(serde_json::to_string(&base).unwrap(), legacy);
        let pretty =
            format!("{{\n  \"library\": \"libSynthetic\",\n  \"function\": \"{function}\"\n}}");
        assert_eq!(serde_json::to_string_pretty(&base).unwrap(), pretty);
        assert_eq!(base.image, None);

        // Control: otherwise identical ids with an explicit image must write that field.
        let other = FunctionId::in_image("libSynthetic", function, "alternate.sprx");
        let wire = serde_json::to_string(&other).unwrap();
        assert_eq!(
            wire,
            format!(
                r#"{{"library":"libSynthetic","function":"{function}","image":"alternate.sprx"}}"#
            )
        );
        assert_eq!(serde_json::from_str::<FunctionId>(&wire).unwrap(), other);
        assert_ne!(wire, legacy);
    }
}

#[test]
fn image_participates_in_equality_hashing_and_ordering() {
    let base = FunctionId::base("libSynthetic", "fn_100");
    let a = FunctionId::in_image("libSynthetic", "fn_100", "a.sprx");
    let b = FunctionId::in_image("libSynthetic", "fn_100", "b.sprx");
    assert_ne!(base, a);
    assert_ne!(a, b);
    let ids = [base.clone(), a.clone(), b.clone()];
    assert_eq!(HashSet::from(ids.clone()).len(), 3);
    assert_eq!(
        BTreeSet::from(ids).into_iter().collect::<Vec<_>>(),
        [base.clone(), a, b]
    );
    // Control: without the image the same function collapses to one identity.
    assert_eq!(HashSet::from([base.clone(), base.clone()]).len(), 1);
    assert_eq!(BTreeSet::from([base.clone(), base]).len(), 1);
}
