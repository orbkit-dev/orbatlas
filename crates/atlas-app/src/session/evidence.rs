// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The session: evidence.

use crate::*;
use atlas_choices::{described, reach};
use atlas_external::known::List;
use atlas_format::measured::{FunctionRecord as _, StructureRecord as _};

impl Session {
    /// What was measured about a function, one line per fact, each with how it was learned. ⚠ A
    /// floor and a ceiling are shown apart, each with its own assumption, because they can disagree
    /// and the person naming the function is the one who has to notice.
    pub fn function_evidence(&self, nid: &str) -> Vec<String> {
        let record = self.record(nid);
        let mut out = vec![format!(
            "NID {nid} at {} — library {} — facts {}",
            fmt_value(&record["address"]),
            fmt_value(&record["library"]),
            self.fact_tag(nid)
        )];
        if record.is_null() {
            out.push(format!(
                "not exported at {}: nothing measured there (decision-29 §7)",
                self.selection.tag()
            ));
        }
        if let Some((tag, text)) = self.arm_line(nid) {
            out.push(format!("{tag} {text}"));
        }
        let waiting = self.pending(nid);
        if !waiting.is_empty() {
            out.push(format!(
                "pending, waiting for exact arity: {} — the names entry's list stays, and the \
                 header declares it () until the measurement fixes it (ABI-97)",
                waiting.join("; ")
            ));
        }
        if let Some(k) = self.lib.known.get(nid) {
            out.push(match &k.list {
                List::Ps4libdoc => format!(
                    "ps4libdoc name: {} — hashes to this NID; in dumps {}",
                    k.name,
                    k.firmware.as_deref().unwrap_or("none (known-names only)")
                ),
                List::Ps5rs { .. } => format!(
                    "ps5rs name: {} — hashes to this NID; {} lists it, and ps4libdoc does not",
                    k.name,
                    k.list.said()
                ),
            });
        }
        // ps4-abi ABI-66: the agreeing page, collapsed to a line near the top, since this panel does not
        // scroll; `m` expands it.
        let manuals = self.freebsd_manuals(nid);
        for (i, m) in manuals.iter().enumerate() {
            let which = if manuals.len() > 1 {
                format!(" ({} of {}: the trees' pages differ)", i + 1, manuals.len())
            } else {
                String::new()
            };
            out.push(format!(
                "documentation: FreeBSD's {} at {} — agrees in shape; m expands it{which}",
                m.page,
                m.trees.join(" and ")
            ));
        }
        let arity = &record["arity"];
        match &arity["floor"] {
            Value::Object(floor) => {
                out.push(format!(
                    "floor {} — {}",
                    fmt_value(&floor["value"]),
                    fmt_value(&floor["source"])
                ));
                out.push(format!("  assumes: {}", fmt_value(&floor["assumes"])));
                out.push(format!("  method: {}", fmt_value(&floor["method"])));
                out.extend(self.kernel_table_evidence(&arity["floor"]));
                out.extend(through_memory_evidence(&arity["floor"]));
                out.extend(through_operands_evidence(&arity["floor"]));
            }
            _ => out.push("floor: none measured".into()),
        }
        match &arity["ceiling"] {
            Value::Object(ceiling) => {
                let callers = ceiling["callers"].as_array().map_or(0, Vec::len);
                out.push(format!(
                    "ceiling {} — from {}; {} caller(s) agree: {}",
                    fmt_value(&ceiling["value"]),
                    fmt_value(&ceiling["source"]),
                    callers,
                    fmt_value(&ceiling["callers"])
                ));
                out.push(format!("  assumes: {}", fmt_value(&ceiling["assumes"])));
                out.push(format!("  method: {}", fmt_value(&ceiling["method"])));
            }
            _ => out.push("ceiling: none measured — no caller examined".into()),
        }
        // ps4-abi ABI-98: every ceiling says where it came from; a retail title's is not Sony's.
        for (key, what) in [
            ("float_arity", "float ceiling"),
            ("stack_arity", "stack ceiling"),
        ] {
            let ceiling = &record[key]["ceiling"];
            if ceiling.is_object() {
                out.push(format!(
                    "{what} {} — from {}",
                    fmt_value(&ceiling["value"]),
                    fmt_value(&ceiling["source"])
                ));
            }
        }
        match record["variadic"]["value"].as_bool() {
            Some(v) => out.push(format!(
                "variadic: {}",
                if v { "YES (prologue)" } else { "no (prologue)" }
            )),
            None => out.push("variadic: not read".into()),
        }
        for (key, value) in record["not_established"].as_object().into_iter().flatten() {
            out.push(format!("not established — {key}: {}", fmt_value(value)));
        }
        if record["wrapper"]["value"] == true {
            let nr = record["wrapper"]["syscall"].as_u64().unwrap_or(u64::MAX);
            let proto = self
                .syscalls
                .as_ref()
                .and_then(|(commit, t)| {
                    t.get(&nr).map(|s| {
                        format!("{} (syscalls.master:{} at {commit})", s.prototype, s.line)
                    })
                })
                .unwrap_or_default();
            out.push(format!("thin wrapper over syscall {nr} (ABI-5): {proto}"));
        }
        if let Some(nr) = record["syscall_stub"]["nr"].as_u64() {
            out.push(format!(
                "syscall stub (ATL-68): makes syscall {nr}, read from its first twelve bytes; no \
                 name and no arity are measured"
            ));
        }
        if let Some(callee) = record["errno_wrapper"]["callee_nid"].as_str() {
            let name = self
                .lib
                .known
                .get(callee)
                .map_or(callee, |k| k.name.as_str());
            out.push(format!(
                "errno wrapper (ABI-43): every argument goes to {name}; failure returns 0x80020000 | errno"
            ));
        }
        if let Some(callee) = record["forwarder"]["callee_nid"].as_str() {
            let name = self.forwarded_to(nid).unwrap_or_else(|| callee.to_string());
            out.push(format!(
                "forwarder (ABI-71, {}): every argument goes to {name}; returns {}",
                record["forwarder"]["shape"].as_str().unwrap_or("?"),
                record["forwarder"]["returns"].as_str().unwrap_or("?")
            ));
        }
        match self.freebsd_whole(nid) {
            Ok(w) => out.push(format!(
                "F copies the whole prototype from {}{}",
                w.from,
                self.pending_note(nid, &w)
            )),
            Err(e)
                if self.freebsd_proposal(nid).is_some() || record["wrapper"]["value"] == true =>
            {
                out.push(format!("F cannot copy: {}", e.0))
            }
            Err(_) => {}
        }
        for (label, proposal) in self.freebsd_proposals(nid) {
            match proposal {
                Ok((proto, source)) => out.push(format!(
                    "{label} prototype: {} — {source}{}",
                    described::declare(
                        proto.returns.as_deref().unwrap_or("?"),
                        Some(&format!(
                            "{}({}{})",
                            proto.name,
                            proto
                                .params
                                .iter()
                                .map(|p| described::declare(&p.ty, p.name.as_deref()))
                                .collect::<Vec<_>>()
                                .join(", "),
                            if proto.variadic { ", ..." } else { "" },
                        ))
                    ),
                    if proto.variadic {
                        String::new()
                    } else {
                        let types: Vec<&str> = proto.params.iter().map(|p| p.ty.as_str()).collect();
                        pending_words(&self.pending_for(nid, &types))
                    }
                )),
                Err(wrong) => {
                    for w in wrong {
                        out.push(format!(
                            "{label}'s page disagrees, so nothing is proposed from it: {w}"
                        ));
                    }
                }
            }
        }
        for s in self.function_strings(nid) {
            out.push(format!("named in a string (ABI-42): {s}"));
        }
        out
    }

