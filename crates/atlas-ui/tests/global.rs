//! ATL-16: Name it, the dialog of a global of the C, over atlas-fake's committed recording of the
//! synthetic project: it asks first what the datum is, a single variable or a field of a structure
//! over the range the accesses around it give; an object tiny exports is named in names/ by its
//! NID, any other datum in annotations/; the accesses are folded with their count. Every check is
//! paired with a control.

mod support;

use atlas_api::FunctionId;
use atlas_fake::{typed, Fake};
use atlas_ui::AtlasUi;
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{harness_of, has, right_click, shot};

/// tiny's fnBumps, whose C reads gTinyCounter, an object tiny exports (by its NID: the project
/// knows no name for it).
fn bumps() -> FunctionId {
    FunctionId {
        library: "libSceTiny".into(),
        function: "-rgrC7sMLYM".into(),
    }
}
const OBJECT: &str = "NssxzaJ25go";

/// The export whose C writes iRam0000000000010030, a datum of tiny's own in a candidate range.
fn state_set() -> FunctionId {
    FunctionId {
        library: "libSceTiny".into(),
        function: "daSK3+x2RDQ".into(),
    }
}
const STATE: &str = "iRam0000000000010030";

/// tiny's fnReadsExternal, whose C reads gTinyExternal through its GOT slot.
fn reads_external() -> FunctionId {
    FunctionId {
        library: "libSceTiny".into(),
        function: "PrU+N+Xx37k".into(),
    }
}

fn harness(f: FunctionId) -> Harness<'static, AtlasUi> {
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.sel.function = Some(f);
    harness_of(app)
}

fn button(h: &mut Harness<'_, AtlasUi>, label: &str) {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .unwrap_or_else(|| panic!("no button {label:?}"))
        .click();
    h.run_steps(3);
}

fn click(h: &mut Harness<'_, AtlasUi>, label: &str) {
    h.query_all_by_label(label)
        .next()
        .unwrap_or_else(|| panic!("no {label:?} drawn"))
        .click();
    h.run_steps(3);
}

fn type_into(h: &mut Harness<'_, AtlasUi>, field: &str, text: &str) {
    support::input(h, field).click();
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(1);
    h.key_press(Key::Backspace);
    h.run_steps(1);
    support::input(h, field).type_text(text);
    h.run_steps(3);
}

fn field_drawn(h: &Harness<'_, AtlasUi>, field: &str) -> bool {
    h.query_all_by_role_and_label(Role::TextInput, field)
        .next()
        .is_some()
}

fn label_containing(h: &Harness<'_, AtlasUi>, text: &str) -> bool {
    h.query_all_by_label_contains(text).next().is_some()
}

/// Name it…, from the token's menu (ATL-55.7: the EditPanel in the evidence column's place).
fn name_it(h: &mut Harness<'_, AtlasUi>, token: &str) {
    right_click(h, token);
    button(h, "Name…");
    assert!(open(h), "the panel is open");
    support::fits(h, "Name…");
}

/// Whether the panel is open.
fn open(h: &Harness<'_, AtlasUi>) -> bool {
    h.state().code.customize_open()
}

/// The structure's start and size, shown by their link.
fn range_fields(h: &mut Harness<'_, AtlasUi>) {
    button(h, "change where the structure starts or ends");
}

