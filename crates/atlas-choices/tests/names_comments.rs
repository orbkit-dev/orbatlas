// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-98: a comment in the body of a names file survives a rewrite. names/ cannot be regenerated,
//! so a comment a save dropped would be gone for good. Each check has its control: `write`, which
//! knows no comments, loses them; an edit that removes a comment's line moves it, never drops it.

use atlas_choices::names::{preamble, read_commented, write, write_commented, Comments, MOVED};
use serde_json::{json, Map, Value};

/// A names file with a comment before every kind of line the format has.
const COMMENTED: &str = r#"# the preamble
schema: "ps4-abi-names/1"
# before a top-level key
library: "libSceFoo"

# before the section
functions:
# before an item
- function: "sceFoo"
  # before a key
  returns: "int32_t"
  params:
  # before the first parameter
  - {"name": "a", "type": "int32_t"}
  # before the second parameter
  - {"name": "b", "type": "void *"}
- function: "sceBar"
  returns: "void"

labels:
# before a label
- {"address": "0x10", "name": "helper"}

# at the end of the file
"#;

fn commented() -> (Map<String, Value>, Comments) {
    read_commented(COMMENTED).expect("reads")
}

fn rewrite(doc: &Map<String, Value>, comments: &Comments) -> String {
    write_commented(doc, &preamble(COMMENTED), comments)
}

/// Every comment goes back before the line it preceded, and the file is rewritten byte for byte.
/// The control is `write`, which knows no comments: the same document loses every one of them.
#[test]
fn body_comments_survive_a_rewrite_byte_for_byte() {
    let (doc, comments) = commented();
    assert_eq!(8, comments.lines().len(), "{:?}", comments.lines());
    assert_eq!(COMMENTED, rewrite(&doc, &comments));
    let bare = write(&doc, &preamble(COMMENTED));
    assert_ne!(COMMENTED, bare);
    assert!(
        !bare.contains("# before an item"),
        "control: write drops them"
    );
}

/// A renamed item keeps its comments; a comment on a parameter follows that parameter when one
/// before it is removed. Controls: without the rename, the comment is not placed before the item but
/// moved to the end; the removed parameter's own comment is still in the file, moved, not dropped.
#[test]
fn comments_follow_their_line_through_an_edit_and_are_never_dropped() {
    let (mut doc, mut comments) = commented();
    doc["functions"][0]["function"] = json!("sceFooRenamed");
    let unrenamed = rewrite(&doc, &comments);
    assert!(!unrenamed.contains("# before an item\n- function: \"sceFooRenamed\""));
    assert!(unrenamed.contains(MOVED), "control: moved, not lost");
    comments.rename("functions", &json!("sceFoo"), &json!("sceFooRenamed"));
    let renamed = rewrite(&doc, &comments);
    assert!(
        renamed.contains("# before an item\n- function: \"sceFooRenamed\""),
        "{renamed}"
    );
    assert!(!renamed.contains(MOVED), "{renamed}");

    if let Some(params) = doc["functions"][0]["params"].as_array_mut() {
        params.remove(0);
    }
    let text = rewrite(&doc, &comments);
    assert!(
        text.contains("  # before the second parameter\n  - {\"name\": \"b\""),
        "{text}"
    );
    let moved = text.split(MOVED).nth(1).expect("a moved block");
    assert!(moved.contains("# before the first parameter"), "{text}");
    for line in commented().1.lines() {
        assert!(text.contains(line), "{line:?} lost:\n{text}");
    }
    // What was written reads back to the same document, and rewrites to itself.
    let (again, kept) = read_commented(&text).expect("reads back");
    assert_eq!(doc, again);
    assert_eq!(text, write_commented(&again, &preamble(&text), &kept));
}
