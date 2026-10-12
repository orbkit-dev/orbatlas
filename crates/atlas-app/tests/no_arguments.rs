// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-76: a function that takes no argument is declared `(void)` from the app. sceKernelRename's
//! shape (`rename-like.json`) laid over a scratch copy of libSceIme's measurement with its integer
//! bounds replaced by each test's, its float and stack ceilings 0 as the file measures them, and a
//! names entry with a sourced return type and no parameter list. Each check has its control: a
//! floor above 0, a count not settled, the list before the edit.

mod support;

use atlas_app::workbench::{On, Target, Workbench};
use atlas_app::{NamesPath, Session};
use atlas_choices::names;
use atlas_shared::nid;
use serde_json::{json, Value};

const F: &str = "sceKernelRename";
const SOURCE: &str =
    "freebsd 5ed7eb0d97ba4436218e810f61bd059acba984c2 sys/kern/syscalls.master:270";

struct Tree(std::path::PathBuf);

impl Tree {
    /// The tree with `arity` as the function's integer bounds, and `params` in its entry where
    /// given (a YAML line of the entry, `  params: []`).
    fn new(name: &str, arity: Value, params: Option<&str>) -> Tree {
        Tree::with(name, arity, params, |_| {})
    }

    /// [`Tree::new`], with `change` made to the function's record.
    fn with(
        name: &str,
        arity: Value,
        params: Option<&str>,
        change: impl FnOnce(&mut Value),
    ) -> Tree {
        let dir = std::env::temp_dir().join(format!(
            "orbatlas-no-arguments-{name}-{}",
            std::process::id()
        ));
        for sub in ["names", "measured"] {
            std::fs::create_dir_all(dir.join(sub)).expect("mkdir");
        }
        let mut measured: Value = support::ime::measured();
        let mut record: Value = serde_json::from_str(
            &std::fs::read_to_string(atlas_testkit::synthetic("rename-like.json")).expect("read"),
        )
        .expect("JSON");
        record["arity"] = arity;
        record["classes"] = json!([]);
        change(&mut record);
        measured["functions"][nid(F)] = record;
        std::fs::write(dir.join("measured/libSceIme.json"), measured.to_string()).expect("write");
        let names = format!(
            "schema: \"{}\"\nlibrary: \"libSceIme\"\n\nfunctions:\n- function: \"{F}\"\n  \
             returns: \"int\"\n{}  sources:\n  - {{\"for\": [\"returns\"], \"kind\": \"reading\", \
             \"image\": \"libSceIme.sprx\", \"at\": \"0x162e0\"}}\n",
            names::SCHEMA,
            params.map(|p| format!("{p}\n")).unwrap_or_default()
        );
        std::fs::write(dir.join("names/libSceIme.yaml"), names).expect("write");
        Tree(dir)
    }

    fn wb(&self) -> Workbench {
        let path = NamesPath::new(self.0.join("names/libSceIme.yaml")).expect("a names path");
        let session = Session::open(path, &self.0.join("measured/libSceIme.json"))
            .expect("opens")
            .with_tools(support::tools().clone());
        Workbench::new(session)
    }

