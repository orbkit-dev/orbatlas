//! ATL-85: a type of its own made from a function's step, over atlas-fake's recording of the
//! synthetic project (tiny.c), by accessibility label. The return type step offers A type of its
//! own…; the family panel opens in the floating window bound to the return, its base proposed from
//! the measured width; each row a value with its own source, proposed under it from the
//! function's call sites (its own image's, a caller corpus's with its corpus); a row with no source
//! is refused at the row and nothing is sent; one edit makes the set and sets the step's type. An
//! argument's step offers it too, the name step none. Every check with its control.

mod support;

use atlas_api::{Atlas, FunctionId};
use atlas_fake::{typed::own, Fake};
use atlas_ui::views::family_panel::{self, BASE, FIX_ROWS, OWN_TYPE};
use atlas_ui::words::{OWN_TYPE as WAY, OWN_TYPE_BUTTON};
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{harness_sized, has};

type H = Harness<'static, AtlasUi>;

/// Tall enough that the card, the list and the panel are drawn whole.
const TALL: (f32, f32) = (1400.0, 2400.0);

fn named(name: &str) -> FunctionId {
    Fake::tiny()
        .recording()
        .functions
        .iter()
        .find(|(_, n)| n == name)
        .map(|(f, _)| f.clone())
        .unwrap_or_else(|| panic!("tiny has no {name}"))
}

/// The steps beside the evidence, `name` chosen, over tiny's recording.
fn harness(name: &str) -> H {
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.show_tab(Tab::Evidence);
    app.show_tab(Tab::Steps);
    app.sel.function = Some(named(name));
    let mut h = harness_sized(app, TALL);
    h.run_steps(4);
    h
}

fn button(h: &mut H, label: &str) {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .unwrap_or_else(|| panic!("no button {label:?}"))
        .click();
    h.run_steps(4);
}

/// The first proposal of the panel's labelled `label` clicked.
fn pick(h: &mut H, label: &str) {
    h.query_all_by_role_and_label(Role::RadioButton, label)
        .next()
        .unwrap_or_else(|| panic!("no {label:?}"))
        .click();
    h.run_steps(4);
}

fn type_into(h: &mut H, field: &str, text: &str) {
    h.get_by_role_and_label(Role::TextInput, field).click();
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, field)
        .type_text(text);
    h.run_steps(4);
}

fn revision(h: &H) -> u64 {
    h.state().atlas.revision().0
}

/// The words of the call site the panel proposes at `k`, the first of each source, as it says
/// them.
fn site_words(k: usize) -> String {
    let fake = Fake::tiny();
    let a: &dyn Atlas = &fake;
    let sites = a
        .call_sites(a.revision(), &named(own::FUNCTION))
        .unwrap_or_else(|r| panic!("{r}"));
    let (s, source) = sites.cited(1).swap_remove(k);
    let caller = s
        .caller
        .as_ref()
        .map_or_else(|| s.image.clone(), |(c, _)| c.clone());
    let image = match source {
        atlas_api::Source::CallSite { corpus, image, .. } => {
            atlas_api::in_corpus(corpus.as_deref(), &image)
        }
        other => panic!("{other:?}"),
    };
    format!("call site in {caller}, {image} {:#x}", s.at)
}

