// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-136.17: the steps that settle a function, the Workbench's right panel. Each step is its
//! progress elements, so the list is the progress entry the site and `ps4-abi progress --set` read;
//! every section of the findings aside it replaced is reachable from a step. Each check is paired
//! with a control that shows it failing.

mod rename;
mod support;

use std::collections::BTreeSet;

use atlas_app::findings::Section;
use atlas_app::steps::{self, Evidence, Kind, State, Steps};
use atlas_app::workbench::{On, Target, Workbench};
use atlas_shared::nid;
use rename::{Tree, RENAME, SOURCE};

fn steps_of(wb: &Workbench) -> (Steps, usize) {
    let n = nid(RENAME);
    let marks = wb.marks();
    let findings = wb.findings(&n);
    (
        steps::of(&wb.session, &n, marks.function_progress(&n), &findings),
        findings.len(),
    )
}

fn step(s: &Steps, kind: Kind) -> &steps::Step {
    s.steps.iter().find(|x| x.kind == kind).expect("the step")
}

/// AC4: every section of the findings is reached by a step other than ready's catch-all. The
/// control: a mapping that sends global state nowhere is caught.
#[test]
fn every_findings_section_is_reachable_from_some_step() {
    assert_eq!(
        Vec::<Section>::new(),
        steps::unreached_sections(steps::bears_on)
    );
    let without_global = |f: &atlas_app::findings::Finding| {
        if f.section() == Section::Global {
            Vec::new()
        } else {
            steps::bears_on(f)
        }
    };
    assert_eq!(
        vec![Section::Global],
        steps::unreached_sections(without_global)
    );
}

/// AC1, AC3: the steps in order, each element of the function's progress in exactly one; the arity
/// is the current step, with its form, until a person chooses it; a sourced choice makes it done and
/// moves the current step on. Every findings line is shown by some step (the control drops one).
#[test]
fn the_steps_are_the_progress_elements_in_order() {
    let tree = Tree::new("steps");
    let mut wb = tree.wb();
    let (s, findings) = steps_of(&wb);
    let kinds: Vec<(Kind, Option<usize>)> = s.steps.iter().map(|x| (x.kind, x.position)).collect();
    assert_eq!(
        vec![
            (Kind::Name, None),
            (Kind::Returns, None),
            (Kind::Arity, None),
            (Kind::Param, Some(0)),
            (Kind::Param, Some(1)),
            // Up to the ceiling while the number is open, as progress counts the arguments.
            (Kind::Param, Some(2)),
            (Kind::Doc, None),
            (Kind::Errors, None),
            (Kind::SeeAlso, None),
            (Kind::Ready, None),
        ],
        kinds
    );
    // One path: the elements of the steps are the elements of the progress entry, each once.
    let n = nid(RENAME);
    let marks = wb.marks();
    let entry = marks.function_progress(&n).expect("a progress row");
    let all: Vec<&str> = entry
        .row
        .progress
        .elements
        .iter()
        .map(|e| e.what.as_str())
        .collect();
    let mut in_steps: Vec<&str> = s
        .steps
        .iter()
        .flat_map(|x| x.elements.iter().map(String::as_str))
        .collect();
    in_steps.sort_unstable();
    let mut sorted = all.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, in_steps);
    assert_eq!(all.len(), all.iter().collect::<BTreeSet<_>>().len());

    let arity = step(&s, Kind::Arity);
    assert_eq!(State::Current, arity.state);
    assert_eq!(Some(2), s.current);
    assert!(arity.form);
    assert_eq!("measured floor 2 .. ceiling 3: choose it", arity.text);
    assert_eq!(State::Done, step(&s, Kind::Name).state);
    assert_eq!(State::Done, step(&s, Kind::Returns).state);
    assert_eq!(State::Todo, step(&s, Kind::Ready).state);
    assert!(step(&s, Kind::Ready).why.contains("exact integer arity"));

    assert_eq!(Vec::<usize>::new(), steps::unreached_findings(&s, findings));
    let mut fewer = s.clone();
    for st in &mut fewer.steps {
        st.evidence
            .retain(|e| !matches!(e, Evidence::Finding { index: 0, .. }));
    }
    assert_eq!(vec![0], steps::unreached_findings(&fewer, findings));

    // The arity chosen and sourced: done, and the current step moves on to the doc.
    let committed = wb
        .commit(On::Function(&n), Target::Arity, "2")
        .expect("within the bounds");
    let (then, _) = committed.then.expect("the source is asked for");
    // Unsourced, the step is still a person's to do.
    assert_eq!(State::Current, step(&steps_of(&wb).0, Kind::Arity).state);
    wb.commit(On::Function(&n), then, SOURCE).expect("sourced");
    let (s, _) = steps_of(&wb);
    let arity = step(&s, Kind::Arity);
    assert_eq!(State::Done, arity.state, "{}", arity.why);
    assert_eq!("2, chosen within floor 2 .. ceiling 3", arity.text);
    assert_eq!(State::Current, step(&s, Kind::Doc).state);
    // Two arguments now, as the chosen arity counts them.
    assert!(!s.steps.iter().any(|x| x.position == Some(2)));
}

