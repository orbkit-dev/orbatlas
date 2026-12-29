//! ATL-33: the user's guide's screenshots (docs/guide/img/), each made here by egui_kittest over
//! atlas-fake's recordings of the synthetic project (tiny.c: no code of Sony's), in the shell's
//! fixed columns (ATL-55.5), at the window's default size. `cargo xtask screenshots` writes them;
//! every other run holds the committed images to what the tests draw, pixel for pixel. A page that shows
//! an image nobody makes, an image no page shows, and a guide whose text names a NID, an address
//! or an sce function tiny's recordings do not hold all fail. Every check with its control.

mod support;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use atlas_api::{Atlas, FunctionId, Subject, TokenAt};
use atlas_fake::Fake;
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::Key;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use support::{harness_of, images};

/// Set to `write` by `cargo xtask screenshots`: the images are written, not compared.
const WRITE: &str = "ORBATLAS_SCREENSHOTS";

type H = Harness<'static, AtlasUi>;

fn guide() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/guide")
}

fn img() -> PathBuf {
    guide().join("img")
}

// ---- the recordings: tiny's, and tiny's made stale (ATL-12). Nothing else is ever opened here.

fn tiny() -> Fake {
    Fake::tiny()
}

/// tiny's answers with the project and the jobs of tiny's project made stale: the digest note, a
/// library of the store not measured, and the jobs that set them right, over views that show tiny.
fn stale() -> Fake {
    let s = Fake::stale().recording().clone();
    let mut r = Fake::tiny().recording().clone();
    r.recorded_from = s.recorded_from;
    r.project = s.project;
    r.progress = s.progress;
    r.dumps = s.dumps;
    r.jobs = s.jobs;
    Fake::new(r)
}

/// tiny's answers with the project and the jobs of tiny's review project (ATL-51): its pull
/// requests and their reviews, over views that show tiny.
fn reviews() -> Fake {
    let v = Fake::review().recording().clone();
    let mut r = Fake::tiny().recording().clone();
    r.recorded_from = v.recorded_from;
    r.project = v.project;
    r.jobs = v.jobs;
    r.pull_requests = v.pull_requests;
    Fake::new(r)
}

#[test]
fn review_scenarios_keep_the_recorded_open_pull_request_list() {
    let fake = reviews();
    let expected = Fake::review()
        .pull_requests(Fake::review().revision())
        .unwrap();
    assert_eq!(fake.pull_requests(fake.revision()).unwrap(), expected);
    // Control: omitting the review query from the composite fake is a missing recording.
    let mut missing = fake.recording().clone();
    missing.pull_requests = None;
    assert!(Fake::new(missing).pull_requests(fake.revision()).is_err());
}

/// A function of tiny's by the name its C or its list shows.
fn named(name: &str) -> FunctionId {
    let fake = tiny();
    let r = fake.recording();
    r.c.iter()
        .find(|c| c.name == name)
        .map(|c| c.function.clone())
        .or_else(|| {
            r.functions
                .iter()
                .find(|(_, n)| n == name)
                .map(|(f, _)| f.clone())
        })
        .unwrap_or_else(|| panic!("tiny has no function {name}"))
}

/// The first token of `function`'s C labelled `text` whose subject `pick` takes.
fn token(function: &FunctionId, text: &str, pick: impl Fn(&Subject) -> bool) -> TokenAt {
    let fake = tiny();
    let c = fake
        .recording()
        .c
        .iter()
        .find(|c| &c.function == function)
        .expect("its C");
    c.lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| {
            l.tokens.iter().enumerate().find_map(|(j, t)| {
                (t.text == text && t.subject.as_ref().is_some_and(&pick)).then(|| TokenAt {
                    function: function.clone(),
                    line: i,
                    token: j,
                })
            })
        })
        .unwrap_or_else(|| panic!("no token {text}"))
}

// ---- the window and what a person does in it.

/// The window over `fake` in Functions, `function` selected.
fn window(fake: Fake, function: Option<FunctionId>) -> H {
    let mut app = AtlasUi::new(Box::new(fake));
    // The code as the material whatever the step shown first (ATL-55.8): the shots of the
    // manual page show it by the step ([`by_step`]).
    app.show_tab(Tab::Code);
    if let Some(f) = function {
        app.sel.function = Some(f);
    }
    let mut h = harness_of(app);
    h.run_steps(4);
    h
}

/// The window as it opens on `function`: the material by the step shown (ATL-55.8).
fn by_step(fake: Fake, function: FunctionId) -> H {
    let mut app = AtlasUi::new(Box::new(fake));
    app.sel.function = Some(function);
    let mut h = harness_of(app);
    h.run_steps(4);
    h
}

fn show(h: &mut H, tab: Tab) {
    h.state_mut().show_tab(tab);
    h.run_steps(4);
}

fn button(h: &mut H, label: &str) {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .unwrap_or_else(|| panic!("no button {label:?}"))
        .click();
    h.run_steps(4);
}

/// A button of the steps, scrolled into view first, as a person scrolls to it.
fn steps_button(h: &mut H, label: &str) {
    let mut reached = false;
    for _ in 0..80 {
        let shown = support::visible_of(h, Tab::Steps);
        let Some(at) = h
            .query_all_by_role_and_label(Role::Button, label)
            .next()
            .map(|n| n.rect())
        else {
            break;
        };
        if shown.contains_rect(at) {
            reached = true;
            break;
        }
        let up = at.top() < shown.top();
        h.hover_at(shown.center());
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, if up { 40.0 } else { -40.0 }),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::default(),
        });
        h.run_steps(2);
    }
    assert!(reached, "{label:?} is not reached in the steps");
    button(h, label);
}

/// A menu's item by its title, its key's words beside it or not.
fn item(h: &mut H, title: &str) {
    h.query_all_by_label_contains(title)
        .find(|n| n.accesskit_node().role() == Role::Button)
        .unwrap_or_else(|| panic!("no item {title:?}"))
        .click();
    h.run_steps(4);
}

fn click(h: &mut H, label: &str) {
    support::reveal(h, label);
    h.query_all_by_label(label)
        .next()
        .unwrap_or_else(|| panic!("no {label:?} drawn"))
        .click();
    h.run_steps(4);
}

/// The pointer rested on the first node of the C labelled `label`, past the card's delay.
fn rest_on(h: &mut H, label: &str) {
    let code = h
        .state()
        .tab_rect(Tab::Code)
        .expect("the C is in the layout");
    h.query_all_by_label(label)
        .find(|n| code.contains_rect(n.rect()))
        .unwrap_or_else(|| panic!("no {label:?} drawn in the C"))
        .hover();
    h.run_steps(32);
}

/// The token selected and its menu opened, as Enter opens it.
fn menu_of(h: &mut H, at: TokenAt) {
    h.state_mut().sel.token = Some(at);
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(5);
    assert!(h.state().code.menu_open(), "no menu");
}

fn type_into(h: &mut H, field: &str, text: &str) {
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, field).click();
    h.run_steps(1);
    h.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, field)
        .type_text(text);
    h.run_steps(3);
}

// ---- the screenshots, in the order the guide shows them.

/// Board `Main`'s description step: the manual page as the material.
fn s_window() -> H {
    by_step(tiny(), named("sceTinyTakesPath"))
}

/// ATL-55.5: the function list opened by its round button, the evidence folded away for it.
fn s_functions_queue() -> H {
    let mut h = s_window();
    button(
        &mut h,
        &atlas_ui::blocks::shell::show_label("function list"),
    );
    h
}

/// ATL-55.6: a conflict in the queue (board `States`), planted in tiny's answers: the first group.
fn s_functions_conflict() -> H {
    let mut r = Fake::tiny().recording().clone();
    for (q, answer) in &mut r.function_views.lists {
        let (Ok(l), true) = (answer, q.library == "libSceTiny") else {
            continue;
        };
        let moved = l
            .groups
            .iter_mut()
            .find(|g| g.group == "in_progress")
            .and_then(|g| (!g.rows.is_empty()).then(|| g.rows.remove(0)));
        if let Some(mut row) = moved {
            row.contradiction = true;
            row.conflict = Some(atlas_api::ListConflict {
                code: "fewer-than-the-floor".into(),
                precise: "synthetic diagnostic".into(),
                arguments: Some(atlas_api::ArgumentConflict {
                    class: atlas_api::ArgumentClass::Integer,
                    entered: 1,
                    measured: 2,
                    bound: atlas_api::ArgumentBound::Minimum,
                }),
            });
            if let Some(g) = l.groups.iter_mut().find(|g| g.group == "contradicts") {
                g.rows.push(row);
            }
        }
    }
    let mut h = window(Fake::new(r), Some(named("sceTinyTakesPath")));
    button(
        &mut h,
        &atlas_ui::blocks::shell::show_label("function list"),
    );
    h
}

