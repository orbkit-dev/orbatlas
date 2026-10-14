//! ATL-85: a type of its own made from a function's step, over atlas-fake's recording of the
//! synthetic project (tiny.c), by accessibility label. The return type step offers A type of its
//! own…; the family panel opens in the evidence's place bound to the return, its base proposed from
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

/// The return type step offers a type of its own; its panel takes the evidence's place, bound to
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
    assert!(h.state().panel_rect().is_some(), "in the evidence's place");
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