/// AC #5, #6: an exported object asks first, a single variable by default (its size given by the
/// export), takes a name and a type only, and is written to names/ by its NID. The controls: no
/// structure is asked of a variable, and a name nothing records an answer to is refused, nothing
/// written.
#[test]
fn an_exported_object_is_named_by_its_nid_as_a_single_variable() {
    let mut h = harness(bumps());
    name_it(&mut h, OBJECT);
    assert!(label_containing(&h, "goes to the header"));
    assert!(label_containing(&h, &format!("Its NID is {OBJECT}")));
    assert!(
        label_containing(&h, "4 bytes that this library exports"),
        "the export's size"
    );
    assert!(field_drawn(&h, "name") && field_drawn(&h, "type"));
    assert!(
        !field_drawn(&h, "structure"),
        "a variable takes a name and a type only"
    );
    type_into(&mut h, "name", typed::OBJECT);
    type_into(&mut h, "type", typed::VARIABLE_TYPE);
    shot(&mut h, "global-object");
    let before = h.state().atlas.revision();
    button(&mut h, "Apply");
    assert!(!open(&h), "the panel closed");
    assert_eq!(before.0 + 1, h.state().atlas.revision().0, "one edit");

    // The control: a name nothing records an answer to is refused, the dialog kept.
    let mut h = harness(bumps());
    name_it(&mut h, OBJECT);
    type_into(&mut h, "name", "atlas_other");
    let before = h.state().atlas.revision();
    button(&mut h, "Apply");
    assert!(open(&h), "a refusal closed the panel");
    assert_eq!(before, h.state().atlas.revision());
}

/// AC #6: a datum of the image's own in a candidate range asks first too, a field by default: the
/// range said inferred and editable, the field read `+0 = 0x10030 (4 bytes)`, the accesses folded
/// with their count. The structure is written to annotations/. The controls: the
/// accesses are drawn only once unfolded; a single variable asks no structure; a structure name
/// nothing records an answer to is refused, nothing written.
#[test]
fn a_datum_asks_what_it_is_and_is_laid_as_a_field() {
    let mut h = harness(state_set());
    name_it(&mut h, STATE);
    assert!(label_containing(&h, "for reading only"));
    assert!(label_containing(
        &h,
        "the accesses around it look like one structure"
    ));
    // Where the structure starts and ends, behind its link (board `Global`).
    assert!(
        !field_drawn(&h, "start"),
        "the range is shown before it is asked"
    );
    range_fields(&mut h);
    assert!(field_drawn(&h, "start") && field_drawn(&h, "size"));
    assert!(label_containing(
        &h,
        "This field is at +0x0 and is 4 bytes."
    ));
    // What is measured is of the 4 bytes the title names: the read and the write at +0; the
    // range's four accesses on a line of their own, said to be the range's. The control: the
    // range's count is not given as the bytes' own.
    assert!(label_containing(&h, "4 bytes of this library's own memory"));
    assert!(label_containing(&h, "2 accesses: 2 of 4 bytes; first a "));
    assert!(label_containing(
        &h,
        "In the range around them, [0x10030, 0x10040): 4 accesses"
    ));
    assert!(!label_containing(&h, "4 accesses of 4 bytes"));
    // A single variable: a name and a type, no structure.
    click(&mut h, "A variable of its own");
    assert!(field_drawn(&h, "name") && !field_drawn(&h, "structure"));
    click(&mut h, "A field of a structure");
    type_into(&mut h, "structure", typed::GLOBAL);
    shot(&mut h, "global-field");
    let before = h.state().atlas.revision();
    button(&mut h, "Apply");
    assert!(!open(&h));
    // The recording asks each command of a fresh project, so the field a structure would hold is
    // left to atlas-app's test; the structure over the range is written.
    assert_eq!(before.0 + 1, h.state().atlas.revision().0);

    // The control: a structure name nothing records an answer to is refused, nothing written.
    let mut h = harness(state_set());
    name_it(&mut h, STATE);
    type_into(&mut h, "structure", "atlas_other");
    let before = h.state().atlas.revision();
    button(&mut h, "Apply");
    assert!(open(&h));
    assert_eq!(before, h.state().atlas.revision());
}

