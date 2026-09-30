//! ATL-2.1: serve's answer to one command of each edit atlas-api has, recorded for atlas-fake.
//!
//! Each command is asked of the recording's state: serve's session is discarded before it, so no
//! answer rests on another's edit. A command is one or more of serve's requests (a local's name
//! and then its type, a value and then its source); the first that is refused is the answer. serve
//! runs in the scratch project spike.rs makes, so a save writes the copy, never the owner's files.

use std::path::Path;

use atlas_api::{
    CarrySection, CustomizeLocal, Edit, FormFor, Part, Refusal, Source, Storage, Subject,
};
use atlas_fake::Recording;
use serde_json::{json, Value};

use crate::spike::{pct, Serve, LIBRARY_RECORDED as LIBRARY, NID_RECORDED as NID};

/// One of serve's requests, and the field of the command a refusal with no field of its own is
/// about.
struct Req {
    path: String,
    body: Value,
    field: Option<&'static str>,
}

struct Plan {
    edit: Edit,
    /// Made first, and not the answer: the edit a save or a discard acts on.
    setup: Vec<Req>,
    reqs: Vec<Req>,
}

fn function_path(route: &str) -> String {
    format!("/api/libraries/{LIBRARY}/functions/{NID}/{route}")
}

fn req(route: &str, body: Value, field: Option<&'static str>) -> Req {
    Req {
        path: function_path(route),
        body,
        field,
    }
}

fn pick(source: &Source) -> Value {
    serde_json::to_value(source).unwrap_or(Value::Null)
}

pub fn storage_json(s: &Storage) -> Value {
    match s {
        Storage::Register { register, at } => json!({"register": register, "at": at}),
        Storage::Stack { offset } => json!({"stack": offset}),
    }
}

/// A value and its source in one edit (`.../sourced`).
fn sourced(target: Value, text: &str, source: &Source, field: &'static str) -> Req {
    req(
        "sourced",
        json!({"target": target, "text": text, "source": pick(source), "also": []}),
        Some(field),
    )
}

/// Customize variable as serve takes it: the name, then the type where it changed, each part
/// with the source (`.../annotate`, the local by its storage).
fn local_reqs(address: u64, was_ty: &str, was_array: Option<u32>, c: &CustomizeLocal) -> Vec<Req> {
    let target = |part: &str| {
        json!({"kind": "local", "function": address,
               "storage": storage_json(&c.local.storage), "part": part})
    };
    let mut reqs = vec![req(
        "annotate",
        json!({"target": target("name"), "text": c.name, "source": pick(&c.source)}),
        Some("name"),
    )];
    if c.ty != was_ty || c.array != was_array {
        reqs.push(req(
            "annotate",
            json!({"target": target("type"), "text": c.declared(), "source": pick(&c.source)}),
            Some("type"),
        ));
    }
    reqs
}

