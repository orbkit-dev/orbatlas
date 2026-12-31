// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Constant sets, as enums (ps4-abi decision-41).

use super::*;

/// ATL-90: what begins a command that gives decomp a type its C parser cannot: the rest is the
/// type's `<type>` element, which atlas-decomp puts in the saved state the image is loaded from. To
/// decomp itself the command is a comment.
pub const TYPE_COMMAND: &str = "# type ";

/// The constant sets names/ binds, as decomp's enums (ps4-abi ABI-161): each bound set once per name it is
/// given, a type's binding under the type's own name (`clockid_t`) unless that is a spelling decomp
/// knows already (`int32_t`), a parameter's or a field's under the set's. ATL-90: each enum is of
/// its set's base's size and sign (decision-24), a set of no base an `int`'s, 4 bytes and
/// signed; a value its size cannot hold is left out, and stays a number, as any value the set
/// does not name does.
#[derive(Debug, Clone, Default)]
pub struct Enums {
    pub bindings: Vec<constant_sets::Binding>,
    /// Binding index → the enum's name.
    pub names: Vec<String>,
    /// Enum name → its command and what it rests on.
    pub commands: BTreeMap<String, (String, String)>,
    /// Enum name → its values as decomp is told them (ATL-23).
    pub values: BTreeMap<String, Vec<(String, i64)>>,
    /// Enum name → every name of those values, a value's second names after its first: what the
    /// pages list.
    pub listed: BTreeMap<String, Vec<(String, i64)>>,
    /// Enum name → its size in bytes (ATL-90).
    pub sizes: BTreeMap<String, u64>,
    /// The enums of a set of flags, whose values decomp may print as an OR of names; any other
    /// enum's value reads by one name or as its number (ATL-90).
    pub flags: BTreeSet<String>,
}

/// The size in bytes and the sign of the enum of a set of `base` (decision-24): the base's, else
/// an `int`'s.
pub fn enum_width(base: Option<&str>) -> (u64, bool) {
    match base.and_then(|b| constant_sets::base_bits(b).map(|bits| (b, bits))) {
        Some((b, bits)) => (bits / 8, !b.starts_with('u')),
        None => (4, true),
    }
}

