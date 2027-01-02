//! One reading computation for the GUI and submit_function.
use super::reading_follow::{Variables, VARIABLE};
use super::*;
use atlas_api::{Reading, ReadingItem, ReadingNeed as Need, Subject, TokenKind};
use atlas_choices::{annotations::Annotations, names};
use atlas_decomp::{ghidra_facts::Prototype, listing::Jump};
use serde_json::Map;

fn chosen(name: &str) -> bool {
    !name.trim().is_empty()
        && atlas_generate::site::ghidra(name).is_none()
        && name
            .strip_prefix("fn_")
            .is_none_or(|s| u64::from_str_radix(s, 16).is_err())
}

/// The key of a local by its storage, and by the range of it a person named.
pub(super) fn local_key(storage: &atlas_api::Storage, range: Option<(u64, u64)>) -> String {
    let mut key = match storage {
        atlas_api::Storage::Stack { offset } => format!("local:stack:{offset}"),
        atlas_api::Storage::Register { register, at } => format!("local:register:{register}:{at}"),
    };
    if let Some((from, to)) = range {
        key.push_str(&format!(":from:{from:#x}:to:{to:#x}"));
    }
    key
}

impl App {
    pub(crate) fn step_open_reasons(
        &self,
        function: &FunctionId,
    ) -> Result<BTreeMap<String, String>, Refusal> {
        self.on_edit_shown(function, |wb, shown| {
            let address = wb.shown_address(shown).map_err(unread)?;
            Ok(wb
                .session
                .shown_file()
                .into_iter()
                .flat_map(|f| f.list("reading_open").to_vec())
                .filter(|e| {
                    e["function"]
                        .as_str()
                        .and_then(atlas_format::conventions::address)
                        == Some(address)
                        && atlas_choices::names::backed_parts("reading-open", e).contains("reason")
                })
                .filter_map(|e| {
                    Some((
                        e["item"].as_str()?.to_string(),
                        e["reason"].as_str()?.to_string(),
                    ))
                })
                .filter(|(key, reason)| key.starts_with("step:") && !reason.trim().is_empty())
                .collect())
        })
    }

    pub(crate) fn review_function_name(
        &self,
        function: &FunctionId,
    ) -> Result<Option<String>, Refusal> {
        self.on_shown_function(function, |wb, shown| {
            if function.function.starts_with("fn_") {
                let measured = shown.measured(&wb.session).map_err(unread)?;
                let address = wb.shown_address(shown).map_err(unread)?;
                Ok(wb
                    .session
                    .annotations_for(measured)
                    .transpose()
                    .map_err(unread)?
                    .and_then(|a| a.labels.get(&address).cloned()))
            } else {
                Ok(wb
                    .session
                    .function_entry_of(&function.function)
                    .map(|e| e.function))
            }
        })
    }

    /// Review reads reasons from the same exact-image annotation document as reading().
    pub(crate) fn review_open_items(
        &self,
        function: &FunctionId,
    ) -> Result<Vec<atlas_api::ReviewOpenItem>, Refusal> {
        let placed =
            self.on_shown_function(function, |wb, shown| placed(wb, shown, function, None));
        let (reading, variables) = placed.ok().unzip();
        let variables: Variables = variables.unwrap_or_default();
        let steps = self.steps(self.revision(), function).ok();
        self.on_shown_function(function, |wb, shown| {
            let measured = shown.measured(&wb.session).map_err(unread)?;
            let address = wb.shown_address(shown).map_err(unread)?;
            let file = wb.session.read_annotations_file(measured).map_err(unread)?;
            Ok(file
                .as_deref()
                .into_iter()
                .flat_map(|f| f.list("reading_open"))
                .filter(|e| {
                    e["function"]
                        .as_str()
                        .and_then(atlas_format::conventions::address)
                        == Some(address)
                })
                .filter_map(|e| {
                    let saved = e["item"].as_str()?;
                    let of = variables.of(saved);
                    let key = of.and_then(|of| of.as_deref().ok()).unwrap_or(saved);
                    let open = reading
                        .as_ref()
                        .and_then(|r| r.items.iter().find(|i| i.key == key).map(|i| !i.settled()))
                        .or_else(|| {
                            steps
                                .as_ref()?
                                .steps
                                .iter()
                                .find(|s| atlas_api::words::step_key(s) == key)
                                .map(atlas_api::Step::takes_reason)
                        });
                    Some(atlas_api::ReviewOpenItem {
                        // A variable can show its own reason and another's stale one.
                        stale: match of {
                            Some(of) => of.as_ref().err().copied(),
                            None => reading
                                .as_ref()
                                .and_then(|r| r.items.iter().find(|i| i.key == key))
                                .and_then(|i| i.stale.as_ref().map(|s| s.status)),
                        },
                        written: (key != saved).then(|| saved.into()),
                        key: key.into(),
                        reason: e["reason"].as_str()?.into(),
                        sources: crate::commands::review::choices::sources(e, "reason"),
                        open,
                    })
                })
                .collect())
        })
    }