fn plans(r: &Recording, serve: &Serve) -> Result<Vec<Plan>, String> {
    let c = r.c.first().ok_or("the recording holds no C")?;
    let function = c.function.clone();
    let address = c.address;
    let first = r
        .forms
        .iter()
        .find(|f| f.local.function == function)
        .ok_or("the recording holds no local's form")?;
    let image = match &first.source.pick {
        Source::Reading { image, .. } => image.clone(),
        _ => format!("{LIBRARY}.sprx"),
    };
    let read = Source::Reading {
        image,
        at: format!("{address:#x}"),
    };
    let mut plans = Vec::new();
    let local = |c2: CustomizeLocal, form: &atlas_api::CustomizeForm| Plan {
        reqs: local_reqs(address, &form.ty, form.array, &c2),
        edit: Edit::Local(c2),
        setup: vec![],
    };
    for (k, form) in r
        .forms
        .iter()
        .filter(|f| f.local.function == function)
        .enumerate()
    {
        plans.push(local(
            CustomizeLocal {
                local: form.local.clone(),
                name: format!("atlas_local_{k}"),
                ty: form.ty.clone(),
                array: form.array,
                source: form.source.pick.clone(),
            },
            form,
        ));
    }
    if let Some(form) = r
        .forms
        .iter()
        .find(|f| f.local.function == function && f.array.is_some())
    {
        plans.push(local(
            CustomizeLocal {
                local: form.local.clone(),
                name: "atlas_bytes".into(),
                ty: "uint8_t".into(),
                array: form.array,
                source: form.source.pick.clone(),
            },
            form,
        ));
    }
    let base = CustomizeLocal {
        local: first.local.clone(),
        name: first.name.clone(),
        ty: first.ty.clone(),
        array: first.array,
        source: first.source.pick.clone(),
    };
    // Refused: a name that is no C identifier; a type given to a local not named yet.
    plans.push(local(
        CustomizeLocal {
            name: "1bad".into(),
            ..base.clone()
        },
        first,
    ));
    plans.push(local(
        CustomizeLocal {
            ty: "uint64_t".into(),
            array: None,
            ..base.clone()
        },
        first,
    ));

    // names/
    for name in [c.name.clone(), format!("{}Wrong", c.name)] {
        plans.push(Plan {
            edit: Edit::FunctionName {
                function: function.clone(),
                name: name.clone(),
            },
            setup: vec![],
            reqs: vec![req(
                "commit",
                json!({"target": {"kind": "function_name"}, "text": name}),
                Some("name"),
            )],
        });
    }
    for (part, text) in [(Part::Name, "atlas_param"), (Part::Type, "void *")] {
        let p = match part {
            Part::Name => "name",
            Part::Type => "type",
        };
        plans.push(Plan {
            edit: Edit::Param {
                function: function.clone(),
                index: 0,
                part,
                text: text.into(),
                source: read.clone(),
                also: vec![],
            },
            setup: vec![],
            reqs: vec![sourced(
                json!({"kind": "param", "index": 0, "part": p}),
                text,
                &read,
                "text",
            )],
        });
    }
    plans.push(Plan {
        edit: Edit::Returns {
            function: function.clone(),
            ty: "int32_t".into(),
            source: read.clone(),
            also: vec![],
        },
        setup: vec![],
        reqs: vec![
            req(
                "commit",
                json!({"target": {"kind": "returns"}, "text": "int32_t"}),
                Some("ty"),
            ),
            sourced(
                json!({"kind": "source", "what": "function", "part": "returns"}),
                "",
                &read,
                "source",
            ),
        ],
    });
    let bad = Source::Reading {
        image: format!("{LIBRARY}.sprx"),
        at: "zz".into(),
    };
    for source in [read.clone(), bad] {
        plans.push(Plan {
            edit: Edit::Doc {
                function: function.clone(),
                param: None,
                text: "atlas: a doc.".into(),
                source: source.clone(),
                also: vec![],
            },
            setup: vec![],
            reqs: vec![sourced(
                json!({"kind": "doc"}),
                "atlas: a doc.",
                &source,
                "text",
            )],
        });
    }
    plans.push(Plan {
        edit: Edit::Error {
            function: function.clone(),
            code: "SCE_RANDOM_ERROR_ATLAS".into(),
            text: "atlas: an error.".into(),
            source: read.clone(),
            also: vec![],
        },
        setup: vec![],
        reqs: vec![sourced(
            json!({"kind": "error"}),
            "SCE_RANDOM_ERROR_ATLAS atlas: an error.",
            &read,
            "text",
        )],
    });
    let page = atlas_api::PageId {
        name: "getrandom".into(),
        section: "2".into(),
    };
    plans.push(Plan {
        edit: Edit::FreebsdPage {
            function: function.clone(),
            page: page.clone(),
            source: read.clone(),
            also: vec![],
        },
        setup: vec![],
        reqs: vec![
            req(
                "commit",
                json!({"target": {"kind": "freebsd_page"},
                       "text": format!("{}({})", page.name, page.section)}),
                Some("page"),
            ),
            sourced(
                json!({"kind": "source", "what": "function", "part": "freebsd_page"}),
                "",
                &read,
                "source",
            ),
        ],
    });

    // arity
    let (status, body) = serve.get(&function_path("arity"))?;
    if status != 200 {
        return Err(format!("arity: {status} {body}"));
    }
    let arity: Value = serde_json::from_str(&body).map_err(|e| format!("arity: {e}"))?;
    let values: Vec<u32> = arity["values"]
        .as_array()
        .map(|v| {
            v.iter()
                .filter_map(|v| v.as_u64().map(|v| v as u32))
                .collect()
        })
        .unwrap_or_default();
    let beyond = values.iter().max().map_or(7, |m| m + 1);
    for n in values.first().copied().into_iter().chain([beyond]) {
        plans.push(Plan {
            edit: Edit::Arity {
                function: function.clone(),
                arity: n,
                source: read.clone(),
                also: vec![],
            },
            setup: vec![],
            reqs: vec![sourced(
                json!({"kind": "arity"}),
                &n.to_string(),
                &read,
                "arity",
            )],
        });
    }

    // carry
    plans.push(Plan {
        edit: Edit::Carry {
            function: function.clone(),
            section: CarrySection::Description,
            carried: true,
        },
        setup: vec![],
        reqs: vec![req("carry/description", Value::Null, None)],
    });

    // structures, by a layout key of the function's first parameter
    let layout = format!("{LIBRARY}:{NID}:arg0");
    let layout_path =
        |route: &str| format!("/api/libraries/{LIBRARY}/layouts/{}/{route}", pct(&layout));
    plans.push(Plan {
        edit: Edit::Structure {
            layout: layout.clone(),
            name: "atlas_struct".into(),
            source: read.clone(),
        },
        setup: vec![],
        reqs: vec![Req {
            path: layout_path("commit"),
            body: json!({"target": {"kind": "structure_name"}, "text": "atlas_struct"}),
            field: Some("name"),
        }],
    });
    plans.push(Plan {
        edit: Edit::Field {
            layout: layout.clone(),
            index: 0,
            part: Part::Name,
            text: "atlas_field".into(),
            source: read.clone(),
        },
        setup: vec![],
        reqs: vec![Req {
            path: layout_path("commit"),
            body: json!({"target": {"kind": "field", "index": 0, "part": "name"},
                         "text": "atlas_field"}),
            field: Some("text"),
        }],
    });

    // ATL-2.5: a filler split and a field merged, of the same layout
    plans.push(Plan {
        edit: Edit::Split {
            layout: layout.clone(),
            at: 4,
        },
        setup: vec![],
        reqs: vec![Req {
            path: layout_path("split"),
            body: json!({"at": 4}),
            field: Some("at"),
        }],
    });
    plans.push(Plan {
        edit: Edit::Merge {
            layout: layout.clone(),
            index: 0,
        },
        setup: vec![],
        reqs: vec![Req {
            path: layout_path("merge"),
            body: json!({"index": 0}),
            field: Some("index"),
        }],
    });

    // annotations/: a label of the first unexported call, else of the function shown
    let unexported = c.lines.iter().enumerate().find_map(|(i, l)| {
        l.calls.iter().find_map(|call| {
            let f = call.target.as_ref()?;
            let a = u64::from_str_radix(f.function.strip_prefix("fn_")?, 16).ok()?;
            Some((i, a))
        })
    });
    let (label_line, label_at) = match unexported {
        Some((i, a)) => (json!(i), a),
        None => (Value::Null, address),
    };
    plans.push(Plan {
        edit: Edit::Label {
            function: function.clone(),
            address: label_at,
            name: "atlas_label".into(),
            source: read.clone(),
        },
        setup: vec![],
        reqs: vec![req(
            "label",
            json!({"view": "c", "line": label_line, "text": "atlas_label", "source": pick(&read)}),
            None,
        )],
    });
    let global = c
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find_map(|t| match t.subject {
            Some(Subject::Global { address }) => Some(address),
            _ => None,
        })
        // No token names a data address: the function's own, which serve refuses as data.
        .unwrap_or(address);
    {
        let at = global;
        plans.push(Plan {
            edit: Edit::Global {
                function: function.clone(),
                at,
                size: 8,
                name: "atlas_global".into(),
                source: read.clone(),
            },
            setup: vec![],
            reqs: vec![req(
                "annotate",
                json!({"target": {"kind": "global", "at": at, "size": 8},
                       "text": "atlas_global", "source": pick(&read)}),
                None,
            )],
        });
    }

    // ATL-2.5: a scalar over the global's first bytes, and a field of the structure laid there
    plans.push(Plan {
        edit: Edit::GlobalScalar {
            function: function.clone(),
            at: global,
            size: 4,
            part: Part::Name,
            text: "atlas_scalar".into(),
            source: read.clone(),
        },
        setup: vec![],
        reqs: vec![req(
            "annotate",
            json!({"target": {"kind": "global_scalar", "at": global, "size": 4, "part": "name"},
                   "text": "atlas_scalar", "source": pick(&read)}),
            Some("name"),
        )],
    });
    plans.push(Plan {
        edit: Edit::GlobalField {
            function: function.clone(),
            at: global,
            offset: 0,
            size: 4,
            part: Part::Name,
            text: "atlas_member".into(),
            source: read.clone(),
        },
        setup: vec![],
        reqs: vec![req(
            "annotate",
            json!({"target": {"kind": "global_field", "at": global, "offset": 0, "size": 4,
                              "part": "name"},
                   "text": "atlas_member", "source": pick(&read)}),
            Some("name"),
        )],
    });

    // constants
    plans.push(Plan {
        edit: Edit::ConstantValue {
            library: LIBRARY.into(),
            set: "atlas_set".into(),
            value: 1,
            name: "SCE_RANDOM_ATLAS".into(),
            source: read.clone(),
        },
        setup: vec![],
        reqs: vec![Req {
            path: format!("/api/libraries/{LIBRARY}/constants/atlas_set"),
            body: json!({"edit": "value", "value": 1, "name": "SCE_RANDOM_ATLAS",
                         "source": pick(&read)}),
            field: None,
        }],
    });

    plans.extend(function_view_plans(r)?);
    plans.extend(see_also_plans(r));
    // ATL-2.6: every other edit of a set, each over a set made first
    let set_path = format!("/api/libraries/{LIBRARY}/constants/atlas_set");
    let set_req = |body: Value| Req {
        path: set_path.clone(),
        body,
        field: None,
    };
    let make = || vec![set_req(json!({"edit": "new", "kind": "enum"}))];
    let family = atlas_api::Family {
        tree: "11".into(),
        header: "sys/sys/time.h".into(),
        prefix: "CLOCK_".into(),
    };
    let ty = atlas_api::BindTarget::Type {
        ty: "atlas_t".into(),
    };
    let set_plans = [
        (
            Edit::ConstantNew {
                library: LIBRARY.into(),
                set: "atlas_set".into(),
                kind: atlas_api::SetKind::Enum,
            },
            vec![],
            json!({"edit": "new", "kind": "enum"}),
        ),
        (
            Edit::ConstantKind {
                library: LIBRARY.into(),
                set: "atlas_set".into(),
                kind: atlas_api::SetKind::Flags,
            },
            make(),
            json!({"edit": "kind", "kind": "flags"}),
        ),
        (
            Edit::ConstantFrom {
                library: LIBRARY.into(),
                set: "atlas_set".into(),
                from: Some(family.clone()),
            },
            make(),
            json!({"edit": "from", "tree": family.tree, "header": family.header,
                   "prefix": family.prefix}),
        ),
        (
            Edit::ConstantRemoveValue {
                library: LIBRARY.into(),
                set: "atlas_set".into(),
                value: 1,
            },
            make(),
            json!({"edit": "remove-value", "value": 1}),
        ),
        (
            Edit::ConstantBind {
                library: LIBRARY.into(),
                set: "atlas_set".into(),
                target: ty.clone(),
                source: read.clone(),
            },
            make(),
            json!({"edit": "bind", "type": "atlas_t", "source": pick(&read)}),
        ),
        (
            Edit::ConstantUnbind {
                library: LIBRARY.into(),
                set: "atlas_set".into(),
                target: ty,
            },
            make(),
            json!({"edit": "unbind", "type": "atlas_t"}),
        ),
        (
            Edit::ConstantRemove {
                library: LIBRARY.into(),
                set: "atlas_set".into(),
            },
            make(),
            json!({"edit": "remove"}),
        ),
    ];
    for (edit, setup, body) in set_plans {
        plans.push(Plan {
            edit,
            setup,
            reqs: vec![set_req(body)],
        });
    }
    plans.extend(code_view_plans(r, first)?);

    // save and discard, each over the first local named
    let first_edit = CustomizeLocal {
        name: "atlas_local_0".into(),
        ..base
    };
    for edit in [Edit::Save { confirmed: vec![] }, Edit::Discard] {
        let (path, body) = match &edit {
            Edit::Save { confirmed } => ("/api/save", json!({ "confirmed": confirmed })),
            _ => ("/api/discard", Value::Null),
        };
        plans.push(Plan {
            edit,
            setup: local_reqs(address, &first.ty, first.array, &first_edit),
            reqs: vec![Req {
                path: path.into(),
                body,
                field: None,
            }],
        });
    }
    Ok(plans)
}

