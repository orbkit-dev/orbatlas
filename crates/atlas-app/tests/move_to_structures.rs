// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-59.20, decision-18, over the synthetic project of atlas_app::tiny: tiny_scaled, which
//! sceTinyScales hands out (its rax holds the lea of it at its return), laid as a structure of the
//! image and moved to Structures: names/ binds it to the layout measured of what sceTinyScales
//! returns, its reading names come along as proposals with their sources, the function returns a
//! pointer to it sourced by the measurement, and check holds the structure to the layout as an
//! argument's. Every check with its control.

mod support;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use atlas_api::{Applied, Atlas, Command, Edit, Part, Refusal, Source, StepKind};
use atlas_app::tiny;

fn scratch() -> &'static Path {
    static SCRATCH: OnceLock<PathBuf> = OnceLock::new();
    SCRATCH.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("atlas-app-move-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let out = dir.join("build");
        let (flags, also) = tiny::flags();
        let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
        let apart = out.join("unmeasured");
        let sce = |r: Result<PathBuf, String>| r.unwrap_or_else(|e| panic!("{e}"));
        let modules = tiny::Modules {
            copy: None,
            shells: Vec::new(),
            ps5: None,
            tiny: sce(support::sce_module::build_exporting(&out, &flags, &also)),
            caller: sce(support::sce_module::build_caller(&out)),
            unmeasured: sce(support::sce_module::build_exporting_as(
                &apart,
                &[],
                &[],
                tiny::TINY_UNMEASURED,
            )),
            outer: sce(support::sce_module::build_caller_as(
                &apart,
                tiny::TINY_OUTER,
                tiny::TINY_UNMEASURED,
            )),
        };
        tiny::build(&dir, &modules, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
        dir
    })
}

fn send(app: &mut atlas_app::api::App, edit: Edit) -> Result<Applied, Refusal> {
    let against = app.revision();
    app.command(Command { against, edit })
}

