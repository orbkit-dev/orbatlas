//! ATL-24: the stack protector the compiler inserted, folded in the C into one line, over
//! atlas-fake's recording of atlas-app over tiny.c (recordings/tiny.json), by accessibility label:
//! tiny's sceTinyCanary stores __stack_chk_guard at rbp-0x10, compares it before its return and
//! calls __stack_chk_fail (by its NID). Folded by default; a click on the fold's line shows what it hides and a
//! second folds it again; View > Show compiler-inserted code shows every fold; the canary's local
//! is labelled `canary (compiler)` in Customize variable, and a measured access to the guard
//! `stack protector` where the global is named. Every check is paired with a control.

mod support;

use atlas_api::{Fold, FunctionId, Subject};
use atlas_fake::Fake;
use atlas_ui::views::code::fold_label;
use atlas_ui::views::global::access_line;
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::Key;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{harness_sized, has, right_click, shot};

const SIZE: (f32, f32) = (1440.0, 1200.0);

/// sceTinyCanary, by its NID: the function of tiny's recording whose C folds.
fn canary() -> FunctionId {
    Fake::tiny()
        .recording()
        .c
        .iter()
        .find(|c| !c.folds.is_empty())
        .map(|c| c.function.clone())
        .expect("tiny's recording has a C with a fold")
}

fn fold() -> Fold {
    let f = canary();
    Fake::tiny()
        .recording()
        .c
        .iter()
        .find(|c| c.function == f)
        .and_then(|c| c.folds.first().cloned())
        .expect("its fold")
}

/// The function the views are asked about, which has no canary: the control.
fn plain() -> FunctionId {
    Fake::tiny()
        .recording()
        .c
        .iter()
        .find(|c| c.name == "sceTinyPassesSecond")
        .map(|c| c.function.clone())
        .expect("tiny's recording has sceTinyPassesSecond's C")
}

fn open(f: FunctionId) -> Harness<'static, AtlasUi> {
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.show_tab(Tab::Code);
    app.sel.function = Some(f);
    let mut h = harness_sized(app, SIZE);
    h.run_steps(3);
    h
}

fn click(h: &mut Harness<'_, AtlasUi>, label: &str) {
    h.query_all_by_label(label)
        .next()
        .unwrap_or_else(|| panic!("no {label:?} drawn"))
        .click();
    h.run_steps(3);
}

fn button(h: &mut Harness<'_, AtlasUi>, label: &str) {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .unwrap_or_else(|| panic!("no button {label:?}"))
        .click();
    h.run_steps(3);
}

/// What the C shows of the protector: its fold's line, folded or open, and what decomp makes of
/// its `ud2` after the failing call (tiny leaves __stack_chk_fail by its NID).
fn drawn(h: &Harness<'_, AtlasUi>) -> (bool, bool, bool) {
    let f = fold();
    (
        has(h, &fold_label(&f, true)),
        has(h, &fold_label(&f, false)),
        has(h, "invalidInstructionException"),
    )
}

/// Folded by default: one line naming the slot, no failing call, the call and the return
/// kept; a click on the line shows what it hides, a second folds it again. The controls: a function
/// with no canary draws no fold, and the C's lines are the same whether folded or not.
#[test]
fn the_canary_is_folded_and_a_click_on_its_line_shows_it() {
    let mut h = open(canary());
    assert_eq!((true, false, false), drawn(&h), "folded by default");
    assert!(has(&h, "clock_gettime"), "the call is kept");
    assert!(
        h.query_all_by_label_contains("return").next().is_some(),
        "the return is kept"
    );
    shot(&mut h, "canary-folded");
    let lines = h.state().code.lines().len();
    let shown = h.state().code.shown_lines().len();
    assert_eq!(lines - fold().hidden.len(), shown);

    click(&mut h, &fold_label(&fold(), true));
    assert_eq!((false, true, true), drawn(&h), "opened by a click");
    assert_eq!(lines, h.state().code.shown_lines().len());
    shot(&mut h, "canary-open");
    click(&mut h, &fold_label(&fold(), false));
    assert_eq!((true, false, false), drawn(&h), "folded again");

    // The controls: no canary, no fold; and the C answered is the same one.
    let h = open(plain());
    assert!(h.state().code.folds().is_empty());
    assert!(!h
        .query_all_by_label_contains("stack protector")
        .any(|_| true));
    assert_eq!(lines, open(canary()).state().code.lines().len());
}

