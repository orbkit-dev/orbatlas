// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Constant sets, as enums (ps4-abi decision-41).

use super::*;

/// The constant sets names/ binds, as decomp's enums (ps4-abi ABI-161): each bound set once per name it is
/// given, a type's binding under the type's own name (`clockid_t`) unless that is a spelling decomp
/// knows already (`int32_t`), a parameter's or a field's under the set's. A value decomp's 4-byte
/// enum cannot hold is left out, and stays a number, as any value the set does not name does.
pub struct Enums {
    pub(super) bindings: Vec<constant_sets::Binding>,
    /// Binding index → the enum's name.
    pub(super) names: Vec<String>,
    /// Enum name → its command and what it rests on.
    pub commands: BTreeMap<String, (String, String)>,
    /// Enum name → its values as decomp is told them (ATL-23).
    pub values: BTreeMap<String, Vec<(String, i64)>>,
}

impl Enums {
    pub fn of(libraries: &[Library], families: &dyn atlas_external::constants::Families) -> Enums {
        let mut out = Enums {
            bindings: Vec::new(),
            names: Vec::new(),
            commands: BTreeMap::new(),
            values: BTreeMap::new(),
        };
        for lib in libraries {
            let sets = constant_sets::sets(lib.names, families);
            for b in constant_sets::bindings(lib.names) {
                let Some((set, _)) = sets.iter().find(|(s, _)| s.name == b.set) else {
                    continue;
                };
                let name = match &b.target {
                    constant_sets::Target::Type(t) if usable_name(t, &BTreeSet::new()) => t.clone(),
                    _ => set.name.clone(),
                };
                let members: Vec<String> = set
                    .members
                    .iter()
                    .filter_map(|m| {
                        let v = u32::try_from(m.value)
                            .ok()
                            .or_else(|| i32::try_from(m.value).ok().map(|v| v as u32))?;
                        Some(format!("{} = {v}", m.name))
                    })
                    .collect();
                if members.is_empty() || !usable_name(&name, &BTreeSet::new()) {
                    continue;
                }
                if !out.commands.contains_key(&name) {
                    let told = set
                        .members
                        .iter()
                        .filter(|m| {
                            u32::try_from(m.value).is_ok() || i32::try_from(m.value).is_ok()
                        })
                        .map(|m| (m.name.clone(), m.value))
                        .collect();
                    out.values.insert(name.clone(), told);
                }
                out.commands.entry(name.clone()).or_insert_with(|| {
                    (
                        format!("parse line enum {name} {{ {} }};", members.join(", ")),
                        format!(
                            "the set {} ({}, {}), bound to {} (decision-41)",
                            set.name,
                            set.kind,
                            set.source_words(),
                            b.target.words()
                        ),
                    )
                });
                out.bindings.push(b);
                out.names.push(name);
            }
        }
        out
    }

    /// The enum argument `position` of `function`, spelled `ty`, is given: its own binding's, else
    /// its type's.
    pub fn param(&self, function: &str, position: usize, ty: &str) -> Option<&str> {
        let b = constant_sets::bound_to_param(&self.bindings, function, position, Some(ty))?;
        let i = self.bindings.iter().position(|x| x == b)?;
        Some(self.names[i].as_str())
    }

    /// The enum the field at `offset` of `structure`, spelled `ty`, is given.
    pub fn field(&self, structure: &str, offset: u64, ty: &str) -> Option<&str> {
        let b = constant_sets::bound_to_field(&self.bindings, structure, offset, Some(ty))?;
        let i = self.bindings.iter().position(|x| x == b)?;
        Some(self.names[i].as_str())
    }

    /// The enum what `function` returns is given (ps4-abi ABI-165).
    pub fn returns(&self, function: &str) -> Option<&str> {
        let b = constant_sets::bound_to_returns(&self.bindings, function)?;
        let i = self.bindings.iter().position(|x| x == b)?;
        Some(self.names[i].as_str())
    }

    /// The enum the parameter named `param` of the libc function `function` is given (ps4-abi ABI-165).
    fn libc_param(&self, function: &str, param: &str) -> Option<&str> {
        let b = constant_sets::bound_to_libc_param(&self.bindings, function, param)?;
        let i = self.bindings.iter().position(|x| x == b)?;
        Some(self.names[i].as_str())
    }

    /// `params` with each bound one's type the enum's: by its position, by a libc page's name for
    /// it, or by its type.
    pub(super) fn params(&self, function: &str, params: &[Param]) -> Vec<Param> {
        params
            .iter()
            .enumerate()
            .map(|(i, (ty, n))| {
                let named = n.as_deref().and_then(|n| self.libc_param(function, n));
                let ty = named
                    .or_else(|| self.param(function, i, ty))
                    .map_or_else(|| ty.clone(), str::to_string);
                (ty, n.clone())
            })
            .collect()
    }

    /// A names/ structure entry with each bound field's type the enum's.
    pub(super) fn structure(&self, entry: &Value) -> Value {
        let mut e = entry.clone();
        let name = entry["structure"].as_str().unwrap_or("").to_string();
        if let Some(fields) = e["fields"].as_array_mut() {
            for f in fields {
                let (Some(offset), Some(ty)) = (f["offset"].as_u64(), f["type"].as_str()) else {
                    continue;
                };
                if let Some(n) = self.field(&name, offset, ty) {
                    f["type"] = Value::String(n.to_string());
                }
            }
        }
        e
    }
}
