// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What the callers show: ceilings, caller classes, return use, usage, caller writes and shared objects (ps4-abi ABI-7, ABI-24, ABI-38, ABI-41, ABI-48, ABI-54).

use super::*;

pub(super) const M_CEILING: &str =
    "the caller run to each call site in both import-return modes, and the \
    argument registers read at the call: 1 + the highest position not holding the clobber marker \
    an earlier emulated call left (decision-7). A later call counts only when both modes reach it \
    and agree; the ceiling is the lowest such site's";
pub(super) const A_CEILING: &str =
    "each caller was compiled against Sony's prototype and type-checked \
    against it, so a register it provably did not set since an earlier call is no argument. ⚠ An \
    untouched register proves only that the caller did not set it; that assumption is the whole \
    of the ceiling. It bounds the integer register arguments only: a seventh argument would go on \
    the stack, which nothing here reads";
pub(super) const TASK_CEILING: &str = "ABI-7";

/// Ceilings per ps4-abi decision-7, and every examined site recorded in `callers[]`.
pub(crate) fn apply_ceilings(
    functions: &mut Map<String, Value>,
    sites: &[crate::ceilings::Site],
    corpus: &crate::ceilings::Corpus,
) {
    let mut by_nid: BTreeMap<&str, Vec<&crate::ceilings::Site>> = BTreeMap::new();
    for site in sites {
        by_nid.entry(site.nid.as_str()).or_default().push(site);
    }
    for (nid, record) in functions.iter_mut() {
        let found = by_nid.get(nid.as_str()).cloned().unwrap_or_default();
        let reached: Vec<&crate::ceilings::Site> =
            found.iter().copied().filter(|s| s.reached()).collect();
        let accepted: Vec<(usize, &crate::ceilings::Site)> = reached
            .iter()
            .filter_map(|s| Some((s.accepted()?, *s)))
            .collect();
        let floor = record["arity"]["floor"]["value"].as_u64();
        // ps4-abi ABI-144: a floor from a run that answered calls is held to the callers: a ceiling below it
        // is recorded beside it, and the validator reports the two as a contradiction
        // (`answered-floor-above-ceiling`), so the floor is neither dropped nor used.
        let answered = record["arity"]["floor"]["answered_calls"].is_array();
        let lowest = accepted.iter().map(|(v, _)| *v).min();
        let why = match lowest {
            _ if found.is_empty() => format!(
                "no call site in the caller corpus ({}): nothing bounds the arity from above",
                corpus.name
            ),
            None => format!(
                "{} call site(s) examined, {} reached, and none counted: a later call must be \
                 reached in both import-return modes and agree (decision-7)",
                found.len(),
                reached.len()
            ),
            Some(6) => format!(
                "{} call site(s) counted and none bounds the register arguments below 6: at a \
                 first call nothing is clobbered, and a register that may hold a forwarded \
                 argument is not evidence against one (decision-7)",
                accepted.len()
            ),
            Some(v) if !answered && floor.is_some_and(|f| (v as u64) < f) => format!(
                "⚠ contradiction: call sites bound the arity at {v}, below the measured floor of \
                 {}. Reported, not recorded as a ceiling",
                floor.unwrap_or(0)
            ),
            Some(_) => String::new(),
        };
        if !reached.is_empty() {
            record["callers"] = Value::Array(
                reached
                    .iter()
                    .map(|s| {
                        json!({
                            "id": s.id(), "image_sha256": s.image_sha256,
                            "first_call": s.first_call, "sound_ceiling": s.sound(),
                            "float_sound_ceiling": s.float_modes.iter().flatten().max(),
                            "stack_written": s.stack_modes.iter().flatten().max(),
                            "planted": s.planted,
                            "if_nothing_forwarded": s.if_nothing_forwarded(),
                            "modes_agree": s.modes_agree(), "accepted": s.accepted().is_some(),
                            "arg_writers": s.detail.as_ref().map(|d| d.writers.iter()
                                .map(|w| w.as_ref().map(crate::ceilings::writer_to_json))
                                .collect::<Vec<_>>()),
                            "result_use": s.detail.as_ref()
                                .and_then(|d| d.result.as_ref())
                                .map(crate::ceilings::result_to_json),
                            "result_compared": s.compared.as_ref()
                                .map(crate::ceilings::compared_to_json),
                            "arg_address": s.detail.as_ref().map(|d| d.address),
                            "arg_zero": s.detail.as_ref().map(|d| d.zero),
                            "before": s.neighbours.as_ref().map(|n| &n.before),
                            "after": s.neighbours.as_ref().map(|n| &n.after),
                        })
                    })
                    .collect(),
            );
        }
        if why.is_empty() {
            let value = lowest.unwrap_or(6);
            let agreeing: Vec<&crate::ceilings::Site> = accepted
                .iter()
                .filter(|(v, _)| *v == value)
                .map(|(_, s)| *s)
                .collect();
            let images: BTreeSet<&str> = agreeing.iter().map(|s| s.image.as_str()).collect();
            record["arity"]["ceiling"] = json!({
                "value": value,
                "callers": agreeing.iter().map(|s| s.id()).collect::<Vec<_>>(),
                "source": format!(
                    "{} call site(s) in {} caller image(s) of {}",
                    agreeing.len(), images.len(), corpus.name
                ),
                "assumes": A_CEILING,
                "method": M_CEILING,
                "task": TASK_CEILING,
            });
            record["assumptions"]["ceiling_from_first_call"] =
                json!(agreeing.iter().any(|s| s.first_call));
            if let Some(ne) = record["not_established"].as_object_mut() {
                ne.remove("ceiling");
            }
        } else {
            record["not_established"]["ceiling"] = json!(why);
        }
        apply_float_ceiling(record, &reached, corpus);
        apply_stack_ceiling(record, &reached, corpus);
        if let Some(uses) = return_use(&reached, corpus) {
            record["return_use"] = uses;
        }
        if let Some(compares) = super::values::result_compares(&reached, corpus) {
            record["result_compares"] = compares;
        }
        if let Some(protocol) = usage(&reached, corpus) {
            record["usage"] = protocol;
        }
    }
}

