//! ATL-55.9, boards `Structures` and `FieldMenu`: the Structures workspace over atlas-fake's
//! recording of atlas-app over tiny.c, by accessibility label. The queue lists the API structures
//! alone, each with what is left of it; the material is the byte map and the field table; the
//! result is the definition, then the one next step with its after-preview, then every step; the
//! evidence is what bears on the step. A field's menu shapes it and names it in a panel in the
//! evidence's place. Every check is paired with a control.

mod support;

use atlas_api::Edit;
use atlas_fake::{Fake, Recording};
use atlas_ui::blocks::step_card;
use atlas_ui::views::structures::{FOOTER, KIND_BUTTON, SCOPE};
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use support::{harness_sized, has, right_click};

const SIZE: (f32, f32) = (1440.0, 1400.0);
/// tiny's TinyObject, the argument of pl1SObUN+Jg.
const TINY_OBJECT: &str = "libSceTiny:pl1SObUN+Jg:arg0";

fn tiny() -> Recording {
    Fake::tiny().recording().clone()
}

/// Structures shown over `r`, at `key` where one is given (else the first of the person's move).
fn open(r: Recording, key: Option<&str>) -> Harness<'static, AtlasUi> {
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    app.show_tab(Tab::Structures);
    app.sel.layout = key.map(str::to_string);
    let mut h = harness_sized(app, SIZE);
    h.run_steps(4);
    h
}

fn button(h: &mut Harness<'_, AtlasUi>, label: &str) {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .unwrap_or_else(|| panic!("no button {label:?}"))
        .click();
    h.run_steps(4);
}

fn revision(h: &Harness<'_, AtlasUi>) -> u64 {
    h.state().atlas.revision().0
}

fn card(question: &str) -> String {
    step_card::label(question)
}

fn contains(h: &Harness<'_, AtlasUi>, words: &str) -> bool {
    h.query_all_by_label_contains(words).next().is_some()
}

/// The queue lists the API structures with what is left of each, no percentage, and the image's
/// structures are not in it (they are Module state's). The control: the image's TinyPair is not a
/// row.
#[test]
fn the_queue_lists_api_structures_with_what_is_left_of_each() {
    let mut h = open(tiny(), None);
    h.state_mut().queue.turn(true);
    h.run_steps(4);
    assert!(has(&h, SCOPE));
    assert!(has(&h, FOOTER));
    support::reveal(&mut h, "TinyObject");
    assert!(has(&h, "TinyObject"));
    assert!(
        has(
            &h,
            "left: field +8, field +16, your OK · waits for a measurement: its size"
        ),
        "TinyObject's row says what is left of it"
    );
    assert!(has(&h, "left: a name, your OK"));
    assert!(!contains(&h, "%"));
    assert!(
        !has(&h, "TinyPair"),
        "control: the image's structure is not listed"
    );
}

/// The material is TinyObject's bytes and fields: each byte by its offset and what touches it,
/// each field with what the code does there; the step's bytes outlined is said in its hint. The
/// control: a byte past the structure is not drawn.
#[test]
fn the_material_is_the_byte_map_and_the_field_table() {
    let h = open(tiny(), Some(TINY_OBJECT));
    assert!(has(
        &h,
        "the 24 bytes of TinyObject, as the code touches them"
    ));
    let value = |label: &str| {
        h.query_all_by_label(label)
            .next()
            .and_then(|n| n.value())
            .unwrap_or_else(|| panic!("no {label}"))
    };
    assert_eq!("·", value("byte +0"));
    assert_eq!("R", value("byte +8"));
    assert_eq!("W", value("byte +16"));
    assert!(!has(&h, "byte +24"), "control: no byte past the structure");
    assert_eq!(
        "16 · uint8_t unmeasured8[16] · read as 8 bytes at +8, written as 8 bytes at +16, passed \
         to sceTinyTakesBuffer",
        value("field +0x08")
    );
    assert!(has(&h, "Outlined: the bytes this step names."));
}

