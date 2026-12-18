//! Validate the result, including entries removed or rewritten by a cascade.
use super::super::references::References;
use super::*;

impl App {
    pub(super) fn submit_difference(
        &self,
        function: &FunctionId,
        [before, after]: [&Edits; 2],
        targets: [&References; 2],
        issues: &mut Vec<SubmitIssue>,
    ) -> Result<(), Refusal> {
        let empty = Map::new();
        let mut documents = vec![(
            "names".to_string(),
            false,
            &before.names,
            &after.names,
            true,
        )];
        let paths: BTreeSet<_> = before
            .annotations
            .keys()
            .chain(after.annotations.keys())
            .collect();
        // Registration is read bookkeeping. For a document loaded during the trial, only
        // differences from its saved contents count, including edits to a newly created file.
        let baselines: BTreeMap<_, _> = paths
            .iter()
            .filter(|path| {
                !before.annotations.contains_key(**path) || !after.annotations.contains_key(**path)
            })
            .map(|path| {
                let file = before
                    .annotations
                    .get(*path)
                    .or_else(|| after.annotations.get(*path));
                (*path, file.expect("a registered document").saved_document())
            })
            .collect();
        let shown = self.on_edit_shown(function, |wb, _| {
            Ok(wb.session.shown_file().map(|f| f.path.clone()))
        })?;
        for path in paths {
            let old = before.annotations.get(path);
            let new = after.annotations.get(path.as_path());
            documents.push((
                path.display().to_string(),
                true,
                old.map_or_else(|| &baselines[path], |f| &f.doc),
                new.map_or_else(|| &baselines[path], |f| &f.doc),
                shown.as_ref().is_some_and(|p| p.as_path() == path),
            ));
        }
        let platforms: BTreeSet<_> = before
            .across
            .iter()
            .chain(&after.across)
            .map(|(p, _, _)| p)
            .collect();
        for platform in platforms {
            documents.push((
                format!("names/{platform}"),
                false,
                before
                    .across
                    .iter()
                    .find(|(p, _, _)| p == platform)
                    .map_or(&empty, |(_, n, _)| n),
                after
                    .across
                    .iter()
                    .find(|(p, _, _)| p == platform)
                    .map_or(&empty, |(_, n, _)| n),
                false,
            ));
        }
        self.on_edit_shown(function, |wb, shown| {
            for (file, annotations, old, new, same_image) in documents {
                for change in difference(annotations, old, new) {
                    let entry = change
                        .after
                        .or(change.before)
                        .expect("a difference has an entry");
                    let key = format!("{file}:{}:{}", change.section, change.identity);
                    let label = entry_label(annotations, &change.section, entry);
                    let mut why = Vec::new();
                    if let Some(refusal) = scope_refusal(function, &change, targets, same_image) {
                        why.push(refusal);
                    }
                    if change.before.and_then(|e| e.get("ready"))
                        != change.after.and_then(|e| e.get("ready"))
                    {
                        why.push("a model never sets ready or changes ready".to_string());
                    }
                    for why in why {
                        issues.push(SubmitIssue {
                            item: SubmitItem::Choice { key: key.clone() },
                            label: label.clone(),
                            why,
                            source: None,
                        });
                    }
                    if let Some(entry) = change.after {
                        if annotations && same_image && change.section == "locals" {
                            let c = wb.decompile(shown).map_err(unread)?;
                            if let Some(why) = local_effect(&c, entry) {
                                issues.push(SubmitIssue {
                                    item: SubmitItem::Choice { key: key.clone() },
                                    label: label.clone(),
                                    why,
                                    source: entry["sources"]
                                        .as_array()
                                        .into_iter()
                                        .flatten()
                                        .filter(|s| {
                                            s["for"]
                                                .as_array()
                                                .is_some_and(|p| p.iter().any(|p| p == "name"))
                                        })
                                        .find_map(|s| serde_json::from_value(s.clone()).ok()),
                                });
                            }
                        }
                        naming::check(
                            annotations,
                            &change.section,
                            change.before,
                            entry,
                            &key,
                            issues,
                        );
                        let doc = Map::from_iter([(
                            change.section.clone(),
                            Value::Array(vec![entry.clone()]),
                        )]);
                        let faults = if annotations {
                            atlas_choices::annotations::check(&doc, None).faults
                        } else {
                            atlas_choices::names::document_faults(
                                &doc,
                                wb.session.shown_measured().map_err(unread)?,
                            )
                        };
                        for fault in faults.into_iter().filter(|f| f.code == "missing-source") {
                            issues.push(SubmitIssue {
                                item: SubmitItem::Choice {
                                    key: format!("{key}:{}", fault.at),
                                },
                                label: label.clone(),
                                why: atlas_api::words::plain(&fault.message),
                                source: None,
                            });
                        }
                    }
                }
            }
            Ok(())
        })
    }

