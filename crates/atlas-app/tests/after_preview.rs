// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-55.4: a function's result and the after-preview, over the synthetic project of
//! atlas_app::tiny built once from tiny.c. The result is the header's own lines and the generated
//! manual page; the after-preview of an edit is the result the edit makes once applied, and
//! nothing of the trial is kept; every step's proposal is taken without a refusal; a step done
//! says who says what it holds. Every check with its control.
//!
//! ⚠ The project is the working directory while it is open (its paths are relative to it): every
//! test of this binary opens the same one.

mod support;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use atlas_api::{
    Atlas, Command, DiffKind, Edit, FunctionId, Origin, Refusal, StepAt, StepState, Steps,
};
use atlas_app::tiny;

fn scratch() -> &'static Path {
    static SCRATCH: OnceLock<PathBuf> = OnceLock::new();
    SCRATCH.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("atlas-app-after-{}", std::process::id()));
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

fn open() -> atlas_app::api::App {
    tiny::open(scratch(), &support::settings()).unwrap_or_else(|e| panic!("{e}"))
}

fn f(name: &str) -> FunctionId {
    FunctionId {
        library: tiny::TINY.into(),
        function: atlas_testkit::nid(name),
    }
}

/// Every function of tiny's library with steps, and its steps.
fn with_steps(a: &dyn Atlas) -> Vec<Steps> {
    let at = a.revision();
    a.functions()
        .into_iter()
        .filter(|(g, _)| g.library == tiny::TINY && !g.function.starts_with("fn_"))
        .filter_map(|(g, _)| a.steps(at, &g).ok())
        .filter(|s| !s.steps.is_empty())
        .collect()
}

fn run(a: &mut dyn Atlas, edit: Edit) -> Result<String, Refusal> {
    let against = a.revision();
    a.command(Command { against, edit }).map(|x| x.message)
}

/// The property: over every proposal of every step of tiny, the after-preview is exactly the
/// result the edit makes once accepted, and the proposal is taken without a refusal (ATL-37: none
/// is offered that would be). Each edit is undone before the next, so each preview is of the
/// project as built. The controls: at least one proposal changes the header and one the manual
/// page, so the comparison is not of results nothing changed; and the preview of one edit is not
/// the result of another.
#[test]
fn an_after_preview_is_the_result_its_edit_makes() {
    let mut a = open();
    let mut previewed = 0;
    let (mut header_changed, mut manual_changed) = (false, false);
    let mut afters = Vec::new();
    for steps in with_steps(&a) {
        let g = steps.function.clone();
        for (i, step) in steps.steps.iter().enumerate() {
            let Some(take) = &step.take else { continue };
            let at = a.revision();
            let before = a.result(at, &g).expect("a result");
            let preview = a
                .preview_edit(at, &take.edit)
                .unwrap_or_else(|r| panic!("{} step {i}: the preview is refused: {r}", steps.name));
            assert_eq!(preview.edit, take.edit);
            assert_eq!(a.revision(), at, "a preview bumps no revision");
            assert_eq!(
                a.result(at, &g).expect("a result"),
                before,
                "nothing is kept"
            );
            run(&mut a, take.edit.clone()).unwrap_or_else(|r| {
                panic!(
                    "{} step {i} ({}): the proposal {:?} is refused: {r}",
                    steps.name, step.kind, take.value
                )
            });
            let after = a.result(a.revision(), &g).expect("a result after");
            // ATL-56.1: the trial is not checked; it says what the check says now, and that it
            // is checked when applied. Every other part is the result's.
            let mut tried = preview.after.clone();
            assert_eq!(
                tried.written,
                atlas_api::Written {
                    when_applied: true,
                    ..before.written.clone()
                }
            );
            tried.written = after.written.clone();
            assert_eq!(
                tried, after,
                "{} step {i} ({}): the preview is not the result",
                steps.name, step.kind
            );
            header_changed |= preview.header.iter().any(|l| l.kind == DiffKind::Added);
            manual_changed |= preview.manual.iter().any(|l| l.kind != DiffKind::Same);
            afters.push((take.edit.clone(), after));
            run(&mut a, Edit::Undo).expect("undone");
            previewed += 1;
        }
    }
    assert!(previewed >= 8, "{previewed} proposals previewed");
    assert!(header_changed, "no proposal changes the header");
    assert!(manual_changed, "no proposal changes the manual page");
    let distinct = afters
        .iter()
        .enumerate()
        .any(|(k, (_, x))| afters[..k].iter().any(|(_, y)| x != y));
    assert!(distinct, "every preview is the same result");
}

