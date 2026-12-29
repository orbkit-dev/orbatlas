//! The constants a submission records with its function (atl-107.88). A set is of a library, not
//! of a function, so the gate holds it to the function by its uses: a new set comes with a
//! parameter or the return of the submitted function, a value is added to a set that the function
//! uses, and one is changed or removed only where no other function uses the set. A new set is a
//! type too, so its name is one that nothing used before.
use super::types::{names_any, typed};
use super::*;
use atlas_choices::constant_sets::{self as sets, Target};

/// What a set in a submission has to come with.
const COMES_WITH: &str = "a submission makes a set only for a parameter or the return of its own \
     function: name that function in `bind`, or in the `of` of `constant_own`, which also makes the \
     set its type ({\"of\":\"returns\",\"function\":…} or \
     {\"of\":\"param\",\"function\":…,\"index\":…})";

/// The function a set is bound to, where the binding is to a parameter or the return of one.
fn bound_function(target: &BindTarget) -> Option<&FunctionId> {
    match target {
        BindTarget::Param { function, .. } | BindTarget::Returns { function } => Some(function),
        BindTarget::Type { .. } | BindTarget::Field { .. } | BindTarget::LibcParam { .. } => None,
    }
}

/// `edit` with the submitted function named by its library and itself alone, where it makes a set
/// for that function in a named image: the submission's image is where all of it is made, and an
/// edit of a set names no image of its own.
pub(in crate::api) fn in_its_image(edit: &Edit, submitted: &FunctionId) -> Option<Edit> {
    submitted.image.as_ref()?;
    let base = |f: &mut FunctionId| {
        if f == submitted {
            f.image = None;
        }
    };
    let mut edit = edit.clone();
    let (Edit::ConstantOwn { bind, .. } | Edit::ConstantMake { bind, .. }) = &mut edit else {
        return None;
    };
    if let Some(BindTarget::Param { function, .. } | BindTarget::Returns { function }) = bind {
        base(function);
    }
    if let Edit::ConstantOwn { of: Some(of), .. } = &mut edit {
        let (atlas_api::OwnFor::Returns { function } | atlas_api::OwnFor::Param { function, .. }) =
            of;
        base(function);
    }
    Some(edit)
}

/// A function as a refusal names it, with the image where one is given.
fn named(function: &FunctionId) -> String {
    match &function.image {
        Some(image) => format!("{} in {image}", function.function),
        None => function.function.clone(),
    }
}

/// Why `edit` of a set of constants is none `submitted` may bring, whatever the set and the C;
/// none for another edit, and none where [`App::submit_constants`] decides on the result.
pub(super) fn refusals(edit: &Edit, submitted: &FunctionId) -> Vec<Refusal> {
    let (library, set, functions) = match edit {
        Edit::ConstantOwn {
            library,
            set,
            of,
            bind,
            ..
        } => {
            let bound = bind.as_ref().map(bound_function);
            let of = of.as_ref().map(|of| Some(of.function()));
            (library, set, Some(of.into_iter().chain(bound).collect()))
        }
        Edit::ConstantMake {
            library, set, bind, ..
        } => {
            let bound = bind.iter().map(bound_function).collect::<Vec<_>>();
            (library, set, Some(bound))
        }
        Edit::ConstantValue { library, set, .. }
        | Edit::ConstantRemoveValue { library, set, .. } => (library, set, None),
        Edit::ConstantNew { .. }
        | Edit::ConstantKind { .. }
        | Edit::ConstantBase { .. }
        | Edit::ConstantFrom { .. }
        | Edit::ConstantBind { .. }
        | Edit::ConstantUnbind { .. }
        | Edit::ConstantRemove { .. }
        | Edit::ConstantRename { .. } => {
            return vec![refused(format!(
                "a submission takes no `{}`: it makes a set whole with `constant_own` or \
                 `constant_make`, changes values with `constant_value` and \
                 `constant_remove_value`, and uses a set that is there by giving its name as the \
                 type of a `param` or `returns` edit. Any other change of a set is the owner's",
                edit.family()
            ))]
        }
        _ => return Vec::new(),
    };
    let mut out = Vec::new();
    if *library != submitted.library {
        out.push(refused(format!(
            "the set {set} is of {library}: a submission changes only the sets of its function's \
             library, {}",
            submitted.library
        )));
    }
    if let Some(functions) = functions {
        if functions.is_empty() || functions.contains(&None) {
            out.push(refused(format!("the set {set}: {COMES_WITH}")));
        }
        for other in functions.into_iter().flatten().filter(|f| *f != submitted) {
            out.push(refused(format!(
                "the set {set} is for {}, and this submission is of {}: {COMES_WITH}, as the \
                 submission names it. A set of another function comes with that function",
                named(other),
                named(submitted)
            )));
        }
    }
    if let Edit::ConstantOwn { rows, .. } = edit {
        let unsourced = rows.iter().enumerate().filter(|(_, row)| {
            row.source.is_none() && !(row.value.trim().is_empty() && row.name.trim().is_empty())
        });
        out.extend(unsourced.map(|(i, row)| Refusal::Refused {
            field: Some(format!("rows[{i}].source")),
            why: format!(
                "the value {} ({}) has no source: give each row its own `source`, a model-reading \
                 of an instruction of {} or of a function that it calls directly, or of data that \
                 one of them refers to",
                row.value.trim(),
                row.name.trim(),
                submitted.function
            ),
        }));
    }
    out
}

