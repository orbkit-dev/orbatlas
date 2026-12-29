//! ATL-2.3, ATL-55.4: the function view over atlas-fake, by accessibility label: the functions
//! list (its groups, a set, a search, names kept whole), the result with its status line, each
//! step as its card with its own evidence, the one source form, the argument count settled or
//! refused in the card, and FreeBSD's sections carried by paragraph. Every check is paired with a
//! control.

mod support;

/// The description's own text, typed on the manual page (ATL-55.8).
const DOC_OWN: &str = "DESCRIPTION or write your own";

use atlas_api::{FormFor, FunctionId, Revision};
use atlas_fake::typed;
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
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

/// tiny's sceTinyTakesPath: named, its FreeBSD page matched, a reading already on it, its
/// description the step to do.
fn takes_path() -> FunctionId {
    named("sceTinyTakesPath")
}

/// The function view and the evidence side by side (the queue folded to its rail), `f` chosen.
fn app_on(f: FunctionId) -> AtlasUi {
    let mut app = AtlasUi::new(Box::new(fake()));
    app.show_tab(Tab::Evidence);
    app.show_tab(Tab::Steps);
    app.sel.function = Some(f);
    app
}

/// tiny's sceTinyDeviceSize: named, its argument count still open, measured at most 0.
fn device_size() -> FunctionId {
    named("sceTinyDeviceSize")
}

/// [`app_on`] sceTinyTakesPath.
fn app() -> AtlasUi {
    app_on(takes_path())
}

fn harness() -> Harness<'static, AtlasUi> {
    harness_of(app())
}

/// The function list open (ATL-55.5: its button, as a person opens it), the evidence folded.
fn listing() -> Harness<'static, AtlasUi> {
    let mut app = app();
    app.show_tab(Tab::Functions);
    harness_of(app)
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

/// The step `label` chosen in the step list: its card shown.
fn step(h: &mut Harness<'_, AtlasUi>, label: &str) {
    click(h, &format!("step {label}"));
}

/// ATL-55.6: the queue shows the library in its groups, in their order, the person's move open
/// and the function worked on in it; a group folds on its head. The control: folded, its row is
/// not drawn, and it is back when the group opens again.
#[test]
fn the_queue_shows_the_library_in_its_groups_and_a_group_folds() {
    let mut h = listing();
    assert!(
        listed(&h, "sceTinyTakesPath"),
        "the queue lacks sceTinyTakesPath"
    );
    let heads: Vec<f32> = ["Your move", "Later", "Ready"]
        .iter()
        .map(|g| h.get_by_label(g).rect().top())
        .collect();
    assert!(
        heads.windows(2).all(|w| w[0] < w[1]),
        "the groups are out of order: {heads:?}"
    );
    shot(&mut h, "functions-list");
    click(&mut h, "Your move");
    assert!(
        !listed(&h, "sceTinyTakesPath"),
        "a folded group shows its rows"
    );
    click(&mut h, "Your move");
    assert!(listed(&h, "sceTinyTakesPath"));
}

#[test]
fn a_set_narrows_the_queue_and_a_search_finds_by_name() {
    use atlas_ui::views::functions::{library_choice, set_choice, SEARCH};
    let mut h = listing();
    let all = rows(&h);
    let first = {
        let app = h.state();
        let l = app
            .atlas
            .function_list(app.atlas.revision(), &app.functions.query("libSceTiny"))
            .expect("the list");
        l.sets.first().cloned().expect("a set")
    };
    let several = {
        let app = h.state();
        app.atlas
            .function_list(app.atlas.revision(), &app.functions.query("libSceTiny"))
            .map(|l| l.sets.len() > 1)
            .unwrap_or(false)
    };
    button(&mut h, &set_choice(&first));
    if several {
        // Several sets: the set's menu picks one.
        click(&mut h, "tiny");
    }
    assert_eq!(h.state().functions.set.as_deref(), Some("tiny"));
    let set = rows(&h);
    assert!(
        set > 0 && set < all,
        "the set did not narrow the queue: {set} of {all}"
    );
    // ATL-74: the set from every library, the note counting them.
    let l = {
        let app = h.state();
        app.atlas
            .function_list(app.atlas.revision(), &app.functions.query("libSceTiny"))
            .expect("the set's list")
    };
    let listing = atlas_ui::views::functions::listing(&l);
    assert!(!listing.is_empty(), "no library lists the set");
    assert!(has(
        &h,
        &atlas_ui::words::set_note(set, "tiny", &listing, l.unmeasured.len())
    ));
    // Control: the library chosen again shows every function.
    button(&mut h, &library_choice("libSceTiny"));
    assert_eq!(rows(&h), all);
    assert!(has(&h, &format!("{all} exported functions of libSceTiny.")));

    type_into(&mut h, SEARCH, "Takes");
    let found = rows(&h);
    assert!(found > 0 && found < all, "the search found {found}");
    assert!(listed(&h, "sceTinyTakesPath"));
    // Control: a function the search does not name is not drawn.
    assert!(
        !listed(&h, "sceTinyPassesSecond"),
        "the search left sceTinyPassesSecond"
    );
}

