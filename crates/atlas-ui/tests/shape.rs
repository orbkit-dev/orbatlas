//! ATL-6: what atlas-api gained of the session's edits, over atlas-fake's recording of atlas-app
//! over tiny.c (recordings/tiny.json), by accessibility label: a parameter's suggestion taken by
//! its rank and a flow's name taken, from the parameter step's card (ATL-55.4); a field added, a structure
//! made opaque and an argument bound to a named structure, in the layouts view. Every check is
//! paired with a control.

mod support;

use atlas_api::{Edit, FunctionId, StepAt, StructureCandidate};
use atlas_fake::{Fake, Recording};
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{harness_sized, has};

/// Tall enough that a step's Fill in is drawn whole.
const TALL: (f32, f32) = (1440.0, 2200.0);

fn tiny() -> Recording {
    Fake::tiny().recording().clone()
}

fn f(nid: &str) -> FunctionId {
    FunctionId {
        library: "libSceTiny".into(),
        function: nid.into(),
    }
}

/// sceTinyTakesPath: its arg 0 has a suggestion, from FreeBSD's page, and no flow.
fn takes_path() -> FunctionId {
    f("MJ0kZzetO8g")
}

/// sceTinyPassesSecond: its arg 1 has a flow's name, and the function is not named.
fn passes_second() -> FunctionId {
    f("1ZoQ5gVVHjk")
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

fn has_button(h: &Harness<'_, AtlasUi>, label: &str) -> bool {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .is_some()
}

fn revision(h: &Harness<'_, AtlasUi>) -> u64 {
    h.state().atlas.revision().0
}

/// The steps of `function` alone in the window, step `label`'s card shown.
fn step_of(r: Recording, function: FunctionId, label: &str) -> Harness<'static, AtlasUi> {
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    app.dock = egui_dock::DockState::new(vec![Tab::Steps]);
    app.sel.function = Some(function);
    let mut h = harness_sized(app, TALL);
    h.run_steps(2);
    click(&mut h, &format!("step {label}"));
    h
}

/// What the fake answers of the name of parameter `index` of `function`, step `step`.
fn param_name(h: &Harness<'_, AtlasUi>, function: &FunctionId, step: usize) -> Vec<String> {
    let atlas = &h.state().atlas;
    let fill = atlas
        .fill_in(
            atlas.revision(),
            &StepAt {
                function: function.clone(),
                step,
            },
        )
        .expect("the step's Fill in");
    fill.fields
        .into_iter()
        .find(|x| {
            matches!(
                x.of,
                atlas_api::FieldOf::Param {
                    part: atlas_api::Part::Name,
                    ..
                }
            )
        })
        .map(|x| x.value)
        .unwrap_or_default()
}

#[test]
fn a_suggestion_is_taken_by_its_rank_and_names_the_parameter() {
    // tiny's names/ names the parameter already: the recording as before it was named.
    let mut r = tiny();
    for (at, fill) in &mut r.function_views.fill_ins {
        let Ok(fill) = fill else { continue };
        if at.function == takes_path() {
            for x in &mut fill.fields {
                if matches!(x.of, atlas_api::FieldOf::Param { .. }) {
                    x.value.clear();
                }
            }
        }
    }
    let mut h = step_of(r, takes_path(), "argument 1");
    assert!(has(&h, "proposed: const char *path"));
    // Control: nothing names the parameter yet, and no flow proposes one here.
    assert!(param_name(&h, &takes_path(), 3).is_empty());
    assert!(!has(
        &h,
        "where the argument goes, written out as its source"
    ));
    let before = revision(&h);
    button(&mut h, "Accept const char *path");
    assert_eq!(revision(&h), before + 1, "the command was not applied");
    assert_eq!(param_name(&h, &takes_path(), 3), vec!["path".to_string()]);
    // ATL-55.3: the confirmation strip says it, plain: an argument counted from 1.
    assert_eq!(
        support::confirmed(&h).as_deref(),
        Some("argument 1 named path, with its origins' sources")
    );
}

/// Two suggestions that name one argument differently each say which other name they conflict
/// with, so the warning says what it is about (as sceKernelStat's sb and ub).
#[test]
fn a_conflicting_suggestion_names_the_other() {
    // Control: tiny's one suggestion conflicts with nothing: one proposal, nothing to pick.
    let h = step_of(tiny(), takes_path(), "argument 1");
    assert!(!h.query_all_by_label_contains("pick ").any(|_| true));
    let mut r = tiny();
    for (at, fill) in &mut r.function_views.fill_ins {
        let Ok(fill) = fill else { continue };
        if at.function == takes_path() && !fill.suggestions.is_empty() {
            let mut other = fill.suggestions[0].clone();
            other.rank = 2;
            other.name = "other".into();
            other.ty = None;
            fill.suggestions.push(other);
            for x in &mut fill.suggestions {
                x.conflict = true;
            }
        }
    }
    // ATL-55.4 (board StepVariants): both shown, the first recommended, one picked.
    let mut h = step_of(r, takes_path(), "argument 1");
    assert!(has(&h, "pick const char *path") && has(&h, "pick other"));
    assert!(has(&h, "recommended"));
    assert!(has_button(&h, "Accept const char *path"));
    click(&mut h, "pick other");
    assert!(
        has_button(&h, "Accept other"),
        "the pick is not the button's"
    );
}

