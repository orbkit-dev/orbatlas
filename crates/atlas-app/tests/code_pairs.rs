// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! atl-107.73: an exported function's instructions on both platforms, over tiny.c built twice, PS5's
//! module with one function longer, one import and one string changed. Each side is held to what a
//! session on that platform lists and to what its gate takes. Every check with its control.

mod support;

#[path = "code_pairs/project.rs"]
mod project;

use std::collections::BTreeMap;
use std::path::Path;

use atlas_api::*;
use atlas_app::{api::App, settings::Settings, tiny};
use atlas_shared::nid;

const MODEL: &str = "synthetic/model";

fn export(name: &str) -> FunctionId {
    FunctionId::base(tiny::TINY, nid(name))
}

fn on_ps4(both: &Path) -> App {
    tiny::open_both(both, &support::settings()).unwrap_or_else(|e| panic!("{e}"))
}

fn on_ps5(both: &Path) -> App {
    let mut app = on_ps4(both);
    let selection = Selection {
        platform: "ps5".into(),
    };
    let against = app.revision();
    app.select(Select { against, selection }).unwrap();
    app
}

fn pairs(app: &App, name: &str, other: &str) -> CodePairs {
    app.code_pairs(app.revision(), &export(name), other)
        .unwrap_or_else(|r| panic!("{name}: {r}"))
}

type Listed = BTreeMap<String, String>;

/// What `function_asm` shows of the function: the image, and each instruction by its address.
fn listed(app: &App, function: &FunctionId) -> (Option<String>, Listed) {
    let l = app.listing(app.revision(), function).unwrap();
    let lines = l.lines.iter().filter_map(|line| {
        let tokens = line.line.tokens.iter().map(|t| t.text.as_str());
        let insn = atlas_app::reading::instruction_text(line.address, line.note_at, tokens);
        Some((format!("{:#x}", line.address?), insn))
    });
    (l.image.clone(), lines.collect())
}

/// Where a side differs from what `listed` shows of it.
fn unlike<'p>(
    side: &CodeSide,
    insns: impl Iterator<Item = &'p InstructionAt>,
    listed: &(Option<String>, Listed),
) -> Vec<String> {
    let mut out = Vec::new();
    if side.image != listed.0 {
        out.push(format!("{:?} is not {:?}", side.image, listed.0));
    }
    let (mut n, mut first) = (0, None);
    for i in insns {
        n += 1;
        first.get_or_insert(&i.at);
        if listed.1.get(&i.at) != Some(&i.insn) {
            out.push(format!("{i:?}: {:?}", listed.1.get(&i.at)));
        }
    }
    if n != listed.1.len() || side.start.as_ref() != first {
        out.push(format!("{n} of {} from {first:?}", listed.1.len()));
    }
    out
}

