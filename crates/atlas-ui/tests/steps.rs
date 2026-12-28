//! ATL-55.4: the step card, the step list and the result panel in the app, over atlas-fake's
//! recording of the synthetic project (tiny.c: no code of Sony's), by accessibility label. Each
//! state of the card its boards show: a proposal with who says so and its after-preview, nothing
//! proposed (typed, a source required), a skipped step and what blocks ready, a step the tool cannot
//! finish (ways on, never a wait), a refused edit (typed value stays, result unchanged, nothing
//! saved), a function known only by its NID. Every check with its control.

mod support;

use atlas_api::FunctionId;
use atlas_fake::Fake;
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use support::{harness_sized, has};

type H = Harness<'static, AtlasUi>;

/// Tall enough that the result, the card and the list are drawn whole.
const TALL: (f32, f32) = (1200.0, 2000.0);

/// A function of tiny's by the name its list shows.
fn named(name: &str) -> FunctionId {
    Fake::tiny()
        .recording()
        .functions
        .iter()
        .find(|(_, n)| n == name)
        .map(|(f, _)| f.clone())
        .or_else(|| {
            Fake::tiny()
                .recording()
                .steps
                .iter()
                .find(|s| s.name == name)
                .map(|s| s.function.clone())
        })
        .unwrap_or_else(|| panic!("tiny has no {name}"))
}

/// The steps beside the evidence, `name` chosen, over tiny's recording.
fn harness(name: &str) -> H {
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.show_tab(Tab::Evidence);
    app.show_tab(Tab::Steps);
    app.sel.function = Some(named(name));
    let mut h = harness_sized(app, TALL);
    h.run_steps(4);
    h
}

/// The C beside the steps, `name` chosen.
fn with_code(name: &str) -> H {
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.show_tab(Tab::Steps);
    app.show_tab(Tab::Code);
    app.sel.function = Some(named(name));
    let mut h = harness_sized(app, TALL);
    h.run_steps(4);
    h
}

/// The menu of the token at `line`, `token` of the C shown, opened by Enter.
fn menu_at(h: &mut H, name: &str, line: usize, token: usize) {
    h.state_mut().sel.token = Some(atlas_api::TokenAt {
        function: named(name),
        line,
        token,
    });
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    assert!(h.state().code.menu_open(), "no menu");
}

/// docs/ui/redesign.md 6: an argument of the function being named is named in one place, its
/// step: its menu goes to the step and names nothing on its own. The control: the function's own
/// name, no argument, offers no step to go to.
#[test]
fn an_argument_s_menu_goes_to_its_step_and_writes_nothing() {
    let mut h = with_code("sceTinyTakesPath");
    let before = h.state().atlas.revision();
    // sceTinyTakesPath(const char *path): `path`, its first parameter, on the declaration's line.
    menu_at(&mut h, "sceTinyTakesPath", 0, 7);
    assert!(has(&h, atlas_ui::views::code::GO_TO_STEP));
    assert!(
        !has(&h, "Rename or retype…"),
        "the argument is named for reading"
    );
    h.get_by_role_and_label(Role::Button, atlas_ui::views::code::GO_TO_STEP)
        .click();
    h.run_steps(4);
    let steps = h
        .state()
        .atlas
        .steps(before, &named("sceTinyTakesPath"))
        .expect("steps");
    let arg = steps
        .steps
        .iter()
        .position(|s| s.kind == "param")
        .expect("an argument step");
    assert_eq!(h.state().sel.step, Some(arg));
    assert!(has(
        &h,
        &atlas_ui::blocks::step_card::label("What is argument 1?")
    ));
    assert_eq!(h.state().atlas.revision(), before, "the menu wrote");
    // Control: the function's own name is no argument.
    let mut h = with_code("sceTinyTakesPath");
    menu_at(&mut h, "sceTinyTakesPath", 0, 2);
    assert!(!has(&h, atlas_ui::views::code::GO_TO_STEP));
}

/// Board StepVariants: skipping the description, the errors and see also leaves ready proposed;
/// a skipped part of the prototype blocks it, and the card goes back to that part. The controls:
/// nothing skipped, sceTinyTakesMode's ready is blocked by its open argument count anyway, and
/// sceTinyTakesPath's ready is offered once the rest is skipped.
#[test]
fn a_skipped_description_leaves_ready_and_a_skipped_part_of_the_prototype_blocks_it() {
    let mut h = harness("sceTinyTakesPath");
    for _ in 0..3 {
        h.get_by_role_and_label(Role::Button, "Skip for now")
            .click();
        h.run_steps(4);
    }
    assert!(has(&h, &atlas_ui::blocks::step_card::label("Is it ready?")));
    assert!(has(&h, "Mark ready"), "a skipped description blocks ready");
    assert!(has(&h, "step description"));
    let row = h
        .query_all_by_role_and_label(Role::Button, "step description")
        .next()
        .and_then(|n| n.value());
    assert!(
        row.is_some_and(|v| v.contains("skipped by you")),
        "the skip is not listed"
    );

    let mut h = harness("sceTinyTakesMode");
    h.get_by_role_and_label(Role::Button, "step ready").click();
    h.run_steps(4);
    assert!(has(
        &h,
        &atlas_ui::blocks::step_card::label("Not ready yet")
    ));
    assert!(has(&h, "Go to argument count"));
    // The argument count parked, the rest skipped: ready is blocked by what was skipped.
    let mut h = harness("sceTinyTakesMode");
    h.get_by_role_and_label(Role::Button, "Park it").click();
    h.run_steps(4);
    for _ in 0..4 {
        h.get_by_role_and_label(Role::Button, "Skip for now")
            .click();
        h.run_steps(4);
    }
    assert!(has(
        &h,
        "Argument count was skipped, so the header still leaves the whole argument list out."
    ));
    h.get_by_role_and_label(Role::Button, "Go to argument count")
        .click();
    h.run_steps(4);
    assert!(has(
        &h,
        &atlas_ui::blocks::step_card::label("How many arguments does it take?")
    ));
}

