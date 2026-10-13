// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Constant sets, as enums (ps4-abi decision-41).

use super::*;
use crate::constant_sets::Base;

/// The constant sets names/ binds, as decomp's enums (ps4-abi ABI-161): each bound set once per name it is
/// given, a type's binding under the type's own name (`clockid_t`) unless that is a spelling decomp
/// knows already (`int32_t`), a parameter's or a field's under the set's. A value decomp's 4-byte
/// enum cannot hold is left out, and stays a number, as any value the set does not name does.
#[derive(Debug, Clone)]
pub struct Enums {
    pub bindings: Vec<constant_sets::Binding>,
    /// Binding index → the enum's name.
    pub names: Vec<String>,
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
            // decision-24: a set is a type, its own name bound to it; decomp's enum is 4 bytes,
            // so a set of another base is told under its own name as a typedef of its base
            // instead ([`Told::of`]).
            let bases = constant_sets::bases(lib.names, Some(lib.measured));
            for b in constant_sets::with_own_types(lib.names) {
                let Some((set, _)) = sets.iter().find(|(s, _)| s.name == b.set) else {
                    continue;
                };
                let bits = bases
                    .get(&set.name)
                    .and_then(Base::spelling)
                    .and_then(constant_sets::base_bits);
                let own = b.target == constant_sets::Target::Type(set.name.clone());
                if own && bits.is_some_and(|b| b != 32) {
                    continue;
                }
                let name = match &b.target {
                    constant_sets::Target::Type(t) if usable_name(t, &BTreeSet::new()) => t.clone(),
                    _ => set.name.clone(),
                };
                // decomp refuses an enum two of whose names share a value (FreeBSD's O_FSYNC and
                // O_SYNC), and with it every command after: a value is told by its first name.
                let mut seen = BTreeSet::new();
                let told: Vec<&constant_sets::Member> = set
                    .members
                    .iter()
                    .filter(|m| {
                        let v = u32::try_from(m.value)
                            .ok()
                            .or_else(|| i32::try_from(m.value).ok().map(|v| v as u32));
                        v.is_some_and(|v| seen.insert(v))
                    })
                    .collect();
                let members: Vec<String> = told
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
                    let told = told.iter().map(|m| (m.name.clone(), m.value)).collect();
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

    /// The set the enum `name` is made from.
    pub fn set_of(&self, name: &str) -> Option<&str> {
        let i = self.names.iter().position(|n| n == name)?;
        Some(self.bindings[i].set.as_str())
    }

    /// The enum what `function`, returning `ty`, is given: its return's own binding (ps4-abi
    /// ABI-165), else its type's (decision-24).
    pub fn returns(&self, function: &str, ty: &str) -> Option<&str> {
        let b = constant_sets::bound_to_returns(&self.bindings, function, Some(ty))?;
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
    pub fn params(&self, function: &str, params: &[Param]) -> Vec<Param> {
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
    pub fn structure(&self, entry: &Value) -> Value {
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

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_external::constants::Family;

    struct NoFamily;

    impl Families for NoFamily {
        fn family(&self, tree: &str, _: &str, _: &str) -> Result<Family, String> {
            Err(format!("no tree {tree}"))
        }
    }

    /// ATL-27: decomp refuses an enum two of whose names share a value, as FreeBSD's O_FSYNC and
    /// O_SYNC do, so each value is told once, by its first name. The control: values of their own
    /// are each told.
    #[test]
    fn a_value_two_names_share_is_told_once() {
        let doc = serde_json::json!({
            "constants": [{"set": "oflags", "kind": "flags", "values": [
                {"value": 0, "name": "O_RDONLY"},
                {"value": 128, "name": "O_FSYNC"},
                {"value": 128, "name": "O_SYNC"},
                {"value": 512, "name": "O_CREAT"},
            ]}],
            "bindings": [{"set": "oflags", "function": "open", "param": "flags"}],
        });
        let names = doc.as_object().expect("an object");
        let measured = serde_json::json!({});
        let e = Enums::of(
            &[Library {
                measured: &measured,
                names,
            }],
            &NoFamily,
        );
        assert_eq!(
            "parse line enum oflags { O_RDONLY = 0, O_FSYNC = 128, O_CREAT = 512 };",
            e.commands["oflags"].0
        );
        assert_eq!(
            vec![
                ("O_RDONLY".to_string(), 0),
                ("O_FSYNC".into(), 128),
                ("O_CREAT".into(), 512)
            ],
            e.values["oflags"]
        );
    }
}