/// A long title wraps in its row, never cut: the row's label is the whole name, and a title
/// longer than the queue is drawn on more lines than a short one. The control is the short one.
#[test]
fn a_long_name_is_kept_whole() {
    use atlas_ui::blocks::{Queue, QueueGroup, QueueRow, RowTone};
    let long = "sceKernelAVeryLongNameThatNoQueueColumnHoldsOnOneLineAtAll";
    let rows = ["sceKernelRename", long]
        .iter()
        .map(|n| QueueRow {
            key: n.to_string(),
            title: n.to_string(),
            note: "left: description".into(),
            ..QueueRow::default()
        })
        .collect();
    let groups = vec![QueueGroup {
        key: "g".into(),
        title: "Your move".into(),
        count: 2,
        note: String::new(),
        tone: RowTone::Move,
        rows,
        folded: false,
        apart: false,
    }];
    let mut h = Harness::builder()
        .with_size(egui::vec2(272.0, 400.0))
        .build_ui(move |ui| {
            atlas_ui::theme::Tokens::default().install(ui.ctx());
            Queue::new("long", &groups).show(ui);
        });
    h.run_steps(2);
    let short = h.get_by_label("sceKernelRename").rect();
    let whole = h.get_by_label(long).rect();
    assert!(whole.width() <= 272.0, "the row overflows: {whole:?}");
    assert!(
        whole.height() > short.height() + 8.0,
        "the long name is not wrapped: {whole:?} against {short:?}"
    );
}

/// ATL-55.4: the result is the generator's own lines of the function, as atlas-api answers them
/// (unsaved edits included), under the step list's function; the status line says whether they
/// say everything entered. The control: a line the result does not hold is not drawn.
#[test]
fn the_result_is_the_generator_s_and_says_whether_it_matches() {
    let mut h = harness();
    step(&mut h, "name");
    let r = {
        let app = h.state();
        app.atlas
            .result(app.atlas.revision(), &takes_path())
            .expect("a result")
    };
    let line = r
        .header
        .iter()
        .find(|l| l.contains("sceTinyTakesPath("))
        .expect("the declaration's line")
        .clone();
    assert!(has(&h, &line), "{line:?} is not drawn");
    let status = match r.in_header.as_ref().and_then(|x| x.differs.as_ref()) {
        Some(why) => format!("Left out: {}", atlas_ui::words::plain(why)),
        None => format!("✓ {}", atlas_ui::blocks::result_panel::MATCHES),
    };
    assert!(has(&h, &status), "{status:?}");
    assert!(!has(&h, "int sceTinyTakesPath(void);"));
    shot(&mut h, "result");
}

