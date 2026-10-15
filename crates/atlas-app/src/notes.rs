// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A person's notes on functions (atlas-api's `Edit::Note`): the `note` of a function's entry in
//! names/, a reminder of the person's own. Read here, one path, for every place that shows them:
//! the function's page, the queue's mark, the palette's list and `atlas-cli notes`. No generator
//! reads it: a note claims nothing, so no header, manual page or site carries it.

use atlas_api::{FunctionId, FunctionNote};
use serde_json::{Map, Value};

/// The note of a function's entry, where it says anything.
pub fn of(entry: &Value) -> Option<&str> {
    entry
        .get("note")
        .and_then(Value::as_str)
        .filter(|n| !n.trim().is_empty())
}

/// Every function of `library`'s names file `names` with a note, in the file's order, each once
/// (the first entry of a NID that has one, where several arms of it are written).
pub fn in_names(platform: &str, library: &str, names: &Map<String, Value>) -> Vec<FunctionNote> {
    let mut out: Vec<FunctionNote> = Vec::new();
    let entries = names.get("functions").and_then(Value::as_array);
    for entry in entries.into_iter().flatten() {
        let (Some(name), Some(note)) = (entry["function"].as_str(), of(entry)) else {
            continue;
        };
        let nid = atlas_shared::nid(name);
        if out.iter().any(|n| n.function.function == nid) {
            continue;
        }
        out.push(FunctionNote {
            platform: platform.to_string(),
            function: FunctionId {
                library: library.to_string(),
                function: nid,
            },
            name: name.to_string(),
            ready: entry["ready"] == true,
            note: note.to_string(),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A function whose entry has a note is listed with it, ready or not; the control: one
    /// without a note, or with a blank one, is not.
    #[test]
    fn only_a_function_with_a_note_is_listed() {
        let names = json!({"functions": [
            {"function": "sceTinyTakesPath", "ready": true, "note": "returns an error code\nlater"},
            {"function": "sceTinyTakesMode"},
            {"function": "sceTinyTakesBuffer", "note": "  \n"},
            {"function": "sceTinyErrnoWrapper", "note": "come back"},
        ]});
        let listed = in_names("ps4", "libSceTiny", names.as_object().unwrap());
        let shown: Vec<(&str, bool, &str)> = listed
            .iter()
            .map(|n| (n.name.as_str(), n.ready, n.first_line()))
            .collect();
        assert_eq!(
            shown,
            [
                ("sceTinyTakesPath", true, "returns an error code"),
                ("sceTinyErrnoWrapper", false, "come back"),
            ]
        );
        assert_eq!(
            listed[0].function.function,
            atlas_shared::nid("sceTinyTakesPath")
        );
        assert_eq!(listed[0].platform, "ps4");
    }
}
