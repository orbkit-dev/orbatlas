// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Structures: the image's global ones, laid out as a names/ structure is
//! ([`atlas_choices::described`]).

use super::*;
use crate::decomp::on_one_line;

/// The command that names a person's scalar global at its address (ps4-abi decision-38, ABI-136.9),
/// or why decomp is not told it. An instance of a structure is [`instance_command`]'s.
pub fn global_commands(
    global: &atlas_choices::annotations::Global,
    facts: &Facts,
) -> Result<Vec<String>, String> {
    global_commands_among(global, facts, &BTreeSet::new())
}

/// [`global_commands`], `sent` naming the image's own structures decomp is told before it (as
/// [`told_names`] names them): a pointer to one is told a pointer to it (owner, 2026-10-16).
pub fn global_commands_among(
    global: &atlas_choices::annotations::Global,
    facts: &Facts,
    sent: &BTreeSet<String>,
) -> Result<Vec<String>, String> {
    let (mut structs, aligns, _) = sized(facts);
    structs.extend(sent.iter().cloned());
    if !usable_name(&global.name, &structs) {
        return Err(format!(
            "{} is no name decomp can give a symbol",
            global.name
        ));
    }
    if !global.scalar {
        return Err(format!(
            "{}: an instance of {} is laid by its structure, told once",
            global.name, global.structure
        ));
    }
    let refused = match scalar_commands(global, &structs, &aligns) {
        Ok(commands) => return Ok(commands),
        Err(why) => why,
    };
    // ATL-48: a type decomp is told by a header (`pthread_once_t`, a structure), of the scalar's
    // size.
    let Some(ty) = global.ty.as_deref().map(str::trim) else {
        return Err(refused);
    };
    match facts.described.get(ty).map(|d| &d.shape) {
        None | Some(Shape::Opaque { .. }) => return Err(refused),
        Some(_) => {}
    }
    let size = atlas_choices::described::card(ty, |n| {
        Ok(facts
            .described
            .get(n)
            .cloned()
            .or_else(|| atlas_choices::described::core(n)))
    })?
    .size;
    match size {
        Some(n) if n == global.size => {
            // Told before the scalar, as the caller's commands tell it later (which then do
            // not tell it again).
            let mut out: Vec<String> = facts
                .commands
                .iter()
                .filter(|c| {
                    c.starts_with(&format!("parse line struct {ty} "))
                        || c.starts_with(&format!("parse line union {ty} "))
                        || (c.starts_with("parse line typedef ") && c.ends_with(&format!(" {ty};")))
                })
                .cloned()
                .collect();
            out.push(format!(
                "map addr r{:#x} {}",
                global.at,
                declare(ty, Some(&global.name))
            ));
            Ok(out)
        }
        Some(n) => Err(format!(
            "{}: {ty} is {n} bytes in decomp, and the scalar {} (decision-38)",
            global.name, global.size
        )),
        None => Err(refused),
    }
}

/// A person's scalar global as decomp is told it ([`global_commands`]), and what is said of it: a
/// type decomp is not told (a structure not defined, a name no header gives, a size that is not the
/// variable's) leaves it named all the same (owner, 2026-10-16), told a word of its size, the note
/// saying which type is not applied and why. Refused only where no word of its size names it.
pub fn told_scalar(
    global: &atlas_choices::annotations::Global,
    facts: &Facts,
    sent: &BTreeSet<String>,
) -> Result<(Vec<String>, Option<String>), String> {
    let why = match global_commands_among(global, facts, sent) {
        Ok(commands) => return Ok((commands, None)),
        Err(why) => why,
    };
    let Some(ty) = global.ty.as_deref().filter(|_| global.scalar) else {
        return Err(why);
    };
    let word =
        atlas_choices::annotations::Global::scalar(&global.name, global.at, global.size, None);
    let commands = global_commands(&word, facts).map_err(|_| why.clone())?;
    Ok((
        commands,
        Some(format!(
            "not applied: the type of {}: {}: {why}; decomp is told {} as xunknown{}, a word of \
             its {} bytes, so the C names it",
            global.name,
            on_one_line(ty),
            global.name,
            global.size,
            global.size
        )),
    ))
}