    fn names(&self) -> String {
        std::fs::read_to_string(self.0.join("names/libSceIme.yaml")).expect("read")
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn bound(value: u64, task: &str) -> Value {
    json!({"value": value, "callers": ["libSceIme.sprx:fn_0:0x10"], "source": "a test",
           "assumes": "a test", "method": "a test", "task": task})
}

/// Measured exactly 0: a ceiling of 0, the floor 0.
fn none_measured() -> Value {
    json!({"floor": {"value": 0, "source": "a test", "assumes": "a test", "method": "a test",
                     "task": "ABI-1"},
           "ceiling": bound(0, "ABI-7")})
}

/// The fact the ready step carries of what the header would leave out (ATL-61), by the steps'
/// one path.
fn writes_less(wb: &Workbench, n: &str) -> Option<atlas_api::WritesLess> {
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

/// AC1: measured with exactly 0 arguments and no list, the header claims nothing and ready is
/// refused, the refusal and the ready step saying the one way on; declared (void), the header
/// writes `(void)`, the step carries nothing left out, the mark is taken, check is clean and the
/// file says `params: []`. The control is the same function before the edit.
#[test]
fn a_function_measured_with_no_argument_is_declared_void_in_one_edit() {
    let tree = Tree::new("measured", none_measured(), None);
    let mut wb = tree.wb();
    let n = nid(F);
    assert_eq!(
        "int sceKernelRename();",
        wb.session.declaration(&n).expect("declared").text()
    );
    assert!(wb.session.settled_at_none(&n));
    let less = writes_less(&wb, &n).expect("the header claims nothing of the list");
    assert!(less.takes_none, "{less:?}");
    let refused = wb.toggle_ready(&n).expect_err("unspecified");
    assert!(refused.contains("declare it (void) first"), "{refused}");

    wb.session.declare_no_arguments(&n).expect("settled at 0");
    assert_eq!(
        "int sceKernelRename(void);",
        wb.session.declaration(&n).expect("declared").text()
    );
    assert_eq!(None, writes_less(&wb, &n));
    let again = wb
        .session
        .declare_no_arguments(&n)
        .expect_err("declared already");
    assert!(again.0.contains("already"), "{}", again.0);
    wb.toggle_ready(&n).expect("the header writes all of it");
    assert!(wb.session.faults().is_empty(), "{:?}", wb.session.faults());
    let message = wb.save(&[]).message;
    assert!(message.starts_with("saved"), "{message}");
    assert!(
        tree.names().contains("\n  params: []\n"),
        "{}",
        tree.names()
    );
}

/// AC1's control: a floor above 0 offers no `(void)`, refuses the edit, and check refuses a
/// `params: []` written by hand as fewer than the floor; the same list behind a measured 0 is
/// clean. The count not settled (no ceiling) refuses it too.
#[test]
fn a_floor_above_zero_never_gets_void() {
    let floor = json!({"floor": {"value": 1, "source": "a test", "assumes": "a test",
                                 "method": "a test", "task": "ABI-1"},
                       "ceiling": bound(1, "ABI-7")});
    let tree = Tree::new("floor", floor.clone(), None);
    let mut wb = tree.wb();
    let n = nid(F);
    assert!(!wb.session.settled_at_none(&n));
    assert!(!writes_less(&wb, &n).expect("no list").takes_none);
    let refused = wb.session.declare_no_arguments(&n).expect_err("floor 1");
    assert!(refused.0.contains("floor 1 .. ceiling 1"), "{}", refused.0);
    assert_eq!(None, wb.session.names()["functions"][0].get("params"));

    let open = json!({"floor": {"value": 0, "source": "a test", "assumes": "a test",
                                "method": "a test", "task": "ABI-1"}});
    let tree = Tree::new("open", open, None);
    let mut wb = tree.wb();
    assert!(wb.session.declare_no_arguments(&n).is_err());

    let fewer = |arity: Value, name: &str| {
        let tree = Tree::new(name, arity, Some("  params: []"));
        let wb = tree.wb();
        wb.session
            .faults()
            .iter()
            .any(|f| f.code == "fewer-than-the-floor")
    };
    assert!(fewer(floor, "hand-floor"), "params: [] under floor 1");
    assert!(
        !fewer(none_measured(), "hand-none"),
        "the control: params: [] under 0"
    );
}

/// 0 chosen within the bounds (nothing measures the integer count) writes `params: []` with the
/// arity, its source the arity's; sourced, the header writes `(void)`. Another count chosen takes
/// the empty list back, and so does clearing the choice. The control: before the choice, `()`.
#[test]
fn zero_chosen_within_the_bounds_declares_void_with_its_source() {
    let tree = Tree::new("chosen", json!({}), None);
    let mut wb = tree.wb();
    let n = nid(F);
    assert_eq!(
        "int sceKernelRename();",
        wb.session.declaration(&n).expect("declared").text()
    );
    let entry = |wb: &Workbench| wb.session.names()["functions"][0].clone();
    let committed = wb
        .commit(On::Function(&n), Target::Arity, "0")
        .expect("within");
    assert_eq!(Some(&json!([])), entry(&wb).get("params"));
    let (then, _) = committed.then.expect("its source is asked for");
    wb.commit(On::Function(&n), then, SOURCE).expect("sourced");
    assert!(wb.session.settled_at_none(&n));
    assert_eq!(
        "int sceKernelRename(void);",
        wb.session.declaration(&n).expect("declared").text()
    );
    assert_eq!(None, writes_less(&wb, &n));
    assert!(wb.session.faults().is_empty(), "{:?}", wb.session.faults());

    wb.commit(On::Function(&n), Target::Arity, "2")
        .expect("within");
    assert_eq!(None, entry(&wb).get("params"));
    wb.commit(On::Function(&n), Target::Arity, "0")
        .expect("within");
    wb.commit(On::Function(&n), Target::Arity, "")
        .expect("cleared");
    assert_eq!(None, entry(&wb).get("params"));
}

/// Removing the last parameter keeps no list (it claims nothing), unless the count is settled at
/// 0: then `params: []`. The control is the same removal where the count is not settled.
#[test]
fn removing_the_last_parameter_keeps_void_only_where_the_count_is_zero() {
    let one = "  params:\n  - {\"type\": \"int\"}";
    let tree = Tree::new("remove-none", none_measured(), Some(one));
    let mut wb = tree.wb();
    let n = nid(F);
    wb.session.remove_param(&n, 0).expect("removed");
    assert_eq!(
        Some(&json!([])),
        wb.session.names()["functions"][0].get("params")
    );

    let tree = Tree::new("remove-open", json!({}), Some(one));
    let mut wb = tree.wb();
    wb.session.remove_param(&n, 0).expect("removed");
    assert_eq!(None, wb.session.names()["functions"][0].get("params"));
}

/// The record with no float and no stack ceiling measured (sceKernelRename's in orbdata, ATL-54),
/// and `floor` as the float or stack floor where given.
fn no_ceilings(floor: Option<(&'static str, u64)>) -> impl FnOnce(&mut Value) {
    move |record: &mut Value| {
        let r = record.as_object_mut().expect("a record");
        r.remove("float_arity");
        r.remove("stack_arity");
        if let Some((key, value)) = floor {
            r.insert(
                key.into(),
                json!({"floor": {"value": value, "source": "a test", "assumes": "a test",
                                 "method": "a test", "task": "ABI-38"}}),
            );
        }
    }
}

/// ATL-78 (decision-15 amended): 0 chosen within the bounds, with its source, settles the float
/// and stack argument counts too, where nothing measures them: the header writes `(void)`, the
/// ready step carries nothing left out, the mark is taken and check is clean. The controls: before
/// the choice the header claims nothing; a float or a stack floor above 0 refuses the 0 (and
/// `(void)` on a count measured 0), naming the measurement, and nothing is written.
#[test]
fn zero_chosen_settles_every_kind_of_argument() {
    let tree = Tree::with("chosen-every", json!({}), None, no_ceilings(None));
    let mut wb = tree.wb();
    let n = nid(F);
    assert_eq!(
        "int sceKernelRename();",
        wb.session.declaration(&n).expect("declared").text(),
        "the control: before the choice"
    );
    let committed = wb
        .commit(On::Function(&n), Target::Arity, "0")
        .expect("within");
    let (then, _) = committed.then.expect("its source is asked for");
    wb.commit(On::Function(&n), then, SOURCE).expect("sourced");
    assert_eq!(
        "int sceKernelRename(void);",
        wb.session.declaration(&n).expect("declared").text()
    );
    assert_eq!(None, writes_less(&wb, &n));
    wb.toggle_ready(&n).expect("the header writes all of it");
    assert!(wb.session.faults().is_empty(), "{:?}", wb.session.faults());

    for (key, what) in [("float_arity", "float"), ("stack_arity", "stack")] {
        let tree = Tree::with(
            &format!("seen-{what}"),
            json!({}),
            None,
            no_ceilings(Some((key, 1))),
        );
        let mut wb = tree.wb();
        let refused = wb
            .commit(On::Function(&n), Target::Arity, "0")
            .expect_err("a floor above 0");
        assert!(
            refused.contains(&format!("the measured {what} floor 1")),
            "{refused}"
        );
        assert_eq!(None, wb.session.names()["functions"][0].get("arity"));
        assert_eq!(None, wb.session.names()["functions"][0].get("params"));
        // Control: another count is taken over the same measurement.
        wb.commit(On::Function(&n), Target::Arity, "2")
            .expect("within");

        let tree = Tree::with(
            &format!("measured-{what}"),
            none_measured(),
            None,
            no_ceilings(Some((key, 1))),
        );
        let mut wb = tree.wb();
        let refused = wb.session.declare_no_arguments(&n).expect_err("seen");
        assert!(
            refused.0.contains(&format!("the measured {what} floor 1")),
            "{}",
            refused.0
        );
    }
}

/// The arity step of `n`, by the steps' one path.
fn arity_step(wb: &Workbench, n: &str) -> atlas_app::steps::Step {
    let progress = wb.function_progress(n);
    atlas_app::steps::of(&wb.session, n, progress.as_ref(), &[])
        .steps
        .into_iter()
        .find(|s| s.kind == atlas_app::steps::Kind::Arity)
        .expect("an arity step")
}

/// The record with `stack` as its stack bounds, the float ceiling 0 as the file measures it.
fn stack(bounds: Value) -> impl FnOnce(&mut Value) {
    move |record: &mut Value| record["stack_arity"] = bounds
}

/// ATL-78 follow-up (sceKernelGetDirectMemorySize's shape): callers pass at most 0 integer and 0
/// float arguments and at most 3 on the stack, and nothing measures a floor. The integer count is
/// measured 0, the stack count is not: the arity step is the person's, its count open (never held
/// as measured), offering 0 and no `(void)` before it; 0 chosen with the person's reading settles
/// the float and stack counts too, so the header writes `(void)`, ready is taken and check is
/// clean, the step holding the chosen 0. The controls: measured exactly 0 of every kind, the step
/// is done with no form and `(void)` offered; an integer floor 1 offers no 0 and refuses it.
#[test]
fn an_open_stack_count_beside_a_measured_zero_is_the_persons_to_choose() {
    let open = || stack(json!({"ceiling": bound(3, "ABI-31")}));
    let ceiling_zero = json!({"ceiling": bound(0, "ABI-7")});
    let tree = Tree::with("stack-open", ceiling_zero.clone(), None, open());
    let mut wb = tree.wb();
    let n = nid(F);
    let step = arity_step(&wb, &n);
    assert_eq!(atlas_app::steps::State::Current, step.state, "{step:?}");
    assert!(step.form, "no form: nothing to choose");
    assert_eq!(None, step.held, "the count is held as settled");
    assert!(
        step.open
            .iter()
            .any(|o| o.person && o.what == "stack ceiling"),
        "{:?}",
        step.open
    );
    let choice = wb.session.arity_choice(&n).expect("measured");
    assert_eq!(vec![0], choice.values);
    assert!(!wb.session.settled_at_none(&n));
    assert!(!writes_less(&wb, &n).expect("unspecified").takes_none);
    assert!(wb.session.declare_no_arguments(&n).is_err());
    assert_eq!(
        "int sceKernelRename();",
        wb.session.declaration(&n).expect("declared").text()
    );

    let committed = wb
        .commit(On::Function(&n), Target::Arity, "0")
        .expect("within");
    assert_eq!(
        Some(&json!([])),
        wb.session.names()["functions"][0].get("params")
    );
    let (then, _) = committed.then.expect("its source is asked for");
    // The person's reading of the code: it returns before using any argument.
    wb.commit(On::Function(&n), then, "reading libSceIme.sprx 0x162e0")
        .expect("sourced");
    assert!(wb.session.settled_at_none(&n));
    assert_eq!(
        "int sceKernelRename(void);",
        wb.session.declaration(&n).expect("declared").text()
    );
    assert_eq!(None, writes_less(&wb, &n));
    let step = arity_step(&wb, &n);
    assert_eq!(atlas_app::steps::State::Done, step.state, "{step:?}");
    assert_eq!(
        Some(atlas_api::Held::Count {
            count: 0,
            measured: false
        }),
        step.held
    );
    wb.toggle_ready(&n).expect("the header writes all of it");
    assert!(wb.session.faults().is_empty(), "{:?}", wb.session.faults());

    // Control: measured exactly 0 of every kind, nothing to choose and (void) offered.
    let tree = Tree::new("stack-zero", none_measured(), None);
    let wb = tree.wb();
    let step = arity_step(&wb, &n);
    assert_eq!(atlas_app::steps::State::Done, step.state, "{step:?}");
    assert!(!step.form);
    assert_eq!(
        Some(atlas_api::Held::Count {
            count: 0,
            measured: true
        }),
        step.held
    );
    assert!(writes_less(&wb, &n).expect("no list yet").takes_none);

    // Control: an integer floor 1 beside the same open stack count offers no 0, and refuses it.
    let floor = json!({"floor": {"value": 1, "source": "a test", "assumes": "a test",
                                 "method": "a test", "task": "ABI-1"},
                       "ceiling": bound(1, "ABI-7")});
    let tree = Tree::with("stack-floor", floor, None, open());
    let mut wb = tree.wb();
    assert_eq!(
        vec![1],
        wb.session.arity_choice(&n).expect("measured").values
    );
    assert!(arity_step(&wb, &n).form, "the 1 is still to choose");
    let refused = wb
        .commit(On::Function(&n), Target::Arity, "0")
        .expect_err("below the floor");
    assert!(refused.contains("floor 1"), "{refused}");
}