    /// What a floor owes FreeBSD's syscall table (ps4-abi decision-28, ABI-98): the floor the function's own
    /// code gives, each syscall row that counted an argument above it and whether an export
    /// corroborates that number, and how much of the floor the generator treats as exact.
    pub(crate) fn kernel_table_evidence(&self, floor: &Value) -> Vec<String> {
        let Some(table) = floor.get("kernel_table").filter(|t| t.is_object()) else {
            return Vec::new();
        };
        let own = match table["own_floor"].as_u64() {
            Some(n) => n.to_string(),
            None => "nothing".into(),
        };
        let mut out = vec![format!(
            "  FreeBSD's syscall table raised this floor (decision-28): the function's own code \
             gives {own}"
        )];
        for s in table["syscalls"].as_array().into_iter().flatten() {
            let row = match s["freebsd_name"].as_str() {
                Some(n) => format!("FreeBSD's {n}, arity {}", fmt_value(&s["kernel_arity"])),
                None => "in no row of FreeBSD's table".into(),
            };
            let by = match s["corroborated_by"].as_str() {
                Some(nid) => format!(
                    "corroborated by the export {}, which issues it and no other",
                    self.shown_name(nid)
                ),
                None => "⚠ UNCORROBORATED: Sony may have reused the number".into(),
            };
            out.push(format!(
                "  syscall {} ({row}) counted argument(s) {}: {by}",
                fmt_value(&s["nr"]),
                fmt_value(&s["arguments"])
            ));
        }
        let value = floor["value"].as_u64();
        let exact = atlas_format::measured::read(floor)
            .map(|f| atlas_format::conventions::corroborated_floor(&f));
        if exact < value {
            out.push(format!(
                "  ⚠ only {} of this floor is exact: the generator declares nothing above it from \
                 the measurement alone",
                exact.unwrap_or(0)
            ));
        }
        out
    }