/// The return type step offers a type of its own; its panel floats over the columns, bound to
/// the return, its base the measured width's; a row with no source is refused at its row and
/// nothing is sent; each source given, one edit makes the set and spells the return as it. The
/// controls: no panel before the way is taken; Apply refused while a row is.
#[test]
fn the_return_type_step_makes_a_type_of_its_own() {
    let mut h = harness(own::FUNCTION);
    button(&mut h, "step returns");
    assert!(has(&h, WAY), "the way is not offered");
    assert!(!has(&h, OWN_TYPE), "control: no panel before it is asked");
    button(&mut h, OWN_TYPE_BUTTON);
    assert!(has(&h, OWN_TYPE), "the panel is not open");
    assert!(
        support::in_panel(&h, OWN_TYPE),
        "not in the floating window"
    );
    support::fits(&mut h, "the family panel of a type of its own");
    assert_eq!(support::value_of(&h, BASE).as_deref(), Some("int32_t"));
    type_into(&mut h, "family", own::SET);
    type_into(&mut h, family_panel::FAMILY_NOTE, own::NOTE);
    for (k, (value, name, note)) in own::ROWS.iter().enumerate() {
        if k > 0 {
            h.get_by_role_and_label(Role::Button, family_panel::ANOTHER)
                .click();
            h.run_steps(4);
        }
        let n = k + 1;
        type_into(&mut h, &format!("value {n}"), value);
        type_into(&mut h, &format!("name {n}"), name);
        if !note.is_empty() {
            type_into(&mut h, &format!("note {n}"), note);
        }
    }
    // The first row takes the call site proposed under it; the second has none yet.
    pick(&mut h, &site_words(own::SITES[0]));
    assert!(
        has(&h, "no source is given for this value"),
        "the row is not refused"
    );
    assert!(has(&h, FIX_ROWS), "Apply is not held");
    let before = revision(&h);
    button(&mut h, "Apply");
    assert_eq!(before, revision(&h), "control: nothing is sent");
    // The second row takes a caller corpus's site: its corpus cited with it.
    pick(&mut h, &site_words(own::SITES[1]));
    assert!(!has(&h, "no source is given for this value"));
    assert!(
        h.query_all_by_label_contains(&format!("#define {} 1", own::ROWS[1].1))
            .next()
            .is_some(),
        "the header's line is not shown"
    );
    button(&mut h, "Apply");
    assert_eq!(before + 1, revision(&h), "one edit");
    assert!(h.state().function.own.is_none(), "closed once made");
    assert!(!has(&h, OWN_TYPE));
    // The step's type is the set now.
    let a: &dyn Atlas = &*h.state().atlas;
    let steps = a
        .steps(a.revision(), &named(own::FUNCTION))
        .unwrap_or_else(|r| panic!("{r}"));
    let step = steps
        .steps
        .iter()
        .position(|s| s.kind == "returns")
        .expect("a return type step");
    let fill = a
        .fill_in(
            a.revision(),
            &atlas_api::StepAt {
                function: named(own::FUNCTION),
                step,
            },
        )
        .unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(fill.fields[0].value, vec![own::SET.to_string()]);
}

/// An argument's step offers a type of its own too, its panel bound to the argument. The control:
/// the name step offers none.
#[test]
fn an_argument_s_step_offers_a_type_of_its_own() {
    let mut h = harness("sceTinyTakesMode");
    button(&mut h, "step argument 1");
    assert!(has(&h, WAY), "the way is not offered");
    button(&mut h, OWN_TYPE_BUTTON);
    assert!(has(&h, OWN_TYPE), "the panel is not open");
    assert!(
        h.query_all_by_label_contains("sceTinyTakesMode, argument 1")
            .next()
            .is_some(),
        "not bound to the argument"
    );
    let mut h = harness("sceTinyTakesMode");
    button(&mut h, "step name");
    assert!(!has(&h, WAY), "control: the name step");
}

/// ATL-86: the return type step whose result the measurement sees take values (tiny's
/// fnFlagsGate: -22 returned and compared by a caller, 0 returned), and what its type of its own
/// is offered with, found in the recording.
fn measured_step() -> (atlas_api::StepAt, atlas_api::OwnType) {
    Fake::tiny()
        .recording()
        .function_views
        .fill_ins
        .iter()
        .find_map(|(at, fill)| {
            let own = fill.as_ref().ok()?.own.clone()?;
            (!own.values.is_empty()).then(|| (at.clone(), own))
        })
        .expect("a return type step with values proposed")
}