fn s_project() -> H {
    let mut h = window(tiny(), Some(named("sceTinyTakesPath")));
    show(&mut h, Tab::Project);
    h
}

/// ATL-74: the set from both libraries, Later opened on the row of libSceTinyCaller.
fn s_functions_set() -> H {
    let mut h = s_project();
    button(&mut h, "Work on tiny");
    button(&mut h, "Later");
    h
}

fn s_digest_note() -> H {
    let mut h = window(stale(), Some(named("sceTinyTakesPath")));
    show(&mut h, Tab::Project);
    h
}

fn s_store_add_firmware() -> H {
    let mut h = window(stale(), Some(named("sceTinyTakesPath")));
    support::command(&mut h, "Add a firmware dump to the store…");
    type_into(&mut h, "dump directory", "../dump");
    type_into(&mut h, "firmware", "9.00");
    h
}

/// Board `Project`: a library of the store measured in its row, Cancel beside it (ATL-55.10).
fn s_measure() -> H {
    let mut h = window(stale().paced(30), Some(named("sceTinyTakesPath")));
    show(&mut h, Tab::Project);
    button(&mut h, "Measure libSceTinyCaller");
    h.run_steps(20);
    h
}

/// Board `ProjectDialogs`: a new project, its store and the firmware its names are for, in the
/// result's place.
fn s_project_new() -> H {
    let mut h = s_project();
    button(&mut h, atlas_ui::words::OPEN_ANOTHER);
    type_into(&mut h, "new project directory", "fresh");
    type_into(&mut h, "new project store", "../store");
    h
}

/// Board `ProjectDialogs`: another store checked before anything changes, the project's
/// firmware missing from it.
fn s_store_check() -> H {
    let mut r = tiny().recording().clone();
    r.stores.push(atlas_api::Store {
        root: "../other-store".into(),
        groups: vec![atlas_api::StoreGroup {
            group: "ps4/firmware/9.00".into(),
            files: 4,
            bytes: 353520,
        }],
    });
    let mut h = window(Fake::new(r), Some(named("sceTinyTakesPath")));
    show(&mut h, Tab::Project);
    button(&mut h, atlas_ui::words::ANOTHER_STORE);
    type_into(&mut h, "store directory", "../other-store");
    h
}

fn s_steps_take() -> H {
    let mut h = window(tiny(), Some(named("sceTinyPassesSecond")));
    show(&mut h, Tab::Steps);
    h
}

/// Board NoMeasurement: sceTinyTakesMode's argument count, which nothing can still measure.
fn s_steps_no_measurement() -> H {
    let mut h = window(tiny(), Some(named("sceTinyTakesMode")));
    show(&mut h, Tab::Steps);
    assert!(
        h.query_all_by_label("Park it").next().is_some(),
        "the ways on are not drawn"
    );
    h
}

/// ATL-78 follow-up: sceTinyDeviceSize, no argument in registers and at most 3 on the stack, its
/// count offered as the person's reading, 0 typed in, the after-preview's (void).
fn s_steps_stack_open() -> H {
    let mut h = window(tiny(), Some(named("sceTinyDeviceSize")));
    show(&mut h, Tab::Steps);
    assert!(
        h.query_all_by_label("Settle as 0 arguments")
            .next()
            .is_some(),
        "the count 0 is not offered"
    );
    h
}

/// Board Refused: a name typed that does not hash to the NID, refused in the card.
/// ATL-85: sceTinyTakesPath's return type step, A type of its own… taken: the family panel bound
/// to the return in the floating panel, its rows typed, the first taking the call site proposed
/// under it, the second still refused for want of one.
fn s_own_type() -> H {
    use atlas_fake::typed::own;
    use atlas_ui::views::family_panel::{ANOTHER, FAMILY_NOTE};
    let mut h = window(tiny(), Some(named(own::FUNCTION)));
    show(&mut h, Tab::Steps);
    steps_button(&mut h, "step returns");
    button(&mut h, atlas_ui::words::OWN_TYPE_BUTTON);
    type_into(&mut h, "family", own::SET);
    type_into(&mut h, FAMILY_NOTE, own::NOTE);
    for (k, (value, name, note)) in own::ROWS.iter().enumerate() {
        if k > 0 {
            click(&mut h, ANOTHER);
        }
        let n = k + 1;
        type_into(&mut h, &format!("value {n}"), value);
        type_into(&mut h, &format!("name {n}"), name);
        if !note.is_empty() {
            type_into(&mut h, &format!("note {n}"), note);
        }
    }
    h.query_all_by_label_contains("call site in ")
        .find(|n| n.accesskit_node().role() == Role::RadioButton)
        .expect("a call site proposed")
        .click();
    h.run_steps(4);
    h
}

/// Owner, 2026-10-15: the family panel of a type of its own floating over Both, the C and the
/// assembly side by side under it.
fn s_floating_both() -> H {
    let mut h = s_own_type();
    button(&mut h, atlas_ui::MATERIAL_BOTH);
    h
}

/// The same panel over the call sites, open with what was typed in it.
fn s_floating_sites() -> H {
    let mut h = s_own_type();
    show(&mut h, Tab::Sites);
    h
}

/// ATL-86: fnFlagsGate's return type step, A type of its own… taken: the values measured
/// proposed as rows, the first named, each place it is seen a ready source under it.
fn s_own_type_measured() -> H {
    use atlas_fake::typed::values;
    // The function by its NID (tiny names it not): the one whose type of its own has values.
    let function = tiny()
        .recording()
        .function_views
        .fill_ins
        .iter()
        .find(|(_, fill)| {
            fill.as_ref()
                .ok()
                .and_then(|f| f.own.as_ref())
                .is_some_and(|o| !o.values.is_empty())
        })
        .map(|(at, _)| at.function.clone())
        .expect("a return type step with values proposed");
    let mut h = window(tiny(), Some(function));
    show(&mut h, Tab::Steps);
    steps_button(&mut h, "step returns");
    button(&mut h, atlas_ui::words::OWN_TYPE_BUTTON);
    type_into(&mut h, "family", values::SET);
    type_into(&mut h, "name 1", values::NAME);
    assert!(
        h.query_all_by_label_contains("returned at ")
            .any(|n| n.accesskit_node().role() == Role::RadioButton),
        "no place the value is returned proposed"
    );
    h
}

fn s_steps_refused() -> H {
    let mut h = s_steps_take();
    let steps = h.state().tab_rect(Tab::Steps).expect("the steps");
    let field = h
        .query_all_by_role_and_label(Role::TextInput, "name")
        .find(|n| steps.contains_rect(n.rect()))
        .expect("the card's name")
        .rect()
        .center();
    support::press_at(&mut h, field);
    h.event(egui::Event::Text("sceTinyPassesSecondWrong".into()));
    h.run_steps(4);
    steps_button(&mut h, "Set the name");
    support::into_view_of(&mut h, Tab::Steps, "Nothing was saved.");
    assert!(
        h.query_all_by_label("Nothing was saved.").next().is_some(),
        "the refusal is not in the card"
    );
    h
}

/// Board StepVariants: the argument count parked and the rest skipped, ready blocked by it.
fn s_steps_not_ready() -> H {
    let mut h = s_steps_no_measurement();
    steps_button(&mut h, "Park it");
    for _ in 0..4 {
        steps_button(&mut h, "Skip for now");
    }
    assert!(
        h.query_all_by_label(&atlas_ui::blocks::step_card::label("Not ready yet"))
            .next()
            .is_some(),
        "ready is not blocked"
    );
    h
}

/// ATL-76: a function measured with no argument and named with no list: its Not-ready card's one
/// button declares it (void).
fn s_steps_void() -> H {
    let mut h = window(tiny(), Some(named("sceTinyStateGet")));
    show(&mut h, Tab::Steps);
    // The description, the return values and see also skipped, as the card reaches ready.
    for _ in 0..3 {
        steps_button(&mut h, "Skip for now");
    }
    support::into_view_of(&mut h, Tab::Steps, atlas_ui::words::DECLARE_VOID);
    assert!(
        h.query_all_by_label(atlas_ui::words::DECLARE_VOID)
            .next()
            .is_some(),
        "no (void) offered"
    );
    h
}

fn s_evidence() -> H {
    let mut h = window(tiny(), Some(named("sceTinyTakesPath")));
    show(&mut h, Tab::Steps);
    button(&mut h, "step name");
    h
}

