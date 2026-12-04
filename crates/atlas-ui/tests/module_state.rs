//! ATL-55.9, boards `ModuleState` and `Ranges`: Module state over atlas-fake's recording of
//! atlas-app over tiny.c, by accessibility label. The image's structures live here now (moved from
//! Structures), with the globals a person named, the ranges with no name and those that belong in
//! a header; no order and no ready. A structure is its byte map and its field table, a field
//! renamed or retyped in a panel in the evidence's place, the C that uses it as the result; the
//! tool's proposals are optional, Accept and Dismiss equal, a dismissed one the viewer's own until
//! a new measurement changes it. A range asks one question with three answers. Every check is
//! paired with a control.

mod support;

use atlas_api::{
    DiffKind, DiffLine, Edit, EditTrial, FieldAccess, FieldProposal, FieldRow, FunctionId,
    ImageStructure, ImageStructureRow, Instance, NamedGlobal, Source, StructureAt, StructureChange,
    TrialOf, Tried,
};
use atlas_fake::{typed, Fake, Recording};
use atlas_ui::blocks::step_card;
use atlas_ui::views::module_state::{self as ms, Item};
use atlas_ui::workspace::Workspace;
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use support::leftover::{self, HANDLE, HANDLE_AT, LEFT};
use support::{harness_sized, has, right_click, value_of};

const SIZE: (f32, f32) = (1440.0, 1400.0);
/// tiny's image structure, TinyPair, a local's type: its two fields, no instance.
const PAIR: &str = "TinyPair";
/// The structure the tests lay over tiny_state's range, 0x10030 to 0x10040.
const STATE: &str = "TinyState";
const START: u64 = 0x10030;
const END: u64 = 0x10040;

fn tiny() -> Recording {
    Fake::tiny().recording().clone()
}

fn open(r: Recording, item: Option<Item>) -> Harness<'static, AtlasUi> {
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    app.show_tab(Tab::ModuleState);
    if let Some(i) = item {
        app.module_state.open(i);
    }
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

fn click(h: &mut Harness<'_, AtlasUi>, label: &str) {
    h.query_all_by_label(label)
        .next()
        .unwrap_or_else(|| panic!("no {label:?}"))
        .click();
    h.run_steps(4);
}

fn type_into(h: &mut Harness<'_, AtlasUi>, field: &str, text: &str) {
    h.get_by_role_and_label(Role::TextInput, field).click();
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, field)
        .type_text(text);
    h.run_steps(4);
}

fn revision(h: &Harness<'_, AtlasUi>) -> u64 {
    h.state().atlas.revision().0
}

fn contains(h: &Harness<'_, AtlasUi>, words: &str) -> bool {
    h.query_all_by_label_contains(words).next().is_some()
}

fn f(nid: &str) -> FunctionId {
    FunctionId {
        library: "libSceTiny".into(),
        function: nid.into(),
    }
}

/// The function the image's structures are asked by, as the recording holds them.
fn image(r: &Recording) -> FunctionId {
    r.structures
        .lists
        .first()
        .map(|(f, _)| f.clone())
        .expect("the image's structures are recorded")
}

fn access(offset: u64, width: u64, access: &str, function: &str, at: u64) -> FieldAccess {
    FieldAccess {
        offset,
        width: Some(width),
        access: access.into(),
        function: function.into(),
        at,
        instance: "tiny_state".into(),
    }
}

/// A proposal of TinyState's gap, as atlas-app proposes it: the widest access there, by its
/// offset's name, read with the reading of the image at the access.
fn proposed(image: &FunctionId, offset: u64, size: u64, fact: &str, at: u64) -> FieldProposal {
    let name = format!("field_{offset:#x}");
    FieldProposal {
        offset,
        size,
        name: name.clone(),
        ty: None,
        fact: fact.into(),
        edit: Edit::Restructure {
            function: image.clone(),
            structure: STATE.into(),
            change: StructureChange::Field {
                offset,
                size,
                name,
                ty: None,
                source: Source::Reading {
                    corpus: None,
                    image: "libSceTiny.sprx".into(),
                    at: format!("{at:#x}"),
                },
            },
        },
        padding: None,
    }
}

