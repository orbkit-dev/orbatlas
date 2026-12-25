// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi decision-39, ABI-157: the arity step of the Workbench. sceKernelRename's shape
//! (`abi-core/tests/synthetic/rename-like.json`, floor 2, ceiling 3) laid over a scratch copy of
//! libSceIme's measurement; the person chooses 2 from FreeBSD's syscalls.master:270, and the header
//! declares `rename(from, to)`. The control is the same entry before the choice: `f()`.

mod rename;
mod support;

use atlas_app::workbench::{On, Target};
use atlas_app::Sourced;
use atlas_shared::nid;
use rename::{Tree, RENAME, SOURCE};

/// AC3: the step offers 2 and 3; 4 is refused beside the field with the bounds; 2 asks for its
/// source, and once sourced the declaration is `(from, to)`, the save checks clean and the header
/// says who chose the number. The control: before the choice, `sceKernelRename()`.
#[test]
fn the_arity_step_offers_the_bounds_and_declares_the_chosen_list() {
    let tree = Tree::new("rename");
    let mut wb = tree.wb();
    let n = nid(RENAME);
    let offer = wb.session.arity_choice(&n).expect("measured");
    assert_eq!(vec![2, 3], offer.values);
    assert_eq!("floor 2 .. ceiling 3", offer.bounds);
    assert_eq!(None, offer.exact);
    assert_eq!(None, offer.chosen);
    assert_eq!(
        "int sceKernelRename();",
        wb.session.declaration(&n).expect("declared").text()
    );

    let refused = wb
        .commit(On::Function(&n), Target::Arity, "4")
        .expect_err("outside the bounds");
    assert!(refused.contains("floor 2 .. ceiling 3"), "{refused}");
    assert!(wb.commit(On::Function(&n), Target::Arity, "two").is_err());
    assert_eq!(None, wb.session.arity_choice(&n).expect("measured").chosen);

    let committed = wb
        .commit(On::Function(&n), Target::Arity, "2")
        .expect("within");
    let (then, _) = committed.then.expect("its source is asked for");
    assert_eq!(
        Target::Source {
            what: Sourced::Arity,
            part: "arity"
        },
        then
    );
    // Unsourced, it is not yet settled, and a save is refused.
    assert!(!wb.session.arity_choice(&n).expect("measured").settled);
    assert!(wb
        .session
        .faults()
        .iter()
        .any(|f| f.code == "missing-source"));
    let done = wb.commit(On::Function(&n), then, SOURCE).expect("sourced");
    assert_eq!(None, done.then, "{}", done.message);
    let offer = wb.session.arity_choice(&n).expect("measured");
    assert!(offer.settled);
    assert_eq!(Some(2), offer.chosen);
    assert_eq!(
        "int sceKernelRename(char *from, char *to);",
        wb.session.declaration(&n).expect("declared").text()
    );
    assert!(wb.session.faults().is_empty(), "{:?}", wb.session.faults());
    let message = wb.save(&[]).message;
    assert!(message.starts_with("saved"), "{message}");

    let header = atlas_generate::generate::generate(
        &tree.0.join("names"),
        &tree.0.join("measured/ps4"),
        &["libSceIme".to_string()],
        support::tools().headers(),
    )
    .expect("generates")["libSceIme.h"]
        .replace("\n * ", " ");
    assert!(
        header.contains("int sceKernelRename(char *from, char *to);"),
        "{header}"
    );
    // The header notes the person's choice; the evidence (ATL-34) says it in full.
    assert!(
        header.contains("/* arity 2: a person's choice within the measured floor"),
        "{header}"
    );
    let manual = wb
        .session
        .manual_page(&n)
        .expect("a page")
        .replace('\n', " ");
    assert!(manual.contains("ARITY CHOSEN BY A PERSON"), "{manual}");

    // Cleared, the list waits for the measurement again.
    let cleared = wb
        .commit(On::Function(&n), Target::Arity, "")
        .expect("cleared");
    assert_eq!(None, cleared.then);
    assert_eq!(
        "int sceKernelRename();",
        wb.session.declaration(&n).expect("declared").text()
    );
}