/// Board NoMeasurement: sceTinyTakesMode's argument count, which nothing can still measure, says
/// so and offers ways on; the person's own count is offered (what the code shows at least), with
/// its after-preview, and settled as their reading. The control: a step the tool can finish
/// (the name of sceTinyPassesSecond) offers no way on.
#[test]
fn a_count_the_tool_cannot_find_offers_ways_on_and_is_settled_as_yours() {
    let mut h = harness("sceTinyTakesMode");
    assert!(has(&h, "Measure it on the console"));
    assert!(has(&h, "Park it"));
    assert!(h
        .query_all_by_label_contains("Waiting will not change that.")
        .next()
        .is_some());
    assert_eq!(support::value_of(&h, "count").as_deref(), Some("1"));
    assert!(has(&h, "you"), "the count is not said to be yours");
    assert!(
        h.query_all_by_label_contains("+ int32_t sceTinyTakesMode(")
            .next()
            .is_some(),
        "no after-preview"
    );
    let before = h.state().atlas.revision();
    h.get_by_role_and_label(Role::Button, "Settle as 1 argument")
        .click();
    h.run_steps(4);
    assert_eq!(h.state().atlas.revision().0, before.0 + 1);
    let h = harness("sceTinyPassesSecond");
    assert!(!has(&h, "Park it"));
}

/// atl-107.82: the count's card says the number only FreeBSD's list of system calls gives, in the
/// words of the evidence, and offers no 0 beside it. The controls: a count the code shows is still
/// offered, and without the list's number the card says nothing of FreeBSD and offers the 0.
#[test]
fn the_counts_card_says_what_only_freebsds_list_gives_and_offers_no_zero() {
    let card = |change: fn(&mut atlas_api::FillIn)| {
        let (mut probe, _) = support::probe::Probe::new(Fake::tiny());
        probe.fill = Some(change);
        let mut app = AtlasUi::new(Box::new(probe));
        app.show_tab(Tab::Steps);
        app.sel.function = Some(named("sceTinyTakesMode"));
        let mut h = harness_sized(app, TALL);
        h.run_steps(4);
        let said = h
            .query_all_by_label_contains(&atlas_ui::words::table_count(4))
            .next()
            .is_some();
        (said, support::value_of(&h, "count").unwrap_or_default())
    };
    fn bounds(fill: &mut atlas_api::FillIn, floor: Option<u32>, table: Option<u32>) {
        if let Some(a) = &mut fill.arity {
            a.values = (floor.unwrap_or(0)..=6).collect();
            (a.floor, a.table) = (floor, table);
        }
    }
    let one = "1".to_string();
    assert_eq!(card(|f| bounds(f, None, Some(4))), (true, String::new()));
    assert_eq!(card(|f| bounds(f, Some(1), Some(4))), (true, one));
    assert_eq!(card(|f| bounds(f, None, None)), (false, "0".to_string()));
}

/// Rule 2: the result shows, before the proposal is accepted, the lines it will change, and once
/// it is accepted, what the after-preview said. The control: before accepting, the result is not
/// the preview's.
#[test]
fn the_card_shows_what_the_result_gets_and_accepting_it_makes_that_the_result() {
    let mut h = harness("sceTinyPassesSecond");
    let (at, edit) = {
        let app = h.state();
        let s = app
            .atlas
            .steps(app.atlas.revision(), &named("sceTinyPassesSecond"))
            .expect("steps");
        (
            app.atlas.revision(),
            s.steps[0].take.clone().expect("a proposal").edit,
        )
    };
    let preview = h
        .state()
        .atlas
        .preview_edit(at, &edit)
        .expect("its preview");
    for l in preview
        .header
        .iter()
        .filter(|l| l.kind == atlas_api::DiffKind::Added)
    {
        assert!(
            has(&h, &format!("+ {}", l.text)),
            "{:?} is not shown before",
            l.text
        );
    }
    let before = h
        .state()
        .atlas
        .result(at, &named("sceTinyPassesSecond"))
        .expect("result");
    assert_ne!(before, preview.after);
    h.get_by_role_and_label(Role::Button, "Accept sceTinyPassesSecond")
        .click();
    h.run_steps(4);
    let app = h.state();
    let after = app
        .atlas
        .result(app.atlas.revision(), &named("sceTinyPassesSecond"))
        .expect("result");
    assert_eq!(after, preview.after);
}

/// ATL-55.12b (board Main): the evidence column keeps to the step: no facts of the code and no
/// marks under the entries; a call site of the function's own image is a jump that reads its
/// caller as a call followed is; the step list says the values held. The controls: the facts are
/// one click away over the C, and a row not done says so, not a value.
#[test]
fn the_evidence_keeps_to_the_step_and_a_call_site_opens_its_caller() {
    let mut h = harness("sceTinyTakesMode");
    let evidence = h.state().tab_rect(Tab::Evidence).expect("the evidence");
    assert!(
        !h.query_all_by_label(atlas_ui::views::evidence::FACTS)
            .any(|n| evidence.contains_rect(n.rect())),
        "the facts are in the evidence column"
    );
    assert!(h.query_all_by_label_contains("summary: ").next().is_none());
    assert!(!has(&h, "select a token of the C"));
    assert!(h
        .query_all_by_label_contains("sceTinyTakesMode")
        .next()
        .is_some());
    let site = h
        .query_all_by_role(Role::Button)
        .filter_map(|n| n.accesskit_node().label())
        .find(|l| l.starts_with("evidence: libSceTiny.sprx fn_"))
        .expect("a call site of its own image, a jump");
    h.query_all_by_role_and_label(Role::Button, &site)
        .next()
        .expect("the site")
        .click();
    h.run_steps(4);
    assert!(
        h.state().code.followed.is_some(),
        "the caller is not read as a call followed"
    );
    // Control: the facts open from their line over the C.
    let mut h = with_code("sceTinyTakesMode");
    assert!(has(&h, atlas_ui::views::evidence::FACTS));
    h.query_all_by_role_and_label(Role::Button, atlas_ui::views::evidence::FACTS)
        .next()
        .expect("the facts' line")
        .click();
    h.run_steps(4);
    assert!(h.query_all_by_label_contains("summary: ").next().is_some());
}