/// ATL-2.3: an edit of each part the function view fills in, of each function recorded whole
/// after the first, with the pick its source form offers first and the texts atlas_fake::typed
/// names; one refused on its pick; one backing another part too; each paragraph and section of
/// FreeBSD's page toggled.
fn function_view_plans(r: &Recording) -> Result<Vec<Plan>, String> {
    use atlas_fake::typed;
    let mut plans = Vec::new();
    let v = &r.function_views;
    for (of, form) in &v.source_forms {
        let (FormFor::Part { function, part }, Ok(form)) = (of, form) else {
            continue;
        };
        if Some(function) == r.functions.first().map(|(f, _)| f) {
            continue;
        }
        let path = |route: &str| crate::spike::route_of(function, route);
        let Some(pick) = crate::function_views::first_pick(form) else {
            continue;
        };
        // A pick the form offers first that writes no source is not recorded as an edit.
        let Ok(source) = Source::from_pick(&pick) else {
            continue;
        };
        let sourced_at = |target: Value,
                          text: &str,
                          source: &Source,
                          also: &[String],
                          field: &'static str| Req {
            path: path("sourced"),
            body: json!({"target": target, "text": text, "source": pick_json(source), "also": also}),
            field: Some(field),
        };
        let mut add = |edit: Edit, reqs: Vec<Req>| {
            plans.push(Plan {
                edit,
                setup: vec![],
                reqs,
            })
        };
        let param = part
            .split_once('.')
            .and_then(|(i, p)| Some((i.parse::<usize>().ok()?, p)));
        match (part.as_str(), param) {
            ("doc", _) => {
                let bad = {
                    let mut p = form
                        .kinds
                        .iter()
                        .find(|k| k.kind == "reading")
                        .map(crate::function_views::default_pick)
                        .unwrap_or_default();
                    p.insert("at".into(), "zz".into());
                    p
                };
                add(
                    Edit::Doc {
                        function: function.clone(),
                        param: None,
                        text: typed::DOC.into(),
                        source: source.clone(),
                        also: vec![],
                    },
                    vec![sourced_at(
                        json!({"kind": "doc"}),
                        typed::DOC,
                        &source,
                        &[],
                        "text",
                    )],
                );
                let kind = pick.get("kind").cloned().unwrap_or_default();
                if let Some(back) = form.backs.iter().find(|b| b.kinds.contains(&kind)) {
                    let also = vec![back.id.clone()];
                    add(
                        Edit::Doc {
                            function: function.clone(),
                            param: None,
                            text: typed::DOC.into(),
                            source: source.clone(),
                            also: also.clone(),
                        },
                        vec![sourced_at(
                            json!({"kind": "doc"}),
                            typed::DOC,
                            &source,
                            &also,
                            "text",
                        )],
                    );
                }
                if let Ok(bad) = Source::from_pick(&bad) {
                    add(
                        Edit::Doc {
                            function: function.clone(),
                            param: None,
                            text: typed::DOC.into(),
                            source: bad.clone(),
                            also: vec![],
                        },
                        vec![sourced_at(
                            json!({"kind": "doc"}),
                            typed::DOC,
                            &bad,
                            &[],
                            "text",
                        )],
                    );
                }
            }
            ("errors", _) => add(
                Edit::Error {
                    function: function.clone(),
                    code: typed::ERROR_CODE.into(),
                    text: typed::ERROR_TEXT.into(),
                    source: source.clone(),
                    also: vec![],
                },
                vec![sourced_at(
                    json!({"kind": "error"}),
                    &format!("{} {}", typed::ERROR_CODE, typed::ERROR_TEXT),
                    &source,
                    &[],
                    "text",
                )],
            ),
            ("arity", _) => {
                for n in typed::ARITIES {
                    add(
                        Edit::Arity {
                            function: function.clone(),
                            arity: *n,
                            source: source.clone(),
                            also: vec![],
                        },
                        vec![sourced_at(
                            json!({"kind": "arity"}),
                            &n.to_string(),
                            &source,
                            &[],
                            "arity",
                        )],
                    );
                }
            }
            ("returns", _) => add(
                Edit::Returns {
                    function: function.clone(),
                    ty: typed::RETURNS.into(),
                    source: source.clone(),
                    also: vec![],
                },
                vec![
                    Req {
                        path: path("commit"),
                        body: json!({"target": {"kind": "returns"}, "text": typed::RETURNS}),
                        field: Some("ty"),
                    },
                    sourced_at(
                        json!({"kind": "source", "what": "function", "part": "returns"}),
                        "",
                        &source,
                        &[],
                        "source",
                    ),
                ],
            ),
            (_, Some((index, p))) => {
                let (part, word, text) = match p {
                    "name" => (Part::Name, "name", typed::PARAM_NAME),
                    _ => (Part::Type, "type", typed::PARAM_TYPE),
                };
                add(
                    Edit::Param {
                        function: function.clone(),
                        index,
                        part,
                        text: text.into(),
                        source: source.clone(),
                        also: vec![],
                    },
                    vec![sourced_at(
                        json!({"kind": "param", "index": index, "part": word}),
                        text,
                        &source,
                        &[],
                        "text",
                    )],
                );
            }
            _ => {}
        }
    }
    for (function, carry) in &v.carries {
        let Ok(carry) = carry else { continue };
        if Some(function) == r.functions.first().map(|(f, _)| f) {
            continue;
        }
        for s in &carry.sections {
            let slug = match s.section {
                CarrySection::Description => "description",
                CarrySection::ReturnValues => "return-values",
                CarrySection::Errors => "errors",
            };
            plans.push(Plan {
                edit: Edit::Carry {
                    function: function.clone(),
                    section: s.section,
                    carried: !s.carried,
                },
                setup: vec![],
                reqs: vec![Req {
                    path: crate::spike::route_of(function, &format!("carry/{slug}")),
                    body: Value::Null,
                    field: None,
                }],
            });
            for p in &s.paragraphs {
                plans.push(Plan {
                    edit: Edit::Paragraph {
                        function: function.clone(),
                        section: s.section,
                        paragraph: p.id.clone(),
                        ticked: !p.ticked,
                    },
                    setup: vec![],
                    reqs: vec![Req {
                        path: crate::spike::route_of(
                            function,
                            &format!("carry/{slug}/paragraphs/{}", p.id),
                        ),
                        body: Value::Null,
                        field: None,
                    }],
                });
            }
        }
    }
    Ok(plans)
}