/// The fact the ready step of `n` carries of what the header would leave out (ATL-61), by the
/// steps' one path.
fn writes_less(wb: &atlas_app::workbench::Workbench, n: &str) -> Option<atlas_api::WritesLess> {
    let progress = wb.function_progress(n);
    let steps = atlas_app::steps::of(&wb.session, n, progress.as_ref(), &[]);
    let ready = steps
        .steps
        .iter()
        .find(|s| s.kind == atlas_app::steps::Kind::Ready)
        .expect("a ready step");
    match &ready.reason {
        atlas_api::Reason::NotReady { writes_less, .. } => writes_less.clone(),
        other => panic!("{other:?}"),
    }
}

/// ATL-54 AC7, ATL-61: marking ready is refused while the header would write less than the entry
/// says, naming each argument it leaves out and why, and the ready step carries the same as a
/// fact: the header's line, each argument by its position as the entry writes it, and what the
/// list waits on. Once the chosen arity declares the list, the step carries none, the mark is
/// taken and the row is ready. The control is the refusal before the choice.
#[test]
fn ready_is_refused_until_the_header_declares_the_list() {
    let tree = Tree::new("ready");
    let mut wb = tree.wb();
    let n = nid(RENAME);
    let refused = wb.toggle_ready(&n).expect_err("unspecified");
    assert!(
        refused.contains("`int sceKernelRename();`")
            && refused.contains("argument 1 (char *from) and argument 2 (char *to)")
            && refused.contains("waiting for exact arity: integer floor 2 ≠ ceiling 3"),
        "{refused}"
    );
    let less = writes_less(&wb, &n).expect("the header leaves the list out");
    assert_eq!("int sceKernelRename();", less.header);
    assert_eq!(
        vec![(0, "char *from".to_string()), (1, "char *to".to_string())],
        less.arguments
    );
    assert!(
        matches!(
            &less.left_out,
            Some(atlas_api::LeftOut::Arguments { until }) if !until.is_empty()
        ),
        "{:?}",
        less.left_out
    );
    let committed = wb
        .commit(On::Function(&n), Target::Arity, "2")
        .expect("within");
    let (then, _) = committed.then.expect("its source is asked for");
    wb.commit(On::Function(&n), then, SOURCE).expect("sourced");
    assert_eq!(
        None,
        writes_less(&wb, &n),
        "the header writes the list whole"
    );
    wb.toggle_ready(&n).expect("declared, so it may be marked");
    let marks = wb.marks();
    let row = marks.rows.iter().find(|r| r.nid == n).expect("the row");
    assert_eq!(atlas_generate::progress::Group::Ready, row.group);
    assert!(wb.session.faults().is_empty(), "{:?}", wb.session.faults());
}

/// The rename-like tree with no integer ceiling and the stack bounds given.
fn past_the_registers(name: &str, stack: Option<serde_json::Value>) -> Tree {
    let tree = Tree::new(name);
    let mut measured = support::ime::measured();
    let mut record: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(atlas_testkit::synthetic("rename-like.json")).expect("read"),
    )
    .expect("JSON");
    record["arity"]
        .as_object_mut()
        .expect("arity")
        .remove("ceiling");
    let entry = record.as_object_mut().expect("a record");
    entry.remove("stack_arity");
    if let Some(stack) = stack {
        entry.insert("stack_arity".into(), stack);
    }
    measured["functions"][nid(RENAME)] = record;
    support::ime::write_doc(&tree.0.join("measured/ps4/libSceIme"), &measured);
    tree
}

/// The step of argument `i`, as the lists and the card show it.
fn argument(wb: &atlas_app::workbench::Workbench, n: &str, i: usize) -> atlas_app::steps::Step {
    let progress = wb.function_progress(n);
    atlas_app::steps::of(&wb.session, n, progress.as_ref(), &[])
        .steps
        .into_iter()
        .find(|s| s.kind == atlas_app::steps::Kind::Param && s.position == Some(i))
        .expect("the argument's step")
}