/// The next step is the split of bytes +8 to +24, its after-preview the header's two fields from
/// the trial; the button splits in one command. The control: Keep one block skips the step, the
/// viewer's own, and changes nothing.
#[test]
fn the_split_step_shows_what_the_header_gets_and_takes_it_in_one_edit() {
    let q = "Bytes +8 to +24: one field or two?";
    let mut h = open(tiny(), Some(TINY_OBJECT));
    assert!(has(&h, &card(q)), "the split is the next step");
    assert!(has(&h, "proposed: Two fields, split at +16"));
    assert!(
        contains(&h, "uint8_t unmeasured16[8];"),
        "the after-preview shows the new field"
    );
    assert!(has(&h, "for this step: bytes +8 to +24"));
    assert!(has(&h, "An 8-byte read at +8."));
    let before = revision(&h);
    button(&mut h, "Keep one block");
    assert_eq!(before, revision(&h), "control: skipping changes nothing");
    assert!(!has(&h, &card(q)), "skipped: another step is asked");
    assert!(h
        .state()
        .own
        .skipped
        .iter()
        .any(|k| k.starts_with("structure:libSceTiny:pl1SObUN+Jg:arg0:Filler:8")));
    // Back to it from the step list, and taken.
    button(&mut h, "step bytes +8 to +24");
    assert!(has(&h, &card(q)));
    button(&mut h, "Split at +16");
    assert_eq!(before + 1, revision(&h), "one command");
    let history = h
        .state()
        .atlas
        .history(h.state().atlas.revision())
        .expect("history");
    assert_eq!(1, history.undo.len());
}

/// A right click on a field's row opens its menu in the board's groups; Name and type it opens
/// the panel in the evidence's place, the field's bytes in its title; Esc closes the menu. The
/// control: the evidence is not drawn while the panel is.
#[test]
fn a_field_s_menu_shapes_it_and_names_it_in_a_panel() {
    let mut h = open(tiny(), Some(TINY_OBJECT));
    right_click(&mut h, "field +0x08");
    for item in [
        "Split at +16",
        "Split somewhere else…",
        "Join with the bytes before it",
        "Name and type it…",
        "Show the code that touches it",
    ] {
        assert!(has(&h, item), "{item}");
    }
    assert!(has(&h, atlas_ui::views::structures::MENU_NOTE));
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert!(!has(&h, "Split somewhere else…"), "Esc closes the menu");
    right_click(&mut h, "field +0x08");
    button(&mut h, "Name and type it…");
    assert!(has(&h, "Name bytes +8 to +24"));
    assert!(h.state().panel_rect().is_some(), "no panel drawn");
    // Owner, 2026-10-15: in the floating window over the columns.
    assert!(
        support::in_panel(&h, "Name bytes +8 to +24"),
        "not in the floating window"
    );
    support::fits(&mut h, "Structures' field panel");
}

/// A type typed in the field's panel is held to the field's bytes: one that does not fill them is
/// refused beside it, with the fixes. The control: one of the field's size is not refused.
#[test]
fn a_type_that_does_not_fit_the_field_is_refused_beside_it() {
    let mut h = open(tiny(), Some(TINY_OBJECT));
    right_click(&mut h, "field +0x00");
    button(&mut h, "Name and type it…");
    let type_in = |h: &mut Harness<'_, AtlasUi>, text: &str| {
        h.get_by_role_and_label(Role::TextInput, "type").click();
        h.run_steps(1);
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.run_steps(1);
        h.get_by_role_and_label(Role::TextInput, "type")
            .type_text(text);
        h.run_steps(6);
    };
    type_in(&mut h, "int");
    assert!(
        !contains(&h, "The field is 4 bytes"),
        "control: int fills 4 bytes"
    );
    type_in(&mut h, "const char *");
    assert!(
        contains(&h, "const char * is 8 bytes. The field is 4 bytes here."),
        "refused beside the type"
    );
    assert!(has(&h, "Use uint32_t"));
}