    pub(crate) fn reading_of(&self, function: &FunctionId) -> Result<Reading, Refusal> {
        self.reading_after(function, None)
    }

    /// The reading a submission leaves, the variable reasons as it knows them.
    pub(super) fn reading_after(
        &self,
        function: &FunctionId,
        known: Option<&Variables>,
    ) -> Result<Reading, Refusal> {
        self.on_shown_function(function, |wb, shown| {
            Ok(placed(wb, shown, function, known)?.0)
        })
    }
}

/// The reading gate over the workbench's current state, also used during a take trial.
pub(super) fn reading(
    wb: &mut Workbench,
    shown: &Shown,
    function: &FunctionId,
) -> Result<Reading, Refusal> {
    placed(wb, shown, function, None).map(|(reading, _)| reading)
}

/// [`reading`], and what each saved variable reason is of; as a submission knows
/// it, else paired afresh ([`Variables::paired`]).
pub(super) fn placed(
    wb: &mut Workbench,
    shown: &Shown,
    function: &FunctionId,
    known: Option<&Variables>,
) -> Result<(Reading, Variables), Refusal> {
    if matches!(shown, Shown::Unmeasured(_)) {
        return Err(refused("this image is read only"));
    }
    let p = wb.decompile(shown).map_err(refused)?;
    let mut c = super::code::function_c(function, &p).map_err(unread)?;
    c.image = wb.image_read(shown);
    let of_steps = {
        let measured = shown.measured(&wb.session).map_err(unread)?;
        let file = wb.session.read_annotations_file(measured).map_err(unread)?;
        file.is_some_and(|f| {
            super::reading_open::saved_keys(f.list("reading_open"), c.address)
                .any(|key| key.starts_with("step:"))
        })
    };
    let has = super::reading_open::Has {
        locals: super::reading_open::locals(&p),
        // The form is made only to compare the reasons saved for its steps.
        steps: of_steps
            .then(|| super::reading_open::steps(wb, shown))
            .flatten(),
    };
    let wb = &*wb;
    let measured = shown.measured(&wb.session).map_err(unread)?;
    let a = wb
        .session
        .annotations_for(measured)
        .transpose()
        .map_err(unread)?
        .unwrap_or_default();
    let entry = wb
        .session
        .function_entry(&function.function)
        .map(|i| &wb.session.list("functions")[i]);
    // Read the exact prototype sent to decomp, with its names/ precedence and image scope.
    // A second libc lookup could settle names that the displayed C never received.
    let declared = if matches!(shown, Shown::Export(_) | Shown::InImage { end: None, .. }) {
        wb.code
            .as_ref()
            .map(|code| {
                code.function_at(
                    &wb.session,
                    measured,
                    &Jump::Export {
                        address: c.address,
                        nids: vec![function.function.clone()],
                    },
                )
            })
            .transpose()
            .map_err(refused)?
            .flatten()
    } else {
        None
    };
    // Exported and imported objects among the globals no annotation names.
    let mut objects = BTreeMap::new();
    for token in c.lines.iter().flat_map(|l| &l.tokens) {
        let Some(Subject::Global { address }) = &token.subject else {
            continue;
        };
        if a.global_at(*address).is_none() && !objects.contains_key(address) {
            let object = wb.global_at(shown, *address).ok().and_then(|p| p.object);
            objects.insert(*address, object);
        }
    }
    // Held only from here: what is asked above can load a library, which registers its documents.
    let file = wb.session.read_annotations_file(measured).map_err(unread)?;
    let f = file.as_deref();
    let mut items = BTreeMap::<String, ReadingItem>::new();
    let mut put = |key: String, label: String, needs: Vec<Need>| {
        // Which variable a reason is of is said by `apply`, never by its name.
        let left_open = f
            .filter(|_| !key.starts_with(VARIABLE))
            .and_then(|f| {
                f.list("reading_open").iter().find(|e| {
                    e["function"]
                        .as_str()
                        .and_then(atlas_format::conventions::address)
                        == Some(c.address)
                        && e["item"].as_str() == Some(&key)
                        && atlas_choices::names::backed_parts("reading-open", e).contains("reason")
                })
            })
            .and_then(|e| e["reason"].as_str())
            .map(str::to_string);
        // Repeated uses stay open if any occurrence still needs a choice.
        let item = items.entry(key.clone()).or_insert(ReadingItem {
            key,
            label,
            needs: Vec::new(),
            left_open,
            stale: None,
        });
        for need in needs {
            if !item.needs.contains(&need) {
                item.needs.push(need);
            }
        }
    };
    // atl-107.56: why a parameter has not the name or the type a person's prototype gives it.
    let not_applied = |t: &atlas_api::Token, label: String| {
        if t.kind != TokenKind::Parameter {
            return label;
        }
        let name = t.text.trim_start_matches('&');
        let of_type = format!("not applied: the type of {name} in the prototype");
        let notes = &p.annotations;
        let why = notes.iter().find(|n| n.starts_with(&of_type)).or_else(|| {
            let whole = |n: &&String| n.starts_with("not applied: the prototype ");
            notes.iter().find(whole).filter(|_| !chosen(name))
        });
        match why {
            Some(why) => format!("{label} ({why})"),
            None => label,
        }
    };
    let param_named = |name: &str| {
        entry.is_some_and(|e| {
            e["params"].as_array().into_iter().flatten().any(|p| {
                p["name"].as_str() == Some(name)
                    && atlas_choices::names::backed_parts("param", p).contains("name")
            })
        }) || a
            .prototypes
            .get(&c.address)
            .is_some_and(|p| p.params.iter().any(|(_, n)| n == name))
    };
    let annotated_local = |text: &str| {
        let name = text.trim_start_matches('&');
        a.locals_of(c.address).find(|l| {
            l.name == name
                && f.is_some_and(|f| {
                    f.list("locals").iter().any(|e| {
                        e["function"]
                            .as_str()
                            .and_then(atlas_format::conventions::address)
                            == Some(c.address)
                            && e["name"].as_str() == Some(name)
                            && atlas_choices::names::backed_parts("param", e).contains("name")
                    })
                })
        })
    };
    let named_label = |t: &atlas_api::Token, annotated: bool| {
        let name = t.text.trim_start_matches('&');
        if !chosen(name) {
            return None;
        }
        if param_named(name) || annotated {
            return Some(t.text.clone());
        }
        libc_parameter(declared.as_ref().map(|f| &f.prototype), t).map(|d| {
            format!(
                "{} (libc's `{}`, {} {})",
                t.text, d.prototype, d.tree, d.page
            )
        })
    };
    for line in &c.lines {
        for t in &line.tokens {
            match &t.subject {
                Some(Subject::Global { address }) => {
                    let g = a.global_at(*address);
                    let global_backed = |part: &str| {
                        g.is_some_and(|g| {
                            f.is_some_and(|f| {
                                f.list("globals").iter().any(|e| {
                                    e["at"]
                                        .as_str()
                                        .and_then(atlas_format::conventions::address)
                                        == Some(g.at)
                                        && atlas_choices::names::backed_parts("global", e)
                                            .contains(part)
                                })
                            })
                        })
                    };
                    let mut needs = Vec::new();
                    if g.is_none_or(|g| !chosen(&g.name)) || !global_backed("name") {
                        needs.push(Need::Name);
                    }
                    if g.is_none_or(|g| {
                        g.scalar && g.ty.as_deref().is_none_or(|t| t.trim().is_empty())
                    }) || !global_backed("type")
                    {
                        needs.push(Need::Type);
                    }
                    // Exported/imported objects use the same names/ choices as their editor.
                    if let Some(Some(o)) = objects.get(address) {
                        needs.clear();
                        if !o.person || !chosen(&o.name) {
                            needs.push(Need::Name);
                        }
                        if o.ty.as_deref().is_none_or(|t| t.trim().is_empty()) {
                            needs.push(Need::Type);
                        }
                    }
                    put(
                        format!("global:{:#x}", g.map_or(*address, |g| g.at)),
                        g.map_or_else(|| t.text.clone(), |g| g.name.clone()),
                        needs,
                    );
                }
                Some(Subject::Local { storage }) => {
                    let local = annotated_local(&t.text);
                    let key = local.map_or_else(
                        || local_key(storage, None),
                        |l| local_key(&super::code::storage(&l.storage), l.range),
                    );
                    let label = named_label(t, local.is_some());
                    let named = label.is_some();
                    put(
                        key,
                        not_applied(t, label.unwrap_or_else(|| t.text.clone())),
                        if named { vec![] } else { vec![Need::Name] },
                    );
                }
                Some(Subject::Field { .. } | Subject::Call { .. } | Subject::Type { .. }) => {}
                _ if matches!(t.kind, TokenKind::Variable | TokenKind::Parameter)
                            // Ghidra prints the null pointer constant with Variable colouring.
                            && t.text != "NULL"
                            && !t.text.trim().is_empty() =>
                {
                    // Temporaries without storage still count; their generated spelling is
                    // the only identity the decompiler supplies. They may be left open explicitly.
                    let local = annotated_local(&t.text);
                    let label = named_label(t, local.is_some());
                    let named = label.is_some();
                    let key = local.map_or_else(
                        || format!("variable:{}", t.text),
                        |l| local_key(&super::code::storage(&l.storage), l.range),
                    );
                    put(
                        key,
                        not_applied(t, label.unwrap_or_else(|| t.text.clone())),
                        if named { vec![] } else { vec![Need::Name] },
                    );
                }
                _ => {}
            }
        }
    }
    // Reading needs the internal starts even while navigation from explicit images is refused.
    let addresses = references::function_addresses(&p);
    for address in addresses {
        if address != c.address
            || matches!(
                shown,
                Shown::Unexported { .. } | Shown::InImage { end: Some(_), .. }
            )
        {
            put_function(&mut put, &a, f, address);
        }
    }
    for item in wb.session.choice_reading(&function.function) {
        put(item.key, item.label, item.needs);
    }
    let variables = super::reading_open::apply(
        &mut items,
        f.map_or(&[], |f| f.list("reading_open")),
        c.address,
        &super::reading_open::fingerprints(&p),
        &has,
        known,
    );
    let saved = f.map_or(&[][..], |f| f.list("reading_open"));
    // Sorted, as the items are: the file's order is of its last save.
    let unlisted_reasons: BTreeSet<String> = super::reading_open::saved_keys(saved, c.address)
        .filter(|key| atlas_api::can_leave(key))
        .filter(|key| {
            let shown = match variables.of(key) {
                Some(Ok(now)) => now,
                _ => *key,
            };
            !items.get(shown).is_some_and(ReadingItem::has_reason)
        })
        .map(str::to_string)
        .collect();
    let reading = Reading {
        function: function.clone(),
        image: c.image.clone().unwrap_or_default(),
        address: c.address,
        items: items.into_values().collect(),
        unlisted_reasons: unlisted_reasons.into_iter().collect(),
    };
    Ok((reading, variables))
}

