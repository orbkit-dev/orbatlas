// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Explicit, byte-preserving migration. No project, store, reference clone or cache is opened.
use std::path::PathBuf;

use atlas_choices::{annotations, names, structure_id};
use serde_json::{Map, Value};

use super::Io;

#[derive(Debug)]
struct Insertion {
    offset: usize,
    text: String,
}

/// Refuse any byte change beyond the planned ID insertions, including a changed existing ID.
fn only_insertions(before: &str, after: &str, plan: &[Insertion]) -> bool {
    let (mut original, mut changed) = (0, 0);
    for insert in plan {
        if insert.offset < original || insert.offset > before.len() {
            return false;
        }
        let count = insert.offset - original;
        if after.as_bytes().get(changed..changed + count)
            != before.as_bytes().get(original..insert.offset)
        {
            return false;
        }
        changed += count;
        if after.as_bytes().get(changed..changed + insert.text.len())
            != Some(insert.text.as_bytes())
        {
            return false;
        }
        changed += insert.text.len();
        original = insert.offset;
    }
    after.as_bytes().get(changed..) == before.as_bytes().get(original..)
}

fn document(text: &str, image: bool) -> Result<Map<String, Value>, String> {
    if image {
        annotations::read(text)
    } else {
        names::read(text)
    }
    .map_err(|e| e.to_string())
}

fn migrated(text: &str) -> Result<(String, Vec<Insertion>), String> {
    // The headers identify the format, independently of the caller's filename.
    let image = text.lines().any(|line| line.starts_with("image: "));
    let doc = if image {
        annotations::read_for_structure_id_migration(text)
    } else {
        names::read_for_structure_id_migration(text)
    }
    .map_err(|error| error.to_string())?;
    if let Some(fault) = structure_id::check_for_migration(&doc).first() {
        return Err(format!("{}: {}", fault.at, fault.message));
    }
    let original = doc
        .get("structures")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let ids = structure_id::adoption_ids(&original);
    let entries: Vec<_> = original
        .iter()
        .zip(&ids)
        .map(|(entry, id)| {
            let mut entry = entry.clone();
            if entry.get("id").is_none() {
                if let Some(id) = id {
                    entry["id"] = id.clone();
                }
            }
            entry
        })
        .collect();
    let mut plan = Vec::new();
    let (mut section, mut index, mut offset) = (false, 0, 0);
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\r', '\n']);
        if body == "structures:" {
            section = true;
        } else if !body.is_empty() && !body.starts_with([' ', '-', '#']) {
            section = false;
        }
        if section && body.starts_with("- ") {
            let entry = original
                .get(index)
                .ok_or("structure text and document disagree")?;
            if entry.get("id").is_none() {
                let id = ids[index]
                    .as_ref()
                    .and_then(Value::as_str)
                    .expect("adopted id")
                    .to_string();
                if image {
                    let brace = body
                        .find('{')
                        .ok_or("an image structure is a JSON object")?;
                    plan.push(Insertion {
                        offset: offset + brace + 1,
                        text: format!("\"id\":\"{id}\","),
                    });
                } else {
                    let eol = if line.ends_with("\r\n") { "\r\n" } else { "\n" };
                    // Without a final newline, insert the separator before the new key and
                    // preserve the absence of a trailing newline.
                    let text = if line.ends_with('\n') {
                        format!("  id: \"{id}\"{eol}")
                    } else {
                        format!("{eol}  id: \"{id}\"")
                    };
                    plan.push(Insertion {
                        offset: offset + line.len(),
                        text,
                    });
                }
            }
            index += 1;
        }
        offset += line.len();
    }
    if index != entries.len() {
        return Err("structures must be explicit entries before assigning IDs; resave legacy inline globals separately".into());
    }
    let mut after = text.to_string();
    for insert in plan.iter().rev() {
        after.insert_str(insert.offset, &insert.text);
    }
    if !only_insertions(text, &after, &plan) {
        return Err("migration changed non-ID bytes".into());
    }
    let expected = {
        let mut doc = doc;
        if !entries.is_empty() {
            doc.insert("structures".into(), Value::Array(entries));
        }
        doc
    };
    if let Some(fault) = structure_id::check(&expected).first() {
        return Err(format!("{}: {}", fault.at, fault.message));
    }
    if document(&after, image)? != expected {
        return Err("migration changed non-ID content".into());
    }
    Ok((after, plan))
}