/// AC #5: an unexported datum named a single variable is written to annotations/. The control: a
/// range that does not hold the address is refused before anything is sent.
#[test]
fn an_unexported_datum_is_named_a_single_variable() {
    let mut h = harness(state_set());
    name_it(&mut h, STATE);
    // ATL-55.14: its source panel, in the evidence column's place.
    support::source_panel_round_trip(
        &mut h,
        &["change", "say how you know", "change: the source"],
        "source-global",
    );
    click(&mut h, "A variable of its own");
    type_into(&mut h, "name", typed::VARIABLE);
    assert!(
        support::plain::drawn(&h)
            .iter()
            .filter(|text| text.contains(typed::VARIABLE))
            .count()
            >= 2,
        "the pending global is in the field and C"
    );
    assert!(has(&h, atlas_ui::views::code::PREVIEW_HINT));
    // Control: without a recorded trial the typed name stays in its field alone.
    type_into(&mut h, "name", "atlas_untried_global");
    assert_eq!(
        support::input(&h, "name").value().as_deref(),
        Some("atlas_untried_global")
    );
    assert!(!support::plain::drawn(&h)
        .iter()
        .any(|text| text.contains("atlas_untried_global") && text != "atlas_untried_global"));
    type_into(&mut h, "name", typed::VARIABLE);
    let before = h.state().atlas.revision();
    button(&mut h, "Apply");
    assert!(!open(&h));
    assert_eq!(before.0 + 1, h.state().atlas.revision().0);

    let mut h = harness(state_set());
    name_it(&mut h, STATE);
    range_fields(&mut h);
    type_into(&mut h, "start", "0x20000");
    type_into(&mut h, "structure", typed::GLOBAL);
    let before = h.state().atlas.revision();
    button(&mut h, "Apply");
    assert!(label_containing(&h, "does not hold 0x10030"));
    assert_eq!(before, h.state().atlas.revision());
}

/// A variable covers the bytes its type's size gives, not the range the panel offers: typed
/// `uint8_t` over the 4-byte access, it is sent as one byte and refused, the refusal naming the
/// access no one-byte value holds, nothing changed. The control: the same name with no type, sent
/// over the panel's four bytes, is applied (`an_unexported_datum_is_named_a_single_variable`).
#[test]
fn a_variable_is_sized_by_its_type() {
    let mut h = harness(state_set());
    name_it(&mut h, STATE);
    click(&mut h, "A variable of its own");
    type_into(&mut h, "name", typed::VARIABLE);
    type_into(&mut h, "type", typed::VARIABLE_NARROW);
    let before = h.state().atlas.revision();
    button(&mut h, "Apply");
    assert!(open(&h), "refused: the panel stays");
    assert!(
        label_containing(&h, "the 4-byte read at 0x10030") && label_containing(&h, "is 1 byte"),
        "the refusal names the access a uint8_t cannot hold"
    );
    assert_eq!(before, h.state().atlas.revision());
}

/// An imported datum is a single variable only: it lies in another library. The control: a field
/// of a structure cannot be chosen for it.
#[test]
fn an_imported_datum_is_no_field_of_this_images_structure() {
    let mut h = harness(reads_external());
    name_it(&mut h, "gTinyExternal");
    assert!(label_containing(&h, "takes from another"));
    assert!(field_drawn(&h, "name"));
    // An object is named by its NID: no other answer to what it is.
    assert!(
        !has(&h, "A field of a structure"),
        "an import may be a field"
    );
    assert!(
        !field_drawn(&h, "structure"),
        "an import was laid as a field"
    );
}

/// ATL-40: a datum of the image's own is placed as an instance of a structure tiny's annotations/
/// has: the structure picked from the file's (its size and fields said), where it begins and how
/// many, and the variable's own name; one edit. The controls: no structure field is asked of an
/// instance, and a name nothing records an answer to is refused, nothing written.
#[test]
fn a_datum_is_placed_as_an_instance_of_an_existing_structure() {
    let mut h = harness(state_set());
    name_it(&mut h, STATE);
    click(&mut h, "One of several alike");
    assert!(has(&h, "TinyPair") && label_containing(&h, "16 bytes, 2 fields"));
    assert!(field_drawn(&h, "count") && field_drawn(&h, "name"));
    assert!(
        !field_drawn(&h, "structure"),
        "an instance's structure is picked, not typed"
    );
    type_into(&mut h, "name", typed::INSTANCE);
    shot(&mut h, "global-instance");
    let before = h.state().atlas.revision();
    button(&mut h, "Apply");
    assert!(!open(&h), "the panel closed");
    assert_eq!(before.0 + 1, h.state().atlas.revision().0, "one edit");

    // The control: a name nothing records an answer to is refused, the dialog kept.
    let mut h = harness(state_set());
    name_it(&mut h, STATE);
    click(&mut h, "One of several alike");
    type_into(&mut h, "name", "atlas_other");
    let before = h.state().atlas.revision();
    button(&mut h, "Apply");
    assert!(open(&h));
    assert_eq!(before, h.state().atlas.revision());
}