/// Nothing of a trial is kept, refused or not: the revision, the history and what is unsaved stay,
/// and a refused edit is answered with the command's own refusal. The control: the same edit made
/// as a command changes the history and the result.
#[test]
fn nothing_of_a_trial_is_kept() {
    let mut a = open();
    let g = f(tiny::TINY_PAGE);
    let at = a.revision();
    let history = a.history(at).expect("history");
    let unsaved = a.unsaved(at).expect("unsaved");
    let before = a.result(at, &g).expect("result");
    let wrong = Edit::FunctionName {
        function: g.clone(),
        name: format!("{}Wrong", tiny::TINY_PAGE),
    };
    let refused = a
        .preview_edit(at, &wrong)
        .expect_err("a name not hashing is refused");
    let doc = Edit::Doc {
        function: g.clone(),
        param: None,
        text: "atlas: what it does.".into(),
        source: atlas_api::Source::Reading {
            corpus: None,
            image: "libSceTiny.sprx".into(),
            at: "0x0".into(),
        },
        also: vec![],
    };
    let preview = a.preview_edit(at, &doc).expect("a doc previewed");
    assert!(
        preview.manual.iter().any(|l| l.kind == DiffKind::Added),
        "{:?}",
        preview.manual
    );
    assert_eq!(a.revision(), at);
    assert_eq!(a.history(at).expect("history"), history);
    assert_eq!(a.unsaved(at).expect("unsaved"), unsaved);
    assert_eq!(a.result(at, &g).expect("result"), before);
    assert_eq!(run(&mut a, wrong).expect_err("refused"), refused);
    // Control: made as a command, the edit changes the history and the result.
    run(&mut a, doc).expect("the doc is written");
    assert_ne!(a.history(a.revision()).expect("history"), history);
    assert_ne!(a.result(a.revision(), &g).expect("result"), before);
    // An edit of no function's entry has no preview.
    assert!(a.preview_edit(a.revision(), &Edit::Undo).is_err());
}

/// The result's header lines are the header's own: a run of the lines of the library's header as
/// the generator writes it now, for every function it declares. The control: a line changed is
/// found nowhere.
#[test]
fn the_result_is_the_header_s_own_lines() {
    let a = open();
    let at = a.revision();
    let header = a.header(at, tiny::TINY).expect("the header");
    let file = header
        .files
        .iter()
        .find(|x| x.name == format!("{}.h", tiny::TINY))
        .expect("its own header");
    let lines: Vec<&str> = file.text.lines().collect();
    let found_in = |run: &[String]| {
        !run.is_empty()
            && lines
                .windows(run.len())
                .any(|w| w.iter().zip(run).all(|(a, b)| *a == b))
    };
    let mut declared = 0;
    for steps in with_steps(&a) {
        let r = a.result(at, &steps.function).expect("result");
        assert_eq!(r.file, file.name);
        if r.header.is_empty() {
            assert!(r.none.is_some(), "{}: no lines and no why", steps.name);
            continue;
        }
        assert!(
            found_in(&r.header),
            "{}: its lines are not the header's:\n{}",
            steps.name,
            r.header.join("\n")
        );
        declared += 1;
        let mut changed = r.header.clone();
        changed
            .last_mut()
            .expect("a line")
            .push_str(" /* not written */");
        assert!(!found_in(&changed));
    }
    assert!(declared >= 2, "{declared} functions declared");
}

/// The manual page in the result is the one `atlas-cli manuals` writes: rendered by the pinned
/// mandoc, it is what the Manual view shows of the page the preview generates (ATL-17). The
/// control: another function's page differs.
#[test]
fn the_result_s_manual_page_is_the_generated_one() {
    let a = open();
    let at = a.revision();
    let mandoc = support::settings().mandoc;
    for name in [tiny::TINY_PAGE, "sceTinyTakesMode"] {
        let r = a.result(at, &f(name)).expect("result");
        assert!(r.manual_none.is_none(), "{:?}", r.manual_none);
        let shown = a
            .manual(
                at,
                &atlas_api::PageId {
                    name: name.into(),
                    section: "3".into(),
                },
            )
            .expect("its page");
        let ours =
            atlas_app::api::project::markdown_of(&mandoc, &r.manual.join("\n")).expect("rendered");
        assert_eq!(ours, shown.markdown, "{name}");
        // The page as the result shows it is the Manual view's, line for line.
        let lines: Vec<&str> = shown.markdown.lines().collect();
        assert_eq!(r.page, lines, "{name}");
    }
    let page = a.result(at, &f(tiny::TINY_PAGE)).expect("result");
    let other = a.result(at, &f("sceTinyTakesMode")).expect("result");
    assert_ne!(page.manual, other.manual);
}

/// The proposals the redesign's step card needs (ATL-55.4): FreeBSD's DESCRIPTION carried for a
/// function its page matches, and ready once the prototype is done; each says who proposes it. A
/// step done says who says what it holds, an evidence line who says it. The controls: a step not
/// done has no origin, and ready is not proposed while a part of the prototype is open.
#[test]
fn each_step_proposes_what_it_can_and_says_who_says_so() {
    let a = open();
    let at = a.revision();
    let path = a.steps(at, &f(tiny::TINY_PAGE)).expect("steps");
    let kind = |s: &Steps, k: &str| s.steps.iter().find(|x| x.kind == k).cloned().expect(k);
    let doc = kind(&path, "doc");
    let take = doc.take.expect("FreeBSD's DESCRIPTION proposed");
    assert!(
        matches!(take.edit, Edit::Carry { carried: true, .. }),
        "{:?}",
        take.edit
    );
    assert_eq!(take.origin, Origin::Freebsd);
    let ready = kind(&path, "ready").take.expect("ready proposed");
    assert_eq!(ready.origin, Origin::Person);
    assert_eq!(kind(&path, "name").origin, Some(Origin::Measured));
    for s in path.steps.iter().filter(|s| s.state != StepState::Done) {
        assert_eq!(s.origin, None, "{} is not done", s.kind);
    }
    // Control: sceTinyTakesMode's argument count is open, so ready is not proposed.
    let mode = a.steps(at, &f("sceTinyTakesMode")).expect("steps");
    assert!(kind(&mode, "ready").take.is_none());
    // The evidence says who says each line.
    let evidence = a
        .step_evidence(
            at,
            &StepAt {
                function: f(tiny::TINY_PAGE),
                step: path
                    .steps
                    .iter()
                    .position(|s| s.kind == "doc")
                    .expect("doc"),
            },
        )
        .expect("evidence");
    let origins: Vec<Option<Origin>> = evidence.iter().map(|e| e.origin).collect();
    assert!(origins.contains(&Some(Origin::Freebsd)), "{evidence:?}");
}