/// tiny with TinyState laid over tiny_state's range (planted by the test, as a person would lay it
/// in annotations/): its first field named, the gap after it with the two fields its accesses
/// propose, tiny_state its instance; the second proposal's trial on the C of sceTinyStateSet, and
/// the answer to taking the first.
fn laid() -> Recording {
    let mut r = tiny();
    let img = image(&r);
    let set = "daSK3+x2RDQ";
    let get = "8IQEsfSk1oo";
    let p4 = proposed(
        &img,
        4,
        4,
        "1 4-byte read at +0x4 by 8IQEsfSk1oo (first at 0x8f4, through tiny_state)",
        0x8f4,
    );
    let p8 = proposed(
        &img,
        8,
        8,
        "1 8-byte write at +0x8 by daSK3+x2RDQ (first at 0x8dd, through tiny_state)",
        0x8dd,
    );
    let table = ImageStructure {
        reading_at: None,
        union: false,
        at: StructureAt {
            function: img.clone(),
            name: STATE.into(),
        },
        size: 16,
        path: "annotations/ps4/11.00/libSceTiny.yaml".into(),
        image: "libSceTiny.sprx".into(),
        rows: vec![
            FieldRow {
                offset: 0,
                size: 4,
                name: Some("a".into()),
                ty: Some("int32_t".into()),
                sourced: true,
                accesses: vec![
                    access(0, 4, "write", set, 0x8d4),
                    access(0, 4, "read", get, 0x8fa),
                ],
                proposals: vec![],
            },
            FieldRow {
                offset: 4,
                size: 12,
                name: None,
                ty: None,
                sourced: true,
                accesses: vec![
                    access(4, 4, "read", get, 0x8f4),
                    access(8, 8, "write", set, 0x8dd),
                ],
                proposals: vec![p4.clone(), p8.clone()],
            },
        ],
        instances: vec![Instance {
            name: "tiny_state".into(),
            at: START,
            count: 1,
        }],
        faults: vec![],
        users: vec![f(set), f(get)],
        size_unknown: false,
        pointed_by: Vec::new(),
    };
    for (_, l) in &mut r.structures.lists {
        let Ok(l) = l else { continue };
        l.structures.push(ImageStructureRow {
            union: false,
            name: STATE.into(),
            size: 16,
            fields: 1,
            instances: 1,
            size_unknown: false,
            pointed_by: Vec::new(),
        });
        l.globals.push(NamedGlobal {
            name: "tiny_state".into(),
            at: START,
            size: 16,
            structure: Some(STATE.into()),
            ty: None,
            count: 1,
        });
    }
    r.structures.tables.push((table.at.clone(), Ok(table)));
    for (_, ranges) in &mut r.module_state {
        for range in ranges.iter_mut().filter(|x| x.start == START) {
            range.structure = Some(STATE.into());
        }
    }
    let c =
        r.c.iter()
            .find(|c| c.function == f(set))
            .expect("sceTinyStateSet's C is recorded");
    let text: Vec<String> = c
        .lines
        .iter()
        .map(|l| l.tokens.iter().map(|t| t.text.as_str()).collect())
        .collect();
    let lines: Vec<DiffLine> = text
        .iter()
        .flat_map(|l| {
            if l.contains("10038") {
                vec![
                    DiffLine {
                        kind: DiffKind::Removed,
                        text: l.clone(),
                    },
                    DiffLine {
                        kind: DiffKind::Added,
                        text: "  tiny_state.field_0x8 = (int8)param_1;".into(),
                    },
                ]
            } else {
                vec![DiffLine {
                    kind: DiffKind::Same,
                    text: l.clone(),
                }]
            }
        })
        .collect();
    for (p, lines) in [(&p4, text_same(&text)), (&p8, lines)] {
        r.edit_trials.push((
            EditTrial {
                of: TrialOf::Code { function: f(set) },
                edits: vec![p.edit.clone()],
            },
            Ok(Tried { lines }),
        ));
    }
    r.commands.push((
        p4.edit.clone(),
        Ok("the field field_0x4 of TinyState set (planted by the test)".into()),
    ));
    r
}

fn text_same(text: &[String]) -> Vec<DiffLine> {
    text.iter()
        .map(|t| DiffLine {
            kind: DiffKind::Same,
            text: t.clone(),
        })
        .collect()
}

/// The image's structures are Module state's (moved from Structures): TinyPair listed under
/// Structures, its fields in the table; the top bar says nothing here reaches a header; there is
/// no ready. The control: the groups the board has are all drawn, empty ones too.
#[test]
fn the_image_s_structures_live_here_with_no_ready() {
    let mut h = open(tiny(), Some(Item::Structure(PAIR.into())));
    assert!(has(&h, ms::BADGE));
    assert!(contains(&h, "16 bytes · a structure for reading only"));
    assert_eq!(
        Some("8 · uint64_t first · no code touches it".to_string()),
        h.query_all_by_label("field +0x00")
            .next()
            .and_then(|n| n.value())
    );
    assert!(!contains(&h, "Mark ready"), "no ready here");
    h.state_mut().queue.turn(true);
    h.run_steps(4);
    for g in [
        "Structures",
        "Named globals",
        "Unnamed ranges",
        "Belongs in a header",
    ] {
        assert!(has(&h, g), "{g}");
    }
    assert!(has(&h, PAIR));
    assert!(has(&h, ms::NOTE));
}

/// A type card's Edit structure opens the image's structure in Module state (ATL-55.9: it moved
/// here). The control: before the click, Module state is not shown.
#[test]
fn a_type_card_s_edit_structure_opens_it_in_module_state() {
    let r = tiny();
    let stores =
        r.c.iter()
            .find(|c| {
                c.lines
                    .iter()
                    .flat_map(|l| &l.tokens)
                    .any(|t| t.text == PAIR)
            })
            .map(|c| c.function.clone())
            .expect("a C naming TinyPair");
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    app.show_tab(Tab::Code);
    app.sel.function = Some(stores);
    let mut h = harness_sized(app, SIZE);
    h.run_steps(3);
    assert_ne!(Workspace::ModuleState, h.state().workspace, "control");
    h.query_all_by_label(PAIR)
        .next()
        .expect("TinyPair in the C")
        .hover();
    h.run_steps(31);
    button(&mut h, &format!("struct {PAIR}"));
    h.run_steps(3);
    assert_eq!(Workspace::ModuleState, h.state().workspace);
    assert_eq!(
        Some(&Item::Structure(PAIR.into())),
        h.state().module_state.item()
    );
}

/// A field's name taken away from its menu leaves its bytes untouched (docs/ui/redesign.md 12.5),
/// one edit and one undo step. The control: no untouched bytes before.
#[test]
fn a_field_s_name_taken_away_leaves_untouched_bytes_in_one_edit_and_one_undo_step() {
    let mut h = open(tiny(), Some(Item::Structure(PAIR.into())));
    let row = |h: &Harness<'_, AtlasUi>| {
        h.query_all_by_label("field +0x08")
            .next()
            .and_then(|n| n.value())
            .unwrap_or_default()
    };
    let before = revision(&h);
    assert!(
        !row(&h).contains("untouched"),
        "control: no untouched bytes before"
    );
    right_click(&mut h, "field +0x08");
    button(&mut h, ms::TAKE_AWAY);
    assert_eq!(before + 1, revision(&h), "one edit");
    assert!(
        row(&h).starts_with("8 · untouched bytes"),
        "untouched bytes where second was: {}",
        row(&h)
    );
    h.state_mut()
        .atlas
        .command(atlas_api::Command {
            against: atlas_api::Revision(before + 1),
            edit: Edit::Undo,
        })
        .expect("undone");
    h.run_steps(4);
    assert!(
        row(&h).contains("uint64_t second"),
        "one undo step: it is back"
    );
}

