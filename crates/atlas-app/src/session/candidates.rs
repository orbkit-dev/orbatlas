// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The session: one structure, many parameters (ps4-abi ABI-48, decision-22).

use crate::*;

impl Session {
    /// The measured key of argument `position` of `nid`: where its layout is, or would be, recorded.
    pub fn layout_key(&self, nid: &str, position: usize) -> String {
        format!("{}:{nid}:arg{position}", self.library())
    }

    /// Whether argument `position` of `nid` is a pointer by some evidence: a layout measured through
    /// it, a measured address class, or a pointer type in the names file.
    pub(crate) fn is_pointer_param(&self, nid: &str, position: usize) -> bool {
        let measured = &self.lib.measured;
        let classed = measured["functions"][nid]["classes"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|c| c["position"].as_u64() == Some(position as u64) && c["class"] == "pointer");
        let typed = self.function_entry(nid).is_some_and(|i| {
            self.list("functions")[i]["params"][position]["type"]
                .as_str()
                .is_some_and(atlas_shared::types::is_pointer)
        });
        measured["structures"][self.layout_key(nid, position)].is_object() || classed || typed
    }

    /// The type FreeBSD's prototype gives argument `arg` of `nid`, where it agrees with the
    /// measurement, with a `freebsd` source at the prototype.
    pub(crate) fn freebsd_param_source(&self, nid: &str, arg: usize) -> Option<(String, Value)> {
        if let Ok((whole, _)) = self.freebsd_prototype(nid) {
            if let Some((_, ty, source)) = whole_param(&whole, arg) {
                return Some((ty.clone(), source.clone()));
            }
        }
        let (proto, _) = self.freebsd_proposal(nid)?;
        let p = page_param(&proto.params, arg)?;
        let (commit, at) = self.freebsd_citation(&proto).ok()?;
        Some((
            p.ty.clone(),
            json!({"kind": "freebsd", "commit": commit, "at": at}),
        ))
    }

    /// Every structure already named that may be the type of pointer argument `position` of `nid`,
    /// with its evidence (ps4-abi ABI-48): a caller passing one object to both in one run, and FreeBSD's
    /// prototypes giving both one type name. Each says whether its fields agree with this layout,
    /// which filters and proves nothing. Nothing is listed for an argument already bound, or not a
    /// pointer, and a structure with no evidence is not listed at all.
    pub fn structure_candidates(&self, nid: &str, position: usize) -> Vec<Candidate> {
        let key = self.layout_key(nid, position);
        if !self.is_pointer_param(nid, position) || self.structure_entry(&key).is_some() {
            return Vec::new();
        }
        let measured = &self.lib.measured;
        let mine = self
            .freebsd_param_source(nid, position)
            .and_then(|(ty, source)| Some((pointee(&ty)?, ty, source)));
        let mut out = Vec::new();
        for (i, entry) in self.list("structures").iter().enumerate() {
            let Some(name) = entry["structure"].as_str() else {
                continue;
            };
            let keys: Vec<String> = names::bound_keys(entry)
                .into_iter()
                .map(str::to_string)
                .collect();
            let mut evidence = Vec::new();
            for w in measured["structures"][&key]["shared_objects"]["with"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|w| {
                    w["key"]
                        .as_str()
                        .is_some_and(|k| keys.iter().any(|b| b == k))
                })
            {
                let (caller, other) = (
                    w["call_sites"][0]["caller"].as_str().unwrap_or(""),
                    w["call_sites"][0]["other"].as_str().unwrap_or(""),
                );
                // A call site's id is `<image>:fn_<function>:<address>`.
                let mut parts = caller.rsplitn(3, ':');
                let (at, _, image) = (parts.next(), parts.next(), parts.next());
                let (Some(at), Some(image)) = (at, image) else {
                    continue;
                };
                let other_key = fmt_value(&w["key"]);
                let sites = fmt_value(&w["sites"]);
                evidence.push(Kin {
                    kind: Kinship::SharedObject,
                    what: format!("one object with {other_key} at {sites} call site(s)"),
                    source: json!({"for": ["binding"], "key": key, "kind": "call-site",
                        "image": image, "at": at,
                        "note": format!("the call at {caller} passes the object the call at \
                                         {other} passes to {other_key}, in one run: {sites} call \
                                         site(s), structures.{key}.shared_objects (ABI-48)")}),
                });
            }
            if let Some((tag, ty, source)) = &mine {
                for k in &keys {
                    let from = &measured["structures"][k]["from"];
                    let (Some(other_nid), Some(arg)) =
                        (from["function_nid"].as_str(), from["arg"].as_u64())
                    else {
                        continue;
                    };
                    let Some((theirs, _)) = self.freebsd_param_source(other_nid, arg as usize)
                    else {
                        continue;
                    };
                    if pointee(&theirs).as_ref() != Some(tag) {
                        continue;
                    }
                    let mut source = source.clone();
                    source["for"] = json!(["binding"]);
                    source["key"] = json!(key);
                    source["note"] = json!(format!(
                        "FreeBSD's prototypes give this argument `{ty}` and the argument at {k} \
                         `{theirs}`: one type, {tag} (decision-15, decision-20)"
                    ));
                    evidence.push(Kin {
                        kind: Kinship::SameFreeBsdType,
                        what: format!("FreeBSD's {tag} at {k}"),
                        source,
                    });
                    break;
                }
            }
            let Some(best) = evidence.iter().min_by_key(|e| e.kind) else {
                continue;
            };
            let contradictions = self.binding_contradictions(i, &key, &best.source);
            evidence.sort_by_key(|e| e.kind);
            out.push(Candidate {
                rank: 0,
                structure: name.to_string(),
                keys,
                evidence,
                contradictions,
            });
        }
        // Agreeing first, then by the strongest evidence, then by name.
        out.sort_by(|a, b| {
            let rank = |c: &Candidate| {
                (
                    !c.contradictions.is_empty(),
                    c.evidence.first().map(|e| e.kind),
                    c.structure.clone(),
                )
            };
            rank(a).cmp(&rank(b))
        });
        for (i, c) in out.iter_mut().enumerate() {
            c.rank = i + 1;
        }
        out
    }

