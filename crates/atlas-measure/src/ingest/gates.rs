// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! SDK gates, read from the instruction stream, and each arm run (ps4-abi ABI-112, decision-29 §5).

use super::*;
use std::cell::RefCell;
use std::rc::Rc;

pub(super) const TASK_GATES: &str = "ABI-112";
pub(super) const M_GATES: &str = "read from the instruction stream over the extent (its st_size, else the \
    .eh_frame entry starting there) of the function and of every function of the image its code \
    reaches through a direct call, or a tail jump (a direct jmp out of the function it is in, to \
    where another starts), at most 6 calls deep (a tail jump adds none), each with how it \
    is reached first (reached: the fewest calls, a call before a tail jump, the lowest instruction); \
    a function whose gates cannot be read is passed through: lea rdi of a slot ([rbp+d], \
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
    §3). A gate is read from the code, whether or not the run reaches it; one deeper than 6 calls, \
    or reached only through an indirect call or jump, is not read";
pub(super) const M_ARMS: &str = "per arm, the run with that arm's value planted: its floor (over that run \
    and the paths of ABI-30 taken with the same value planted), the syscalls it reached and how it \
    ended; and the stub_calls of the function's own code (decision-27) that a path through that arm's side of each of its own gates reaches. differs names every one of these \
    that is not the same on every arm";

/// The deepest call level from the export at which a gate is read (ATL-60.1): the deepest any
/// gate lies from an export in the survey of the 11.00 store (ATL-60), which walked no deeper. The
/// walk itself costs little; a deeper bound only adds gates no survey has seen. M_GATES and
/// A_GATES state it (a test holds them to it).
pub(super) const MAX_DEPTH: u32 = 6;

/// How the export's run went into the function that holds a gate (ATL-60.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Reach {
    /// The export's own code.
    Own,
    /// A direct call.
    Call,
    /// A direct jump out of the function it is in, to where another starts.
    TailJump,
}

/// Where the run first went into a gate's function: the calls between the export's entry and it
/// (a tail jump adds none), how, and from which instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Reached {
    pub(super) depth: u32,
    pub(super) how: Reach,
    pub(super) from: Option<u64>,
}

impl Reached {
    const OWN: Reached = Reached {
        depth: 0,
        how: Reach::Own,
        from: None,
    };

    fn to_json(self) -> Value {
        json!({
            "how": match self.how {
                Reach::Own => "own",
                Reach::Call => "call",
                Reach::TailJump => "tail_jump",
            },
            "depth": self.depth,
            "from": self.from.map(|a| format!("{a:#x}")),
        })
    }
}

/// A gate, and how the export's run reached its function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Found {
    pub(super) gate: crate::gates::Gate,
    pub(super) reached: Reached,
}

/// Where a call to the SDK function goes in this image, and the extents of its functions.
pub(super) struct SdkReader {
    entries: BTreeSet<u64>,
    /// `[start, end)` of every function `.eh_frame` lists.
    functions: BTreeMap<u64, u64>,
    /// `st_size` of every export with one, by address.
    sizes: BTreeMap<u64, u64>,
    /// Each function's direct transfers out and its gates, read once per image (`None`: the
    /// function does not decode).
    read: RefCell<BTreeMap<u64, Rc<Option<Read>>>>,
}