    /// What was measured about a function in short lines, a word and the fact (ps4-abi doc-5 §3.4). The
    /// assumption and the method of each are [`Self::function_evidence`]'s, which `d` opens. ⚠ An
    /// arity is a floor and a ceiling, each shown where measured, never one number.
    pub fn function_findings(&self, nid: &str) -> Vec<(&'static str, String)> {
        let record = self.record(nid);
        let mut out = Vec::new();
        if record.is_null() {
            out.push((
                "absent",
                format!("not exported at {}", self.selection.tag()),
            ));
            return out;
        }
        // ps4-abi decision-29 §5: the selected arm's own facts, beside the record's, which are the
        // declared arm's.
        if let Some((_, text)) = self.arm_line(nid) {
            out.push(("sdk arm", text));
        }
        let pair = |v: &Value, unit: &str| -> Option<String> {
            let floor = v["floor"]["value"].as_u64();
            let ceiling = v["ceiling"]["value"].as_u64();
            let callers = v["ceiling"]["callers"].as_array().map_or(0, Vec::len);
            // ps4-abi ABI-98: a floor FreeBSD's table raised says how much of it is exact (ps4-abi decision-28),
            // and a ceiling from a caller corpus names the corpus: a retail title is not Sony.
            let via = |side: &str| {
                let mut s = v[side]["via"]
                    .as_str()
                    .map_or(String::new(), |w| format!(" via {w}"));
                if side == "floor" && v["floor"]["kernel_table"].is_object() {
                    let exact = atlas_format::measured::read(&v["floor"])
                        .map_or(0, |f| atlas_format::conventions::corroborated_floor(&f));
                    if Some(exact) < floor {
                        s.push_str(&format!(
                            " (FreeBSD's table raised it; {exact} exact, uncorroborated above)"
                        ));
                    } else {
                        s.push_str(" (FreeBSD's table raised it, corroborated)");
                    }
                }
                if side == "ceiling" {
                    if let Some(corpus) = v["ceiling"]["source"]
                        .as_str()
                        .and_then(|t| t.split("/callers/").nth(1))
                        .and_then(|t| t.split('/').next())
                    {
                        s.push_str(&format!(" from {corpus}"));
                    }
                }
                s
            };
            let callers = if callers > 0 {
                format!(" ({callers} caller(s))")
            } else {
                String::new()
            };
            match (floor, ceiling) {
                (Some(f), Some(c)) => Some(format!(
                    "floor {f}{} .. ceiling {c}{}{callers}{unit}",
                    via("floor"),
                    via("ceiling")
                )),
                (Some(f), None) => Some(format!("floor {f}{} .. no ceiling{unit}", via("floor"))),
                (None, Some(c)) => Some(format!(
                    "no floor .. ceiling {c}{}{callers}{unit}",
                    via("ceiling")
                )),
                (None, None) => None,
            }
        };
        out.push((
            "arity",
            pair(&record["arity"], "").unwrap_or_else(|| "not measured".into()),
        ));
        out.push((
            "variadic",
            match record["variadic"]["value"].as_bool() {
                Some(true) => "yes (prologue)".into(),
                Some(false) => "no (prologue)".into(),
                None => "not read".into(),
            },
        ));
        if let Some(p) = pair(&record["float_arity"], " in xmm") {
            out.push(("float", p));
        }
        if let Some(p) = pair(&record["stack_arity"], " eightbytes") {
            out.push(("stack", p));
        }
        let by_position = |key: &str, value: &str, unit: &str| -> String {
            record[key]
                .as_array()
                .into_iter()
                .flatten()
                .map(|c| {
                    format!(
                        "#{} {}{unit}",
                        fmt_value(&c["position"]),
                        fmt_value(&c[value])
                    )
                })
                .collect::<Vec<_>>()
                .join(" · ")
        };
        for (label, key, value, unit) in [
            ("classes", "classes", "class", ""),
            ("callers", "caller_classes", "class", ""),
            ("widths", "widths", "bits", " bits"),
        ] {
            let text = by_position(key, value, unit);
            if !text.is_empty() {
                out.push((label, text));
            }
        }
        let mut by: Vec<String> = Vec::new();
        for r in record["returns"].as_array().into_iter().flatten() {
            let what = match (r["by"].as_str().unwrap_or("?"), r["bits"].as_u64()) {
                (b, Some(bits)) => format!("{b} {bits} bits"),
                (b, None) => b.to_string(),
            };
            if !by.contains(&what) {
                by.push(what);
            }
        }
        if !by.is_empty() {
            out.push(("returns", format!("rax last written by {}", by.join(", "))));
        }
        if record["wrapper"]["value"] == true {
            let nr = record["wrapper"]["syscall"].as_u64().unwrap_or(u64::MAX);
            let name = self
                .syscalls
                .as_ref()
                .and_then(|(_, t)| t.get(&nr))
                .and_then(|s| {
                    let head = &s.prototype[..s.prototype.find('(').unwrap_or(0)];
                    head.rsplit(' ').next().map(|n| n.trim_start_matches('*'))
                })
                .map_or(String::new(), |n| format!(" ({n})"));
            out.push(("wrapper", format!("thin wrapper over syscall {nr}{name}")));
        }
        if let Some(nr) = record["syscall_stub"]["nr"].as_u64() {
            out.push(("syscall", format!("syscall stub {nr}")));
        }
        if let Some(callee) = record["errno_wrapper"]["callee_nid"].as_str() {
            let name = self
                .lib
                .known
                .get(callee)
                .map_or(callee, |k| k.name.as_str());
            out.push((
                "wrapper",
                format!("errno template → {name}; failure 0x80020000 | errno"),
            ));
        }
        if let Some(callee) = record["forwarder"]["callee_nid"].as_str() {
            let name = self.forwarded_to(nid).unwrap_or_else(|| callee.to_string());
            out.push((
                "wrapper",
                format!(
                    "forwarder ({}) → {name}",
                    record["forwarder"]["shape"].as_str().unwrap_or("?")
                ),
            ));
        }
        match self.freebsd_whole(nid) {
            Ok(w) => out.push((
                "F",
                format!("copies {}{}", w.from, self.pending_note(nid, &w)),
            )),
            Err(e)
                if self.freebsd_proposal(nid).is_some() || record["wrapper"]["value"] == true =>
            {
                out.push(("F", format!("cannot copy: {}", e.0)))
            }
            Err(_) => {}
        }
        let missing: Vec<&str> = record["not_established"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(k, _)| k.as_str())
            .collect();
        if !missing.is_empty() {
            out.push(("unknown", missing.join(", ")));
        }
        // ps4-abi ABI-97, option D: the names entry's list, where the measurement does not yet fix it.
        let waiting = self.pending(nid);
        if !waiting.is_empty() {
            out.push((
                "pending",
                format!(
                    "waiting for exact arity: {}; the header declares it () until then",
                    waiting.join("; ")
                ),
            ));
        }
        out
    }