/// What an after-preview costs on tiny, said: one per proposal shown (docs/ui/redesign.md 2's
/// price), measured over the proposals of tiny's steps. It holds nothing to a time: a timing is
/// reported, not tested.
#[test]
fn an_after_preview_s_cost_is_said() {
    let a = open();
    let at = a.revision();
    let edits: Vec<Edit> = with_steps(&a)
        .into_iter()
        .flat_map(|s| s.steps.into_iter().filter_map(|x| x.take.map(|t| t.edit)))
        .collect();
    assert!(!edits.is_empty());
    let since = std::time::Instant::now();
    for e in &edits {
        a.preview_edit(at, e).expect("previewed");
    }
    let each = since.elapsed() / edits.len() as u32;
    println!(
        "after-preview on tiny: {each:?} each over {} proposals",
        edits.len()
    );
}

/// The page a documentation step's result shows is rendered, as the Manual view renders it: its
/// headings' words, no mdoc request and no mdoc comment (the file's header says where it was
/// generated, which is not on the page). The control: the mdoc the generator writes has them.
#[test]
fn the_result_s_page_is_rendered_not_its_mdoc() {
    let a = open();
    let r = a.result(a.revision(), &f(tiny::TINY_PAGE)).expect("result");
    let mdoc = |l: &String| l.starts_with(".Sh") || l.starts_with(".\\\"") || l.starts_with(".Nm");
    for heading in ["# NAME", "# DESCRIPTION", "# SEE ALSO"] {
        assert!(
            r.page.iter().any(|l| l == heading),
            "{heading}: {:?}",
            r.page
        );
    }
    assert!(!r.page.iter().any(mdoc), "{:?}", r.page);
    assert!(
        !r.page.iter().any(|l| l.contains("GENERATED")),
        "{:?}",
        r.page
    );
    // Control: the page as written is mdoc, its header comment with it.
    assert!(r.manual.iter().any(|l| l == ".Sh NAME"), "{:?}", r.manual);
    assert!(
        r.manual.iter().any(|l| l.contains("GENERATED")),
        "{:?}",
        r.manual
    );
}

/// The after-preview's page is the difference of two renderings by the one renderer: an edit of
/// the DESCRIPTION alone shows DESCRIPTION's lines alone, though the mdoc also differs in its
/// file-header comment, which the page does not show. The control: the same two pages diffed as
/// mdoc show the comment as a change. And the doc edit's after-preview over tiny holds no mdoc.
#[test]
fn the_after_preview_of_the_page_shows_only_what_the_page_shows() {
    let a = open();
    let at = a.revision();
    let r = a.result(at, &f(tiny::TINY_PAGE)).expect("result");
    let mandoc = support::settings().mandoc;
    let before = r.manual.clone();
    let mut after = before.clone();
    after[0].push_str(" planted");
    let k = after
        .iter()
        .position(|l| l == ".Sh DESCRIPTION")
        .expect("a DESCRIPTION")
        + 1;
    after[k] = "atlas: what it does.".into();
    let render = |m: &[String]| -> Vec<String> {
        atlas_app::api::project::markdown_of(&mandoc, &m.join("\n"))
            .expect("rendered")
            .lines()
            .map(str::to_string)
            .collect()
    };
    let (b, x) = (render(&before), render(&after));
    let diff = atlas_app::api::result::manual_diff(&b, &x);
    // Each changed line, by the section it is in.
    let mut section = String::new();
    let mut changed = Vec::new();
    for l in &diff {
        if let Some(h) = l.text.strip_prefix("# ") {
            section = h.to_string();
        }
        if matches!(l.kind, DiffKind::Added | DiffKind::Removed) {
            changed.push((section.clone(), l.text.clone()));
        }
    }
    assert_eq!(
        changed,
        [
            ("DESCRIPTION".to_string(), "Not described.".to_string()),
            (
                "DESCRIPTION".to_string(),
                "atlas: what it does.".to_string()
            )
        ],
        "{diff:?}"
    );
    // Control: diffed as mdoc, the planted comment is a change.
    let as_mdoc = atlas_app::api::result::manual_diff(&before, &after);
    assert!(
        as_mdoc
            .iter()
            .any(|l| l.kind == DiffKind::Removed && l.text.contains("GENERATED")),
        "{as_mdoc:?}"
    );
    // Over the real path: the doc edit's after-preview is of the rendered page.
    let doc = Edit::Doc {
        function: f(tiny::TINY_PAGE),
        param: None,
        text: "atlas: what it does.".into(),
        source: atlas_api::Source::Reading {
            corpus: None,
            image: "libSceTiny.sprx".into(),
            at: "0x0".into(),
        },
        also: vec![],
    };
    let preview = a.preview_edit(at, &doc).expect("a doc previewed");
    let changed: Vec<&str> = preview
        .manual
        .iter()
        .filter(|l| l.kind != DiffKind::Same)
        .map(|l| l.text.as_str())
        .collect();
    assert!(changed.contains(&"atlas: what it does."), "{changed:?}");
    assert!(!changed.iter().any(|l| l.starts_with('.')), "{changed:?}");
}