fn s_code_summary() -> H {
    window(tiny(), Some(named("fn_ba0")))
}

fn s_code_listing() -> H {
    let mut h = window(tiny(), Some(named("pl1SObUN+Jg")));
    button(&mut h, "Assembly");
    h
}

/// Board `Main` (ATL-55.7): sceTinyPassesSecond on its argument 2's step, every place it is used
/// marked in the C.
fn s_code_argument() -> H {
    let f = named("sceTinyPassesSecond");
    let mut h = window(tiny(), Some(f.clone()));
    let k = h
        .state()
        .atlas
        .steps(h.state().atlas.revision(), &f)
        .expect("its steps")
        .steps
        .iter()
        .position(|s| s.kind == "param" && s.position == Some(1))
        .expect("argument 2");
    h.state_mut().sel.step = Some(k);
    h.run_steps(4);
    h
}

/// Board `Menus`: the menu of an argument of the function worked on: its step, never a write.
fn s_argument_menu() -> H {
    let f = named("sceTinyPassesSecond");
    let mut h = s_code_argument();
    let fake = tiny();
    let c = fake
        .recording()
        .c
        .iter()
        .find(|c| c.function == f)
        .expect("its C")
        .clone();
    let at = c
        .lines
        .iter()
        .enumerate()
        .skip(1)
        .find_map(|(i, l)| {
            l.tokens
                .iter()
                .position(|t| t.text == "param_2")
                .map(|j| TokenAt {
                    function: f.clone(),
                    line: i,
                    token: j,
                })
        })
        .expect("param_2 used");
    menu_of(&mut h, at);
    h
}

/// Board `Local`: a name typed for iVar1, tried on the decompiler, the code its preview.
fn s_local_preview() -> H {
    let mut h = s_customize();
    // The panel's name, not the step card's beside it.
    support::input(&h, "name").click();
    h.run_steps(1);
    h.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
    h.run_steps(1);
    support::input(&h, "name").type_text(&atlas_fake::typed::local(0));
    h.run_steps(6);
    h
}

/// Board `CodePanel`: Find on its first match.
fn s_find() -> H {
    let mut h = window(tiny(), Some(named("sceTinyPassesSecond")));
    h.key_press_modifiers(egui::Modifiers::COMMAND, Key::F);
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, "find")
        .type_text("param_2");
    h.run_steps(4);
    h
}

/// Board `CodePanel` (ATL-59.12): Find over the whole library, what it found listed.
fn s_find_library() -> H {
    let mut h = window(tiny(), Some(named("sceTinyDeviceSize")));
    h.key_press_modifiers(egui::Modifiers::COMMAND, Key::F);
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, "find")
        .type_text("10054");
    h.run_steps(3);
    button(&mut h, atlas_ui::words::WHOLE_LIBRARY);
    h.run_steps(12);
    h
}

/// Board `Menus` (ATL-59.10): every function that touches xRam0000000000010068, in the evidence's
/// place.
fn s_touching() -> H {
    let mut h = window(tiny(), Some(named("sceTinyDeviceSize")));
    support::right_click(&mut h, "xRam0000000000010068");
    button(&mut h, atlas_ui::views::code::EVERY_TOUCH);
    h.run_steps(4);
    h
}

/// Board `Menus`: a line's menu, opened right of its last token.
fn s_line_menu() -> H {
    let f = named("sceTinyTakesPath");
    let mut h = window(tiny(), Some(f.clone()));
    let code = h.state().tab_rect(Tab::Code).expect("the C");
    let at = h
        .query_all_by_label("return")
        .map(|n| n.rect())
        .find(|r| code.contains_rect(*r))
        .expect("the return's line");
    let pos = egui::pos2(at.right() + 160.0, at.center().y);
    h.hover_at(pos);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::default(),
        });
    }
    h.run_steps(6);
    h
}

fn s_token_menu() -> H {
    let f = named("pl1SObUN+Jg");
    let mut h = window(tiny(), Some(f.clone()));
    menu_of(
        &mut h,
        token(&f, "sceTinyTakesMode", |s| {
            matches!(s, Subject::Call { .. })
        }),
    );
    h
}

fn s_call_card() -> H {
    let mut h = window(tiny(), Some(named("pl1SObUN+Jg")));
    rest_on(&mut h, "sceTinyTakesBuffer");
    h
}

fn s_followed() -> H {
    let mut h = s_token_menu();
    button(&mut h, "Follow it");
    h
}

/// ATL-84: sceTinyTakesPath's call sites, by source, the material's Call sites.
fn s_call_sites() -> H {
    let mut h = window(tiny(), Some(named("sceTinyTakesPath")));
    show(&mut h, Tab::Sites);
    h
}

/// ATL-84: a site of the synthetic title clicked: its caller's C beside its assembly, at the
/// call, read only.
fn s_call_sites_caller() -> H {
    let mut h = s_call_sites();
    h.state_mut().sites.search = "CUSA99999".into();
    h.run_steps(4);
    let caller = {
        let a = h.state().atlas.as_ref();
        let sites = a
            .call_sites(a.revision(), &named("sceTinyTakesPath"))
            .expect("recorded");
        sites
            .groups
            .iter()
            .filter(|g| matches!(g.source, atlas_api::SiteSource::Corpus { .. }))
            .flat_map(|g| &g.sites)
            .find(|s| {
                s.opens
                    .as_ref()
                    .is_some_and(|o| a.function_c(a.revision(), o).is_ok())
            })
            .map(atlas_ui::words::site_caller)
            .expect("a title's site recorded with its caller's C")
    };
    button(&mut h, &caller);
    h.run_steps(6);
    h
}

fn s_type_card() -> H {
    let mut h = window(tiny(), Some(named("0s75ZeJXMU0")));
    rest_on(&mut h, "TinyPair");
    h
}

fn s_passed() -> H {
    let f = named("sceTinyPassesFunction");
    let mut h = window(tiny(), Some(f.clone()));
    menu_of(
        &mut h,
        token(&f, "fn_ac0", |s| matches!(s, Subject::Call { .. })),
    );
    h
}

fn s_customize() -> H {
    let f = named("sceTinyPassesSecond");
    let mut h = window(tiny(), Some(f.clone()));
    menu_of(
        &mut h,
        token(&f, "iVar1", |s| matches!(s, Subject::Local { .. })),
    );
    item(&mut h, "Rename or retype…");
    h
}

/// ATL-45: a stack slot used twice, its address passed to calls (tiny_split_slot, which
/// sceTinySplitsSlot calls): its menu's Split… opens its split window, its two ranges, each with
/// its span and inferred type.
fn s_split() -> H {
    let f = tiny()
        .recording()
        .code_views
        .split_panels
        .iter()
        .find(|(_, p)| p.as_ref().is_ok_and(|p| p.ranges.len() == 2))
        .map(|(l, _)| l.function.clone())
        .expect("a slot of two ranges is recorded");
    let mut h = window(tiny(), Some(f.clone()));
    let fake = tiny();
    let c = fake
        .recording()
        .c
        .iter()
        .find(|c| c.function == f)
        .expect("its C")
        .clone();
    let slot = c
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find(|t| {
            t.text.contains("Stack_")
                && matches!(
                    t.subject,
                    Some(Subject::Local {
                        storage: atlas_api::Storage::Stack { .. }
                    })
                )
        })
        .expect("a stack slot")
        .text
        .clone();
    // ATL-49: a selection opens nothing; its menu's Split… opens the window.
    menu_of(
        &mut h,
        token(&f, &slot, |s| matches!(s, Subject::Local { .. })),
    );
    item(&mut h, "Split…");
    assert!(
        h.query_all_by_label(&format!("Split {slot}"))
            .next()
            .is_some(),
        "no split window"
    );
    h
}

/// Board `Palette`: ⌘K with nothing typed: what can be done here, Show and Go to.
fn s_palette() -> H {
    let mut h = window(tiny(), Some(named("sceTinyTakesPath")));
    h.key_press_modifiers(egui::Modifiers::COMMAND, Key::K);
    h.run_steps(4);
    h
}

/// Board `Palette`: a name typed: the functions it finds, their FreeBSD pages, the commands.
fn s_palette_found() -> H {
    let mut h = s_palette();
    h.get_by_role_and_label(Role::TextInput, atlas_ui::blocks::palette::FIELD_NAME)
        .type_text("Takes");
    h.run_steps(6);
    h
}

/// Board `Palette`: the `?` key's shortcut sheet.
fn s_shortcuts() -> H {
    let mut h = window(tiny(), Some(named("sceTinyTakesPath")));
    h.event(egui::Event::Text(atlas_ui::shell::SHEET_KEY.into()));
    h.run_steps(4);
    h
}

