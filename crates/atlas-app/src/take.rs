// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-66.7 (decision-20, an entry taken across platforms in one step): what the other platform's
//! entry of a function offers this platform, and the entry a take writes. One path: the step
//! card's offer (`Atlas::other_sides`) and the take (`Edit::Take`) are both made here, so what is
//! offered is what is written.
//!
//! The entry is the other platform's as it applies at its declared version (a `when` variant
//! covering it, else the unscoped entry), written whole with `from` naming that platform: its
//! parts and their portable sources. Sources bound to an image or to a console's run stay there; the
//! parts they backed need a reading here. Its platform's own judgement and words (`ready`,
//! `note`), its versions (`when`) and its own record of where it came from (`from`) are not taken;
//! this platform's note and versions stay. The structures bound to the function's arguments or to
//! what it returns that this platform has no entry of are taken with it, likewise. Nothing here
//! holds it to a measurement: the session's check does, as it holds any entry.

use atlas_api::{EntryHolds, EntryThere, HereHolds};
use atlas_choices::names;
use serde_json::{Map, Value};

/// The keys of an entry a take does not carry: its platform's judgement, words, versions, and
/// where it was itself taken from.
pub const NOT_TAKEN: &[&str] = &["ready", "note", "when", "from"];

/// What a take of one function writes.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    /// The function entry, `from` set.
    pub entry: Map<String, Value>,
    /// The structure entries taken with it, each `from` set.
    pub structures: Vec<Map<String, Value>>,
    /// Original document positions and metadata-only updates for retained logical variants.
    /// Calculated with the offer's one ordered local-ID result, before replacing any payload.
    pub(crate) identity_updates: std::collections::BTreeMap<usize, Value>,
    /// What [`atlas_api::OtherSide::entry`] says of it.
    pub there: EntryThere,
}

