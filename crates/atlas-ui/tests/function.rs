//! ATL-2.3: the function view over atlas-fake, by accessibility label: the functions list (its
//! groups, a set, a search, names kept whole), the declaration with its sources, the steps with
//! Fill in and Evidence, the one source form, the arity choice and FreeBSD's sections carried by
//! paragraph. Every check is paired with a control.

mod support;

use atlas_api::{FieldOf, FormFor, FunctionId, Revision};
use atlas_fake::typed;
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_dock::{DockState, NodeIndex};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{fake, harness_sized, has, shot};

/// Tall enough that the function view is drawn whole.
const TALL: (f32, f32) = (1440.0, 2200.0);

fn harness_of(app: AtlasUi) -> Harness<'static, AtlasUi> {
    harness_sized(app, TALL)
}

/// A row of the functions list, drawn.
fn listed(h: &Harness<'_, AtlasUi>, name: &str) -> bool {
    h.query_all_by_role_and_label(Role::Button, name)
        .next()
        .is_some()
}

fn rename() -> FunctionId {
    FunctionId {
        library: "libkernel".into(),
        function: "52NcYU9+lEo".into(),
    }
}

/// The functions list, the function view and the evidence side by side, sceKernelRename chosen.
fn app() -> AtlasUi {
    let mut app = AtlasUi::new(Box::new(fake()));
    let mut dock = DockState::new(vec![Tab::Steps]);
    let tree = dock.main_surface_mut();
    let [steps, _] = tree.split_left(NodeIndex::root(), 0.26, vec![Tab::Functions]);
    tree.split_right(steps, 0.62, vec![Tab::Evidence]);
    app.dock = dock;
    app.sel.function = Some(rename());
    app
}

fn harness() -> Harness<'static, AtlasUi> {
    harness_of(app())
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

fn type_into(h: &mut Harness<'_, AtlasUi>, field: &str, text: &str) {
    h.get_by_role_and_label(Role::TextInput, field).click();
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, field)
        .type_text(text);
    h.run_steps(3);
}

fn rows(h: &Harness<'_, AtlasUi>) -> usize {
    let app = h.state();
    let lib = &app.sel.function.as_ref().expect("a function").library;
    let q = app.functions.query(lib);
    match app.atlas.function_list(app.atlas.revision(), &q) {
        Ok(l) => l.groups.iter().map(|g| g.rows.len()).sum(),
        Err(_) => 0,
    }
}

/// The step `label` chosen, its Fill in shown.
fn step(h: &mut Harness<'_, AtlasUi>, label: &str) {
    click(h, &format!("step {label}"));
    button(h, "Fill in");
}

#[test]
fn the_list_shows_the_library_in_groups_and_a_group_folds() {
    let mut h = harness();
    assert!(
        listed(&h, "sceKernelRename"),
        "the list lacks sceKernelRename"
    );
    let exhausted = {
        let app = h.state();
        let l = app
            .atlas
            .function_list(app.atlas.revision(), &app.functions.query("libkernel"))
            .expect("the list");
        let (i, g) = l
            .groups
            .iter()
            .enumerate()
            .find(|(_, g)| g.group == "exhausted")
            .expect("an exhausted group");
        format!(
            "▾ {} {} {}",
            i + 1,
            atlas_ui::words::group(&g.group),
            g.rows.len()
        )
    };
    shot(&mut h, "functions-list");
    click(&mut h, &exhausted);
    // Control: the row is gone with its group folded, and back when it opens.
    assert!(
        !listed(&h, "sceKernelRename"),
        "a folded group shows its rows"
    );
    let folded = exhausted.replacen('▾', "▸", 1);
    click(&mut h, &folded);
    assert!(listed(&h, "sceKernelRename"));
}