/// Board `Saving`: one Take, then the top bar's unsaved edits opened.
fn s_unsaved() -> H {
    let mut h = s_steps_take();
    button(&mut h, "Accept sceTinyPassesSecond");
    button(&mut h, &atlas_ui::blocks::shell::unsaved_words(1));
    h
}

/// Board `Saving`: Discard all…, the one place that asks twice.
fn s_discard() -> H {
    let mut h = s_unsaved();
    button(&mut h, atlas_ui::blocks::saving::DISCARD_ALL);
    h
}

/// Board `States`: a function whose measurements are missing (planted: its steps and its C taken
/// out of tiny's answers).
fn s_cannot_show() -> H {
    let mut r = tiny().recording().clone();
    let f = named("sceTinyTakesPath");
    r.steps.retain(|s| s.function != f);
    r.c.retain(|c| c.function != f);
    window(Fake::new(r), Some(f))
}

/// Board `States`: a search that finds nothing, and the names close to it.
fn s_no_match() -> H {
    let mut h = window(tiny(), Some(named("sceTinyTakesPath")));
    button(
        &mut h,
        &atlas_ui::blocks::shell::show_label("function list"),
    );
    type_into(&mut h, atlas_ui::views::functions::SEARCH, xtask_no_match());
    h.run_steps(4);
    h
}

/// The search tiny's recordings answer with nothing (xtask record's NO_MATCH).
fn xtask_no_match() -> &'static str {
    "Tkaes"
}

/// Board `Firmware`: 9.00 planted beside 11.00, compared while sceTinyPassesSecond is named.
fn s_firmware_compare() -> H {
    let mut h = window(
        support::firmware::two_firmwares(),
        Some(named("sceTinyPassesSecond")),
    );
    h.state_mut().version.as_mut().expect("a version").compare =
        Some(support::firmware::OTHER.into());
    h.run_steps(6);
    h
}

/// Board `Firmware`: 9.00 read, its functions marked.
fn s_firmware_reading() -> H {
    let mut h = window(
        support::firmware::two_firmwares(),
        Some(named("sceTinyPassesSecond")),
    );
    button(&mut h, "libSceTiny · PS4 11.00");
    let other = format!(
        "{} {}",
        support::firmware::OTHER,
        atlas_ui::words::OTHER_FIRMWARE
    );
    h.query_all_by_label(&other)
        .next()
        .expect("9.00 offered")
        .click();
    h.run_steps(3);
    h.key_press(Key::Escape);
    h.run_steps(6);
    h
}

fn s_canary_folded() -> H {
    window(tiny(), Some(named("sceTinyCanary")))
}

fn s_canary_compiler() -> H {
    let mut h = s_canary_folded();
    support::command(&mut h, "The compiler's folded code");
    h
}

/// Board `Errors`: FreeBSD's page on demand, in the evidence column's place.
fn s_freebsd() -> H {
    let mut h = by_step(tiny(), named("sceTinyErrnoWrapper"));
    step_of(&mut h, "errors");
    show(&mut h, Tab::Freebsd);
    h
}

/// Board `Errors`: an errno-wrapper's ERRORS filled on the manual page.
fn s_errors() -> H {
    let mut h = by_step(tiny(), named("sceTinyErrnoWrapper"));
    step_of(&mut h, "errors");
    h
}

/// Board `Errors`: no FreeBSD page matches, and the two ways on.
fn s_freebsd_none() -> H {
    let mut h = by_step(tiny(), named("sceTinyTakesMode"));
    show(&mut h, Tab::Freebsd);
    h
}

/// Board `Assembly`: the C and the assembly side by side.
fn s_assembly_both() -> H {
    let mut h = by_step(tiny(), named("sceTinyErrnoWrapper"));
    step_of(&mut h, "errors");
    button(&mut h, atlas_ui::MATERIAL_BOTH);
    let lea = h
        .query_all_by_label("lea")
        .next()
        .expect("an instruction")
        .rect();
    h.hover_at(lea.center());
    h.query_all_by_label("lea").next().expect("drawn").click();
    h.run_steps(6);
    h
}

/// The step `kind` of the function shown, as its row in the step list picks it.
fn step_of(h: &mut H, kind: &str) {
    let app = h.state();
    let f = app.sel.function.clone().expect("a function");
    let i = app
        .atlas
        .steps(app.atlas.revision(), &f)
        .expect("its steps")
        .steps
        .iter()
        .position(|s| s.kind == kind)
        .expect(kind);
    h.state_mut().sel.step = Some(i);
    h.run_steps(6);
}

fn s_header() -> H {
    let mut h = window(tiny(), Some(named("sceTinyTakesPath")));
    show(&mut h, Tab::Header);
    h
}

/// Board `Header`: a partial declaration selected, why its line says less, and its next step.
fn s_header_partial() -> H {
    let mut h = s_header();
    click(&mut h, "declaration sceTinyTakesMode");
    h
}

/// ATL-55.9, board `Structures`: TinyObject at its split step, the queue folded to its rail.
fn s_structures_api() -> H {
    let mut h = window(tiny(), Some(named("sceTinyTakesPath")));
    h.state_mut().sel.layout = Some("libSceTiny:pl1SObUN+Jg:arg0".into());
    show(&mut h, Tab::Structures);
    h.run_steps(4);
    h
}

/// ATL-55.9, board `FieldMenu`: TinyObject's field at +8, its menu open.
fn s_structures_menu() -> H {
    let mut h = s_structures_api();
    support::right_click(&mut h, "field +0x08");
    h
}

/// ATL-55.9, board `FieldMenu`: the field at +0 named in its panel, a type that does not fit it
/// refused beside it.
fn s_structures_field() -> H {
    let mut h = s_structures_api();
    support::right_click(&mut h, "field +0x00");
    button(&mut h, "Name and type it…");
    type_into(&mut h, "name", "flags");
    type_into(&mut h, "type", "const char *");
    h
}

/// ATL-55.9, board `FieldMenu`: what kind of structure TinyObject is.
fn s_structures_kind() -> H {
    let mut h = s_structures_api();
    button(&mut h, atlas_ui::views::structures::KIND_BUTTON);
    h
}

/// ATL-55.9, board `ModuleState`: this image's TinyPair, moved here from Structures, its second
/// field clicked and being retyped `int` in its panel: its size from the type.
fn s_structures_image() -> H {
    let mut h = window(tiny(), Some(named("sceTinyTakesPath")));
    // As a type card's Edit structure opens it.
    h.state_mut().sel.edit_image_structure("TinyPair");
    h.run_steps(4);
    click(&mut h, "field +0x08");
    type_into(&mut h, "type", "int");
    h
}

/// ATL-55.9, board `ModuleState`: what Module state lists, its queue open.
fn s_module_state() -> H {
    let mut h = window(tiny(), Some(named("sceTinyTakesPath")));
    show(&mut h, Tab::ModuleState);
    h.state_mut().queue.turn(true);
    h.run_steps(4);
    h
}

/// ATL-55.9, board `Ranges`: a stretch with no name, its one question with three answers.
fn s_module_state_range() -> H {
    let mut h = window(tiny(), Some(named("sceTinyTakesPath")));
    h.state_mut()
        .module_state
        .open(atlas_ui::views::module_state::Item::Range(0x10030, 0x10040));
    show(&mut h, Tab::ModuleState);
    h
}

/// ATL-55.9, board `Ranges`: memory a function hands out, which belongs in a header.
fn s_module_state_header() -> H {
    let mut h = window(tiny(), Some(named("sceTinyTakesPath")));
    h.state_mut()
        .module_state
        .open(atlas_ui::views::module_state::Item::Range(0x10024, 0x1002c));
    show(&mut h, Tab::ModuleState);
    h
}

/// Owner, 2026-10-15: a structure laid over a pointer and left with no instance and no field
/// (planted, support::leftover), its removal asked in the result.
fn s_module_state_remove() -> H {
    let mut h = window(
        Fake::new(support::leftover::recording()),
        Some(named("sceTinyTakesPath")),
    );
    h.state_mut()
        .module_state
        .open(atlas_ui::views::module_state::Item::Structure(
            support::leftover::LEFT.into(),
        ));
    show(&mut h, Tab::ModuleState);
    button(&mut h, atlas_ui::views::module_state::REMOVE_STRUCTURE);
    h
}