#[test]
fn each_side_is_what_a_session_on_its_platform_lists() {
    let (_dir, both) = project::build(&support::settings(), project::CHANGES, true);
    let (ps4, ps5) = (on_ps4(&both), on_ps5(&both));
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for (function, _) in ps4.functions() {
        if function.library != tiny::TINY {
            continue;
        }
        let answers = [(&ps4, &ps5, "ps5"), (&ps5, &ps4, "ps4")].map(|(here, there, other)| {
            let p = here
                .code_pairs(here.revision(), &function, other)
                .unwrap_or_else(|r| panic!("{function:?}: {r}"));
            // The level and the references are the comparison's the take across platforms shows.
            let sides = here.other_sides(here.revision(), &function).unwrap();
            let shown = sides.into_iter().next().and_then(|s| s.code);
            let CodeBeside::Paired {
                level,
                instructions,
                differs,
                pairs,
            } = &p.code
            else {
                match &p.code {
                    CodeBeside::Different => assert_eq!(None, shown.unwrap().level),
                    CodeBeside::NotRead { .. } => assert_eq!(None, shown),
                    other => panic!("{function:?}: {other:?}"),
                }
                return p;
            };
            let shown = shown.unwrap();
            assert_eq!(Some(*level), shown.level);
            assert_eq!(*instructions, pairs.len() as u64);
            let targets = |d: &ReferencePair| (d.here.target.clone(), d.there.target.clone());
            assert_eq!(
                shown
                    .differs
                    .iter()
                    .map(|d| (d.here.clone(), d.there.clone()))
                    .collect::<Vec<_>>(),
                differs.iter().map(targets).collect::<Vec<_>>()
            );
            // Every reference that differs is marked on its own pair, on both sides, and no other.
            let marked: Vec<_> = pairs
                .iter()
                .filter(|p| p.differs)
                .map(|p| (&p.here.at, &p.there.at))
                .collect();
            let named: Vec<_> = differs.iter().map(|d| (&d.here.at, &d.there.at)).collect();
            assert_eq!(named, marked);
            let (ours, theirs) = (listed(here, &function), listed(there, &function));
            let (h, t) = (
                || pairs.iter().map(|p| &p.here),
                || pairs.iter().map(|p| &p.there),
            );
            assert_eq!(Vec::<String>::new(), unlike(&p.here, h(), &ours));
            assert_eq!(Vec::<String>::new(), unlike(&p.there, t(), &theirs));
            // The control: the other platform's listing is not this side's where the code moved.
            if p.here.start != p.there.start {
                assert!(!unlike(&p.here, h(), &theirs).is_empty());
                assert!(!unlike(&p.there, t(), &ours).is_empty());
                *seen.entry("moved".into()).or_default() += 1;
            }
            *seen.entry(format!("{level:?}")).or_default() += 1;
            p
        });
        // From either side the answer is one, turned round.
        let [a, b] = answers;
        assert_eq!((&a.here, &a.there), (&b.there, &b.here));
        if let (CodeBeside::Paired { pairs: a, .. }, CodeBeside::Paired { pairs: b, .. }) =
            (&a.code, &b.code)
        {
            let turned: Vec<_> = b
                .iter()
                .map(|p| InstructionPair {
                    here: p.there.clone(),
                    there: p.here.clone(),
                    differs: p.differs,
                })
                .collect();
            assert_eq!(*a, turned);
        }
    }
    for level in ["moved", "Identical", "SameReferences", "SameInstructions"] {
        assert!(seen.contains_key(level), "{level}: {seen:?}");
    }
}

#[test]
fn a_reference_that_differs_is_said_with_both_sides() {
    let (_dir, both) = project::build(&support::settings(), project::CHANGES, true);
    let app = on_ps4(&both);
    let of = |name: &str| pairs(&app, name, "ps5");

    let p = of("sceTinyLogs");
    assert_eq!(
        (Some("11.00"), Some("7.00")),
        (p.here.firmware.as_deref(), p.there.firmware.as_deref())
    );
    assert_eq!(("ps4", "ps5"), (&*p.here.platform, &*p.there.platform));
    let CodeBeside::Paired { level, differs, .. } = &p.code else {
        panic!("{p:?}")
    };
    assert_eq!(SameLevel::SameInstructions, *level);
    let text = |r: &ReferenceAt| r.text.clone();
    let string = differs
        .iter()
        .find(|d| matches!(d.here.target, SameTarget::String { .. }))
        .expect("the string");
    assert_eq!(
        (
            Some("sceTinyLogs: nothing to open".to_string()),
            Some("tiny: nothing to open".to_string())
        ),
        (text(&string.here), text(&string.there))
    );
    let import = |t: &SameTarget| match t {
        SameTarget::Import { nid, .. } => nid.clone(),
        _ => panic!("{t:?}"),
    };
    let call = differs
        .iter()
        .find(|d| matches!(d.here.target, SameTarget::Import { .. }))
        .expect("the call");
    assert_ne!(import(&call.here.target), import(&call.there.target));
    assert_eq!(2, differs.len());

    // A global: the same instructions, the two addresses said.
    let p = of(tiny::TAKE_FROM_PS5);
    let CodeBeside::Paired { level, differs, .. } = &p.code else {
        panic!("{p:?}")
    };
    assert_eq!(SameLevel::SameReferences, *level);
    assert!(!differs.is_empty());
    assert!(differs.iter().all(|d| matches!(
        (&d.here.target, &d.there.target),
        (SameTarget::Data { .. }, SameTarget::Data { .. })
    )));

    // No reference outside it: identical, nothing said to differ.
    let p = of(tiny::TAKE_REFUSED);
    assert!(
        matches!(&p.code, CodeBeside::Paired { level: SameLevel::Identical, differs, pairs, .. }
            if differs.is_empty() && !pairs.is_empty()),
        "{p:?}"
    );

    // Another argument stored: other code, that alone, no pair.
    assert_eq!(CodeBeside::Different, of("fnThreeArgs").code);

    // The control: PS5's module built as PS4's, where neither the call, the string nor the
    // function's code differs.
    let (_dir, both) = project::build(&support::settings(), &[], false);
    let app = on_ps4(&both);
    for name in ["sceTinyLogs", "fnThreeArgs"] {
        let p = pairs(&app, name, "ps5");
        let CodeBeside::Paired { differs, .. } = &p.code else {
            panic!("{p:?}")
        };
        assert!(
            !differs.iter().any(|d| matches!(
                d.here.target,
                SameTarget::Import { .. } | SameTarget::String { .. }
            )),
            "{p:?}"
        );
    }
}