    /// The call sites a ceiling rests on, as its callers list names them.
    pub fn ceiling_callers(&self, nid: &str) -> Vec<String> {
        bounds(&self.lib.measured["functions"][nid], "arity")
            .ceiling
            .map(|c| c.callers)
            .unwrap_or_default()
    }

    /// What was measured about one argument position, for the line beside a parameter.
    pub fn param_evidence(&self, nid: &str, position: usize) -> String {
        let mut parts = Vec::new();
        // ps4-abi ABI-62: every suggestion, ranked, keyed by its digit, with its origins.
        let suggestions = self.suggestions(nid, position);
        if !suggestions.is_empty() {
            let list: Vec<String> = suggestions
                .iter()
                .map(|s| {
                    let mut from: Vec<&str> = Vec::new();
                    for b in &s.backing {
                        if !from.contains(&b.what.as_str()) {
                            from.push(&b.what);
                        }
                    }
                    let ty = s.ty.as_deref().map_or(String::new(), |t| format!("{t} "));
                    format!("{} {ty}{} ({})", s.rank, s.name, from.join(", "))
                })
                .collect();
            parts.push(format!(
                "suggests {}{}",
                list.join(" | "),
                if suggestions.iter().any(|s| s.conflict) {
                    " ⚠ they differ"
                } else {
                    ""
                }
            ));
        }
        // ps4-abi ABI-144: what it reaches after arithmetic, context and no name.
        for d in self.derived_context(nid, position) {
            parts.push(format!("derived: {d}"));
        }
        for d in self.ioctl_context(nid, position) {
            parts.push(format!("ioctl field: {d}"));
        }
        // ps4-abi ABI-48: structures already named that may be its type, `b` binding the first.
        let candidates = self.structure_candidates(nid, position);
        if !candidates.is_empty() {
            let list: Vec<String> = candidates
                .iter()
                .map(|c| {
                    let why: Vec<&str> = c.evidence.iter().map(|e| e.what.as_str()).collect();
                    let agrees = if c.contradictions.is_empty() {
                        "fields agree"
                    } else {
                        "⚠ contradicts its fields"
                    };
                    format!("{} {} ({}; {agrees})", c.rank, c.structure, why.join(", "))
                })
                .collect();
            parts.push(format!("may be {} — b binds 1", list.join(" | ")));
        }
        parts.push(self.param_measure(nid, position));
        parts.join(" · ")
    }

