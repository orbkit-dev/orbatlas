//! Which edits of a batch write the same choice, and which types they give. The last one listed holds, so while an earlier
//! one waits for the batch's other edits, the later ones of its choice wait with it.
use super::types::{names_any, words};
use atlas_api::{Edit, Storage, StructureChange};
use std::collections::BTreeSet;

/// Something an edit writes. Where the edit alone does not say how far it reaches, it is given
/// more than it may write: the two edits then keep their listed order, which is always allowed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Thing<'a> {
    Reason(&'a str),
    /// The storage of a local, whatever kind of edit names it.
    Storage(&'a Storage),
    /// A function's name: a public one, or that of the address.
    Name(Option<u64>),
    /// A part of what names/ says of the function, `None` for any of them.
    Entry(Option<Part>),
    /// A measured layout's structure. Its edits count its fields, so each rests on those before.
    Layout(&'a str),
    /// The image's data over `[from, to)`.
    Data(u64, u64),
    Object(&'a str, Option<&'a str>),
    /// That the image has a structure of this name. Not what is in it: a change of a structure
    /// may be listed before the edit that makes it.
    Declared(&'a str),
    /// What is in a structure of the image, `None` where the edit does not name it.
    Structure(Option<&'a str>),
    Constants(&'a str),
    /// A type it gives. Two edits that give one type write two things; an edit that renames or
    /// deletes a structure of the type is ordered by [`holds`].
    Type(&'a str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    ParamName(usize),
    ParamType(usize),
    ParamDoc(usize),
    Returns,
    Doc,
    ReturnsDoc,
    Errors,
    Arity,
    /// The FreeBSD page, and apart from it what is carried of it, which needs the page.
    Page,
    Carried,
    SeeAlso,
    Ready,
    Note,
}

/// `part`, or the whole entry where the edit's source is written on other parts too.
fn entry(part: Part, also: &[String]) -> Vec<Thing<'static>> {
    vec![Thing::Entry(also.is_empty().then_some(part))]
}

impl Thing<'_> {
    fn meets(&self, other: &Thing) -> bool {
        match (self, other) {
            (Thing::Data(a, b), Thing::Data(c, d)) => a < d && c < b,
            (Thing::Entry(None), Thing::Entry(_))
            | (Thing::Entry(_), Thing::Entry(None))
            | (Thing::Structure(None), Thing::Structure(_))
            | (Thing::Structure(_), Thing::Structure(None)) => true,
            (Thing::Type(_), _) | (_, Thing::Type(_)) => false,
            (a, b) => a == b,
        }
    }
}

pub(super) fn same(a: &Edit, b: &Edit) -> bool {
    let others = things(b);
    things(a).iter().any(|a| others.iter().any(|b| a.meets(b)))
}

/// The structures an edit takes the names of away, and those it gives instead.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Renames {
    pub(super) gone: BTreeSet<String>,
    pub(super) made: BTreeSet<String>,
}

/// What the edit itself says it renames. A name given to a measured layout, or to a global that is
/// laid out, renames the structure that is there, which only the choices say.
pub(super) fn renames(edit: &Edit) -> Renames {
    let one = |name: &str| {
        words(name)
            .filter(|w| *w != "struct")
            .map(Into::into)
            .collect()
    };
    match edit {
        Edit::Restructure {
            structure,
            change: StructureChange::Rename { name, .. },
            ..
        } => Renames {
            gone: one(structure),
            made: one(name),
        },
        Edit::Restructure {
            structure,
            change: StructureChange::Delete { .. },
            ..
        } => Renames {
            gone: one(structure),
            made: BTreeSet::new(),
        },
        _ => Renames::default(),
    }
}

/// Whether a type `edit` gives names one of `structures`.
pub(super) fn types_name(edit: &Edit, structures: &BTreeSet<String>) -> bool {
    !structures.is_empty()
        && things(edit)
            .iter()
            .any(|thing| matches!(thing, Thing::Type(ty) if names_any(ty, structures)))
}

pub(super) fn gives_a_type(edit: &Edit) -> bool {
    things(edit).iter().any(|t| matches!(t, Thing::Type(_)))
}

/// Whether `later`, listed after `first`, has to wait for it: they write one choice, or one gives a
/// type that names a structure the other renames or deletes. A type `first` gives is respelled by a
/// rename and holds a delete back; one `later` gives names what there is after the rename.
pub(super) fn holds(first: (&Edit, &Renames), later: (&Edit, &Renames)) -> bool {
    same(first.0, later.0)
        || types_name(first.0, &later.1.gone)
        || types_name(later.0, &first.1.gone)
        || types_name(later.0, &first.1.made)
}

fn data(at: u64, size: u64) -> Thing<'static> {
    Thing::Data(at, at.saturating_add(size.max(1)))
}

/// `found`, and the type where the edit's text is one.
fn typed<'a>(mut found: Vec<Thing<'a>>, part: atlas_api::Part, text: &'a str) -> Vec<Thing<'a>> {
    if part == atlas_api::Part::Type {
        found.push(Thing::Type(text));
    }
    found
}

/// Exhaustive on purpose: a new kind of edit has to say here what it writes, its type among it.
fn things(edit: &Edit) -> Vec<Thing<'_>> {
    match edit {
        Edit::Batch { edits } => edits.iter().flat_map(things).collect(),
        Edit::ReadingOpen { item, .. } => vec![Thing::Reason(item)],
        Edit::Local(local) => vec![Thing::Storage(&local.local.storage), Thing::Type(&local.ty)],
        Edit::Value { storage, .. } => vec![Thing::Storage(storage)],
        Edit::SplitLocal { parts, .. } => {
            let types = parts.iter().filter_map(|p| p.ty.as_deref());
            let storages = parts.iter().map(|p| Thing::Storage(&p.storage));
            storages.chain(types.map(Thing::Type)).collect()
        }
        Edit::FunctionName { .. } => vec![Thing::Name(None)],
        Edit::Label {
            address, prototype, ..
        } => std::iter::once(Thing::Name(Some(*address)))
            .chain(prototype.iter().flat_map(|p| {
                std::iter::once(&p.returns)
                    .chain(p.params.iter().map(|p| &p.ty))
                    .map(|ty| Thing::Type(ty))
            }))
            .collect(),
        Edit::Take { .. } | Edit::TakeThere { .. } => {
            vec![Thing::Name(None), Thing::Entry(None)]
        }
        Edit::Param {
            index,
            part,
            text,
            also,
            ..
        } => {
            let written = match part {
                atlas_api::Part::Name => Part::ParamName(*index),
                atlas_api::Part::Type => Part::ParamType(*index),
            };
            typed(entry(written, also), *part, text)
        }
        // The type too, where an origin of the suggestion gives one.
        Edit::TakeSuggestion { index, .. } | Edit::AcceptFlow { index, .. } => {
            [Part::ParamName(*index), Part::ParamType(*index)]
                .map(|part| Thing::Entry(Some(part)))
                .to_vec()
        }
        Edit::Returns { ty, also, .. } => {
            typed(entry(Part::Returns, also), atlas_api::Part::Type, ty)
        }
        Edit::Doc { param, also, .. } => entry(param.map_or(Part::Doc, Part::ParamDoc), also),
        Edit::ReturnsDoc { also, .. } => entry(Part::ReturnsDoc, also),
        Edit::Error { also, .. } => entry(Part::Errors, also),
        Edit::ErrorName { .. } => entry(Part::Errors, &[]),
        Edit::FreebsdPage { also, .. } => entry(Part::Page, also),
        Edit::Carry { .. } | Edit::Paragraph { .. } => entry(Part::Carried, &[]),
        // One choice: a count fixes the list, and a variadic function has none.
        Edit::Arity { also, .. } | Edit::Variadic { also, .. } => entry(Part::Arity, also),
        // It writes the count and that there is no parameter.
        Edit::NoArguments { .. } => vec![Thing::Entry(None)],
        Edit::SeeAlso { .. } => entry(Part::SeeAlso, &[]),
        Edit::Ready { .. } => entry(Part::Ready, &[]),
        Edit::Note { .. } => entry(Part::Note, &[]),
        Edit::Field {
            layout, part, text, ..
        } => typed(vec![Thing::Layout(layout)], *part, text),
        Edit::Structure { layout, .. }
        | Edit::Split { layout, .. }
        | Edit::Merge { layout, .. }
        | Edit::BindStructure { layout, .. }
        | Edit::AddField { layout }
        | Edit::Opaque { layout, .. }
        | Edit::StructureSize { layout, .. }
        | Edit::StructureReady { layout, .. }
        | Edit::StructureUnsure { layout, .. }
        | Edit::RemoveField { layout, .. }
        | Edit::TakeFreebsd { layout } => vec![Thing::Layout(layout)],
        // It binds the layout and writes the function's return type.
        Edit::MoveToStructures { layout } => vec![Thing::Layout(layout), Thing::Entry(None)],
        Edit::ImageStructure { name, .. } => vec![Thing::Declared(name)],
        Edit::Restructure {
            structure, change, ..
        } => {
            let mut found = vec![Thing::Structure(Some(structure))];
            match change {
                StructureChange::Rename { name, .. } => found.extend([
                    Thing::Declared(structure),
                    Thing::Declared(name),
                    Thing::Structure(Some(name)),
                ]),
                StructureChange::Delete { .. } => found.push(Thing::Declared(structure)),
                StructureChange::Member { ty, .. } | StructureChange::Field { ty, .. } => {
                    found.extend(ty.as_deref().map(Thing::Type));
                }
                StructureChange::Kind { .. }
                | StructureChange::RemoveMember { .. }
                | StructureChange::Remove { .. }
                | StructureChange::Split { .. }
                | StructureChange::Merge { .. }
                | StructureChange::Size { .. } => {}
            }
            found
        }
        Edit::Global { at, size, name, .. } => vec![
            data(*at, *size),
            Thing::Declared(name),
            Thing::Structure(None),
        ],
        Edit::GlobalScalar {
            at,
            size,
            part,
            text,
            ..
        } => typed(vec![data(*at, *size)], *part, text),
        Edit::GlobalVariable {
            at,
            size,
            ty,
            structure,
            ..
        } => std::iter::once(data(*at, *size))
            .chain(structure.iter().map(|s| Thing::Declared(&s.name)))
            .chain(ty.as_deref().map(Thing::Type))
            .collect(),
        Edit::Object {
            nid,
            library,
            ty,
            structure,
            ..
        } => std::iter::once(Thing::Object(nid, library.as_deref()))
            .chain(structure.iter().map(|s| Thing::Declared(&s.name)))
            .chain(ty.as_deref().map(Thing::Type))
            .collect(),
        // Its size is its structure's, which the edit does not say.
        Edit::GlobalInstance { at, structure, .. } => {
            vec![Thing::Data(*at, u64::MAX), Thing::Type(structure)]
        }
        Edit::GlobalField {
            at,
            offset,
            size,
            part,
            text,
            ..
        } => typed(
            vec![
                data(*at, offset.saturating_add(*size)),
                Thing::Structure(None),
            ],
            *part,
            text,
        ),
        Edit::MergeRanges {
            start, end, name, ..
        } => vec![
            Thing::Data(*start, *end),
            Thing::Declared(name),
            Thing::Structure(None),
        ],
        Edit::ConstantRename { set, to, .. } => vec![Thing::Constants(set), Thing::Constants(to)],
        Edit::ConstantValue { set, .. }
        | Edit::ConstantNew { set, .. }
        | Edit::ConstantKind { set, .. }
        | Edit::ConstantBase { set, .. }
        | Edit::ConstantFrom { set, .. }
        | Edit::ConstantRemoveValue { set, .. }
        | Edit::ConstantBind { set, .. }
        | Edit::ConstantUnbind { set, .. }
        | Edit::ConstantRemove { set, .. }
        | Edit::ConstantMake { set, .. } => vec![Thing::Constants(set)],
        // It spells what it is for as the set.
        Edit::ConstantOwn { set, of, .. } => std::iter::once(Thing::Constants(set))
            .chain(of.iter().map(|of| match of {
                atlas_api::OwnFor::Returns { .. } => Thing::Entry(Some(Part::Returns)),
                atlas_api::OwnFor::Param { index, .. } => {
                    Thing::Entry(Some(Part::ParamType(*index)))
                }
                atlas_api::OwnFor::Field { layout, .. } => Thing::Layout(layout),
            }))
            .collect(),
        // The history's own commands write no choice, and no submission takes them.
        Edit::Save { .. } | Edit::Undo | Edit::Redo | Edit::Discard => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn edit(kind: &str, fields: serde_json::Value) -> Edit {
        let mut edit = json!({
            "edit": kind,
            "function": {"library": "libSceTiny", "function": "fn_600"},
            "source": {"kind": "model-reading", "model": "synthetic/model",
                "image": "libSceTiny.sprx", "at": "0x600", "insn": "ret"},
        });
        for (key, value) in fields.as_object().unwrap() {
            edit[key] = value.clone();
        }
        serde_json::from_value(edit).unwrap()
    }

    /// Each pair of one choice beside one that differs from it only in what it writes.
    #[test]
    fn edits_meet_where_they_write_one_thing() {
        let scalar = |at: u64| {
            edit(
                "global_scalar",
                json!({"at": at, "size": 8, "part": "name", "text": "g_a"}),
            )
        };
        assert!(same(&scalar(0x100), &scalar(0x104)));
        assert!(!same(&scalar(0x100), &scalar(0x108)));

        let returns = |also: &[&str]| edit("returns", json!({"ty": "int32_t", "also": also}));
        let doc = |param: Option<usize>| edit("doc", json!({"param": param, "text": "A text."}));
        assert!(same(&returns(&["doc"]), &doc(None)));
        assert!(!same(&returns(&[]), &doc(None)));
        let param = |index: usize, part: &str| {
            edit(
                "param",
                json!({"index": index, "part": part, "text": "size"}),
            )
        };
        let flow = edit("accept_flow", json!({"index": 1}));
        assert!(same(&param(1, "name"), &flow));
        assert!(!same(&param(0, "name"), &flow));
        // A parameter's doc needs its name, so it has to be free to wait for it.
        assert!(!same(&param(1, "name"), &doc(Some(1))));
        assert!(!same(&param(1, "name"), &param(1, "type")));

        let made = |name: &str| edit("image_structure", json!({"name": name, "size": 8}));
        let change = |change: StructureChange| Edit::Restructure {
            function: atlas_api::FunctionId::base("libSceTiny", "fn_600"),
            structure: "SceA".into(),
            change,
        };
        let delete = change(StructureChange::Delete { instances: true });
        assert!(same(&made("SceA"), &delete));
        assert!(!same(&made("SceB"), &delete));
        // A size may be listed before the edit that makes the structure, and waits for it.
        let size = change(StructureChange::Size { size: 16 });
        assert!(!same(&made("SceA"), &size));
        let field = edit(
            "global_field",
            json!({"at": 0x100, "offset": 0, "size": 4, "part": "name", "text": "count"}),
        );
        assert!(same(&field, &size), "the field's structure is not said");
        assert!(!same(&scalar(0x100), &size));
    }

    /// A set made for the return or a parameter writes that type, so it keeps its place beside an
    /// edit of the same one. The controls: another parameter, and a set that is for neither.
    #[test]
    fn a_set_made_for_a_type_meets_the_edit_of_that_type() {
        let function = json!({"library": "libSceTiny", "function": "fn_600"});
        let own = |of: serde_json::Value| {
            edit(
                "constant_own",
                json!({"library": "libSceTiny", "set": "SceMode", "kind": "enum",
                    "base": "int32_t", "rows": [], "of": of}),
            )
        };
        let returns = edit("returns", json!({"ty": "int32_t"}));
        let param = |index: usize| {
            edit(
                "param",
                json!({"index": index, "part": "type", "text": "int32_t"}),
            )
        };
        let of_returns = own(json!({"of": "returns", "function": function}));
        let of_param = own(json!({"of": "param", "function": function, "index": 1}));
        assert!(same(&of_returns, &returns));
        assert!(same(&of_param, &param(1)));
        assert!(!same(&of_param, &param(0)));
        assert!(!same(&of_param, &returns));
        assert!(!same(&own(json!(null)), &returns));
        assert!(same(&own(json!(null)), &of_param), "one set");
    }

    /// Every edit that gives a type holds back a rename and a delete of the structure the type
    /// names. The controls are the same edit with another type, a change of the structure's size,
    /// and the edit that makes it.
    #[test]
    fn an_edit_that_gives_a_type_holds_back_what_renames_its_structure() {
        let register = json!({"register": {"register": "RAX", "at": "0x610"}});
        let function = json!({"library": "libSceTiny", "function": "fn_600"});
        let with = |ty: &str| {
            let change = |change: serde_json::Value| {
                edit(
                    "restructure",
                    json!({"structure": "SceOther", "change": change}),
                )
            };
            let source = json!({"kind": "model-reading", "model": "synthetic/model",
                "image": "libSceTiny.sprx", "at": "0x600", "insn": "ret"});
            let typed = |fields: serde_json::Value| {
                let mut all = json!({"part": "type", "text": ty});
                for (key, value) in fields.as_object().unwrap() {
                    all[key] = value.clone();
                }
                all
            };
            let prototype = |returns: &str, param: &str| {
                edit(
                    "label",
                    json!({"address": 0x600, "name": "worker", "prototype":
                    {"returns": returns, "params": [{"ty": param, "name": "a"}]}}),
                )
            };
            vec![
                edit(
                    "local",
                    json!({"local": {"function": function, "storage": register},
                    "name": "a", "ty": ty, "array": null}),
                ),
                edit(
                    "split_local",
                    json!({"parts": [
                    {"storage": register, "name": "a", "ty": ty}]}),
                ),
                prototype(ty, "int32_t"),
                prototype("int32_t", ty),
                edit("param", typed(json!({"index": 0}))),
                edit("returns", json!({"ty": ty})),
                edit(
                    "field",
                    typed(json!({"layout": "libSceTiny:a:arg0", "index": 0})),
                ),
                edit("global_scalar", typed(json!({"at": 0x100, "size": 8}))),
                edit(
                    "global_variable",
                    json!({"at": 0x100, "size": 8, "name": "g_a", "ty": ty}),
                ),
                edit(
                    "global_instance",
                    json!({"at": 0x100, "structure": ty, "name": "g_a",
                    "count": 1}),
                ),
                edit(
                    "global_field",
                    typed(json!({"at": 0x100, "offset": 0, "size": 8})),
                ),
                edit(
                    "object",
                    json!({"nid": "a", "library": null, "name": "g_a", "ty": ty}),
                ),
                change(
                    json!({"change": "field", "offset": 0, "size": 8, "name": "a", "ty": ty,
                    "source": source}),
                ),
                change(
                    json!({"change": "member", "old_name": null, "name": "a", "size": 8,
                    "ty": ty, "source": source}),
                ),
            ]
        };
        let restructure = |change: serde_json::Value| {
            edit(
                "restructure",
                json!({"structure": "SceA", "change": change}),
            )
        };
        let rename = restructure(json!({"change": "rename", "name": "SceB", "source":
            {"kind": "model-reading", "model": "synthetic/model", "image": "libSceTiny.sprx",
                "at": "0x600", "insn": "ret"}}));
        let delete = restructure(json!({"change": "delete", "instances": true}));
        let size = restructure(json!({"change": "size", "size": 16}));
        let made = edit("image_structure", json!({"name": "SceA", "size": 8}));
        let holds = |a: &Edit, b: &Edit| super::holds((a, &renames(a)), (b, &renames(b)));
        for ((names, new), other) in with("struct SceA *")
            .iter()
            .zip(&with("SceB *"))
            .zip(&with("SceAlike *"))
        {
            for change in [&rename, &delete] {
                assert!(holds(names, change), "{names:?}");
                assert!(holds(change, names), "{names:?}");
            }
            // The new name in a type listed after the rename is what the rename gives.
            assert!(holds(&rename, new), "{new:?}");
            if !matches!(other, Edit::GlobalField { .. }) {
                assert!(
                    !holds(other, &rename) && !holds(other, &delete),
                    "{other:?}"
                );
                assert!(!holds(names, &size) && !holds(&size, names), "{names:?}");
            }
            assert!(!holds(names, &made) && !holds(&made, names), "{names:?}");
        }
    }
}
