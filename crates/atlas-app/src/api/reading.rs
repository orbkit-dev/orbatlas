//! One reading computation for the GUI and submit_function.
use super::*;
use atlas_api::{Reading, ReadingItem, ReadingNeed as Need, Subject, TokenKind};
use atlas_choices::annotations::Annotations;

fn chosen(name: &str) -> bool {
    !name.trim().is_empty()
        && atlas_generate::site::ghidra(name).is_none()
        && name
            .strip_prefix("fn_")
            .is_none_or(|s| u64::from_str_radix(s, 16).is_err())
}

fn local_key(storage: &atlas_api::Storage, range: Option<(u64, u64)>) -> String {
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
        self.on_shown(&function.library, &function.function, |wb, shown| {
            let address = wb.shown_address(shown).map_err(unread)?;
            Ok(wb
                .session
                .shown_file()
                .into_iter()
                .flat_map(|f| f.list("reading_open"))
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

    pub(crate) fn reading_of(&self, function: &FunctionId) -> Result<Reading, Refusal> {
        let c = self.c_of(function)?;
        // A read-only corpus cannot acquire reasons or names through this session.
        if c.banner.is_some() {
            return Err(refused("this image is read only"));
        }
        self.on_shown(&function.library, &function.function, |wb, shown| {
            let measured = wb.session.shown_measured().map_err(unread)?;
            let a = wb
                .session
                .annotations_for(measured)
                .transpose()
                .map_err(unread)?
                .unwrap_or_default();
            let f = wb.session.shown_file();
            let mut items = BTreeMap::<String, ReadingItem>::new();
            let mut put = |key: String, label: String, needs: Vec<Need>| {
                let left_open = f
                    .and_then(|f| {
                        f.list("reading_open").iter().find(|e| {
                            e["function"]
                                .as_str()
                                .and_then(atlas_format::conventions::address)
                                == Some(c.address)
                                && e["item"].as_str() == Some(&key)
                                && atlas_choices::names::backed_parts("reading-open", e)
                                    .contains("reason")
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
                });
                for need in needs {
                    if !item.needs.contains(&need) {
                        item.needs.push(need);
                    }
                }
            };
            let entry = wb
                .session
                .function_entry(&function.function)
                .map(|i| &wb.session.list("functions")[i]);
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
                                    && atlas_choices::names::backed_parts("param", e)
                                        .contains("name")
                            })
                        })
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
                            if g.is_none() {
                                if let Ok(p) = wb.global_at(shown, *address) {
                                    if let Some(o) = p.object {
                                        needs.clear();
                                        if !o.person || !chosen(&o.name) {
                                            needs.push(Need::Name);
                                        }
                                        if o.ty.as_deref().is_none_or(|t| t.trim().is_empty()) {
                                            needs.push(Need::Type);
                                        }
                                    }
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
                            let name = t.text.trim_start_matches('&');
                            let named = chosen(name) && (param_named(name) || local.is_some());
                            put(
                                key,
                                t.text.clone(),
                                if named { vec![] } else { vec![Need::Name] },
                            );
                        }
                        Some(
                            Subject::Field { .. } | Subject::Call { .. } | Subject::Type { .. },
                        ) => {}
                        _ if matches!(t.kind, TokenKind::Variable | TokenKind::Parameter)
                            // Ghidra prints the null pointer constant with Variable colouring.
                            && t.text != "NULL"
                            && !t.text.trim().is_empty() =>
                        {
                            // Temporaries without storage still count; their generated spelling is
                            // the only identity the decompiler supplies. They may be left open explicitly.
                            let local = annotated_local(&t.text);
                            let name = t.text.trim_start_matches('&');
                            let named = chosen(name) && (param_named(name) || local.is_some());
                            let key = local.map_or_else(
                                || format!("variable:{}", t.text),
                                |l| local_key(&super::code::storage(&l.storage), l.range),
                            );
                            put(
                                key,
                                t.text.clone(),
                                if named { vec![] } else { vec![Need::Name] },
                            );
                        }
                        _ => {}
                    }
                }
            }
            for address in references::function_addresses(&c, &function.library) {
                if address != c.address || matches!(shown, Shown::Unexported { .. }) {
                    put_function(&mut put, &a, wb, address);
                }
            }
            if let Some(entry) = entry.and_then(Value::as_object) {
                let structures = wb
                    .session
                    .list("structures")
                    .iter()
                    .filter(|s| {
                        atlas_choices::names::bound_keys(s)
                            .iter()
                            .any(|k| k.split(':').nth(1) == Some(&function.function))
                    })
                    .filter_map(|s| s.as_object().cloned())
                    .collect::<Vec<_>>();
                for item in crate::take::reading_items(entry, &structures) {
                    put(item.key, item.label, item.needs);
                }
            }
            Ok(Reading {
                function: function.clone(),
                image: c.image.clone().unwrap_or_default(),
                address: c.address,
                items: items.into_values().collect(),
            })
        })
    }
}

fn put_function(
    put: &mut impl FnMut(String, String, Vec<Need>),
    a: &Annotations,
    wb: &Workbench,
    address: u64,
) {
    let mut needs = Vec::new();
    let name = a.labels.get(&address);
    let backed = wb
        .session
        .shown_file()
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
    if wb
        .session
        .description(address)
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
