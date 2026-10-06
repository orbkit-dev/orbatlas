//! ATL-8: the session's remaining edits drawn, over atlas-fake's recording of atlas-app over tiny.c
//! (recordings/tiny.json), by accessibility label: a structure judged ready and unsure in its
//! ready step, a field removed in its step, FreeBSD's layout taken under the structure, and two
//! adjacent candidate ranges merged in the module state view. Every check is paired with a
//! control.

mod support;

use atlas_api::{Edit, FreebsdField, FreebsdLayout, Range};
use atlas_fake::{Fake, Recording};
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{harness_sized, has};

/// Tall enough that a step's Fill in and the structure's shape are drawn whole.
const TALL: (f32, f32) = (1440.0, 2200.0);

/// The structure tiny's names/ binds.
const BOUND: &str = "libSceTiny:pl1SObUN+Jg:arg0";

fn tiny() -> Recording {
    Fake::tiny().recording().clone()
}

fn open(r: Recording, tab: Tab) -> Harness<'static, AtlasUi> {
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    app.dock = egui_dock::DockState::new(vec![tab]);
    let mut h = harness_sized(app, TALL);
    h.run_steps(2);
    if tab == Tab::Structures {
        click(&mut h, "TinyObject");
    }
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

fn has_button(h: &Harness<'_, AtlasUi>, label: &str) -> bool {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .is_some()
}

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

fn layout(h: &Harness<'_, AtlasUi>, key: &str) -> atlas_api::Layout {
    let atlas = &h.state().atlas;
    atlas.layout(atlas.revision(), key).expect("the layout")
}

const READY: &str = "ready: the structure says what it can";
const UNSURE: &str = "unsure: a doubt to come back to";

#[test]
fn a_structure_is_judged_ready_in_its_ready_step_and_undone() {
    let mut h = open(tiny(), Tab::Structures);
    click(&mut h, "ready");
    // Control: not ready before it is ticked.
    assert!(!layout(&h, BOUND).ready);
    let before = revision(&h);
    click(&mut h, READY);
    assert_eq!(revision(&h), before + 1, "ready was not set");
    assert!(layout(&h, BOUND).ready);
    assert_eq!(
        h.state().status.as_deref(),
        Some("ready toggled: a judgement in names/, saved with a save")
    );
    // Back the other way is recorded as refused, as it was asked of a structure not ready.
    click(&mut h, READY);
    assert_eq!(revision(&h), before + 1);
    assert!(h
        .query_all_by_label_contains("is not ready already")
        .next()
        .is_some());
    // Undo, through the history, takes the judgement back.
    let atlas = &mut h.state_mut().atlas;
    let against = atlas.revision();
    atlas
        .command(atlas_api::Command {
            against,
            edit: Edit::Undo,
        })
        .expect("undone");
    h.run_steps(2);
    assert!(!layout(&h, BOUND).ready);
}

#[test]
fn a_structure_is_marked_unsure_and_a_layout_none_is_bound_to_is_refused() {
    let mut h = open(tiny(), Tab::Structures);
    click(&mut h, "ready");
    let before = revision(&h);
    click(&mut h, UNSURE);
    assert_eq!(revision(&h), before + 1);
    assert!(layout(&h, BOUND).unsure);
    // Control: a layout no structure is bound to is refused, and nothing changes.
    let mut app = AtlasUi::new(Box::new(Fake::new(tiny())));
    app.dock = egui_dock::DockState::new(vec![Tab::Structures]);
    app.sel.layout = Some("libSceTiny:MJ0kZzetO8g:arg0".into());
    let mut h = harness_sized(app, TALL);
    h.run_steps(2);
    click(&mut h, "ready");
    let before = revision(&h);
    click(&mut h, UNSURE);
    assert_eq!(revision(&h), before);
    assert!(has(&h, "name the structure first"));
}

#[test]
fn a_field_is_removed_from_its_step() {
    let mut h = open(tiny(), Tab::Structures);
    click(&mut h, "bytes +0..+4");
    let fields = layout(&h, BOUND).fields.len();
    let before = revision(&h);
    button(&mut h, "Remove the field");
    assert_eq!(revision(&h), before + 1, "the field was not removed");
    assert_eq!(h.state().status.as_deref(), Some("field 0 removed"));
    assert_eq!(layout(&h, BOUND).fields.len(), fields - 1);
    // Control: the size step is a measurement's, no field is at it, and nothing is offered.
    let mut h = open(tiny(), Tab::Structures);
    click(&mut h, "size");
    assert!(!has_button(&h, "Remove the field"));
}