/// What [`SdkReader`] reads of one function.
struct Read {
    transfers: Vec<crate::gates::Transfer>,
    /// `None` where the gates cannot be read (an indirect jump): its transfers are still followed.
    gates: Option<Vec<crate::gates::Gate>>,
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
            read: RefCell::default(),
        }
    }

    /// The extent of the function starting at `at`: an export's `st_size`, else its `.eh_frame`
    /// entry. `None` where no function starts there.
    pub(super) fn extent(&self, at: u64) -> Option<u64> {
        self.sizes
            .get(&at)
            .copied()
            .or_else(|| self.functions.get(&at).map(|end| end.saturating_sub(at)))
            .filter(|&size| size > 0)
    }

    fn function(&self, module: &Module, at: u64, size: u64) -> Rc<Option<Read>> {
        if let Some(r) = self.read.borrow().get(&at) {
            return Rc::clone(r);
        }
        let r = Rc::new(
            crate::gates::transfers(module, at, size).map(|transfers| Read {
                transfers,
                gates: crate::gates::gates(module, at, size, &self.entries),
            }),
        );
        self.read.borrow_mut().insert(at, Rc::clone(&r));
        r
    }

    /// Every function of this image the export's code reaches through direct calls and tail jumps,
    /// its own first, each with how it is reached: the fewest calls, then a call before a tail
    /// jump, then the lowest instruction (ATL-60.1). A transfer goes into a function when its
    /// target is where one starts (an export's `st_size` or an `.eh_frame` entry); a jump does so
    /// only from outside the function it is in. A function deeper than [`MAX_DEPTH`] calls, or
    /// reached only through one that does not decode, is not reached; one whose gates cannot be
    /// read (an indirect jump) is passed through.
    fn reached(&self, module: &Module, export: &sce::Export) -> BTreeMap<u64, Reached> {
        let mut out = BTreeMap::new();
        let mut queue = BTreeSet::from([(Reached::OWN, export.address, export.size)]);
        while let Some((reached, at, size)) = queue.pop_first() {
            if out.contains_key(&at) {
                continue;
            }
            out.insert(at, reached);
            let read = self.function(module, at, size);
            for t in read.iter().flat_map(|r| &r.transfers) {
                if self.entries.contains(&t.to) || out.contains_key(&t.to) {
                    continue;
                }
                let Some(to_size) = self.extent(t.to) else {
                    continue;
                };
                let depth = reached.depth + u32::from(!t.jump);
                if depth > MAX_DEPTH {
                    continue;
                }
                let how = if t.jump { Reach::TailJump } else { Reach::Call };
                let next = Reached {
                    depth,
                    how,
                    from: Some(t.from),
                };
                queue.insert((next, t.to, to_size));
            }
        }
        out
    }

    /// The gates in the export's own code and in every function of this image it reaches
    /// ([`Self::reached`]), each with how its function is reached, sorted.
    pub(super) fn read(&self, module: &Module, export: &sce::Export) -> Vec<Found> {
        if self.entries.is_empty() {
            return Vec::new();
        }
        let mut out: Vec<Found> = Vec::new();
        for (at, reached) in self.reached(module, export) {
            let size = if at == export.address {
                export.size
            } else {
                self.extent(at).unwrap_or(0)
            };
            if let Some(r) = self.function(module, at, size).as_ref() {
                out.extend(r.gates.iter().flatten().map(|gate| Found {
                    gate: gate.clone(),
                    reached,
                }));
            }
        }
        out.sort_by_key(|f| (f.gate.function, f.gate.compare, f.gate.call));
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

pub(super) fn thresholds(found: &[Found]) -> BTreeSet<u32> {
    found.iter().map(|f| f.gate.threshold).collect()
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
    found: &[Found],
    reader: &SdkReader,
    prober: &mut Prober,
    config: &ProbeConfig,
) -> Result<(Value, Value), String> {
    // Every address a gate's call goes to is the SDK function's export or its import's PLT entry.
    let sdk_nid = sce::nid(crate::gates::SDK_FUNCTION);
    let gates: Vec<Value> = found
        .iter()
        .map(|Found { gate: g, reached }| {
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
                "reached": reached.to_json(),
            })
        })
        .collect();
    let own: Vec<&crate::gates::Gate> = found
        .iter()
        .map(|f| &f.gate)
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The method and the assumptions state the bound the reading applies.
    #[test]
    fn the_method_states_the_depth_bound() {
        assert!(M_GATES.contains(&format!("at most {MAX_DEPTH} calls deep")));
        assert!(A_GATES.contains(&format!("deeper than {MAX_DEPTH} calls")));
    }
}