/// ATL-61 (docs/ui/redesign.md 12.2, board StepVariants): ready is refused while the header would
/// write less than the entry says, and the card says so beside the ready step: each argument the
/// header leaves out, what it waits on, the line it would write, and the step that settles it as
/// the fix, which goes there and marks nothing. The control is the same recording with the fact
/// taken away: the card no longer names what the header leaves out.
#[test]
fn ready_names_each_part_the_header_would_leave_out_and_goes_to_its_fix() {
    const SAID: &str = "Argument 1 (int32_t mode) is not in the header, so it says less than you \
                        entered. The argument list is left out until the argument count is \
                        settled.";
    let mut h = harness("sceTinyTakesMode");
    let before = h.state().atlas.revision();
    h.get_by_role_and_label(Role::Button, "step ready").click();
    h.run_steps(4);
    assert!(has(
        &h,
        &atlas_ui::blocks::step_card::label("Not ready yet")
    ));
    assert!(has(&h, SAID), "the card does not name what is left out");
    assert!(
        h.query_all_by_label_contains("int32_t sceTinyTakesMode();")
            .next()
            .is_some(),
        "no line the header would write"
    );
    h.get_by_role_and_label(Role::Button, "Go to argument count")
        .click();
    h.run_steps(4);
    assert!(has(
        &h,
        &atlas_ui::blocks::step_card::label("How many arguments does it take?")
    ));
    assert_eq!(h.state().atlas.revision(), before, "the mark was sent");
    // Control: without the fact, nothing names what the header leaves out: neither the card nor
    // the result's status line, which says the same verdict (ATL-78).
    let mut r = Fake::tiny().recording().clone();
    for (_, result) in &mut r.results {
        if let Ok(result) = result {
            result.writes_less = None;
        }
    }
    for s in &mut r.steps {
        for step in &mut s.steps {
            if let atlas_api::Reason::NotReady { writes_less, .. } = &mut step.reason {
                *writes_less = None;
            }
        }
    }
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    app.show_tab(Tab::Evidence);
    app.show_tab(Tab::Steps);
    app.sel.function = Some(named("sceTinyTakesMode"));
    let mut h = harness_sized(app, TALL);
    h.run_steps(4);
    h.get_by_role_and_label(Role::Button, "step ready").click();
    h.run_steps(4);
    assert!(!has(&h, SAID));
}

/// ATL-76: a function measured with no argument and named with no list: its Not-ready card says
/// the count is 0 and offers one button, which declares it (void) and leaves the header writing
/// `(void)` and ready no longer refused. The control: a function whose floor is above 0
/// (sceTinyTakesMode) is offered the step that settles it, never (void).
#[test]
fn a_function_with_no_argument_is_declared_void_from_its_not_ready_card() {
    let declare = atlas_ui::words::DECLARE_VOID;
    let mut h = harness(NO_ARGUMENTS);
    let before = h.state().atlas.revision();
    h.get_by_role_and_label(Role::Button, "step ready").click();
    h.run_steps(4);
    assert!(has(
        &h,
        &atlas_ui::blocks::step_card::label("Not ready yet")
    ));
    assert!(
        h.query_all_by_label_contains("The argument count is 0")
            .next()
            .is_some(),
        "the card does not say the count is 0"
    );
    h.get_by_role_and_label(Role::Button, declare).click();
    h.run_steps(6);
    assert_ne!(h.state().atlas.revision(), before, "nothing was sent");
    assert!(
        h.query_all_by_label_contains("sceTinyStateGet(void);")
            .next()
            .is_some(),
        "the header does not write (void)"
    );
    h.get_by_role_and_label(Role::Button, "step ready").click();
    h.run_steps(4);
    assert!(!has(
        &h,
        &atlas_ui::blocks::step_card::label("Not ready yet")
    ));

    let mut h = harness("sceTinyTakesMode");
    h.get_by_role_and_label(Role::Button, "step ready").click();
    h.run_steps(4);
    assert!(has(
        &h,
        &atlas_ui::blocks::step_card::label("Not ready yet")
    ));
    assert!(h.query_all_by_label_contains(declare).next().is_none());
}

/// ATL-78: the result's status line says the ready card's verdict, in its words: while ready is
/// refused because the header claims nothing of sceTinyStateGet's arguments, the line says so and
/// never that the header matches everything entered. The control: declared (void), the line says
/// it matches.
#[test]
fn the_status_line_says_what_ready_says() {
    let matches = format!("✓ {}", atlas_ui::blocks::result_panel::MATCHES);
    let mut h = harness(NO_ARGUMENTS);
    h.get_by_role_and_label(Role::Button, "step ready").click();
    h.run_steps(4);
    assert!(has(
        &h,
        &atlas_ui::blocks::step_card::label("Not ready yet")
    ));
    let said = "The argument count is 0, and the header still claims nothing of the arguments. \
                Declared (void), it says the function takes none.";
    // Twice: the card's reason, and the status line in its words.
    assert_eq!(
        2,
        h.query_all_by_label(said).count(),
        "the line does not say it"
    );
    assert!(!has(&h, &matches), "the line says it matches everything");
    h.get_by_role_and_label(Role::Button, atlas_ui::words::DECLARE_VOID)
        .click();
    h.run_steps(6);
    assert!(
        has(&h, &matches),
        "declared (void), the line does not match"
    );
    assert_eq!(0, h.query_all_by_label(said).count());
}

/// The function of tiny's measured with no argument and named with no list (atlas-app's
/// `tiny::TINY_NO_ARGUMENTS`).
const NO_ARGUMENTS: &str = "sceTinyStateGet";