    /// What was measured of one argument position, as facts (ATL-55.12): its width and its use.
    pub fn param_measured(&self, nid: &str, position: usize) -> atlas_api::Measure {
        let record = &self.lib.measured["functions"][nid];
        let at = |key: &str| {
            record[key]
                .as_array()
                .into_iter()
                .flatten()
                .find(|w| w["position"].as_u64() == Some(position as u64))
        };
        atlas_api::Measure {
            bits: at("widths").and_then(|w| w["bits"].as_u64()),
            class: at("classes").and_then(|c| c["class"].as_str().map(str::to_string)),
        }
    }

    /// What was measured about one argument position, without the suggestions: its width, its use
    /// and where it stands against the arity.
    pub fn param_measure(&self, nid: &str, position: usize) -> String {
        let record = &self.lib.measured["functions"][nid];
        let at = |key: &str, value: &str| {
            record[key]
                .as_array()
                .into_iter()
                .flatten()
                .find(|w| w["position"].as_u64() == Some(position as u64))
                .map(|w| fmt_value(&w[value]))
        };
        if position as u64 >= names::MAX_INTEGER_ARITY {
            // atl-107.57: past the registers nothing reads a width or a use.
            return format!(
                "on the stack, where neither its width nor its use is measured · {}",
                names::stack_basis(record)
            );
        }
        let mut parts = Vec::new();
        match at("widths", "bits") {
            Some(bits) => parts.push(format!("width {bits} bits")),
            None => parts.push("width not measured".into()),
        }
        if let Some(class) = at("classes", "class") {
            parts.push(format!("used as {class}"));
        }
        let model = record.function();
        let floor = names::floor_of(&model, "arity");
        let ceiling = bounds(record, "arity").ceiling.map(|c| c.value);
        let table = names::table_floor(&model).filter(|t| (position as u64) < *t);
        match (floor, ceiling) {
            (Some(f), _) if (position as u64) < f => parts.push(format!("within floor {f}")),
            _ if table.is_some() => parts.push(
                "counted only by FreeBSD's syscall table for the same syscall number, which \
                 nothing corroborates"
                    .into(),
            ),
            (_, Some(c)) if (position as u64) >= c => parts.push(format!("⚠ past ceiling {c}")),
            (None, None) => parts.push("⚠ no arity measured".into()),
            _ => parts.push("beyond the floor".into()),
        }
        parts.join(" · ")
    }