/// What kind of structure it is, is one question with three answers, each with its header; one
/// chosen is one edit. The control: an answer no FreeBSD structure allows is not offered.
#[test]
fn the_kind_of_structure_is_one_question_with_its_answers() {
    let r = tiny();
    let opaque = Edit::Opaque {
        layout: TINY_OBJECT.into(),
        opaque: true,
    };
    assert!(
        r.commands.iter().any(|(e, _)| *e == opaque),
        "the opaque edit is recorded"
    );
    let mut h = open(r, Some(TINY_OBJECT));
    button(&mut h, KIND_BUTTON);
    assert!(has(&h, "TinyObject is…"));
    for a in [
        "answer: Laid out field by field",
        "answer: Opaque",
        "answer: The same as a FreeBSD structure…",
    ] {
        assert!(has(&h, a), "{a}");
    }
    let freebsd = h
        .query_all_by_label("answer: The same as a FreeBSD structure…")
        .next()
        .expect("FreeBSD's answer");
    assert!(
        freebsd.accesskit_node().is_disabled(),
        "control: no FreeBSD structure agrees"
    );
    let before = revision(&h);
    h.query_all_by_label("answer: Opaque")
        .next()
        .expect("opaque")
        .click();
    h.run_steps(4);
    assert_eq!(before + 1, revision(&h));
}

fn layout(h: &Harness<'_, AtlasUi>, key: &str) -> atlas_api::Layout {
    let atlas = &h.state().atlas;
    atlas.layout(atlas.revision(), key).expect("the layout")
}

/// A layout tiny binds no structure to.
const UNBOUND: &str = "libSceTiny:MJ0kZzetO8g:arg0";

/// Ready is the person's judgement, asked in its step (ATL-8). The
/// control: before it is marked, it is not ready.
#[test]
fn a_structure_is_judged_ready_in_its_step() {
    let mut h = open(tiny(), Some(TINY_OBJECT));
    button(&mut h, "step ready");
    assert!(has(&h, &card("Is it ready?")));
    assert!(!layout(&h, TINY_OBJECT).ready, "control: not ready yet");
    let before = revision(&h);
    button(&mut h, "Mark ready");
    assert_eq!(before + 1, revision(&h));
    assert!(layout(&h, TINY_OBJECT).ready);
    assert_eq!(support::confirmed(&h).as_deref(), Some("Marked ready"));
}

/// A doubt to come back to is marked from a field's menu (ATL-8; ATL-55.13, docs/ui/redesign.md
/// 12.4: not on the surface), and the menu says it back once marked. The controls: the kind's
/// panel no longer offers it, and the edit refused changes nothing.
#[test]
fn a_structure_is_marked_unsure_from_a_field_s_menu() {
    use atlas_ui::views::structures::{NOT_UNSURE, UNSURE};
    let mut h = open(tiny(), Some(TINY_OBJECT));
    button(&mut h, KIND_BUTTON);
    assert!(!has(&h, UNSURE), "the kind's panel offers it");
    let mut h = open(tiny(), Some(TINY_OBJECT));
    right_click(&mut h, "field +0x00");
    let before = revision(&h);
    button(&mut h, UNSURE);
    assert_eq!(before + 1, revision(&h));
    assert!(layout(&h, TINY_OBJECT).unsure);
    right_click(&mut h, "field +0x00");
    assert!(has(&h, NOT_UNSURE), "marked, the menu offers it back");
    support::shot(&mut h, "field-menu-unsure");
    // The control: the edit refused (not recorded), nothing changes and the doubt is not marked.
    let mut r = tiny();
    r.commands
        .retain(|(e, _)| !matches!(e, Edit::StructureUnsure { .. }));
    let mut h = open(r, Some(TINY_OBJECT));
    right_click(&mut h, "field +0x00");
    let before = revision(&h);
    button(&mut h, UNSURE);
    assert_eq!(before, revision(&h), "control: nothing changes");
    assert!(!layout(&h, TINY_OBJECT).unsure);
}