/// View > Show compiler-inserted code shows every fold open, no fold's line drawn, and again
/// folds them. The control: the menu's other commands leave the fold as it is.
#[test]
fn view_show_compiler_inserted_code_shows_it() {
    let mut h = open(canary());
    button(&mut h, "View");
    button(&mut h, "The C");
    assert_eq!(
        (true, false, false),
        drawn(&h),
        "another command folds nothing open"
    );
    button(&mut h, "View");
    button(&mut h, "Show compiler-inserted code");
    assert!(h.state().code.compiler);
    assert_eq!((false, false, true), drawn(&h), "every fold shown");
    shot(&mut h, "canary-compiler");
    button(&mut h, "View");
    button(&mut h, "Show compiler-inserted code");
    assert_eq!((true, false, false), drawn(&h), "folded again");
}

/// The canary's local is labelled `canary (compiler)` in Customize variable, opened from its
/// token once the fold is open. The control: another local of the same C is labelled nothing.
#[test]
fn the_canarys_local_is_labelled_in_customize_variable() {
    let f = fold();
    let slot = f.slot.clone().expect("its slot");
    let c = Fake::tiny()
        .recording()
        .c
        .iter()
        .find(|c| c.function == canary())
        .cloned()
        .expect("the C");
    let token_of = |pick: &dyn Fn(&atlas_api::Storage) -> bool| {
        c.lines
            .iter()
            .flat_map(|l| &l.tokens)
            .find(|t| matches!(&t.subject, Some(Subject::Local { storage }) if pick(storage)))
            .map(|t| t.text.clone())
            .expect("a local")
    };
    let canary_local = token_of(&|s| *s == slot);
    let other = token_of(&|s| *s != slot);

    let mut h = open(canary());
    click(&mut h, &fold_label(&f, true));
    right_click(&mut h, &canary_local);
    button(&mut h, "Rename or retype…");
    assert!(h.state().code.customize_open());
    assert!(
        h.query_all_by_label_contains("canary (compiler)")
            .next()
            .is_some(),
        "the slot's label"
    );
    shot(&mut h, "canary-customize");
    h.key_press(Key::Escape);
    h.run_steps(3);

    // The control.
    let mut h = open(canary());
    right_click(&mut h, &other);
    button(&mut h, "Rename or retype…");
    assert!(h.state().code.customize_open());
    assert!(
        h.query_all_by_label_contains("canary (compiler)")
            .next()
            .is_none(),
        "{other} is no canary"
    );
}

/// A measured access to the guard is labelled `stack protector` where the global is named. The
/// control: an access to another global of tiny's (gTinyCounter, which fnBumps bumps) is labelled
/// nothing.
#[test]
fn a_measured_access_to_the_guard_is_labelled_stack_protector() {
    let mut h = open(canary());
    click(&mut h, &fold_label(&fold(), true));
    right_click(&mut h, "__stack_chk_guard");
    button(&mut h, "Name…");
    // Before the accesses are unfolded, none is drawn: the control of the label below.
    assert!(!h
        .query_all_by_label_contains("· stack protector")
        .any(|_| true));
    h.query_all_by_label_contains("measured access")
        .next()
        .expect("the accesses")
        .click();
    h.run_steps(3);
    assert!(
        h.query_all_by_label_contains("· stack protector")
            .next()
            .is_some(),
        "the guard's access"
    );
    shot(&mut h, "canary-access");

    // The control: every access to any other global is labelled nothing.
    let recording = Fake::tiny().recording().clone();
    let others: Vec<&atlas_api::Access> = recording
        .code_views
        .globals
        .iter()
        .filter_map(|(_, p)| p.as_ref().ok())
        .filter(|p| {
            p.object
                .as_ref()
                .is_none_or(|o| o.name != "__stack_chk_guard")
        })
        .flat_map(|p| &p.accesses)
        .collect();
    assert!(!others.is_empty());
    assert!(others.iter().all(|a| a.role.is_none()));
    assert!(others
        .iter()
        .all(|a| !access_line(a).contains("stack protector")));
}