/// ATL-2.4: each value of the first function's merged variables named alone; a structure of
/// its image, and its first local typed as it; its first local with the first source its form
/// in annotations/ offers; the structure over the first global the functions read, and its
/// field.
/// SEE ALSO and ready (ATL-2.9), of each function whose steps have them: a page proposed added,
/// a page typed added and then removed, and ready turned the other way. serve toggles both; each
/// is recorded in the one direction the recording's state gives it, so the fake refuses the other.
fn see_also_plans(r: &Recording) -> Vec<Plan> {
    use atlas_fake::typed;
    let mut plans = Vec::new();
    let mut seen = Vec::new();
    let named = |f: &atlas_api::FunctionId| {
        r.function_views.fill_ins.iter().any(|(at, fill)| {
            at.function == *f
                && fill.as_ref().is_ok_and(|fill| {
                    fill.fields.iter().any(|x| {
                        x.of == atlas_api::FieldOf::Name
                            && x.value.first().is_some_and(|v| !v.is_empty())
                    })
                })
        })
    };
    for (at, fill) in &r.function_views.fill_ins {
        let Ok(fill) = fill else { continue };
        let f = &at.function;
        let commit = |page: &str| Req {
            path: crate::spike::route_of(f, "commit"),
            body: json!({"target": {"kind": "see_also"}, "text": page}),
            field: Some("page"),
        };
        if let Some(s) = &fill.see_also {
            if seen.contains(&(f.clone(), "see_also")) {
                continue;
            }
            seen.push((f.clone(), "see_also"));
            if let Some(page) = s.proposed.first() {
                plans.push(Plan {
                    edit: Edit::SeeAlso {
                        function: f.clone(),
                        page: page.clone(),
                        listed: true,
                    },
                    setup: vec![],
                    reqs: vec![commit(page)],
                });
                // Removed again once added, where the function is named (serve adds nothing to
                // an unnamed one, and a refused setup is no state to record from).
                if named(f) {
                    plans.push(Plan {
                        edit: Edit::SeeAlso {
                            function: f.clone(),
                            page: page.clone(),
                            listed: false,
                        },
                        setup: vec![commit(page)],
                        reqs: vec![commit(page)],
                    });
                }
            }
            if let Some(page) = s.listed.first() {
                plans.push(Plan {
                    edit: Edit::SeeAlso {
                        function: f.clone(),
                        page: page.clone(),
                        listed: false,
                    },
                    setup: vec![],
                    reqs: vec![commit(page)],
                });
            }
            if !s.listed.iter().any(|p| p == typed::SEE_ALSO) {
                plans.push(Plan {
                    edit: Edit::SeeAlso {
                        function: f.clone(),
                        page: typed::SEE_ALSO.into(),
                        listed: true,
                    },
                    setup: vec![],
                    reqs: vec![commit(typed::SEE_ALSO)],
                });
            }
        }
        if let Some(ready) = fill.ready {
            if seen.contains(&(f.clone(), "ready")) {
                continue;
            }
            seen.push((f.clone(), "ready"));
            plans.push(Plan {
                edit: Edit::Ready {
                    function: f.clone(),
                    ready: !ready,
                },
                setup: vec![],
                reqs: vec![Req {
                    path: crate::spike::route_of(f, "ready"),
                    body: Value::Null,
                    field: None,
                }],
            });
        }
    }
    plans
}