/// A field clicked is renamed or retyped in a panel in the evidence's place; a name typed twice is
/// refused beside it and nothing changes. The control: a name with a recorded answer is taken,
/// one edit.
#[test]
fn a_name_typed_twice_is_refused_beside_it_and_nothing_changes() {
    let mut h = open(tiny(), Some(Item::Structure(PAIR.into())));
    click(&mut h, "field +0x08");
    assert!(has(&h, "Rename or retype +0x8"));
    assert!(h.state().panel_rect().is_some());
    support::fits(&mut h, "Module state's field panel");
    let before = revision(&h);
    type_into(&mut h, "name", "first");
    button(&mut h, "Apply");
    assert_eq!(before, revision(&h), "nothing changed");
    assert!(contains(&h, "duplicate: first names two fields"));
    type_into(&mut h, "name", typed::FIELD);
    button(&mut h, "Apply");
    assert_eq!(before + 1, revision(&h));
}

/// A field's size follows its type, as the check sizes it: `int` 4, `const char *` 8; a type the
/// tool cannot size leaves it typed. The control: before the type changes, it is the field's 8.
#[test]
fn a_field_s_size_follows_its_type() {
    let mut h = open(tiny(), Some(Item::Structure(PAIR.into())));
    click(&mut h, "field +0x08");
    assert_eq!(Some("8".to_string()), value_of(&h, "size"));
    type_into(&mut h, "type", "int");
    assert_eq!(Some("4".to_string()), value_of(&h, "size"));
    type_into(&mut h, "type", "const char *");
    assert_eq!(Some("8".to_string()), value_of(&h, "size"));
    assert!(contains(&h, "bytes, from its type"));
    type_into(&mut h, "type", typed::UNSIZED);
    assert!(!contains(&h, "bytes, from its type"), "no size known");
}

/// A type that does not fit is refused, and nothing changes: int [11] is 44 bytes, past
/// TinyPair's 16. The control: int fits and is taken.
#[test]
fn a_type_that_does_not_fit_is_refused_and_nothing_changes() {
    let mut h = open(tiny(), Some(Item::Structure(PAIR.into())));
    click(&mut h, "field +0x08");
    let before = revision(&h);
    type_into(&mut h, "type", "int [11]");
    button(&mut h, "Apply");
    assert_eq!(before, revision(&h), "nothing changed");
    assert!(contains(&h, "past the structure's size"));
    type_into(&mut h, "type", "int");
    button(&mut h, "Apply");
    assert_eq!(before + 1, revision(&h));
}

/// The tool's proposals are optional (board `ModuleState`): the first is the card, its bytes
/// outlined, the C of the function that uses it the result; Accept takes it in one edit. The
/// control: there is no ready to reach.
#[test]
fn a_proposal_is_optional_and_accepted_in_one_edit() {
    let mut h = open(laid(), Some(Item::Structure(STATE.into())));
    let q = "Bytes +0x4 to +0x8 are one field";
    assert!(has(&h, &step_card::label(q)));
    assert!(has(&h, "proposed: field_0x4"));
    assert!(has(&h, "Outlined: the bytes the open proposal is about."));
    assert!(contains(&h, "the C of"));
    assert!(contains(&h, "one of the functions that use TinyState"));
    assert!(has(&h, "What the tool noticed"));
    assert!(!contains(&h, "Mark ready"), "control: no ready");
    let before = revision(&h);
    button(&mut h, "Accept field_0x4");
    assert_eq!(before + 1, revision(&h));
}

/// Dismiss is Accept's equal: nothing changes, the proposal is the viewer's own dismissed, the
/// next is asked; it stays dismissed until a new measurement changes it. The control: the same
/// proposal measured again otherwise is asked again.
#[test]
fn a_dismissed_proposal_stays_dismissed_until_a_new_measurement_changes_it() {
    let mut h = open(laid(), Some(Item::Structure(STATE.into())));
    let before = revision(&h);
    button(&mut h, "Dismiss");
    assert_eq!(before, revision(&h), "nothing changes");
    assert_eq!(1, h.state().own.dismissed.len());
    let next = "Bytes +0x8 to +0x10 are one field";
    assert!(has(&h, &step_card::label(next)), "the next is asked");
    assert!(
        contains(&h, "tiny_state.field_0x8 = (int8)param_1;"),
        "its after-preview: the C as it would read"
    );
    // The same recording again, the viewer's marks kept: still dismissed.
    let own = h.state().own.clone();
    let mut again = open(laid(), Some(Item::Structure(STATE.into())));
    again.state_mut().own = own.clone();
    again.run_steps(4);
    assert!(has(&again, &step_card::label(next)));
    // Control: measured again with another fact, the first proposal is another, asked again.
    let mut r = laid();
    for (_, t) in &mut r.structures.tables {
        let Ok(t) = t else { continue };
        for row in &mut t.rows {
            for p in &mut row.proposals {
                p.fact = p.fact.replace("1 4-byte", "2 4-byte");
            }
        }
    }
    let mut h = open(r, Some(Item::Structure(STATE.into())));
    h.state_mut().own = own;
    h.run_steps(4);
    assert!(has(
        &h,
        &step_card::label("Bytes +0x4 to +0x8 are one field")
    ));
}