/// ATL-37: sceTinyPassesSecond is not named, so its arg 1's Fill in offers no Take a refusal
/// would answer, and says why. A refusal still stays beside the button: offered by an answer from
/// before (its flow put back here), the take is refused and nothing changes.
#[test]
fn a_flow_s_name_is_taken_and_a_refusal_stays_beside_it() {
    let h = step_of(tiny(), passes_second(), "argument 2");
    assert!(!has_button(&h, "Accept path"));
    assert!(has(
        &h,
        "nothing to take: name the function first: every other choice hangs on its name"
    ));
    let mut r = tiny();
    for (at, fill) in &mut r.function_views.fill_ins {
        let Ok(fill) = fill else { continue };
        if at.function == passes_second()
            && fill.notes.iter().any(|n| n.contains("nothing to take"))
        {
            fill.flow = Some("path".into());
        }
    }
    let mut h = step_of(r, passes_second(), "argument 2");
    assert!(has(
        &h,
        "where the argument goes, written out as its source"
    ));
    let before = revision(&h);
    button(&mut h, "Accept path");
    // The function is not named: every other choice waits for its name.
    assert_eq!(
        revision(&h),
        before,
        "a refused command changed the revision"
    );
    assert!(h
        .query_all_by_label_contains(
            "refused: name the function first: every other choice hangs on its name"
        )
        .next()
        .is_some());
    // Control: the step of a parameter no flow names offers no flow's name.
    let h = step_of(tiny(), takes_path(), "argument 1");
    assert!(!has(
        &h,
        "where the argument goes, written out as its source"
    ));
}

/// The layouts view alone in the window, layout `row` chosen.
fn layouts(r: Recording, row: &str) -> Harness<'static, AtlasUi> {
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    app.dock = egui_dock::DockState::new(vec![Tab::Structures]);
    let mut h = harness_sized(app, TALL);
    h.run_steps(2);
    // ATL-55.3: a layout no name names is listed by what its key says, no name yet.
    let shown = atlas_ui::words::layout_row(row).unwrap_or_else(|| row.to_string());
    click(&mut h, &shown);
    h
}

/// A layout tiny binds no structure to.
const UNBOUND: &str = "libSceTiny:MJ0kZzetO8g:arg0";

#[test]
fn a_field_is_added_where_a_structure_is_bound_and_refused_where_none_is() {
    let mut h = layouts(tiny(), "TinyObject");
    let before = revision(&h);
    button(&mut h, "Add a field");
    assert_eq!(revision(&h), before + 1, "the field was not added");
    assert_eq!(
        support::confirmed(&h).as_deref(),
        Some("A field added after the last")
    );
    // Control: no structure is bound to this one, so nothing is added.
    let mut h = layouts(tiny(), UNBOUND);
    let before = revision(&h);
    button(&mut h, "Add a field");
    assert_eq!(revision(&h), before);
    assert!(has(&h, "name the structure first"));
}

#[test]
fn a_structure_is_made_opaque_and_offered_its_fields_again() {
    let mut h = layouts(tiny(), "TinyObject");
    // Control: laid out, it is offered as opaque and not as laid out.
    assert!(has_button(&h, "Mark opaque"));
    assert!(!has_button(&h, "Lay out its fields"));
    button(&mut h, "Mark opaque");
    assert!(has_button(&h, "Lay out its fields"), "opaque is not shown");
    assert!(!has_button(&h, "Mark opaque"));
}

#[test]
fn an_argument_is_bound_to_a_named_structure_by_its_candidate() {
    let mut r = tiny();
    let layout = r
        .layout
        .iter_mut()
        .find(|l| l.key == UNBOUND)
        .expect("the layout is recorded");
    layout.candidates.push(StructureCandidate {
        rank: 1,
        structure: "TinyObject".into(),
        evidence: vec!["one object with libSceTiny:pl1SObUN+Jg:arg0 at 1 call site(s)".into()],
        contradictions: vec![],
    });
    let bind = Edit::BindStructure {
        layout: UNBOUND.into(),
        rank: 1,
    };
    r.commands.retain(|(e, _)| *e != bind);
    r.commands
        .push((bind, Ok("arg 0 bound to TinyObject".into())));
    let mut h = layouts(r, UNBOUND);
    assert!(has(
        &h,
        "one object with the structure of pl1SObUN+Jg's argument 1 at 1 call site(s)"
    ));
    button(&mut h, "Use TinyObject for this argument");
    let atlas = &h.state().atlas;
    let l = atlas.layout(atlas.revision(), UNBOUND).expect("the layout");
    assert_eq!(l.name.as_deref(), Some("TinyObject"));
    assert!(
        l.candidates.is_empty(),
        "a bound layout still offers candidates"
    );
    // Control: tiny's own recording offers no candidate, so nothing is offered to bind.
    let h = layouts(tiny(), UNBOUND);
    assert!(!has_button(&h, "Use TinyObject for this argument"));
}