/// Owner, 2026-10-15: the variable at the pointer's bytes (planted, support::leftover) retyped a
/// pointer to a structure in its panel.
fn s_module_state_global() -> H {
    let mut h = window(
        Fake::new(support::leftover::recording()),
        Some(named("sceTinyTakesPath")),
    );
    h.state_mut()
        .module_state
        .open(atlas_ui::views::module_state::Item::Global(
            support::leftover::HANDLE_AT,
        ));
    show(&mut h, Tab::ModuleState);
    button(&mut h, atlas_ui::views::module_state::RENAME_GLOBAL);
    type_into(&mut h, "type", atlas_fake::typed::VARIABLE_POINTER);
    h
}

/// Typed into the box `field` of the floating panel, as a person types it.
fn type_in_panel(h: &mut H, field: &str, text: &str) {
    h.run_steps(2);
    support::input(h, field).click();
    h.run_steps(1);
    h.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
    h.run_steps(1);
    support::input(h, field).type_text(text);
    h.run_steps(3);
}

/// Owner, 2026-10-16: Name… on sceTinyStateSet's datum, A variable of its own, named and typed
/// (support::pointer's recording, the make edit planted).
fn name_variable(at: &str, ty: &str) -> H {
    use support::pointer::state_set;
    let mut h = window(Fake::new(support::pointer::recording()), Some(state_set()));
    menu_of(
        &mut h,
        token(&state_set(), at, |s| matches!(s, Subject::Global { .. })),
    );
    button(&mut h, "Name…");
    click(&mut h, "A variable of its own");
    type_in_panel(&mut h, "name", atlas_fake::typed::VARIABLE);
    type_in_panel(&mut h, "type", ty);
    h
}

/// A type the decompiler is told nothing of, said under the type field.
fn s_global_unknown_type() -> H {
    name_variable(support::pointer::STATE, atlas_fake::typed::VARIABLE_UNTOLD)
}

/// A pointer to a structure the image has not: the box that makes it.
fn s_global_pointer() -> H {
    name_variable(
        support::pointer::WIDE,
        &format!("{} *", atlas_fake::typed::POINTEE),
    )
}

/// Name this field of TinyHandleState… from the datum's menu (planted, support::pointer), named.
fn s_global_field_of() -> H {
    use support::pointer::{state_set, STATE};
    let mut h = window(Fake::new(support::pointer::recording()), Some(state_set()));
    menu_of(
        &mut h,
        token(&state_set(), STATE, |s| matches!(s, Subject::Global { .. })),
    );
    button(&mut h, &support::pointer::field_label());
    type_in_panel(&mut h, "name", atlas_fake::typed::GLOBAL_FIELD);
    h
}

/// The structure made with the global that points to it (tiny's recorded make edit at 0x10038),
/// in Module state, a field added at +0x8.
fn s_module_state_pointed() -> H {
    let r = tiny().recording().clone();
    let make = r
        .commands
        .iter()
        .find_map(|(e, _)| {
            matches!(
                e,
                atlas_api::Edit::GlobalVariable {
                    structure: Some(_),
                    at: 0x10038,
                    ..
                }
            )
            .then(|| e.clone())
        })
        .expect("the make edit is recorded");
    let mut h = window(Fake::new(r), Some(named("sceTinyTakesPath")));
    let against = h.state().atlas.revision();
    h.state_mut()
        .atlas
        .command(atlas_api::Command {
            against,
            edit: make,
        })
        .expect("made");
    h.state_mut()
        .module_state
        .open(atlas_ui::views::module_state::Item::Structure(
            atlas_fake::typed::POINTEE.into(),
        ));
    show(&mut h, Tab::ModuleState);
    button(&mut h, atlas_ui::views::module_state::ADD_FIELD);
    type_in_panel(&mut h, "offset", "0x8");
    type_in_panel(&mut h, "name", atlas_fake::typed::GLOBAL_FIELD);
    type_in_panel(&mut h, "size", "8");
    h
}

/// ATL-55.9, board `Constants`: clock_gettime's first argument, the first of the queue, at its
/// names step.
fn s_constants() -> H {
    let mut h = window(tiny(), Some(named("sceTinyTakesMode")));
    show(&mut h, Tab::Constants);
    h
}

/// ATL-55.9, board `Family`: a family from FreeBSD's headers, the header picked by the person,
/// in the evidence's place.
fn s_constants_family() -> H {
    let mut h = s_constants();
    button(&mut h, atlas_ui::views::constants::MY_OWN);
    button(&mut h, "From a FreeBSD header");
    h
}

/// ATL-55.9, board `Family`: names of one's own for sceTinyTakesMode's argument, the value no
/// name covers in its first row.
fn s_constants_own() -> H {
    let mut h = s_constants();
    h.state_mut().queue.turn(true);
    h.run_steps(4);
    button(&mut h, "sceTinyTakesMode · argument 1");
    h.state_mut().queue.turn(false);
    h.run_steps(4);
    h
}

/// Owner, 2026-10-15: clockid's value of one's own, 16, clicked: the family panel in the floating
/// window, its row filled to be changed in place.
fn s_constants_edit_value() -> H {
    let mut h = window(tiny(), Some(named("sceTinyTakesMode")));
    h.state_mut().constants.open_family("clockid");
    show(&mut h, Tab::Constants);
    click(&mut h, "field 16");
    h
}

/// decision-24: clockid renamed in its panel, the new name typed, what follows it said.
fn s_constants_rename() -> H {
    use atlas_ui::views::family_panel::{NEW_NAME, RENAME_IT};
    let mut h = window(tiny(), Some(named("sceTinyTakesMode")));
    h.state_mut().constants.open_family("clockid");
    show(&mut h, Tab::Constants);
    button(&mut h, RENAME_IT);
    h.get_by_role_and_label(Role::TextInput, NEW_NAME).click();
    h.run_steps(1);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, NEW_NAME)
        .type_text("SceTinyClock");
    h.run_steps(4);
    h
}

/// decision-24: a type of its own made from sceTinyTakesPath's return type step, in Constants:
/// where its names apply lists what the function returns, typed as it.
fn s_constants_typed() -> H {
    let own = Fake::tiny()
        .recording()
        .commands
        .iter()
        .find_map(|(e, r)| match (e, r) {
            (
                atlas_api::Edit::ConstantOwn {
                    set, of: Some(_), ..
                },
                Ok(_),
            ) if set == atlas_fake::typed::own::SET => Some(e.clone()),
            _ => None,
        })
        .expect("the type of its own recorded");
    let mut h = window(tiny(), Some(named("sceTinyTakesPath")));
    let against = h.state().atlas.revision();
    h.state_mut()
        .atlas
        .command(atlas_api::Command { against, edit: own })
        .expect("made");
    h.state_mut()
        .constants
        .open_family(atlas_fake::typed::own::SET);
    show(&mut h, Tab::Constants);
    h
}

fn s_name_it() -> H {
    let f = named("sceTinyDeviceSize");
    let mut h = window(tiny(), Some(f.clone()));
    menu_of(
        &mut h,
        token(&f, "xRam0000000000010068", |s| {
            matches!(s, Subject::Global { .. })
        }),
    );
    button(&mut h, "Name…");
    h
}

/// A function named before its return type: its library is not written now, said as work not
/// finished in the result panel; a save refuses names/ for it, as atlas-app's report says it
/// (planted over tiny's answers).
fn s_not_finished_result() -> H {
    let f = named("sceTinyPassesSecond");
    let fault = atlas_api::SaveFault {
        function: Some(f.clone()),
        name: Some("sceTinyPassesSecond".into()),
        step: Some("returns".into()),
        position: None,
        code: "missing-returns".into(),
        message: "a return type is required".into(),
        unfinished: true,
    };
    let mut r = tiny().recording().clone();
    // What the result says once the name is taken: the after-preview of the name's edit.
    for (e, p) in r.edit_previews.iter_mut() {
        if let (atlas_api::Edit::FunctionName { function, .. }, Ok(p)) = (e, p.as_mut()) {
            if *function == f {
                let why = "names/libSceTiny.yaml conflicts with measured/libSceTiny.json";
                p.after.written = atlas_api::Written {
                    header: Some(why.into()),
                    manual: Some(why.into()),
                    when_applied: false,
                    faults: vec![fault.clone()],
                };
            }
        }
    }
    r.save_refused = vec![atlas_api::FileRefused {
        library: "libSceTiny".into(),
        file: "names".into(),
        platform: None,
        path: "names/libSceTiny.yaml".into(),
        why: "not saved names/libSceTiny.yaml".into(),
        changed_on_disk: false,
        faults: vec![fault],
        edit: Some(0),
    }];
    let mut h = window(Fake::new(r), Some(f));
    show(&mut h, Tab::Steps);
    button(&mut h, "Accept sceTinyPassesSecond");
    h
}