/// The name decomp is told each image structure of annotations/ by (ATL-40): its own, or
/// `<name>_t` where a global of the file is named as the structure is (today's inline form,
/// migrated, names the variable as its type): decomp keeps types and symbols in one namespace,
/// and reads a symbol named as a type as the type.
pub fn told_names(a: &atlas_choices::annotations::Annotations) -> BTreeMap<String, String> {
    let taken: BTreeSet<&str> = a
        .globals
        .iter()
        .map(|g| g.name.as_str())
        .chain(a.structures.iter().map(|s| s.name.as_str()))
        .collect();
    a.structures
        .iter()
        .map(|s| {
            let mut told = s.name.clone();
            if a.globals.iter().any(|g| g.name == s.name) {
                told = format!("{}_t", s.name);
                while taken.contains(told.as_str()) {
                    told.push_str("_t");
                }
            }
            (s.name.clone(), told)
        })
        .collect()
}

/// A type as annotations/ spells it with each image structure's name as decomp is told it
/// ([`told_names`]): `struct TinyState *` as `struct TinyState_t *`.
pub fn told_spelling(spelling: &str, told: &BTreeMap<String, String>) -> String {
    let names: Vec<(&str, &str)> = told.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    atlas_choices::constant_sets::respell_many(spelling, &names)
}

/// The structure's fields with their types as decomp is told them.
fn told_fields(
    s: &atlas_choices::annotations::ImageStructure,
    told: &BTreeMap<String, String>,
) -> Vec<Value> {
    s.fields
        .iter()
        .map(|f| {
            let mut v = serde_json::json!({"offset": f.offset, "size": f.size, "name": f.name});
            if let Some(t) = &f.ty {
                v["type"] = Value::from(told_spelling(t, told));
            }
            v
        })
        .collect()
}

/// `map addr` of a person's instance of a structure of annotations/ at its address (ATL-40),
/// under its own name, of the structure as decomp is told it (`told`, [`told_names`]), an array of
/// its count where it has one; so decomp prints an access to it as `<name>.<field>`. Or why it is
/// not sent: its structure was not, or its name is none decomp can give a symbol.
pub fn instance_command(
    global: &atlas_choices::annotations::Global,
    told: &BTreeMap<String, String>,
    sent: &BTreeSet<String>,
) -> Result<String, String> {
    let ty = told
        .get(&global.structure)
        .filter(|t| sent.contains(*t))
        .ok_or_else(|| format!("its structure {} was not sent", global.structure))?;
    if !usable_name(&global.name, sent) {
        return Err(format!(
            "{} is no name decomp can give a symbol",
            global.name
        ));
    }
    let count = if global.count > 1 {
        format!("[{}]", global.count)
    } else {
        String::new()
    };
    Ok(format!(
        "map addr r{:#x} {ty} {}{count}",
        global.at, global.name
    ))
}

/// The size an image structure is told decomp at: its own; for one with no size yet (a structure a
/// global points to, owner 2026-10-16), as far as its fields reach rounded up to 8 bytes, which no
/// alignment of its fields rounds further (none with no field: nothing is told of it).
pub fn told_size(s: &atlas_choices::annotations::ImageStructure) -> Option<u64> {
    match (s.sized, s.size) {
        (true, n) => Some(n),
        (false, 0) => None,
        (false, n) => Some(n.div_ceil(8) * 8),
    }
}

/// The command that gives decomp an image structure of annotations/ (ps4-abi ABI-166, ATL-40): a type
/// of the image, laid out as a names/ structure is ([`layout_line`]), at no address, under the
/// name `told` gives it ([`told_names`]). Or why it is not sent.
pub fn image_structure_command(
    s: &atlas_choices::annotations::ImageStructure,
    told: &BTreeMap<String, String>,
    facts: &Facts,
) -> Result<String, String> {
    let (structs, aligns, sizes) = sized(facts);
    let name = told.get(&s.name).unwrap_or(&s.name);
    if !usable_name(name, &structs) {
        return Err(format!("{} is no name decomp can give a type", s.name));
    }
    let fields = told_fields(s, told);
    let refs: Vec<&Value> = fields.iter().collect();
    if s.union {
        atlas_choices::described::union_of(name, &refs, told_size(s), &structs, &aligns, &sizes)
            .map(|(line, _, _, _)| line)
    } else {
        layout_line(name, &refs, told_size(s), &structs, &aligns, &sizes).map(|(line, _, _)| line)
    }
}