    /// What was measured about a layout, one line per fact.
    pub fn structure_evidence(&self, key: &str) -> Vec<String> {
        let record = &self.lib.measured["structures"][key];
        if !record.is_object() {
            return vec!["bound to no measured layout: opaque, a forward declaration".into()];
        }
        let mut out = vec![match record["from"]["arg"].as_u64() {
            Some(arg) => format!(
                "{key} — argument {arg} of {}",
                fmt_value(&record["from"]["function_nid"])
            ),
            // decision-18: what a function hands out.
            None => format!(
                "{key} — what {} returns, a pointer to {} in module state",
                fmt_value(&record["from"]["function_nid"]),
                fmt_value(&record["handed_out"]["address"])
            ),
        }];
        match &record["write_extent"] {
            Value::Object(size) => {
                out.push(format!("write extent {} bytes", fmt_value(&size["bytes"])));
                let size_value = &record["write_extent"];
                out.extend(
                    atlas_format::hardware::input_said(size_value).map(|said| format!("  {said}")),
                );
                out.push(format!("  assumes: {}", fmt_value(&size["assumes"])));
                out.push(format!("  method: {}", fmt_value(&size["method"])));
            }
            _ => out.push(match self.sized(key) {
                Some((_, Some(said))) => format!("size {said}"),
                _ if reach::is_read_only(record) => {
                    "size: none, for no run measured one and the code read gives none (its writes \
                     do not reach as far as its reads, or the pointer was not followed completely, \
                     and no copy shows one); only `opaque: true` may be declared over it"
                        .into()
                }
                _ => "write extent: none — no write seen; only `opaque: true` may be declared \
                      over it"
                    .into(),
            }),
        }
        // ps4-abi ABI-151: how far any access reached, a lower bound of the size and never the size.
        if let Value::Object(reach) = &record["access_extent"] {
            out.push(format!(
                "access extent {} bytes",
                fmt_value(&reach["bytes"])
            ));
            out.push(format!("  assumes: {}", fmt_value(&reach["assumes"])));
            out.push(format!("  method: {}", fmt_value(&reach["method"])));
        }
        for a in record["accesses"].as_array().into_iter().flatten() {
            out.push(format!(
                "access +{} width {} {} zero={} {} at {}",
                fmt_value(&a["offset"]),
                fmt_value(&a["width"]),
                fmt_value(&a["access"]),
                fmt_value(&a["zero"]),
                fmt_value(&a["evidence"]),
                fmt_value(&a["at"])
            ));
        }
        out.extend(self.read_evidence(key));
        for known in atlas_format::hardware::console_known(&record.structure()) {
            let mut lines = known.lines().into_iter();
            out.extend(lines.next());
            out.extend(lines.map(|line| format!("  {line}")));
        }
        for h in record["holes"].as_array().into_iter().flatten() {
            out.push(format!(
                "hole +{} {} byte(s) — nothing reached it",
                fmt_value(&h["offset"]),
                fmt_value(&h["bytes"])
            ));
        }
        for (k, v) in record["not_established"].as_object().into_iter().flatten() {
            out.push(format!("not established — {k}: {}", fmt_value(v)));
        }
        // ps4-abi ABI-48, doc-5 §7.3: every layout a caller passed the same object to, and every other
        // layout the structure is bound to.
        for w in record["shared_objects"]["with"]
            .as_array()
            .into_iter()
            .flatten()
        {
            out.push(format!(
                "same object as {} at {} call site(s), e.g. {}{}",
                fmt_value(&w["key"]),
                fmt_value(&w["sites"]),
                fmt_value(&w["call_sites"][0]["caller"]),
                w["corpus"]
                    .as_str()
                    .map_or_else(String::new, |c| format!(" ({c})"))
            ));
        }
        if let Some(i) = self.structure_entry(key) {
            for other in names::bound_keys(&self.list("structures")[i]) {
                if other != key {
                    out.push(format!("also bound: {other}"));
                }
            }
        }
        out
    }