/// A submission on PS5 whose every source is `cited`.
fn submission(app: &App, name: &str, cited: &Source) -> SubmitFunction {
    let function = export(name);
    let at = app.revision();
    let mut keys: Vec<_> = app
        .reading(at, &function)
        .unwrap()
        .items
        .into_iter()
        .filter(|i| !i.settled())
        .map(|i| i.key)
        .collect();
    let steps = app.steps(at, &function).unwrap().steps;
    keys.extend(
        steps
            .iter()
            .filter(|s| {
                s.form
                    && !matches!(s.state, StepState::Done | StepState::Waiting)
                    && !["ready", "name", "returns", "doc"].contains(&s.kind.as_str())
            })
            .map(words::step_key),
    );
    let mut edits = vec![Edit::FunctionName {
        function: function.clone(),
        name: name.into(),
    }];
    edits.extend(keys.into_iter().map(|item| Edit::ReadingOpen {
        function: function.clone(),
        item,
        reason: Some("Needs a synthetic caller".into()),
        source: cited.clone(),
    }));
    edits.push(Edit::Returns {
        function: function.clone(),
        ty: "int32_t".into(),
        source: cited.clone(),
        also: vec![],
    });
    edits.push(Edit::Doc {
        function: function.clone(),
        param: None,
        text: "Describes a synthetic function on the other platform.".into(),
        source: cited.clone(),
        also: vec![],
    });
    SubmitFunction {
        against: at,
        function,
        model: MODEL.into(),
        batch: Edit::Batch { edits },
    }
}

#[test]
fn the_other_side_of_a_pair_is_a_source_the_gate_there_takes() {
    let (_dir, both) = project::build(&support::settings(), project::CHANGES, true);
    let p = pairs(&on_ps4(&both), tiny::TINY_FUNCTION, "ps5");
    let CodeBeside::Paired { pairs, .. } = &p.code else {
        panic!("{p:?}")
    };
    assert_ne!(p.here.start, p.there.start, "the code moved");
    let app = on_ps5(&both);
    let cite = |side: &CodeSide, i: &InstructionAt| Source::ModelReading {
        model: MODEL.into(),
        image: side.image.clone().unwrap(),
        at: i.at.clone(),
        insn: i.insn.clone(),
    };
    let mut refusals = 0;
    for pair in pairs {
        let request = submission(&app, tiny::TINY_FUNCTION, &cite(&p.there, &pair.there));
        let taken = app.preview_submit_function(request).unwrap();
        assert_eq!(None, taken.refusal, "{pair:?}");
        // The control: this platform's side of the same pair is refused there, unless what PS5 has
        // at that address, the function before it, happens to be the same instruction.
        let request = submission(&app, tiny::TINY_FUNCTION, &cite(&p.here, &pair.here));
        let refusal = match app.preview_submit_function(request) {
            Ok(preview) => preview.refusal,
            Err(refusal) => Some(refusal),
        };
        let address = u64::from_str_radix(pair.here.at.trim_start_matches("0x"), 16).unwrap();
        let range = AssemblyRange {
            library: tiny::TINY.into(),
            image: None,
            address,
            count: Some(1),
            end: None,
        };
        let is_it = app
            .assembly_range(app.revision(), &range)
            .is_ok_and(|l| l.lines.iter().any(|l| l.instruction == pair.here.insn));
        assert_eq!(is_it, refusal.is_none(), "{pair:?}: {refusal:?}");
        refusals += usize::from(refusal.is_some());
    }
    assert!(
        refusals > 0,
        "no side of a pair was refused on the other platform"
    );
}

