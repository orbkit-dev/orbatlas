//! String keys for UI state retain the complete function identity. Base keys keep their
//! legacy spelling so the viewer's saved state remains usable.

use atlas_api::FunctionId;

pub(crate) fn of(function: &FunctionId, separator: &str) -> String {
    if function.image.is_some() {
        ron::to_string(function).expect("function identity serializes")
    } else {
        format!("{}{separator}{}", function.library, function.function)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_retain_images_and_base_keys_keep_their_spelling() {
        let base = FunctionId::base("libSynthetic", "fn_100");
        let a = FunctionId::in_image("libSynthetic", "fn_100", "a.sprx");
        let b = FunctionId::in_image("libSynthetic", "fn_100", "b.sprx");
        for separator in ["/", ":"] {
            assert_eq!(
                of(&base, separator),
                format!("libSynthetic{separator}fn_100")
            );
            let keys = [of(&base, separator), of(&a, separator), of(&b, separator)];
            assert_eq!(std::collections::BTreeSet::from(keys).len(), 3);
            assert_eq!(ron::from_str::<FunctionId>(&of(&a, separator)).unwrap(), a);
            assert_eq!(ron::from_str::<FunctionId>(&of(&b, separator)).unwrap(), b);
            // Control: removing the image collapses the keys.
            assert_eq!(
                of(&FunctionId::base(&a.library, &a.function), separator),
                of(&base, separator)
            );
        }
    }
}