/// A range asks one question with three answers (board `Ranges`): a single value is one edit with
/// the reading of the image at the range. The control: no name typed, it is refused beside the
/// button and nothing changes.
#[test]
fn a_range_is_one_question_with_three_answers() {
    let mut h = open(tiny(), Some(Item::Range(START, END)));
    assert!(has(&h, ms::WHAT_IS_IT));
    for a in [ms::ONE_STRUCTURE, ms::TWO_THINGS, ms::ONE_VALUE] {
        assert!(
            has(&h, &atlas_ui::blocks::choice_cards::card_label(a)),
            "{a}"
        );
    }
    assert!(contains(&h, "16 bytes that 2 functions touch at"));
    click(
        &mut h,
        &atlas_ui::blocks::choice_cards::card_label(ms::ONE_VALUE),
    );
    let before = revision(&h);
    button(&mut h, "Apply");
    assert_eq!(before, revision(&h), "control: no name");
    assert!(contains(&h, "a name for the value"));
    type_into(&mut h, "name", typed::VARIABLE);
    button(&mut h, "Apply");
    assert_eq!(before + 1, revision(&h));
}

/// Two separate things are cut where the second access begins, each named in one grouped command:
/// one confirmation, one history entry, and one Undo takes back both names. The controls: a cut
/// outside the range is refused, and both names are listed before Undo takes them away.
#[test]
fn two_separate_things_are_cut_and_each_named() {
    let mut h = open(tiny(), Some(Item::Range(START, END)));
    click(
        &mut h,
        &atlas_ui::blocks::choice_cards::card_label(ms::TWO_THINGS),
    );
    assert_eq!(Some("+4".to_string()), value_of(&h, "cut at"));
    type_into(&mut h, "first", typed::GLOBAL);
    type_into(&mut h, "second", typed::GLOBAL_FIELD);
    let before = revision(&h);
    type_into(&mut h, "cut at", "+40");
    button(&mut h, "Apply");
    assert_eq!(before, revision(&h), "control");
    assert!(contains(&h, "an offset inside it"));
    type_into(&mut h, "cut at", "+4");
    button(&mut h, "Apply");
    assert_eq!(before + 1, revision(&h), "one grouped command");
    assert_eq!(
        1,
        h.query_all_by_label_contains("what just changed:").count()
    );
    let a = &h.state().atlas;
    assert_eq!(1, a.history(a.revision()).expect("history").undo.len());
    assert!(listed(&mut h, typed::GLOBAL), "control: first name applied");
    assert!(
        listed(&mut h, typed::GLOBAL_FIELD),
        "control: second name applied"
    );
    undo(&mut h);
    assert!(!listed(&mut h, typed::GLOBAL), "first name taken back");
    assert!(
        !listed(&mut h, typed::GLOBAL_FIELD),
        "second name taken back by the same Undo"
    );
    let a = &h.state().atlas;
    let history = a.history(a.revision()).expect("history after Undo");
    assert!(history.undo.is_empty());
    assert_eq!(1, history.redo.len());
}

/// Memory a function hands out belongs in a header: its card says so, its button off while nothing
/// is laid where the pointer points. The control: a range nothing hands out has no such card.
#[test]
fn memory_a_function_hands_out_belongs_in_a_header() {
    let h = open(tiny(), Some(Item::Range(0x10024, 0x1002c)));
    assert!(has(&h, "A function hands this memory out"));
    let b = h
        .query_all_by_role_and_label(Role::Button, ms::MOVE_IT)
        .next()
        .expect("its button");
    assert!(b.accesskit_node().is_disabled());
    let h = open(tiny(), Some(Item::Range(START, END)));
    assert!(!has(&h, "A function hands this memory out"), "control");
}

/// A structure over a range is warned of decomp's alignment where the measurement warns of it. The
/// control: the warning is the measurement's, said once.
#[test]
fn one_structure_says_what_decomp_rounds_it_to() {
    let h = open(tiny(), Some(Item::Range(START, END)));
    assert!(contains(&h, "decomp rounds a structure to its alignment"));
    assert_eq!(
        1,
        h.query_all_by_label_contains("decomp rounds a structure to its alignment")
            .count(),
        "control"
    );
}

/// tiny's range at 0x10030 with a neighbour after it, adjacent, and the answer to merging the two,
/// planted by the test: tiny's own ranges do not meet.
fn adjacent() -> (Recording, atlas_api::Range) {
    let mut r = tiny();
    let img = r
        .functions
        .iter()
        .find(|(f, _)| f.library == "libSceTiny")
        .map(|(f, _)| f.clone())
        .expect("a function");
    let ranges = &mut r.module_state[0].1;
    let first = ranges
        .iter()
        .find(|x| x.start == START)
        .cloned()
        .expect("0x10030");
    let after = atlas_api::Range {
        start: first.end,
        end: first.end + 4,
        addresses: 1,
        functions: 1,
        structure: None,
        api: false,
    };
    ranges.push(after.clone());
    r.commands.push((
        Edit::MergeRanges {
            function: img,
            start: first.start,
            middle: first.end,
            end: after.end,
            name: "TinyBoth".into(),
            source: Source::Reading {
                corpus: None,
                image: "libSceTiny.sprx".into(),
                at: format!("{START:#x}"),
            },
        },
        Ok("planted by the test: merged".into()),
    ));
    (r, after)
}

