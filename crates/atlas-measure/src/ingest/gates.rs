// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! SDK gates, read from the instruction stream, and each arm run (ps4-abi ABI-112, decision-29 §5).

use super::*;

pub(super) const TASK_GATES: &str = "ABI-112";
pub(super) const M_GATES: &str = "read from the instruction stream over the function's extent (its st_size, or \
    for a function its run called, the .eh_frame entry starting there): lea rdi of a slot ([rbp+d], \
    [rsp+d] or a rip-relative word); a direct call to sceKernelGetCompiledSdkVersion (its export or \
    its PLT entry, by NID); cmp dword [slot],imm, or mov r32,[slot] and cmp r32,imm; then jb, jae, \
    ja or jbe. The compare is reached only through the call, and on every path from the call to it \
    nothing writes the slot but a store of an immediate (kept in substituted), takes its address \
    again, or moves the frame register (for a rip-relative slot: calls nothing). No indirect jump in \
    the function. A setcc or cmovcc on the same compare is not a gate here. This exact set and no \
    looser one";
pub(super) const A_GATES: &str =
    "that the code is the function's and is entered at its address, and that no \
    callee writes the slot through an address the SDK function kept. The arms are the half-open \
    intervals of the raw 32-bit value the thresholds cut (decision-29 §5); no rule from a value to \
    an SDK's version string is claimed. Each arm is the function run with \
    sceKernelGetCompiledSdkVersion answered instead of run: planted stored through its first \
    argument, 0 returned. The record's own facts are the declared arm's, the newest (decision-29 \
    §3). A gate in a function the run called counts; one deeper does not, and one the run did not \
    reach is not read";
pub(super) const M_ARMS: &str = "per arm, the run with that arm's value planted: its floor (over that run \
    and the paths of ABI-30 taken with the same value planted), the syscalls it reached and how it \
    ended; and the stub_calls of the function's own code (decision-27) that a path through that arm's side of each of its own gates reaches. differs names every one of these \
    that is not the same on every arm";

/// Where a call to the SDK function goes in this image, and the extents of its functions.
pub(super) struct SdkReader {
    entries: BTreeSet<u64>,
    /// `[start, end)` of every function `.eh_frame` lists.
    functions: BTreeMap<u64, u64>,
    /// `st_size` of every export with one, by address.
    sizes: BTreeMap<u64, u64>,
}

impl SdkReader {
    pub(super) fn of(elf: &[u8], image: &SceImage) -> SdkReader {
        let parsed = atlas_image::callsites::Image::parse(elf).ok();
        let entries = parsed
            .as_ref()
            .map(|p| crate::gates::sdk_entries(image, p))
            .unwrap_or_default();
        let functions = parsed
            .as_ref()
            .map(|p| p.functions().into_iter().collect())
            .unwrap_or_default();
        let sizes = image
            .exports
            .iter()
            .filter(|e| e.is_function && e.size > 0)
            .map(|e| (e.address, e.size))
            .collect();
        SdkReader {
            entries,
            functions,
            sizes,
        }
    }

    /// The gates in the function's own code and in every function of this image its run called
    /// directly, sorted.
    pub(super) fn read(
        &self,
        module: &Module,
        export: &sce::Export,
        run: &atlas_probe::Signature,
    ) -> Vec<crate::gates::Gate> {
        if self.entries.is_empty() {
            return Vec::new();
        }
        let mut extents = BTreeMap::from([(export.address, export.size)]);
        for target in run.calls.iter().filter_map(|c| c.target) {
            if self.entries.contains(&target) {
                continue;
            }
            let size = self.sizes.get(&target).copied().or_else(|| {
                self.functions
                    .get(&target)
                    .map(|end| end.saturating_sub(target))
            });
            if let Some(size) = size {
                extents.entry(target).or_insert(size);
            }
        }
        let mut out: Vec<crate::gates::Gate> = extents
            .iter()
            .filter_map(|(&at, &size)| crate::gates::gates(module, at, size, &self.entries))
            .flatten()
            .collect();
        out.sort_by_key(|g| (g.function, g.compare, g.call));
        out
    }

    /// `base` with every call to the SDK function answered: `value` stored through its pointer, 0
    /// returned.
    pub(super) fn planting(&self, base: &ProbeConfig, value: u32) -> ProbeConfig {
        let answer = atlas_probe::Answer {
            store: Some((4, u64::from(value))),
            rax: 0,
        };
        ProbeConfig {
            answers: self.entries.iter().map(|&a| (a, answer)).collect(),
            ..base.clone()
        }
    }
}

pub(super) fn thresholds(gates: &[crate::gates::Gate]) -> BTreeSet<u32> {
    gates.iter().map(|g| g.threshold).collect()
}

pub(super) fn arm_key(arm: (Option<u32>, Option<u32>)) -> Value {
    json!({
        "from": arm.0.map(atlas_format::conventions::hex32),
        "below": arm.1.map(atlas_format::conventions::hex32),
    })
}