    /// Use Save's persisted-source validation outside an editing image scope, retaining the
    /// complete measurements, sibling variants and pending symbol/annotation context.
    pub(super) fn submit_sources(
        &self,
        function: &FunctionId,
        after: &Edits,
        issues: &mut Vec<SubmitIssue>,
    ) -> Result<(), Refusal> {
        let shown = self.on_edit_shown(function, |wb, _| {
            Ok(wb.session.shown_file().map(|f| f.path.clone()))
        })?;
        self.on(&function.library, |wb| {
            let files: Vec<_> = after.annotations.values().cloned().collect();
            let mut documents = vec![(
                "names".to_string(),
                false,
                wb.session.source_faults_of(&wb.session.lib, &files),
            )];
            if let Some(file) = shown
                .as_ref()
                .and_then(|path| after.annotations.get(path.as_path()))
            {
                documents.push((
                    file.path.as_path().display().to_string(),
                    true,
                    file.source_faults(
                        wb.session.images.as_ref().map(|(store, _)| store.as_path()),
                        wb.session
                            .annotations_root
                            .as_deref()
                            .and_then(std::path::Path::parent),
                        &wb.session.lib,
                        &files,
                    ),
                ));
            }
            for (file, annotations, faults) in documents {
                for crate::reading::SourceFault { fault, cited } in faults {
                    issues.push(SubmitIssue {
                        item: SubmitItem::Choice {
                            key: format!("{file}:{}", fault.at),
                        },
                        label: entry_label(annotations, cited.entry.0, cited.entry.1),
                        why: atlas_api::words::plain(&fault.message),
                        source: serde_json::from_value(cited.source.clone()).ok(),
                    });
                }
            }
            Ok(())
        })
    }
}

/// A stored local choice must name a use in this same C. An open-reading reason
/// permits an unresolved item; it cannot turn an ineffective rename into acceptance.
fn local_effect(c: &atlas_decomp::c::Pseudo, entry: &Value) -> Option<String> {
    if entry["function"]
        .as_str()
        .and_then(atlas_format::conventions::address)
        != Some(c.address)
    {
        return None;
    }
    let name = entry["name"].as_str()?;
    let object = entry.as_object()?;
    let storage = atlas_choices::annotations::Storage::of(object).ok()?;
    let range = atlas_choices::annotations::Local::range_of(object);
    let used = c.lines.iter().flat_map(|l| &l.tokens).any(|t| {
        t.kind == atlas_decomp::decomp::TokenKind::Variable
            && t.address.is_some()
            && t.person
            && t.text.trim_start_matches('&') == name
            && ((t.local == Some(storage) && t.local_range == range) || t.display.is_some())
    });
    if used {
        return None;
    }
    let detail = c
        .annotations
        .iter()
        .find(|note| note.starts_with(&format!("not applied: {name}:")));
    Some(format!(
        "local {name} at {storage} has no effect on the C: {}",
        detail.map_or(
            "no use of this local carries the requested name",
            String::as_str
        )
    ))
}