fn code_view_plans(r: &Recording, first: &atlas_api::CustomizeForm) -> Result<Vec<Plan>, String> {
    use atlas_fake::typed;
    let mut plans = Vec::new();
    let c = r.c.first().ok_or("the recording holds no C")?;
    let function = c.function.clone();
    let source = first.source.pick.clone();
    for (k, v) in c.values.iter().enumerate() {
        let Some(storage) = &v.storage else { continue };
        let at = c.lines.iter().enumerate().find_map(|(i, l)| {
            l.tokens
                .iter()
                .position(|t| t.value == Some(k))
                .map(|j| (i, j, l.tokens[j].clone()))
        });
        let Some((i, j, t)) = at else { continue };
        let pick = match &t.subject {
            Some(Subject::Local { storage: s }) => r
                .forms
                .iter()
                .find(|f| f.local.function == function && f.local.storage == *s)
                .map(|f| f.source.pick.clone())
                .unwrap_or_else(|| source.clone()),
            _ => source.clone(),
        };
        plans.push(Plan {
            edit: Edit::Value {
                function: function.clone(),
                storage: storage.clone(),
                name: typed::value(k),
                source: pick.clone(),
            },
            setup: vec![],
            reqs: vec![req(
                "c/local",
                json!({"line": i, "token": j, "part": "name", "text": typed::value(k),
                       "value": true, "expect": t.text, "source": pick_json(&pick)}),
                Some("name"),
            )],
        });
    }
    let structure = req(
        "annotate",
        json!({"target": {"kind": "structure", "size": typed::IMAGE_STRUCTURE_SIZE},
               "text": typed::IMAGE_STRUCTURE, "source": pick_json(&source)}),
        Some("name"),
    );
    plans.push(Plan {
        edit: Edit::ImageStructure {
            function: function.clone(),
            name: typed::IMAGE_STRUCTURE.into(),
            size: typed::IMAGE_STRUCTURE_SIZE,
            source: source.clone(),
        },
        setup: vec![],
        reqs: vec![structure],
    });
    let typed_as = CustomizeLocal {
        local: first.local.clone(),
        name: typed::local(0),
        ty: format!("struct {}", typed::IMAGE_STRUCTURE),
        array: None,
        source: source.clone(),
    };
    plans.push(Plan {
        reqs: local_reqs(c.address, &first.ty, first.array, &typed_as),
        edit: Edit::Local(typed_as),
        setup: vec![req(
            "annotate",
            json!({"target": {"kind": "structure", "size": typed::IMAGE_STRUCTURE_SIZE},
                   "text": typed::IMAGE_STRUCTURE, "source": pick_json(&source)}),
            None,
        )],
    });
    let local_form = r
        .function_views
        .source_forms
        .iter()
        .find_map(|(of, f)| match (of, f) {
            (
                FormFor::Local {
                    local,
                    part: Part::Name,
                },
                Ok(f),
            ) if *local == first.local => Some(f),
            _ => None,
        });
    if let Some(pick) = local_form.and_then(crate::function_views::first_pick) {
        if let Ok(other) = Source::from_pick(&pick) {
            if other != source {
                let named = CustomizeLocal {
                    local: first.local.clone(),
                    name: typed::local(0),
                    ty: first.ty.clone(),
                    array: first.array,
                    source: other,
                };
                plans.push(Plan {
                    reqs: local_reqs(c.address, &first.ty, first.array, &named),
                    edit: Edit::Local(named),
                    setup: vec![],
                });
            }
        }
    }
    let global = r
        .code_views
        .globals
        .iter()
        .find_map(|(at, g)| Some((at, g.as_ref().ok()?)));
    if let Some((at, g)) = global {
        if let Some(src) = &g.source {
            let path = |route: &str| crate::spike::route_of(&at.function, route);
            let structure = Req {
                path: path("annotate"),
                body: json!({"target": {"kind": "global", "at": g.start, "size": g.size},
                             "text": typed::GLOBAL, "source": pick_json(&src.pick)}),
                field: Some("name"),
            };
            plans.push(Plan {
                edit: Edit::Global {
                    function: at.function.clone(),
                    at: g.start,
                    size: g.size,
                    name: typed::GLOBAL.into(),
                    source: src.pick.clone(),
                },
                setup: vec![],
                reqs: vec![structure],
            });
            let width = g.width.unwrap_or(8);
            plans.push(Plan {
                edit: Edit::GlobalField {
                    function: at.function.clone(),
                    at: g.start,
                    offset: g.offset,
                    size: width,
                    part: Part::Name,
                    text: typed::GLOBAL_FIELD.into(),
                    source: src.pick.clone(),
                },
                setup: vec![Req {
                    path: path("annotate"),
                    body: json!({"target": {"kind": "global", "at": g.start, "size": g.size},
                                 "text": typed::GLOBAL, "source": pick_json(&src.pick)}),
                    field: None,
                }],
                reqs: vec![Req {
                    path: path("annotate"),
                    body: json!({"target": {"kind": "global_field", "at": g.start,
                                            "offset": g.offset, "size": width, "part": "name"},
                                 "text": typed::GLOBAL_FIELD, "source": pick_json(&src.pick)}),
                    field: Some("name"),
                }],
            });
        }
    }
    Ok(plans)
}