/// The float ceiling of ps4-abi ABI-38, by ps4-abi decision-7's rule over the vector registers: the lowest reading
/// among the sites that count, and never below the callee's float floor.
pub(super) fn apply_float_ceiling(
    record: &mut Value,
    reached: &[&crate::ceilings::Site],
    corpus: &crate::ceilings::Corpus,
) {
    let accepted: Vec<(usize, &crate::ceilings::Site)> = reached
        .iter()
        .filter_map(|s| Some((s.float_accepted()?, *s)))
        .collect();
    let floor = record["float_arity"]["floor"]["value"].as_u64();
    let lowest = accepted.iter().map(|(v, _)| *v).min();
    let why = match lowest {
        _ if reached.is_empty() => format!(
            "no call site in the caller corpus ({}) was reached: nothing bounds the float \
             arguments from above",
            corpus.name
        ),
        None => format!(
            "{} call site(s) reached, and none counted: a later call must be reached in both \
             import-return modes and agree (decision-7)",
            reached.len()
        ),
        Some(8) => format!(
            "{} call site(s) counted and none bounds the vector argument registers below 8: at a \
             first call nothing is clobbered, and an untouched register may hold a forwarded \
             argument",
            accepted.len()
        ),
        Some(v) if floor.is_some_and(|f| (v as u64) < f) => format!(
            "⚠ contradiction: call sites bound the float arguments at {v}, below the measured \
             float floor of {}. Reported, not recorded as a ceiling",
            floor.unwrap_or(0)
        ),
        Some(_) => String::new(),
    };
    if !why.is_empty() {
        record["not_established"]["float_ceiling"] = json!(why);
        return;
    }
    let value = lowest.unwrap_or(8);
    let agreeing: Vec<&crate::ceilings::Site> = accepted
        .iter()
        .filter(|(v, _)| *v == value)
        .map(|(_, s)| *s)
        .collect();
    let images: BTreeSet<&str> = agreeing.iter().map(|s| s.image.as_str()).collect();
    record["float_arity"]["ceiling"] = json!({
        "value": value,
        "callers": agreeing.iter().map(|s| s.id()).collect::<Vec<_>>(),
        "source": format!(
            "{} call site(s) in {} caller image(s) of {}",
            agreeing.len(), images.len(), corpus.name
        ),
        "assumes": A_FLOAT_CEILING,
        "method": M_FLOAT_CEILING,
        "task": TASK_FLOATS,
    });
    if let Some(ne) = record["not_established"].as_object_mut() {
        ne.remove("float_ceiling");
    }
}

