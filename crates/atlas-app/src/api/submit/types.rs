//! The structures there are and the types that name them, before and after a batch. A type is a
//! spelling: nothing but these checks holds it to a structure that exists.
use super::difference::{entry_label, identity};
use super::*;

pub(super) struct Types {
    /// The structures of names/ and of the image's annotations.
    pub(super) structures: BTreeSet<String>,
    /// Every word of every type they hold.
    named: BTreeSet<String>,
}

/// The identifiers of a type's spelling.
pub(super) fn words(ty: &str) -> impl Iterator<Item = &str> {
    ty.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|w| !w.is_empty())
}

pub(super) fn names_any(ty: &str, structures: &BTreeSet<String>) -> bool {
    words(ty).any(|w| structures.contains(w))
}

/// The types an entry gives, where [`atlas_choices::constant_sets::respell_references`] finds them.
fn types_of<'v>(value: &'v Value, out: &mut Vec<&'v str>) {
    match value {
        Value::Array(values) => values.iter().for_each(|v| types_of(v, out)),
        Value::Object(object) => {
            for (key, value) in object {
                match (key.as_str(), value) {
                    ("sources" | "image", _) => {}
                    ("type" | "returns", Value::String(ty)) => out.push(ty),
                    (_, value) => types_of(value, out),
                }
            }
        }
        _ => {}
    }
}

/// Each entry that gives a type, with its section. A reason's fingerprint is no choice of a type:
/// it is what the C said.
pub(super) fn typed(doc: &Map<String, Value>) -> impl Iterator<Item = (&str, &Value, Vec<&str>)> {
    doc.iter()
        .filter(|(section, _)| *section != "reading_open")
        .flat_map(|(section, entries)| {
            entries.as_array().into_iter().flatten().map(|entry| {
                let mut types = Vec::new();
                types_of(entry, &mut types);
                (section.as_str(), entry, types)
            })
        })
}

/// The names of a document's structures: of names/, or of an image's annotations.
pub(super) fn structures(
    annotations: bool,
    doc: &Map<String, Value>,
) -> impl Iterator<Item = String> + '_ {
    let key = if annotations { "name" } else { "structure" };
    doc.get("structures")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(move |s| s[key].as_str().map(str::to_string))
}

/// Whether `edit`, which gives a type that names `name`, gives it to `entry`.
fn gives(edit: &Edit, section: &str, entry: &Value, name: &str) -> bool {
    let at = |key: &str, at: u64| {
        entry[key]
            .as_str()
            .and_then(atlas_format::conventions::address)
            == Some(at)
    };
    let local = |storage: &atlas_api::Storage| {
        let kept = entry
            .as_object()
            .and_then(|o| atlas_choices::annotations::Storage::of(o).ok());
        section == "locals" && kept.is_some_and(|s| code::storage(&s) == *storage)
    };
    let names = |ty: &Value| ty.as_str().is_some_and(|t| words(t).any(|w| w == name));
    match edit {
        Edit::Local(l) => local(&l.local.storage),
        Edit::SplitLocal { parts, .. } => parts.iter().any(|p| local(&p.storage)),
        Edit::Label { address, .. } => section == "functions" && at("address", *address),
        Edit::Param { index, .. } => {
            section == "functions" && names(&entry["params"][*index]["type"])
        }
        Edit::Returns { .. } => section == "functions" && names(&entry["returns"]),
        Edit::GlobalScalar { at: a, .. }
        | Edit::GlobalVariable { at: a, .. }
        | Edit::GlobalInstance { at: a, .. } => section == "globals" && at("at", *a),
        Edit::Object { nid, .. } => section == "objects" && entry["nid"] == nid.as_str(),
        Edit::Field { .. } | Edit::GlobalField { .. } | Edit::Restructure { .. } => {
            section == "structures"
        }
        _ => false,
    }
}

impl App {
    pub(super) fn submit_structures(
        &self,
        function: &FunctionId,
    ) -> Result<BTreeSet<String>, Refusal> {
        self.on_edit_shown(function, |wb, _| {
            let mut found: BTreeSet<_> = structures(false, wb.session.names()).collect();
            if let Some(file) = wb.session.shown_file() {
                found.extend(structures(true, &file.doc));
            }
            Ok(found)
        })
    }