/// ATL-55.12: a step's reason, what is open of it and its evidence are facts a front end words:
/// an argument's step says its elements by position and what could settle each, and its evidence
/// is its argument's alone (where the code hands it on, how it is used). The controls: the other
/// argument's step carries the other argument's facts, and a function with no names entry says
/// so as its name step's reason.
#[test]
fn a_step_s_reason_and_evidence_are_facts() {
    use atlas_api::{ArgPart, Element, Fact, Reason, Way};
    let a = open();
    let at = a.revision();
    let second = f("sceTinyPassesSecond");
    let steps = a.steps(at, &second).expect("steps");
    let name = steps.steps.iter().find(|s| s.kind == "name").expect("name");
    assert_eq!(name.reason, Reason::NoEntry);
    let of = |p: usize| {
        steps
            .steps
            .iter()
            .position(|s| s.kind == "param" && s.position == Some(p))
            .expect("the argument's step")
    };
    let arg = &steps.steps[of(1)];
    assert!(
        arg.open.iter().any(|o| o.element
            == Element::Argument {
                position: 1,
                part: ArgPart::Name
            }
            && o.ways.contains(&Way::You)),
        "{:?}",
        arg.open
    );
    let evidence = |i: usize| {
        a.step_evidence(
            at,
            &StepAt {
                function: second.clone(),
                step: i,
            },
        )
        .expect("evidence")
    };
    let positions = |e: &[atlas_api::EvidenceEntry]| -> Vec<usize> {
        e.iter()
            .filter_map(|x| match &x.fact {
                Fact::Class { position, .. }
                | Fact::Width { position, .. }
                | Fact::Use { position, .. }
                | Fact::Flow { position, .. } => Some(*position),
                _ => None,
            })
            .collect()
    };
    let two = evidence(of(1));
    assert!(
        two.iter().any(|x| matches!(&x.fact,
            Fact::Flow { position: 1, callee, moved: true, .. } if callee == "sceTinyTakesPath")),
        "{two:?}"
    );
    assert!(positions(&two).iter().all(|p| *p == 1), "{two:?}");
    // The flow is seen at the call, in the function's own module.
    assert!(two.iter().any(|x| matches!(x.fact, Fact::Flow { .. })
        && matches!(x.at.first(), Some(atlas_api::Where::Code { .. }))));
    // Control: the first argument's step has the first argument's facts.
    let one = evidence(of(0));
    assert!(!positions(&one).is_empty(), "{one:?}");
    assert!(positions(&one).iter().all(|p| *p == 0), "{one:?}");
    // Board NoMeasurement: nothing calls sceTinyTakesMode, so the most it takes waits on a caller.
    let mode = a.steps(at, &f("sceTinyTakesMode")).expect("steps");
    let arity = mode
        .steps
        .iter()
        .find(|s| s.kind == "arity")
        .expect("arity");
    assert!(
        arity
            .open
            .iter()
            .any(|o| o.element == Element::MostArguments && o.ways.contains(&Way::NewCallers)),
        "{:?}",
        arity.open
    );
}

/// ATL-55.12b: a step done holds its value as a fact (the row's words), the result says why its
/// argument list is left out, ready's evidence counts values by their source, and a call site of
/// the function's own image opens its caller. The controls: a step not done holds no value it
/// does not have, a function the header declares whole says nothing is left out, and nothing
/// pending is said only where nothing is open.
#[test]
fn rows_status_and_ready_are_facts() {
    use atlas_api::{Element, Fact, Held, LeftOut, Where};
    let a = open();
    let at = a.revision();
    let mode = f("sceTinyTakesMode");
    let steps = a.steps(at, &mode).expect("steps");
    let name = steps.steps.iter().find(|s| s.kind == "name").expect("name");
    assert_eq!(
        name.held,
        Some(Held::Name {
            name: "sceTinyTakesMode".into(),
            yours: true
        })
    );
    let arity = steps
        .steps
        .iter()
        .find(|s| s.kind == "arity")
        .expect("arity");
    assert_eq!(arity.held, None, "the count is not settled");
    let r = a.result(at, &mode).expect("result");
    assert!(
        matches!(&r.left_out, Some(LeftOut::Arguments { until }) if until.contains(&Element::MostArguments)),
        "{:?}",
        r.left_out
    );
    // Control: sceTinyTakesPath's header says all its entry does.
    let path = f("sceTinyTakesPath");
    assert_eq!(a.result(at, &path).expect("result").left_out, None);
    // Ready: the judgement, values by source, and what is still open.
    let ready = steps
        .steps
        .iter()
        .position(|s| s.kind == "ready")
        .expect("ready");
    let e = a
        .step_evidence(
            at,
            &StepAt {
                function: mode.clone(),
                step: ready,
            },
        )
        .expect("evidence");
    assert!(e.iter().any(|x| x.fact == Fact::Judgement));
    assert!(e.iter().any(
        |x| matches!(&x.fact, Fact::Sourced { count, steps } if *count == steps.len() && *count > 0)
    ));
    assert!(
        !e.iter().any(|x| x.fact == Fact::NothingPending),
        "the count is open"
    );
    // A call site of its own image opens its caller.
    let arity_at = steps
        .steps
        .iter()
        .position(|s| s.kind == "arity")
        .expect("arity");
    let e = a
        .step_evidence(
            at,
            &StepAt {
                function: mode.clone(),
                step: arity_at,
            },
        )
        .expect("evidence");
    let sites: Vec<&Where> = e
        .iter()
        .filter(|x| matches!(x.fact, Fact::CallSites { .. }))
        .flat_map(|x| &x.at)
        .collect();
    assert!(
        sites.iter().any(|w| matches!(w, Where::Site { opens: Some(g), .. } if g.library == mode.library && g.function.starts_with("fn_"))),
        "{sites:?}"
    );
}