    /// The size of the layout at `key` and what is said of one no run gives, by a length the
    /// structure bound to it cites as well ([`reach::largest_of`]).
    pub(crate) fn sized(&self, key: &str) -> Option<(u64, Option<String>)> {
        let entry = self.structure_entry(key);
        let entry = entry.map_or(&Value::Null, |i| &self.list("structures")[i]);
        reach::largest_of(entry, &[key], &self.lib.measured)
    }

    /// What the code was read doing through a layout's pointer and no run saw, a line each: the
    /// accesses, those in an array inside, and what of the pointer was not followed (atl-107.87).
    fn read_evidence(&self, key: &str) -> Vec<String> {
        let measured = &self.lib.measured;
        let record = measured["structures"][key].structure();
        let size = self.sized(key).map(|(bytes, _)| bytes);
        let line = |a: &atlas_format::measured::Access| {
            let said = reach::said(a)?;
            let zero = if a.zero == Some(Some(true)) {
                " of zero"
            } else {
                ""
            };
            Some(format!(
                "access {:+} width {} {}{zero}, {said}",
                a.offset, a.width, a.access
            ))
        };
        let mut out: Vec<String> = reach::accesses(&record, size)
            .iter()
            .filter_map(line)
            .collect();
        out.extend(
            reach::unplaced(&record, size)
                .iter()
                .filter_map(line)
                .map(|l| format!("{l}: in an array inside, and evidence of no field")),
        );
        let own = [(key, record.clone().into_owned())];
        out.extend(reach::copies(&record));
        out.extend(reach::lengths(&record));
        out.extend(reach::copies_refused(&own).map(|why| format!("no size by a copy: {why}")));
        let lost = reach::lost(&record);
        if !lost.is_empty() {
            out.push(format!(
                "not followed in the code: {}, so it may do more through this pointer",
                lost.join(", ")
            ));
        }
        out
    }