/// What uses a set, once a submission is made.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Uses {
    /// Whether the submitted function does.
    pub(super) own: bool,
    pub(super) others: BTreeSet<String>,
}

/// The function a submission is of: its NID, and where the image shown has it.
pub(super) struct Own<'a> {
    pub(super) nid: &'a str,
    pub(super) at: Option<(&'a std::path::Path, u64)>,
}

/// Whether the type or the binding of a parameter, of a field or of what a function returns is
/// `set`. A pointer to it is a use too: the values are of what is pointed to.
pub(super) fn uses(names: &Map<String, Value>, set: &str, own: &Own) -> Uses {
    let mut out = Uses::default();
    let mut function = |name: &str| {
        if atlas_shared::nid(name) == own.nid {
            out.own = true;
        } else {
            out.others.insert(name.to_string());
        }
    };
    let one = BTreeSet::from([set.to_string()]);
    let bindings = sets::with_own_types(names);
    let bound = |b: Option<&sets::Binding>| b.is_some_and(|b| b.set == set);
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let mut elsewhere = BTreeSet::new();
    for (section, entry, types) in typed(names) {
        let spelled = types.iter().any(|ty| names_any(ty, &one));
        match section {
            "functions" => {
                let name = entry["function"].as_str().unwrap_or_default();
                let params = list(&entry["params"]);
                if spelled
                    || bound(sets::bound_to_returns(
                        &bindings,
                        name,
                        entry["returns"].as_str(),
                    ))
                    || params.iter().enumerate().any(|(i, p)| {
                        bound(sets::bound_to_param(&bindings, name, i, p["type"].as_str()))
                    })
                {
                    function(name);
                }
            }
            "structures" => {
                let name = entry["structure"].as_str().unwrap_or_default();
                if spelled
                    || list(&entry["fields"]).iter().any(|f| {
                        let offset = f["offset"].as_u64().unwrap_or(u64::MAX);
                        let ty = f["type"].as_str();
                        bound(sets::bound_to_field(&bindings, name, offset, ty))
                    })
                {
                    elsewhere.insert(format!("the structure {name}"));
                }
            }
            // A binding's type is what the set is bound to: the places of that type are above.
            "bindings" | "constants" => {}
            _ if spelled => {
                elsewhere.insert(format!(
                    "the {}",
                    super::difference::entry_label(false, section, entry)
                ));
            }
            _ => {}
        }
    }
    // A binding to a function that names/ has no entry for, a libc one.
    for binding in bindings.iter().filter(|b| b.set == set) {
        match &binding.target {
            Target::Param { function: f, .. }
            | Target::Returns { function: f }
            | Target::LibcParam { function: f, .. } => function(f),
            Target::Type(_) | Target::Field { .. } => {}
        }
    }
    out.others.extend(elsewhere);
    out
}