#[test]
fn each_step_is_its_card_and_its_evidence_is_its_own() {
    let mut h = harness();
    step(&mut h, "argument count");
    assert!(has(
        &h,
        &atlas_ui::blocks::step_card::label("How many arguments does it take?")
    ));
    // ATL-55.12: each entry one sentence: how many arguments the code shows, the call sites.
    let said = |h: &Harness<'_, AtlasUi>, part: &str| {
        let evidence = h
            .state()
            .tab_rect(Tab::Evidence)
            .expect("the evidence column");
        h.query_all_by_label_contains(part)
            .any(|n| evidence.contains(n.rect().center()))
    };
    let sites = |h: &Harness<'_, AtlasUi>| said(h, "Call sites in") || said(h, "One call site");
    assert!(said(&h, "argument") && sites(&h));
    shot(&mut h, "step-evidence");
    // Control: the name step's evidence names no call sites.
    step(&mut h, "name");
    assert!(has(
        &h,
        &atlas_ui::blocks::step_card::label("What is this function called?")
    ));
    assert!(said(&h, "sceTinyTakesPath("));
    assert!(!sites(&h), "the name step shows the call sites");
    // Control: removing just this step's evidence leaves the result header intact, but the
    // evidence-column check fails.
    let mut r = fake().recording().clone();
    let name_step = r
        .steps
        .iter()
        .find(|s| s.function == takes_path())
        .expect("steps")
        .steps
        .iter()
        .position(|s| s.kind == "name")
        .expect("the name step");
    let entries = r
        .function_views
        .evidence
        .iter_mut()
        .find(|(at, _)| at.function == takes_path() && at.step == name_step)
        .expect("the name step's evidence");
    *entries.1.as_mut().expect("answered") = Vec::new();
    let mut app = app();
    app.atlas = Box::new(atlas_fake::Fake::new(r));
    let mut without = harness_of(app);
    step(&mut without, "name");
    assert!(
        without
            .query_all_by_label_contains("sceTinyTakesPath(")
            .next()
            .is_some(),
        "the header remains drawn"
    );
    assert!(!said(&without, "sceTinyTakesPath("));
}

/// Whether the source panel (ATL-55.14) is drawn in the evidence column's place, as "change"
/// opens it.
fn source_panel_open(h: &Harness<'_, AtlasUi>) -> bool {
    let opened = atlas_ui::words::opened_with(atlas_ui::words::Opened::Change);
    h.state()
        .panel_rect()
        .is_some_and(|p| support::has_in(h, p, opened))
}

/// A source of the panel, chosen by its card.
fn choose(h: &mut Harness<'_, AtlasUi>, title: &str) {
    h.get_by_role_and_label(
        Role::RadioButton,
        &atlas_ui::blocks::source_panel::option_label(title),
    )
    .click();
    h.run_steps(3);
}

/// A new reading, an address of its own, where one is already on the function.
fn new_reading(h: &mut Harness<'_, AtlasUi>) {
    choose(h, "The line selected in the code");
    h.get_by_role_and_label(Role::RadioButton, atlas_ui::words::another_of("reading"))
        .click();
    h.run_steps(3);
}

/// The source already on sceTinyTakesPath (its parameter's reading), which its doc's panel
/// picks first.
fn reused() -> String {
    support::reading_label("sceTinyTakesPath")
}

/// Where the selected function starts: the address a new reading of it is offered at.
fn entry(h: &Harness<'_, AtlasUi>) -> u64 {
    let app = h.state();
    let f = app.sel.function.clone().expect("a function");
    app.atlas
        .function_c(app.atlas.revision(), &f)
        .expect("its C")
        .address
}

/// What the panel says will be recorded, for the doc of sceTinyTakesPath.
fn recorded(label: &str, backs: &str) -> String {
    atlas_ui::words::recorded(label, &[backs.to_string()])
}