fn pick_json(source: &Source) -> Value {
    pick(source)
}

/// serve's refusal field in atlas-api's words: a pick's field is the command's `source`, and a
/// refusal of serve's text, or with no field, is about the field the request writes.
fn field_of(serve_field: Option<&str>, req_field: Option<&'static str>) -> Option<String> {
    match serve_field {
        Some("kind" | "at" | "line" | "run" | "commit" | "file" | "image" | "chain" | "fact")
        | Some("also") => Some("source".into()),
        Some("text") | None => req_field.map(String::from),
        Some(other) => Some(other.into()),
    }
}

/// One request's answer: its message, or its refusal.
fn ask(serve: &Serve, r: &Req) -> Result<Result<String, Refusal>, String> {
    let (status, body) = serve.post(&r.path, &r.body)?;
    let v: Value = serde_json::from_str(&body).unwrap_or(Value::String(body.clone()));
    let why = v["refused"].as_str().unwrap_or_default().to_string();
    Ok(match status {
        200 => Ok(match &v {
            Value::String(s) => s.clone(),
            Value::Null => "done".into(),
            v => v["message"]
                .as_str()
                .map(String::from)
                .unwrap_or_else(|| v.to_string()),
        }),
        404 => Err(Refusal::NotFound { why }),
        409 | 422 => Err(Refusal::Refused {
            field: field_of(v["field"].as_str(), r.field),
            why,
        }),
        _ => return Err(format!("{}: {status} {body}", r.path)),
    })
}