/// ATL-55.9 (board `Menus`): a global's Open it in Module state opens Module state on the range
/// it is part of, and Show every function that touches it says how many do. The control: an
/// object Module state lists nothing at offers it disabled, saying why.
#[test]
fn a_global_opens_module_state_on_what_it_is_part_of() {
    use atlas_ui::views::code::{EVERY_TOUCH, IN_MODULE_STATE};
    use atlas_ui::views::module_state::Item;
    let mut h = harness(state_set());
    right_click(&mut h, STATE);
    assert!(
        h.query_all_by_label_contains(EVERY_TOUCH).next().is_some(),
        "no {EVERY_TOUCH}"
    );
    button(&mut h, IN_MODULE_STATE);
    h.run_steps(3);
    assert_eq!(
        h.state().workspace,
        atlas_ui::workspace::Workspace::ModuleState
    );
    assert_eq!(
        h.state().module_state.item(),
        Some(&Item::Range(0x10030, 0x10040))
    );
    // Control: nothing Module state lists is at the exported object.
    let mut h = harness(bumps());
    right_click(&mut h, OBJECT);
    let why = h
        .query_all_by_role_and_label(Role::Button, IN_MODULE_STATE)
        .next()
        .expect("the item")
        .value();
    assert_eq!(
        why.as_deref(),
        Some("Module state lists nothing at this address"),
        "the item is not disabled with its reason"
    );
    button(&mut h, IN_MODULE_STATE);
    assert_ne!(
        h.state().workspace,
        atlas_ui::workspace::Workspace::ModuleState
    );
}

/// decision-19, board `Global`: an exported object's panel says what its library's header
/// declares of it, the `extern` line where its measured size is its type's (planted by the test:
/// tiny names no object), else why it stays out (as recorded).
#[test]
fn an_exported_object_says_what_the_header_declares_of_it() {
    use atlas_ui::views::global::{IN_THE_HEADER, NOT_IN_THE_HEADER};
    let mut h = harness(bumps());
    name_it(&mut h, OBJECT);
    assert!(
        label_containing(&h, NOT_IN_THE_HEADER),
        "control: as recorded"
    );
    let mut r = Fake::tiny().recording().clone();
    for (_, p) in r.code_views.globals.iter_mut() {
        if let Ok(o) = p.as_mut().map(|p| p.object.as_mut()) {
            if let Some(o) = o.filter(|o| o.nid == OBJECT) {
                o.header = Some(atlas_api::ObjectHeader::Declared {
                    line: "extern int32_t gTinyCounter; /* planted */".into(),
                });
            }
        }
    }
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    app.sel.function = Some(bumps());
    let mut h = harness_of(app);
    name_it(&mut h, OBJECT);
    assert!(label_containing(
        &h,
        &format!("{IN_THE_HEADER} extern int32_t gTinyCounter;")
    ));
    assert!(
        !label_containing(&h, "planted"),
        "the provenance stays in the header"
    );
}