/// ATL-55.14, board `Source`: the source of what is typed is asked in the source panel, opened by
/// "change" beside the card's source, in the evidence column: the source already on the function
/// picked first, who says so on every card (FreeBSD's, the person's own reading, measured), what
/// will be recorded as the check answers it. The control: an address that is none is refused
/// beside its field, nothing is recorded, and Use this source cannot be pressed.
#[test]
fn the_source_panel_offers_what_it_knows_and_says_what_it_records() {
    let mut h = harness();
    step(&mut h, "description");
    type_into(&mut h, DOC_OWN, typed::DOC);
    assert!(!source_panel_open(&h), "the panel is open before change");
    button(&mut h, "change");
    assert!(source_panel_open(&h), "change opens no source panel");
    shot(&mut h, "source-form");
    let panel = support::panel(&h);
    assert!(support::has_in(
        &h,
        panel,
        "How do you know the description?"
    ));
    // Who says so, on each card: FreeBSD's page, the person's reading, a run measured.
    for kind in ["FreeBSD", "you", "measured"] {
        assert!(support::has_in(&h, panel, kind), "no card says {kind:?}");
    }
    // The source already on the function is picked first, and what it records is checked.
    assert!(
        has(&h, &recorded(&reused(), "doc")),
        "the reused source is not checked"
    );
    new_reading(&mut h);
    assert!(has(&h, "libSceTiny.sprx · 11.00 (this function's)"));
    let entry = format!("reading libSceTiny.sprx {:#x}", entry(&h));
    assert!(has(&h, &recorded(&entry, "doc")), "{entry}");
    // Control: an address that is none is refused beside the field, in words.
    type_into(&mut h, "address", "zz");
    assert!(
        has(&h, "× \"zz\" is not an address: 0x followed by hex digits"),
        "the refusal is not beside the address"
    );
    assert!(!has(&h, &recorded(&entry, "doc")));
    assert!(h
        .get_by_role_and_label(Role::Button, atlas_ui::blocks::source_panel::USE)
        .accesskit_node()
        .is_disabled());
}

/// The part ticked under "It backs" is backed too, as the check says it. The control: unticked,
/// it backs the doc alone again.
#[test]
fn it_also_backs_another_part_and_the_check_says_so() {
    let mut h = harness();
    step(&mut h, "description");
    type_into(&mut h, DOC_OWN, typed::DOC);
    button(&mut h, "change");
    let before = recorded(&reused(), "doc");
    assert!(has(&h, &before));
    h.get_by_role_and_label(Role::CheckBox, "returns").click();
    h.run_steps(3);
    assert!(
        has(&h, &recorded(&reused(), "doc and returns")),
        "the check does not cite returns too"
    );
    // Control: unticked, it backs the doc alone again.
    h.get_by_role_and_label(Role::CheckBox, "returns").click();
    h.run_steps(3);
    assert!(has(&h, &before));
}

/// A description typed is set with its source in one edit by the card's one button. The control:
/// while the source panel is open, its pick not kept, nothing is set, the card says why and what
/// was typed stays; Cancel closes the panel, the source as it was.
#[test]
fn a_doc_is_set_with_its_source_in_one_edit_and_a_refusal_stays_beside() {
    let mut h = harness();
    step(&mut h, "description");
    type_into(&mut h, DOC_OWN, typed::DOC);
    let rev = h.state().atlas.revision();
    button(&mut h, "Set the description");
    assert_eq!(h.state().atlas.revision(), Revision(rev.0 + 1));
    assert_eq!(
        support::confirmed(&h).as_deref(),
        Some("Description written")
    );
    // Control: with the panel open on an address that is none, nothing is set and the refusal
    // stays.
    let mut h = harness();
    step(&mut h, "description");
    type_into(&mut h, DOC_OWN, typed::DOC);
    button(&mut h, "change");
    new_reading(&mut h);
    type_into(&mut h, "address", "zz");
    let rev = h.state().atlas.revision();
    button(&mut h, "Set the description");
    assert_eq!(h.state().atlas.revision(), rev, "a refused doc was set");
    assert!(
        h.state().function.editing.is_some(),
        "what was typed is gone"
    );
    assert_eq!(support::value_of(&h, DOC_OWN).as_deref(), Some(typed::DOC));
    assert!(h
        .query_all_by_label_contains(atlas_ui::words::PANEL_OPEN)
        .next()
        .is_some());
    // Cancel: the panel closes, and the source picked for you is the card's again.
    button(&mut h, atlas_ui::blocks::source_panel::CANCEL);
    assert!(!source_panel_open(&h), "Cancel leaves the panel open");
    button(&mut h, "Set the description");
    assert_eq!(h.state().atlas.revision(), Revision(rev.0 + 1));
}