/// Two adjacent ranges merge into one structure under the name typed, from One structure (ATL-8).
/// The control: a name with no recorded answer is refused beside the button, nothing changed.
#[test]
fn two_adjacent_ranges_merge_into_one_structure() {
    let (r, after) = adjacent();
    let merge = format!(
        "One structure over this and {:#x} to {:#x}",
        after.start, after.end
    );
    let mut h = open(r.clone(), Some(Item::Range(START, END)));
    type_into(&mut h, "structure", "TinyBoth");
    let before = revision(&h);
    button(&mut h, &merge);
    assert_eq!(before + 1, revision(&h));
    let mut h = open(r, Some(Item::Range(START, END)));
    type_into(&mut h, "structure", "TinyOther");
    button(&mut h, &merge);
    assert_eq!(before, revision(&h), "control");
    assert!(contains(&h, "was not recorded"));
}

/// The answer's source is the reading of the image at the range, and "change" opens the source
/// panel for it in the evidence column (ATL-55.14). The control: cancelled, the line is the reading.
#[test]
fn a_range_s_source_is_the_one_source_form() {
    let mut h = open(tiny(), Some(Item::Range(START, END)));
    assert!(contains(
        &h,
        "code you read, reading libSceTiny.sprx 0x10030"
    ));
    let opened = atlas_ui::words::opened_with(atlas_ui::words::Opened::Change);
    button(&mut h, "change: the source");
    assert!(has(&h, opened));
    support::shot(&mut h, "source-range");
    button(&mut h, atlas_ui::blocks::source_panel::CANCEL);
    assert!(has(&h, "change: the source"), "closed again");
    assert!(!has(&h, opened), "control");
    assert!(contains(
        &h,
        "code you read, reading libSceTiny.sprx 0x10030"
    ));
}

/// The structure the padding tests lay over tiny_device's range (0x10050), as tiny.c lays its
/// globals out: the mode, the fd, the three fds, then 4 bytes no code touches before the 8-byte
/// size at +0x18.
const DEVICE: &str = "TinyDevice";
const DEVICE_AT: u64 = 0x10050;

/// tiny with TinyDevice laid over tiny_device's range (planted by the test, as a person would lay
/// it in annotations/), its fields where tiny.c's accesses are and its gap at +0x14 with the
/// padding atlas-app proposes there (ATL-59.21): `uint8_t [4]` under its mechanical name, its
/// source the measurement; the trial of it on fn_ba0's C, which does not change, and the answer
/// to taking it.
fn padded() -> Recording {
    let mut r = tiny();
    let img = image(&r);
    let init = "fn_ba0";
    let fact = "no measured access touches +0x14 to +0x18 through tiny_device at 0x10050: the 4 \
                bytes round +0x14 up to +0x18, a multiple of 8";
    let pad = FieldProposal {
        offset: 0x14,
        size: 4,
        name: "unmeasured20".into(),
        ty: Some("uint8_t [4]".into()),
        fact: fact.into(),
        edit: Edit::Restructure {
            function: img.clone(),
            structure: DEVICE.into(),
            change: StructureChange::Field {
                offset: 0x14,
                size: 4,
                name: "unmeasured20".into(),
                ty: Some("uint8_t [4]".into()),
                source: Source::Measurement { fact: fact.into() },
            },
        },
        padding: Some(8),
    };
    let field =
        |offset: u64, size: u64, name: &str, ty: &str, accesses: Vec<FieldAccess>| FieldRow {
            offset,
            size,
            name: Some(name.into()),
            ty: Some(ty.into()),
            sourced: true,
            accesses: accesses
                .into_iter()
                .map(|a| FieldAccess {
                    instance: "tiny_device".into(),
                    ..a
                })
                .collect(),
            proposals: vec![],
        };
    let table = ImageStructure {
        reading_at: None,
        union: false,
        at: StructureAt {
            function: img.clone(),
            name: DEVICE.into(),
        },
        size: 32,
        path: "annotations/ps4/11.00/libSceTiny.yaml".into(),
        image: "libSceTiny.sprx".into(),
        rows: vec![
            field(
                0,
                4,
                "mode",
                "int32_t",
                vec![access(0, 4, "write", init, 0xc85)],
            ),
            field(
                4,
                4,
                "fd",
                "int32_t",
                vec![access(4, 4, "write", init, 0xbb1)],
            ),
            field(
                8,
                12,
                "fds",
                "int32_t [3]",
                vec![access(8, 4, "write", init, 0xbf1)],
            ),
            FieldRow {
                offset: 0x14,
                size: 4,
                name: None,
                ty: None,
                sourced: true,
                accesses: vec![],
                proposals: vec![pad.clone()],
            },
            field(
                0x18,
                8,
                "size",
                "uint64_t",
                vec![access(0x18, 8, "write", init, 0xc7e)],
            ),
        ],
        instances: vec![Instance {
            name: "tiny_device".into(),
            at: DEVICE_AT,
            count: 1,
        }],
        faults: vec![],
        users: vec![f(init)],
        size_unknown: false,
        pointed_by: Vec::new(),
    };
    for (_, l) in &mut r.structures.lists {
        let Ok(l) = l else { continue };
        l.structures.push(ImageStructureRow {
            union: false,
            name: DEVICE.into(),
            size: 32,
            fields: 4,
            instances: 1,
            size_unknown: false,
            pointed_by: Vec::new(),
        });
    }
    r.structures.tables.push((table.at.clone(), Ok(table)));
    let c =
        r.c.iter()
            .find(|c| c.function == f(init))
            .expect("fn_ba0's C is recorded");
    let text: Vec<String> = c
        .lines
        .iter()
        .map(|l| l.tokens.iter().map(|t| t.text.as_str()).collect())
        .collect();
    r.edit_trials.push((
        EditTrial {
            of: TrialOf::Code { function: f(init) },
            edits: vec![pad.edit.clone()],
        },
        Ok(Tried {
            lines: text_same(&text),
        }),
    ));
    r.commands.push((
        pad.edit.clone(),
        Ok("the field unmeasured20 of TinyDevice set (planted by the test)".into()),
    ));
    r
}