/// The Measured line words the accesses to the bytes the panel names, by width, an access alone
/// in its width with its kind and instruction, and the first of them; over invented accesses of
/// the shape of two byte flags one 2-byte store sets. The controls: one access alone is said as
/// itself, and no access at all leaves the line to the range (`None`).
#[test]
fn the_measured_line_is_of_the_bytes_named() {
    use atlas_ui::views::global::measured_here;
    let a = |width: Option<u64>, access: &str, at: u64| atlas_api::Access {
        address: 0x2000,
        offset: 0,
        width,
        access: access.into(),
        function: "fn_100".into(),
        at,
        role: None,
    };
    let here = [
        a(Some(1), "read", 0x110),
        a(Some(1), "read", 0x120),
        a(Some(1), "write", 0x130),
        a(Some(2), "write", 0x140),
    ];
    assert_eq!(
        Some(
            "4 accesses: 3 of 1 byte, 1 write of 2 bytes at 0x140; first a read in fn_100 at 0x110"
        ),
        measured_here(&here).as_deref()
    );
    assert_eq!(
        Some("1 write of 2 bytes, in fn_100 at 0x140"),
        measured_here(&here[3..]).as_deref()
    );
    assert_eq!(None, measured_here(&[]));
}

/// A name a person gave the datum is taken away from Name… in one edit, its bytes unnamed again
/// (owner, 2026-10-15): the link drawn where a variable is named there (planted by the test, with
/// atlas-app's answer to it). The controls: no link where nothing is named, and as recorded,
/// where nothing is named the edit is refused and nothing changes.
#[test]
fn a_name_given_to_a_datum_is_taken_away_in_one_edit() {
    use atlas_ui::views::global::TAKE_THE_NAME_AWAY;
    let mut h = harness(state_set());
    name_it(&mut h, STATE);
    assert!(!has(&h, TAKE_THE_NAME_AWAY), "control: nothing is named");
    let mut r = Fake::tiny().recording().clone();
    for (t, p) in r.code_views.globals.iter_mut() {
        if t.function != state_set() {
            continue;
        }
        if let Ok(p) = p {
            p.variable = Some(atlas_api::Variable {
                name: typed::VARIABLE.into(),
                ty: None,
            });
        }
    }
    let taken = |e: &atlas_api::Edit| matches!(e, atlas_api::Edit::GlobalVariable { name, at: 0x10030, .. } if name.is_empty());
    assert!(
        r.commands.iter().any(|(e, a)| taken(e) && a.is_err()),
        "control: as recorded, nothing is named there"
    );
    for (e, a) in r.commands.iter_mut() {
        if taken(e) {
            *a = Ok("atlas_variable at 0x10030 named no more (planted by the test)".into());
        }
    }
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    app.sel.function = Some(state_set());
    let mut h = harness_of(app);
    name_it(&mut h, STATE);
    let before = h.state().atlas.revision();
    button(&mut h, TAKE_THE_NAME_AWAY);
    assert_eq!(before.0 + 1, h.state().atlas.revision().0, "one edit");
    assert!(!open(&h), "the panel closed");
}