/// The argument count typed within the measured bounds is settled; one outside them is refused in
/// the card (board Refused): the typed value stays, the result is unchanged, nothing is saved, and
/// the card says all three.
#[test]
fn the_argument_count_is_settled_within_the_bounds_and_refused_outside_them() {
    let mut h = harness_of(app_on(device_size()));
    step(&mut h, "argument count");
    type_into(&mut h, "count", "4");
    let rev = h.state().atlas.revision();
    let before = {
        let app = h.state();
        app.atlas.result(app.atlas.revision(), &device_size()).ok()
    };
    button(&mut h, "Settle as 4 arguments");
    assert_eq!(
        h.state().atlas.revision(),
        rev,
        "a count outside the bounds was set"
    );
    for said in [
        "What you typed stays in the field.",
        "The result is unchanged.",
        "Nothing was saved.",
    ] {
        assert!(has(&h, said), "the card does not say {said:?}");
    }
    assert_eq!(support::value_of(&h, "count").as_deref(), Some("4"));
    let after = {
        let app = h.state();
        app.atlas.result(app.atlas.revision(), &device_size()).ok()
    };
    assert_eq!(before, after, "the result changed");
    shot(&mut h, "refused");
    // Control: within the bounds it is settled.
    type_into(&mut h, "count", "0");
    button(&mut h, "Settle as 0 arguments");
    assert_eq!(h.state().atlas.revision(), Revision(rev.0 + 1));
}

/// ATL-55.8 (board `Main`'s description step): FreeBSD's paragraphs are ticked on the manual page,
/// the card proposes what is ticked in its words and its one button carries it, one edit; a
/// paragraph naming a parameter the function lacks is left out of the proposal and says why; once
/// carried, a tick is an edit of its own, and its refusal sits beside the section.
#[test]
fn freebsd_s_paragraphs_are_ticked_on_the_page_and_carried_by_the_card() {
    let says = |h: &Harness<'_, AtlasUi>, words: &str| {
        h.query_all_by_label_contains(words).next().is_some()
    };
    let mut h = harness();
    step(&mut h, "description");
    let ticked = |h: &Harness<'_, AtlasUi>, k: usize| {
        h.get_by_role_and_label(Role::CheckBox, &format!("pull DESCRIPTION {k}."))
            .accesskit_node()
            .toggled()
            == Some(egui::accesskit::Toggled::True)
    };
    // tiny's page: three paragraphs, the third naming `mode`, which sceTinyTakesPath lacks.
    assert!(ticked(&h, 1) && ticked(&h, 2));
    assert!(
        !ticked(&h, 3),
        "a paragraph naming mode is ticked by default"
    );
    assert!(h
        .query_all_by_label_contains("Left out: it names mode, which this function lacks.")
        .next()
        .is_some());
    assert!(says(&h, "Paragraphs 1 to 2 of FreeBSD's DESCRIPTION"));
    // A tick before the card accepts changes nothing of the project: the proposal follows it.
    let rev = h.state().atlas.revision();
    h.get_by_role_and_label(Role::CheckBox, "pull DESCRIPTION 2.")
        .click();
    h.run_steps(3);
    assert_eq!(
        h.state().atlas.revision(),
        rev,
        "a tick before accepting is an edit"
    );
    assert!(says(&h, "Paragraph 1 of FreeBSD's DESCRIPTION"));
    shot(&mut h, "carry");
    button(&mut h, "Accept the ticked paragraphs");
    assert_eq!(h.state().atlas.revision(), Revision(rev.0 + 1));
    // Control: once carried, a tick is an edit of its own, and a refusal sits beside the section.
    step(&mut h, "description");
    let before = h.state().atlas.revision();
    h.get_by_role_and_label(Role::CheckBox, "pull DESCRIPTION 3.")
        .click();
    h.run_steps(3);
    let refused = h.state().atlas.revision() == before;
    assert!(refused, "the paragraph naming mode was carried");
    let why = h
        .state()
        .function
        .refused
        .as_ref()
        .filter(|r| r.manual)
        .map(|r| r.why.clone())
        .expect("the refusal kept on the page");
    assert!(!why.starts_with("carry-unknown-parameter"), "{why}");
    assert!(has(&h, &why));
}