/// ATL-59.21 (board `ModuleState`): bytes no field claims and no code touches are proposed as
/// padding: the card says they are never touched and why they are padding, its source the
/// measurement over the instance, the C unchanged; Mark as padding takes it in one edit. The
/// control: a proposal of bytes the code touches is asked as a field, with Accept.
#[test]
fn bytes_no_code_touches_are_proposed_as_padding() {
    let mut h = open(padded(), Some(Item::Structure(DEVICE.into())));
    assert!(has(
        &h,
        &step_card::label("4 bytes at +0x14 are never touched")
    ));
    assert!(has(&h, "proposed: padding, uint8_t unmeasured20[4]"));
    assert!(contains(
        &h,
        "No code touches them through tiny_device. They only round +0x14 up to +0x18, where the \
         next field begins, a multiple of 8."
    ));
    assert!(contains(&h, "the instance at 0x10050"));
    assert!(contains(&h, "The C does not change."));
    assert!(has(&h, "for this proposal: the 4 untouched bytes at +0x14"));
    support::shot(&mut h, "untouched-bytes");
    let row = atlas_ui::blocks::step_list::row_label("4 untouched bytes at +0x14");
    assert!(has(&h, &row));
    assert!(has(&h, ms::LEAVE_GAP));
    let before = revision(&h);
    button(&mut h, ms::MARK_PADDING);
    assert_eq!(before + 1, revision(&h));
    // The control: bytes the code touches are asked as a field.
    let h = open(laid(), Some(Item::Structure(STATE.into())));
    assert!(!has(&h, ms::MARK_PADDING));
    assert!(has(&h, "Accept field_0x4"));
}

/// Leave them untouched is Mark as padding's equal: nothing changes and the choice is the
/// viewer's own, listed as left untouched. The control: before, it is listed open.
#[test]
fn untouched_bytes_left_as_they_are_change_nothing() {
    let mut h = open(padded(), Some(Item::Structure(DEVICE.into())));
    let row = atlas_ui::blocks::step_list::row_label("4 untouched bytes at +0x14");
    assert_eq!(
        Some("▸ · open".to_string()),
        row_value(&h, &row),
        "control: open"
    );
    let before = revision(&h);
    button(&mut h, ms::LEAVE_GAP);
    assert_eq!(before, revision(&h), "nothing changes");
    assert_eq!(1, h.state().own.dismissed.len());
    assert!(
        row_value(&h, &row).is_some_and(|v| v.contains("left untouched")),
        "{:?}",
        row_value(&h, &row)
    );
    assert!(has(&h, "No open proposals"));
}

/// What a row of a step list says: its glyph and its value.
fn row_value(h: &Harness<'_, AtlasUi>, label: &str) -> Option<String> {
    h.query_all_by_label(label).next().and_then(|n| n.value())
}

/// tiny's range sceTinyScales hands out, with TinyScaled laid where its pointer points and the
/// function named, and the answer to the move, planted by the test (tiny lays nothing there).
fn handed_out_and_laid() -> (Recording, String) {
    let mut r = tiny();
    let (_, d) = r
        .range_details
        .iter_mut()
        .find(|((_, s, _), _)| *s == 0x10024)
        .expect("tiny's handed-out range");
    let ret = d.returned.as_mut().expect("a layout of what is returned");
    ret.structure = Some("TinyScaled".into());
    ret.unnamed = false;
    let layout = ret.layout.clone();
    r.commands
        .retain(|(e, _)| !matches!(e, Edit::MoveToStructures { .. }));
    r.commands.push((
        Edit::MoveToStructures {
            layout: layout.clone(),
        },
        Ok("planted by the test: moved".into()),
    ));
    (r, layout)
}

/// decision-18, board `Ranges`: Move it to Structures moves the structure laid where the
/// function's pointer points; then the card says it is a structure in the header, and Open in
/// Structures opens it there. The control: with nothing laid there the button is off, and says
/// why.
#[test]
fn memory_a_function_hands_out_moves_to_structures() {
    let h = open(tiny(), Some(Item::Range(0x10024, 0x1002c)));
    let b = h
        .query_all_by_role_and_label(Role::Button, ms::MOVE_IT)
        .next()
        .expect("its button");
    assert!(b.accesskit_node().is_disabled(), "control");
    assert!(contains(&h, "Lay one structure over it first"), "control");

    let (r, layout) = handed_out_and_laid();
    let mut h = open(r, Some(Item::Range(0x10024, 0x1002c)));
    assert!(contains(&h, "the pointer"), "the measurement it rests on");
    let before = revision(&h);
    button(&mut h, ms::MOVE_IT);
    assert_eq!(before + 1, revision(&h));
    assert!(contains(&h, "now a structure in the header, TinyScaled"));
    button(&mut h, ms::OPEN_IN_STRUCTURES);
    assert_eq!(Some(layout), h.state().sel.layout);
}

fn undo(h: &mut Harness<'_, AtlasUi>) {
    let against = h.state().atlas.revision();
    h.state_mut()
        .atlas
        .command(atlas_api::Command {
            against,
            edit: Edit::Undo,
        })
        .expect("undone");
    h.run_steps(4);
}

fn listed(h: &mut Harness<'_, AtlasUi>, label: &str) -> bool {
    h.state_mut().queue.turn(true);
    h.run_steps(4);
    let found = has(h, label);
    h.state_mut().queue.turn(false);
    h.run_steps(4);
    found
}