#[test]
fn a_set_narrows_the_list_and_a_search_finds_by_name() {
    let mut h = harness();
    let all = rows(&h);
    h.get_by_role_and_label(Role::ComboBox, "set").click();
    h.run_steps(2);
    click(&mut h, "orbsdk");
    let set = rows(&h);
    assert!(
        set > 0 && set < all,
        "the set did not narrow the list: {set} of {all}"
    );
    assert!(has(&h, "set orbsdk · 23 here") || set != 23);
    // Control: the set taken away shows every function again.
    h.get_by_role_and_label(Role::ComboBox, "set").click();
    h.run_steps(2);
    click(&mut h, "none");
    assert_eq!(rows(&h), all);

    type_into(&mut h, "search", "Rename");
    let found = rows(&h);
    assert!(found > 0 && found < all, "the search found {found}");
    assert!(listed(&h, "sceKernelRename"));
    // Control: a function the search does not name is not drawn.
    assert!(
        !listed(&h, "sceKernelMunmap"),
        "the search left sceKernelMunmap"
    );
}

#[test]
fn a_long_name_is_kept_whole() {
    let h = harness();
    let longest = {
        let app = h.state();
        let q = app.functions.query("libkernel");
        let l = app
            .atlas
            .function_list(app.atlas.revision(), &q)
            .expect("the list");
        // The longest name of an open group near the top, so it is drawn.
        l.groups
            .iter()
            .take(3)
            .flat_map(|g| g.rows.iter())
            .map(|r| r.name.clone())
            .max_by_key(|n| n.len())
            .expect("a row")
    };
    let width = |h: &Harness<'_, AtlasUi>| h.get_by_label(&longest).rect().width();
    let needed = h.ctx.fonts_mut(|f| {
        f.layout_no_wrap(
            longest.clone(),
            egui::FontId::proportional(12.0),
            egui::Color32::WHITE,
        )
        .size()
        .x
    });
    assert!(
        width(&h) >= needed,
        "{longest:?} is drawn {} wide, its text needs {needed}",
        width(&h)
    );
    // Control: a list that truncates names draws it narrower than its text.
    let mut app = app();
    app.functions.names_whole = false;
    let h = harness_of(app);
    assert!(
        width(&h) < needed,
        "a truncated name is as wide as its text"
    );
}

#[test]
fn the_declaration_marks_each_part_and_shows_its_sources_as_chips() {
    let mut h = harness();
    assert!(has(&h, "sceKernelRename"));
    let d = {
        let app = h.state();
        app.atlas
            .declaration(app.atlas.revision(), &rename())
            .expect("a declaration")
    };
    assert!(
        d.parts.iter().any(|p| p.mark.is_some()),
        "no part is marked"
    );
    for c in &d.sources {
        assert!(has(&h, &c.label), "the chip {:?} is not drawn", c.label);
    }
    let header = d.header.join("\n");
    // Control: the header block is shown only once asked for.
    assert!(!has(&h, &header));
    button(&mut h, "Header");
    assert!(has(&h, &header), "Header shows no header block");
    shot(&mut h, "declaration");
}

#[test]
fn each_step_has_its_fill_in_and_its_evidence_and_only_its_own() {
    let mut h = harness();
    step(&mut h, "argument count");
    assert!(has(&h, "2 to 3"), "the arity step's form is not drawn");
    button(&mut h, "Evidence for it");
    assert!(has(&h, "Findings") && has(&h, "Callers"));
    shot(&mut h, "step-evidence");
    // Control: the name step's evidence names no callers.
    click(&mut h, "step name");
    button(&mut h, "Evidence for it");
    assert!(has(&h, "FreeBSD's page"));
    assert!(!has(&h, "Callers"), "the name step shows the callers");
}

#[test]
fn the_source_form_offers_what_it_knows_and_says_what_it_cites() {
    let mut h = harness();
    step(&mut h, "description");
    button(&mut h, "change doc");
    assert!(has(&h, "How do you know?"));
    // The source already on the function is reused first, and what it cites is checked.
    assert!(
        h.query_all_by_label("✓ cites FreeBSD 11 syscalls.master:270")
            .next()
            .is_some(),
        "the reused source is not checked"
    );
    shot(&mut h, "source-form");
    click(&mut h, "Code I read");
    assert!(has(&h, "libkernel.sprx · 11.00 (this function's)"));
    assert!(has(&h, "✓ cites reading libkernel.sprx 0x162e0"));
    // Control: an address that is none is refused beside the field, in words.
    type_into(&mut h, "address", "zz");
    assert!(
        has(&h, "× \"zz\" is not an address: 0x followed by hex digits"),
        "the refusal is not beside the address"
    );
    assert!(!has(&h, "✓ cites reading libkernel.sprx 0x162e0"));
}