/// Only parameters of the function whose checked libc declaration supplied the C's names.
fn libc_parameter<'a>(
    prototype: Option<&'a Prototype>,
    token: &atlas_api::Token,
) -> Option<&'a atlas_decomp::ghidra_facts::LibcDeclaration> {
    let Prototype::Libc { declaration, .. } = prototype? else {
        return None;
    };
    (token.kind == TokenKind::Parameter
        && declaration
            .params
            .iter()
            .any(|(_, name)| name.as_deref() == Some(token.text.trim_start_matches('&'))))
    .then_some(declaration)
}

fn put_function(
    put: &mut impl FnMut(String, String, Vec<Need>),
    a: &Annotations,
    file: Option<&crate::annotations::File>,
    address: u64,
) {
    let mut needs = Vec::new();
    let name = a.labels.get(&address);
    let backed = file
        .and_then(|f| {
            f.list("functions").iter().find(|e| {
                e["address"]
                    .as_str()
                    .and_then(atlas_format::conventions::address)
                    == Some(address)
            })
        })
        .map(|e| atlas_choices::names::backed_parts("label", e))
        .unwrap_or_default();
    if name.is_none_or(|n| !chosen(n)) || !backed.contains("name") {
        needs.push(Need::Name);
    }
    if !a.prototypes.contains_key(&address) || !backed.contains("prototype") {
        needs.push(Need::Prototype);
    }
    if file
        .and_then(|f| f.description(address))
        .is_none_or(|(s, sources)| s.trim().is_empty() || sources.is_empty())
        || !backed.contains("doc")
    {
        needs.push(Need::Description);
    }
    put(
        format!("function:{address:#x}"),
        name.cloned().unwrap_or_else(|| format!("fn_{address:x}")),
        needs,
    );
}

