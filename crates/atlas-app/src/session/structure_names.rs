// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The session: a structure's names from where its contents go (ps4-abi ABI-77, doc-5 §7.4).

use crate::*;

impl Session {
    /// A function of this library as a chain names it: its name in names/, else ps4libdoc's, else
    /// its NID.
    pub(crate) fn shown_name(&self, nid: &str) -> String {
        self.function_entry(nid)
            .and_then(|i| self.lib.names["functions"][i]["function"].as_str())
            .map(str::to_string)
            .or_else(|| self.lib.known.get(nid).map(|k| k.name.clone()))
            .unwrap_or_else(|| nid.to_string())
    }

    /// Names proposed for the field at `offset` of the layouts `keys` (ps4-abi ABI-77): the sourced name of
    /// the parameter its contents reach, with the chain as an `argument-flow` source, and the word a
    /// Sony log string prints it under, as a `sony-string` source. Each with what proposed it.
    pub fn field_proposals(&self, keys: &[String], offset: u64) -> Vec<(String, Value, String)> {
        let library = self.library().to_string();
        let image = fmt_value(&self.lib.measured["image"]["name"]);
        let mut out: Vec<(String, Value, String)> = Vec::new();
        let mut add = |name: String, source: Value, what: String| {
            if !out.iter().any(|(n, s, _)| *n == name && *s == source) {
                out.push((name, source, what));
            }
        };
        for key in keys {
            let record = &self.lib.measured["structures"][key];
            let nid = record["from"]["function_nid"].as_str().unwrap_or("");
            let arg = record["from"]["arg"].as_u64().unwrap_or(0);
            let this = self.shown_name(nid);
            for edge in record["field_flows"]["edges"]
                .as_array()
                .into_iter()
                .flatten()
            {
                if edge["offset"].as_u64() != Some(offset) {
                    continue;
                }
                let j = edge["callee_position"].as_u64().unwrap_or(0);
                let how = match (edge["bits"].as_u64(), edge["width"].as_u64()) {
                    (Some(b), Some(w)) if b < w * 8 => format!("its low {b} bits"),
                    _ => "whole".to_string(),
                };
                for (pname, callee, whence, _) in self.edge_param_names(edge) {
                    let hop = format!(
                        "the {} bytes at +{offset} of argument {arg} of {this}, read at {}, reach \
                         parameter {j} of {callee}, {how}, at {} (measured: {library}/structures.json \
                         structures.{key}.field_flows, ABI-77)",
                        fmt_value(&edge["width"]),
                        fmt_value(&edge["read_at"]),
                        fmt_value(&edge["at"]),
                    );
                    let chain = atlas_generate::flows::proposal_chain(&hop, &pname, &whence);
                    add(
                        pname,
                        json!({"for": ["name"], "kind": "argument-flow", "chain": chain}),
                        format!("flow to {callee} #{j}"),
                    );
                }
            }
            for log in record["field_logs"]["logs"]
                .as_array()
                .into_iter()
                .flatten()
            {
                let Some(word) = log["word"].as_str() else {
                    continue;
                };
                if log["offset"].as_u64() != Some(offset) {
                    continue;
                }
                let at = fmt_value(&log["at"]);
                let source = json!({"for": ["name"], "kind": "sony-string", "image": image,
                "at": at, "text": fmt_value(&log["string"]),
                "note": format!(
                    "the field at +{offset}, read at {}, is printed under {word:?} by the call \
                     at {at} in {this} (measured: {library}/structures.json structures.{key}.field_logs, \
                     ABI-77); proposed by the tool, accepted by a person",
                    fmt_value(&log["read_at"])
                )});
                add(word.to_string(), source, "Sony's log string".to_string());
            }
            // decision-18: what a return layout's image structure names the field, read in
            // Module state and moved along with it.
            for (name, _, source) in self.reading_proposals(key, offset) {
                add(name, source, "your reading in Module state".to_string());
            }
        }
        out
    }

