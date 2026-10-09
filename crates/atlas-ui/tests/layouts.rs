//! ATL-2.5: the layouts and the module state over atlas-fake's recording of atlas-app over tiny.c
//! (recordings/tiny.json, ATL-5.10b), by accessibility label. An API structure's steps
//! and its fields' chips; a field named and a filler split and merged; a proposal taken; a range
//! handed out flagged as API with its bind step, decomp's alignment warned of, a scalar, a split
//! and a merge. Every check is paired with a control.

mod support;

use atlas_api::{Edit, Range, Refusal, Source};
use atlas_fake::{Fake, Recording};
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{harness_sized, has, shot, value_of};

fn tiny() -> Recording {
    Fake::tiny().recording().clone()
}

/// The view alone in the window: the unit under test, as a person may arrange it.
fn open(r: Recording, tab: Tab) -> Harness<'static, AtlasUi> {
    open_sized(r, tab, support::SIZE)
}

/// A taller window draws a step's source form whole.
fn open_sized(r: Recording, tab: Tab, size: (f32, f32)) -> Harness<'static, AtlasUi> {
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    app.show_tab(tab);
    let mut h = harness_sized(app, size);
    h.run_steps(2);
    if tab == Tab::Structures {
        click(&mut h, "TinyObject");
    }
    h
}

fn click(h: &mut Harness<'_, AtlasUi>, label: &str) {
    support::reveal(h, label);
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

/// The field emptied and `text` typed, as a person does it.
fn type_into(h: &mut Harness<'_, AtlasUi>, field: &str, text: &str) {
    h.get_by_role_and_label(Role::TextInput, field).click();
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, field)
        .type_text(text);
    h.run_steps(2);
}

fn revision(h: &Harness<'_, AtlasUi>) -> u64 {
    h.state().atlas.revision().0
}

#[test]
fn an_api_structure_is_its_steps_and_each_field_s_source_is_a_chip() {
    let mut h = open(tiny(), Tab::Structures);
    assert!(has(&h, atlas_ui::views::structures::SCOPE));
    assert!(has(&h, "Your move"), "no API structures' groups");
    assert!(has(&h, "TinyObject"), "the structure named is not listed");
    for step in ["size", "bytes +0..+4", "field +4", "bytes +8..+24", "ready"] {
        assert!(has(&h, step), "no step {step:?}");
    }
    // The fields, each with the chip of its source in its evidence, once it is selected (ATL-44).
    assert_eq!(Some("mode".to_string()), value_of(&h, "name +0x4"));
    click(&mut h, "+0x4");
    assert!(
        has(&h, "reading libSceTiny.sprx 0x0"),
        "no chip of mode's source"
    );
    click(&mut h, "+0x0");
    assert!(has(&h, "measured: bytes 0 to 4 reached by no access this…"));
    shot(&mut h, "layouts");
    // Control: a field whose source is taken away draws no chip for it.
    let mut r = tiny();
    for f in r.layout.iter_mut().flat_map(|l| &mut l.fields) {
        f.cited.clear();
    }
    for (_, s) in &mut r.layout_steps {
        for st in &mut s.steps {
            st.cited.clear();
        }
    }
    let mut h = open(r, Tab::Structures);
    assert_eq!(Some("mode".to_string()), value_of(&h, "name +0x4"));
    click(&mut h, "+0x4");
    assert!(!has(&h, "reading libSceTiny.sprx 0x0"));
}

#[test]
fn a_field_is_named_with_its_source_and_shown_at_the_revision_after() {
    let mut h = open(tiny(), Tab::Structures);
    click(&mut h, "field +4");
    let before = revision(&h);
    type_into(&mut h, "field's name", "handle");
    button(&mut h, "Name the field");
    assert_eq!(revision(&h), before + 1, "the field was not named");
    // ATL-55.3: what it did, in the confirmation strip.
    assert!(
        support::confirmed(&h).is_some_and(|s| s.ends_with("is named handle")),
        "{:?}",
        support::confirmed(&h)
    );
    assert_eq!(
        Some("handle".to_string()),
        value_of(&h, "name +0x4"),
        "the fields do not show the new name"
    );
    // Control: a name with no recorded answer is refused under the form, and nothing changes.
    let mut h = open(tiny(), Tab::Structures);
    click(&mut h, "field +4");
    type_into(&mut h, "field's name", "unrecorded");
    button(&mut h, "Name the field");
    assert_eq!(revision(&h), before);
    assert!(h
        .query_all_by_label_contains("was not recorded")
        .next()
        .is_some());
    assert_ne!(Some("unrecorded".to_string()), value_of(&h, "name +0x4"));
}