    pub(super) fn submit_types(&self, function: &FunctionId) -> Result<Types, Refusal> {
        let structures = self.submit_structures(function)?;
        let named = self.on_edit_shown(function, |wb, _| {
            let words_of = |doc: &Map<String, Value>| -> Vec<String> {
                typed(doc)
                    .flat_map(|(_, _, types)| types)
                    .flat_map(words)
                    .map(str::to_string)
                    .collect()
            };
            let mut named: BTreeSet<_> = words_of(wb.session.names()).into_iter().collect();
            if let Some(file) = wb.session.shown_file() {
                named.extend(words_of(&file.doc));
            }
            Ok(named)
        })?;
        Ok(Types { structures, named })
    }

    /// Refuse each entry whose type names a structure the batch took away, or, in a type the batch
    /// gives, one that this library's files do not declare. A name that types used undeclared before
    /// the batch is not its doing.
    pub(super) fn submit_unknown_types(
        &self,
        function: &FunctionId,
        before: &Types,
        batch: &Edit,
        issues: &mut Vec<SubmitIssue>,
    ) -> Result<(), Refusal> {
        let after = self.submit_structures(function)?;
        let mut given = Vec::new();
        edits::leaves(batch, &mut Vec::new(), &mut given, &mut Vec::new());
        let mut found = Vec::new();
        self.on_edit_shown(function, |wb, _| {
            let mut look = |annotations: bool, file: &str, doc: &Map<String, Value>| {
                for (section, entry, types) in typed(doc) {
                    let named: BTreeSet<_> = types
                        .into_iter()
                        .flat_map(|ty| words(ty).map(move |name| (name, ty)))
                        .collect();
                    for (name, ty) in named {
                        let gone = before.structures.contains(name);
                        let new = naming::is_structure(name) && !before.named.contains(name);
                        if !after.contains(name) && (gone || new) {
                            let identity = identity(annotations, section, entry);
                            let one = BTreeSet::from([name.to_string()]);
                            let path = given
                                .iter()
                                .rfind(|leaf| {
                                    choice::types_name(leaf.edit, &one)
                                        && gives(leaf.edit, section, entry, name)
                                })
                                .map(|leaf| leaf.path.clone());
                            found.push((
                                (name.to_string(), ty.to_string(), path),
                                format!("{file}:{section}:{identity}"),
                                entry_label(annotations, section, entry),
                            ));
                        }
                    }
                }
            };
            look(false, "names", wb.session.names());
            if let Some(file) = wb.session.shown_file() {
                look(true, &file.path.as_path().display().to_string(), &file.doc);
            }
            Ok(())
        })?;
        for ((name, ty, path), key, label) in found {
            // A constant set of this library, or a type decomp is told. A structure that only
            // another library's files declare is neither: the C would show `void *` for it.
            if self.type_is_described(function, &name)? {
                continue;
            }
            let gives = match path {
                Some(path) => format!("the edit at {path:?} gives {label} the type `{ty}`"),
                None => format!("{label} has the type `{ty}`"),
            };
            issues.push(SubmitIssue {
                item: SubmitItem::Choice { key },
                label,
                why: format!(
                    "{gives}, and with this submission this library's files do not declare {name}: \
                     make the structure in the same submission (image_structure), or give `void *` \
                     or an integer type, as for a handle, an enum or a typedef (SceKernelEqueue), \
                     which has no structure to declare"
                ),
                source: None,
            });
        }
        Ok(())
    }

    fn type_is_described(&self, function: &FunctionId, name: &str) -> Result<bool, Refusal> {
        self.on_edit_shown(function, |wb, shown| {
            let code = wb.code.as_ref().ok_or_else(|| unread("no code".into()))?;
            let measured = shown.measured(&wb.session).map_err(unread)?;
            // A constant set is a type too.
            let set = wb
                .session
                .list("constants")
                .iter()
                .any(|s| s["set"] == name);
            Ok(set
                || code
                    .described(&wb.session, measured, name)
                    .map_err(unread)?
                    .is_some())
        })
    }
}