/// Scope is judged on every entry on both sides, including removed entries.
fn scope_refusal(
    function: &FunctionId,
    change: &Change<'_>,
    targets: [&References; 2],
    same_image: bool,
) -> Option<String> {
    (!same_image
        || !change.before.into_iter().chain(change.after).all(|entry| {
            targets
                .iter()
                .any(|t| t.contains(function, change.annotations, &change.section, entry))
        }))
    .then(|| {
        format!(
            "{} entry is not referenced by function {}",
            change.action(),
            function.function
        )
    })
}

struct Change<'a> {
    annotations: bool,
    section: String,
    identity: String,
    before: Option<&'a Value>,
    after: Option<&'a Value>,
}

impl Change<'_> {
    fn action(&self) -> &'static str {
        match (self.before, self.after) {
            (None, _) => "added",
            (_, None) => "removed",
            _ => "changed",
        }
    }
}

/// Identity is independent of array position and mutable choices. Unknown sections are still
/// diffed (and refused by the scope check), so a future request kind cannot silently bypass it.
fn identity(annotations: bool, section: &str, entry: &Value) -> String {
    if section == "structures" {
        return atlas_choices::structure_id::entry_key(entry, annotations);
    }
    let keys: &[&str] = match (annotations, section) {
        (true, "functions") | (false, "labels") => &["address"],
        (true, "globals") => &["at"],
        (true, "locals") => &["function", "stack", "register", "at", "from", "to"],
        (true, "reading_open") => &["function", "item"],
        (false, "functions") => &["function", "when"],
        (false, "objects") => &["nid", "library"],
        (false, "constants") => &["set"],
        (false, "bindings") => &["set", "function", "param", "structure", "field"],
        _ => return entry.to_string(),
    };
    Value::Array(
        keys.iter()
            .map(|k| entry.get(k).cloned().unwrap_or(Value::Null))
            .collect(),
    )
    .to_string()
}

fn difference<'a>(
    annotations: bool,
    before: &'a Map<String, Value>,
    after: &'a Map<String, Value>,
) -> Vec<Change<'a>> {
    let mut changes = Vec::new();
    let sections: BTreeSet<_> = before.keys().chain(after.keys()).collect();
    for section in sections {
        let old = before.get(section);
        let new = after.get(section);
        if old == new {
            continue;
        }
        if old.or(new).is_some_and(Value::is_array) {
            let entries = |value: Option<&'a Value>| -> BTreeMap<String, &'a Value> {
                value
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .map(|e| (identity(annotations, section, e), e))
                    .collect()
            };
            let original = old.and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
            let updated = new.and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
            let mut old = entries(old);
            let new = entries(new);
            if section == "structures" {
                let adoptions =
                    atlas_choices::structure_id::associations(original, updated, annotations)
                        .into_iter()
                        .map(|(i, j)| {
                            (
                                identity(annotations, section, &original[i]),
                                identity(annotations, section, &updated[j]),
                            )
                        });
                for (before_key, after_key) in adoptions {
                    if let Some(before) = old.remove(&before_key) {
                        old.insert(after_key, before);
                    }
                }
            }
            let keys: BTreeSet<_> = old.keys().chain(new.keys()).collect();
            for key in keys {
                let before = old.get(key).copied();
                let after = new.get(key).copied();
                if before != after {
                    changes.push(Change {
                        annotations,
                        section: section.clone(),
                        identity: key.clone(),
                        before,
                        after,
                    });
                }
            }
        } else {
            changes.push(Change {
                annotations,
                section: section.clone(),
                identity: section.clone(),
                before: old,
                after: new,
            });
        }
    }
    changes
}