#[test]
fn a_proposal_is_taken_with_its_own_source() {
    let mut h = open(tiny(), Tab::Structures);
    click(&mut h, "field +4");
    assert!(has_button(&h, "Take the type uint32_t"));
    let before = revision(&h);
    button(&mut h, "Take the name mode");
    assert_eq!(revision(&h), before + 1);
    assert!(
        support::confirmed(&h).is_some_and(|s| s.ends_with("is named mode")),
        "{:?}",
        support::confirmed(&h)
    );
    // Control: with nothing proposed, nothing is offered to take.
    let mut r = tiny();
    r.proposals.clear();
    let mut h = open(r, Tab::Structures);
    click(&mut h, "field +4");
    assert!(!has_button(&h, "Take the name mode"));
}

#[test]
fn a_filler_is_split_where_an_access_ends_and_merged_back() {
    let mut h = open(tiny(), Tab::Structures);
    click(&mut h, "bytes +8..+24");
    let before = revision(&h);
    button(&mut h, "Split at +16");
    assert_eq!(revision(&h), before + 1);
    assert_eq!(
        support::confirmed(&h).as_deref(),
        Some("Split at +0x10: a field begins there")
    );
    click(&mut h, "bytes +0..+4");
    button(&mut h, "Merge into filler");
    assert_eq!(revision(&h), before + 2);
    assert!(support::confirmed(&h).is_some_and(|s| s.ends_with("merged into filler")));
    // Control: a filler no access divides offers no split.
    let mut h = open(tiny(), Tab::Structures);
    click(&mut h, "bytes +0..+4");
    assert!(!has_button(&h, "Split at +16"));
    assert!(has(
        &h,
        "no access begins or ends inside: nothing to split yet"
    ));
}

#[test]
fn a_step_a_measurement_settles_has_no_form_and_its_evidence_is_the_findings() {
    let mut h = open(tiny(), Tab::Structures);
    click(&mut h, "size");
    assert!(has(
        &h,
        "A measurement settles this step; nothing typed here does."
    ));
    click(&mut h, "Evidence for it");
    assert!(h
        .query_all_by_label_contains("console two-fills run")
        .next()
        .is_some());
    // Control: a step with a form has one.
    click(&mut h, "Fill in");
    click(&mut h, "field +4");
    assert!(!has(
        &h,
        "A measurement settles this step; nothing typed here does."
    ));
    assert!(h
        .query_by_role_and_label(Role::TextInput, "field's name")
        .is_some());
}

#[test]
fn a_range_handed_out_is_flagged_api_and_has_its_bind_step() {
    let mut h = open(tiny(), Tab::ModuleState);
    assert!(has(&h, atlas_ui::views::layouts::MODULE_STATE_NOTE));
    assert!(has(&h, "0x10024 .. 0x1002c"));
    let under = |h: &Harness<'_, AtlasUi>| {
        let head = h.get_by_label("Belongs in a header").rect();
        h.query_all_by_label("0x10024 .. 0x1002c")
            .any(|n| n.rect().top() > head.top())
    };
    assert!(under(&h), "the range handed out is not flagged");
    assert!(has(&h, "handed out"), "no bind step");
    shot(&mut h, "module-state");
    // Control: a range no function hands out is internal.
    let mut r = tiny();
    for (_, ranges) in &mut r.module_state {
        for g in ranges.iter_mut() {
            g.api = false;
        }
    }
    let h = open(r, Tab::ModuleState);
    assert!(
        !under(&h),
        "a range no function hands out belongs in a header"
    );
}

#[test]
fn the_structure_step_warns_that_decomp_rounds_to_the_alignment() {
    let mut h = open(tiny(), Tab::ModuleState);
    let warning = |h: &Harness<'_, AtlasUi>| {
        h.query_all_by_label_contains("⚠ decomp rounds a structure to its alignment")
            .next()
            .is_some()
    };
    click(&mut h, "range");
    assert!(!warning(&h), "the range step warns");
    // The structure step: the second "structure" drawn is the steps' own, after the list's.
    let at = h
        .query_all_by_label("structure")
        .last()
        .expect("a structure step")
        .rect();
    h.hover_at(at.center());
    h.query_all_by_label("structure")
        .last()
        .expect("a structure step")
        .click();
    h.run_steps(3);
    assert!(
        warning(&h),
        "the structure step does not warn of the alignment"
    );
    shot(&mut h, "module-state-structure");
}