pub(super) const M_CALLER_CLASS: &str = "each caller run to its call site, and each argument register read at \
    the call below the callee's floor: an address of the caller's stack, its module or a pointer it \
    was given is a pointer; a value other than zero that the caller's own code last wrote narrower \
    than 64 bits is an integer. Zero decides nothing, since xor edi, edi is how a NULL pointer is \
    passed";
pub(super) const A_CALLER_CLASS: &str =
    "each caller was compiled against Sony's prototype, so what it passes \
    is of the parameter's type. ⚠ A pointer to memory the probe did not map is not recognised, and \
    an integer written at 64 bits is not told from a pointer";
pub(super) const TASK_CALLER_CLASS: &str = "ABI-41";

/// The callers' classes of every function, over the call sites each reached (ps4-abi ABI-41). Run once the
/// floor is final, after [`apply_wrappers`], since only positions below it are read (ps4-abi ABI-100).
pub(crate) fn apply_all_caller_classes(
    functions: &mut Map<String, Value>,
    sites: &[crate::ceilings::Site],
    corpus: &crate::ceilings::Corpus,
) {
    let mut by_nid: BTreeMap<&str, Vec<&crate::ceilings::Site>> = BTreeMap::new();
    for site in sites.iter().filter(|s| s.reached()) {
        by_nid.entry(site.nid.as_str()).or_default().push(site);
    }
    for (nid, record) in functions.iter_mut() {
        if let Some(reached) = by_nid.get(nid.as_str()) {
            apply_caller_classes(record, reached, corpus);
        }
    }
}

/// The class a use in the function showed at `position`, `pointer` or `int`, own or `via` a wrapper.
pub(super) fn callee_class(record: &Value, position: usize) -> Option<&str> {
    record["classes"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|c| c["position"].as_u64() == Some(position as u64))
        .and_then(|c| c["class"].as_str())
        .filter(|c| matches!(*c, "pointer" | "int"))
}

/// What callers passed at each position below the callee's floor, when their evidence agrees
/// (ps4-abi ABI-41): a class the callee's own run did not show. Only what the caller set counts, never the
/// object a plant made up (`Detail::address`, ps4-abi ABI-100). A class that contradicts the callee's is
/// kept, marked with `callee_class`, and said in `not_established.class_disagreement`.
pub(super) fn apply_caller_classes(
    record: &mut Value,
    reached: &[&crate::ceilings::Site],
    corpus: &crate::ceilings::Corpus,
) {
    let floor = record["arity"]["floor"]["value"].as_u64().unwrap_or(0) as usize;
    let mut classes = Vec::new();
    let mut disagree = Vec::new();
    let mut against_callee = Vec::new();
    for p in 0..floor.min(6) {
        let (mut pointer, mut int) = (0, 0);
        for d in reached.iter().filter_map(|s| s.detail.as_ref()) {
            if d.address[p] {
                pointer += 1;
            } else if !d.zero[p]
                && matches!(
                    d.writers[p],
                    Some(atlas_probe::trace::RegWriter::Instruction { bits, .. }) if bits < 64
                )
            {
                int += 1;
            }
        }
        let class = match (pointer, int) {
            (0, 0) => continue,
            (_, 0) => "pointer",
            (0, _) => "int",
            _ => {
                disagree.push(format!(
                    "position {p}: {pointer} site(s) passed an address and {int} a non-zero value \
                     written narrower than 64 bits"
                ));
                continue;
            }
        };
        let mut entry = json!({
            "position": p,
            "class": class,
            "sites": pointer + int,
            "source": format!("{} call site(s) of {}", pointer + int, corpus.name),
            "method": M_CALLER_CLASS,
            "assumes": A_CALLER_CLASS,
            "task": TASK_CALLER_CLASS,
        });
        if let Some(own) = callee_class(record, p).filter(|own| *own != class) {
            entry["callee_class"] = json!(own);
            against_callee.push(format!(
                "position {p}: a use in the function showed {own}, and {} call site(s) passed {}",
                pointer + int,
                if class == "pointer" {
                    "an address"
                } else {
                    "a non-zero value written narrower than 64 bits"
                }
            ));
        }
        classes.push(entry);
    }
    if !classes.is_empty() {
        record["caller_classes"] = Value::Array(classes);
    }
    if !disagree.is_empty() {
        record["not_established"]["caller_classes"] = json!(disagree.join("; "));
    }
    if !against_callee.is_empty() {
        record["not_established"]["class_disagreement"] = json!(format!(
            "⚠ the callee's class and its callers' disagree, so neither is taken as the \
             parameter's type (ABI-100): {}",
            against_callee.join("; ")
        ));
    }
}

