//! ATL-2.9 over atlas-fake's recording of tiny.c, by accessibility label: Code I read takes its
//! address from the line selected in the code view (the shared selection), and SEE ALSO and
//! ready are edited from their step cards (ATL-55.4). Every check is paired with a control.

mod support;

/// The description's own text, typed on the manual page (ATL-55.8).
const DOC_OWN: &str = "DESCRIPTION or write your own";

use atlas_api::{FunctionId, View};
use atlas_ui::blocks::source_panel::option_label;
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use support::{fake, harness_sized, shot};

/// tiny's sceTinyTakesPath: named, its FreeBSD page matched, its description to do.
fn takes_path() -> FunctionId {
    named("sceTinyTakesPath")
}

/// The function of tiny's recording named `name`.
fn named(name: &str) -> FunctionId {
    fake()
        .recording()
        .functions
        .iter()
        .find(|(_, n)| n == name)
        .map(|(f, _)| f.clone())
        .unwrap_or_else(|| panic!("tiny has no {name}"))
}

/// The steps beside the code view, sceTinyTakesPath chosen.
fn harness() -> Harness<'static, AtlasUi> {
    harness_on(takes_path())
}

/// The steps beside the code view, `f` chosen.
fn harness_on(f: FunctionId) -> Harness<'static, AtlasUi> {
    let mut app = AtlasUi::new(Box::new(fake()));
    app.show_tab(Tab::Code);
    app.show_tab(Tab::Steps);
    app.sel.function = Some(f);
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
    // ATL-55.8: the description's own text is typed on the manual page, the material.
    h.state_mut().show_tab(atlas_ui::Tab::Manual);
    h.run_steps(3);
    // ATL-55.4: a text typed into the card asks its source; change opens the form.
    h.get_by_role_and_label(Role::TextInput, DOC_OWN).click();
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, DOC_OWN)
        .type_text(atlas_fake::typed::DOC);
    h.run_steps(3);
    button(h, "change");
    // ATL-55.14: the source panel in the evidence column, the reading's card chosen.
    h.get_by_role_and_label(Role::RadioButton, &option_label(READING))
        .click();
    h.run_steps(3);
    // A reading already on the function is picked first; a new one is another address.
    h.get_by_role_and_label(Role::RadioButton, atlas_ui::words::another_of("reading"))
        .click();
    h.run_steps(3);
    // The code back as the material, the panel staying open beside it.
    h.state_mut().show_tab(atlas_ui::Tab::Code);
    h.run_steps(3);
}

/// The reading's card, as the source panel titles it.
const READING: &str = "The line selected in the code";

/// Whether the reading's card says the line selected in the code is `words`.
fn line_said(h: &Harness<'_, AtlasUi>, words: &str) -> bool {
    support::has_in(h, support::panel(h), words)
}

fn address(h: &Harness<'_, AtlasUi>) -> Option<String> {
    h.get_by_role_and_label(Role::TextInput, "address").value()
}

/// A line of the listing that has an address, and the text of its address span.
fn listed_line(h: &Harness<'_, AtlasUi>) -> (u64, String) {
    let app = h.state();
    let l = app
        .atlas
        .listing(app.atlas.revision(), &takes_path())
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
    // Control first: nothing is selected in the code view, so the reading's card says so and the
    // address is the function's entry, as the form offers it.
    assert!(line_said(&h, atlas_ui::words::NO_LINE));
    let entry = address(&h);
    click(&mut h, "Assembly");
    assert_eq!(h.state().code.view, View::Listing);
    let (at, span) = listed_line(&h);
    click(&mut h, span.trim());
    assert_eq!(
        h.state().sel.line.as_ref().and_then(|l| l.address),
        Some(at)
    );
    // ATL-55.14: the card is the line selected in the code; its address follows the selection.
    h.run_steps(2);
    assert_ne!(address(&h), entry);
    assert_eq!(address(&h), Some(format!("{at:#x}")));
    assert!(!line_said(&h, atlas_ui::words::NO_LINE));
    shot(&mut h, "source-take-line");
}