#[test]
fn a_scalar_is_laid_over_the_range_s_first_bytes() {
    let mut h = open(tiny(), Tab::ModuleState);
    click(&mut h, "handed out");
    let before = revision(&h);
    type_into(&mut h, "scalar's name", "gTinyStateStart");
    assert!(has(&h, "the first 4 byte(s): one value, no fields"));
    button(&mut h, "Name the scalar");
    assert_eq!(revision(&h), before + 1, "the scalar was not named");
    // Control: a scalar of another name has no recorded answer.
    let mut h = open(tiny(), Tab::ModuleState);
    click(&mut h, "handed out");
    type_into(&mut h, "scalar's name", "gOther");
    button(&mut h, "Name the scalar");
    assert_eq!(revision(&h), before);
}

/// The tiny recording with the first range named `TinyStart`, a neighbour after it, and the
/// answers a split at +4 and a merge with the neighbour are given, planted by the test.
fn reshapable() -> (Recording, Range) {
    let mut r = tiny();
    let image = r.functions[0].0.clone();
    let source = r.range_steps[0].1.sources[0].pick.clone();
    let first = r.module_state[0].1[0].clone();
    r.module_state[0].1[0].structure = Some("TinyStart".into());
    let after = Range {
        start: first.end,
        end: first.end + 4,
        addresses: 1,
        functions: 1,
        structure: None,
        api: false,
    };
    r.module_state[0].1.insert(1, after.clone());
    let global = |at, size, name: &str, source: &Source| Edit::Global {
        function: image.clone(),
        at,
        size,
        name: name.into(),
        source: source.clone(),
    };
    r.commands.push((
        global(first.start, 4, "TinyStart", &source),
        Ok("planted by the test: before".into()),
    ));
    r.commands.push((
        global(first.start + 4, 4, "TinyEnd", &source),
        Ok("planted by the test: after".into()),
    ));
    r.commands.push((
        Edit::MergeRanges {
            function: image.clone(),
            start: first.start,
            middle: first.end,
            end: after.end,
            name: "TinyStart".into(),
            source: source.clone(),
        },
        Ok("planted by the test: merged".into()),
    ));
    (r, after)
}

#[test]
fn a_split_names_both_structures_and_a_merge_the_one_over_both() {
    let (r, after) = reshapable();
    let mut h = open(r, Tab::ModuleState);
    click(&mut h, "handed out");
    let before = revision(&h);
    type_into(&mut h, "split at", "+4");
    type_into(&mut h, "the rest", "TinyEnd");
    button(&mut h, "Split the range");
    assert_eq!(revision(&h), before + 2, "a split is two structures");
    // ATL-55.3: the strip says the last edit of the two, which Undo takes back.
    assert!(
        support::confirmed(&h).is_some_and(|s| s.ends_with("is named TinyEnd")),
        "{:?}",
        support::confirmed(&h)
    );
    let merge = format!("Merge with {:#x} .. {:#x}", after.start, after.end);
    button(&mut h, &merge);
    assert_eq!(revision(&h), before + 3);
    assert_eq!(
        support::confirmed(&h).as_deref(),
        Some("The ranges merged into TinyStart")
    );
    // Control: a split with no name for the rest is refused before anything is sent, and a range
    // with no neighbour offers no merge.
    let mut h = open(tiny(), Tab::ModuleState);
    click(&mut h, "handed out");
    assert!(!has_button(&h, &merge));
    type_into(&mut h, "split at", "+4");
    button(&mut h, "Split the range");
    assert_eq!(revision(&h), before);
    assert!(has(
        &h,
        "name the structure over the range first: a split divides it"
    ));
}

