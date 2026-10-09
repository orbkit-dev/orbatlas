//! ATL-2.9 over atlas-fake's spike recording, by accessibility label: Code I read takes its
//! address from the line selected in the code view (the shared selection), and SEE ALSO and
//! ready are edited from their step cards (ATL-55.4). Every check is paired with a control.

mod support;

use atlas_api::{FunctionId, View};
use atlas_ui::components::TAKE_LINE;
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_dock::{DockState, NodeIndex};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use support::{fake, harness_sized, has, shot};

fn rename() -> FunctionId {
    FunctionId {
        library: "libkernel".into(),
        function: "52NcYU9+lEo".into(),
    }
}

/// The steps beside the code view, sceKernelRename chosen.
fn harness() -> Harness<'static, AtlasUi> {
    let mut app = AtlasUi::new(Box::new(fake()));
    let mut dock = DockState::new(vec![Tab::Steps]);
    dock.main_surface_mut()
        .split_right(NodeIndex::root(), 0.5, vec![Tab::Code]);
    app.dock = dock;
    app.sel.function = Some(rename());
    harness_sized(app, (1600.0, 2000.0))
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

/// The doc step's source form open on Code I read.
fn doc_reading(h: &mut Harness<'_, AtlasUi>) {
    click(h, "step description");
    // ATL-55.4: a text typed into the card asks its source; change opens the form.
    h.get_by_role_and_label(Role::TextInput, "text").click();
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, "text")
        .type_text(atlas_fake::typed::DOC);
    h.run_steps(3);
    button(h, "change");
    button(h, "Code I read");
}

/// Whether the button taking the code view's line is there, and enabled.
fn take_enabled(h: &Harness<'_, AtlasUi>) -> bool {
    h.get_by_role_and_label(Role::Button, TAKE_LINE)
        .accesskit_node()
        .is_disabled()
        .eq(&false)
}

fn address(h: &Harness<'_, AtlasUi>) -> Option<String> {
    h.get_by_role_and_label(Role::TextInput, "address").value()
}

/// A line of the listing that has an address, and the text of its address span.
fn listed_line(h: &Harness<'_, AtlasUi>) -> (u64, String) {
    let app = h.state();
    let l = app
        .atlas
        .listing(app.atlas.revision(), &rename())
        .expect("the listing");
    l.lines
        .iter()
        .find_map(|x| Some((x.address?, x.line.tokens.first()?.text.clone())))
        .expect("a line with an address")
}

#[test]
fn code_i_read_takes_the_address_of_the_line_selected_in_the_listing() {
    let mut h = harness();
    doc_reading(&mut h);
    // Control first: nothing is selected in the code view, so the button is disabled, and says so.
    assert!(
        !take_enabled(&h),
        "the button is enabled with no line selected"
    );
    assert!(has(&h, "no line is selected in the code view"));
    click(&mut h, "Assembly");
    assert_eq!(h.state().code.view, View::Listing);
    let (at, span) = listed_line(&h);
    click(&mut h, &span);
    assert_eq!(
        h.state().sel.line.as_ref().and_then(|l| l.address),
        Some(at)
    );
    assert!(
        take_enabled(&h),
        "a line of the listing leaves the button disabled"
    );
    button(&mut h, TAKE_LINE);
    assert_eq!(address(&h), Some(format!("{at:#x}")));
    shot(&mut h, "source-take-line");
}

#[test]
fn control_a_line_of_the_c_carries_no_address_to_take() {
    let mut h = harness();
    doc_reading(&mut h);
    // A local of the C selected: its line is selected, and carries no address.
    let c = {
        let app = h.state();
        app.atlas
            .function_c(app.atlas.revision(), &rename())
            .expect("the C")
    };
    let local = c
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find(|t| t.subject.is_some() && !t.text.trim().is_empty())
        .map(|t| t.text.clone())
        .expect("a token of the C about something");
    h.query_all_by_label(&local)
        .last()
        .expect("the token drawn")
        .click();
    h.run_steps(3);
    let line = h.state().sel.line.clone().expect("a line selected");
    assert_eq!((line.view, line.address), (View::C, None));
    assert!(!take_enabled(&h), "a line of the C enables the button");
    assert!(has(
        &h,
        "a line of the C carries no address: select it in the listing"
    ));
    let before = address(&h);
    button(&mut h, TAKE_LINE);
    assert_eq!(address(&h), before, "a disabled button changed the address");
}

#[test]
fn see_also_is_added_and_removed_in_its_step() {
    let mut h = harness();
    click(&mut h, "step see also");
    let page = {
        let app = h.state();
        let at = atlas_api::StepAt {
            function: rename(),
            step: 7,
        };
        let fill = app
            .atlas
            .fill_in(app.atlas.revision(), &at)
            .expect("the step");
        fill.see_also.expect("the see also step").proposed[0].clone()
    };
    let before = revision(&h);
    // ATL-55.4: the first page proposed is the card's proposal.
    button(&mut h, &format!("Accept {page}"));
    assert_eq!(revision(&h), before + 1, "the page was not added");
    assert_eq!(
        support::confirmed(&h),
        Some(format!("{page} added under SEE ALSO"))
    );
    // The card moves on; the step's own material lists the page.
    click(&mut h, "step see also");
    assert!(has_button(&h, &format!("Remove {page}")));
    shot(&mut h, "see-also");
    button(&mut h, &format!("Remove {page}"));
    assert_eq!(revision(&h), before + 2, "the page was not removed");
    assert!(!has_button(&h, &format!("Remove {page}")));
    // Control: a page serve refuses is refused in the card, and nothing changes.
    click(&mut h, "step see also");
    h.get_by_role_and_label(Role::TextInput, "page").click();
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.get_by_role_and_label(Role::TextInput, "page")
        .type_text(atlas_fake::typed::SEE_ALSO);
    h.run_steps(2);
    button(&mut h, "Add the page");
    assert_eq!(revision(&h), before + 2);
    // ATL-55.3: in place, in plain words, the check's code taken off.
    assert!(h
        .query_all_by_label_contains("is neither a function the headers declare")
        .next()
        .is_some());
    assert!(h
        .query_all_by_label_contains("bad-see-also")
        .next()
        .is_none());
}

#[test]
fn ready_is_a_judgement_marked_from_its_step() {
    let mut h = harness();
    click(&mut h, "step ready");
    let before = revision(&h);
    button(&mut h, "Mark ready");
    assert_eq!(revision(&h), before + 1, "ready was not set");
    assert_eq!(support::confirmed(&h).as_deref(), Some("Marked ready"));
    shot(&mut h, "ready");
    // Control: undone, the card offers it again.
    button(&mut h, atlas_ui::blocks::confirmation::UNDO);
    assert_eq!(revision(&h), before + 2);
    click(&mut h, "step ready");
    assert!(has_button(&h, "Mark ready"));
}