/// What of an image's annotations `doc`, the file at `path`, names `set` in a type.
pub(super) fn annotated(
    doc: &Map<String, Value>,
    path: &std::path::Path,
    set: &str,
    own: &Own,
    out: &mut Uses,
) {
    let one = BTreeSet::from([set.to_string()]);
    let shown = own.at.filter(|(shown, _)| *shown == path);
    let elsewhere = match (own.at, shown) {
        (Some(_), None) => format!(" of {}", path.display()),
        _ => String::new(),
    };
    for (section, entry, types) in typed(doc) {
        if !types.iter().any(|ty| names_any(ty, &one)) {
            continue;
        }
        let at = |key: &str| {
            entry[key]
                .as_str()
                .and_then(atlas_format::conventions::address)
        };
        let function = match section {
            "functions" => at("address"),
            "locals" => at("function"),
            _ => None,
        };
        match function {
            Some(at) if shown.is_some_and(|(_, own)| own == at) => out.own = true,
            Some(at) => {
                let name = entry["name"].as_str().filter(|_| section == "functions");
                let name = name.map_or(String::new(), |name| format!(" ({name})"));
                out.others.insert(format!("fn_{at:x}{name}{elsewhere}"));
            }
            None => {
                let label = super::difference::entry_label(true, section, entry);
                out.others.insert(format!("the {label}{elsewhere}"));
            }
        }
    }
}

