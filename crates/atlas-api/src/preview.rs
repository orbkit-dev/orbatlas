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
    /// Every declaration of the library's own header, in the file's order (ATL-55.10, board
    /// `Header`): what the file is clicked by, and what each says of its entry.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub declarations: Vec<HeaderDeclaration>,
}

/// What a declaration of a header declares.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeclarationKind {
    Structure,
    Function,
}

/// A declaration of a library's own header, by the generator's own lines of it (ATL-55.10).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct HeaderDeclaration {
    /// What each part rests on; the front end words the facts, keeping precise detail on hover.
    #[serde(default, skip_serializing_if = "evidence_empty")]
    pub evidence: std::sync::Arc<Vec<HeaderEvidence>>,
    pub kind: DeclarationKind,
    /// The name it is declared by.
    pub name: String,
    /// The function a function's declaration is of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub function: Option<crate::FunctionId>,
    /// A structure's layout, by its key, where one is bound to it: what Structures opens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<String>,
    /// Its lines of the library's own header (its evidence link, its definition, its asserts):
    /// the first, and one past the last.
    pub first: usize,
    pub end: usize,
    /// The line says less than its entry (the argument list left out): the function's result
    /// says why ([`crate::FunctionResult::left_out`]).
    pub says_less: bool,
    /// Its entry is marked ready.
    pub ready: bool,
    /// A structure's fields, of them the regions no access gave a type (filler), and its size
    /// where measured.
    #[serde(default)]
    pub fields: u32,
    #[serde(default)]
    pub filler: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
}

fn evidence_empty(value: &std::sync::Arc<Vec<HeaderEvidence>>) -> bool {
    value.is_empty()
}

/// A declaration's evidence, with the source and location kept apart from its wording.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct HeaderEvidence {
    pub fact: HeaderFact,
    pub origin: crate::Origin,
    pub source: Option<crate::By>,
    pub at: Vec<crate::Where>,
    pub precise: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "fact", rename_all = "snake_case")]
pub enum HeaderFact {
    NameHashes {
        nid: String,
    },
    Chosen {
        element: crate::Element,
        value: String,
    },
    Measured {
        value: crate::Fact,
    },
    Access {
        offset: i64,
        width: u64,
        access: String,
        /// Where only the code was read making it: where, and through which calls (atl-107.87).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        read: Option<String>,
    },
    /// What was known of the bytes at `offset` without a console's dump of them (atl-107.94), as a
    /// reader is told it.
    Known {
        offset: u64,
        said: String,
    },
}

/// A file of the site as `atlas-cli site` would write it now, by its path in the site.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PreviewFile {
    pub path: String,
    pub content_type: String,
    /// Its bytes: a page's text, or the headers' archive (ATL-18). Recorded as a string where they
    /// are UTF-8, else as a list of bytes ([`body`]).
    #[serde(with = "body")]
    pub body: Vec<u8>,
}

/// [`PreviewFile::body`] as a recording holds it: text as text, anything else byte by byte.
mod body {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize, Deserialize)]
    #[serde(untagged)]
    enum Body {
        Text(String),
        Bytes(Vec<u8>),
    }

    pub fn serialize<S: Serializer>(bytes: &[u8], s: S) -> Result<S::Ok, S::Error> {
        match std::str::from_utf8(bytes) {
            Ok(text) => text.serialize(s),
            Err(_) => bytes.serialize(s),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        Ok(match Body::deserialize(d)? {
            Body::Text(t) => t.into_bytes(),
            Body::Bytes(b) => b,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::PreviewFile;

    /// Text is recorded as text and binary as bytes, and each reads back; the control: the same
    /// bytes recorded the other way are not the text form.
    #[test]
    fn a_body_reads_back_as_text_or_bytes() {
        let file = |body: Vec<u8>| PreviewFile {
            path: "p".into(),
            content_type: "t".into(),
            body,
        };
        let text = serde_json::to_value(file(b"<p>".to_vec())).expect("written");
        assert_eq!(text["body"], "<p>");
        let binary = file(vec![0x1f, 0x8b, 0xff]);
        let v = serde_json::to_value(&binary).expect("written");
        assert_eq!(v["body"], serde_json::json!([0x1f, 0x8b, 0xff]));
        assert_eq!(
            serde_json::from_value::<PreviewFile>(v).expect("read"),
            binary
        );
        assert_eq!(
            serde_json::from_value::<PreviewFile>(text).expect("read"),
            file(b"<p>".to_vec())
        );
    }
}
