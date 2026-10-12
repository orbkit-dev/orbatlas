// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-66.7 (decision-20, an entry taken across platforms in one step): what the other platform's
//! entry of a function offers this platform, and the entry a take writes. One path: the step
//! card's offer (`Atlas::other_sides`) and the take (`Edit::Take`) are both made here, so what is
//! offered is what is written.
//!
//! The entry is the other platform's as it applies at its declared version (a `when` variant
//! covering it, else the unscoped entry), written whole with `from` naming that platform: its
//! parts and their sources as they are there. Its platform's own judgement and words (`ready`,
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
    let structures: Vec<Map<String, Value>> = list(&resolved, "structures")
        .iter()
        .filter(|s| {
            bound_to(s)
                && !names::bound_keys(s).iter().any(|k| bound_here(k))
                && !s["structure"].as_str().is_some_and(named)
        })
        .filter_map(|s| s.as_object().map(|o| taken(o, from)))
        .collect();
    let mut taken_here: Vec<Map<String, Value>> = here_structures
        .iter()
        .filter(|s| of_take(s) && bound_to(s))
        .filter_map(|s| s.as_object().map(own))
        .collect();
    let mut offered: Vec<Map<String, Value>> = structures.iter().map(own).collect();
    let by_name = |a: &Map<String, Value>, b: &Map<String, Value>| {
        a["structure"].to_string().cmp(&b["structure"].to_string())
    };
    taken_here.sort_by(by_name);
    offered.sort_by(by_name);
    let here = match here_entry.and_then(Value::as_object) {
        // ATL-70 (decision-20): a take is a copy. An entry that still names `from` is what was
        // taken (an edit of a taken part in the session drops `from`, [`settle`]), so where it is
        // no longer what a take writes now, the other platform's entry changed since.
        Some(h) if h.get("from").and_then(Value::as_str) == Some(from) => {
            if own(h) == own(&entry) && taken_here == offered {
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
        there: EntryThere {
            holds,
            ready,
            here,
            needs: Vec::new(),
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
    out.insert("from".into(), Value::String(from.to_string()));
    out
}

/// What of an entry a take compares: everything but its judgement, words and versions.
fn own(entry: &Map<String, Value>) -> Map<String, Value> {
    entry
        .iter()
        .filter(|(k, _)| !["ready", "note", "when"].contains(&k.as_str()))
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
            let same = |e: &&Value| e[key] == entry[key] && e.get("when") == entry.get("when");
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
               "sources": [{"for": ["returns"], "kind": "reading"}]})
    }

    fn bound(name: &str, key: &str) -> Value {
        json!({"structure": name, "measured": key, "fields": []})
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
        // Control: an entry of its name alone offers nothing.
        let bare = doc(json!([{"function": NAME}]), json!([]));
        assert!(offer(&nid(), "ps4", &bare, &measured(), None, &[]).is_none());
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