/// ATL-78 follow-up (sceKernelGetDirectMemorySize's shape): sceTinyDeviceSize's callers pass at
/// most 0 integer and 0 float arguments and at most 3 on the stack, with no floor. Its argument
/// count is the step to do, its row never ticked as measured; the card offers the count 0 as the
/// person's reading, with the after-preview's `(void)`, and settles it in one click, the header
/// then writing `(void)`. The controls: sceTinyStateGet, measured 0 of every kind, has its row
/// ticked with nothing to choose; sceTinyTakesMode, its floor 1, never offers 0.
#[test]
fn a_count_measured_zero_beside_an_open_stack_count_is_settled_as_yours() {
    let mut h = harness(TAKES_NONE_UNMEASURED);
    let row = |h: &H| {
        h.query_all_by_role_and_label(Role::Button, "step argument count")
            .next()
            .and_then(|n| n.value())
            .unwrap_or_default()
    };
    assert!(has(
        &h,
        &atlas_ui::blocks::step_card::label("How many arguments does it take?")
    ));
    assert!(!row(&h).contains("measured"), "{}", row(&h));
    assert!(!has(&h, "Nothing of it is open."));
    assert_eq!(support::value_of(&h, "count").as_deref(), Some("0"));
    assert!(
        h.query_all_by_label_contains("+ uint64_t sceTinyDeviceSize(void);")
            .next()
            .is_some(),
        "no after-preview"
    );
    let before = h.state().atlas.revision();
    h.get_by_role_and_label(Role::Button, "Settle as 0 arguments")
        .click();
    h.run_steps(6);
    assert_eq!(
        h.state().atlas.revision().0,
        before.0 + 1,
        "nothing was sent"
    );
    assert!(
        h.query_all_by_label_contains("uint64_t sceTinyDeviceSize(void);")
            .next()
            .is_some(),
        "the header does not write (void)"
    );

    let mut h = harness(NO_ARGUMENTS);
    h.get_by_role_and_label(Role::Button, "step argument count")
        .click();
    h.run_steps(4);
    assert!(row(&h).contains("measured"), "{}", row(&h));
    assert!(has(&h, "Nothing of it is open."));
    assert!(h
        .query_all_by_label_contains("Settle as 0 arguments")
        .next()
        .is_none());

    let h = harness("sceTinyTakesMode");
    assert_eq!(support::value_of(&h, "count").as_deref(), Some("1"));
    assert!(h
        .query_all_by_label_contains("Settle as 0 arguments")
        .next()
        .is_none());
}

/// The function of tiny's whose integer count is measured 0 and whose stack count is not
/// (atlas-app's `tiny`, ATL-78 follow-up).
const TAKES_NONE_UNMEASURED: &str = "sceTinyDeviceSize";

/// sceKernelGetProcessTimeCounter's shape: sceTinyStateGet's return type is set and sourced, its
/// step done, the next its description. The returns step jumped to is said to be step 2, done,
/// never the next, and its row stays ticked with the type it holds; its field shows the type, and
/// its button says it holds it, never "type it first". A line of its C cited for it takes the form
/// up: the type shown is what it sets, again, with the line's address, the button enabled. The
/// controls: the step the card shows unasked is the next step, its row the one now; the field
/// emptied says "type it first".
#[test]
fn a_done_step_jumped_to_is_not_the_next_and_its_shown_value_is_what_it_sets() {
    let f = named(NO_ARGUMENTS);
    let mut h = harness(NO_ARGUMENTS);
    let n = h
        .state()
        .atlas
        .steps(h.state().atlas.revision(), &f)
        .unwrap()
        .steps
        .len();
    assert!(
        has(&h, &format!("Next step 4 of {n}")),
        "the description is not next"
    );
    assert!(h
        .get_by_role_and_label(Role::Button, "step description")
        .value()
        .is_some_and(|v| v.starts_with("▸ · now")));
    h.get_by_role_and_label(Role::Button, "step returns")
        .click();
    h.run_steps(4);
    assert!(has(&h, &format!("Step 2 of {n} · done")));
    assert!(!has(&h, &format!("Next step 2 of {n}")));
    let row = |h: &H, label: &str| {
        h.get_by_role_and_label(Role::Button, label)
            .value()
            .unwrap_or_default()
    };
    assert!(
        row(&h, "step returns").starts_with("✓ · int32_t"),
        "{}",
        row(&h, "step returns")
    );
    assert!(has(&h, "Nothing of it is open."));
    assert_eq!(support::value_of(&h, "type").as_deref(), Some("int32_t"));
    let set = |h: &H| {
        h.get_by_role_and_label(Role::Button, "Set the return type")
            .accesskit_node()
            .is_disabled()
    };
    assert!(set(&h), "nothing to set is offered");
    assert!(has(&h, atlas_ui::words::HOLDS_IT));
    assert!(!has(&h, atlas_ui::words::TYPE_IT_FIRST));

    // A line cited: the form is taken up, and the type shown is set with it.
    let line = {
        let app = h.state();
        let c = app
            .atlas
            .function_c(app.atlas.revision(), &f)
            .expect("its C");
        let (i, a) = c
            .lines
            .iter()
            .enumerate()
            .find_map(|(i, l)| l.addresses.first().map(|a| (i, *a)))
            .expect("a line printing an instruction");
        atlas_ui::LineAt {
            function: f.clone(),
            view: atlas_api::View::C,
            line: i,
            address: Some(a),
            image: c.image.clone(),
        }
    };
    h.state_mut().sel.cite = Some(line);
    h.run_steps(6);
    assert_eq!(support::value_of(&h, "type").as_deref(), Some("int32_t"));
    // The source panel holds the line's address: what is shown waits for it, never for typing.
    assert!(has(
        &h,
        "needs a source: the source panel is open: Use this source, or Cancel it, first"
    ));
    assert!(!has(&h, atlas_ui::words::HOLDS_IT));
    h.get_by_role_and_label(Role::Button, "Use this source")
        .click();
    h.run_steps(4);
    assert!(!set(&h), "the type shown, a source cited, cannot be set");
    let before = h.state().atlas.revision().0;
    h.get_by_role_and_label(Role::Button, "Set the return type")
        .click();
    h.run_steps(6);
    assert_eq!(h.state().atlas.revision().0, before + 1, "nothing was sent");

    // The control: the field emptied asks for a type.
    let mut h = harness(NO_ARGUMENTS);
    h.get_by_role_and_label(Role::Button, "step returns")
        .click();
    h.run_steps(4);
    let input = h.get_by_role_and_label(Role::TextInput, "type");
    input.click();
    h.run_steps(1);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.key_press(egui::Key::Backspace);
    h.run_steps(3);
    assert_eq!(support::value_of(&h, "type").as_deref(), Some(""));
    assert!(set(&h));
    assert!(has(&h, atlas_ui::words::TYPE_IT_FIRST));
}