/// tiny's bound layout with FreeBSD's proposal and the answer to taking it, planted by the test:
/// tiny's arguments have no FreeBSD prototype.
fn proposed() -> Recording {
    let mut r = tiny();
    for l in r.layout.iter_mut().filter(|l| l.key == BOUND) {
        l.freebsd = Some(FreebsdLayout {
            structure: "struct tiny_bsd".into(),
            at: "sys/sys/tiny.h:10 at FreeBSD 11".into(),
            fields: vec![
                FreebsdField {
                    offset: 0,
                    name: "tb_mode".into(),
                    ty: "uint32_t".into(),
                },
                FreebsdField {
                    offset: 4,
                    name: "tb_handle".into(),
                    ty: "uint32_t".into(),
                },
            ],
        });
    }
    let take = Edit::TakeFreebsd {
        layout: BOUND.into(),
    };
    r.commands.retain(|(e, _)| *e != take);
    r.commands.push((
        take,
        Ok("taken from FreeBSD: struct tiny_bsd (planted by the test)".into()),
    ));
    r
}

#[test]
fn freebsd_s_layout_is_shown_and_taken_with_its_sources() {
    let mut h = open(proposed(), Tab::Structures);
    assert!(has(
        &h,
        "FreeBSD proposes struct tiny_bsd (sys/sys/tiny.h:10 at FreeBSD 11)"
    ));
    let before = revision(&h);
    button(&mut h, "Take FreeBSD's struct tiny_bsd");
    assert_eq!(revision(&h), before + 1);
    let l = layout(&h, BOUND);
    let names: Vec<&str> = l.fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, vec!["tb_mode", "tb_handle"]);
    assert!(l.fields.iter().all(|f| f.cited[0].kind == "freebsd"));
    // Control: tiny's own recording proposes nothing, so nothing is offered to take.
    let h = open(tiny(), Tab::Structures);
    assert!(!has_button(&h, "Take FreeBSD's struct tiny_bsd"));
}

/// tiny's first range with a neighbour after it, adjacent, and the answer to merging the two,
/// planted by the test: tiny's own ranges do not meet.
fn adjacent() -> (Recording, Range) {
    let mut r = tiny();
    let image = r.functions[0].0.clone();
    let source = r.range_steps[0].1.sources[0].pick.clone();
    let first = r.module_state[0].1[0].clone();
    let after = Range {
        start: first.end,
        end: first.end + 4,
        addresses: 1,
        functions: 1,
        structure: None,
        api: false,
    };
    r.module_state[0].1.insert(1, after.clone());
    r.commands.push((
        Edit::MergeRanges {
            function: image,
            start: first.start,
            middle: first.end,
            end: after.end,
            name: "TinyBoth".into(),
            source,
        },
        Ok("planted by the test: merged".into()),
    ));
    (r, after)
}

#[test]
fn two_adjacent_ranges_merge_into_one_structure_and_a_refusal_stays() {
    let (r, after) = adjacent();
    let first = r.module_state[0].1[0].start;
    let mut h = open(r, Tab::ModuleState);
    click(&mut h, "handed out");
    let merge = format!("Merge with {:#x} .. {:#x}", after.start, after.end);
    type_into(&mut h, "range's name", "TinyBoth");
    let before = revision(&h);
    button(&mut h, &merge);
    assert_eq!(revision(&h), before + 1, "the merge was not applied");
    let atlas = &h.state().atlas;
    let ranges = atlas
        .module_state(atlas.revision(), "libSceTiny")
        .expect("module state");
    let merged = ranges.iter().find(|r| r.start == first).expect("listed");
    assert_eq!(merged.structure.as_deref(), Some("TinyBoth"));
    // Control: under another name the merge has no recorded answer, is refused under the form,
    // and nothing changes.
    let (r, _) = adjacent();
    let mut h = open(r, Tab::ModuleState);
    click(&mut h, "handed out");
    type_into(&mut h, "range's name", "TinyOther");
    let before = revision(&h);
    button(&mut h, &merge);
    assert_eq!(revision(&h), before);
    assert!(h
        .query_all_by_label_contains("was not recorded")
        .next()
        .is_some());
}