/// The `<type>` element of the enum `name`, of `size` bytes and `signed`, with `members`; its id
/// a hash of its name, as decomp's own `parse line enum` gives one.
fn type_element(name: &str, size: u64, signed: bool, members: &[(String, i64)]) -> String {
    let mut id: u64 = 0xcbf2_9ce4_8422_2325;
    for b in name.bytes() {
        id = (id ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    // decomp's ids of named types keep the top bit clear.
    id &= 0x7fff_ffff_ffff_ffff;
    let meta = if signed { "enum_int" } else { "enum_uint" };
    let mut out =
        format!("<type name=\"{name}\" size=\"{size}\" metatype=\"{meta}\" id=\"{id:#x}\">");
    for (m, v) in members {
        out.push_str(&format!("<val name=\"{m}\" value=\"{v}\"/>"));
    }
    out.push_str("</type>");
    out
}

impl Enums {
    pub fn of(libraries: &[Library], families: &dyn atlas_external::constants::Families) -> Enums {
        let mut out = Enums::default();
        for lib in libraries {
            let sets = constant_sets::sets(lib.names, families);
            // decision-24: a set is a type, its own name bound to it, of its base's size.
            let bases = constant_sets::bases(lib.names);
            for b in constant_sets::with_own_types(lib.names) {
                let Some((set, _)) = sets.iter().find(|(s, _)| s.name == b.set) else {
                    continue;
                };
                let (size, signed) = enum_width(bases.get(&set.name).map(String::as_str));
                let integer = constant_sets::Integer {
                    bits: size as u32 * 8,
                    signed,
                };
                let name = match &b.target {
                    constant_sets::Target::Type(t) if usable_name(t, &BTreeSet::new()) => t.clone(),
                    _ => set.name.clone(),
                };
                // A value is told once, by its first name: decomp's enum names each value once.
                let mut seen = BTreeSet::new();
                let told: Vec<(String, i64)> = set
                    .members
                    .iter()
                    .filter_map(|m| {
                        let v = integer.held(m.value)?;
                        seen.insert(v).then(|| (m.name.clone(), v))
                    })
                    .filter(|(n, _)| crate::names::is_c_identifier(n))
                    .collect();
                if told.is_empty() || !usable_name(&name, &BTreeSet::new()) {
                    continue;
                }
                if !out.commands.contains_key(&name) {
                    let values = set
                        .members
                        .iter()
                        .filter(|m| told.iter().any(|(n, _)| *n == m.name))
                        .map(|m| (m.name.clone(), m.value))
                        .collect();
                    out.values.insert(name.clone(), values);
                    let named = told.iter().flat_map(|(_, v)| {
                        set.members
                            .iter()
                            .filter(|m| integer.held(m.value) == Some(*v))
                            .map(|m| (m.name.clone(), m.value))
                    });
                    out.listed.insert(name.clone(), named.collect());
                    out.sizes.insert(name.clone(), size);
                    if set.kind == "flags" {
                        out.flags.insert(name.clone());
                    }
                }
                out.commands.entry(name.clone()).or_insert_with(|| {
                    (
                        format!("{TYPE_COMMAND}{}", type_element(&name, size, signed, &told)),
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

    /// Whether the enum `name` is as wide as `spelling`, a C type (ATL-90): what a return of
    /// that type may be given it as.
    pub fn fits(&self, name: &str, spelling: &str) -> bool {
        let bytes = atlas_shared::types::type_size(spelling, &BTreeMap::new());
        bytes.is_some() && self.sizes.get(name).copied() == bytes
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
    /// are each told. The pages list every name (atl-107.98), a second one after its first.
    #[test]
    fn a_value_two_names_share_is_told_once() {
        let doc = serde_json::json!({
            "constants": [{"set": "oflags", "kind": "flags", "values": [
                {"value": 0, "name": "O_RDONLY"},
                {"value": 128, "name": "O_FSYNC"},
                {"value": 512, "name": "O_CREAT"},
                {"value": 128, "name": "O_SYNC"},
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
        let command = &e.commands["oflags"].0;
        assert!(
            command.starts_with(
                "# type <type name=\"oflags\" size=\"4\" metatype=\"enum_int\" id=\"0x"
            ) && command.ends_with(
                "<val name=\"O_RDONLY\" value=\"0\"/><val name=\"O_FSYNC\" value=\"128\"/>\
                     <val name=\"O_CREAT\" value=\"512\"/></type>"
            ),
            "{command}"
        );
        assert_eq!(
            vec![
                ("O_RDONLY".to_string(), 0),
                ("O_FSYNC".into(), 128),
                ("O_CREAT".into(), 512)
            ],
            e.values["oflags"]
        );
        let listed: Vec<&str> = e.listed["oflags"].iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(["O_RDONLY", "O_FSYNC", "O_SYNC", "O_CREAT"], listed[..]);
    }

    /// ATL-90: a set is told as an enum of its base's size and sign (decision-24): a `uint16_t`
    /// set an unsigned enum of 2 bytes, a value of it 2 bytes cannot hold left out, a flags set
    /// kept apart from an enum. The control: a set of no base is an `int`'s, 4 bytes and signed.
    #[test]
    fn a_set_is_an_enum_of_its_bases_size() {
        let doc = serde_json::json!({
            "constants": [
                {"set": "SceTinyMode", "kind": "enum", "base": "uint16_t", "values": [
                    {"value": 1, "name": "SCE_TINY_MODE_ONE"},
                    {"value": 0x10000, "name": "SCE_TINY_MODE_TOO_WIDE"},
                ]},
                {"set": "SceTinyFlags", "kind": "flags", "base": "int64_t", "values": [
                    {"value": 1, "name": "SCE_TINY_FLAG_A"},
                ]},
                {"set": "tiny_any", "kind": "enum", "values": [
                    {"value": -1, "name": "TINY_ANY_NONE"},
                ]},
            ],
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
        let mode = &e.commands["SceTinyMode"].0;
        assert!(mode.contains("size=\"2\" metatype=\"enum_uint\""), "{mode}");
        assert!(
            mode.contains("SCE_TINY_MODE_ONE") && !mode.contains("TOO_WIDE"),
            "{mode}"
        );
        assert_eq!(Some(&2), e.sizes.get("SceTinyMode"));
        let flags = &e.commands["SceTinyFlags"].0;
        assert!(
            flags.contains("size=\"8\" metatype=\"enum_int\""),
            "{flags}"
        );
        assert!(e.flags.contains("SceTinyFlags") && !e.flags.contains("SceTinyMode"));
        let any = &e.commands["tiny_any"].0;
        assert!(any.contains("size=\"4\" metatype=\"enum_int\""), "{any}");
        assert!(any.contains("value=\"-1\""), "{any}");
        assert!(e.fits("SceTinyMode", "uint16_t") && !e.fits("SceTinyMode", "int32_t"));
    }
}
