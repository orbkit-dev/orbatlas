// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Ownership of changed annotation entries, including removals, from their structured data.

use std::path::Path;

use atlas_api::FunctionId;
use atlas_format::{conventions::address, layout};
use serde_json::{Map, Value};

use super::git;

pub(super) fn belongs_to(
    root: &Path,
    file: &str,
    function: &FunctionId,
    store: Option<&Path>,
) -> Result<bool, String> {
    let parts: Vec<_> = file.split('/').collect();
    let (platform, firmware) = match parts.as_slice() {
        ["annotations", p, fw, filename] if filename.ends_with(".yaml") => (*p, *fw),
        _ => return Ok(false),
    };
    let library = function.library.as_str();
    let before = if git(root, &["ls-tree", "HEAD", "--", file])?.is_empty() {
        Map::new()
    } else {
        read(&git(root, &["show", &format!("HEAD:{file}")])?)?
    };
    let after = match std::fs::read_to_string(root.join(file)) {
        Ok(text) => read(&text)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Map::new(),
        Err(e) => return Err(e.to_string()),
    };
    if [&before, &after]
        .into_iter()
        .filter(|d| !d.is_empty())
        .any(|d| {
            d.get("library")
                .and_then(Value::as_str)
                .is_some_and(|named| named != library)
        })
    {
        return Ok(false);
    }
    let measured_root = layout::root(&root.join("measured"), platform);
    // The top root can describe a different firmware on each platform (e.g. PS5's 7.00).
    let measured = [
        measured_root.clone(),
        measured_root.join("firmware").join(firmware),
    ]
    .into_iter()
    .filter_map(|dir| layout::read(&dir, library).ok())
    .find(|doc| doc["image"]["firmware"].as_str() == Some(firmware));
    let alternate = measured.as_ref().is_some_and(|doc| {
        function
            .image
            .as_deref()
            .is_some_and(|image| image != crate::code::record_image(doc, &Value::Null))
    });
    let complete = measured;
    let measured = complete
        .as_ref()
        .map(|doc| {
            let name = function
                .image
                .as_deref()
                .unwrap_or_else(|| crate::code::record_image(doc, &Value::Null));
            crate::code::measured_image(doc, name).map(|view| view.into_owned())
        })
        .transpose()?;
    if let Some(measured) = &measured {
        let expected = crate::annotations::path_for(
            &root.join("annotations"),
            platform,
            firmware,
            measured,
            alternate,
        )?;
        if expected != root.join(file) {
            return Ok(false);
        }
    }
    if function.image.is_some() {
        for doc in [&before, &after].into_iter().filter(|d| !d.is_empty()) {
            if measured.as_ref().is_none_or(|m| {
                doc.get("image").and_then(|i| i["sha256"].as_str()) != m["image"]["sha256"].as_str()
                    || doc.get("image").and_then(|i| i["path"].as_str())
                        != m["image"]["source_path"].as_str()
            }) {
                return Ok(false);
            }
        }
    }
    for (section, key) in [
        ("functions", "address"),
        ("locals", "function"),
        ("reading_open", "function"),
    ] {
        let entries = |doc: &Map<String, Value>| {
            doc.get(section)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        };
        let (before, after) = (entries(&before), entries(&after));
        for (these, other) in [(&before, &after), (&after, &before)] {
            for entry in these.iter().filter(|e| !other.contains(e)) {
                let Some(at) = entry[key].as_str().and_then(address) else {
                    return Ok(false);
                };
                let Some(measured) = &measured else {
                    return Ok(false);
                };
                let owner = crate::code::identity_in_store(
                    complete.as_ref().ok_or("no measurement")?,
                    measured,
                    crate::code::IdentityTarget::Address(at),
                    store,
                )?;
                if owner.id.function != function.function {
                    return Ok(false);
                }
            }
        }
    }
    Ok(true)
}