/// A structure no global is an instance of, with no field, is removed after one plain question:
/// one edit, and one Undo brings it back. The control: Keep it changes nothing, and the question
/// is not asked before the button is pressed.
#[test]
fn a_structure_no_global_is_an_instance_of_is_removed() {
    let mut h = open(leftover::recording(), Some(Item::Structure(LEFT.into())));
    let title = format!("Remove {LEFT}?");
    assert!(!contains(&h, &title), "control: not asked yet");
    button(&mut h, ms::REMOVE_STRUCTURE);
    assert!(contains(&h, &title));
    assert!(contains(&h, "No global is an instance of it"));
    let before = revision(&h);
    button(&mut h, ms::KEEP_IT);
    assert_eq!(before, revision(&h), "control: kept");
    assert!(!contains(&h, &title));
    button(&mut h, ms::REMOVE_STRUCTURE);
    support::shot(&mut h, "module-state-remove-structure");
    button(&mut h, ms::REMOVE_IT);
    assert_eq!(before + 1, revision(&h), "one edit");
    assert!(!listed(&mut h, LEFT), "it is gone from the queue");
    undo(&mut h);
    assert!(listed(&mut h, LEFT), "one Undo brings it back");
}

/// A structure globals are instances of says so in its question, by name and address, and its
/// button says they go with it. The control: one with no instance says Remove it alone
/// (`a_structure_no_global_is_an_instance_of_is_removed`), and nothing is sent before the click.
#[test]
fn a_structure_s_question_names_the_instances_that_go_with_it() {
    let mut r = laid();
    let img = image(&r);
    r.commands.push((
        Edit::Restructure {
            function: img,
            structure: STATE.into(),
            change: StructureChange::Delete { instances: true },
        },
        Ok("planted by the test".into()),
    ));
    let mut h = open(r, Some(Item::Structure(STATE.into())));
    button(&mut h, ms::REMOVE_STRUCTURE);
    assert!(contains(&h, "One global is an instance of it"));
    assert!(contains(&h, &format!("tiny_state at {START:#x}")));
    let before = revision(&h);
    button(&mut h, &format!("{} and tiny_state", ms::REMOVE_IT));
    assert_eq!(
        before + 1,
        revision(&h),
        "removed with its instance, one edit"
    );
}

/// A named global is retyped a pointer to a structure in its panel, in one edit, and one Undo
/// gives its old type back; its name is taken away in one edit, its bytes unnamed again. The
/// controls: a type with no recorded answer is refused in the panel and nothing changes; the
/// global is listed until its name is taken away.
#[test]
fn a_named_global_is_retyped_a_pointer_and_its_name_taken_away() {
    let mut h = open(leftover::recording(), Some(Item::Global(HANDLE_AT)));
    assert!(contains(&h, "8 bytes · one value of this image"));
    button(&mut h, ms::RENAME_GLOBAL);
    assert!(support::in_panel(
        &h,
        &format!("Rename or retype {HANDLE_AT:#x}")
    ));
    support::fits(&mut h, "Module state's global panel");
    let before = revision(&h);
    type_into(&mut h, "type", "struct TinyUnrecorded *");
    support::panel_button(&h, "Apply").click();
    h.run_steps(4);
    assert_eq!(before, revision(&h), "control: refused, nothing changed");
    assert!(support::floating(&h).is_some(), "the panel stays");
    type_into(&mut h, "type", typed::VARIABLE_POINTER);
    support::shot(&mut h, "module-state-retype-global");
    support::panel_button(&h, "Apply").click();
    h.run_steps(4);
    assert_eq!(before + 1, revision(&h), "one edit");
    assert!(support::floating(&h).is_none(), "the panel closed");
    let row = |h: &Harness<'_, AtlasUi>| {
        h.query_all_by_label(&format!("field {HANDLE_AT:#x}"))
            .next()
            .and_then(|n| n.value())
            .unwrap_or_default()
    };
    assert!(
        row(&h).contains(&format!("{} {HANDLE}", typed::VARIABLE_POINTER)),
        "{}",
        row(&h)
    );
    undo(&mut h);
    assert!(
        row(&h).contains(&format!("TinyModuleContext {HANDLE}")),
        "one Undo: {}",
        row(&h)
    );
    assert!(listed(&mut h, HANDLE), "control: listed");
    button(&mut h, ms::UNNAME_GLOBAL);
    assert_eq!(before + 3, revision(&h), "one edit");
    assert!(!listed(&mut h, HANDLE), "its name taken away");
}

