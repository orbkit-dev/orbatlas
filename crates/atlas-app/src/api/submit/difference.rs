//! Validate the result, including entries removed or rewritten by a cascade.
use super::super::references::References;
use super::*;
use atlas_decomp::listing::Jump;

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
                let changes = difference(annotations, old, new);
                let laid = laid(&changes, same_image);
                for change in changes {
                    let entry = change
                        .after
                        .or(change.before)
                        .expect("a difference has an entry");
                    let key = format!("{file}:{}:{}", change.section, change.identity);
                    let label = entry_label(annotations, &change.section, entry);
                    let mut why = Vec::new();
                    // What a set may have changed is held by its uses, in submit_constants.
                    let held = !annotations && same_image && change.section == "constants";
                    let refusal = (!held
                        && !laid.contains(&(change.section.clone(), change.identity.clone())))
                    .then(|| scope_refusal(function, &change, targets, same_image))
                    .flatten();
                    if let Some(refusal) = refusal {
                        why.push(refusal);
                    }
                    if change.before.and_then(|e| e.get("ready"))
                        != change.after.and_then(|e| e.get("ready"))
                    {
                        why.push("a model never sets ready or changes ready".to_string());
                    }
                    if !annotations && change.section == "functions" {
                        why.extend(persons_names_changed(change.before, change.after));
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
                        if same_image
                            && change.section == "functions"
                            && scope_refusal(function, &change, targets, same_image).is_none()
                            && prototype::changed(change.before, entry)
                        {
                            let mut target = function.clone();
                            target.function = if annotations {
                                format!(
                                    "fn_{:x}",
                                    entry["address"]
                                        .as_str()
                                        .and_then(atlas_format::conventions::address)
                                        .ok_or_else(|| unread("prototype has no address".into()))?
                                )
                            } else {
                                atlas_shared::nid(entry["function"].as_str().unwrap_or(""))
                            };
                            let target = wb.shown_function(&target).map_err(unread)?;
                            let c = wb.decompile(&target).map_err(unread)?;
                            let declared = wb
                                .code
                                .as_ref()
                                .ok_or_else(|| unread("no code".into()))?
                                .function_at(
                                    &wb.session,
                                    target.measured(&wb.session).map_err(unread)?,
                                    &Jump::Export {
                                        address: c.address,
                                        nids: Vec::new(),
                                    },
                                )
                                .map_err(unread)?;
                            prototype::check(
                                &c,
                                (change.before, entry),
                                (&key, &label),
                                declared.as_ref(),
                                issues,
                            );
                        }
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
            && t.local == Some(storage)
            && t.local_range == range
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

/// decision-25 amended 2026-12-31: every name a person gave an error code of the function that the
/// submission takes away or replaces, its source with it.
fn persons_names_changed(before: Option<&Value>, after: Option<&Value>) -> Vec<String> {
    let persons = |e: Option<&Value>| {
        e.map(atlas_choices::names::persons_error_names)
            .unwrap_or_default()
    };
    let after = persons(after);
    persons(before)
        .into_iter()
        .filter(|(value, name)| after.get(value) != Some(name))
        .map(|(value, name)| {
            format!(
                "a person named {} {name}: a model neither replaces nor removes a person's name",
                atlas_choices::names::error_code(value)
            )
        })
        .collect()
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

/// What any function of the image may choose in its annotations (atl-107.48), by section and
/// identity: an instance laid where no global was, which check holds to the accesses of every
/// function of the image, and the structures added that it is of or that one of those has a field
/// of. A global and a structure that were there are the choices of a function that refers to them,
/// and nothing of another image is.
fn laid(changes: &[Change<'_>], same_image: bool) -> BTreeSet<(String, String)> {
    let name = |ty: &Value| ty.as_str().and_then(atlas_api::type_link);
    let mut out = BTreeSet::new();
    let mut types = BTreeSet::new();
    let added = |c: &&Change<'_>| same_image && c.annotations && c.before.is_none();
    let of = |section| move |c: &&Change<'_>| c.section == section;
    for change in changes.iter().filter(added).filter(of("globals")) {
        let instance = change.after.filter(|e| {
            e.as_object()
                .is_some_and(atlas_choices::annotations::is_instance)
        });
        if let Some(instance) = instance {
            out.insert((change.section.clone(), change.identity.clone()));
            types.extend(name(&instance["type"]));
        }
    }
    loop {
        let before = out.len();
        for change in changes.iter().filter(added).filter(of("structures")) {
            let entry = change.after.expect("added");
            if entry["name"].as_str().is_some_and(|n| types.contains(n)) {
                out.insert((change.section.clone(), change.identity.clone()));
                let fields = entry["fields"].as_array().into_iter().flatten();
                types.extend(fields.filter_map(|f| name(&f["type"])));
            }
        }
        if out.len() == before {
            return out;
        }
    }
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
pub(super) fn identity(annotations: bool, section: &str, entry: &Value) -> String {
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

pub(super) fn entry_label(annotations: bool, section: &str, entry: &Value) -> String {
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
        (false, "constants") => format!("set {}", entry["set"].as_str().unwrap_or("?")),
        (false, "bindings") => {
            format!(
                "binding of the set {}",
                entry["set"].as_str().unwrap_or("?")
            )
        }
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

    /// atl-107.48: what any function of the image may choose, and each thing that takes it away.
    #[test]
    fn only_what_was_not_there_in_the_same_image_is_any_function_s() {
        let doc = |globals: serde_json::Value, structures: serde_json::Value| {
            let doc = json!({"globals": globals, "structures": structures});
            doc.as_object().unwrap().clone()
        };
        let slot = json!({"id":"str_1", "name":"SceSlot", "size":8, "fields":[
            {"offset":0, "size":8, "name":"inner", "type":"struct SceInner"}]});
        let inner = json!({"id":"str_2", "name":"SceInner", "size":8});
        let table = json!({"at":"0x40", "name":"g_slots", "type":"SceSlot", "count":4});
        let word = json!({"at":"0x40", "name":"g_word", "type":"uint32_t", "size":4});
        let free = |before: &Map<String, Value>, after: &Map<String, Value>, annotations, same| {
            laid(&difference(annotations, before, after), same).len()
        };
        let none = doc(json!([]), json!([]));
        let after = doc(json!([table]), json!([slot, inner]));
        assert_eq!(free(&none, &after, true, true), 3);
        // Another image's, and names/.
        assert_eq!(free(&none, &after, true, false), 0);
        assert_eq!(free(&none, &after, false, true), 0);
        // One value there, or an instance of another count or name, is changed: with it go the
        // types that it alone would lay.
        let mut fewer = table.clone();
        fewer["count"] = 2.into();
        for there in [&word, &fewer] {
            let before = doc(json!([there]), json!([]));
            assert_eq!(free(&before, &after, true, true), 0, "{there}");
        }
        // A structure there already, changed under a new instance: the instance alone.
        let mut longer = slot.clone();
        longer["size"] = 16.into();
        let before = doc(json!([]), json!([longer, inner]));
        assert_eq!(free(&before, &after, true, true), 1);
        // A structure that nothing laid is of, and an instance taken away.
        assert_eq!(free(&none, &doc(json!([]), json!([slot])), true, true), 0);
        assert_eq!(
            free(&after, &doc(json!([]), json!([slot, inner])), true, true),
            0
        );
    }

    #[test]
    fn display_only_register_use_proves_only_its_own_choice_with_declaration_control() {
        use atlas_decomp::c::{CLine, CToken, Pseudo, Said};
        use atlas_decomp::decomp::TokenKind;

        let entry =
            |at| json!({"function":"0x100", "register":"RAX", "at":at, "name":"shared_value"});
        let own = entry("0x110");
        let other = entry("0x120");
        let mut token = CToken {
            kind: TokenKind::Variable,
            text: "shared_value".into(),
            said: None,
            local: None,
            local_range: None,
            temporary: false,
            global: None,
            person: false,
            value: None,
            address: Some(0x130),
            field: None,
            passed: None,
            reading: None,
            display: None,
        };
        token.person = true;
        token.local =
            Some(atlas_choices::annotations::Storage::of(own.as_object().unwrap()).unwrap());
        token.display = Some("synthetic display-only definition".into());
        let mut c = Pseudo {
            address: 0x100,
            name: "synthetic".into(),
            said: Said::Guess("synthetic fixture".into()),
            lines: vec![CLine {
                tokens: vec![token],
                ..Default::default()
            }],
            warnings: vec![],
            annotations: vec![],
            values: vec![],
            folds: vec![],
        };
        assert!(local_effect(&c, &own).is_none());
        assert!(local_effect(&c, &other).is_some());
        // The text and display marker alone prove neither identity nor a use.
        c.lines[0].tokens[0].local = None;
        assert!(local_effect(&c, &own).is_some());
        c.lines[0].tokens[0].local =
            Some(atlas_choices::annotations::Storage::of(own.as_object().unwrap()).unwrap());
        c.lines[0].tokens[0].address = None;
        assert!(local_effect(&c, &own).is_some());
    }

    #[test]
    fn shared_stack_range_name_requires_uses_of_each_range_with_both_used_control() {
        use atlas_choices::annotations::{Local, Storage};
        use atlas_decomp::c::{CLine, Given, Pseudo, Said};
        use atlas_decomp::decomp::TokenKind;

        let storage = Storage::Stack { offset: -8 };
        let entries = [(0x110, 0x114), (0x130, 0x134)].map(|(from, to)| {
            json!({"function":"0x100", "stack":"-0x8", "from":format!("{from:#x}"),
                "to":format!("{to:#x}"), "name":"shared_value", "type":"uint64_t"})
        });
        let given = Given {
            ranges: entries
                .iter()
                .map(|entry| Local {
                    function: 0x100,
                    storage,
                    name: "shared_value".into(),
                    ty: Some("uint64_t".into()),
                    range: Local::range_of(entry.as_object().unwrap()),
                })
                .collect(),
            ..Default::default()
        };
        // Build decomp's slot declaration and uses, then let the real range resolver
        // select identities. A later declaration has no printed use in the bad case.
        for both_used in [false, true] {
            let mut c = Pseudo {
                address: 0x100,
                name: "synthetic".into(),
                said: Said::Guess("synthetic fixture".into()),
                lines: [None, Some(0x110)]
                    .into_iter()
                    .chain(both_used.then_some(Some(0x130)))
                    .map(|address| CLine {
                        tokens: vec![atlas_decomp::c::CToken {
                            kind: TokenKind::Variable,
                            text: "slot".into(),
                            said: None,
                            local: Some(storage),
                            local_range: None,
                            temporary: false,
                            global: None,
                            person: false,
                            value: None,
                            address,
                            field: None,
                            passed: None,
                            reading: None,
                            display: None,
                        }],
                        ..Default::default()
                    })
                    .collect(),
                warnings: vec![],
                annotations: vec![],
                values: vec![],
                folds: vec![],
            };
            atlas_decomp::split::show(
                &mut c,
                None,
                &atlas_decomp::ghidra_facts::Facts::default(),
                &given,
            );
            for entry in &entries {
                let range = Local::range_of(entry.as_object().unwrap());
                assert!(
                    c.lines.iter().flat_map(|l| &l.tokens).any(|t| {
                        t.text == "shared_value" && t.local_range == range && t.address.is_none()
                    }),
                    "each range has a declaration"
                );
            }
            assert!(local_effect(&c, &entries[0]).is_none());
            if both_used {
                assert!(local_effect(&c, &entries[1]).is_none());
            } else {
                assert!(local_effect(&c, &entries[1])
                    .is_some_and(|why| why.contains("no effect on the C")));
            }
        }
    }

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