/// decision-24: the return type step offers the library's families of names as types, each a way
/// on that types its name in for the person, who gives its source as for any type typed. The
/// control: another step offers none.
#[test]
fn the_return_type_step_offers_the_library_s_families_as_types() {
    let mut h = harness("sceTinyTakesMode");
    h.get_by_role_and_label(Role::Button, "step returns")
        .click();
    h.run_steps(4);
    assert!(has(&h, "It returns clockid"), "the family is not offered");
    h.get_by_role_and_label(Role::Button, "Type clockid")
        .click();
    h.run_steps(4);
    assert_eq!(
        support::value_of(&h, "type").as_deref(),
        Some("clockid"),
        "the family's name is not typed in"
    );
    h.get_by_role_and_label(Role::Button, "step name").click();
    h.run_steps(4);
    assert!(!has(&h, "It returns clockid"));
}

/// decision-25: the errors step offers Sony's name of the code sceTinyTakesBuffer's errors list,
/// from the store's (synthetic) shell, and its button takes it: one edit, which the confirmation says. The controls: the code no function returns or
/// lists is offered nowhere, and the name step offers no such way.
#[test]
fn the_errors_step_offers_sonys_name_of_a_listed_code_and_takes_it() {
    // atlas_app::tiny's TINY_ERROR_ONE and TINY_ERRORS, invented.
    let one = "SCE_TINY_ERROR_ONE";
    let title = format!("0x80FF0001 is {one}");
    let mut h = harness("sceTinyTakesBuffer");
    h.get_by_role_and_label(Role::Button, "step errors").click();
    h.run_steps(4);
    assert!(has(&h, &title), "the name is not offered");
    assert!(!has(&h, "SCE_TINY_ERROR_UNUSED"));
    let before = h.state().atlas.revision().0;
    h.get_by_role_and_label(Role::Button, &format!("Accept {one}"))
        .click();
    h.run_steps(6);
    assert_eq!(h.state().atlas.revision().0, before + 1, "nothing was sent");
    assert!(
        has(
            &h,
            &format!("Error 0x80FF0001 named {one}, as Sony's image names it")
        ),
        "the confirmation does not say it"
    );
    // The return type step offers it too; the name step does not.
    h.get_by_role_and_label(Role::Button, "step returns")
        .click();
    h.run_steps(4);
    assert!(has(&h, &title));
    h.get_by_role_and_label(Role::Button, "step name").click();
    h.run_steps(4);
    assert!(!has(&h, &title));
}

/// A site of sceTinyTakesPath in the synthetic title, as the recording's Call sites lists it: its
/// caller (a function of `corpus:cusa-99999/eboot.bin`) and the call's address.
fn titles_caller() -> (FunctionId, u64) {
    let fake = Fake::tiny();
    let a: &dyn atlas_api::Atlas = &fake;
    let s = a
        .call_sites(a.revision(), &named("sceTinyTakesPath"))
        .expect("recorded");
    s.groups
        .iter()
        .filter(|g| matches!(g.source, atlas_api::SiteSource::Corpus { .. }))
        .flat_map(|g| &g.sites)
        .find_map(|x| Some((x.opens.clone()?, x.at)))
        .expect("a site of the title in a function")
}

/// A line of `function`'s code at `address`, as the code view selects one: with the image its
/// listing says it is read from.
fn line_at(function: FunctionId, address: u64) -> atlas_ui::LineAt {
    let fake = Fake::tiny();
    let a: &dyn atlas_api::Atlas = &fake;
    let image = a
        .listing(a.revision(), &function)
        .ok()
        .and_then(|l| l.image);
    atlas_ui::LineAt {
        function,
        view: atlas_api::View::Listing,
        line: 0,
        address: Some(address),
        image,
    }
}

/// The form of the return type step of `name`, as the step card asks it.
fn returns_form(name: &str) -> atlas_api::FormFor {
    atlas_api::FormFor::Part {
        function: named(name),
        part: "returns".into(),
    }
}

/// ATL-84: a line of a title's caller cited for a step writes the corpus, its image and the
/// line's address, never the library's image. The control: a line of the library's own code
/// writes the library's image and no corpus.
#[test]
fn a_line_of_a_titles_caller_is_cited_in_its_corpus() {
    use atlas_ui::components::source::SourceChoice;
    let fake = Fake::tiny();
    let atlas: &dyn atlas_api::Atlas = &fake;
    let (caller, at) = titles_caller();
    let of = returns_form(NO_ARGUMENTS);
    let mut c = SourceChoice::new(of.clone(), None);
    assert_eq!(Ok(true), c.cite(atlas, &line_at(caller.clone(), at)));
    let pick = c.panel_pick().expect("a pick");
    assert_eq!(Some("reading"), pick.get("kind").map(String::as_str));
    assert_eq!(Some("cusa-99999"), pick.get("corpus").map(String::as_str));
    assert_eq!(Some("eboot.bin"), pick.get("image").map(String::as_str));
    assert_eq!(Some(format!("{at:#x}")), pick.get("at").cloned());
    assert_eq!(
        Ok(atlas_api::Source::Reading {
            corpus: Some("cusa-99999".into()),
            image: "eboot.bin".into(),
            at: format!("{at:#x}"),
        }),
        atlas_api::Source::from_pick(&pick)
    );
    // The control: a line of the library's own code.
    let mut own = SourceChoice::new(of, None);
    assert_eq!(
        Ok(true),
        own.cite(atlas, &line_at(named(NO_ARGUMENTS), 0x10))
    );
    let pick = own.panel_pick().expect("a pick");
    assert_eq!(None, pick.get("corpus"));
    assert_eq!(
        Some("libSceTiny.sprx"),
        pick.get("image").map(String::as_str)
    );
}