pub(super) const M_RETURN_USE: &str = "each caller run to its call site, the call emulated, and the caller's \
    own code followed to its first use of rax: a read (its width, whether sign- or zero-extended, \
    whether as an address), a write before any read, a return with it unread, or another call first. \
    Counted over the call sites reached";
pub(super) const A_RETURN_USE: &str = "each caller was compiled against Sony's prototype. ⚠ A read shows the \
    width this caller uses, and a caller may use fewer bits than the callee returns; the widest read \
    bounds the return from below and never gives its type. An extension is one compiler's reading of \
    one caller's declaration, and an address use says the caller treats it as a pointer";

/// ps4-abi ABI-28: what callers do with a function's return value, counted, never collapsed into a type.
pub(super) fn return_use(
    sites: &[&crate::ceilings::Site],
    corpus: &crate::ceilings::Corpus,
) -> Option<Value> {
    use atlas_probe::{Extend, ResultUse};
    let uses: Vec<&ResultUse> = sites
        .iter()
        .filter_map(|s| s.detail.as_ref()?.result.as_ref())
        .collect();
    if uses.is_empty() {
        return None;
    }
    let mut reads: BTreeMap<String, usize> = BTreeMap::new();
    let (mut address, mut sign, mut zero) = (0, 0, 0);
    let (mut overwritten, mut returned, mut call_before) = (0, 0, 0);
    let mut widest = None;
    for u in &uses {
        match u {
            ResultUse::Read {
                bits,
                extend,
                address: a,
                ..
            } => {
                if *a {
                    address += 1;
                } else {
                    *reads.entry(bits.to_string()).or_default() += 1;
                    widest = widest.max(Some(*bits));
                }
                match extend {
                    Some(Extend::Sign) => sign += 1,
                    Some(Extend::Zero) => zero += 1,
                    None => {}
                }
            }
            ResultUse::Overwritten { .. } => overwritten += 1,
            ResultUse::Returned { .. } => returned += 1,
            ResultUse::CallBefore { .. } => call_before += 1,
        }
    }
    Some(json!({
        "sites": uses.len(),
        "reads": reads,
        "widest_read": widest,
        "address": address,
        "sign_extended": sign,
        "zero_extended": zero,
        "overwritten": overwritten,
        "returned": returned,
        "call_before": call_before,
        "source": format!("{} call site(s) of {}", uses.len(), corpus.name),
        "method": M_RETURN_USE,
        "assumes": A_RETURN_USE,
        "task": "ABI-28",
    }))
}

/// How many predecessors and successors `usage` lists each side, most common first (ps4-abi ABI-54).
pub const USAGE_TOP: usize = 8;

pub(super) const M_USAGE: &str = "each caller run to its call site, every call through one of the caller's \
    imports recorded in run order; per site, the imports its run called just before and just after \
    it, within the window. Aggregated over the corpus's call sites: per NID, how many sites had it in \
    their window, and the first such site";
pub(super) const A_USAGE: &str = "the run takes one path through each caller, the one the probe's emulated \
    returns and any plant led it down, so an import on another path is missing and one the probe's \
    values alone led to may be present. A window counts imports the caller and what it called in its \
    own image did, by NID; a call through a pointer the probe could not follow is not in it. A \
    neighbour is order in one run, not a dependency between the two functions";