#[test]
fn an_image_structure_a_function_hands_out_moves_to_structures() {
    let mut app = tiny::open(scratch(), &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    let at = app.revision();
    let scales = atlas_shared::nid("sceTinyScales");
    let key = format!("{}:{scales}:ret", tiny::TINY);
    let range = app
        .module_state(at, tiny::TINY)
        .expect("module state")
        .into_iter()
        .find(|r| r.api)
        .expect("a range handed out");
    let detail = app
        .range_detail(at, tiny::TINY, range.start, range.end)
        .expect("its detail");
    let returned = detail
        .returned
        .clone()
        .expect("a layout of what is returned");
    assert_eq!(key, returned.layout);
    assert_eq!(range.start, returned.address);
    assert_eq!(
        (None, None),
        (returned.structure.clone(), returned.moved.clone())
    );
    // The control: nothing is laid where the pointer points, so nothing moves.
    let refused = send(
        &mut app,
        Edit::MoveToStructures {
            layout: key.clone(),
        },
    );
    assert!(
        format!("{refused:?}").contains("no structure of the image is laid"),
        "{refused:?}"
    );
    assert_eq!(app.revision(), at);
    // The layout is a structure of Structures' list already, with no name.
    let rows = app.layouts(at, tiny::TINY).expect("layouts").rows;
    assert!(
        rows.iter().any(|r| r.key == key && r.name.is_none()),
        "{rows:?}"
    );

    // A person lays TinyScaled over it in Module state, its two words named and typed.
    let function = detail.users[0].clone();
    let source = Source::Reading {
        corpus: None,
        image: detail.image.clone(),
        at: format!("{:#x}", detail.accesses[0].at),
    };
    send(
        &mut app,
        Edit::Global {
            function: function.clone(),
            at: range.start,
            size: range.end - range.start,
            name: "TinyScaled".into(),
            source: source.clone(),
        },
    )
    .expect("laid");
    for (offset, name) in [(0, "seconds"), (4, "nanos")] {
        for (part, text) in [(Part::Name, name), (Part::Type, "uint32_t")] {
            send(
                &mut app,
                Edit::GlobalField {
                    function: function.clone(),
                    at: range.start,
                    offset,
                    size: 4,
                    part,
                    text: text.into(),
                    source: source.clone(),
                },
            )
            .unwrap_or_else(|e| panic!("{name} {part:?}: {e:?}"));
        }
    }
    let r = app.revision();
    let detail = app
        .range_detail(r, tiny::TINY, range.start, range.end)
        .expect("detail");
    assert_eq!(
        Some("TinyScaled"),
        detail
            .returned
            .as_ref()
            .and_then(|t| t.structure.as_deref())
    );

    // The control: the function has no name, which its return type hangs on.
    assert_eq!(Some(true), detail.returned.as_ref().map(|t| t.unnamed));
    let refused = send(
        &mut app,
        Edit::MoveToStructures {
            layout: key.clone(),
        },
    );
    assert!(format!("{refused:?}").contains("first"), "{refused:?}");
    let scales_id = atlas_api::FunctionId {
        library: tiny::TINY.into(),
        function: scales.clone(),
    };
    send(
        &mut app,
        Edit::FunctionName {
            function: scales_id.clone(),
            name: "sceTinyScales".into(),
        },
    )
    .expect("named");
    send(
        &mut app,
        Edit::MoveToStructures {
            layout: key.clone(),
        },
    )
    .expect("moved");
    let r = app.revision();
    let layout = app.layout(r, &key).expect("the layout");
    assert_eq!(Some("TinyScaled"), layout.name.as_deref(), "{layout:?}");
    assert_eq!(
        Some(None),
        layout.of.as_ref().map(|o| o.argument),
        "{:?}",
        layout.of
    );
    let detail = app
        .range_detail(r, tiny::TINY, range.start, range.end)
        .expect("detail");
    assert_eq!(
        Some("TinyScaled"),
        detail.returned.as_ref().and_then(|t| t.moved.as_deref())
    );
    // The control: it moves once.
    assert!(send(
        &mut app,
        Edit::MoveToStructures {
            layout: key.clone()
        }
    )
    .is_err());
    // The function returns a pointer to it, sourced by the measurement.
    let declared = app.declaration(r, &scales_id).expect("declared");
    let words: String = declared.parts.iter().map(|p| p.text.as_str()).collect();
    assert!(words.starts_with("TinyScaled *"), "{words}");

    // Its fields: the filler split where an access begins, then the reading's name and type
    // proposed, with the reading's source.
    let steps = app.layout_steps(r, &key).expect("steps");
    let split = steps
        .steps
        .iter()
        .find(|s| s.kind == StepKind::Filler)
        .and_then(|s| s.proposal.clone())
        .expect("a split proposed");
    for e in split.edits {
        send(&mut app, e).expect("split");
    }
    let r = app.revision();
    let steps = app.layout_steps(r, &key).expect("steps");
    let first = steps
        .steps
        .iter()
        .find(|s| s.offset == Some(0) && s.proposal.is_some())
        .and_then(|s| s.proposal.clone())
        .unwrap_or_else(|| {
            panic!(
                "the reading proposed for +0: {:#?} {:#?}",
                steps.steps,
                app.layout_proposals(r, &key, Some(0))
            )
        });
    assert_eq!("uint32_t seconds", first.value, "{first:?}");
    assert_eq!(Some(source.clone()), first.source, "{first:?}");
    for e in first.edits {
        send(&mut app, e).expect("taken");
    }
    // Saved, names/ passes check: a file check refuses is not written.
    send(&mut app, Edit::Save { confirmed: vec![] }).expect("saved");
    let names = std::fs::read_to_string(scratch().join(format!("repo/names/{}.yaml", tiny::TINY)))
        .expect("names/");
    assert!(names.contains(&format!("\"{key}\"")), "{names}");
    assert!(names.contains("TinyScaled *"), "{names}");
    assert!(names.contains("\"seconds\""), "{names}");
}