    /// Why the field at `offset` of the layouts `keys` holds a pointer, where it does (ps4-abi ABI-77): its 8
    /// bytes reach a parameter its callee's own measurement classes as a pointer.
    pub fn field_pointer(&self, keys: &[String], offset: u64) -> Option<String> {
        for key in keys {
            let record = &self.lib.measured["structures"][key];
            for edge in record["field_flows"]["edges"]
                .as_array()
                .into_iter()
                .flatten()
            {
                if edge["offset"].as_u64() != Some(offset)
                    || edge["width"].as_u64() != Some(8)
                    || edge["bits"].as_u64() != Some(64)
                {
                    continue;
                }
                let j = edge["callee_position"].as_u64();
                let pointer = |measured: &Value, nid: &str| {
                    measured["functions"][nid]["classes"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .any(|c| c["position"].as_u64() == j && c["class"] == "pointer")
                };
                let callee = match edge["to"].as_str() {
                    Some("internal") => edge["nids"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .find(|n| pointer(&self.lib.measured, n))
                        .map(|n| (self.shown_name(n), self.library().to_string())),
                    Some("import") => {
                        let nid = edge["nid"].as_str().unwrap_or("");
                        let lib = edge["library"].as_str().unwrap_or("");
                        self.with_library(lib, |o| {
                            pointer(&o.measured, nid).then(|| {
                                let name =
                                    o.known.get(nid).map_or(nid.to_string(), |k| k.name.clone());
                                (name, lib.to_string())
                            })
                        })
                        .flatten()
                    }
                    _ => None,
                };
                if let Some((callee, lib)) = callee {
                    return Some(format!(
                        "passed to {callee} #{}, a pointer by measured {lib}/core.json's classes: the 8 \
                         bytes at +{offset}, read at {}, reach it at {} (ABI-77)",
                        j.unwrap_or(0),
                        fmt_value(&edge["read_at"]),
                        fmt_value(&edge["at"])
                    ));
                }
            }
        }
        None
    }

    /// Names proposed for the structure measured at `key` (ps4-abi ABI-77): the structure its function's
    /// parameter is typed as in names/, or the one a function its pointer flows into types that
    /// parameter as, each with the chain as an `argument-flow` source.
    pub fn structure_proposals(&self, key: &str) -> Vec<(String, Value)> {
        let library = self.library().to_string();
        let record = &self.lib.measured["structures"][key];
        let nid = record["from"]["function_nid"].as_str().unwrap_or("");
        let Some(arg) = record["from"]["arg"].as_u64() else {
            // decision-18: what a function returns is named as the image structure it moved from.
            return self.reading_structure_proposal(key).into_iter().collect();
        };
        let this = self.shown_name(nid);
        let mut out: Vec<(String, Value)> = Vec::new();
        let mut add = |name: String, chain: String| {
            if !out.iter().any(|(n, _)| *n == name) {
                out.push((
                    name,
                    json!({"for": ["structure"], "kind": "argument-flow", "chain": chain}),
                ));
            }
        };
        if let Some((ty, whence)) =
            typed_param(&self.lib.names, &self.lib.measured, nid, arg as usize)
        {
            add(
                proposed_structure(&ty).unwrap_or_default(),
                format!(
                    "the layout is argument {arg} of {this} ({key}), whose parameter {arg} is \
                     typed {ty} in names/{library}.yaml, its {whence}"
                ),
            );
        }
        let func = &self.lib.measured["functions"][nid];
        for edge in func["flows"]["edges"].as_array().into_iter().flatten() {
            // Only a value the function moved is one it passed on (ps4-abi ABI-53).
            if edge["position"].as_u64() != Some(arg) || edge["moved"] != true {
                continue;
            }
            if edge["bits"].as_u64().is_some_and(|b| b < 64) {
                continue;
            }
            let j = edge["callee_position"].as_u64().unwrap_or(0) as usize;
            let found: Vec<(String, String, String)> = match edge["to"].as_str() {
                Some("internal") => edge["nids"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .filter_map(|n| {
                        let (ty, whence) = typed_param(&self.lib.names, &self.lib.measured, n, j)?;
                        Some((
                            ty,
                            self.shown_name(n),
                            format!("names/{library}.yaml, its {whence}"),
                        ))
                    })
                    .collect(),
                Some("import") => {
                    let callee = edge["nid"].as_str().unwrap_or("");
                    let lib = edge["library"].as_str().unwrap_or("");
                    self.with_library(lib, |o| {
                        let (ty, whence) = typed_param(&o.names, &o.measured, callee, j)?;
                        let name = o
                            .known
                            .get(callee)
                            .map_or(callee.to_string(), |k| k.name.clone());
                        Some((ty, name, format!("names/{lib}.yaml, its {whence}")))
                    })
                    .flatten()
                    .into_iter()
                    .collect()
                }
                _ => Vec::new(),
            };
            for (ty, callee, whence) in found {
                add(
                    proposed_structure(&ty).unwrap_or_default(),
                    format!(
                        "the layout is argument {arg} of {this} ({key}), which reaches parameter \
                         {j} of {callee} whole at {} (measured: {library}/core.json flows, ABI-53); that \
                         parameter is typed {ty} in {whence}",
                        fmt_value(&edge["at"])
                    ),
                );
            }
        }
        out.retain(|(n, _)| !n.is_empty());
        out
    }

    /// Name field `i` of the structure bound at `key` `name`, backed by `source`: a proposal taken.
    pub fn take_field_name(
        &mut self,
        key: &str,
        i: usize,
        name: &str,
        source: Value,
    ) -> Result<(), Refusal> {
        self.set_field(key, i, Part::Name, name)?;
        self.set_source(key, Sourced::Field(i), source)
    }

    /// Bind `name` to the layout at `key`, backed by `source`: a proposal taken.
    pub fn take_structure_name(
        &mut self,
        key: &str,
        name: &str,
        source: Value,
    ) -> Result<(), Refusal> {
        self.name_structure(key, name)?;
        self.set_source(key, Sourced::Structure, source)
    }

    /// The sourced names of the parameter a flow edge reaches (ps4-abi ABI-53; ABI-77's field edges alike),
    /// each with the callee and what the name came from ([`atlas_generate::flows::param_names`]).
    pub(crate) fn edge_param_names(&self, edge: &Value) -> Vec<(String, String, String, Origin)> {
        let j = edge["callee_position"].as_u64().unwrap_or(0) as usize;
        let sources = self.flow_sources();
        atlas_generate::flows::targets(edge, self.library())
            .iter()
            .flat_map(|to| atlas_generate::flows::param_names(self, &sources, to, j))
            .map(|n| (n.name, n.callee, n.whence, Origin::of(n.origin)))
            .collect()
    }

    /// Name the parameter at place `i` after the first name its argument's flow proposes, with the chain as its
    /// source: the proposal is the tool's, the acceptance a person's (ps4-abi decision-18).
    pub fn accept_flow(&mut self, nid: &str, i: usize) -> Result<(), Refusal> {
        let flows = self
            .argument_at(nid, i)
            .map(|a| self.flow_proposals(nid, a));
        let Some((name, _)) = flows.into_iter().flatten().next() else {
            return refuse("no flow proposes a name for this parameter");
        };
        self.take_from(nid, i, &name, Origin::is_flow)
    }
}
