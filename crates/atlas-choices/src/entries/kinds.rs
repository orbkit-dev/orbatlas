//! The source-bearing entries of the names and annotations schemas. This vocabulary also
//! makes consumers decide exhaustively how each entry's evidence is owned.

macro_rules! entry_kinds {
    (names { $($name:ident => $name_key:literal),* $(,)? }
     annotations { $($annotation:ident => $annotation_key:literal),* $(,)? }
     nested { $($nested:ident),* $(,)? }) => {
        /// Every schema entry that may carry its own sources.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum SourceEntryKind { $($name,)* $($annotation,)* $($nested),* }
        impl SourceEntryKind {
            /// Every source-bearing entry, including nested choices.
            pub const ALL: &[Self] = &[$(Self::$name,)* $(Self::$annotation,)* $(Self::$nested),*];
        }
        const NAMES_SECTIONS: &[(SourceEntryKind, &str)] = &[$((SourceEntryKind::$name, $name_key)),*];
        const ANNOTATION_SECTIONS: &[(SourceEntryKind, &str)] = &[$((SourceEntryKind::$annotation, $annotation_key)),*];
        pub(crate) const ANNOTATION_SECTION_KEYS: &[&str] = &[$($annotation_key),*];
    };
}
entry_kinds! {
    names {
        Function => "functions", Structure => "structures", LegacyLabel => "labels",
        ConstantSet => "constants", Binding => "bindings", Object => "objects",
    }
    annotations {
        InternalFunction => "functions", Local => "locals", Global => "globals",
        ImageStructure => "structures", ReadingOpen => "reading_open",
    }
    nested { Parameter, Arity, Error, Field, ConstantValue, ImageField }
}

impl SourceEntryKind {
    /// A source-bearing section in the selected schema; header keys have no sources.
    pub fn section(section: &str, annotations: bool) -> Option<Self> {
        let sections = if annotations {
            ANNOTATION_SECTIONS
        } else {
            NAMES_SECTIONS
        };
        sections
            .iter()
            .find(|(_, key)| *key == section)
            .map(|(kind, _)| *kind)
    }

    /// A nested source keeps its enclosing identity, but has its own entry kind.
    pub fn child(self, key: &str) -> Self {
        match (self, key) {
            (Self::Function, "params") => Self::Parameter,
            (Self::Function, "arity") => Self::Arity,
            (Self::Function, "errors") => Self::Error,
            (Self::Structure, "fields") => Self::Field,
            (Self::ImageStructure, "fields") => Self::ImageField,
            (Self::ConstantSet, "values") => Self::ConstantValue,
            _ => self,
        }
    }
}