/// What the other platform `from` offers for the function at `nid`: `there` its names, `measured`
/// its measurement (which says the version its entries apply at); `here_entry` this platform's
/// entry of the function, where it has one, and `here_structures` its structure entries. `None`
/// where the entry there holds nothing past its name.
pub fn offer(
    nid: &str,
    from: &str,
    there: &Map<String, Value>,
    measured: &Value,
    here_entry: Option<&Value>,
    here_structures: &[Value],
) -> Option<Offer> {
    let firmware = atlas_choices::scopes::firmware_of(measured);
    let (resolved, _) = atlas_choices::scopes::resolve_declared(there, &firmware, Some(measured));
    let list = |doc: &Map<String, Value>, section: &str| -> Vec<Value> {
        doc.get(section)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let source = list(&resolved, "functions").into_iter().find(|e| {
        e["function"]
            .as_str()
            .is_some_and(|n| atlas_shared::nid(n) == nid)
    })?;
    let ready = source["ready"] == true;
    let entry = taken(source.as_object()?, from);
    if entry.keys().all(|k| k == "function" || k == "from") {
        return None;
    }
    // ATL-70: a structure this platform took from there is the take's own, and taken again.
    let of_take = |s: &Value| s["from"] == from;
    let bound_to = |s: &Value| {
        names::bound_keys(s)
            .iter()
            .any(|k| k.split(':').nth(1) == Some(nid))
    };
    let named = |name: &str| {
        here_structures
            .iter()
            .any(|s| !of_take(s) && s["structure"] == name)
    };
    let bound_here = |key: &str| {
        here_structures
            .iter()
            .any(|s| !of_take(s) && names::bound_keys(s).contains(&key))
    };
    // Retakes retain explicit prior IDs before replacing the local payload.
    let local_ids: Vec<_> = here_structures
        .iter()
        .map(|entry| entry.get("id").cloned())
        .collect();
    let mut identity_updates = std::collections::BTreeMap::new();
    let structures: Vec<Map<String, Value>> = list(&resolved, "structures")
        .iter()
        .filter(|s| {
            let same_structure = s.get("id").is_some_and(|id| {
                here_structures
                    .iter()
                    .any(|here| here.get("id") == Some(id))
            });
            let locally_owned = here_structures.iter().any(|here| {
                // The resolved source is written as a default. A scoped variant owns only
                // its own choices, even when it shares this default's logical ID.
                here.get("when").is_none()
                    && !of_take(here)
                    && s.get("id").is_some_and(|id| here.get("id") == Some(id))
            });
            bound_to(s)
                && !locally_owned
                && (same_structure
                    || (!names::bound_keys(s).iter().any(|k| bound_here(k))
                        && !s["structure"].as_str().is_some_and(named)))
        })
        .filter_map(|s| {
            let mut entry = Value::Object(taken(s.as_object()?, from));
            if let Some((index, old)) = here_structures.iter().enumerate().find(|(_, old)| {
                old.get("when").is_none()
                    && (s.get("id").is_some_and(|id| old.get("id") == Some(id))
                        || (of_take(old)
                            && bound_to(old)
                            && atlas_choices::structure_id::related(old, s)))
            }) {
                atlas_choices::structure_id::record_transition(
                    old,
                    local_ids[index].as_ref().expect("required local ID"),
                    &mut entry,
                );
                for (i, id) in local_ids
                    .iter()
                    .enumerate()
                    .filter(|(i, id)| *i != index && *id == &local_ids[index])
                {
                    let mut variant = here_structures[i].clone();
                    variant["id"] = entry["id"].clone();
                    atlas_choices::structure_id::record_transition(
                        &here_structures[i],
                        id.as_ref().expect("required variant ID"),
                        &mut variant,
                    );
                    if variant != here_structures[i] {
                        identity_updates.insert(i, variant);
                    }
                }
            }
            let entry = entry.as_object()?.clone();
            Some(entry)
        })
        .collect();
    let taken_here: Vec<_> = here_structures
        .iter()
        .enumerate()
        .filter(|(_, s)| of_take(s) && bound_to(s) && s.get("when").is_none())
        .collect();
    let offered: Vec<Value> = structures.iter().cloned().map(Value::Object).collect();
    let same_structures = taken_here.len() == offered.len()
        && offered.iter().all(|offered_entry| {
            taken_here.iter().any(|(index, taken_entry)| {
                // Compare the stored identity, not a transition the offer would write.
                // A differing source ID must still offer Take it again before application.
                local_ids[*index].as_ref() == offered_entry.get("id")
                    && atlas_choices::structure_id::same_applicability(taken_entry, offered_entry)
                    && offered_entry.as_object().map(own) == taken_entry.as_object().map(own)
            })
        });
    let here = match here_entry.and_then(Value::as_object) {
        // ATL-70 (decision-20): a take is a copy. An entry that still names `from` is what was
        // taken (an edit of a taken part in the session drops `from`, [`settle`]), so where it is
        // no longer what a take writes now, the other platform's entry changed since.
        Some(h) if h.get("from").and_then(Value::as_str) == Some(from) => {
            if own(h) == own(&entry) && same_structures {
                HereHolds::Taken
            } else {
                HereHolds::Changed
            }
        }
        Some(h)
            if h.keys()
                .any(|k| k != "function" && !NOT_TAKEN.contains(&k.as_str())) =>
        {
            HereHolds::Own
        }
        _ => HereHolds::Nothing,
    };
    let holds = EntryHolds {
        returns: entry.contains_key("returns"),
        params: entry
            .get("params")
            .and_then(Value::as_array)
            .map_or(0, Vec::len),
        arity: entry.contains_key("arity"),
        documentation: [
            "doc",
            "returns_doc",
            "errors",
            "see_also",
            "freebsd_page",
            "carry",
        ]
        .iter()
        .any(|k| entry.contains_key(*k)),
        structures: structures.len(),
    };
    Some(Offer {
        entry,
        structures,
        identity_updates,
        there: EntryThere {
            holds,
            ready,
            here,
            needs: Vec::new(),
            // Checked by whoever offers or takes it (`App::assess_take`).
            reading: atlas_api::TakeReading::NotChecked,
        },
    })
}

/// `source` as a take writes it: every key but [`NOT_TAKEN`], and `from`.
fn taken(source: &Map<String, Value>, from: &str) -> Map<String, Value> {
    let mut out: Map<String, Value> = source
        .iter()
        .filter(|(k, _)| !NOT_TAKEN.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    strip_platform_sources(&mut out);
    out.insert("from".into(), Value::String(from.to_string()));
    out
}

/// Every nested holder is subject to the gate's image binding, including error names,
/// parameters, chosen arity and structure fields. No addresses are translated.
fn strip_platform_sources(entry: &mut Map<String, Value>) {
    for (key, value) in entry {
        if key == "sources" {
            if let Some(sources) = value.as_array_mut() {
                // A console's run is of the platform it was made on (atl-107.120).
                sources.retain(|s| {
                    crate::reading::source_image(s).is_none() && !names::cites_a_run(s)
                });
            }
        } else {
            match value {
                Value::Object(object) => strip_platform_sources(object),
                Value::Array(values) => {
                    for value in values {
                        if let Some(object) = value.as_object_mut() {
                            strip_platform_sources(object);
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

/// What of an entry a take compares: everything but its judgement, words and versions.
fn own(entry: &Map<String, Value>) -> Map<String, Value> {
    entry
        .iter()
        .filter(|(k, _)| !["id", "previous_ids", "ready", "note", "when"].contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

/// ATL-70 (decision-20, a take is a copy): an edit made in the session that changes a taken part
/// of an entry recorded as taken (`from`) makes it this platform's own, so `from` is dropped: an
/// entry that names `from` is the copy as it was taken, and what differs from the other
/// platform's entry is the other's change since. Its judgement, words and versions (`ready`,
/// `note`, `when`) are this platform's and drop nothing. `before` is the names before the edit,
/// `now` after; a take itself is not settled. Whether anything was dropped.
pub fn settle(before: &Map<String, Value>, now: &mut Map<String, Value>) -> bool {
    let mut dropped = false;
    for (section, key) in [("functions", "function"), ("structures", "structure")] {
        let was = before
            .get(section)
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        let Some(list) = now.get_mut(section).and_then(Value::as_array_mut) else {
            continue;
        };
        for entry in list.iter_mut().filter_map(Value::as_object_mut) {
            if !entry.contains_key("from") {
                continue;
            }
            let current = Value::Object(entry.clone());
            let same = |e: &&Value| {
                if section == "structures" {
                    atlas_choices::structure_id::same_entry(e, &current, false, was)
                } else {
                    e[key] == entry[key] && e.get("when") == entry.get("when")
                }
            };
            let Some(old) = was.iter().find(same).and_then(Value::as_object) else {
                continue;
            };
            if old.get("from") == entry.get("from") && own(old) != own(entry) {
                entry.remove("from");
                dropped = true;
            }
        }
    }
    dropped
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    use crate::api::reading::choice_items as reading_items;

    // Exercise the plan's evidence rows through the gate's selected-state reader.
    fn offer(
        nid: &str,
        from: &str,
        there: &Map<String, Value>,
        measured: &Value,
        here_entry: Option<&Value>,
        here_structures: &[Value],
    ) -> Option<Offer> {
        let mut offer = super::offer(nid, from, there, measured, here_entry, here_structures)?;
        let mut measured = measured.clone();
        let mut layouts = Map::new();
        for s in here_structures
            .iter()
            .cloned()
            .chain(offer.structures.iter().cloned().map(Value::Object))
        {
            for key in names::bound_keys(&s) {
                layouts.insert(key.to_string(), json!({}));
            }
        }
        measured["library"] = json!("libSceTiny");
        measured["structures"] = Value::Object(layouts);
        let here = json!({"schema": names::SCHEMA, "library": "libSceTiny", "functions": here_entry.into_iter().cloned().collect::<Vec<_>>(), "structures": here_structures});
        let text = names::write(here.as_object().unwrap(), "");
        let mut session = crate::Session::from_parts(
            crate::NamesPath::new(
                std::env::temp_dir().join("atlas-take-test/names/libSceTiny.yaml"),
            )
            .unwrap(),
            measured,
            Some(&text),
        )
        .unwrap();
        session.write_take(nid, &offer).unwrap();
        offer.there.reading = atlas_api::TakeReading::Checked {
            open: session.choice_reading(nid),
        };
        Some(offer)
    }

    /// What the offer, checked, leaves to read.
    fn open(offer: &Offer) -> &[atlas_api::ReadingItem] {
        offer.there.reading.open().expect("checked")
    }

    const NAME: &str = "sceTinyTakesMode";

    fn nid() -> String {
        atlas_shared::nid(NAME)
    }

    fn measured() -> Value {
        json!({"image": {"firmware": "11.00"}, "functions": {nid(): {}}})
    }

    fn doc(functions: Value, structures: Value) -> Map<String, Value> {
        json!({"functions": functions, "structures": structures})
            .as_object()
            .cloned()
            .expect("an object")
    }

    fn entry() -> Value {
        json!({"function": NAME, "ready": true, "note": "its words", "returns": "int32_t",
               "params": [{"name": "mode", "type": "struct Mode *"}],
               "sources": [{"for": ["returns"], "kind": "measurement", "fact": "synthetic return"}]})
    }

    fn bound(name: &str, key: &str) -> Value {
        json!({"id":format!("str_{}", atlas_shared::sha256(name.as_bytes())), "structure": name, "measured": key, "fields": []})
    }

    /// What is taken: every part but the judgement and the words, `from` set, and the structure
    /// bound to the function's argument; another function's structure is not. The controls: an
    /// entry of its name alone offers nothing, and a structure this platform binds already is not
    /// taken again.
    #[test]
    fn an_offer_takes_the_entry_s_parts_and_its_structures_and_not_its_judgement() {
        let key = format!("libSceTiny:{}:arg0", nid());
        let there = doc(
            json!([entry()]),
            json!([
                bound("Mode", &key),
                bound("Other", "libSceTiny:AAAAAAAAAAA:arg0")
            ]),
        );
        let o = offer(&nid(), "ps4", &there, &measured(), None, &[]).expect("offered");
        assert_eq!(o.entry["from"], "ps4");
        assert!(!o.entry.contains_key("ready") && !o.entry.contains_key("note"));
        assert_eq!(
            o.entry["sources"],
            entry()["sources"],
            "its sources are not kept"
        );
        assert!(o.there.ready);
        assert_eq!(o.there.here, HereHolds::Nothing);
        assert_eq!((o.there.holds.params, o.there.holds.structures), (1, 1));
        assert_eq!(o.structures[0]["structure"], "Mode");
        assert_eq!(o.structures[0]["from"], "ps4");
        // Control: bound here already, the structure is not taken again.
        let here = [bound("Mine", &key)];
        let o = offer(&nid(), "ps4", &there, &measured(), None, &here).expect("offered");
        assert!(o.structures.is_empty());
        // A shared ID cannot overwrite a structure edited locally after a take.
        let mut here = [bound("Mine", &key)];
        here[0]["id"] = there["structures"][0]["id"].clone();
        assert!(offer(&nid(), "ps4", &there, &measured(), None, &here)
            .unwrap()
            .structures
            .is_empty());
        // Control: the same retained identity is retaken while it still belongs to this take.
        here[0]["from"] = json!("ps4");
        assert_eq!(
            offer(&nid(), "ps4", &there, &measured(), None, &here)
                .unwrap()
                .structures
                .len(),
            1
        );
        // Control: an entry of its name alone offers nothing.
        let bare = doc(json!([{"function": NAME}]), json!([]));
        assert!(offer(&nid(), "ps4", &bare, &measured(), None, &[]).is_none());
    }

    /// All schema kinds, including corpus addresses and Sony assembly identities. The
    /// controls are portable sources (FreeBSD's `at` is a file/line), and a retained second
    /// source for the same part: dropping one citation does not reopen a backed choice.
    #[test]
    fn every_image_bound_source_stays_there_and_portable_sources_travel() {
        for (kind, fields) in names::SOURCE_KINDS {
            let image_bound = matches!(
                *kind,
                "reading"
                    | "model-reading"
                    | "call-site"
                    | "sony-string"
                    | "sony-name"
                    | "sony-constant"
            );
            // A new schema kind must be considered explicitly by this test.
            assert_eq!(fields.contains(&"image"), image_bound, "{kind}");
            // A run's value is of the platform it was made on, as an image's line is.
            let image_bound = image_bound || matches!(*kind, "console-run" | names::MODEL_RUN);
            let part = if matches!(*kind, "measurement" | names::MODEL_RUN) {
                "type"
            } else {
                "name"
            };
            let mut source = json!({"kind": kind, "for": [part]});
            for field in *fields {
                source[*field] = json!(match *field {
                    "image" => "libSceTiny.sprx",
                    "at" if *kind == "freebsd" => "synthetic.h:1",
                    "at" => "0x1234",
                    "commit" => "0000000000000000",
                    "platform" => "ps4",
                    "firmware" => "11.00",
                    "value" => "0x80000001",
                    _ => "synthetic",
                });
            }
            for corpus in [false, true] {
                if corpus && !names::CORPUS_KINDS.contains(kind) {
                    continue;
                }
                let mut source = source.clone();
                if corpus {
                    source["corpus"] = json!("cusa-54321");
                }
                let mut param = json!({"sources": [source.clone()]});
                param[part] = json!(if part == "type" { "int32_t" } else { "mode" });
                let value = json!({"function": NAME, "params": [param]});
                let there = doc(json!([value]), json!([]));
                let offered = offer(&nid(), "ps4", &there, &measured(), None, &[]).unwrap();
                let sources = offered.entry["params"][0]["sources"].as_array().unwrap();
                assert_eq!(sources.is_empty(), image_bound, "{kind}, corpus {corpus}");
                assert_eq!(open(&offered).len(), usize::from(image_bound), "{kind}");
                if !image_bound {
                    assert_eq!(sources.as_slice(), std::slice::from_ref(&source));
                }
                // Control: a portable source backing the same part leaves it settled.
                let mut mixed = there.clone();
                mixed["functions"][0]["params"][0]["sources"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"kind": "freebsd", "commit": "synthetic", "at": "synthetic.h:1", "for": [part]}));
                let portable = offer(&nid(), "ps4", &mixed, &measured(), None, &[]).unwrap();
                assert!(open(&portable).is_empty(), "{kind}: {:?}", open(&portable));
            }
        }
    }

    /// Arity, parameter docs, individual error names, structures and fields all keep their
    /// choices while their foreign citations are removed. A measurement beside them survives.
    #[test]
    fn nested_parts_without_evidence_are_open_in_the_offer() {
        let source = json!({"kind": "reading", "image": "libSceTiny.sprx", "at": "0x1234", "for": ["name", "type", "doc", "arity", "structure"]});
        let key = format!("libSceTiny:{}:arg0", nid());
        let there = doc(
            json!([{"function": NAME,
                "params": [{"name": "mode", "type": "struct Mode *", "doc": "The mode.", "sources": [source.clone()]}],
                "arity": {"value": 1, "sources": [source.clone()]},
                "errors": [{"name": "SCE_SYNTHETIC", "code": "0x80000001", "text": "Synthetic.", "sources": [source.clone()]}]
            }]),
            json!([{"id":"str_d78788223d4a7b38900cbbb96fb4ab31d7200ebc72b603ca174920b74b85bf0b", "structure": "Mode", "measured": key, "sources": [source.clone()],
            "fields": [{"offset": 0, "name": "mode", "type": "int32_t", "sources": [source]},
                {"offset": 4, "name": "unmeasured4", "type": "uint32_t", "sources": [{"kind": "measurement", "fact": "synthetic bytes", "for": ["name", "type"]}]}]}]),
        );
        let offered = offer(&nid(), "ps4", &there, &measured(), None, &[]).unwrap();
        assert_eq!(open(&offered).len(), 9, "{:?}", open(&offered));
        assert_eq!(offered.entry["params"][0]["name"], "mode");
        assert_eq!(offered.structures[0]["fields"][0]["name"], "mode");
        assert_eq!(
            offered.structures[0]["fields"][1]["sources"][0]["kind"],
            "measurement"
        );
        // Control: the two measurement-backed field parts do not appear among the open rows.
        assert!(open(&offered).iter().all(|i| !i.key.contains("fields:1")));
        let mut settled = offered.entry.clone();
        settled["params"][0]["sources"] = json!([{"kind": "freebsd", "commit": "synthetic", "at": "synthetic.h:1", "for": ["name", "type", "doc"]}]);
        assert_eq!(reading_items(&settled, &offered.structures).len(), 6);
    }

    #[test]
    fn an_additional_layout_binding_needs_its_own_reading_after_a_take() {
        let first = format!("libSceTiny:{}:arg0", nid());
        let second = format!("libSceTiny:{}:arg1", nid());
        let there = doc(
            json!([entry()]),
            json!([{"id":"str_d78788223d4a7b38900cbbb96fb4ab31d7200ebc72b603ca174920b74b85bf0b",
                "structure": "Mode", "measured": [first, second.clone()], "fields": [],
                "sources": [
                    {"for": ["structure"], "kind": "freebsd", "commit": "synthetic", "at": "synthetic.h:1"},
                    {"for": ["binding"], "key": second, "kind": "reading", "image": "libSceTiny.sprx", "at": "0x1234"}
                ]
            }]),
        );
        let mut offered = offer(&nid(), "ps4", &there, &measured(), None, &[]).unwrap();
        assert!(open(&offered).iter().any(|i| i.key.contains(":binding:")));
        // Control: a portable source for that binding settles only that binding.
        offered.structures[0]["sources"]
            .as_array_mut()
            .unwrap()
            .push(json!({
                "for": ["binding"], "key": second, "kind": "freebsd", "commit": "synthetic", "at": "synthetic.h:1"
            }));
        assert!(reading_items(&offered.entry, &offered.structures)
            .iter()
            .all(|i| !i.key.contains(":binding:")));
    }

    /// How this platform's entry stands: nothing past its name, its own parts, or what a take
    /// wrote (its note and readiness its own). The control: one part changed, its `from` dropped, is
    /// its own again.
    #[test]
    fn here_is_nothing_its_own_or_taken() {
        let there = doc(json!([entry()]), json!([]));
        let here_of = |here: Value| {
            offer(&nid(), "ps4", &there, &measured(), Some(&here), &[])
                .expect("offered")
                .there
                .here
        };
        assert_eq!(
            here_of(json!({"function": NAME, "note": "x"})),
            HereHolds::Nothing
        );
        let o = offer(&nid(), "ps4", &there, &measured(), None, &[]).expect("offered");
        let mut taken = Value::Object(o.entry);
        taken["note"] = "this platform's own words".into();
        taken["ready"] = true.into();
        assert_eq!(here_of(taken.clone()), HereHolds::Taken);
        taken["returns"] = "int64_t".into();
        // ATL-70: still naming `from`, what differs is the other platform's change since.
        assert_eq!(here_of(taken.clone()), HereHolds::Changed);
        taken.as_object_mut().expect("an object").remove("from");
        assert_eq!(here_of(taken), HereHolds::Own);
    }

    /// ATL-70 (decision-20, a take is a copy), both ways: an entry taken from the other platform,
    /// in the shape ATL-66.7 wrote it (`from` and the parts, no other key), is Taken while the
    /// other's entry is what it was, and Changed once that entry changed; the take offered then
    /// writes it as it is now. The controls: the same change with no `from` here is this
    /// platform's own, and a `from` naming the other platform of the two is not this one's take.
    #[test]
    fn a_take_whose_source_changed_since_is_changed_both_ways() {
        for (from, other) in [("ps4", "ps5"), ("ps5", "ps4")] {
            let there = doc(json!([entry()]), json!([]));
            let o = offer(&nid(), from, &there, &measured(), None, &[]).expect("offered");
            // As ATL-66.7 wrote it, with this platform's own note.
            let mut here = Value::Object(o.entry.clone());
            here["note"] = "here".into();
            let here_of = |there: &Map<String, Value>, here: &Value| {
                offer(&nid(), from, there, &measured(), Some(here), &[])
                    .expect("offered")
                    .there
                    .here
            };
            assert_eq!(here_of(&there, &here), HereHolds::Taken, "{from}");
            let mut changed = entry();
            changed["params"][0]["name"] = "how".into();
            let there2 = doc(json!([changed]), json!([]));
            assert_eq!(here_of(&there2, &here), HereHolds::Changed, "{from}");
            let again = offer(&nid(), from, &there2, &measured(), Some(&here), &[]).expect("o");
            assert_eq!(again.entry["params"][0]["name"], "how");
            // Control: no `from` here, the same parts are this platform's own.
            let mut own_here = here.clone();
            own_here.as_object_mut().expect("an object").remove("from");
            assert_eq!(here_of(&there2, &own_here), HereHolds::Own, "{from}");
            // Control: a `from` naming another platform is no take from this one.
            here["from"] = other.into();
            assert_eq!(here_of(&there2, &here), HereHolds::Own, "{from}");
        }
    }

    /// ATL-70: a structure taken with the function is part of the take: changed there, the take is
    /// Changed and offers it again, to replace it. The control: unchanged, the take is Taken and
    /// offers no structure twice.
    #[test]
    fn a_structure_taken_with_it_that_changed_there_is_offered_again() {
        let key = format!("libSceTiny:{}:arg0", nid());
        let there = doc(json!([entry()]), json!([bound("Mode", &key)]));
        let o = offer(&nid(), "ps4", &there, &measured(), None, &[]).expect("offered");
        let here = Value::Object(o.entry.clone());
        let mine: Vec<Value> = o.structures.iter().cloned().map(Value::Object).collect();
        let at = |there: &Map<String, Value>| {
            offer(&nid(), "ps4", there, &measured(), Some(&here), &mine).expect("offered")
        };
        let same = at(&there);
        assert_eq!(same.there.here, HereHolds::Taken);
        assert_eq!(same.structures.len(), 1, "not offered to replace");
        let mut changed = bound("Mode", &key);
        changed["fields"] = json!([{"offset": 0, "name": "m", "type": "int32_t"}]);
        let there2 = doc(json!([entry()]), json!([changed]));
        let again = at(&there2);
        assert_eq!(again.there.here, HereHolds::Changed);
        assert_eq!(again.structures[0]["fields"][0]["name"], "m");
    }

    /// Ownership belongs to the entry being replaced, not every variant sharing its ID.
    /// Controls: no local edit retakes the default too; editing the default protects it.
    #[test]
    fn retake_replaces_the_default_and_preserves_a_locally_edited_variant_with_controls() {
        let key = format!("libSceTiny:{}:arg0", nid());
        let mut there = doc(json!([entry()]), json!([bound("Mode", &key)]));
        let initial = super::offer(&nid(), "ps4", &there, &measured(), None, &[]).unwrap();
        let default = Value::Object(initial.structures[0].clone());
        let mut variant = default.clone();
        variant["when"] = json!({"firmware": ["9.00"]});
        let before = doc(json!([initial.entry]), json!([default.clone(), variant]));
        there["structures"][0]["fields"] =
            json!([{"offset": 0, "name": "updated", "type": "int32_t"}]);
        let mut target_measured = measured();
        target_measured["library"] = json!("libSceTiny");
        target_measured["image"]["platform"] = json!("ps5");

        for edited in [Some(1), None, Some(0)] {
            let mut here = before.clone();
            if let Some(index) = edited {
                here["structures"][index]["fields"] =
                    json!([{"offset": 0, "name": "local", "type": "int32_t"}]);
                assert!(settle(&before, &mut here));
                assert!(here["structures"][index].get("from").is_none());
                assert_eq!(here["structures"][1 - index]["from"], "ps4");
            }
            let retained_variant = here["structures"][1].clone();
            let retained_default = here["structures"][0].clone();
            let plan = super::offer(
                &nid(),
                "ps4",
                &there,
                &measured(),
                Some(&here["functions"][0]),
                here["structures"].as_array().unwrap(),
            )
            .unwrap();
            assert_eq!(plan.structures.len(), usize::from(edited != Some(0)));
            here.insert("schema".into(), json!(names::SCHEMA));
            here.insert("library".into(), json!("libSceTiny"));
            let dir = atlas_testkit::temp::TempDir::new().unwrap();
            let mut session = crate::Session::from_parts(
                crate::NamesPath::new(dir.join("names/libSceTiny.yaml")).unwrap(),
                target_measured.clone(),
                Some(&names::write(&here, "")),
            )
            .unwrap();
            session.write_take(&nid(), &plan).unwrap();
            let structures = session.names()["structures"].as_array().unwrap();
            assert_eq!(structures.len(), 2, "edited entry: {edited:?}");
            assert_eq!(
                structures.iter().find(|s| s.get("when").is_some()),
                Some(&retained_variant),
            );
            let expected = if edited == Some(0) {
                retained_default
            } else {
                Value::Object(taken(there["structures"][0].as_object().unwrap(), "ps4"))
            };
            assert_eq!(
                structures.iter().find(|s| s.get("when").is_none()),
                Some(&expected),
            );
        }
    }

    /// ATL-70: an edit of a taken part drops `from`, the entry this platform's own; an edit of its
    /// note or readiness does not. The control: an entry without `from` is left as it is.
    #[test]
    fn an_edit_of_a_taken_part_makes_the_entry_this_platform_s_own() {
        let o = offer(
            &nid(),
            "ps4",
            &doc(json!([entry()]), json!([])),
            &measured(),
            None,
            &[],
        )
        .expect("offered");
        let before = doc(json!([Value::Object(o.entry.clone())]), json!([]));
        let mut now = before.clone();
        now["functions"][0]["note"] = "mine".into();
        now["functions"][0]["ready"] = true.into();
        assert!(!settle(&before, &mut now));
        assert_eq!(now["functions"][0]["from"], "ps4");
        now["functions"][0]["params"][0]["name"] = "how".into();
        assert!(settle(&before, &mut now));
        assert!(now["functions"][0].get("from").is_none());
        // Control: nothing to drop where nothing was taken.
        let plain = doc(json!([entry()]), json!([]));
        let mut edited = plain.clone();
        edited["functions"][0]["returns"] = "int64_t".into();
        assert!(!settle(&plain, &mut edited));
    }
}

#[cfg(test)]
mod structure_identity_tests {
    use super::*;

    #[test]
    fn take_comparison_preserves_id_with_different_id_control() {
        let nid = atlas_shared::nid("synthetic");
        let measured = serde_json::json!({"image":{"firmware":"1.00"}});
        let source = serde_json::json!({"functions":[{"function":"synthetic","returns":"int32_t"}],
            "structures":[{"id":"str_ad2b36e95721a44bc0f6af73cec83d292f57faf05daf64c9d6b639d2655a3974", "structure":"S","measured":format!("libSynthetic:{nid}:arg0"),"opaque":true}]
        }).as_object().unwrap().clone();
        let initial = offer(&nid, "ps4", &source, &measured, None, &[]).unwrap();
        let mut here: Vec<_> = initial
            .structures
            .iter()
            .cloned()
            .map(Value::Object)
            .collect();
        let entry = Value::Object(initial.entry);
        let status = |here: &[Value]| {
            offer(&nid, "ps4", &source, &measured, Some(&entry), here)
                .unwrap()
                .there
                .here
        };
        assert_eq!(status(&here), HereHolds::Taken);
        here[0]["id"] = serde_json::json!(format!("str_{}", "b".repeat(64)));
        assert_eq!(status(&here), HereHolds::Changed);
    }

    #[test]
    fn settling_matches_firmware_applicability_with_changed_variant_control() {
        let id = format!("str_{}", "a".repeat(64));
        let before = serde_json::json!({"structures":[
            {"id":id,"structure":"Default","from":"ps4","opaque":true},
            {"id":id,"structure":"Variant","from":"ps4","fields":[{"offset":0,"name":"word","type":"int32_t"}],
                "when":{"firmware":["1.00","2.00"]}}
        ]}).as_object().unwrap().clone();
        let mut after = before.clone();
        after.insert("note".into(), serde_json::json!("An unrelated edit"));
        // Firmware-list order does not change applicability either.
        after["structures"][1]["when"]["firmware"] = serde_json::json!(["2.00", "1.00"]);
        assert!(!settle(&before, &mut after));
        assert_eq!(after["structures"][0]["from"], "ps4");
        assert_eq!(after["structures"][1]["from"], "ps4");
        // Control: changing a taken part of this variant drops only its own origin.
        after["structures"][1]["fields"][0]["name"] = serde_json::json!("corrected");
        assert!(settle(&before, &mut after));
        assert!(after["structures"][1].get("from").is_none());
        assert_eq!(after["structures"][0]["from"], "ps4");
    }

    #[test]
    fn renaming_a_taken_structure_settles_its_origin_by_id_with_changed_id_control() {
        let id = format!("str_{}", "a".repeat(64));
        let before = serde_json::json!({"structures":[{"id":id,"structure":"Before","from":"ps4","opaque":true}]}).as_object().unwrap().clone();
        let mut after = before.clone();
        after["structures"][0]["structure"] = serde_json::json!("After");
        let mut control = after.clone();
        control["structures"][0]["id"] = serde_json::json!(format!("str_{}", "b".repeat(64)));
        assert!(!settle(&before, &mut control));
        assert_eq!(control["structures"][0]["from"], "ps4");
        assert!(settle(&before, &mut after));
        assert!(after["structures"][0].get("from").is_none());
    }
}