/// atl-107.57: with nothing measured of the stack the step offers counts past six and says so;
/// seven chosen with a source gives the seventh argument a step, which takes its type and its name
/// as the others do, and the header declares all seven. The controls: a stack ceiling of 1 refuses
/// eight, naming it, and one of 0 refuses seven.
#[test]
fn seven_arguments_are_chosen_named_and_declared() {
    let tree = past_the_registers("seven", None);
    let mut wb = tree.wb();
    let n = nid(RENAME);
    let offer = wb.session.arity_choice(&n).expect("measured");
    assert_eq!(Some(&22), offer.values.last());
    assert_eq!(
        Some("nothing measured its stack arguments"),
        offer.stack.as_deref()
    );
    let (then, _) = wb
        .commit(On::Function(&n), Target::Arity, "7")
        .expect("nothing contradicts it")
        .then
        .expect("its source is asked for");
    wb.commit(On::Function(&n), then, SOURCE).expect("sourced");
    assert!(wb.session.arity_choice(&n).expect("measured").settled);
    assert_eq!("not declared", argument(&wb, &n, 6).text);
    for i in 2..7 {
        for (part, text) in [
            (atlas_app::Part::Type, "size_t".to_string()),
            (atlas_app::Part::Name, format!("p{i}")),
        ] {
            let (then, _) = wb
                .commit(On::Function(&n), Target::Param { index: i, part }, &text)
                .expect("placed")
                .then
                .expect("its source is asked for");
            wb.commit(On::Function(&n), then, SOURCE).expect("sourced");
        }
    }
    let step = argument(&wb, &n, 6);
    assert_eq!("p6: size_t", step.text);
    let measure = wb.session.param_measure(&n, 6);
    assert!(measure.starts_with("on the stack"), "{measure}");
    assert!(wb.session.param_measure(&n, 0).starts_with("width"));
    assert_eq!(
        "int sceKernelRename(char *from, char *to, size_t p2, size_t p3, size_t p4, size_t p5, \
         size_t p6);",
        wb.session.declaration(&n).expect("declared").text()
    );
    // An eighth is past the count chosen.
    assert!(wb
        .session
        .set_param(&n, 7, atlas_app::Part::Type, "int")
        .is_err());

    for (ceiling, takes, refuses) in [(1, "7", "8"), (0, "6", "7")] {
        let bound = serde_json::json!({"ceiling": {"value": ceiling, "callers": [], "source": "a test",
            "assumes": "a test", "method": "a test", "task": "ABI-31"}});
        let tree = past_the_registers("bounded", Some(bound));
        let mut wb = tree.wb();
        let refused = wb
            .commit(On::Function(&n), Target::Arity, refuses)
            .expect_err("past the stack ceiling");
        assert!(
            refused.contains(&format!("its callers pass at most {ceiling} on the stack")),
            "{refused}"
        );
        wb.commit(On::Function(&n), Target::Arity, takes)
            .expect("within");
    }
}

/// A float takes no integer register, so after one an argument's place in the list is not its
/// number: each row of the parameters names the argument it is, and what is measured of that. The
/// control is the list with no float, where the two are the same.
#[test]
fn a_row_after_a_float_is_the_argument_it_is_passed_as() {
    let tree = past_the_registers("mixed", None);
    let mut wb = tree.wb();
    let n = nid(RENAME);
    let rows = |wb: &atlas_app::workbench::Workbench| -> Vec<Option<usize>> {
        wb.parameters(&n).1.iter().map(|p| p.argument).collect()
    };
    assert_eq!(vec![Some(0), Some(1)], rows(&wb));
    wb.session
        .set_param(&n, 0, atlas_app::Part::Type, "double")
        .expect("typed");
    // The second in the list is integer argument 0, and argument 1, measured, is not declared.
    assert_eq!(vec![None, Some(0), Some(1)], rows(&wb));
    let (_, params) = wb.parameters(&n);
    assert_eq!(None, params[0].measured.class);
    assert_eq!(Some("pointer"), params[1].measured.class.as_deref());
    assert!(params[2].declared.is_none());
}
