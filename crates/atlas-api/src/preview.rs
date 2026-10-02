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