/// What Sony's callers call around the function (ps4-abi ABI-54): per side, the NIDs most often in a
/// reached site's window, each with how many sites and a sample site. `None` when no site was
/// reached.
pub fn usage(sites: &[&crate::ceilings::Site], corpus: &crate::ceilings::Corpus) -> Option<Value> {
    let windows: Vec<(&crate::ceilings::Site, &crate::ceilings::Neighbours)> = sites
        .iter()
        .filter_map(|s| Some((*s, s.neighbours.as_ref()?)))
        .collect();
    if windows.is_empty() {
        return None;
    }
    let side = |pick: fn(&crate::ceilings::Neighbours) -> &Vec<String>| {
        // NID → (sites, the first site's id), each site counted once.
        let mut seen: BTreeMap<&str, (usize, String)> = BTreeMap::new();
        for (site, n) in &windows {
            let unique: BTreeSet<&str> = pick(n).iter().map(String::as_str).collect();
            for nid in unique {
                seen.entry(nid).or_insert((0, site.id())).0 += 1;
            }
        }
        let distinct = seen.len();
        let mut ranked: Vec<(&str, (usize, String))> = seen.into_iter().collect();
        ranked.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then(a.0.cmp(b.0)));
        let listed: Vec<Value> = ranked
            .into_iter()
            .take(USAGE_TOP)
            .map(|(nid, (count, sample))| json!({"nid": nid, "count": count, "sample": sample}))
            .collect();
        (listed, distinct)
    };
    let (before, before_distinct) = side(|n| &n.before);
    let (after, after_distinct) = side(|n| &n.after);
    let images: BTreeSet<&str> = windows.iter().map(|(s, _)| s.image.as_str()).collect();
    Some(json!({
        "window": schema::USAGE_WINDOW,
        "sites": windows.len(),
        "before": before,
        "after": after,
        "distinct": {"before": before_distinct, "after": after_distinct},
        "source": format!(
            "{} call site(s) in {} caller image(s) of {}",
            windows.len(), images.len(), corpus.name
        ),
        "method": M_USAGE,
        "assumes": A_USAGE,
        "task": "ABI-54",
    }))
}

pub(super) const M_CALLER_WRITES: &str = "each caller run to its call site with every instruction's writes \
    recorded; for an argument register pointing at the caller's stack or module, every write into \
    the 512 bytes after the pointer that no later write wholly covered, as the bytes held it at the \
    call. Aggregated over call sites by offset and width";
pub(super) const A_CALLER_WRITES: &str =
    "what a caller wrote before passing a pointer is what that caller \
    passes, on the path the run took. ⚠ A neighbouring local of the caller's is indistinguishable \
    from a field, so a write here may belong to another object; one many callers agree on is \
    stronger. Never a size: nothing here says where the object ends";
pub(super) const TASK_CALLER_WRITES: &str = "ABI-24";

/// For each measured function's pointer arguments, what its callers wrote there before the call:
/// `structures.<lib>:<nid>:arg<N>.caller_writes` (ps4-abi ABI-24). A record is made for a position no
/// callee access reached, because the callers alone say something about it.
pub(crate) fn apply_caller_writes(
    structures: &mut Map<String, Value>,
    sites: &[crate::ceilings::Site],
    library: &str,
    corpus: &crate::ceilings::Corpus,
) {
    // (nid, position) → sites examined, sites whose log was incomplete, (offset, width) → (sites,
    // values, any by a callee)
    type Writes = BTreeMap<(u64, usize), (usize, BTreeSet<String>, bool, bool)>;
    let mut by_key: BTreeMap<(String, u8), (usize, usize, Writes)> = BTreeMap::new();
    for site in sites {
        let Some(detail) = &site.detail else { continue };
        for buffer in &detail.buffers {
            let entry = by_key
                .entry((site.nid.clone(), buffer.position))
                .or_default();
            entry.0 += 1;
            entry.1 += usize::from(buffer.incomplete);
            let mut here = BTreeSet::new();
            for w in &buffer.writes {
                let k = (w.offset, w.bytes.len());
                let slot = entry.2.entry(k).or_default();
                if here.insert(k) {
                    slot.0 += 1;
                }
                if slot.1.len() < 4 {
                    slot.1.insert(atlas_probe::report::hex_bytes(&w.bytes));
                }
                slot.2 |= w.in_callee;
                slot.3 |= w.import;
            }
        }
    }
    for ((nid, position), (examined, incomplete, writes)) in by_key {
        let key = format!("{library}:{nid}:arg{position}");
        let record = structures.entry(key).or_insert_with(|| {
            json!({
                "from": {"function_nid": nid, "arg": position},
                "accesses": [],
                "holes": [],
                "not_established": {
                    "size": "no access through this argument was seen in the callee, so nothing bounds its size; caller_writes lists what callers wrote there",
                    "fields_complete": "an offset absent from accesses was not accessed on the path this run took; it may still exist",
                },
            })
        });
        let mut list: Vec<Value> = writes
            .into_iter()
            .map(|((offset, width), (n, values, by_callee, import))| {
                let mut w = json!({
                    "offset": offset, "width": width, "sites": n,
                    "values": values.into_iter().collect::<Vec<_>>(),
                });
                if by_callee {
                    w["by_callee"] = json!(true);
                }
                if import {
                    w["import_value"] = json!(true);
                }
                w
            })
            .collect();
        list.sort_by_key(|w| (w["offset"].as_u64(), w["width"].as_u64()));
        record["caller_writes"] = json!({
            "sites": examined,
            "writes": list,
            "method": M_CALLER_WRITES,
            "assumes": format!("{A_CALLER_WRITES}. Callers: {}", corpus.name),
            "task": TASK_CALLER_WRITES,
        });
        if incomplete > 0 {
            record["caller_writes"]["incomplete_sites"] = json!(incomplete);
        }
    }
}