/// The same open items for the offer and the current reading. Derived from the taken
/// values and their current evidence, so providing a source settles the item immediately.
pub(crate) fn choice_items(
    entry: &Map<String, Value>,
    structures: &[Map<String, Value>],
) -> Vec<atlas_api::ReadingItem> {
    fn walk(
        entry: &Map<String, Value>,
        what: &str,
        key: &str,
        label: &str,
        out: &mut Vec<atlas_api::ReadingItem>,
    ) {
        let value = Value::Object(entry.clone());
        let backed = names::backed_parts(what, &value);
        for part in names::parts_to_source(what, entry) {
            if !backed.contains(part) {
                out.push(atlas_api::ReadingItem {
                    key: format!("taken:{key}:{part}"),
                    label: atlas_api::words::taken_part(label, part),
                    needs: vec![atlas_api::ReadingNeed::ImageReading],
                    left_open: None,
                    stale: None,
                });
            }
        }
        if what == "structure" {
            for (position, binding) in names::unbacked_bindings(entry).into_iter().enumerate() {
                out.push(atlas_api::ReadingItem {
                    key: format!("taken:{key}:binding:{binding}"),
                    label: atlas_api::words::taken_part(
                        label,
                        &format!("layout binding {}", position + 2),
                    ),
                    needs: vec![atlas_api::ReadingNeed::ImageReading],
                    left_open: None,
                    stale: None,
                });
            }
        }
        for (section, child_kind, child_label) in [
            ("params", "param", "Argument"),
            ("fields", "field", "Field"),
            ("errors", "error", "Error"),
        ] {
            for (i, child) in entry
                .get(section)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .enumerate()
            {
                if let Some(child) = child.as_object() {
                    walk(
                        child,
                        child_kind,
                        &format!("{key}:{section}:{i}"),
                        &format!("{label} · {child_label} {}", i + 1),
                        out,
                    );
                }
            }
        }
        if let Some(arity) = entry.get("arity").and_then(Value::as_object) {
            walk(arity, "arity", &format!("{key}:arity"), label, out);
        }
    }
    let mut out = Vec::new();
    walk(entry, "function", "function", "Function", &mut out);
    for structure in structures {
        let name = structure
            .get("structure")
            .and_then(Value::as_str)
            .unwrap_or("?");
        walk(
            structure,
            "structure",
            &format!("structure:{name}"),
            &format!("Structure {name}"),
            &mut out,
        );
    }
    out
}