/// A variable's type the decompiler is told nothing of is said under the type field before Apply
/// (owner, 2026-10-16), with what it can be instead; typing a pointer to a structure the image has
/// not offers to make it, and Make sends the variable and the structure in one edit (planted with
/// atlas-app's answer, support::pointer). The controls: a type the decompiler knows is said
/// nothing of, and Apply alone keeps a pointer to a structure not defined yet (an edit with no
/// structure, not recorded here: refused, nothing changed).
#[test]
fn an_unknown_type_is_said_and_a_pointer_s_structure_made_with_the_variable() {
    let mut app = AtlasUi::new(Box::new(Fake::new(support::pointer::recording())));
    app.sel.function = Some(state_set());
    let mut h = harness_of(app);
    name_it(&mut h, STATE);
    click(&mut h, "A variable of its own");
    type_into(&mut h, "name", typed::VARIABLE);
    type_into(&mut h, "type", typed::VARIABLE_UNTOLD);
    let warned = format!("The decompiler knows no type {}", typed::VARIABLE_UNTOLD);
    assert!(label_containing(&h, &warned), "said before Apply");
    assert!(
        label_containing(&h, "struct TinyHandle *"),
        "what it can be"
    );
    type_into(&mut h, "type", typed::VARIABLE_NARROW);
    assert!(
        !label_containing(&h, "The decompiler knows no type"),
        "control: known"
    );
    assert!(
        !label_containing(&h, atlas_ui::components::pointer_type::NEW),
        "control: 4 bytes are no pointer"
    );
    // The 8 bytes after it, a pointer's: a structure the image has not, the box with its name.
    button(&mut h, "Cancel");
    name_it(&mut h, support::pointer::WIDE);
    click(&mut h, "A variable of its own");
    type_into(&mut h, "name", typed::VARIABLE);
    assert!(
        label_containing(&h, "TinyPair *"),
        "the image's structures, as pointers"
    );
    type_into(&mut h, "type", &format!("{} *", typed::POINTEE));
    assert!(label_containing(
        &h,
        &format!("{} does not exist yet", typed::POINTEE)
    ));
    let before = h.state().atlas.revision();
    button(&mut h, "Apply");
    assert_eq!(
        before,
        h.state().atlas.revision(),
        "control: Apply alone makes nothing"
    );
    assert!(open(&h));
    button(&mut h, atlas_ui::components::pointer_type::MAKE_IT);
    assert_eq!(before.0 + 1, h.state().atlas.revision().0, "one edit");
    assert!(!open(&h), "the panel closed");
}

/// Name this field of X… (owner, 2026-10-16): the menu of a pointer read through at an offset
/// names a field of the structure it points to, its offset, width and source the code's, the name
/// the person's, in one edit (the item planted with atlas-app's answer to its edit,
/// support::pointer). The control: with no name nothing is sent.
#[test]
fn a_field_read_through_a_pointer_is_named_from_the_menu() {
    let mut app = AtlasUi::new(Box::new(Fake::new(support::pointer::recording())));
    app.sel.function = Some(state_set());
    let mut h = harness_of(app);
    right_click(&mut h, STATE);
    button(&mut h, &support::pointer::field_label());
    assert!(open(&h), "the panel is open");
    assert!(label_containing(
        &h,
        "+0x8, 8 bytes, as the code reads it through the pointer"
    ));
    let before = h.state().atlas.revision();
    button(&mut h, "Apply");
    assert_eq!(
        before,
        h.state().atlas.revision(),
        "control: no name, nothing sent"
    );
    type_into(&mut h, "name", typed::GLOBAL_FIELD);
    button(&mut h, "Apply");
    assert_eq!(before.0 + 1, h.state().atlas.revision().0, "one edit");
    assert!(!open(&h), "the panel closed");
}

/// ATL-92: pointer evidence arrives through atlas-api over atlas-fake. Removing it restores
/// the in-place control's range proposal; the UI has no instruction reader of its own.
#[test]
fn a_loaded_pointer_shows_its_offsets_and_instruction_sites() {
    loaded_pointer(false);
}

#[test]
fn an_exported_pointer_offers_take_with_its_evidence() {
    loaded_pointer(true);
}