fn entry_label(annotations: bool, section: &str, entry: &Value) -> String {
    let identity = match (annotations, section) {
        (true, "globals") => format!("global {}", entry["at"].as_str().unwrap_or("?")),
        (true, "locals") => entry
            .as_object()
            .and_then(|o| atlas_choices::annotations::Storage::of(o).ok())
            .map(|s| format!("local {}", code::storage(&s).words()))
            .unwrap_or_else(|| "local".into()),
        (_, "structures") => format!(
            "type {}",
            entry
                .get("structure")
                .or_else(|| entry.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("?")
        ),
        (_, "functions") => format!(
            "function {}",
            entry
                .get("function")
                .or_else(|| entry.get("address"))
                .and_then(Value::as_str)
                .unwrap_or("?")
        ),
        _ => section.to_string(),
    };
    atlas_api::words::plain(&match entry["name"].as_str() {
        Some(name) => format!("{name} ({identity})"),
        None => identity,
    })
}

#[cfg(test)]
#[path = "../../../tests/submit/registration.rs"]
mod registration_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn difference_covers_added_changed_removed_entries_with_reordering_control() {
        for (annotations, section, id) in [(true, "globals", "at"), (false, "objects", "nid")] {
            let a = json!({(id): "0x10", "name": "first"});
            let b = json!({(id): "0x20", "name": "second"});
            let c = json!({(id): "0x30", "name": "third"});
            let mut changed = a.clone();
            changed["name"] = json!("renamed");
            let before = Map::from_iter([(section.into(), json!([a, b]))]);
            let after = Map::from_iter([(section.into(), json!([c, changed]))]);
            let changes = difference(annotations, &before, &after);
            let actions: Vec<_> = changes.iter().map(Change::action).collect();
            assert_eq!(actions, ["changed", "removed", "added"]);
            assert_eq!(changes[0].before.unwrap()["name"], "first");
            assert_eq!(changes[0].after.unwrap()["name"], "renamed");
            assert_eq!(changes[1].before.unwrap()["name"], "second");
            assert_eq!(changes[2].after.unwrap()["name"], "third");
            // Control: a different array position is no choice change.
            let reordered = Map::from_iter([(section.into(), json!([b, a]))]);
            assert!(difference(annotations, &before, &reordered).is_empty());
            // Reversing the trial reverses add/remove; neither side may be omitted.
            let reversed = difference(annotations, &after, &before);
            assert_eq!(
                reversed.iter().map(Change::action).collect::<Vec<_>>(),
                ["changed", "added", "removed"]
            );
        }
    }

    #[test]
    fn difference_keeps_variants_and_local_ranges_distinct_with_unchanged_controls() {
        let first = json!({"function": "synthetic", "when": {"firmware": "1.00"}, "ready": false});
        let mut second = first.clone();
        second["when"] = json!({"firmware": "2.00"});
        let before = Map::from_iter([("functions".into(), json!([first, second]))]);
        assert!(difference(false, &before, &before).is_empty());
        let mut after = before.clone();
        after["functions"][1]["ready"] = json!(true);
        let changes = difference(false, &before, &after);
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].before.unwrap()["ready"], false);
        assert_eq!(changes[0].after.unwrap()["ready"], true);

        let first = json!({"function": "0x100", "stack": "-0x10", "from": "0x100", "to": "0x110", "name": "first"});
        let second = json!({"function": "0x100", "stack": "-0x10", "from": "0x110", "to": "0x120", "name": "second"});
        let before = Map::from_iter([("locals".into(), json!([first, second]))]);
        let reordered = Map::from_iter([("locals".into(), json!([second, first]))]);
        assert!(difference(true, &before, &reordered).is_empty());
        let after = Map::from_iter([("locals".into(), json!([second]))]);
        let changes = difference(true, &before, &after);
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].action(), "removed");
        assert_eq!(changes[0].before.unwrap()["name"], "first");
    }
    #[test]
    fn measured_structure_scope_loses_ownership_when_binding_is_removed() {
        let function = FunctionId::base(
            crate::tiny::TINY,
            atlas_shared::nid(crate::tiny::TINY_LAYOUT_FUNCTION),
        );
        let key = crate::tiny::tiny_layout();
        let other = format!(
            "{}:{}:arg0",
            function.library,
            atlas_shared::nid("syntheticOther")
        );
        for binding in [json!(key), json!([other, key])] {
            let mut entry = json!({"id":"str_a4204edf9fb4f43d8d2220bec5a50c85d2a914f0fe7e22dac7a33614c69ab0fa",
                "structure": "TinyObject", "measured": binding,
                "fields": [{"offset": 4, "name": "synthetic_mode", "type": "int32_t"}]
            });
            let scope = |entry: &Value| {
                let session = crate::Session::from_parts(
                    crate::NamesPath::new("/tmp/atlas-submit-scope/names/libSceTiny.yaml").unwrap(),
                    json!({"library": function.library, "functions": {}, "structures": {
                        (key.clone()): {"from": {"function_nid": function.function}},
                        (other.clone()): {"from": {"function_nid": atlas_shared::nid("syntheticOther")}}
                    }}),
                    Some(&atlas_choices::names::write(
                        json!({"schema": atlas_choices::names::SCHEMA,
                            "library": function.library, "structures": [entry]})
                        .as_object()
                        .unwrap(),
                        "",
                    )),
                )
                .unwrap();
                let mut references = References::default();
                references.types = session.structures_of_function(&function.function);
                references.structure_ids = session.names()["structures"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|entry| {
                        entry["structure"]
                            .as_str()
                            .is_some_and(|name| references.types.contains(name))
                    })
                    .filter_map(|entry| entry["id"].as_str().map(|id| (false, id.to_string())))
                    .collect();
                references
            };
            let refusal = |entry: &Value| {
                let mut changed = entry.clone();
                changed["fields"][0]["name"] = json!("renamed_mode");
                let change = Change {
                    annotations: false,
                    section: "structures".into(),
                    identity: "TinyObject".into(),
                    before: Some(entry),
                    after: Some(&changed),
                };
                let targets = scope(entry);
                scope_refusal(&function, &change, [&targets, &targets], true)
            };
            assert_eq!(refusal(&entry), None);
            // Control: the identical Field result with no measured binding is unreferenced.
            entry.as_object_mut().unwrap().remove("measured");
            assert!(refusal(&entry).unwrap().contains("not referenced"));
            // Control: a key-shaped type name cannot confer ownership either.
            entry["structure"] = json!(key);
            assert!(refusal(&entry).unwrap().contains("not referenced"));
            // Control: an unmeasured key with a plausible function identity grants nothing.
            entry["structure"] = json!("TinyObject");
            entry["measured"] = json!(format!("{}:arg99", key.trim_end_matches(":arg0")));
            assert!(refusal(&entry).unwrap().contains("not referenced"));
        }
    }
}

#[cfg(test)]
mod structure_identity_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn structure_diff_keeps_fields_on_rename_with_dropped_id_control() {
        for annotations in [false, true] {
            let name = if annotations { "name" } else { "structure" };
            let before =
                json!({"structures":[{(name):"Before", "id":format!("str_{}", "a".repeat(64)),
                "fields":[{"offset":0,"name":"value","type":"int"}]}]})
                .as_object()
                .unwrap()
                .clone();
            let mut after = before.clone();
            after["structures"][0][name] = json!("After");
            let changes = difference(annotations, &before, &after);
            assert_eq!(changes.len(), 1);
            assert_eq!(changes[0].action(), "changed");
            assert_eq!(
                changes[0].before.unwrap()["fields"],
                changes[0].after.unwrap()["fields"]
            );
            after["structures"][0].as_object_mut().unwrap().remove("id");
            let changes = difference(annotations, &before, &after);
            assert_eq!(changes.len(), 2);
            assert!(changes.iter().any(|change| change.action() == "removed"));
            assert!(changes.iter().any(|change| change.action() == "added"));
        }
    }
}