/// A named field's name is taken away from its menu, one edit; a filler has none to take. The
/// control: the filler's item is listed, not offered.
#[test]
fn a_field_s_name_is_taken_away_from_its_menu() {
    let mut h = open(tiny(), Some(TINY_OBJECT));
    let fields = layout(&h, TINY_OBJECT).fields.len();
    right_click(&mut h, "field +0x04");
    let before = revision(&h);
    button(&mut h, atlas_ui::views::structures::TAKE_AWAY);
    assert_eq!(before + 1, revision(&h));
    assert_eq!(fields - 1, layout(&h, TINY_OBJECT).fields.len());
    right_click(&mut h, "field +0x00");
    let item = h
        .query_all_by_label_contains(atlas_ui::views::structures::TAKE_AWAY)
        .next()
        .expect("listed");
    assert!(item.accesskit_node().is_disabled(), "control: none to take");
}

/// A field is added after the last from the last field's menu; where no structure is bound, the
/// item says why it is not offered. The control: the unbound layout's item is disabled.
#[test]
fn a_field_is_added_after_the_last_and_not_where_no_structure_is_bound() {
    let mut h = open(tiny(), Some(TINY_OBJECT));
    right_click(&mut h, "field +0x08");
    let before = revision(&h);
    button(&mut h, atlas_ui::views::structures::ADD_AFTER);
    assert_eq!(before + 1, revision(&h));
    assert_eq!(
        support::confirmed(&h).as_deref(),
        Some("A field added after the last")
    );
    let mut h = open(tiny(), Some(UNBOUND));
    let last = layout(&h, UNBOUND)
        .fields
        .last()
        .map(|f| format!("field +0x{:02x}", f.offset));
    if let Some(row) = last {
        right_click(&mut h, &row);
        let item = h
            .query_all_by_label_contains(atlas_ui::views::structures::ADD_AFTER)
            .next()
            .expect("listed");
        assert!(item.accesskit_node().is_disabled(), "control");
    }
}

/// tiny's bound layout with FreeBSD's proposal and the answer to taking it, planted by the test:
/// tiny's arguments have no FreeBSD prototype.
fn proposed() -> Recording {
    use atlas_api::{FreebsdField, FreebsdLayout};
    let mut r = tiny();
    for l in r.layout.iter_mut().filter(|l| l.key == TINY_OBJECT) {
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
        layout: TINY_OBJECT.into(),
    };
    r.commands.retain(|(e, _)| *e != take);
    r.commands.push((
        take,
        Ok("taken from FreeBSD: struct tiny_bsd (planted by the test)".into()),
    ));
    r
}

/// FreeBSD's structure is the kind's third answer, its members shown; chosen, it is taken with
/// FreeBSD's sources. The control: tiny's own recording proposes none, so it is not offered.
#[test]
fn freebsd_s_layout_is_an_answer_of_the_kind_and_taken_with_its_sources() {
    let mut h = open(proposed(), Some(TINY_OBJECT));
    button(&mut h, KIND_BUTTON);
    assert!(contains(
        &h,
        "struct tiny_bsd (sys/sys/tiny.h:10 at FreeBSD 11)"
    ));
    let before = revision(&h);
    h.query_all_by_label("answer: The same as a FreeBSD structure…")
        .next()
        .expect("FreeBSD's answer")
        .click();
    h.run_steps(4);
    assert_eq!(before + 1, revision(&h));
    let l = layout(&h, TINY_OBJECT);
    let names: Vec<&str> = l.fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, vec!["tb_mode", "tb_handle"]);
    assert!(l.fields.iter().all(|f| f.cited[0].kind == "freebsd"));
}