fn loaded_pointer(exported: bool) {
    // Only accessibility labels and fields are checked here, so no renderer is needed.
    let build = |fake| {
        let mut app = AtlasUi::new(Box::new(fake));
        app.sel.function = Some(state_set());
        let mut h = Harness::builder()
            .with_size(support::SIZE)
            .build_ui_state(|ui, app: &mut AtlasUi| app.ui(ui), app);
        h.run_steps(2);
        h
    };
    let mut recording = Fake::tiny().recording().clone();
    let (_, proposal) = recording
        .code_views
        .globals
        .iter_mut()
        .find(|(t, p)| t.function == state_set() && p.as_ref().is_ok_and(|p| p.address == 0x10030))
        .unwrap();
    let p = proposal.as_mut().unwrap();
    if exported {
        p.object = Some(atlas_api::DataObject {
            nid: "synthetic-object".into(),
            imported: false,
            imported_from: None,
            size: Some(8),
            name: STATE.into(),
            ty: None,
            person: false,
            from: "synthetic export".into(),
            reading_at: p.address,
            header: None,
        });
    }
    p.start = p.address;
    p.size = 8;
    p.width = Some(8);
    p.offset = 0;
    p.candidate = None;
    p.pointer = vec![atlas_api::GlobalPointerAccess {
        loaded_at: 0x2000,
        function: 0x2000,
        at: 0x2007,
        offset: 0x18,
        width: 4,
        kind: atlas_api::TouchKind::Read,
    }];
    let mut take = support::pointer::variable_edit(
        Some("struct ObservedState *"),
        Some(atlas_api::NewStructure {
            name: "ObservedState".into(),
            size: None,
            observed: true,
        }),
    );
    if let atlas_api::Edit::GlobalVariable { size, source, .. } = &mut take {
        *size = 8;
        *source = p.source.as_ref().unwrap().pick.clone();
    }
    if exported {
        let atlas_api::Edit::GlobalVariable {
            function,
            name,
            ty,
            source,
            structure,
            ..
        } = take
        else {
            unreachable!()
        };
        take = atlas_api::Edit::Object {
            function,
            nid: "synthetic-object".into(),
            library: None,
            name,
            ty,
            source,
            structure,
        };
    }
    recording
        .commands
        .push((take, Ok("observed pointer taken (synthetic)".into())));
    let control = recording.clone();
    let mut h = build(Fake::new(recording));

    name_it(&mut h, STATE);
    assert!(label_containing(&h, "A pointer to a structure"));
    assert!(label_containing(
        &h,
        "+0x18, 4 bytes: read at 0x2007 in fn_2000"
    ));
    assert!(label_containing(&h, "after the load at 0x2000"));
    assert!(!label_containing(
        &h,
        "the accesses around it look like one structure"
    ));
    assert!(field_drawn(&h, "type"));
    type_into(&mut h, "name", typed::VARIABLE);
    type_into(&mut h, "type", "struct ObservedState *");
    let before = h.state().atlas.revision();
    button(&mut h, "Take pointer proposal");
    assert_eq!(before.0 + 1, h.state().atlas.revision().0);
    assert!(!open(&h));
    let table = h
        .state()
        .atlas
        .image_structure(
            h.state().atlas.revision(),
            &atlas_api::StructureAt {
                function: state_set(),
                name: "ObservedState".into(),
            },
        )
        .unwrap();
    assert!(table.size_unknown);
    assert!(table
        .rows
        .iter()
        .any(|r| r.offset == 0x18 && r.size == 4 && r.name.as_deref() == Some("field_0x18")));
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(3);
    assert!(h
        .state()
        .atlas
        .image_structure(h.state().atlas.revision(), &table.at)
        .is_err());
    for (offset, why) in [(0x1a, "overlapping accesses"), (-8, "a negative offset")] {
        let mut r = control.clone();
        let p = r
            .code_views
            .globals
            .iter_mut()
            .find_map(|(_, p)| {
                p.as_mut()
                    .ok()
                    .filter(|p| p.address == 0x10030 && !p.pointer.is_empty())
            })
            .unwrap();
        let mut extra = p.pointer[0].clone();
        extra.offset = offset;
        p.pointer.push(extra);
        let mut h = build(Fake::new(r));
        name_it(&mut h, STATE);
        type_into(&mut h, "type", "struct ObservedState *");
        assert!(label_containing(&h, why));
        assert!(!label_containing(&h, "Take pointer proposal"));
        assert!(field_drawn(&h, "type"), "manual typing remains");
        assert!(label_containing(&h, "after the load at 0x2000"));
    }
    // Control: the unmodified recording describes an object accessed in place.

    let mut h = build(Fake::tiny());
    name_it(&mut h, STATE);
    assert!(!label_containing(&h, "A pointer to a structure"));
    assert!(label_containing(
        &h,
        "the accesses around it look like one structure"
    ));
}