/// An image structure of annotations/ as decomp is told it ([`image_structure_command`]), what it
/// is and `from` where it comes from (ATL-23); `None` where it is not sent. Described once, however
/// many globals are instances of it (ATL-40).
pub fn image_structure_described(
    s: &atlas_choices::annotations::ImageStructure,
    told: &BTreeMap<String, String>,
    facts: &Facts,
    from: &str,
) -> Option<Described> {
    let (structs, aligns, sizes) = sized(facts);
    let name = told.get(&s.name).unwrap_or(&s.name);
    if !usable_name(name, &structs) {
        return None;
    }
    let fields = told_fields(s, told);
    let refs: Vec<&Value> = fields.iter().collect();
    let (_, _, size, members) = if s.union {
        atlas_choices::described::union_of(name, &refs, told_size(s), &structs, &aligns, &sizes)
            .ok()?
    } else {
        layout_of(name, &refs, told_size(s), &structs, &aligns, &sizes).ok()?
    };
    Some(Described {
        name: name.clone(),
        shape: if s.union {
            Shape::Union { size, members }
        } else {
            Shape::Structure { size, members }
        },
        from: from.to_string(),
        source: Source::Annotations,
    })
}

/// A typed global (ps4-abi ABI-136.9): `map addr` of inline storage, keeping an array's
/// element type and count. An untyped scalar uses `xunknownN` of its size.
/// A type whose size decomp gives must occupy the global's full range.
pub(super) fn scalar_commands(
    global: &atlas_choices::annotations::Global,
    structs: &BTreeSet<String>,
    aligns: &BTreeMap<String, u64>,
) -> Result<Vec<String>, String> {
    let name = &global.name;
    let (ty, count) = match &global.ty {
        Some(t) => local_type(t, structs)?,
        None => match global.size {
            1 | 2 | 4 | 8 => (format!("xunknown{}", global.size), None),
            n => {
                return Err(format!(
                    "{name}: a scalar of {n} bytes with no type: decomp has a word only for 1, 2, \
                     4 or 8 bytes of no known type"
                ))
            }
        },
    };
    if let Some((unit, _)) = align_of(&ty, aligns).filter(|(u, _)| *u > 0) {
        let size = unit
            .checked_mul(count.unwrap_or(1))
            .ok_or_else(|| format!("{name}: array storage size overflows"))?;
        if size != global.size {
            return Err(match count {
                Some(n) => format!(
                    "{name}: {ty}[{n}] is {size} bytes in decomp, and the global {} (decision-38)",
                    global.size
                ),
                None => format!(
                    "{name}: {ty} is {unit} bytes in decomp, and the scalar {} (decision-38)",
                    global.size
                ),
            });
        }
    }
    let bounds = count.map(|n| format!("[{n}]")).unwrap_or_default();
    Ok(vec![format!(
        "map addr r{:#x} {}{bounds}",
        global.at,
        declare(&ty, Some(name))
    )])
}