    /// What `check` would refuse, and does not now, if structure entry `i` were bound to `key` with
    /// `source`: the layout's contradictions with the fields, the size and the other layouts.
    pub(crate) fn binding_contradictions(
        &self,
        i: usize,
        key: &str,
        source: &Value,
    ) -> Vec<String> {
        let name = self.list("structures")[i]["structure"]
            .as_str()
            .unwrap_or("");
        let mine = |faults: Vec<Fault>| -> Vec<String> {
            faults
                .into_iter()
                .filter(|f| {
                    f.at.starts_with(&format!("structures.{name}"))
                        || f.at.starts_with(&format!("structures[{i}]"))
                })
                .map(|f| format!("{} {}: {}", f.at, f.code, f.message))
                .collect()
        };
        let before = mine(names::check_all(
            &self.lib.names,
            Some(&self.lib.measured),
            None,
            &[],
            self.tools.headers(),
        ));
        let mut doc = self.lib.names.clone();
        if let Some(entry) = doc
            .get_mut("structures")
            .and_then(|s| s.get_mut(i))
            .and_then(Value::as_object_mut)
        {
            bind(entry, key, source.clone());
        }
        mine(names::check_all(
            &doc,
            Some(&self.lib.measured),
            None,
            &[],
            self.tools.headers(),
        ))
        .into_iter()
        .filter(|f| !before.contains(f))
        .collect()
    }

    /// Bind argument `position` of `nid` to candidate `rank` of [`Self::structure_candidates`], with
    /// its strongest evidence as the binding's source (ps4-abi decision-22, decision-18). Refused where the
    /// layout contradicts the structure: `check` would refuse the file. Returns the structure's name.
    pub fn bind_structure(
        &mut self,
        nid: &str,
        position: usize,
        rank: usize,
    ) -> Result<String, Refusal> {
        let candidates = self.structure_candidates(nid, position);
        let Some(c) = candidates.into_iter().find(|c| c.rank == rank) else {
            return refuse(format!(
                "no named structure {rank} with evidence for this argument: a caller passing one \
                 object to both, or FreeBSD's same type name (ABI-48)"
            ));
        };
        if let Some(first) = c.contradictions.first() {
            return refuse(format!(
                "{} is not this layout: {} contradiction(s), first {first}",
                c.structure,
                c.contradictions.len()
            ));
        }
        let key = self.layout_key(nid, position);
        let Some(i) = self
            .list("structures")
            .iter()
            .position(|s| s["structure"].as_str() == Some(c.structure.as_str()))
        else {
            return refuse("the structure is no longer named");
        };
        let source = c.evidence[0].source.clone();
        atlas_choices::structure_id::adopt(self.list_mut("structures")?, i);
        match self.list_mut("structures")?.get_mut(i) {
            Some(Value::Object(entry)) => bind(entry, &key, source),
            _ => return refuse("that entry is not an object"),
        }
        Ok(c.structure)
    }
}