/// ATL-55.7: a line of the C carries the address of the first instruction it prints, which Code
/// I read takes; the control: a line that prints none (a declaration) carries none, and the
/// reading's card says so, its address left as it was.
#[test]
fn a_line_of_the_c_carries_its_first_address_and_a_declaration_none() {
    // tiny's sceTinyErrnoWrapper: a reading already on it, and both kinds of line in its C.
    let errno = named("sceTinyErrnoWrapper");
    let c = {
        let h = harness_on(errno.clone());
        let app = h.state();
        app.atlas
            .function_c(app.atlas.revision(), &errno)
            .expect("the C")
    };
    // A token about something on a line of the kind asked, where its text is first drawn.
    let pick = |printing: bool| {
        let first_line = |text: &str| {
            c.lines
                .iter()
                .position(|l| l.tokens.iter().any(|t| t.text.trim() == text))
        };
        c.lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.addresses.is_empty() != printing)
            .flat_map(|(i, l)| l.tokens.iter().map(move |t| (i, l, t)))
            .find(|(i, _, t)| {
                t.subject.is_some()
                    && !t.text.trim().is_empty()
                    && first_line(t.text.trim()) == Some(*i)
            })
            .map(|(_, l, t)| (l.addresses.first().copied(), t.text.trim().to_string()))
            .expect("a token of such a line")
    };
    let (first, token) = pick(true);
    let first = first.expect("an address");
    let mut h = harness_on(errno.clone());
    doc_reading(&mut h);
    h.query_all_by_label(token.trim())
        .next()
        .expect("the token drawn")
        .click();
    h.run_steps(3);
    let line = h.state().sel.line.clone().expect("a line selected");
    assert_eq!((line.view, line.address), (View::C, Some(first)));
    assert_eq!(address(&h), Some(format!("{first:#x}")));

    // The control: a declaration prints no instruction.
    let (none, token) = pick(false);
    assert_eq!(none, None);
    let mut h = harness_on(errno.clone());
    doc_reading(&mut h);
    let before = address(&h);
    h.query_all_by_label(token.trim())
        .next()
        .expect("the token drawn")
        .click();
    h.run_steps(3);
    let line = h.state().sel.line.clone().expect("a line selected");
    assert_eq!((line.view, line.address), (View::C, None));
    assert!(line_said(&h, atlas_ui::words::NO_INSTRUCTION));
    assert_eq!(address(&h), before, "a declaration changed the address");
}

#[test]
fn see_also_is_added_and_removed_in_its_step() {
    let mut h = harness();
    click(&mut h, "step see also");
    let page = {
        let app = h.state();
        let step = app
            .atlas
            .steps(app.atlas.revision(), &takes_path())
            .expect("the steps")
            .steps
            .iter()
            .position(|s| s.kind == "see_also")
            .expect("a see also step");
        let at = atlas_api::StepAt {
            function: takes_path(),
            step,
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
    // The card moves on; the manual page lists the page under SEE ALSO, ticked (ATL-55.8).
    click(&mut h, "step see also");
    let tick = format!("pull SEE ALSO {page}");
    let listed = |h: &Harness<'_, AtlasUi>| {
        h.query_all_by_role_and_label(Role::CheckBox, &tick)
            .next()
            .is_some_and(|n| n.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True))
    };
    assert!(listed(&h));
    shot(&mut h, "see-also");
    h.get_by_role_and_label(Role::CheckBox, &tick).click();
    h.run_steps(3);
    assert_eq!(revision(&h), before + 2, "the page was not removed");
    assert!(!listed(&h));
    // Control: a page serve refuses is refused in the card, and nothing changes.
    click(&mut h, "step see also");
    let field = "SEE ALSO add a page page";
    h.get_by_role_and_label(Role::TextInput, field).click();
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.get_by_role_and_label(Role::TextInput, field)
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

/// ATL-55.14: where no FreeBSD page matches (board `Errors`), the page pointed at asks its source
/// in the source panel, in the evidence column's place of FreeBSD's; Cancel brings FreeBSD's
/// ways on back.
#[test]
fn a_page_pointed_at_asks_its_source_in_the_source_panel() {
    let mut app = AtlasUi::new(Box::new(fake()));
    // tiny's sceTinyTakesMode: no FreeBSD page is matched to it, and a source is already on it.
    app.sel.function = Some(named("sceTinyTakesMode"));
    app.show_tab(Tab::Freebsd);
    let mut h = harness_sized(app, (1600.0, 2000.0));
    h.run_steps(3);
    support::source_panel_round_trip(&mut h, &["change the page's source"], "source-page");
    assert!(support::has(
        &h,
        "No page describes a function that takes these arguments and is reached this way."
    ));
}