#[test]
fn it_also_backs_another_part_and_the_check_says_so() {
    let mut h = harness();
    step(&mut h, "description");
    button(&mut h, "change doc");
    let before =
        "doc: freebsd 5ed7eb0d97ba4436218e810f61bd059acba984c2 sys/kern/syscalls.master:270";
    assert!(has(&h, before));
    h.get_by_role_and_label(Role::CheckBox, "returns").click();
    h.run_steps(3);
    assert!(
        has(&h, "doc and returns: freebsd 5ed7eb0d97ba4436218e810f61bd059acba984c2 sys/kern/syscalls.master:270"),
        "the check does not cite returns too"
    );
    // Control: unticked, it backs the doc alone again.
    h.get_by_role_and_label(Role::CheckBox, "returns").click();
    h.run_steps(3);
    assert!(has(&h, before));
}

#[test]
fn a_doc_is_set_with_its_source_in_one_edit_and_a_refusal_stays_beside() {
    let mut h = harness();
    step(&mut h, "description");
    button(&mut h, "change doc");
    type_into(&mut h, "What does it do?", typed::DOC);
    let rev = h.state().atlas.revision();
    button(&mut h, "Set the doc of sceKernelRename");
    assert_eq!(h.state().atlas.revision(), Revision(rev.0 + 1));
    assert_eq!(
        support::confirmed(&h).as_deref(),
        Some("Description written")
    );
    assert!(has(&h, typed::DOC), "the doc set is not shown");
    // Control: with an address that is none, nothing is set and the refusal stays.
    let mut h = harness();
    step(&mut h, "description");
    button(&mut h, "change doc");
    type_into(&mut h, "What does it do?", typed::DOC);
    click(&mut h, "Code I read");
    type_into(&mut h, "address", "zz");
    let rev = h.state().atlas.revision();
    button(&mut h, "Set the doc of sceKernelRename");
    assert_eq!(h.state().atlas.revision(), rev, "a refused doc was set");
    assert!(
        h.state().function.editing.is_some(),
        "the form closed on a refusal"
    );
    assert!(has(
        &h,
        "× \"zz\" is not an address: 0x followed by hex digits"
    ));
}

#[test]
fn the_arity_is_chosen_within_the_measured_bounds() {
    let mut h = harness();
    step(&mut h, "argument count");
    assert!(has(&h, "2 = the least the code shows · chosen"));
    // Control: no value outside the bounds is offered.
    assert!(!has(&h, "4") && !has(&h, "1"));
    click(&mut h, "3 = the most the code allows");
    let rev = h.state().atlas.revision();
    button(&mut h, "Set the argument count to 3");
    assert_eq!(h.state().atlas.revision(), Revision(rev.0 + 1));
    assert!(
        has(&h, "3 = the most the code allows · chosen"),
        "the arity chosen is not shown"
    );
    shot(&mut h, "arity");
}

#[test]
fn freebsd_s_sections_are_carried_by_paragraph_and_a_refusal_sits_beside_one() {
    let mut h = harness();
    step(&mut h, "description");
    let lacking = "¶5 DESCRIPTION names fromfd, tofd";
    h.get_by_role_and_label(Role::CheckBox, lacking).click();
    h.run_steps(3);
    let rev = h.state().atlas.revision();
    let why = h
        .state()
        .function
        .carry_refused
        .get("DESCRIPTION/0d240f8b")
        .cloned()
        .expect("the paragraph's refusal kept beside it");
    // ATL-55.3: in plain words, the check's code taken off, beside its paragraph.
    assert!(!why.starts_with("carry-unknown-parameter"), "{why}");
    assert!(has(&h, &why));
    let refusal = h.get_by_label(&why).rect();
    let paragraph = h.get_by_role_and_label(Role::CheckBox, lacking).rect();
    assert!(
        refusal.top() >= paragraph.bottom() && refusal.top() - paragraph.bottom() < 40.0,
        "the refusal is not beside its paragraph"
    );
    shot(&mut h, "carry");
    // Control: a paragraph chosen by default is unticked, and the section is carried with it.
    h.get_by_role_and_label(Role::CheckBox, "¶1 DESCRIPTION default")
        .click();
    h.run_steps(3);
    assert_eq!(h.state().atlas.revision(), Revision(rev.0 + 1));
    assert!(has(&h, "pulled ✓"));
}