/// [`s_not_finished_result`], then saved: the save refuses names/ for the step not done.
fn s_not_finished() -> H {
    let mut h = s_not_finished_result();
    support::command(&mut h, "Save");
    h.run_steps(4);
    h
}

fn s_quit() -> H {
    let mut h = s_steps_take();
    button(&mut h, "Accept sceTinyPassesSecond");
    support::command(&mut h, "Quit");
    h
}

/// `pr` reviewed from the palette's Review a pull request…, which asks for it in Review's queue; its
/// review runs in its row there (ATL-55.10).
fn reviewed(pr: &str) -> H {
    reviewed_over(reviews(), pr)
}

/// pr/name's function given the shape of a function a model describes (board `ReviewFunction`),
/// every value invented: an internal function first named by the pull request, its arguments,
/// locals and globals beside the base decompiler's guesses, entry-internal fields the table
/// leaves out, a naming warning, reasons left open, and complete C longer than the column.
fn described(review: &mut atlas_fake::ReviewRecord) {
    use atlas_api::{
        CodeLine, ComparedLine, ModelRun, ReviewChoice, ReviewChoiceKind as K, ReviewChoiceSource,
        ReviewOpenItem, Source, Token, TokenKind,
    };
    let functions = review.functions.as_mut().expect("pr/name's functions");
    let function = &mut functions[0];
    let was = function.id.clone();
    function.id.function.function = "fn_3f0".into();
    function.name = "read_sample_state".into();
    function.summary.name = true;
    function.summary.prototype = true;
    function.summary.locals = 3;
    function.summary.globals = 2;
    function.open_items = Some(3);
    function.model_run = Some(ModelRun {
        model: "example/model".into(),
        escalations: vec![],
    });
    let id = function.id.clone();
    let (_, detail) = review
        .function_details
        .iter_mut()
        .find(|(f, _)| *f == was)
        .expect("pr/name's function detail");
    let detail = detail.as_mut().expect("its detail");
    let model = |at: &str, insn: &str| ReviewChoiceSource {
        source: Source::ModelReading {
            model: "example/model".into(),
            image: "libSceTiny.sprx".into(),
            at: at.into(),
            insn: insn.into(),
        },
        parts: vec!["name".into()],
        recorded: "{}".into(),
    };
    let person = ReviewChoiceSource {
        source: Source::Reading {
            corpus: None,
            image: "libSceTiny.sprx".into(),
            at: "0x3f0".into(),
        },
        parts: vec!["name".into()],
        recorded: "{}".into(),
    };
    let choice = |entry: &str,
                  field: &str,
                  kind: K,
                  after: &str,
                  guess: Option<&str>,
                  source: Option<ReviewChoiceSource>| ReviewChoice {
        entry: entry.into(),
        function: (!matches!(kind, K::Global { .. })).then(|| id.clone()),
        field: field.into(),
        kind,
        before: None,
        after: Some(after.into()),
        sources: source.into_iter().collect(),
        before_sources: vec![],
        guess: guess.map(str::to_string),
        warnings: vec![],
        identifier: None,
        identifier_lines: vec![],
        identifier_tokens: vec![],
        evidence_lines: vec![],
    };
    let param = |p| K::Parameter { position: p };
    let local = |s: &str| K::Local {
        storage: format!("0x3f0 {s} None"),
    };
    let global = |a: &str| K::Global { address: a.into() };
    let mut choices = vec![
        choice(
            "0x3f0",
            "name",
            K::Name,
            "read_sample_state",
            Some("fn_3f0"),
            Some(person),
        ),
        choice("0x3f0", "address", K::Other, "0x3f0", None, None),
        choice(
            "0x3f0",
            "returns",
            K::Returns,
            "int32_t",
            Some("int32_t"),
            Some(model("0x3f0", "push rbp")),
        ),
        choice(
            "0x3f0",
            "params.0.name",
            param(0),
            "port",
            Some("param_1"),
            Some(model("0x3f4", "mov r14d, edi")),
        ),
        choice(
            "0x3f0",
            "params.0.type",
            param(0),
            "uint8_t",
            Some("uint8_t"),
            Some(model("0x3f4", "mov r14d, edi")),
        ),
        choice(
            "0x3f0",
            "params.1.name",
            param(1),
            "data",
            Some("param_2"),
            Some(model("0x3f7", "mov rbx, rsi")),
        ),
        choice(
            "0x3f0",
            "params.1.type",
            param(1),
            "void *",
            Some("xunknown1 (*) [32]"),
            Some(model("0x3f7", "mov rbx, rsi")),
        ),
        choice("0x3f0", "params", K::Other, "2", None, None),
    ];
    for (storage, name, ty, guess, guess_ty, at, insn) in [
        (
            "RAX from 0x4ca",
            "status",
            "int32_t",
            "iVar2",
            "int",
            "0x4ca",
            "call 0x600",
        ),
        (
            "stack -0xf4",
            "out_value",
            "uint32_t",
            "uStack_f4",
            "undefined4",
            "0x41c",
            "mov dword ptr [rbp-0xf4], 0",
        ),
        (
            "stack -0xd0",
            "raw_time",
            "uint64_t",
            "uStack_d0",
            "undefined8",
            "0x523",
            "mov rax, qword ptr [rbp-0xd0]",
        ),
    ] {
        let key = format!("0x3f0 {storage} None");
        choices.push(choice(
            &key,
            "function",
            local(storage),
            "0x3f0",
            None,
            None,
        ));
        choices.push(choice(
            &key,
            "name",
            local(storage),
            name,
            Some(guess),
            Some(model(at, insn)),
        ));
        choices.push(choice(
            &key,
            "type",
            local(storage),
            ty,
            Some(guess_ty),
            Some(model(at, insn)),
        ));
    }
    for (at, name, guess, insn, warning) in [
        (
            "0x10038",
            "g_sampleReady",
            "DAT_00010038",
            "cmp dword ptr [0x10038], 0",
            Some("breaks g_snake_case; use g_sample_ready"),
        ),
        (
            "0x1003c",
            "g_sample_fd",
            "DAT_0001003c",
            "mov edi, dword ptr [0x1003c]",
            None,
        ),
    ] {
        choices.push(choice(at, "at", global(at), at, None, None));
        let mut named = choice(
            at,
            "name",
            global(at),
            name,
            Some(guess),
            Some(model(at, insn)),
        );
        named.warnings = warning.into_iter().map(str::to_string).collect();
        choices.push(named);
        choices.push(choice(
            at,
            "type",
            global(at),
            "int32_t",
            None,
            Some(model(at, insn)),
        ));
    }
    let body = [
        "int32_t read_sample_state(uint8_t port, void *data)",
        "",
        "{",
        "  int32_t status;",
        "  uint32_t out_value;",
        "  uint64_t raw_time;",
        "",
        "  out_value = 0;",
        "  if (g_sampleReady == 0) {",
        "    sample_init();",
        "  }",
        "  if (data == NULL) {",
        "    return -1;",
        "  }",
        "  status = -2;",
        "  if (port < 4) {",
    ];
    let mut text: Vec<String> = body.iter().map(|l| l.to_string()).collect();
    for i in 0..30 {
        text.push(format!(
            "    ((uint8_t *)data)[{i}] = (uint8_t)(raw_time >> {});",
            i % 8
        ));
    }
    text.extend(
        [
            "    status = sample_read(g_sample_fd, &out_value, &raw_time);",
            "  }",
            "  return status;",
            "}",
        ]
        .map(str::to_string),
    );
    let at_line = |needle: &str| text.iter().position(|l| l.contains(needle));
    detail.after_c = text
        .iter()
        .enumerate()
        .map(|(i, line)| CodeLine {
            tokens: vec![Token {
                text: line.clone(),
                kind: if i == 0 {
                    TokenKind::Type
                } else {
                    TokenKind::Syntax
                },
                said: None,
                subject: None,
                value: None,
            }],
            calls: vec![],
            addresses: vec![],
        })
        .collect();
    for choice in &mut choices {
        let needle = choice.after.clone().unwrap_or_default();
        if last_is_name(&choice.field) {
            if let Some(line) = at_line(&needle) {
                choice.identifier_lines = vec![line];
                choice.evidence_lines = vec![line];
            }
        }
    }
    detail.before_name = Some("fn_3f0".into());
    detail.before_c = vec!["int32_t fn_3f0(uint8_t param_1, xunknown1 (*param_2) [32])".into()];
    detail.c_rows = text
        .iter()
        .map(|line| ComparedLine {
            here: Some(line.clone()),
            there: Some(line.clone()),
            differs: false,
        })
        .collect();
    detail.choices = choices;
    detail.renamed = vec![];
    let reason = |at: &str, insn: &str| vec![model(at, insn)];
    detail.open_items = vec![
        ReviewOpenItem {
            written: None,
            stale: None,
            key: "documentation".into(),
            reason: "A documentation pass comes later.".into(),
            sources: vec![],
            open: Some(true),
        },
        ReviewOpenItem {
            written: None,
            stale: None,
            key: "local:axVar4".into(),
            reason: "A vector temporary without register or stack storage.".into(),
            sources: reason("0x454", "vxorps xmm0, xmm0, xmm0"),
            open: Some(true),
        },
        ReviewOpenItem {
            written: None,
            stale: None,
            key: "local:pcVar1".into(),
            reason: "An unreachable trap temporary after the stack check.".into(),
            sources: reason("0x568", "call 0x700"),
            open: Some(true),
        },
    ];
    detail.notes.clear();
    for (f, _) in &mut review.function_details {
        if *f == was {
            *f = id.clone();
        }
    }
}