#[test]
fn what_the_other_platform_lacks_is_an_answer() {
    let (_dir, both) = project::build(&support::settings(), project::CHANGES, true);
    let root = both.join(tiny::REPO);
    let before = files(&root);
    let app = on_ps5(&both);
    // Written into PS5's measurement alone.
    let p = pairs(&app, tiny::ONLY_ON_PS5, "ps4");
    assert!(
        matches!(&p.code, CodeBeside::NotExported { why } if why.contains(&nid(tiny::ONLY_ON_PS5))),
        "{p:?}"
    );
    assert_eq!(
        (Some("libSceTiny.sprx"), None),
        (p.there.image.as_deref(), p.there.start.as_deref())
    );
    // The control: an export of both is not said to be missing.
    assert!(matches!(
        pairs(&app, tiny::TAKE_REFUSED, "ps4").code,
        CodeBeside::Paired { .. }
    ));
    // Assembly with no unwind entry: no end is known, so nothing is claimed of it.
    let p = pairs(&app, tiny::TINY_ERRNO, "ps4");
    assert!(
        matches!(&p.code, CodeBeside::NotRead { why, .. } if why.contains(".eh_frame")),
        "{p:?}"
    );

    // Exported by another image of the library alone, on either side: said with that image.
    let core = root.join("measured/ps4").join(tiny::TINY).join("core.json");
    let original = std::fs::read(&core).unwrap();
    let mut measured: serde_json::Value = serde_json::from_slice(&original).unwrap();
    measured["functions"][nid(tiny::TAKE_REFUSED)]["only_in"] = "libSceTiny_sys.sprx".into();
    std::fs::write(&core, serde_json::to_vec(&measured).unwrap()).unwrap();
    let p = pairs(&on_ps5(&both), tiny::TAKE_REFUSED, "ps4");
    assert!(
        matches!(&p.code, CodeBeside::NotExported { why } if why.contains("libSceTiny_sys.sprx")),
        "{p:?}"
    );
    let ps4 = on_ps4(&both);
    let r = ps4.code_pairs(ps4.revision(), &export(tiny::TAKE_REFUSED), "ps5");
    assert!(
        matches!(&r, Err(Refusal::Refused { why, .. }) if why.contains("libSceTiny_sys.sprx")),
        "{r:?}"
    );
    std::fs::write(&core, original).unwrap();

    let field = |r: Result<CodePairs, Refusal>| match r {
        Err(Refusal::Refused { field, .. }) => field.unwrap_or_default(),
        r => panic!("{r:?}"),
    };
    let at = app.revision();
    let f = export(tiny::TAKE_REFUSED);
    assert_eq!(
        "other",
        field(app.code_pairs(at, &f, "ps5")),
        "its own platform"
    );
    assert_eq!("other", field(app.code_pairs(at, &f, "ps6")), "not held");
    let internal = FunctionId::base(tiny::TINY, "fn_600");
    assert_eq!("function", field(app.code_pairs(at, &internal, "ps4")));
    assert!(app
        .code_pairs(at, &export("sceTinyNoSuchThing"), "ps4")
        .is_err());
    assert!(matches!(
        app.code_pairs(Revision(at.0 + 1), &f, "ps4"),
        Err(Refusal::Stale { .. })
    ));
    // Nothing is written, and nothing is left to save or undo.
    assert_eq!(before, files(&root));
    assert_eq!(at, app.revision());
    assert!(app.unsaved(at).unwrap().files.is_empty());

    // A library measured on PS4 alone.
    let app = on_ps4(&both);
    let caller = FunctionId::base(tiny::TINY_CALLER, nid(tiny::SET_CALLER));
    let p = app.code_pairs(app.revision(), &caller, "ps5").unwrap();
    assert!(matches!(&p.code, CodeBeside::NotMeasured { .. }), "{p:?}");

    // An image the store has lost, on either side, is said with its platform.
    let image = |platform: &str, firmware: &str| {
        both.join(format!(
            "store/{platform}/firmware/{firmware}/system/common/lib/libSceTiny.sprx"
        ))
    };
    for (platform, firmware) in [("ps5", "7.00"), ("ps4", "11.00")] {
        let (file, away) = (image(platform, firmware), both.join("away"));
        std::fs::rename(&file, &away).unwrap();
        let p = pairs(&on_ps4(&both), tiny::TAKE_REFUSED, "ps5");
        assert!(
            matches!(&p.code, CodeBeside::NotRead { platform: at, .. } if at == platform),
            "{p:?}"
        );
        std::fs::rename(&away, &file).unwrap();
        // The control: the image back, the pairs are too.
        let p = pairs(&on_ps4(&both), tiny::TAKE_REFUSED, "ps5");
        assert!(matches!(&p.code, CodeBeside::Paired { .. }), "{p:?}");
    }
}

fn files(root: &Path) -> BTreeMap<std::path::PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                let bytes = std::fs::read(&path).unwrap();
                out.insert(path, bytes);
            }
        }
    }
    out
}