/// The values a set records, each entry by its value.
fn values(entry: Option<&Value>) -> BTreeMap<i64, &Value> {
    entry
        .and_then(|e| e["values"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|v| Some((v["value"].as_i64()?, v)))
        .collect()
}

/// What `before` and `after` of one set say that no submission of a function which has `uses` of
/// it may, each with the value it is about.
fn faults(
    submitted: &str,
    set: &str,
    [before, after]: [Option<&Value>; 2],
    uses: &Uses,
) -> Vec<(Option<String>, String)> {
    let others = uses.others.iter().cloned().collect::<Vec<_>>().join(", ");
    let Some(new) = after else {
        return vec![(None, format!("a submission removes no set: leave {set}"))];
    };
    if !uses.own {
        let theirs = match others.as_str() {
            "" => String::new(),
            others => format!(" (used by {others})"),
        };
        return vec![(
            None,
            format!(
                "no parameter and no return of {submitted} uses the set {set}{theirs}: give the \
                 set's name as the type of one in this submission, or submit the values with a \
                 function that uses the set"
            ),
        )];
    }
    let Some(old) = before else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let keys = |e: &Value| e.as_object().cloned().unwrap_or_default();
    let changed: Vec<String> = keys(old)
        .keys()
        .chain(keys(new).keys())
        .filter(|k| *k != "values" && old.get(k.as_str()) != new.get(k.as_str()))
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if !changed.is_empty() {
        out.push((
            None,
            format!(
                "a submission changes only the values of a set that is there: leave the {} of \
                 {set}",
                changed.join(", ")
            ),
        ));
    }
    let (old, new) = (values(before), values(after));
    for (value, entry) in old {
        let what = match new.get(&value) {
            None => "removed",
            Some(now) if *now != entry => "changed",
            Some(_) => continue,
        };
        if uses.others.is_empty() {
            continue;
        }
        let name = entry["name"].as_str().unwrap_or("?");
        out.push((
            Some(name.to_string()),
            format!(
                "the value {} ({name}) is {what}, and the set {set} is used by {others} too: a \
                 submission changes or removes a value only where no other function uses the set. \
                 Leave this value as it is; a value that the set does not have yet can be added",
                sets::value_words(value)
            ),
        ));
    }
    out
}

impl App {
    /// Hold every set of the library that the submission changed to its function, and each value
    /// it brings to a reading of that function or of one it calls directly. A set's entry names no
    /// function, so what holds a saved file cannot say this.
    pub(super) fn submit_constants(
        &self,
        function: &FunctionId,
        address: u64,
        [before, after]: [&Edits; 2],
        issues: &mut Vec<SubmitIssue>,
    ) -> Result<(), Refusal> {
        let sets_of = |edits: &Edits| -> BTreeMap<String, Value> {
            let list = edits.names.get("constants").and_then(Value::as_array);
            list.into_iter()
                .flatten()
                .filter_map(|e| Some((e["set"].as_str()?.to_string(), e.clone())))
                .collect()
        };
        let (old, new) = (sets_of(before), sets_of(after));
        let changed: BTreeSet<&String> = old
            .keys()
            .chain(new.keys())
            .filter(|set| old.get(*set) != new.get(*set))
            .collect();
        if changed.is_empty() {
            return Ok(());
        }
        let shown = self.on_edit_shown(function, |wb, _| {
            Ok(wb.session.shown_file().map(|f| f.path.clone()))
        })?;
        let own = Own {
            nid: &function.function,
            at: shown.as_ref().map(|p| (p.as_path(), address)),
        };
        // Every image's file, one the session has not read yet too.
        let files = self.on(&function.library, |wb| {
            wb.session.annotation_files().map_err(unread)
        })?;
        for set in changed {
            let mut uses = uses(&after.names, set, &own);
            for (path, doc) in &files {
                annotated(doc, path, set, &own, &mut uses);
            }
            let sides = [old.get(set), new.get(set)];
            let mut found: Vec<_> = faults(&function.function, set, sides, &uses)
                .into_iter()
                .map(|(value, why)| (value, why, None))
                .collect();
            let had = values(sides[0]);
            let brought = values(sides[1]);
            let brought = brought.iter().filter(|(v, e)| had.get(*v) != Some(*e));
            self.on_edit_shown(function, |wb, shown| {
                for (value, entry) in brought {
                    let name = entry["name"].as_str().unwrap_or("?");
                    for source in entry["sources"].as_array().into_iter().flatten() {
                        // A value may be read in the data its code takes it from. check takes
                        // any data of the image: this knows the function that has to refer to it.
                        let about = crate::reading::ReadingAbout::DataReferredTo;
                        if let Some(r) = wb.source_refusal(source, Some(shown), about) {
                            found.push((
                                Some(name.to_string()),
                                format!(
                                    "the source of the value {} ({name}) does not hold: {}. Cite \
                                     an instruction of {} or of a function that it calls \
                                     directly, or data that one of them refers to, by its bytes",
                                    sets::value_words(*value),
                                    r.message,
                                    function.function
                                ),
                                serde_json::from_value(source.clone()).ok(),
                            ));
                        }
                    }
                }
                Ok(())
            })?;
            for (value, why, source) in found {
                let key = match &value {
                    Some(value) => format!("names:constants:{set}:{value}"),
                    None => format!("names:constants:{set}"),
                };
                issues.push(SubmitIssue {
                    item: SubmitItem::Choice { key },
                    label: value.map_or_else(
                        || format!("set {set}"),
                        |value| format!("{value} (set {set})"),
                    ),
                    why,
                    source,
                });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::Path;

    fn found(names: Value, files: &[(&str, Value)], at: Option<(&str, u64)>) -> Uses {
        let nid = atlas_shared::nid("sceTinyOwn");
        let own = Own {
            nid: &nid,
            at: at.map(|(path, at)| (Path::new(path), at)),
        };
        let mut out = uses(names.as_object().unwrap(), "SceMode", &own);
        for (path, doc) in files {
            let doc = doc.as_object().unwrap();
            annotated(doc, Path::new(path), "SceMode", &own, &mut out);
        }
        out
    }

    fn others(uses: &Uses) -> Vec<&str> {
        uses.others.iter().map(String::as_str).collect()
    }

    /// Each place that uses a set by names/, beside the same place with another type.
    #[test]
    fn a_set_is_used_by_its_name_by_a_binding_and_through_a_type_it_is_bound_to() {
        let names = |ty: &str| {
            json!({
                "constants": [{"set": "SceMode"}],
                "bindings": [
                    {"set": "SceMode", "type": "mode_type"},
                    {"set": "SceMode", "function": "open", "param": "flags"},
                    {"set": "SceMode", "function": "sceTinyBound", "param": 1},
                    {"set": "SceOther", "function": "sceTinyNot", "param": 0}],
                "functions": [
                    {"function": "sceTinyOwn", "returns": ty},
                    {"function": "sceTinyBound", "params": [{"type": "int"}, {"type": "int"}]},
                    {"function": "sceTinyNot", "params": [{"type": "mode_type"}]},
                    {"function": "sceTinyOut", "params": [{"type": format!("{ty} *")}]},
                    {"function": "sceTinyTyped", "returns": "mode_type"}],
                "structures": [{"structure": "SceHolder", "fields": [{"offset": 4, "type": ty}]}],
                "objects": [{"nid": "a", "name": "g_mode", "type": ty}],
            })
        };
        let named = found(names("SceMode"), &[], None);
        assert!(named.own);
        assert_eq!(
            others(&named),
            [
                "open",
                "sceTinyBound",
                "sceTinyOut",
                "sceTinyTyped",
                "the g_mode (objects)",
                "the structure SceHolder"
            ]
        );
        let plain = found(names("SceModes"), &[], None);
        assert!(!plain.own);
        assert_eq!(others(&plain), ["open", "sceTinyBound", "sceTinyTyped"]);
    }

    /// The annotations of the image shown name the submitted function by its address, and another
    /// image's file never does. The control: the same file at another address.
    #[test]
    fn a_set_is_used_by_an_internal_function_a_local_and_a_global() {
        let doc = json!({
            "functions": [
                {"address": "0x600", "name": "read_mode", "returns": "SceMode"},
                {"address": "0x700", "returns": "int"}],
            "locals": [{"function": "0x800", "register": "RAX", "at": "0x810", "type": "SceMode"}],
            "globals": [{"at": "0x40", "name": "g_mode", "type": "SceMode"}],
            "reading_open": [{"function": "0x900", "fingerprint": {"type": "SceMode"}}],
        });
        let names = json!({"constants": [{"set": "SceMode"}]});
        let files = [("a.yaml", doc.clone())];
        let shown = found(names.clone(), &files, Some(("a.yaml", 0x800)));
        assert!(shown.own);
        assert_eq!(
            others(&shown),
            ["fn_600 (read_mode)", "the g_mode (global 0x40)"]
        );
        let other = found(names.clone(), &files, Some(("a.yaml", 0x700)));
        assert!(!other.own);
        assert_eq!(others(&other).len(), 3);
        let elsewhere = found(names, &files, Some(("b.yaml", 0x800)));
        assert!(!elsewhere.own);
        assert!(others(&elsewhere).contains(&"fn_800 of a.yaml"));
    }

    /// What a set is, but for its values, is not changed. No edit that a submission takes can: this
    /// holds the result, whatever brings it. The control: a value added.
    #[test]
    fn only_the_values_of_a_set_that_is_there_change() {
        let set =
            |kind: &str, values: Value| json!({"set": "SceMode", "kind": kind, "values": values});
        let one = json!([{"value": 1, "name": "SCE_MODE_ONE"}]);
        let two =
            json!([{"value": 1, "name": "SCE_MODE_ONE"}, {"value": 2, "name": "SCE_MODE_TWO"}]);
        let uses = Uses {
            own: true,
            others: BTreeSet::from(["sceTinyOther".to_string()]),
        };
        let said = |before: &Value, after: &Value| {
            faults("sceTinyOwn", "SceMode", [Some(before), Some(after)], &uses)
        };
        let old = set("enum", one.clone());
        let found = said(&old, &set("flags", one));
        assert_eq!(found.len(), 1);
        assert!(
            found[0].1.contains("leave the kind of SceMode"),
            "{found:?}"
        );
        assert_eq!(said(&old, &set("enum", two)), []);
    }
}