/// Each edit with serve's answer: its message, or its refusal.
type Answers = Vec<(Edit, Result<String, Refusal>)>;

/// Every plan's answer, each asked of the recording's state.
pub fn record(serve: &Serve, out: &Path, r: &Recording) -> Result<Answers, String> {
    let discard = Req {
        path: "/api/discard".into(),
        body: Value::Null,
        field: None,
    };
    let mut answers = Vec::new();
    let mut raw = Vec::new();
    for plan in plans(r, serve)? {
        ask(serve, &discard)?.map_err(|r| format!("discard refused: {r}"))?;
        for s in &plan.setup {
            if let Err(refusal) = ask(serve, s)? {
                return Err(format!(
                    "a save's or a discard's edit was refused: {refusal}"
                ));
            }
        }
        let mut messages = Vec::new();
        let mut answer = None;
        for q in &plan.reqs {
            match ask(serve, q)? {
                Ok(m) => messages.push(m),
                Err(refusal) => {
                    answer = Some(Err(refusal));
                    break;
                }
            }
            raw.push(json!({"path": q.path, "body": q.body}));
        }
        let answer = answer.unwrap_or_else(|| Ok(messages.join(" · ")));
        answers.push((plan.edit, answer));
    }
    ask(serve, &discard)?.map_err(|r| format!("discard refused: {r}"))?;
    let text = serde_json::to_string_pretty(&raw).map_err(|e| e.to_string())?;
    std::fs::write(out.join("raw").join("commands.json"), text).map_err(|e| e.to_string())?;
    Ok(answers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pick_s_field_is_the_command_s_source_and_serve_s_text_the_request_s() {
        assert_eq!(field_of(Some("at"), Some("text")), Some("source".into()));
        assert_eq!(field_of(Some("text"), Some("arity")), Some("arity".into()));
        assert_eq!(field_of(None, Some("name")), Some("name".into()));
        // Control: a refusal of the whole stays of no field.
        assert_eq!(field_of(None, None), None);
    }
}