impl crate::Session {
    /// Evidence rows for the applicable function and the structures its layouts use.
    /// Resolve each binding through the editor's firmware/SDK-aware lookup, deduplicating
    /// structures bound to several arguments. Retained destination structures count too.
    pub fn choice_reading(&self, nid: &str) -> Vec<ReadingItem> {
        let Some(entry) = self
            .function_entry(nid)
            .and_then(|i| self.list("functions")[i].as_object())
        else {
            return Vec::new();
        };
        let structures = self
            .structure_entries_of_function(nid)
            .into_iter()
            .filter_map(|i| self.list("structures")[i].as_object().cloned())
            .collect::<Vec<_>>();
        choice_items(entry, &structures)
    }
}

impl Workbench {
    /// Trial the exact write used by a take, then ask the ordinary reading gate. No
    /// choices, dirty flags, revisions, selection or decompiler reader escape the trial.
    pub(crate) fn take_reading(
        &mut self,
        function: &FunctionId,
        offer: &crate::take::Offer,
        to: Option<&str>,
    ) -> Result<(atlas_api::TakeReading, bool), Refusal> {
        use atlas_api::TakeReading;
        let context = to
            .map(|to| self.session.begin_across(to))
            .transpose()
            .map_err(refused)?;
        let before = self.session.snapshot();
        let kept = self.kept();
        let reader = self.code.as_ref().map(|c| c.trial_reader());
        let result = (|| {
            self.session
                .write_take(&function.function, offer)
                .map_err(|r| refused(r.0))?;
            let shown = show(self, &function.library, &function.function)?;
            // Missing C cannot prove completeness. The names' evidence rows can still be
            // offered, through the same computation the gate uses when C is available.
            Ok(match reading(self, &shown, function) {
                Ok(reading) => {
                    let complete = reading.complete();
                    let open = reading.items.into_iter().filter(|i| !i.settled()).collect();
                    (TakeReading::Checked { open }, complete)
                }
                Err(_) => {
                    let open = self.session.choice_reading(&function.function);
                    (TakeReading::Unread { open }, false)
                }
            })
        })();
        self.session.restore(before);
        if let (Some(code), Some(reader)) = (&self.code, reader) {
            code.restore_reader(reader);
        }
        self.put_back(kept);
        if let (Some(to), Some(context)) = (to, context) {
            self.session.end_across(to, context).map_err(refused)?;
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn libc_names_settle_only_matching_parameters_of_a_checked_libc_prototype() {
        use atlas_decomp::ghidra_facts::LibcDeclaration;
        let declaration = LibcDeclaration {
            tree: "synthetic tree".into(),
            page: "synthetic.2:1".into(),
            returns: Some("int".into()),
            params: vec![("int".into(), Some("control".into()))],
            variadic: false,
            prototype: "int synthetic(int control)".into(),
        };
        let prototype = Prototype::Libc {
            line: String::new(),
            declaration: declaration.clone(),
            types: vec![],
            substituted: vec![],
        };
        let mut token = atlas_api::Token {
            text: "control".into(),
            kind: TokenKind::Parameter,
            subject: None,
            value: None,
            said: None,
        };
        assert_eq!(libc_parameter(Some(&prototype), &token), Some(&declaration));
        // Controls: a local with the same spelling, another parameter, no declaration,
        // and an internal function's prototype never acquire libc's source.
        token.kind = TokenKind::Variable;
        assert!(libc_parameter(Some(&prototype), &token).is_none());
        token.kind = TokenKind::Parameter;
        token.text = "another_name".into();
        assert!(libc_parameter(Some(&prototype), &token).is_none());
        token.text = "control".into();
        assert!(libc_parameter(None, &token).is_none());
        for prototype in [
            Prototype::Guess {
                why: "no checked declaration".into(),
            },
            Prototype::LibcUnchecked {
                line: String::new(),
                declaration: declaration.clone(),
                library: "libSynthetic".into(),
                types: vec![],
                substituted: vec![],
            },
            Prototype::Ours {
                from: atlas_decomp::ghidra_facts::From::Annotations,
                line: String::new(),
                declaration: atlas_decomp::ghidra_facts::Declared {
                    text: "int internal(int control)".into(),
                    signature: None,
                },
                substituted: vec![],
            },
        ] {
            assert!(libc_parameter(Some(&prototype), &token).is_none());
        }
    }

    /// Across-platform trials and writes use the destination's firmware and restore the
    /// viewer. Control: the source firmware picks the other, backed variant. Without C,
    /// even a fully backed names entry cannot prove readiness.
    #[test]
    fn take_trials_and_writes_select_the_destination_and_missing_c_never_proves_ready() {
        let nid = atlas_shared::nid("sceSyntheticTake");
        let key = format!("libSynthetic:{nid}:arg0");
        let measured = |platform: &str, firmware: &str| {
            json!({"library": "libSynthetic",
            "image": {"platform": platform, "firmware": firmware},
            "functions": {&nid: {}}, "structures": {&key: {}}})
        };
        let make = |platform: &str, firmware: &str, names: &Value| {
            let mut session = crate::Session::from_parts(
                crate::NamesPath::new(if platform == "ps4" {
                    "/tmp/atlas-take-reading/names/libSynthetic.yaml"
                } else {
                    "/tmp/atlas-take-reading/names/ps5/libSynthetic.yaml"
                })
                .unwrap(),
                measured(platform, firmware),
                Some(&names::write(names.as_object().unwrap(), "")),
            )
            .unwrap();
            // from_parts has no measured directory to select a platform/firmware from.
            session.lib.platform = platform.into();
            session.lib.reference = firmware.into();
            session.select_declared();
            session
        };
        let portable = json!({"kind": "freebsd", "commit": "synthetic", "at": "synthetic.h:1", "for": ["returns", "structure"]});
        let entry = json!({"function": "sceSyntheticTake", "returns": "int32_t", "sources": [portable.clone()]});
        let source = json!({"schema": names::SCHEMA, "library": "libSynthetic", "functions": [entry.clone()]});
        let destination = json!({"schema": names::SCHEMA, "library": "libSynthetic", "functions": [], "structures": [
            {"id":"str_77cb9bfdfc3b1f28fa3b41a1345caa4cb5b06d1e6c9d5f69cc36ef3e0af04016", "structure": "Current", "measured": key, "when": {"firmware": ["7.00"]}},
            {"id":"str_77cb9bfdfc3b1f28fa3b41a1345caa4cb5b06d1e6c9d5f69cc36ef3e0af04016", "structure": "Inactive", "measured": key, "when": {"firmware": ["11.00"]}, "sources": [portable]}
        ]});
        let mut session = make("ps4", "11.00", &source);
        session.across.insert(
            ("ps5".into(), "libSynthetic".into()),
            make("ps5", "7.00", &destination).lib,
        );
        // An unsaved library on the destination must win over the viewer's cached
        // failure for that import. Afterward the viewer must recover its own cache.
        session
            .others
            .get_mut()
            .insert("libNeighbor".into(), Err("viewer-only cache".into()));
        session.others.get_mut().insert(
            "libViewerOnly".into(),
            Err("must not cross platforms".into()),
        );
        let mut neighbor_names = source.clone();
        neighbor_names["library"] = json!("libNeighbor");
        let mut neighbor_measured = measured("ps5", "7.00");
        neighbor_measured["library"] = json!("libNeighbor");
        let neighbor = crate::Session::from_parts(
            crate::NamesPath::new("/tmp/atlas-take-reading/names/ps5/libNeighbor.yaml").unwrap(),
            neighbor_measured,
            Some(&names::write(neighbor_names.as_object().unwrap(), "")),
        )
        .unwrap();
        session
            .across
            .insert(("ps5".into(), "libNeighbor".into()), neighbor.lib);
        session.catalog = Some(crate::Catalog {
            names_dir: "/tmp/atlas-take-reading/names".into(),
            measured_dir: "/tmp/atlas-take-reading/measured/ps4".into(),
            hints_dir: None,
            base: (
                "/tmp/atlas-take-reading/measured".into(),
                "/tmp/atlas-take-reading/names".into(),
            ),
        });
        let mut wb = Workbench::new(session);
        let context = wb.session.begin_across("ps5").unwrap();
        assert!(!wb.session.others.borrow().contains_key("libViewerOnly"));
        let (_, neighbor_read) = wb.session.library_parts("libNeighbor").unwrap();
        assert_eq!(neighbor_read["library"], "libNeighbor");
        assert_eq!(neighbor_read["functions"], neighbor_names["functions"]);
        let catalog = wb.session.catalog.as_ref().unwrap();
        assert_eq!(
            catalog.measured_dir,
            PathBuf::from("/tmp/atlas-take-reading/measured/ps5")
        );
        assert_eq!(
            catalog.names_dir,
            PathBuf::from("/tmp/atlas-take-reading/names/ps5")
        );
        wb.session.end_across("ps5", context).unwrap();
        assert!(wb.session.others.borrow()["libNeighbor"].is_err());
        assert!(wb.session.others.borrow()["libViewerOnly"].is_err());
        assert!(wb.session.across_names("ps5").is_some());
        assert_eq!(
            wb.session.catalog.as_ref().unwrap().names_dir,
            PathBuf::from("/tmp/atlas-take-reading/names")
        );
        let selection = wb.session.selection().clone();
        let before = wb.session.edits();
        let revision = wb.session.revision();
        let mut entry = entry.as_object().unwrap().clone();
        entry.insert("from".into(), json!("ps4"));
        let offer = crate::take::Offer {
            entry,
            structures: vec![],
            identity_updates: Default::default(),
            there: atlas_api::EntryThere {
                holds: Default::default(),
                ready: true,
                here: atlas_api::HereHolds::Nothing,
                needs: vec![],
                reading: atlas_api::TakeReading::NotChecked,
            },
        };
        let function = FunctionId::base("libSynthetic", nid.clone());
        let (tried, complete) = wb.take_reading(&function, &offer, Some("ps5")).unwrap();
        assert!(!complete);
        let atlas_api::TakeReading::Unread { open: tried } = tried else {
            panic!("no C was read: {tried:?}")
        };
        assert_eq!(tried.len(), 1);
        assert!(tried[0].key.contains("Current"));
        assert_eq!(wb.session.selection(), &selection);
        let after = wb.session.edits();
        assert_eq!(after.names, before.names);
        assert_eq!(after.across, before.across);
        assert_eq!(after.dirty, before.dirty);
        assert_eq!(wb.session.revision(), revision);
        wb.session
            .on_across("ps5", |s| {
                s.write_take(&nid, &offer).unwrap();
                assert_eq!(s.choice_reading(&nid), tried);
                // Deliberately use the source selection: its inactive evidence cannot settle
                // the reading that the destination selection above left open.
                s.selection = selection.clone();
                assert!(s.choice_reading(&nid).is_empty());
            })
            .unwrap();
        assert_eq!(wb.session.selection(), &selection);
        wb.session
            .on_across("ps5", |s| {
                s.list_mut("structures").unwrap()[0]["sources"] = json!([{
                    "kind": "freebsd", "commit": "synthetic", "at": "synthetic.h:1", "for": ["structure"]
                }]);
            })
            .unwrap();
        let (items, complete) = wb.take_reading(&function, &offer, Some("ps5")).unwrap();
        assert_eq!(items, atlas_api::TakeReading::Unread { open: vec![] });
        assert!(!complete, "no C cannot prove a reading complete");
    }
}