/// A structure made with the global that points to it (owner, 2026-10-16) is listed with no
/// instance, pointed to by the global, its size not known yet; Add a field… gives it a field at an
/// offset typed, in one edit, its source the code read at the pointer. The controls: before the
/// edit that makes it nothing is listed, and a field with no offset is not sent.
#[test]
fn a_structure_a_global_points_to_is_listed_and_given_a_field() {
    let mut r = tiny();
    let img = image(&r);
    let image_name = r
        .structures
        .lists
        .first()
        .and_then(|(_, l)| l.as_ref().ok())
        .map(|l| l.image.clone())
        .expect("the image's name");
    let make = r
        .commands
        .iter()
        .find_map(|(e, a)| {
            matches!(
                e,
                Edit::GlobalVariable {
                    structure: Some(_),
                    at: 0x10038,
                    ..
                }
            )
            .then(|| (e.clone(), a.is_ok()))
        })
        .expect("the make edit is recorded");
    assert!(make.1, "atlas-app makes it");
    let field = Edit::Restructure {
        function: img,
        structure: typed::POINTEE.into(),
        change: StructureChange::Field {
            offset: 8,
            size: 8,
            name: typed::GLOBAL_FIELD.into(),
            ty: None,
            source: Source::Reading {
                corpus: None,
                image: image_name,
                at: "0x10038".into(),
            },
        },
    };
    r.commands.push((field, Ok("planted by the test".into())));
    let mut h = open(r, None);
    assert!(!listed(&mut h, typed::POINTEE), "control: not made yet");
    let against = h.state().atlas.revision();
    h.state_mut()
        .atlas
        .command(atlas_api::Command {
            against,
            edit: make.0,
        })
        .expect("made");
    h.run_steps(4);
    assert!(listed(&mut h, typed::POINTEE));
    h.state_mut().queue.turn(true);
    h.run_steps(4);
    assert!(contains(&h, "0 instances, pointed to by atlas_variable"));
    h.state_mut().queue.turn(false);
    h.state_mut()
        .module_state
        .open(Item::Structure(typed::POINTEE.into()));
    h.run_steps(4);
    assert!(contains(
        &h,
        "size not known yet · a structure for reading only · reached through atlas_variable"
    ));
    assert!(contains(
        &h,
        "none: reached through the pointer atlas_variable at 0x10038"
    ));
    button(&mut h, ms::ADD_FIELD);
    assert!(support::in_panel(
        &h,
        &format!("Add a field to {}", typed::POINTEE)
    ));
    support::fits(&mut h, "Module state's new field panel");
    type_into(&mut h, "name", typed::GLOBAL_FIELD);
    type_into(&mut h, "size", "8");
    type_into(&mut h, "offset", "lots");
    let before = revision(&h);
    support::panel_button(&h, "Apply").click();
    h.run_steps(4);
    assert_eq!(before, revision(&h), "control: no offset, nothing sent");
    type_into(&mut h, "offset", "0x8");
    support::shot(&mut h, "module-state-pointed-structure");
    support::panel_button(&h, "Apply").click();
    h.run_steps(4);
    assert_eq!(before + 1, revision(&h), "one edit");
    assert!(support::floating(&h).is_none(), "the panel closed");
}

/// Two members at offset zero keep independent names. The control is the first member, which
/// stays unchanged when the second is renamed through the editor over atlas-fake.
#[test]
fn a_union_member_editor_keeps_offset_zero_and_addresses_the_old_name() {
    let mut r = tiny();
    let img = image(&r);
    let mut source = None;
    for (_, table) in &mut r.structures.tables {
        let Ok(table) = table else { continue };
        if table.at.name != PAIR {
            continue;
        }
        table.union = true;
        table.size = 32;
        table.rows = vec![
            FieldRow {
                offset: 0,
                size: 8,
                name: Some("count".into()),
                ty: Some("size_t".into()),
                sourced: true,
                accesses: vec![],
                proposals: vec![],
            },
            FieldRow {
                offset: 0,
                size: 32,
                name: Some("path".into()),
                ty: Some("char [32]".into()),
                sourced: true,
                accesses: vec![],
                proposals: vec![],
            },
        ];
        source = Some(table.reading(0, 32));
    }
    for (_, list) in &mut r.structures.lists {
        if let Ok(list) = list {
            for row in list.structures.iter_mut().filter(|s| s.name == PAIR) {
                row.union = true;
                row.size = 32;
            }
        }
    }
    r.structures.sizes.push((
        atlas_api::TypeSizeAt {
            function: img.clone(),
            spelling: "char [32]".into(),
        },
        Ok(Some(32)),
    ));
    let edit = Edit::Restructure {
        function: img.clone(),
        structure: PAIR.into(),
        change: StructureChange::Member {
            old_name: Some("path".into()),
            name: "buffer".into(),
            size: 32,
            ty: Some("char [32]".into()),
            source: source.expect("table"),
        },
    };
    r.commands.push((edit, Ok("member renamed".into())));
    let mut h = open(r, Some(Item::Structure(PAIR.into())));
    assert!(contains(&h, "32 bytes · a union for reading only"));
    h.query_all_by_label("field +0x00")
        .nth(1)
        .expect("second member")
        .click();
    h.run_steps(4);
    assert_eq!(Some("path".to_string()), value_of(&h, "name"));
    type_into(&mut h, "name", "buffer");
    let rev = revision(&h);
    button(&mut h, "Apply");
    assert_eq!(rev + 1, revision(&h));
    let table = h
        .state()
        .atlas
        .image_structure(
            h.state().atlas.revision(),
            &StructureAt {
                function: img,
                name: PAIR.into(),
            },
        )
        .unwrap();
    assert_eq!(
        vec![Some("count"), Some("buffer")],
        table
            .rows
            .iter()
            .map(|r| r.name.as_deref())
            .collect::<Vec<_>>()
    );
    assert!(table.rows.iter().all(|r| r.offset == 0));
    button(&mut h, ms::ADD_FIELD);
    assert!(h
        .query_all_by_role_and_label(Role::TextInput, "offset")
        .next()
        .is_none());
}

/// Making a union is a mouse action in the image type's panel. The same table starts as a
/// structure, so removing the kind command leaves the control unchanged.
#[test]
fn an_image_type_can_be_made_a_union_from_its_panel() {
    let mut r = tiny();
    let img = image(&r);
    for (_, table) in &mut r.structures.tables {
        if let Ok(table) = table {
            if table.at.name == PAIR {
                table.rows.truncate(1);
            }
        }
    }
    r.commands.push((
        Edit::Restructure {
            function: img.clone(),
            structure: PAIR.into(),
            change: StructureChange::Kind { union: true },
        },
        Ok("a union".into()),
    ));
    let mut h = open(r, Some(Item::Structure(PAIR.into())));
    assert!(!contains(&h, "a union for reading only"));
    button(&mut h, ms::RENAME_STRUCTURE);
    let rev = revision(&h);
    click(&mut h, "Make a union");
    assert_eq!(rev + 1, revision(&h));
    let table = h
        .state()
        .atlas
        .image_structure(
            h.state().atlas.revision(),
            &StructureAt {
                function: img,
                name: PAIR.into(),
            },
        )
        .unwrap();
    assert!(table.union);
    assert_eq!(8, table.size);
}