#[test]
fn every_part_asks_its_source_through_the_one_form() {
    let mut h = harness();
    let parts = [
        ("argument 1", "change name"),
        ("errors", "change + error"),
        ("returns", "change returns"),
    ];
    for (label, change) in parts {
        step(&mut h, label);
        button(&mut h, change);
        assert!(has(&h, "How do you know?"), "{label} asks no source");
        let of = h
            .state()
            .function
            .editing
            .as_ref()
            .and_then(|e| e.form.as_ref())
            .map(|f| f.of.clone());
        assert!(matches!(of, Some(FormFor::Part { .. })), "{label}: {of:?}");
        button(&mut h, "Cancel");
    }
    // Control: the name takes no source, so it draws no form.
    step(&mut h, "name");
    button(&mut h, "change name");
    assert_eq!(
        h.state().function.editing.as_ref().map(|e| e.of.clone()),
        Some(FieldOf::Name)
    );
    assert!(!has(&h, "How do you know?"), "the name asks a source");
}

#[test]
fn the_step_commands_are_in_the_menus_and_move_the_step() {
    let mut h = harness();
    button(&mut h, "Go");
    button(&mut h, "Next step");
    // The doc step is current; the next is errors.
    assert_eq!(h.state().sel.step, Some(6));
    button(&mut h, "View");
    button(&mut h, "Evidence for the step");
    assert_eq!(
        h.state().function.tab,
        atlas_ui::views::function::StepTab::Evidence
    );
    assert!(has(
        &h,
        "Only what bears on this step: the rest opens with the step it bears on."
    ));
    // Control: Previous step goes back to the doc, where Next came from.
    button(&mut h, "Go");
    button(&mut h, "Previous step");
    assert_eq!(h.state().sel.step, Some(5));
}

/// ATL-54 AC6: under the declaration as the names entry writes it, the declaration the header
/// carries, the generator's own, marked `≠` with why where it differs: tiny's sceTinyTakesMode
/// waits for exact arity, so its header claims nothing of its arguments, in C and in C++. The
/// control, sceTinyTakesPath, whose header carries its list: `=` and no reason.
#[test]
fn the_declaration_the_header_carries_is_shown_and_marked_where_it_differs() {
    let of = |name: &str| {
        let fake = atlas_fake::Fake::tiny();
        let f = fake
            .recording()
            .functions
            .iter()
            .find(|(_, n)| n == name)
            .map(|(f, _)| f.clone())
            .unwrap_or_else(|| panic!("tiny has no {name}"));
        let mut app = AtlasUi::new(Box::new(fake));
        app.dock = DockState::new(vec![Tab::Steps]);
        app.sel.function = Some(f);
        let mut h = harness_of(app);
        h.run_steps(4);
        h
    };
    let h = of("sceTinyTakesMode");
    assert!(
        has(
            &h,
            "≠ header: int32_t sceTinyTakesMode(); in C, int32_t sceTinyTakesMode(...); in C++"
        ),
        "the header's declaration, marked"
    );
    let why = atlas_ui::words::plain(
        "the header claims nothing of its arguments: waiting for exact arity: no integer \
         ceiling; no float ceiling; no stack ceiling",
    );
    assert!(!why.contains("ceiling") && !why.contains("arity"), "{why}");
    assert!(has(&h, &why));
    let h = of("sceTinyTakesPath");
    assert!(has(
        &h,
        "= header: int32_t sceTinyTakesPath(const char *path);"
    ));
    assert!(!h.query_all_by_label_contains("≠ header").any(|_| true));
}