#[test]
fn every_part_asks_its_source_through_the_one_panel() {
    let mut h = harness();
    for (label, field) in [
        ("argument 1", "name"),
        ("errors", "RETURN VALUES or write your own"),
        ("returns", "type"),
    ] {
        step(&mut h, label);
        type_into(&mut h, field, "atlas");
        button(&mut h, "change");
        assert!(source_panel_open(&h), "{label} asks no source");
        let of = h
            .state()
            .function
            .editing
            .as_ref()
            .and_then(|e| e.form.as_ref())
            .filter(|c| c.is_open())
            .map(|c| c.of.clone());
        assert!(matches!(of, Some(FormFor::Part { .. })), "{label}: {of:?}");
        button(&mut h, atlas_ui::blocks::source_panel::CANCEL);
    }
    // Control: the name takes no source, so it opens no panel.
    step(&mut h, "name");
    type_into(&mut h, "name", "sceTinyTakesPath");
    assert!(h
        .state()
        .function
        .editing
        .as_ref()
        .is_some_and(|e| e.form.is_none()));
    assert!(!source_panel_open(&h), "the name asks a source");
}

#[test]
fn the_step_commands_are_in_the_menus_and_move_the_step() {
    let mut h = harness();
    // The step shown is the first to do, whichever the names leave it; Next moves to the one
    // after it.
    let shown = {
        let a = &h.state().atlas;
        let steps = a.steps(a.revision(), &takes_path()).expect("the steps");
        let shown = steps.current.expect("sceTinyTakesPath has a step to do");
        assert!(shown + 1 < steps.steps.len(), "no step after {shown}");
        shown
    };
    assert_eq!(h.state().sel.step, None, "a step jumped to before Next");
    support::command(&mut h, "Next step");
    assert_eq!(h.state().sel.step, Some(shown + 1));
    support::command(&mut h, "Evidence for the step");
    assert!(has(&h, atlas_ui::views::evidence::ONLY));
    // Control: Previous step goes back to the step shown, where Next came from.
    support::command(&mut h, "Previous step");
    assert_eq!(h.state().sel.step, Some(shown));
}

/// ATL-54 AC6, in the result's status line (ATL-55.4): tiny's sceTinyTakesMode waits for exact
/// arity, so its header claims nothing of its arguments, and the status says what is left out
/// and why; its C++ spelling is folded. The control, sceTinyTakesPath, whose header carries its
/// list: it matches everything entered.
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
        app.show_tab(Tab::Steps);
        app.sel.function = Some(f);
        let mut h = harness_of(app);
        h.run_steps(4);
        h
    };
    let mut h = of("sceTinyTakesMode");
    // The header's, not the manual page: the prototype's steps show it.
    step(&mut h, "name");
    let why = atlas_ui::words::plain(
        "the header claims nothing of its arguments: waiting for exact arity: no integer \
         ceiling; no float ceiling; no stack ceiling",
    );
    assert!(!why.contains("ceiling") && !why.contains("arity"), "{why}");
    // ATL-55.12b: said as board NoMeasurement says it; the backend's wording is not drawn.
    // ATL-78: in the ready card's words, ready being refused for it.
    assert!(has(
        &h,
        "Argument 1 (int32_t mode) is not in the header, so it says less than you entered. The \
         argument list is left out until the argument count is settled."
    ));
    assert!(!has(&h, &format!("Left out: {why}")));
    assert!(has(
        &h,
        "C++: int32_t sceTinyTakesMode(...); · 3 lines folded, all of them in the file"
    ));
    assert!(has(&h, "int32_t sceTinyTakesMode();"));
    let mut h = of("sceTinyTakesPath");
    step(&mut h, "name");
    assert!(has(&h, "int32_t sceTinyTakesPath(const char *path);"));
    assert!(has(
        &h,
        &format!("✓ {}", atlas_ui::blocks::result_panel::MATCHES)
    ));
    assert!(!h.query_all_by_label_contains("Left out").any(|_| true));
}