/// ATL-84, by the step card: a line of a title's caller cited for the returns step opens the
/// source panel with the title's image chosen, said as where the line is read. The control: a
/// line of the function's own code cited shows no title's image.
#[test]
fn the_source_panel_says_a_cited_line_of_a_title_is_read_in_it() {
    let (caller, at) = titles_caller();
    let row = atlas_ui::words::corpus_row(&atlas_api::CorpusImage {
        corpus: "cusa-99999".into(),
        image: "eboot.bin".into(),
    });
    let cite = |line: atlas_ui::LineAt| {
        let mut h = harness(NO_ARGUMENTS);
        h.get_by_role_and_label(Role::Button, "step returns")
            .click();
        h.run_steps(4);
        h.state_mut().sel.cite = Some(line);
        h.run_steps(6);
        h
    };
    let h = cite(line_at(caller, at));
    let open = |h: &H| has(h, "Use this source");
    assert!(open(&h), "the source panel is open");
    assert!(has(&h, &row), "the title's image is not said");
    let h = cite(line_at(named(NO_ARGUMENTS), 0x10));
    assert!(open(&h), "the source panel is open");
    assert!(!has(&h, &row), "the control: the library's line");
}

/// An export of the library nothing measures in the synthetic project (libSceTinyUnmeasured, the
/// store's image of tiny.c), as the recording holds its code, read only; and an address of its
/// listing's.
fn unmeasured_line() -> (FunctionId, u64) {
    let fake = Fake::tiny();
    let a: &dyn atlas_api::Atlas = &fake;
    let f = fake
        .recording()
        .c
        .iter()
        .find(|c| c.banner.is_some() && atlas_api::CorpusImage::of(&c.function.library).is_none())
        .map(|c| c.function.clone())
        .expect("a library nothing measures recorded");
    let at = a
        .listing(a.revision(), &f)
        .expect("its listing")
        .lines
        .iter()
        .find_map(|l| l.address)
        .expect("an instruction");
    (f, at)
}

/// A line of a library nothing measures, cited for a step of another library's function, is
/// read in that library's image, as its code says it is read from: the reading writes it and the
/// line's address, no corpus. The control: a line of the step's own library writes its own image,
/// the one the form offers, with no image row of its own. Before, the form's first image was
/// written with the other library's address.
#[test]
fn a_line_of_a_library_nothing_measures_is_cited_in_its_image() {
    use atlas_ui::components::source::SourceChoice;
    let fake = Fake::tiny();
    let atlas: &dyn atlas_api::Atlas = &fake;
    let (f, at) = unmeasured_line();
    let line = line_at(f.clone(), at);
    assert_eq!(
        Some("libSceTinyUnmeasured.sprx"),
        line.image.as_deref(),
        "the listing says the image it is read from"
    );
    let of = returns_form(NO_ARGUMENTS);
    let mut c = SourceChoice::new(of.clone(), None);
    assert_eq!(Ok(true), c.cite(atlas, &line));
    let pick = c.panel_pick().expect("a pick");
    assert_eq!(
        Ok(atlas_api::Source::Reading {
            corpus: None,
            image: "libSceTinyUnmeasured.sprx".into(),
            at: format!("{at:#x}"),
        }),
        atlas_api::Source::from_pick(&pick)
    );
    // The control: a line of the library's own code, in the image the form offers.
    let own = line_at(named(NO_ARGUMENTS), 0x10);
    assert_eq!(Some("libSceTiny.sprx"), own.image.as_deref());
    let mut c = SourceChoice::new(of, None);
    assert_eq!(Ok(true), c.cite(atlas, &own));
    let pick = c.panel_pick().expect("a pick");
    assert_eq!(None, pick.get("corpus"));
    assert_eq!(
        Some("libSceTiny.sprx"),
        pick.get("image").map(String::as_str)
    );
    assert_eq!(None, c.form.as_ref().and_then(|s| s.cited.clone()));
}