/// The returns step's evidence, `function`'s.
fn returns_evidence(a: &dyn Atlas, function: &FunctionId) -> Vec<atlas_api::EvidenceEntry> {
    let steps = a.steps(a.revision(), function).expect("steps");
    let step = steps
        .steps
        .iter()
        .position(|s| s.kind == "returns")
        .expect("a returns step");
    a.step_evidence(
        a.revision(),
        &StepAt {
            function: function.clone(),
            step,
        },
    )
    .expect("evidence")
}

/// The owner's 2026-10-13 bug: the returns step's evidence says how the callers use the result
/// (ps4-abi ABI-28), measured, where each call site is seen, and on hover the method and that a
/// read never gives the type. sceTinyTakesPath's two calls in libSceTinyCaller each add the
/// 32-bit result (tiny_caller.c), and so do the same two in the synthetic title cusa-99999, built
/// from tiny_caller.c as its eboot.bin (ATL-84): four sites in two sets. The control: a function no caller calls says no site shows a
/// use, and is seen nowhere.
#[test]
fn the_returns_step_says_how_the_callers_use_the_result() {
    use atlas_api::{Fact, Where};
    let a = open();
    let e = returns_evidence(&a, &f(tiny::TINY_PAGE));
    let uses = e
        .iter()
        .find(|x| matches!(x.fact, Fact::ResultUse { .. }))
        .unwrap_or_else(|| panic!("no result use: {e:?}"));
    assert_eq!(uses.origin, Some(Origin::Measured));
    let Fact::ResultUse {
        sites,
        corpora,
        reads,
        address,
        sign_extended,
        ..
    } = &uses.fact
    else {
        unreachable!()
    };
    assert_eq!(
        (*sites, corpora.as_slice(), reads.as_slice(), *address),
        (
            4,
            &["system".to_string(), "cusa-99999".to_string()][..],
            &[(32, 4)][..],
            0
        ),
        "{uses:?}"
    );
    assert_eq!(0, *sign_extended);
    let callers: Vec<&str> = uses
        .at
        .iter()
        .filter_map(|w| match w {
            Where::Site {
                module,
                corpus: None,
                ..
            } => Some(module.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        vec![format!("{}.sprx", tiny::TINY_CALLER); 2],
        callers,
        "{:?}",
        uses.at
    );
    assert!(
        uses.precise.contains("never gives its type") && uses.precise.contains("task: ABI-28"),
        "{}",
        uses.precise
    );
    // A site in the function's own image (tiny.c's call of sceTinyPassesSecond) opens its caller
    // there, as an argument's call sites do; one in libSceTinyCaller never opens tiny's code.
    assert!(
        !uses
            .at
            .iter()
            .any(|w| matches!(w, Where::Site { opens: Some(g), .. }
            if g.library == tiny::TINY)),
        "{:?}",
        uses.at
    );
    let second = f(tiny::TINY_FUNCTION);
    let own: Vec<Where> = returns_evidence(&a, &second)
        .into_iter()
        .filter(|x| matches!(x.fact, Fact::ResultUse { .. }))
        .flat_map(|x| x.at)
        .collect();
    assert!(
        own.iter()
            .any(|w| matches!(w, Where::Site { opens: Some(g), .. }
            if g.library == second.library && g.function.starts_with("fn_"))),
        "{own:?}"
    );
    // Control: nothing calls sceTinyDeviceSize.
    let e = returns_evidence(&a, &f(tiny::TINY_DEVICE));
    let none = e
        .iter()
        .find(|x| matches!(x.fact, Fact::ResultUse { .. }))
        .unwrap_or_else(|| panic!("no result use: {e:?}"));
    assert!(
        matches!(none.fact, Fact::ResultUse { sites: 0, .. }) && none.at.is_empty(),
        "{none:?}"
    );
}

/// ATL-78: the result's verdict is ready's. Wherever the ready step refuses the mark for what the
/// header would leave out, the result carries the same fact, so the status line says it; and a
/// function measured with no argument (sceTinyStateGet), whose header claims nothing until it is
/// declared `(void)`, carries it on both. The control: declared `(void)`, both carry nothing.
#[test]
fn the_results_verdict_is_ready_s() {
    use atlas_api::Reason;
    let mut a = open();
    let ready_less = |a: &dyn Atlas, g: &FunctionId| {
        let steps = a.steps(a.revision(), g).expect("steps");
        steps.steps.iter().find_map(|s| match &s.reason {
            Reason::NotReady { writes_less, .. } if s.kind == "ready" => Some(writes_less.clone()),
            _ => None,
        })
    };
    let mut refused = 0;
    for steps in with_steps(&a) {
        let Some(Some(w)) = ready_less(&a, &steps.function) else {
            continue;
        };
        refused += 1;
        let r = a.result(a.revision(), &steps.function).expect("result");
        assert_eq!(r.writes_less, Some(w), "{}", steps.function.function);
    }
    assert!(refused > 1, "{refused} refusals of ready");
    let none = f(tiny::TINY_NO_ARGUMENTS);
    let r = a.result(a.revision(), &none).expect("result");
    assert!(
        r.writes_less.as_ref().is_some_and(|w| w.takes_none),
        "{:?}",
        r.writes_less
    );
    assert_eq!(Some(r.writes_less.clone()), ready_less(&a, &none));
    run(
        &mut a,
        Edit::NoArguments {
            function: none.clone(),
        },
    )
    .expect("declared (void)");
    assert_eq!(
        None,
        a.result(a.revision(), &none).expect("result").writes_less
    );
    assert_eq!(Some(None), ready_less(&a, &none));
}

/// ATL-59.9: one answer changes both fields, with one revision and one Undo. Controls:
/// separately submitted fields need two Undos; a bad second field rolls the first back.
#[test]
fn a_name_and_type_are_one_atomic_edit() {
    use atlas_api::{Part, Source};
    let mut a = open();
    let function = f(tiny::TINY_PAGE);
    run(
        &mut a,
        Edit::FunctionName {
            function: function.clone(),
            name: tiny::TINY_PAGE.into(),
        },
    )
    .expect("named");
    let source = Source::Reading {
        corpus: None,
        image: "libSceTiny.sprx".into(),
        at: "0x0".into(),
    };
    let param = |part, text: &str| Edit::Param {
        function: function.clone(),
        index: 0,
        part,
        text: text.into(),
        source: source.clone(),
        also: vec![],
    };
    let name = param(Part::Name, "batch_count");
    let ty = param(Part::Type, "const void *");
    let batch = Edit::Batch {
        edits: vec![name.clone(), ty.clone()],
    };
    let before = a.result(a.revision(), &function).expect("before");
    let history = a.history(a.revision()).expect("history");
    let rev = a.revision();
    let preview = a.preview_edit(rev, &batch).expect("both fields previewed");
    let name_only = a.preview_edit(rev, &name).expect("name previewed");
    assert_ne!(
        preview.after.header, name_only.after.header,
        "the type was left out"
    );
    assert_eq!(rev, a.revision());
    run(&mut a, batch.clone()).expect("applied together");
    assert_eq!(a.revision().0, rev.0 + 1);
    assert_eq!(
        a.history(a.revision()).expect("history").undo.len(),
        history.undo.len() + 1
    );
    let after = a.result(a.revision(), &function).expect("after");
    assert_ne!(before.header, after.header);
    assert_eq!(preview.after.header, after.header);
    assert!(a
        .command(Command {
            against: rev,
            edit: batch.clone()
        })
        .is_err());
    run(&mut a, Edit::Undo).expect("undo both");
    assert_eq!(
        before.header,
        a.result(a.revision(), &function).expect("undone").header
    );
    run(&mut a, Edit::Redo).expect("redo both");
    assert_eq!(
        after.header,
        a.result(a.revision(), &function).expect("redone").header
    );
    run(&mut a, Edit::Undo).expect("undo");
    let rev = a.revision();
    let history = a.history(rev).expect("history");
    let mut bad_type = param(Part::Type, "const void *");
    if let Edit::Param {
        source: Source::Reading { at, .. },
        ..
    } = &mut bad_type
    {
        *at = "zz".into();
    }
    let invalid = Edit::Batch {
        edits: vec![name.clone(), bad_type],
    };
    assert!(run(&mut a, invalid).is_err());
    assert_eq!(rev, a.revision());
    assert_eq!(history, a.history(rev).expect("unchanged history"));
    assert_eq!(
        before.header,
        a.result(rev, &function).expect("rolled back").header
    );
    let elsewhere = Edit::Note {
        function: FunctionId {
            library: "libSyntheticElsewhere".into(),
            function: "synthetic".into(),
        },
        text: "another library".into(),
    };
    assert!(
        matches!(run(&mut a, Edit::Batch { edits: vec![name.clone(), elsewhere] }),
        Err(Refusal::Refused { why, .. }) if why == "one edit changes one library")
    );
    assert_eq!(rev, a.revision());
    // Control: the same first edit survives one Undo when submitted separately.
    run(&mut a, name).expect("name alone");
    let named = a.result(a.revision(), &function).expect("named");
    assert_ne!(before.header, named.header);
    run(&mut a, ty).expect("type alone");
    run(&mut a, Edit::Undo).expect("undo type alone");
    assert_eq!(
        named.header,
        a.result(a.revision(), &function).expect("name kept").header
    );
    for edit in [
        Edit::Batch { edits: vec![] },
        Edit::Batch {
            edits: vec![batch, Edit::Save { confirmed: vec![] }],
        },
    ] {
        let rev = a.revision();
        assert!(run(&mut a, edit).is_err());
        assert_eq!(rev, a.revision());
    }
}

/// Repeated explicit targets are setters, including when grouped. Control: temporarily
/// removing the runner's current-state guard makes the repeated opaque edit restore filler.
#[test]
fn grouped_structure_targets_match_sequential_edits() {
    let mut a = open();
    let layout = tiny::tiny_layout();
    let before = a.layout(a.revision(), &layout).expect("layout");
    assert!(!before.opaque);
    assert!(!before.fields.is_empty());
    let edits = vec![
        Edit::Ready {
            function: f(tiny::TINY_PAGE),
            ready: false,
        },
        Edit::Opaque {
            layout: layout.clone(),
            opaque: true,
        },
        Edit::StructureReady {
            layout: layout.clone(),
            ready: true,
        },
        Edit::StructureUnsure {
            layout: layout.clone(),
            unsure: true,
        },
    ];
    for edit in &edits {
        run(&mut a, edit.clone()).expect("set target");
        run(&mut a, edit.clone()).expect("same target again");
    }
    let sequential = a.layout(a.revision(), &layout).expect("sequential");
    assert!(sequential.opaque && sequential.ready && sequential.unsure);
    assert!(sequential.fields.is_empty());
    for _ in 0..edits.len() * 2 {
        run(&mut a, Edit::Undo).expect("undo sequential edit");
    }
    assert_eq!(before, a.layout(a.revision(), &layout).expect("restored"));
    run(
        &mut a,
        Edit::Batch {
            edits: edits.iter().flat_map(|e| [e.clone(), e.clone()]).collect(),
        },
    )
    .expect("repeated targets grouped");
    assert_eq!(
        sequential,
        a.layout(a.revision(), &layout).expect("grouped")
    );
    run(&mut a, Edit::Undo).expect("undo whole group");
    assert_eq!(before, a.layout(a.revision(), &layout).expect("restored"));
}

/// Pending names use the command's own edits. Controls: without them C stays as it was;
/// applying them makes exactly the trial's C and one Undo restores the original.
#[test]
fn pending_global_split_and_value_names_are_the_decompiler_s_c() {
    use atlas_api::{LocalId, Source, Subject, TokenAt, TrialAsk};
    let a = open();
    let at = a.revision();
    let mut edits = Vec::new();
    let global = f("sceTinyStateSet");
    let c = a.function_c(at, &global).expect("global reader");
    let token = c
        .lines
        .iter()
        .enumerate()
        .find_map(|(line, l)| {
            l.tokens
                .iter()
                .position(|t| matches!(t.subject, Some(Subject::Global { .. })))
                .map(|token| TokenAt {
                    function: global.clone(),
                    line,
                    token,
                })
        })
        .expect("a global token");
    let proposal = a.global_proposal(at, &token).expect("global proposal");
    let source = proposal.source.expect("a reading").pick;
    // The guide types an unknown scalar and a pointer before making its structure.
    // Both still preview the name; the existing Apply/Undo controls below hold their C.
    for (address, size, ty) in [
        (proposal.address, 4, "TinyHandle"),
        (proposal.address + 8, 8, "TinyHandleState *"),
    ] {
        edits.push((
            global.clone(),
            Edit::Batch {
                edits: vec![Edit::GlobalVariable {
                    function: global.clone(),
                    at: address,
                    size,
                    name: "atlas_variable".into(),
                    ty: Some(ty.into()),
                    structure: None,
                    source: source.clone(),
                }],
            },
            vec!["atlas_variable"],
        ));
    }
    edits.push((
        global.clone(),
        Edit::Batch {
            edits: vec![Edit::GlobalVariable {
                function: global.clone(),
                at: proposal.address,
                size: proposal.width.unwrap_or(4),
                name: "atlas_pending_global".into(),
                ty: None,
                structure: None,
                source: source.clone(),
            }],
        },
        vec!["atlas_pending_global"],
    ));
    edits.push((
        global.clone(),
        Edit::Batch {
            edits: vec![
                Edit::Global {
                    function: global.clone(),
                    at: proposal.start,
                    size: proposal.size,
                    name: "atlas_pending_structure".into(),
                    source: source.clone(),
                },
                Edit::GlobalField {
                    function: global,
                    at: proposal.start,
                    offset: proposal.offset,
                    size: proposal.width.unwrap_or(4),
                    part: atlas_api::Part::Name,
                    text: "atlas_pending_field".into(),
                    source,
                },
            ],
        },
        vec!["atlas_pending_structure", "atlas_pending_field"],
    ));
    let merged = f(tiny::TINY_MERGED);
    let c = a.function_c(at, &merged).expect("merged C");
    let value = c
        .values
        .iter()
        .find(|v| v.storage.is_some())
        .expect("a value");
    edits.push((
        merged.clone(),
        Edit::Value {
            function: merged,
            storage: value.storage.clone().unwrap(),
            name: "atlas_pending_value".into(),
            source: Source::Reading {
                corpus: None,
                image: "libSceTiny.sprx".into(),
                at: format!("{:#x}", c.address),
            },
        },
        vec!["atlas_pending_value"],
    ));
    let split = f(tiny::TINY_SPLIT_REGISTER);
    let c = a.function_c(at, &split).expect("split C");
    let panel = c
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .filter_map(|t| match &t.subject {
            Some(Subject::Local { storage }) => a
                .split_panel(
                    at,
                    &LocalId {
                        function: split.clone(),
                        storage: storage.clone(),
                    },
                )
                .ok(),
            _ => None,
        })
        .find(|p| p.definitions.iter().filter(|d| d.key.is_some()).count() >= 2)
        .expect("split definitions");
    let mut parts = Vec::new();
    for d in &panel.definitions {
        let Some(storage) = d.key.clone() else {
            continue;
        };
        if parts
            .iter()
            .any(|p: &atlas_api::SplitPart| p.storage == storage)
        {
            continue;
        }
        parts.push(atlas_api::SplitPart {
            storage,
            range: None,
            name: format!("atlas_pending_split_{}", parts.len()),
            ty: d.ty.clone(),
        });
    }
    edits.push((
        split.clone(),
        Edit::SplitLocal {
            function: split,
            parts,
            source: panel.source.expect("split source").pick,
        },
        vec!["atlas_pending_split_0", "atlas_pending_split_1"],
    ));
    drop(a);
    for (function, edit, names) in edits {
        let mut a = open();
        let at = a.revision();
        let before = a.function_c(at, &function).expect("before");
        let history = a.history(at).expect("history");
        let unsaved = a.unsaved(at).expect("unsaved");
        let ask = TrialAsk::Edits {
            function: function.clone(),
            edit: Box::new(edit.clone()),
        };
        let tried = a.trial(at, &ask).expect("pending names tried");
        for name in names {
            assert!(
                tried.iter().flat_map(|l| &l.tokens).any(|t| t.text == name),
                "trial lacks {name}"
            );
            assert!(
                !before
                    .lines
                    .iter()
                    .flat_map(|l| &l.tokens)
                    .any(|t| t.text == name),
                "control already has {name}"
            );
        }
        assert_eq!(a.trial(at, &ask).expect("cached"), tried);
        assert_eq!(a.function_c(at, &function).expect("unchanged"), before);
        assert_eq!(a.revision(), at);
        assert_eq!(a.history(at).expect("history unchanged"), history);
        assert_eq!(a.unsaved(at).expect("unsaved unchanged"), unsaved);
        let invalid = Edit::Batch {
            edits: vec![
                edit.clone(),
                Edit::GlobalVariable {
                    function: function.clone(),
                    at: 0,
                    size: 4,
                    name: "1invalid".into(),
                    ty: None,
                    structure: None,
                    source: Source::Reading {
                        corpus: None,
                        image: "libSceTiny.sprx".into(),
                        at: "0x0".into(),
                    },
                },
            ],
        };
        assert!(a
            .trial(
                at,
                &TrialAsk::Edits {
                    function: function.clone(),
                    edit: Box::new(invalid)
                }
            )
            .is_err());
        assert_eq!(
            a.function_c(at, &function).expect("refusal restored C"),
            before
        );
        assert_eq!(a.history(at).expect("refusal restored history"), history);
        assert_eq!(a.unsaved(at).expect("refusal restored edits"), unsaved);
        run(&mut a, edit).expect("apply");
        assert_eq!(
            a.function_c(a.revision(), &function)
                .expect("applied")
                .lines,
            tried
        );
        run(&mut a, Edit::Undo).expect("one undo");
        assert_eq!(
            a.function_c(a.revision(), &function).expect("undone").lines,
            before.lines
        );
    }
}

/// Resolution of the first value reads C; the second value refuses before any request runs.
/// Control: leaving resolution outside the snapshot caches that C, so the later live read
/// no longer increments the decompiler count. The previously warm function must stay cached.
#[test]
fn a_refusal_during_value_resolution_restores_the_live_reader() {
    use atlas_api::{Source, Storage, TrialAsk};
    let function = f(tiny::TINY_MERGED);
    let probe = open();
    let c = probe
        .function_c(probe.revision(), &function)
        .expect("values");
    let storage = c
        .values
        .iter()
        .find_map(|v| v.storage.clone())
        .expect("value");
    let source = Source::Reading {
        corpus: None,
        image: "libSceTiny.sprx".into(),
        at: format!("{:#x}", c.address),
    };
    let value = |storage| Edit::Value {
        function: function.clone(),
        storage,
        name: "atlas_pending_value".into(),
        source: source.clone(),
    };
    for warm in [false, true] {
        let a = open();
        let at = a.revision();
        let other = f("sceTinyStateSet");
        let before = warm.then(|| a.function_c(at, &other).expect("warm reader"));
        let history = a.history(at).expect("history");
        let unsaved = a.unsaved(at).expect("unsaved");
        let ask = TrialAsk::Edits {
            function: function.clone(),
            edit: Box::new(Edit::Batch {
                edits: vec![
                    value(storage.clone()),
                    value(Storage::Register {
                        register: "invented_missing_register".into(),
                        at: "0xffffffffffffffff".into(),
                    }),
                ],
            }),
        };
        assert!(a.trial(at, &ask).is_err());
        let resolved = a.built().1;
        if let Some(before) = before {
            assert_eq!(a.function_c(at, &other).expect("still cached"), before);
            assert_eq!(a.built().1, resolved, "the warm reader was replaced");
        }
        assert_eq!(a.function_c(at, &function).expect("live read"), c);
        assert!(a.built().1 > resolved, "refused resolution kept cached C");
        assert_eq!(a.revision(), at);
        assert_eq!(a.history(at).expect("history unchanged"), history);
        assert_eq!(a.unsaved(at).expect("unsaved unchanged"), unsaved);
    }
}