/// Whether a choice's field is an entry's name.
fn last_is_name(field: &str) -> bool {
    field.rsplit('.').next() == Some("name")
}

/// Board `ReviewFunction` over [`described`]: the heading, the compact choices and what is left
/// open, the result below them.
fn s_review_function() -> H {
    let v = Fake::review().recording().clone();
    let mut r = Fake::tiny().recording().clone();
    r.recorded_from = v.recorded_from;
    r.project = v.project;
    r.pull_requests = v.pull_requests;
    r.jobs = v.jobs;
    for (job, answer) in &mut r.jobs {
        if matches!(job, atlas_api::Job::Review { pr } if pr == "pr/name") {
            described(answer.as_mut().unwrap().review.as_mut().unwrap());
        }
    }
    reviewed_over(Fake::new(r), "pr/name")
}

/// One local's row selected: the C, scrolled to, fills the column, its evidence line marked.
fn s_review_function_code() -> H {
    let mut h = s_review_function();
    h.get_by_label("Review choice 0x3f0 stack -0xf4 None · name")
        .click();
    h.run_steps(6);
    h
}

fn reviewed_over(fake: Fake, pr: &str) -> H {
    let mut h = window(fake, Some(named("sceTinyTakesPath")));
    support::command(&mut h, "Review a pull request…");
    type_into(&mut h, atlas_ui::words::REVIEW_FIELD, pr);
    button(&mut h, atlas_ui::words::REVIEW_START);
    for _ in 0..400 {
        if h.state().jobs.ended.is_some() {
            break;
        }
        h.run_steps(1);
    }
    h.run_steps(6);
    h
}

fn s_review() -> H {
    reviewed("pr/contradiction")
}

fn s_review_change() -> H {
    let mut h = reviewed("pr/name");
    button(&mut h, atlas_ui::words::TAB_C);
    h
}

/// ATL-72: Review what I changed, from the palette: the working tree against HEAD, ready to commit,
/// what it changes by library, and the commit with its message.
fn s_review_mine() -> H {
    let mut h = window(reviews(), Some(named("sceTinyTakesPath")));
    support::command(&mut h, atlas_ui::words::REVIEW_MINE);
    for _ in 0..400 {
        if h.state().jobs.ended.is_some() {
            break;
        }
        h.run_steps(1);
    }
    h.run_steps(6);
    h
}

/// ATL-72: the commit made from it, shown in the review.
fn s_review_committed() -> H {
    let mut h = s_review_mine();
    button(&mut h, atlas_ui::words::COMMIT);
    for _ in 0..400 {
        if !h.state().jobs.running() {
            break;
        }
        h.run_steps(1);
    }
    h.run_steps(6);
    h
}

/// `edit` applied as its view applies it.
fn applied(h: &mut H, edit: atlas_api::Edit) {
    let against = h.state().atlas.revision();
    h.state_mut()
        .atlas
        .command(atlas_api::Command { against, edit })
        .unwrap_or_else(|r| panic!("{r}"));
    h.run_steps(6);
}

fn noted(function: &str) -> atlas_api::Edit {
    atlas_api::Edit::Note {
        function: named(function),
        text: atlas_fake::typed::NOTE.into(),
    }
}

/// A person's note at the foot of the steps, and its mark on the function's row of the queue.
fn s_function_note() -> H {
    let mut h = s_window();
    applied(&mut h, noted("sceTinyTakesPath"));
    button(
        &mut h,
        &atlas_ui::blocks::shell::show_label("function list"),
    );
    // The steps scrolled to their foot, low in the column (the result above scrolls on its own).
    let label = atlas_ui::words::notes::EDIT;
    for _ in 0..80 {
        let shown = support::visible_of(&h, Tab::Steps);
        let at = h
            .query_all_by_role_and_label(Role::Button, label)
            .next()
            .map(|n| n.rect());
        if at.is_some_and(|r| shown.contains_rect(r)) {
            break;
        }
        h.hover_at(egui::pos2(shown.center().x, shown.bottom() - 30.0));
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -40.0),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::default(),
        });
        h.run_steps(2);
    }
    h
}

/// The palette's Functions with a note: one ready, one not.
fn s_palette_notes() -> H {
    let mut h = window(tiny(), Some(named("sceTinyPassesSecond")));
    applied(
        &mut h,
        atlas_api::Edit::Ready {
            function: named("sceTinyTakesPath"),
            ready: true,
        },
    );
    applied(&mut h, noted("sceTinyTakesPath"));
    applied(&mut h, noted("sceTinyTakesMode"));
    support::command(&mut h, atlas_ui::words::notes::LIST);
    h.run_steps(4);
    h
}

/// How a screenshot is made: the window, brought to what it shows.
type Make = fn() -> H;

/// Every screenshot: its file's name under docs/guide/img/, and how it is made.
const SHOTS: &[(&str, Make)] = &[
    ("window", s_window),
    ("functions-queue", s_functions_queue),
    ("functions-conflict", s_functions_conflict),
    ("palette", s_palette),
    ("palette-found", s_palette_found),
    ("palette-notes", s_palette_notes),
    ("shortcuts", s_shortcuts),
    ("project", s_project),
    ("functions-set", s_functions_set),
    ("digest-note", s_digest_note),
    ("store-add-firmware", s_store_add_firmware),
    ("measure", s_measure),
    ("project-new", s_project_new),
    ("store-check", s_store_check),
    ("steps-take", s_steps_take),
    ("steps-no-measurement", s_steps_no_measurement),
    ("steps-stack-open", s_steps_stack_open),
    ("own-type", s_own_type),
    ("own-type-measured", s_own_type_measured),
    ("floating-both", s_floating_both),
    ("floating-sites", s_floating_sites),
    ("steps-refused", s_steps_refused),
    ("steps-not-ready", s_steps_not_ready),
    ("steps-void", s_steps_void),
    ("function-note", s_function_note),
    ("evidence", s_evidence),
    ("code-summary", s_code_summary),
    ("code-listing", s_code_listing),
    ("code-argument", s_code_argument),
    ("argument-menu", s_argument_menu),
    ("token-menu", s_token_menu),
    ("call-card", s_call_card),
    ("followed", s_followed),
    ("call-sites", s_call_sites),
    ("call-sites-caller", s_call_sites_caller),
    ("type-card", s_type_card),
    ("passed", s_passed),
    ("customize", s_customize),
    ("local-preview", s_local_preview),
    ("split", s_split),
    ("find", s_find),
    ("find-library", s_find_library),
    ("touching", s_touching),
    ("line-menu", s_line_menu),
    ("canary-folded", s_canary_folded),
    ("canary-compiler", s_canary_compiler),
    ("freebsd", s_freebsd),
    ("errors", s_errors),
    ("freebsd-none", s_freebsd_none),
    ("assembly-both", s_assembly_both),
    ("header", s_header),
    ("header-partial", s_header_partial),
    ("structures-api", s_structures_api),
    ("structures-menu", s_structures_menu),
    ("structures-field", s_structures_field),
    ("structures-kind", s_structures_kind),
    ("structures-image", s_structures_image),
    ("module-state", s_module_state),
    ("module-state-range", s_module_state_range),
    ("module-state-header", s_module_state_header),
    ("module-state-remove", s_module_state_remove),
    ("module-state-global", s_module_state_global),
    ("module-state-pointed", s_module_state_pointed),
    ("constants", s_constants),
    ("constants-family", s_constants_family),
    ("constants-value", s_constants_own),
    ("constants-edit-value", s_constants_edit_value),
    ("constants-rename", s_constants_rename),
    ("constants-typed", s_constants_typed),
    ("name-it", s_name_it),
    ("global-unknown-type", s_global_unknown_type),
    ("global-pointer", s_global_pointer),
    ("global-field-of", s_global_field_of),
    ("review", s_review),
    ("review-change", s_review_change),
    ("review-function", s_review_function),
    ("review-function-code", s_review_function_code),
    ("review-mine", s_review_mine),
    ("review-committed", s_review_committed),
    ("unsaved", s_unsaved),
    ("discard", s_discard),
    ("not-finished-result", s_not_finished_result),
    ("not-finished", s_not_finished),
    ("quit", s_quit),
    ("cannot-show", s_cannot_show),
    ("no-match", s_no_match),
    ("firmware-compare", s_firmware_compare),
    ("firmware-reading", s_firmware_reading),
];