/// ATL-101: the same return-type form without a match and with a measurement or FreeBSD page.
/// The matched source is the control: removing the guard would enable both buttons.
#[test]
fn a_return_type_without_a_source_says_how_to_add_one() {
    use atlas_api::{Level, LevelChoice, Pick, SourceKind};
    use atlas_ui::components::source::SourceChoice;
    use atlas_ui::words::NOTHING_FOUND;
    for (matched, kind) in [
        (false, "measurement"),
        (true, "measurement"),
        (false, "freebsd"),
        (true, "freebsd"),
    ] {
        let mut recording = Fake::tiny().recording().clone();
        // This case is an unanswered step, not the done return type tiny normally holds.
        let f = named(NO_ARGUMENTS);
        let steps = recording
            .steps
            .iter_mut()
            .find(|s| s.function == f)
            .unwrap();
        let step = steps
            .steps
            .iter_mut()
            .find(|s| s.kind == "returns")
            .unwrap();
        step.state = atlas_api::StepState::Current;
        step.held = None;
        for (at, fill) in &mut recording.function_views.fill_ins {
            if at.function == f {
                if let Ok(fill) = fill {
                    for field in &mut fill.fields {
                        if field.of == atlas_api::FieldOf::Returns {
                            field.value.clear();
                            field.source = None;
                        }
                    }
                }
            }
        }
        let of = returns_form(NO_ARGUMENTS);
        let form = recording
            .function_views
            .source_forms
            .iter_mut()
            .find(|(key, _)| *key == of)
            .unwrap()
            .1
            .as_mut()
            .unwrap();
        form.reuse.clear();
        form.kinds = vec![SourceKind {
            kind: kind.into(),
            label: kind.into(),
            says: "the return type".into(),
            level: Some(Level {
                label: "Fact".into(),
                choices: if matched {
                    vec![LevelChoice {
                        label: "the return type".into(),
                        detail: None,
                        set: if kind == "freebsd" {
                            Pick::from([
                                ("commit".into(), "synthetic-commit".into()),
                                ("file".into(), "synthetic.3".into()),
                                ("line".into(), "42".into()),
                            ])
                        } else {
                            Pick::from([("fact".into(), "return type".into())])
                        },
                        next: None,
                    }]
                } else {
                    vec![]
                },
                picked: 0,
                typed: None,
                none: None,
            }),
        }];
        form.kinds.insert(
            0,
            SourceKind {
                kind: "reading".into(),
                label: "Code I read".into(),
                says: "an address in the image".into(),
                level: Some(Level {
                    label: "image".into(),
                    choices: vec![LevelChoice {
                        label: "libSceTiny.sprx".into(),
                        detail: Some("the function's entry is 0x40".into()),
                        set: Pick::from([
                            ("image".into(), "libSceTiny.sprx".into()),
                            ("at".into(), "0x40".into()),
                        ]),
                        next: None,
                    }],
                    picked: 0,
                    typed: None,
                    none: None,
                }),
            },
        );
        let fake = Fake::new(recording);
        let before = atlas_api::Atlas::revision(&fake);
        let mut choice = SourceChoice::new(of, None);
        choice.form.as_mut().unwrap().prefer(kind);
        choice.read(&fake);
        assert_eq!(choice.source().is_ok(), matched);
        let (kind, words, open) = atlas_ui::components::source_words(&choice);
        let mut panel = Harness::new_ui(move |ui| {
            atlas_ui::blocks::EditPanel::new(
                egui::Id::new("source-test"),
                "Return type",
                atlas_ui::theme::Destination::Header,
            )
            .source(Some(atlas_ui::blocks::SourceRow {
                kind,
                text: &words,
                required: true,
                open,
            }))
            .apply("Apply", None)
            .show(ui);
            use atlas_ui::blocks::step_card::{Primary, Source};
            atlas_ui::blocks::StepCard::new("Return type", "What is its type?", "")
                .source(Some(Source {
                    kind,
                    text: &words,
                    required: true,
                    change: true,
                }))
                .primary(Primary {
                    label: "Set it",
                    why_not: None,
                })
                .show(ui, egui::Id::new("source-card-test"));
        });
        panel.run_steps(2);
        assert_eq!(
            panel
                .get_by_role_and_label(Role::Button, "Apply")
                .accesskit_node()
                .is_disabled(),
            !matched
        );
        assert_eq!(
            panel
                .get_by_role_and_label(Role::Button, "Set it")
                .accesskit_node()
                .is_disabled(),
            !matched
        );
        assert_eq!(
            panel.query_all_by_label(NOTHING_FOUND).next().is_some(),
            !matched
        );

        let mut app = AtlasUi::new(Box::new(fake));
        app.show_tab(Tab::Steps);
        app.sel.function = Some(named(NO_ARGUMENTS));
        let mut h = Harness::builder()
            .with_size(TALL)
            .build_ui_state(|ui, app: &mut AtlasUi| app.ui(ui), app);
        h.run_steps(4);
        h.get_by_role_and_label(Role::Button, "step returns")
            .click();
        h.run_steps(4);
        assert_eq!(has(&h, NOTHING_FOUND), !matched);
        if !matched {
            assert!(h
                .get_by_role_and_label(Role::Button, "Set the return type")
                .accesskit_node()
                .is_disabled());
            assert!(has(&h, "Add a source"));
        }
        let input = h.get_by_role_and_label(Role::TextInput, "type");
        input.click();
        h.run_steps(1);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.run_steps(1);
        h.get_by_role_and_label(Role::TextInput, "type")
            .type_text("uint32_t");
        h.run_steps(4);
        assert_eq!(
            h.get_by_role_and_label(Role::Button, "Set the return type")
                .accesskit_node()
                .is_disabled(),
            !matched
        );
        assert_eq!(has(&h, NOTHING_FOUND), !matched);
        if !matched {
            assert!(has(&h, "Add a source"));
        }
        assert_eq!(h.state().atlas.revision(), before);
    }
}

/// Missing and invalid FreeBSD lines explain the fix. A numeric line is the control.
#[test]
fn an_incomplete_source_says_what_to_type() {
    use atlas_api::{Level, LevelChoice, Pick, SourceKind, Typed};
    use atlas_ui::components::source::SourceChoice;
    let mut recording = Fake::tiny().recording().clone();
    let of = returns_form(NO_ARGUMENTS);
    let form = recording
        .function_views
        .source_forms
        .iter_mut()
        .find(|(key, _)| *key == of)
        .unwrap()
        .1
        .as_mut()
        .unwrap();
    form.reuse.clear();
    form.kinds = vec![SourceKind {
        kind: "freebsd".into(),
        label: "FreeBSD".into(),
        says: "FreeBSD".into(),
        level: Some(Level {
            label: "File".into(),
            picked: 0,
            typed: None,
            none: None,
            choices: vec![LevelChoice {
                label: "sys/kern/syscalls.master".into(),
                detail: None,
                set: Pick::from([
                    ("commit".into(), "synthetic-commit".into()),
                    ("file".into(), "sys/kern/syscalls.master".into()),
                ]),
                next: Some(Box::new(Level {
                    label: "Line".into(),
                    picked: 0,
                    choices: vec![],
                    none: None,
                    typed: Some(Typed {
                        key: "line".into(),
                        label: "the line".into(),
                        cursor: false,
                    }),
                })),
            }],
        }),
    }];
    let fake = Fake::new(recording);
    let mut choice = SourceChoice::new(of, None);
    choice.form.as_mut().unwrap().prefer("freebsd");
    choice.read(&fake);
    let form = choice.form.as_mut().unwrap();
    assert!(form.kind.is_none());
    form.prefer("freebsd");
    assert_eq!(
        form.source().unwrap_err().message,
        "FreeBSD's sys/kern/syscalls.master: type the line"
    );
    for (line, message) in [
        (
            "",
            Some("FreeBSD's sys/kern/syscalls.master: type the line"),
        ),
        (
            "abc",
            Some("FreeBSD's sys/kern/syscalls.master: a line is a number"),
        ),
        ("42", None),
    ] {
        let complete = message.is_none();
        if !line.is_empty() {
            choice
                .form
                .as_mut()
                .unwrap()
                .typed
                .insert("line".into(), line.into());
        }
        assert_eq!(choice.source().is_ok(), complete);
        if let Some(message) = message {
            assert_eq!(
                choice.form.as_ref().unwrap().source().unwrap_err().message,
                message
            );
        }

        let (kind, words, open) = atlas_ui::components::source_words(&choice);
        let mut h = Harness::new_ui(move |ui| {
            atlas_ui::blocks::EditPanel::new(
                egui::Id::new("incomplete-source"),
                "Return type",
                atlas_ui::theme::Destination::Header,
            )
            .source(Some(atlas_ui::blocks::SourceRow {
                kind,
                text: &words,
                required: true,
                open,
            }))
            .apply("Apply", None)
            .show(ui);
        });
        h.run_steps(2);
        assert_eq!(
            h.get_by_role_and_label(Role::Button, "Apply")
                .accesskit_node()
                .is_disabled(),
            !complete
        );
        assert_eq!(
            h.query_all_by_label(message.unwrap_or("no refusal"))
                .next()
                .is_some(),
            !complete
        );
    }
}