pub(super) fn sized(facts: &Facts) -> Sized {
    (
        facts
            .sized
            .keys()
            .cloned()
            .chain(facts.opaque.iter().map(|n| incomplete(n)))
            .collect(),
        facts
            .sized
            .iter()
            .map(|(n, (a, _))| (n.clone(), *a))
            .collect(),
        facts
            .sized
            .iter()
            .map(|(n, (_, s))| (n.clone(), *s))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_choices::annotations::{Annotations, Global, GlobalField, ImageStructure};

    #[test]
    fn array_globals_keep_storage_with_scalar_size_and_overflow_controls() {
        for (ty, size, expected) in [
            ("uint32_t [2]", 8, "uint32_t words[2]"),
            ("uint8_t [152]", 152, "uint8_t words[152]"),
            ("uint32_t [2][3]", 24, "uint32_t words[6]"),
            ("uint32_t", 4, "uint32_t words"),
            ("uint32_t *", 8, "uint32_t *words"),
        ] {
            let mut global = Global::scalar("words", 0x1000, size, Some(ty.into()));
            assert_eq!(
                global_commands(&global, &Facts::default()).unwrap(),
                vec![format!("map addr r0x1000 {expected}")]
            );
            global.size += 1;
            assert!(global_commands(&global, &Facts::default()).is_err());
        }
        let global = Global::scalar("words", 0x1000, 8, Some(format!("uint32_t [{}]", u64::MAX)));
        assert!(global_commands(&global, &Facts::default()).is_err());
    }

    fn instance(name: &str, at: u64, count: u64) -> Global {
        Global {
            name: name.into(),
            structure: "MibCache".into(),
            at,
            size: 0x38 * count,
            fields: vec![GlobalField {
                offset: 0,
                size: 8,
                name: "name".into(),
                ty: None,
            }],
            scalar: false,
            ty: None,
            count,
        }
    }

    /// ATL-40: a structure is told to decomp once, under its own name, and each instance as a
    /// symbol of it at its address, an array with its count. The controls: a structure a global is
    /// named as too is told as `<name>_t` (decomp reads a symbol named as a type as the type), a
    /// local's spelling of it follows, and an instance of a structure not sent is not sent.
    #[test]
    fn a_structure_is_told_once_and_each_instance_as_a_symbol_of_it() {
        let mut a = Annotations {
            structures: vec![ImageStructure {
                id: format!("str_{}", "a".repeat(64)),
                union: false,
                name: "MibCache".into(),
                size: 0x38,
                sized: true,
                fields: Vec::new(),
            }],
            globals: vec![
                instance("trcmem_total", 0x58040, 1),
                instance("caches", 0x58078, 2),
            ],
            ..Annotations::default()
        };
        let told = told_names(&a);
        assert_eq!(Some(&"MibCache".to_string()), told.get("MibCache"));
        let sent: BTreeSet<String> = ["MibCache".to_string()].into();
        assert_eq!(
            Ok("map addr r0x58040 MibCache trcmem_total".to_string()),
            instance_command(&a.globals[0], &told, &sent)
        );
        assert_eq!(
            Ok("map addr r0x58078 MibCache caches[2]".to_string()),
            instance_command(&a.globals[1], &told, &sent)
        );
        // Today's inline form, migrated: the variable is named as its structure.
        a.globals[0].name = "MibCache".into();
        let told = told_names(&a);
        assert_eq!(Some(&"MibCache_t".to_string()), told.get("MibCache"));
        assert_eq!(
            "struct MibCache_t *",
            told_spelling("struct MibCache *", &told)
        );
        assert_eq!("uint8_t [4]", told_spelling("uint8_t [4]", &told));
        // atl-107.71: inside a signature too, where no space stands before the name.
        assert_eq!(
            "MibCache_t *(*)(MibCache_t *, int)",
            told_spelling("MibCache *(*)(MibCache *, int)", &told)
        );
        let sent: BTreeSet<String> = ["MibCache_t".to_string()].into();
        assert_eq!(
            Ok("map addr r0x58040 MibCache_t MibCache".to_string()),
            instance_command(&a.globals[0], &told, &sent)
        );
        // Not sent: no symbol.
        assert!(instance_command(&a.globals[0], &told, &BTreeSet::new()).is_err());
    }

    /// ATL-48: a scalar typed by a structure a header tells decomp (`pthread_once_t`, which a
    /// prototype's parameter names) is told that type, its definition first, at the type's size.
    /// The controls: a scalar of another size is refused, and a type decomp is not told keeps the
    /// refusal it had.
    #[test]
    fn a_scalar_takes_a_type_a_header_tells_decomp() {
        use crate::ghidra_facts::{Described, Member};
        let line = "parse line struct pthread_once_t { int32_t state; uint1 field_0x4[4]; void \
                    *mutex; };";
        let mut facts = Facts {
            commands: vec!["parse line typedef int4 clockid_t;".into(), line.into()],
            ..Facts::default()
        };
        facts.described.insert(
            "pthread_once_t".into(),
            Described {
                name: "pthread_once_t".into(),
                shape: Shape::Structure {
                    size: 16,
                    members: vec![Member {
                        name: "state".into(),
                        offset: 0,
                        size: 4,
                        ty: "int32_t".into(),
                        spelled: None,
                    }],
                },
                from: "a header".into(),
                source: atlas_choices::described::Source::Annotations,
            },
        );
        let once = |size, ty: &str| {
            atlas_choices::annotations::Global::scalar("once", 0x61568, size, Some(ty.into()))
        };
        assert_eq!(
            Ok(vec![
                line.to_string(),
                "map addr r0x61568 pthread_once_t once".to_string()
            ]),
            global_commands(&once(16, "pthread_once_t"), &facts)
        );
        let refused = global_commands(&once(8, "pthread_once_t"), &facts).expect_err("8 bytes");
        assert!(refused.contains("16 bytes"), "{refused}");
        let unknown = global_commands(&once(16, "sem_t"), &facts).expect_err("not told");
        assert!(unknown.contains("only a header can give"), "{unknown}");
    }

    /// A global the code loads and dereferences, typed a pointer to a structure (owner,
    /// 2026-10-15): decomp is told a pointer to it where the structure is sent, and `void *` where
    /// it is not defined yet, so the C reads through it either way. The control: the structure's
    /// name with no `*` is no pointer, and decomp is told nothing of it.
    #[test]
    fn a_scalar_typed_a_pointer_to_a_structure_is_told_a_pointer() {
        let pointer = |ty: &str| {
            atlas_choices::annotations::Global::scalar("g_handle", 0x10068, 8, Some(ty.into()))
        };
        let mut facts = Facts::default();
        assert_eq!(
            Ok(vec!["map addr r0x10068 void *g_handle".to_string()]),
            global_commands(&pointer("struct Impl *"), &facts)
        );
        facts.sized.insert("Impl".into(), (8, 0xe0));
        assert_eq!(
            Ok(vec!["map addr r0x10068 Impl *g_handle".to_string()]),
            global_commands(&pointer("struct Impl *"), &facts)
        );
        let control = global_commands(&pointer("ImplState"), &facts).expect_err("no pointer");
        assert!(control.contains("only a header can give"), "{control}");
    }

    /// A global named by a person reaches decomp with its name whatever its type (owner,
    /// 2026-10-16): a type decomp is not told (a structure removed, a name no header gives) leaves
    /// it told a word of its size, said in a note that names the type and why. The controls: a
    /// type decomp knows is told as that type with no note, a pointer to a structure not defined
    /// yet still as `void *`, and a size no word has is still refused.
    #[test]
    fn a_scalar_of_a_type_decomp_is_not_told_keeps_its_name() {
        let typed = |size, ty: &str| {
            atlas_choices::annotations::Global::scalar("g_context", 0xc070, size, Some(ty.into()))
        };
        let facts = Facts::default();
        let (commands, note) = told_scalar(&typed(8, "SceTinyContext"), &facts, &BTreeSet::new())
            .expect("named all the same");
        assert_eq!(
            vec!["map addr r0xc070 xunknown8 g_context".to_string()],
            commands
        );
        let note = note.expect("said");
        assert!(
            note.starts_with("not applied: the type of g_context: SceTinyContext: ")
                && note.contains("only a header can give")
                && note.contains("xunknown8, a word of its 8 bytes"),
            "{note}"
        );
        // atl-107.75: the note is one line, whatever the type is.
        let (_, note) = told_scalar(&typed(8, "Sce\nTiny"), &facts, &BTreeSet::new())
            .expect("named all the same");
        let note = note.expect("said");
        assert!(
            !note.contains(char::is_control) && note.contains("g_context: Sce Tiny: "),
            "{note:?}"
        );
        // Controls.
        assert_eq!(
            Ok((
                vec!["map addr r0xc070 uint32_t g_context".to_string()],
                None
            )),
            told_scalar(&typed(4, "uint32_t"), &facts, &BTreeSet::new())
        );
        assert_eq!(
            Ok((vec!["map addr r0xc070 void *g_context".to_string()], None)),
            told_scalar(
                &typed(8, "struct SceTinyContext *"),
                &facts,
                &BTreeSet::new()
            )
        );
        let refused = told_scalar(&typed(12, "SceTinyContext"), &facts, &BTreeSet::new())
            .expect_err("no word");
        assert!(refused.contains("only a header can give"), "{refused}");
    }

    /// A structure a global points to, with no size yet (owner, 2026-10-16), is told decomp as far
    /// as its fields reach rounded up to 8 bytes, and a pointer to it as a pointer to it. The
    /// controls: with no field nothing is told of it (and the pointer stays `void *`), and a
    /// structure with its size is told at that size.
    #[test]
    fn a_structure_with_no_size_is_told_as_far_as_its_fields_reach() {
        let s = |sized: bool, size: u64, fields: Vec<GlobalField>| ImageStructure {
            id: format!("str_{}", "a".repeat(64)),
            union: false,
            name: "SceTinyContext".into(),
            size,
            sized,
            fields,
        };
        let field = GlobalField {
            offset: 0xd8,
            size: 1,
            name: "text_mode".into(),
            ty: None,
        };
        assert_eq!(Some(0xe0), told_size(&s(false, 0xd9, vec![field.clone()])));
        assert_eq!(
            None,
            told_size(&s(false, 0, Vec::new())),
            "control: nothing"
        );
        assert_eq!(
            Some(0xd9),
            told_size(&s(true, 0xd9, vec![field])),
            "control: its own"
        );
        let pointer = atlas_choices::annotations::Global::scalar(
            "g_context",
            0xc070,
            8,
            Some("struct SceTinyContext *".into()),
        );
        let sent: BTreeSet<String> = ["SceTinyContext".to_string()].into();
        assert_eq!(
            Ok((
                vec!["map addr r0xc070 SceTinyContext *g_context".to_string()],
                None
            )),
            told_scalar(&pointer, &Facts::default(), &sent)
        );
        assert_eq!(
            Ok((vec!["map addr r0xc070 void *g_context".to_string()], None)),
            told_scalar(&pointer, &Facts::default(), &BTreeSet::new()),
            "control: not sent"
        );
    }
}

#[cfg(test)]
mod union_tests {
    use super::*;

    /// All alternatives reach decomp; the same overlapping fields are refused as a structure.
    #[test]
    fn annotation_unions_are_told_as_unions_and_described_with_all_members() {
        let doc = serde_json::json!({"structures": [{"id":"str_11009358995380489fb809bbfaeddf0fb6a495d3d1739d817d6b8c14bc6ade4b", "name": "Scratch", "kind": "union", "fields": [
            {"offset": 0, "size": 8, "name": "count", "type": "size_t"},
            {"offset": 0, "size": 32, "name": "path", "type": "char [32]"},
            {"offset": 0, "size": 8, "name": "size", "type": "uint64_t"}
        ]}]});
        let a = atlas_choices::annotations::Annotations::of(doc.as_object().unwrap());
        let mut s = a.structures[0].clone();
        let told = told_names(&a);
        let facts = Facts::default();
        let line = image_structure_command(&s, &told, &facts).unwrap();
        assert!(line.starts_with("parse line union Scratch {"), "{line}");
        for name in ["count", "path[32]", "size"] {
            assert!(line.contains(name), "{line}");
        }
        let described =
            image_structure_described(&s, &told, &facts, "annotations/synthetic").unwrap();
        assert!(
            matches!(described.shape, Shape::Union { size: 32, members } if members.len() == 3 && members.iter().all(|m| m.offset == 0))
        );
        s.union = false;
        assert!(image_structure_command(&s, &told, &facts)
            .unwrap_err()
            .contains("overlap"));
        s.union = true;
        let mut unaligned = s.clone();
        unaligned.size = 31;
        unaligned.fields[1].size = 31;
        unaligned.fields[1].ty = Some("char [31]".into());
        assert!(image_structure_command(&unaligned, &told, &facts).is_err());
        let mut duplicate = s.clone();
        duplicate.fields[1].name = "count".into();
        assert!(image_structure_command(&duplicate, &told, &facts).is_err());
        let mut empty = s.clone();
        empty.fields.clear();
        empty.size = 0;
        assert!(image_structure_command(&empty, &told, &facts).is_err());
        s.fields[1].offset = 1;
        assert!(image_structure_command(&s, &told, &facts).is_err());
    }
}