/// The rename-like record of `tree` as `change` leaves it, the integer arity made exact first
/// (floor 2 = ceiling 2).
fn measured_as(tree: &Tree, change: impl FnOnce(&mut serde_json::Map<String, serde_json::Value>)) {
    let path = tree.0.join("measured/libSceIme.json");
    let mut measured: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("read")).expect("JSON");
    let record = &mut measured["functions"][nid(RENAME)];
    record["arity"]["ceiling"]["value"] = serde_json::json!(2);
    change(record.as_object_mut().expect("record"));
    std::fs::write(&path, measured.to_string()).expect("write");
}

/// AC3, ATL-54 AC5: a step waits only on what a measurement can still give. The return width,
/// which a console run or a new corpus can give (nothing calls the function here), and nothing of
/// a person's open: waiting, with no form. The variadic verdict, which nothing known can give and
/// nothing a person types settles: to do, saying so, never waiting. The control, a float ceiling
/// the list a person chooses can settle (decision-15): to do, with a form and what to choose.
#[test]
fn a_step_waits_only_on_what_a_measurement_can_still_give() {
    let tree = Tree::new("waiting");
    measured_as(&tree, |r| {
        r.remove("returns");
        r.remove("return_use");
    });
    let (s, _) = steps_of(&tree.wb());
    let returns = step(&s, Kind::Returns);
    assert_eq!(State::Waiting, returns.state, "{}", returns.why);
    assert!(returns.why.contains("return width"), "{}", returns.why);
    assert!(returns.open.iter().all(|o| !o.person));
    assert_eq!(State::Done, step(&s, Kind::Arity).state);

    let none = Tree::new("waiting-none");
    measured_as(&none, |r| {
        r.remove("variadic");
    });
    let (s, _) = steps_of(&none.wb());
    let arity = step(&s, Kind::Arity);
    assert_ne!(State::Waiting, arity.state, "{}", arity.why);
    assert_eq!(Some(2), s.current);
    assert!(!arity.form);
    assert!(
        arity
            .why
            .starts_with("no method known can establish it: variadic verdict"),
        "{}",
        arity.why
    );
    assert!(
        arity.why.contains("Nothing a person types settles it"),
        "{}",
        arity.why
    );

    let control = Tree::new("waiting-control");
    measured_as(&control, |r| {
        r.remove("float_arity");
    });
    let (s, _) = steps_of(&control.wb());
    let arity = step(&s, Kind::Arity);
    assert_ne!(State::Waiting, arity.state);
    assert!(arity.form);
    assert!(arity
        .open
        .iter()
        .any(|o| o.person && o.what == "float ceiling"));
    assert!(arity.why.contains("decision-15"), "{}", arity.why);
}

/// ps4-abi ABI-158 AC5, ps4-abi decision-40: a section carried from FreeBSD's page settles the doc or the errors
/// step as a person's choice. The control: the same entry carrying nothing leaves both to do.
#[test]
fn a_carried_section_settles_the_doc_or_the_errors_step() {
    let tree = Tree::new("carried");
    let (s, _) = steps_of(&tree.wb());
    assert_ne!(State::Done, step(&s, Kind::Doc).state, "control");
    assert_ne!(State::Done, step(&s, Kind::Errors).state, "control");
    let path = tree.0.join("names/libSceIme.yaml");
    let text = std::fs::read_to_string(&path).expect("read");
    let carried = text.replacen(
        "  returns: \"int\"\n",
        "  returns: \"int\"\n  freebsd_page: \"rename(2)\"\n  carry:\n  - {\"section\": \"DESCRIPTION\", \"paragraphs\": [\"0123abcd\"]}\n  - {\"section\": \"ERRORS\", \"paragraphs\": [\"89ef4567\"]}\n",
        1,
    );
    assert_ne!(text, carried);
    std::fs::write(&path, carried).expect("write");
    let (s, _) = steps_of(&tree.wb());
    for kind in [Kind::Doc, Kind::Errors] {
        let st = step(&s, kind);
        assert_eq!(State::Done, st.state, "{kind:?}: {}", st.why);
        assert!(
            st.text.contains("carried from FreeBSD's rename(2)"),
            "{}",
            st.text
        );
    }
}