pub(super) const M_SHARED: &str = "each caller run to its call sites of this library's functions, the argument \
    registers read at every call: two positions of two calls, or of one call, that held one address \
    of the caller's stack, of its module, or of memory it was given, in the same run";
pub(super) const A_SHARED: &str =
    "one address passed to both is one object, which both functions take. ⚠ A \
    compiler may give two locals whose lifetimes do not overlap one stack slot, and an object may \
    begin with another: an address says where both begin, not that both are one type. Only \
    positions within each callee's measured floor count, since a register left over from an \
    earlier call reaches a callee whether or not it is an argument";
pub(super) const TASK_SHARED: &str = "ABI-48";
/// How many call sites a pair lists; `sites` counts them all.
pub(super) const SHARED_LISTED: usize = 8;

/// The record of the layout at `key`, made when no callee access made one: the callers alone say
/// something about the argument.
pub(super) fn layout_record<'m>(
    structures: &'m mut Map<String, Value>,
    key: String,
    nid: &str,
    position: u8,
) -> &'m mut Value {
    structures.entry(key).or_insert_with(|| {
        json!({
            "from": {"function_nid": nid, "arg": position},
            "accesses": [],
            "holes": [],
            "not_established": {
                "size": "no access through this argument was seen in the callee, so nothing bounds its size",
                "fields_complete": "an offset absent from accesses was not accessed on the path this run took; it may still exist",
            },
        })
    })
}

/// For each pair of pointer parameters of this library's functions, the call sites where one caller
/// passed both the same object in one run: `structures.<lib>:<nid>:arg<N>.shared_objects` on each
/// (ps4-abi ABI-48). A position at or above its callee's measured floor is left out.
pub fn apply_shared_objects(
    structures: &mut Map<String, Value>,
    functions: &Map<String, Value>,
    sites: &[crate::ceilings::Site],
    library: &str,
    corpus: &crate::ceilings::Corpus,
) {
    let within = |nid: &str, position: u8| {
        functions
            .get(nid)
            .and_then(|r| r["arity"]["floor"]["value"].as_u64())
            .is_some_and(|floor| u64::from(position) < floor)
    };
    // (nid, position) → other key → (caller, other, region) call sites
    type Pairs = BTreeMap<String, BTreeSet<(String, String, String)>>;
    let mut by_key: BTreeMap<(String, u8), Pairs> = BTreeMap::new();
    for site in sites {
        for s in &site.shared {
            if !within(&site.nid, s.position) || !within(&s.nid, s.other_position) {
                continue;
            }
            if (site.nid.as_str(), s.position) == (s.nid.as_str(), s.other_position) {
                continue;
            }
            let other = format!("{library}:{}:arg{}", s.nid, s.other_position);
            // The other call is in the same function of the same image: its id, as Site::id.
            let other_id = format!("{}:fn_{:x}:{:#x}", site.image, site.function, s.other_at);
            by_key
                .entry((site.nid.clone(), s.position))
                .or_default()
                .entry(other)
                .or_default()
                .insert((site.id(), other_id, s.region.clone()));
        }
    }
    for ((nid, position), pairs) in by_key {
        let key = format!("{library}:{nid}:arg{position}");
        let with: Vec<Value> = pairs
            .into_iter()
            .map(|(other, found)| {
                json!({
                    "key": other,
                    "sites": found.len(),
                    "call_sites": found.iter().take(SHARED_LISTED).map(|(caller, other, region)| {
                        json!({"caller": caller, "other": other, "region": region})
                    }).collect::<Vec<_>>(),
                })
            })
            .collect();
        layout_record(structures, key, &nid, position)["shared_objects"] = json!({
            "with": with,
            "method": M_SHARED,
            "assumes": format!("{A_SHARED}. Callers: {}", corpus.name),
            "task": TASK_SHARED,
        });
    }
}