/// atl-107.57: the card of the seventh argument takes its name, and Change asks its source, as the
/// first's does. The step and its form are the first argument's of the recording, given the seventh's
/// number. The control: a form with no field, as an argument with no row gives, has none to type in.
#[test]
fn the_seventh_argument_s_card_is_typed_in() {
    use atlas_api::{FieldOf, Part, StepAt};
    let open = |fields: bool| {
        let mut r = fake().recording().clone();
        let f = takes_path();
        let steps = r.steps.iter_mut().find(|s| s.function == f).expect("steps");
        let at = steps
            .steps
            .iter()
            .position(|s| s.kind == "param")
            .expect("an argument");
        steps.steps[at].position = Some(6);
        let key = StepAt {
            function: f.clone(),
            step: at,
        };
        let (_, fill) = r
            .function_views
            .fill_ins
            .iter_mut()
            .find(|(k, _)| *k == key)
            .expect("its form");
        let fill = fill.as_mut().expect("a form");
        for x in &mut fill.fields {
            if let FieldOf::Param { index, .. } = &mut x.of {
                *index = 6;
            }
        }
        if !fields {
            fill.fields.clear();
        }
        // What the source panel asks of the name, under the seventh's number.
        let name = |index| {
            FieldOf::Param {
                index,
                part: Part::Name,
            }
            .part()
        };
        let renumber = |of: &mut FormFor| {
            if let FormFor::Part { function, part } = of {
                if *function == f && *part == name(0) {
                    *part = name(6);
                }
            }
        };
        for (of, _) in &mut r.function_views.source_forms {
            renumber(of);
        }
        for (ask, _) in &mut r.function_views.checks {
            renumber(&mut ask.of);
        }
        let mut app = AtlasUi::new(Box::new(atlas_fake::Fake::new(r)));
        app.show_tab(Tab::Steps);
        app.sel.function = Some(f);
        let mut h = harness_of(app);
        step(&mut h, "argument 7");
        h
    };
    let mut h = open(true);
    type_into(&mut h, "name", "alignment");
    button(&mut h, "change");
    assert!(source_panel_open(&h), "the seventh asks no source");
    let of = h
        .state()
        .function
        .editing
        .as_ref()
        .and_then(|e| e.form.as_ref())
        .map(|c| c.of.clone());
    let wanted = FieldOf::Param {
        index: 6,
        part: Part::Name,
    };
    assert!(
        matches!(&of, Some(FormFor::Part { part, .. }) if *part == wanted.part()),
        "{of:?}"
    );
    let h = open(false);
    assert!(h
        .query_all_by_role_and_label(Role::TextInput, "name")
        .next()
        .is_none());
}

/// atl-107.83: a variadic function's result draws its ellipsis, and its count's row the fixed
/// arguments and the list after them. The answers are sceTinyTakesPath's of the recording, given the
/// ellipsis; the control is the recording as it is.
#[test]
fn a_variadic_declaration_and_its_count_are_shown() {
    use atlas_api::Held;
    let open = |variadic: bool| {
        let mut r = fake().recording().clone();
        let f = takes_path();
        if variadic {
            let steps = r.steps.iter_mut().find(|s| s.function == f).expect("steps");
            let count = steps.steps.iter_mut().find(|s| s.kind == "arity");
            count.expect("the count").held = Some(Held::Variadic { fixed: 1 });
            let (_, result) = r
                .results
                .iter_mut()
                .find(|(x, _)| *x == f)
                .expect("a result");
            for line in &mut result.as_mut().expect("the header carries it").header {
                *line = line.replace("path);", "path, ...);");
            }
        }
        let mut app = AtlasUi::new(Box::new(atlas_fake::Fake::new(r)));
        app.show_tab(Tab::Steps);
        app.sel.function = Some(f);
        let mut h = harness_of(app);
        h.run_steps(4);
        step(&mut h, "name");
        let row = h
            .query_all_by_role(egui::accesskit::Role::Button)
            .any(|n| n.value().is_some_and(|v| v.contains("a variable list")));
        (
            has(&h, "int32_t sceTinyTakesPath(const char *path, ...);"),
            has(&h, "int32_t sceTinyTakesPath(const char *path);"),
            row,
        )
    };
    assert_eq!(open(true), (true, false, true));
    assert_eq!(open(false), (false, true, false));
}