/// Assign missing structure IDs in the explicitly named files. Existing IDs and every other
/// byte are kept. Running this twice writes nothing on the second run.
pub fn migrate(files: &[PathBuf], io: &mut Io<'_>) -> i32 {
    let mut failed = false;
    for path in files {
        let result = std::fs::read_to_string(path)
            .map_err(|e| e.to_string())
            .and_then(|before| {
                let (after, _) = migrated(&before)?;
                if before != after {
                    std::fs::write(path, after).map_err(|e| e.to_string())?;
                    io.out(&format!("assigned structure IDs: {}", path.display()));
                }
                Ok(())
            });
        if let Err(why) = result {
            io.err(&format!("{}: {why}", path.display()));
            failed = true;
        }
    }
    i32::from(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migration_is_deterministic_idempotent_and_changes_only_id_bytes_with_controls() {
        let id = format!("str_{}", "1".repeat(64));
        for input in [
            format!("# Synthetic\r\nschema: \"orbatlas-names/1\"\r\nlibrary: \"Synthetic\"\r\nstructures:\r\n# retain comment\r\n- structure: \"A\"\r\n  opaque: true\r\n- structure: \"B\"\r\n  id: \"{id}\"\r\n  opaque: true"),
            format!("schema: \"orbatlas-annotations/1\"\nimage: {{\"path\":\"synthetic\",\"sha256\":\"invented\"}}\nstructures:\n- {{ \"name\" : \"A\", \"size\":4}}\n- {{\"name\":\"B\",\"id\":\"{id}\",\"size\":4}}"),
            "structures:\n- structure: \"LastLine\"".into(),
        ] {
            let (first, plan) = migrated(&input).unwrap();
            assert_ne!(input, first, "control: an unmigrated input differs");
            assert_eq!(migrated(&input).unwrap().0, first);
            let (second, second_plan) = migrated(&first).unwrap();
            assert_eq!(first, second);
            assert!(second_plan.is_empty());
            assert!(only_insertions(&input, &first, &plan));
            assert!(only_insertions(&first, &second, &second_plan));
            // Controls: a planted second-run diff and a planted non-ID edit are refused.
            assert!(!only_insertions(&first, &(second + "\n"), &second_plan));
            assert!(!only_insertions(&input, &first.replacen("structures:", "structurez:", 1), &plan));
        }
    }
}

#[cfg(test)]
mod variant_tests {
    use super::*;

    #[test]
    fn migration_gives_legacy_variants_one_id_with_unrelated_type_control() {
        let id = format!("str_{}", "a".repeat(64));
        for existing in [false, true] {
            let entry_id = if existing {
                format!("  id: \"{id}\"\n")
            } else {
                String::new()
            };
            let input = format!("structures:\n- structure: \"S\"\n  opaque: true\n- structure: \"S\"\n{entry_id}  when: {{\"firmware\":[\"1.00\"]}}\n  opaque: true\n- structure: \"Other\"\n  opaque: true\n");
            let (after, plan) = migrated(&input).unwrap();
            let doc = names::read(&after).unwrap();
            assert_eq!(doc["structures"][0]["id"], doc["structures"][1]["id"]);
            assert_ne!(doc["structures"][0]["id"], doc["structures"][2]["id"]);
            if existing {
                assert_eq!(doc["structures"][0]["id"], id);
            }
            assert!(structure_id::check(&doc).is_empty());
            assert!(only_insertions(&input, &after, &plan));
            assert_eq!(migrated(&after).unwrap().0, after);
        }
    }
}