    /// The accesses that reached any byte of `[offset, offset + size)`, for the line beside a field.
    pub fn field_evidence(&self, key: &str, offset: u64, size: Option<u64>) -> String {
        let record = &self.lib.measured["structures"][key];
        let end = offset + size.unwrap_or(1).max(1);
        let largest = self.sized(key);
        let whole = largest.as_ref().map(|(bytes, _)| *bytes);
        let hits: Vec<String> = reach::accesses(&record.structure(), whole)
            .iter()
            .filter(|a| {
                u64::try_from(a.offset).is_ok_and(|o| o < end && offset < o.saturating_add(a.width))
            })
            .map(|a| {
                let read = if reach::said(a).is_some() {
                    " (read in the code)"
                } else {
                    ""
                };
                format!("{} +{}/{}{read}", a.access, a.offset, a.width)
            })
            .chain(
                atlas_format::hardware::console_known(&record.structure())
                    .into_iter()
                    .filter(|k| k.proved.is_some() && offset <= k.offset && k.offset < end)
                    .map(|k| format!("known value +{}", k.offset)),
            )
            .collect();
        let mut extent = record["write_extent"]["bytes"]
            .as_u64()
            .map(|b| format!("extent {b}"))
            .or_else(|| largest?.1)
            .unwrap_or_else(|| "no extent".to_string());
        if let Some(reach) = names::access_extent(record)
            .filter(|r| Some(*r) > record["write_extent"]["bytes"].as_u64())
        {
            extent.push_str(&format!(", accessed to {reach}"));
        }
        if hits.is_empty() {
            format!("no access reached it · {extent}")
        } else {
            format!("{} · {extent}", hits.join(", "))
        }
    }
}

/// What a floor owes reads as an operand (ps4-abi ABI-130): the floor the other uses in registers give, and
/// each argument above it an instruction read, with its assumption.
fn through_operands_evidence(floor: &Value) -> Vec<String> {
    let Some(t) = floor.get("through_operands").filter(|t| t.is_object()) else {
        return Vec::new();
    };
    let mut out = vec![
        format!(
            "  reads as an operand raised this floor (ABI-130): other uses in registers give {}",
            fmt_value(&t["other_floor"])
        ),
        format!("  assumes: {}", fmt_value(&t["assumes"])),
    ];
    for a in t["arguments"].as_array().into_iter().flatten() {
        let copy = match a["copied_at"].as_str() {
            Some(at) => format!(", in the copy the move at {at} made"),
            None => String::new(),
        };
        out.push(format!(
            "  argument {}: read at {}, {} bits{copy}",
            fmt_value(&a["argument"]),
            fmt_value(&a["at"]),
            fmt_value(&a["bits"])
        ));
    }
    out
}

/// What a floor owes uses through memory (ps4-abi ABI-125): the floor the uses in registers give, and each
/// argument above it a store passed on by address showed, with where it was passed.
fn through_memory_evidence(floor: &Value) -> Vec<String> {
    let Some(t) = floor.get("through_memory").filter(|t| t.is_object()) else {
        return Vec::new();
    };
    let mut out = vec![format!(
        "  stores passed on by address raised this floor (ABI-125): uses in registers give {}",
        fmt_value(&t["register_floor"])
    )];
    for a in t["arguments"].as_array().into_iter().flatten() {
        for u in a["uses"].as_array().into_iter().flatten() {
            let to = match u["to"]["syscall"].as_u64() {
                Some(nr) => format!("syscall {nr} at {}", fmt_value(&u["to"]["at"])),
                None => format!(
                    "the call at {} to {}",
                    fmt_value(&u["to"]["call"]),
                    fmt_value(&u["to"]["target"])
                ),
            };
            out.push(format!(
                "  argument {}: {} bits stored at {}, offset {} of what argument {} of {to} points at",
                fmt_value(&a["argument"]),
                fmt_value(&u["bits"]),
                fmt_value(&u["store_at"]),
                fmt_value(&u["offset"]),
                fmt_value(&u["position"])
            ));
        }
    }
    out
}