#[test]
fn a_refused_field_of_module_state_stays_under_the_form() {
    let mut r = tiny();
    // The recorded refusal of a field at byte 6, asked of the first range (planted by the test).
    let (edit, answer) = r
        .commands
        .iter()
        .find(|(e, a)| matches!(e, Edit::GlobalField { .. }) && a.is_err())
        .cloned()
        .expect("a refused field is recorded");
    let Edit::GlobalField { .. } = edit else {
        unreachable!()
    };
    // Of the image, as module state names it: by the library's first function.
    let function = r.functions[0].0.clone();
    let source = r.range_steps[0].1.sources[0].pick.clone();
    let start = r.module_state[0].1[0].start;
    r.commands.push((
        Edit::GlobalField {
            function,
            at: start,
            offset: 4,
            size: 4,
            part: atlas_api::Part::Name,
            text: "half".into(),
            source,
        },
        answer.clone(),
    ));
    let Err(Refusal::Refused { why, .. }) = answer else {
        unreachable!()
    };
    let mut h = open(r, Tab::ModuleState);
    click(&mut h, "field 0x10028");
    let before = revision(&h);
    type_into(&mut h, "field's name", "half");
    button(&mut h, "Name the field");
    assert_eq!(revision(&h), before);
    let shown = |h: &Harness<'_, AtlasUi>| h.query_all_by_label_contains(&why).next().is_some();
    assert!(shown(&h), "the refusal is not shown");
    // Control: nothing refused, nothing shown.
    let mut h = open(tiny(), Tab::ModuleState);
    click(&mut h, "field 0x10028");
    assert!(!shown(&h));
}

/// ATL-2.9: a field of an API structure asks its source through the one source form, whose Code
/// I read, as it first shows, writes the same edit as the line offered.
#[test]
fn a_field_s_source_is_the_one_source_form() {
    let mut h = open_sized(tiny(), Tab::Structures, (1440.0, 1900.0));
    click(&mut h, "field +4");
    let before = revision(&h);
    assert!(
        !has(&h, "How do you know?"),
        "the form is open before change"
    );
    button(&mut h, "change: the source");
    assert!(has(&h, "How do you know?"), "change opens no source form");
    assert!(has(
        &h,
        "the name of field 1 of the structure of pl1SObUN+Jg's argument 1"
    ));
    shot(&mut h, "layouts-field-source");
    button(&mut h, "Code I read");
    // The address the form asks typed: the function's entry, as the line offered cites it.
    let at = h
        .state()
        .atlas
        .layout_steps(h.state().atlas.revision(), "libSceTiny:pl1SObUN+Jg:arg0");
    let at = match &at.expect("the steps").sources[0].pick {
        Source::Reading { at, .. } => at.clone(),
        other => panic!("the line offered is no reading: {other:?}"),
    };
    type_into(&mut h, "address", &at);
    type_into(&mut h, "field's name", "handle");
    button(&mut h, "Name the field");
    assert_eq!(revision(&h), before + 1, "the field was not named");
    // Control: FreeBSD chosen and no page picked, the form's pick is no source: refused before
    // any command.
    let mut h = open_sized(tiny(), Tab::Structures, (1440.0, 1900.0));
    click(&mut h, "field +4");
    button(&mut h, "change: the source");
    button(&mut h, "FreeBSD");
    type_into(&mut h, "field's name", "handle");
    button(&mut h, "Name the field");
    assert_eq!(revision(&h), before);
    assert!(h.query_all_by_label_contains("refused: ").next().is_some());
}

/// A range of module state asks its source through the one form of the structure over it.
#[test]
fn a_range_s_source_is_the_one_source_form_of_the_structure_over_it() {
    let mut h = open_sized(tiny(), Tab::ModuleState, (1440.0, 1600.0));
    click(&mut h, "handed out");
    let before = revision(&h);
    button(&mut h, "change: the source");
    assert!(has(&h, "How do you know?"));
    let start = h
        .state()
        .atlas
        .module_state(h.state().atlas.revision(), "libSceTiny");
    let start = start.expect("the module state")[0].start;
    assert!(has(&h, &format!("the name of the global at {start:#x}")));
    shot(&mut h, "module-state-source");
    button(&mut h, "Code I read");
    type_into(&mut h, "scalar's name", "gTinyStateStart");
    button(&mut h, "Name the scalar");
    assert_eq!(revision(&h), before + 1, "the scalar was not named");
    // Control: FreeBSD chosen and no page picked, nothing is named.
    let mut h = open_sized(tiny(), Tab::ModuleState, (1440.0, 1600.0));
    click(&mut h, "handed out");
    button(&mut h, "change: the source");
    button(&mut h, "FreeBSD");
    type_into(&mut h, "scalar's name", "gTinyStateStart");
    button(&mut h, "Name the scalar");
    assert_eq!(revision(&h), before);
    assert!(h.query_all_by_label_contains("refused: ").next().is_some());
}
