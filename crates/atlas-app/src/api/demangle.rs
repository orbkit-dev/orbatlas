//! decision-32: readable names are display data, never a replacement symbol.

pub fn name(symbol: &str) -> Option<String> {
    if !symbol.starts_with("_Z") {
        return None;
    }
    cpp_demangle::Symbol::new(symbol).ok()?.demangle().ok()
}

pub fn matches(symbol: &str, search: &str) -> bool {
    name(symbol).is_some_and(|n| n.to_lowercase().contains(&search.to_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readable_names_are_optional_and_searchable() {
        assert_eq!(
            name("_ZN7OrbTest4readEi").as_deref(),
            Some("OrbTest::read(int)")
        );
        assert!(matches("_ZN7OrbTest4readEi", "orbtest::READ(int)"));
        // Controls: the symbol alone does not contain the readable search, and a different
        // function cannot match it. Ordinary and malformed names add no display text.
        assert!(!"_ZN7OrbTest4readEi".contains("OrbTest::read(int)"));
        assert!(!matches("_ZN7OrbTest5writeEi", "read(int)"));
        assert_eq!(name("orb_read"), None);
        assert_eq!(name("_Zbroken"), None);
    }
}