/// ATL-86: the panel opened from the returns step is proposed the values measured, each a row of
/// its own with every place it is seen proposed under it as a ready source; a proposed row is no
/// name (refused at its name, Apply held, nothing sent: the control); a row is dropped; the one
/// kept, named and sourced, is sent as one edit, the one recorded.
#[test]
fn the_returns_step_proposes_the_values_measured() {
    use atlas_fake::typed::values;
    let (at, own) = measured_step();
    let values_seen: Vec<i64> = own.values.iter().map(|v| v.value).collect();
    assert_eq!(values_seen, vec![-22, 0]);
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.show_tab(Tab::Evidence);
    app.show_tab(Tab::Steps);
    app.sel.function = Some(at.function.clone());
    let mut h = harness_sized(app, TALL);
    h.run_steps(4);
    button(&mut h, "step returns");
    button(&mut h, OWN_TYPE_BUTTON);
    assert!(has(&h, OWN_TYPE), "the panel is not open");
    assert!(
        has(&h, family_panel::MEASURED_ROWS),
        "the proposal is not said"
    );
    assert_eq!(support::value_of(&h, "value 1").as_deref(), Some("-22"));
    assert_eq!(support::value_of(&h, "value 2").as_deref(), Some("0"));
    assert!(has(&h, family_panel::MEASURED_TAG));
    // Each place a value is seen is a ready source under its row: where the code returns it,
    // where a caller compares the result with it, a caller corpus's with its corpus.
    for (w, _) in &own.values[0].seen {
        let words = atlas_ui::words::value_seen_at(w);
        assert!(
            h.query_all_by_role_and_label(Role::RadioButton, &words)
                .next()
                .is_some(),
            "{words:?} is not proposed"
        );
    }
    assert!(
        own.values[0].seen.iter().any(|(w, _)| matches!(
            w,
            atlas_api::Where::Site {
                corpus: Some(_),
                ..
            }
        )),
        "a caller corpus's compare: {own:?}"
    );
    type_into(&mut h, "family", values::SET);
    // A value proposed is no name: refused at it, nothing sent.
    assert!(
        has(&h, "a name is needed"),
        "the proposed rows are not refused"
    );
    assert!(has(&h, FIX_ROWS), "Apply is not held");
    let before = revision(&h);
    button(&mut h, "Apply");
    assert_eq!(before, revision(&h), "control: nothing is sent");
    // The second dropped, the first named and given the place its code returns it.
    h.query_all_by_role_and_label(Role::Button, family_panel::DROP)
        .nth(1)
        .expect("row 2's drop")
        .click();
    h.run_steps(4);
    assert!(
        support::value_of(&h, "value 2").is_none(),
        "row 2 not dropped"
    );
    type_into(&mut h, "name 1", values::NAME);
    pick(
        &mut h,
        &atlas_ui::words::value_seen_at(&own.values[0].seen[0].0),
    );
    assert!(!has(&h, "a name is needed"));
    button(&mut h, "Apply");
    // The edit sent is the one recorded (atlas_fake::typed::values::edit): the row kept, its
    // value and the place taken as its source. tiny's fnFlagsGate is not named, so the project
    // answers it as it answers any edit of an unnamed function (atlas-app's own_type makes the set
    // once the function is named); an edit not recorded would say so instead.
    assert_eq!(before, revision(&h));
    assert!(
        h.query_all_by_label_contains("name the function first")
            .next()
            .is_some(),
        "the edit sent is not the one recorded"
    );
}

/// ATL-86's control: a return whose value the code computes proposes no value, and the panel says
/// why; its rows are typed as before.
#[test]
fn a_return_the_code_computes_proposes_no_value() {
    // The control: a return whose value the code computes proposes none, and says why.
    let mut h = harness(own::FUNCTION);
    button(&mut h, "step returns");
    button(&mut h, OWN_TYPE_BUTTON);
    assert!(has(&h, OWN_TYPE));
    assert!(
        !has(&h, family_panel::MEASURED_ROWS),
        "control: nothing proposed"
    );
    assert!(
        h.query_all_by_label_contains("returns no constant")
            .next()
            .is_some(),
        "the ways out not settled are not said"
    );
    assert_eq!(support::value_of(&h, "value 1").unwrap_or_default(), "");
}