/// The `sdk_gates` fact, and the value the record's own run planted (the newest arm's).
pub(super) fn sdk_gate_facts(
    module: &Module,
    export: &sce::Export,
    found: &[crate::gates::Gate],
    reader: &SdkReader,
    prober: &mut Prober,
    config: &ProbeConfig,
) -> Result<(Value, Value), String> {
    // Every address a gate's call goes to is the SDK function's export or its import's PLT entry.
    let sdk_nid = sce::nid(crate::gates::SDK_FUNCTION);
    let gates: Vec<Value> = found
        .iter()
        .map(|g| {
            json!({
                "in": format!("{:#x}", g.function),
                "call": format!("{:#x}", g.call),
                "callee": format!("{:#x}", g.callee),
                "callee_nid": sdk_nid,
                "at": format!("{:#x}", g.compare),
                "branch": format!("{:#x}", g.branch),
                "condition": g.condition,
                "constant": atlas_format::conventions::hex32(g.constant),
                "threshold": atlas_format::conventions::hex32(g.threshold),
                "substituted": g.substituted.iter().map(|(at, v)| json!({
                    "at": format!("{at:#x}"), "value": atlas_format::conventions::hex32(*v),
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    let own: Vec<&crate::gates::Gate> = found
        .iter()
        .filter(|g| g.function == export.address)
        .collect();
    let stubs =
        crate::wrappers::stub_calls(module, export.address, export.size).unwrap_or_default();
    let arms = crate::gates::arms(&thresholds(found));
    let mut out = Vec::new();
    for arm in &arms {
        let value = crate::gates::planted(*arm);
        let planting = reader.planting(config, value);
        let sig = prober
            .probe(export.address, &planting)
            .map_err(|e| e.to_string())?;
        // The floor over the arm's run and the paths of ps4-abi ABI-30 taken on it.
        let mut floor = match sig.arity {
            atlas_probe::Arity::AtLeast(n) => Some(n),
            _ => None,
        };
        // The run that gave the floor, for the part of it only a use through memory gave (ps4-abi ABI-125).
        let mut floor_report = to_json(&sig, &Inputs::default());
        for (_, path) in paths(&planting) {
            let path_sig = prober
                .probe(export.address, &path)
                .map_err(|e| e.to_string())?;
            if let atlas_probe::Arity::AtLeast(n) = path_sig.arity {
                if Some(n) > floor {
                    floor = Some(n);
                    floor_report = to_json(&path_sig, &Inputs::default());
                }
            }
        }
        let through_memory: Vec<Value> = through_memory_fact(&floor_report, 0)
            .map(|t| t["arguments"].as_array().cloned().unwrap_or_default())
            .unwrap_or_default()
            .iter()
            .map(|a| a["argument"].clone())
            .collect();
        let syscalls: BTreeSet<u64> = sig.syscalls.iter().map(|s| s.nr).collect();
        let report = to_json(&sig, &Inputs::default());
        let end = match report["end"]["kind"].as_str() {
            Some("returned") => "returned".to_string(),
            kind => format!(
                "{} at {}",
                kind.unwrap_or("somewhere"),
                [&report["end"]["at"], &report["end"]["addr"]]
                    .into_iter()
                    .find_map(|v| v.as_str())
                    .unwrap_or("an address the report names")
            ),
        };
        // Which side of each of the function's own gates this arm takes.
        let upper: Vec<bool> = own.iter().map(|g| value >= g.threshold).collect();
        let sites: Vec<u64> = stubs.iter().map(|c| c.at).collect();
        let reached =
            crate::gates::on_arm(module, export.address, export.size, &own, &upper, &sites)
                .unwrap_or(sites);
        let stub_nrs: BTreeSet<u64> = stubs
            .iter()
            .filter(|c| reached.contains(&c.at))
            .map(|c| c.nr)
            .collect();
        let mut entry = json!({
            "sdk": arm_key(*arm),
            "planted": atlas_format::conventions::hex32(value),
            "floor": floor,
            "syscalls": syscalls,
            "stub_calls": stub_nrs,
            "end": end,
        });
        if !through_memory.is_empty() {
            entry["floor_through_memory"] = json!(through_memory);
        }
        out.push(entry);
    }
    // A fact differs only where two arms both measured it (atlas_format::conventions::measured_differ).
    let typed = out
        .iter()
        .map(|a| {
            atlas_format::measured::read(a)
                .ok_or_else(|| format!("an arm that does not read as the model: {a}"))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let differs = schema::arms_differ(&typed, schema::ARM_FACTS);
    let newest = arms.last().copied().unwrap_or((None, None));
    Ok((
        json!({
            "gates": gates,
            "arms": out,
            "differs": differs,
            "declared": arm_key(newest),
            "method": M_GATES,
            "arms_method": M_ARMS,
            "assumes": A_GATES,
            "task": TASK_GATES,
        }),
        json!(atlas_format::conventions::hex32(crate::gates::planted(
            newest
        ))),
    ))
}