/// An argument whose layout has a named structure that may be its type is asked its name with
/// the candidates to pick from; the card's button binds the one picked (ATL-6). The control:
/// tiny's own recording offers no candidate, so nothing is offered to bind.
#[test]
fn an_argument_is_bound_to_a_named_structure_by_its_candidate() {
    use atlas_api::StructureCandidate;
    let mut r = tiny();
    let l = r
        .layout
        .iter_mut()
        .find(|l| l.key == UNBOUND)
        .expect("the layout is recorded");
    l.candidates.push(StructureCandidate {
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
    let mut h = open(r, Some(UNBOUND));
    assert!(has(&h, "pick TinyObject"));
    assert!(contains(
        &h,
        "one object with the structure of pl1SObUN+Jg's argument 1 at 1 call site(s)"
    ));
    button(&mut h, "Use TinyObject for this argument");
    assert_eq!(layout(&h, UNBOUND).name.as_deref(), Some("TinyObject"));
    let h = open(tiny(), Some(UNBOUND));
    assert!(
        !has(&h, "Use TinyObject for this argument"),
        "control: no candidate"
    );
}

/// ATL-59.9: Apply in the field panel is one answer, one confirmation and one Undo. Removing
/// the type's recorded answer refuses the whole answer, keeping the name and the panel.
#[test]
fn a_field_name_and_type_are_applied_as_one_answer() {
    use atlas_api::{Atlas, Part};
    let mut r = tiny();
    let name = r
        .commands
        .iter()
        .find_map(|(e, a)| match e {
            Edit::Field {
                layout,
                index: 1,
                part: Part::Name,
                text,
                ..
            } if layout == TINY_OBJECT && text == "handle" && a.is_ok() => Some(e.clone()),
            _ => None,
        })
        .expect("recorded field name");
    let Edit::Field {
        layout,
        index,
        source,
        ..
    } = &name
    else {
        unreachable!()
    };
    let ty = Edit::Field {
        layout: layout.clone(),
        index: *index,
        part: Part::Type,
        text: "uint32_t".into(),
        source: source.clone(),
    };
    r.commands.push((ty.clone(), Ok("type set".into())));
    let left = r
        .unsaved
        .iter()
        .find(|(e, _)| e == &name)
        .expect("unsaved field")
        .1
        .clone();
    r.unsaved.push((ty.clone(), left));
    let before = Fake::new(r.clone())
        .layout(atlas_api::Revision(1), TINY_OBJECT)
        .expect("layout");
    let apply = |r| {
        let mut app = AtlasUi::new(Box::new(Fake::new(r)));
        app.show_tab(Tab::Structures);
        app.sel.layout = Some(TINY_OBJECT.into());
        let mut h = Harness::builder()
            .with_size(SIZE)
            .build_ui_state(|ui, app: &mut AtlasUi| app.ui(ui), app);
        h.run_steps(4);

        right_click(&mut h, "field +0x04");
        button(&mut h, "Name and type it…");
        for (label, text) in [("name", "handle"), ("type", "uint32_t")] {
            h.get_by_role_and_label(Role::TextInput, label).click();
            h.run_steps(1);
            h.key_press_modifiers(Modifiers::COMMAND, Key::A);
            h.run_steps(1);
            h.get_by_role_and_label(Role::TextInput, label)
                .type_text(text);
            h.run_steps(3);
        }
        let rev = revision(&h);
        button(&mut h, "Apply");
        (h, rev)
    };
    let (mut h, rev) = apply(r.clone());
    assert_eq!(
        rev + 1,
        revision(&h),
        "the fields were submitted separately"
    );
    assert_eq!(
        1,
        h.query_all_by_label_contains("what just changed:").count()
    );
    let a = &h.state().atlas;
    assert_eq!(1, a.history(a.revision()).expect("history").undo.len());
    assert!(
        !has(&h, "Name bytes +4 to +8"),
        "the applied panel stays open"
    );
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(4);
    let a = &h.state().atlas;
    assert_eq!(
        before,
        a.layout(a.revision(), TINY_OBJECT)
            .expect("undone together")
    );

    r.commands.retain(|(e, _)| e != &ty);
    let (h, rev) = apply(r);
    assert_eq!(rev, revision(&h), "a refused type left the name applied");
    assert_eq!(
        0,
        h.query_all_by_label_contains("what just changed:").count()
    );
    assert!(has(&h, "Name bytes +4 to +8"), "refused panel closed");
    let a = &h.state().atlas;
    assert!(a.history(a.revision()).expect("history").undo.is_empty());
    assert_eq!(
        before,
        a.layout(a.revision(), TINY_OBJECT).expect("unchanged")
    );
}