/// Pointing at a page uses the same empty-source guidance and gate as the step cards.
#[test]
fn a_page_pointed_at_waits_for_its_source() {
    use atlas_api::{Level, LevelChoice, Pick, SourceKind};
    for matched in [false, true] {
        let mut recording = Fake::tiny().recording().clone();
        let f = named(NO_ARGUMENTS);
        for pages in &mut recording.function_pages {
            if pages.function == f {
                pages.freebsd = None;
            }
        }
        for (g, carry) in &mut recording.function_views.carries {
            if *g == f {
                if let Ok(carry) = carry {
                    carry.matched = None;
                }
            }
        }
        let of = atlas_api::FormFor::Part {
            function: f.clone(),
            part: "freebsd_page".into(),
        };
        let form = recording
            .function_views
            .source_forms
            .iter_mut()
            .find(|(key, _)| *key == of)
            .unwrap()
            .1
            .as_mut()
            .unwrap();
        form.reuse.clear();
        form.kinds = vec![SourceKind {
            kind: "measurement".into(),
            label: "Measurement".into(),
            says: "synthetic fact".into(),
            level: Some(Level {
                label: "Fact".into(),
                choices: if matched {
                    vec![LevelChoice {
                        label: "synthetic fact".into(),
                        detail: None,
                        set: Pick::from([("fact".into(), "synthetic fact".into())]),
                        next: None,
                    }]
                } else {
                    vec![]
                },
                picked: 0,
                typed: None,
                none: None,
            }),
        }];
        let mut app = AtlasUi::new(Box::new(Fake::new(recording)));
        app.sel.function = Some(f);
        app.show_tab(Tab::Freebsd);
        let mut h = Harness::builder()
            .with_size(TALL)
            .build_ui_state(|ui, app: &mut AtlasUi| app.ui(ui), app);
        h.run_steps(4);
        assert!(h
            .get_by_role_and_label(Role::Button, "Use it")
            .accesskit_node()
            .is_disabled());
        h.get_by_role_and_label(Role::TextInput, "Point at a page yourself")
            .click();
        h.run_steps(1);
        h.get_by_role_and_label(Role::TextInput, "Point at a page yourself")
            .type_text("synthetic(3)");

        h.run_steps(4);
        assert_eq!(
            h.get_by_role_and_label(Role::Button, "Use it")
                .accesskit_node()
                .is_disabled(),
            !matched
        );
        // The unanswered step beside the page has its own guidance too.
        assert_eq!(
            h.query_all_by_label(atlas_ui::words::NOTHING_FOUND).count(),
            if matched { 1 } else { 2 },
        );

        if !matched {
            assert!(has(&h, "Add a source"));
            assert!(!has(&h, "change the page's source"));
            h.query_all_by_role_and_label(Role::Button, "Add a source")
                .last()
                .unwrap()
                .click();
            h.run_steps(4);
            assert!(has(&h, "Use this source"));
        }
    }
}

#[test]
fn step_rows_draw_the_shared_labels_and_values_with_a_changed_word_control() {
    use atlas_api::{words, Atlas, StepState};
    let fake = Fake::tiny();
    let f = named("sceTinyTakesPath");
    let steps = fake.steps(fake.revision(), &f).unwrap();
    let h = harness("sceTinyTakesPath");
    let current = words::next_step(&steps, |_| false);
    for (i, step) in steps.steps.iter().enumerate() {
        let state = match (step.state, current == Some(i)) {
            (StepState::Done, _) => StepState::Done,
            (_, true) => StepState::Current,
            (StepState::Current, false) => StepState::Todo,
            (state, false) => state,
        };
        let label = atlas_ui::blocks::step_list::row_label(&words::step_row_label(step));
        let row = h
            .query_all_by_role_and_label(Role::Button, &label)
            .next()
            .unwrap();
        assert!(row
            .value()
            .unwrap()
            .contains(&words::step_row_value(step, state)));
    }
    // Control: change a displayed word in the API input; the real view must follow the
    // shared vocabulary, including its plain-word conversion of "listing" to "assembly".
    let mut recording = fake.recording().clone();
    let changed = recording
        .steps
        .iter_mut()
        .find(|s| s.function == f)
        .unwrap();
    let step = changed.steps.iter_mut().find(|s| s.kind == "name").unwrap();
    let old = atlas_ui::blocks::step_list::row_label(&words::step_row_label(step));
    step.label = "synthetic listing".into();
    let new = atlas_ui::blocks::step_list::row_label(&words::step_row_label(step));
    let mut app = AtlasUi::new(Box::new(Fake::new(recording)));
    app.sel.function = Some(f);
    app.show_tab(Tab::Steps);
    let mut h = harness_sized(app, TALL);
    h.run_steps(4);
    assert!(has(&h, &new));
    assert!(!has(&h, &old));
}