fn read(text: &str) -> Result<Map<String, Value>, String> {
    atlas_choices::annotations::read(text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn annotation_ownership_uses_the_exact_image_and_checks_removed_and_changed_entries() {
        let root = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        std::fs::create_dir_all(&root).expect("temporary repository");
        git(&root, &["init", "--quiet", "-b", "base"]).expect("init");
        let f = FunctionId::base("libSceSynthetic", "synthetic-nid");
        let measured = |firmware: &str, owner: &str| {
            json!({
                "schema": atlas_format::schema::MEASURED, "library": f.library,
                "image": {"firmware": firmware}, "functions": { (owner): {"address": "0x10"} }
            })
        };
        for (dir, doc) in [
            (
                "measured/ps4/libSceSynthetic",
                measured("11.00", "wrong-platform"),
            ),
            (
                "measured/ps5/libSceSynthetic",
                measured("7.00", "wrong-firmware"),
            ),
            (
                "measured/ps5/firmware/6.00/libSceSynthetic",
                measured("6.00", &f.function),
            ),
        ] {
            layout::write(
                &root.join(dir),
                &doc,
                layout::Family::Library,
                &layout::unmeasured,
                None,
            )
            .expect("synthetic measurement");
        }
        let file = "annotations/ps5/6.00/libSceSynthetic.yaml";
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().expect("directory")).expect("mkdir");
        let first = json!({"function": "0x10", "stack": "-0x8", "name": "first"});
        let second = json!({"function": "0x20", "stack": "-0x8", "name": "second"});
        let write = |entries: Vec<Value>| {
            let doc = Map::from_iter([
                ("library".into(), json!(f.library)),
                ("locals".into(), entries.into()),
            ]);
            std::fs::write(&path, atlas_choices::annotations::write(&doc, ""))
                .expect("annotations");
        };
        write(vec![first.clone(), second.clone()]);
        git(&root, &["add", "--all"]).expect("stage");
        git(
            &root,
            &[
                "-c",
                "user.name=Synthetic Owner",
                "-c",
                "user.email=owner@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/dev/null",
                "commit",
                "--quiet",
                "-m",
                "synthetic baseline",
            ],
        )
        .expect("commit");
        // Removing the other function's annotation is still that function's change.
        write(vec![first.clone()]);
        assert!(!belongs_to(&root, file, &f, None).expect("removed foreign annotation"));
        let mut changed = second.clone();
        changed["name"] = "renamed".into();
        write(vec![first.clone(), changed]);
        assert!(!belongs_to(&root, file, &f, None).expect("changed foreign annotation"));
        // Control: unchanged foreign entries are allowed; only this function's removal differs.
        write(vec![second]);
        assert!(belongs_to(&root, file, &f, None).expect("removed owned annotation"));
        // A reason is owned by its function too, including outside the reference firmware.
        for (address, allowed) in [("0x10", true), ("0x20", false)] {
            let doc = Map::from_iter([
                ("library".into(), json!(f.library)),
                (
                    "locals".into(),
                    json!([first.clone(), {"function": "0x20", "stack": "-0x8", "name": "second"}]),
                ),
                (
                    "reading_open".into(),
                    json!([{"function": address, "item": "variable:param_2", "reason": "Needs a caller"}]),
                ),
            ]);
            std::fs::write(&path, atlas_choices::annotations::write(&doc, "")).unwrap();
            assert_eq!(belongs_to(&root, file, &f, None).unwrap(), allowed);
        }
        write(vec![
            json!({"function": "0x20", "stack": "-0x8", "name": "second"}),
        ]);
        // The same address at PS4 or the declared PS5 firmware must not supply ownership.
        let older = root.join("measured/ps5/firmware/6.00");
        std::fs::rename(&older, root.join("held-aside")).expect("remove exact measurement");
        assert!(!belongs_to(&root, file, &f, None).expect("unresolved image"));
        // Controls: malformed function addresses and absent identities are never library-wide.
        std::fs::rename(root.join("held-aside"), &older).expect("restore exact measurement");
        write(vec![
            first,
            json!({"function": "unresolved", "name": "bad"}),
        ]);
        assert!(!belongs_to(&root, file, &f, None).expect("unresolved function"));
        std::fs::remove_dir_all(root).expect("remove temporary repository");
    }
}
