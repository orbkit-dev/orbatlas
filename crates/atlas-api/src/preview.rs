//! ATL-17, the live preview: a library's headers, and the site's pages, generated from the
//! project's names as they are now, unsaved edits included, by the generator's own code.

use serde::{Deserialize, Serialize};

/// One file the generator writes.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GeneratedFile {
    /// Its name under `include/orbis/`.
    pub name: String,
    pub text: String,
}

/// What the library's own header says of its `_Static_assert`s when compiled alone for the
/// console by the pinned clang.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Asserts {
    /// It compiles: every one of its `count` asserts holds.
    Hold { count: usize, by: String },
    /// It does not: the compiler's first error.
    Fail {
        count: usize,
        by: String,
        error: String,
    },
    /// Not compiled: there is no header, or no pinned clang.
    NotRun { why: String },
}

/// A library's headers as `atlas-cli generate --library <library>` would write them now.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct HeaderPreview {
    pub library: String,
    /// Every file written for the library, its own header first; none where it is refused.
    pub files: Vec<GeneratedFile>,
    /// Why the generator writes nothing: a name contradicting the measurement, among others.
    pub refused: Option<String>,
    pub asserts: Asserts,
}

/// A file of the site as `atlas-cli site` would write it now, by its path in the site.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PreviewFile {
    pub path: String,
    pub content_type: String,
    pub body: String,
}