/// ps4-abi ABI-159, criterion 4: a layout the measurement has through an integer position at or above the
/// ceiling (a caller's leftover pointer; pthread_once's arg 2 under ceiling 2) is no argument: the
/// list offers no step at that position and no step holds its elements, and progress says why it
/// left it out. The control: the same layout through a position below the ceiling is that
/// argument's.
#[test]
fn no_argument_step_is_offered_at_or_above_the_ceiling() {
    let with_layout = |name: &str, arg: u64| -> (Steps, Vec<String>) {
        let tree = Tree::new(name);
        let file = tree.0.join("measured/libSceIme.json");
        let mut measured: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file).expect("read")).expect("JSON");
        let key = format!("libSceIme:{}:arg{arg}", nid(RENAME));
        measured["structures"][&key] = serde_json::json!({
            "from": {"function_nid": nid(RENAME), "arg": arg},
            "accesses": [],
        });
        std::fs::write(&file, measured.to_string()).expect("write");
        let wb = tree.wb();
        let (s, _) = steps_of(&wb);
        let notes = wb
            .marks()
            .function_progress(&nid(RENAME))
            .expect("a progress row")
            .row
            .progress
            .not_applicable
            .clone();
        (s, notes)
    };
    let holds = |s: &Steps, arg: u64| {
        s.steps
            .iter()
            .flat_map(|x| &x.elements)
            .any(|e| e.starts_with(&format!("libSceIme:{}:arg{arg}:", nid(RENAME))))
    };
    // The ceiling is 3: positions 0, 1 and 2 are arguments, 3 is not.
    let (s, notes) = with_layout("past-ceiling", 3);
    assert!(!s.steps.iter().any(|x| x.position == Some(3)), "{s:?}");
    assert!(!holds(&s, 3));
    assert!(
        notes.iter().any(|n| n.contains(":arg3: reached through")),
        "{notes:?}"
    );

    let (s, notes) = with_layout("under-ceiling", 1);
    let arg1 = s
        .steps
        .iter()
        .find(|x| x.kind == Kind::Param && x.position == Some(1))
        .expect("arg 1");
    // Its elements are listed (ready's, the structure's: see the test below), never arg 1's.
    assert!(holds(&s, 1), "{s:?}");
    assert!(arg1.elements.iter().all(|e| !e.contains(":arg1:")));
    assert!(!notes.iter().any(|n| n.contains("reached through")));
}

/// The owner's sceKernelStat (2026-10-15): an argument `struct X *` whose name and type are held,
/// sourced, is done, though the size of the structure it points to is not measured; that size is
/// not asked on the argument's step but is still listed as open, on ready's, and waits on a console
/// run there. The control: an argument whose own name and type are open (arg 2 under the ceiling)
/// stays a step to do; and the size, unmeasured, is in no step's elements but ready's.
#[test]
fn an_argument_is_done_while_the_structure_it_points_to_waits_on_its_size() {
    let tree = Tree::new("points-to");
    let names = tree.0.join("names/libSceIme.yaml");
    let text = std::fs::read_to_string(&names).expect("read");
    let typed = text.replacen(
        "\"name\": \"to\", \"type\": \"char *\"",
        "\"name\": \"to\", \"type\": \"struct points_to *\"",
        1,
    );
    assert_ne!(text, typed);
    std::fs::write(&names, typed).expect("write");
    let file = tree.0.join("measured/libSceIme.json");
    let mut measured: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).expect("read")).expect("JSON");
    let key = format!("libSceIme:{}:arg1", nid(RENAME));
    measured["structures"][&key] = serde_json::json!({
        "from": {"function_nid": nid(RENAME), "arg": 1},
        "accesses": [],
    });
    std::fs::write(&file, measured.to_string()).expect("write");
    let wb = tree.wb();
    let (s, _) = steps_of(&wb);
    let param = |p: usize| {
        s.steps
            .iter()
            .find(|x| x.kind == Kind::Param && x.position == Some(p))
            .expect("the argument's step")
    };
    let size = format!("{key}: size");
    let arg1 = param(1);
    assert_eq!("to: struct points_to *", arg1.text);
    assert_eq!(State::Done, arg1.state, "{}: {:?}", arg1.why, arg1.open);
    assert!(
        arg1.open.iter().all(|o| !o.what.contains(":arg1: ")),
        "{:?}",
        arg1.open
    );
    // Control: arg 2's own name and type are open, so its step is still to do.
    assert_ne!(State::Done, param(2).state);
    // The size is still open, said where it now lives: ready's, waiting on a console run.
    let ready = step(&s, Kind::Ready);
    assert!(ready.elements.contains(&size), "{:?}", ready.elements);
    assert!(
        ready.open.iter().any(|o| o.what == size && o.console),
        "{:?}",
        ready.open
    );
    assert!(ready.why.contains(&size), "{}", ready.why);
    let holders: Vec<_> = s
        .steps
        .iter()
        .filter(|x| x.elements.contains(&size))
        .map(|x| x.kind)
        .collect();
    assert_eq!(vec![Kind::Ready], holders);
}