// ---- the images: drawn, written, compared (support::images).

/// Every screenshot drawn now, by its name, as its PNG's pixels.
fn drawn() -> Vec<(String, image::RgbImage)> {
    SHOTS
        .iter()
        .map(|(name, make)| {
            let mut h = make();
            let image = h.render().expect("wgpu renders the window");
            (name.to_string(), images::rgb_of(&images::png(&image)))
        })
        .collect()
}

/// The screenshots written into `dir`, and every PNG no screenshot makes removed.
fn write(dir: &Path) {
    let shots: Vec<(String, Vec<u8>)> = SHOTS
        .iter()
        .map(|(name, make)| {
            let mut h = make();
            let image = h.render().expect("wgpu renders the window");
            (name.to_string(), images::png(&image))
        })
        .collect();
    images::write(dir, &shots);
}

/// The committed images are what the tests draw, every one, and nothing else is there
/// (`cargo xtask screenshots` writes them). The controls: the same images with one removed, one
/// replaced by another's and one added each fail.
#[test]
fn the_guide_s_images_are_what_the_tests_draw() {
    if std::env::var(WRITE).as_deref() == Ok("write") {
        write(&img());
    }
    let shots = drawn();
    let found = images::differences(&shots, &img(), "img");
    assert!(
        found.is_empty(),
        "docs/guide/img/ is not what the tests draw (cargo xtask screenshots writes it):\n{}",
        found.join("\n")
    );
    images::controls(&shots, &img(), "img");
}

// ---- the pages.

/// Every page of the guide, by its file name, with its text.
fn pages() -> Vec<(String, String)> {
    let mut pages: Vec<(String, String)> = std::fs::read_dir(guide())
        .expect("docs/guide")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "md"))
        .map(|p| {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let text = std::fs::read_to_string(&p).expect("a page reads");
            (name, text)
        })
        .collect();
    pages.sort();
    pages
}

/// The images a page shows: each `](img/<name>.png)`, by name.
fn shown(text: &str) -> Vec<String> {
    text.split("](img/")
        .skip(1)
        .filter_map(|rest| rest.split_once(".png)").map(|(n, _)| n.to_string()))
        .collect()
}

/// What is wrong between the pages and the images: an image a page shows that is not in `dir` or
/// no screenshot makes, and a screenshot no page shows.
fn unmatched(pages: &[(String, String)], dir: &Path) -> Vec<String> {
    let made: BTreeSet<&str> = SHOTS.iter().map(|(n, _)| *n).collect();
    let there = images::pngs(dir);
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    for (page, text) in pages {
        for name in shown(text) {
            if !there.contains(&name) {
                found.push(format!("{page} shows img/{name}.png, which is not there"));
            } else if !made.contains(name.as_str()) {
                found.push(format!(
                    "{page} shows img/{name}.png, which no screenshot makes"
                ));
            }
            seen.insert(name);
        }
    }
    for name in made {
        if !seen.contains(name) {
            found.push(format!("no page shows img/{name}.png"));
        }
    }
    found
}

/// Every image a page shows is there and made by a screenshot, and every screenshot is shown. The
/// controls: a page showing an image that is not there, and the guide without the page that shows
/// the quit dialog, each fail.
#[test]
fn every_image_a_page_shows_is_there_and_every_screenshot_is_shown() {
    let pages = pages();
    assert!(pages.len() > 5, "the guide's pages: {pages:?}");
    let found = unmatched(&pages, &img());
    assert!(found.is_empty(), "{}", found.join("\n"));

    let mut planted = pages.clone();
    planted.push(("planted.md".into(), "![gone](img/gone.png)".into()));
    assert_eq!(
        unmatched(&planted, &img()),
        vec!["planted.md shows img/gone.png, which is not there".to_string()]
    );
    let saving = pages
        .iter()
        .position(|(_, t)| shown(t).contains(&"quit".to_string()))
        .expect("a page shows the quit dialog");
    let mut without = pages.clone();
    without.remove(saving);
    assert!(
        unmatched(&without, &img()).contains(&"no page shows img/quit.png".to_string()),
        "the quit dialog is shown by no page and passes"
    );
}

// ---- nothing of Sony's.

/// The words of `text` that look like what only a console's binaries hold, a NID, an address or
/// an sce function, and that neither of tiny's recordings holds.
fn not_tiny(text: &str) -> Vec<String> {
    let held = |w: &str| atlas_fake::TINY.contains(w) || atlas_fake::STALE.contains(w);
    let mut found = Vec::new();
    for word in text.split(|c: char| !(c.is_ascii_alphanumeric() || "+-_".contains(c))) {
        let word = word.trim_matches('-');
        let chars: Vec<char> = word.chars().collect();
        let nid = chars.len() == 11
            && chars
                .iter()
                .all(|c| c.is_ascii_alphanumeric() || *c == '+' || *c == '-')
            && chars.iter().any(|c| c.is_ascii_alphabetic())
            && (chars.iter().any(|c| c.is_ascii_digit() || *c == '+')
                || (chars[1..].iter().any(|c| c.is_ascii_uppercase())
                    && chars.iter().any(|c| c.is_ascii_lowercase())));
        let address = word
            .strip_prefix("0x")
            .is_some_and(|h| h.len() >= 4 && h.chars().all(|c| c.is_ascii_hexdigit()));
        let sce = word
            .strip_prefix("sce")
            .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_uppercase()));
        if (nid || address || sce) && !held(word) {
            found.push(word.to_string());
        }
    }
    found
}

/// The guide's text names no NID, address or sce function that tiny's recordings do not hold. The
/// control: a NID, an address and an sce function of no recording are each found, and tiny's own
/// pass.
#[test]
fn the_guide_names_nothing_tiny_does_not_hold() {
    let mut found = Vec::new();
    for (page, text) in pages() {
        for word in not_tiny(&text) {
            found.push(format!("{page}: {word}"));
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
    assert_eq!(
        not_tiny("sceKernelNothing reads 0x7ffe1234 for qQ3xYz9+AbC; sceTinyTakesPath is MJ0kZzetO8g at 0x10068"),
        vec!["sceKernelNothing", "0x7ffe1234", "qQ3xYz9+AbC"]
    );
}

/// What in `source` reaches a recording other than tiny's: the spike's (Sony's code, decompiled)
/// or any file.
fn other_recordings(source: &str) -> Vec<&'static str> {
    [
        concat!("load", "_spike"),
        concat!("Fake::", "load("),
        concat!("spike", "_dir"),
        concat!("recording", "_path"),
        concat!("support::", "fake("),
        concat!("support::", "app("),
        concat!("support::", "harness("),
    ]
    .into_iter()
    .filter(|w| source.contains(w))
    .collect()
}

/// The screenshots are made over tiny's recordings alone: this file opens no other, and both are
/// recorded from atlas-app over tiny.c. The control: a source that loads the spike's is caught.
#[test]
fn the_screenshots_are_made_over_tiny_alone() {
    assert_eq!(
        other_recordings(include_str!("guide.rs")),
        Vec::<&str>::new()
    );
    for r in [Fake::tiny(), Fake::stale()] {
        let from = &r.recording().recorded_from;
        assert!(from.contains("atlas_app::tiny"), "{from}");
    }
    assert_eq!(
        other_recordings(concat!("let f = Fake::", "load", "_spike();")),
        vec![concat!("load", "_spike")]
    );
}

/// ATL-55.3: every window of the guide draws plain words: no decision or task id and no word
/// section 3 retired, outside the material (the C, a header, a manual page). The control is
/// tests/plain.rs's, a word planted where it is drawn verbatim found.
#[test]
fn every_window_of_the_guide_draws_plain_words() {
    let material =
        support::plain::Material::of(&[atlas_fake::TINY, atlas_fake::STALE, atlas_fake::REVIEW]);
    let mut found = Vec::new();
    for (name, make) in SHOTS {
        let h = make();
        for o in support::plain::offenders(&h, &material) {
            found.push(format!("{name}: {o}"));
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}
