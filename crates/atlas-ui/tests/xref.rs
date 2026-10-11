//! ATL-59.10–59.12: the code's cross-references over atlas-fake's recording of atlas-app over
//! tiny.c, by accessibility label (boards `Menus`, `CodePanel`): a global's menu says how many
//! functions touch it and lists them in the evidence's place, each leading to its access; the
//! facts line says when no call site calls a function directly; Find searches the C of every
//! function of the library in its own row, with Cancel, and leads to each match. Every check with
//! its control.

mod support;

use atlas_api::{Atlas, FunctionId};
use atlas_fake::Fake;
use atlas_ui::views::code::{self, EVERY_TOUCH};
use atlas_ui::views::xref::{CANCEL_FIND, CLOSE_TOUCHING};
use atlas_ui::{words, AtlasUi, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{harness_sized, has, right_click, shot};

type H = Harness<'static, AtlasUi>;

const SIZE: (f32, f32) = (1440.0, 1100.0);

fn tiny_fn(name: &str) -> FunctionId {
    Fake::tiny()
        .recording()
        .c
        .iter()
        .find(|c| c.name == name)
        .map(|c| c.function.clone())
        .unwrap_or_else(|| panic!("tiny has {name}"))
}

/// sceTinyDeviceSize: `return xRam0000000000010068;`, the board's global, which tiny_device_init
/// (fn_ba0) writes.
const DEVICE_SIZE: &str = "xRam0000000000010068";

fn unexported(address: u64) -> FunctionId {
    FunctionId {
        library: "libSceTiny".into(),
        function: format!("fn_{address:x}"),
    }
}

fn open_with(fake: Fake, f: &FunctionId) -> H {
    let mut app = AtlasUi::new(Box::new(fake));
    app.show_tab(Tab::Code);
    app.sel.function = Some(f.clone());
    let mut h = harness_sized(app, SIZE);
    h.run_steps(3);
    h
}

fn button(h: &mut H, label: &str) {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .unwrap_or_else(|| panic!("no button {label:?}"))
        .click();
    h.run_steps(4);
}

/// ATL-59.10 (board `Menus`): Show every function that touches it says how many do (2: the
/// one that writes it and the one that reads it), and lists them in the evidence's place, what
/// each does and where; a click leads to the access in that function's C, as a call followed. The
/// controls: Close puts the list away; a global no access is measured at offers the item
/// disabled, saying why.
#[test]
fn a_global_lists_every_function_that_reads_or_writes_it() {
    let size = tiny_fn("sceTinyDeviceSize");
    let mut h = open_with(Fake::tiny(), &size);
    right_click(&mut h, DEVICE_SIZE);
    shot(&mut h, "xref-menu");
    let item = h
        .query_all_by_role_and_label(Role::Button, EVERY_TOUCH)
        .next()
        .expect("the item");
    assert_eq!(None, item.value(), "the item is disabled");
    button(&mut h, EVERY_TOUCH);
    assert!(h.state().code.touching.is_some(), "no panel opened");
    assert!(h.state().code.editing(), "not in the evidence's place");
    assert!(has(&h, &words::touching(DEVICE_SIZE)));
    let a = h.state().atlas.as_ref();
    let t = a
        .touches(a.revision(), "libSceTiny", 0x10068)
        .expect("recorded");
    assert_eq!(2, t.functions.len(), "{t:?}");
    for f in &t.functions {
        assert!(has(&h, &words::toucher(f)), "{} not listed", f.name);
    }
    shot(&mut h, "xref-touching");
    // The writer, tiny_device_init: a click goes to its write.
    let writer = t
        .functions
        .iter()
        .find(|f| f.function.function.starts_with("fn_"))
        .expect("the writer")
        .clone();
    let place = atlas_ui::blocks::evidence::place_label(&words::toucher_place(&writer));
    button(&mut h, &place);
    h.run_steps(6);
    assert_eq!(Some(&writer.function), h.state().code.followed.as_ref());
    let c = {
        let a = h.state().atlas.as_ref();
        a.function_c(a.revision(), &writer.function).expect("its C")
    };
    let line = h
        .state()
        .sel
        .token
        .as_ref()
        .map(|t| t.line)
        .expect("a line");
    assert!(
        c.lines[line]
            .addresses
            .iter()
            .any(|x| *x >= writer.touches[0].at),
        "line {line} is not where {:#x} is",
        writer.touches[0].at
    );
    // Controls.
    button(&mut h, CLOSE_TOUCHING);
    assert!(h.state().code.touching.is_none());
    let reads = tiny_fn("PrU+N+Xx37k");
    let mut h = open_with(Fake::tiny(), &reads);
    let token = {
        let a = h.state().atlas.as_ref();
        let c = a.function_c(a.revision(), &reads).expect("its C");
        c.lines
            .iter()
            .flat_map(|l| &l.tokens)
            .find(|t| matches!(t.subject, Some(atlas_api::Subject::Global { address }) if a.touches(a.revision(), "libSceTiny", address).is_ok_and(|x| x.functions.is_empty())))
            .map(|t| t.text.trim().to_string())
            .expect("a global no access is measured at")
    };
    right_click(&mut h, &token);
    let why = h
        .query_all_by_role_and_label(Role::Button, EVERY_TOUCH)
        .next()
        .expect("the item")
        .value();
    assert_eq!(why.as_deref(), Some(words::NO_TOUCH));
}

/// ATL-59.11 (board `Menus`): the facts line over the C of tiny_device_init, which only
/// sceTinyDeviceSize's call of pthread_once is handed, says no call site calls it directly. The
/// controls: an unexported function a call site calls, and an export (which another library may
/// call), say nothing of it.
#[test]
fn the_facts_line_says_when_no_call_site_calls_a_function_directly() {
    let fake = Fake::tiny();
    let at = fake.revision();
    let line =
        |f: &FunctionId| code::facts(&fake.summary(at, f).expect("recorded")).unwrap_or_default();
    let init = line(&unexported(0xba0));
    assert!(init.contains(words::NO_DIRECT_CALL), "{init}");
    for other in [unexported(0x600), tiny_fn("sceTinyDeviceSize")] {
        let words_of = line(&other);
        assert!(!words_of.contains(words::NO_DIRECT_CALL), "{words_of}");
    }
    // In the window: the line over the C, tiny_device_init followed from sceTinyDeviceSize.
    let mut h = open_with(Fake::tiny(), &tiny_fn("sceTinyDeviceSize"));
    h.state_mut().sel.follow = Some(unexported(0xba0));
    h.run_steps(4);
    assert_eq!(Some(&unexported(0xba0)), h.state().code.followed.as_ref());
    assert!(
        h.query_all_by_label(atlas_ui::views::evidence::FACTS)
            .next()
            .is_some(),
        "no facts line"
    );
    shot(&mut h, "xref-facts");
}

/// Find, its field typed into and the whole library chosen.
fn find_in_library(h: &mut H, text: &str) {
    h.key_press_modifiers(Modifiers::COMMAND, Key::F);
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, "find")
        .type_text(text);
    h.run_steps(3);
    button(h, words::WHOLE_LIBRARY);
}

/// ATL-59.12 (board `CodePanel`): Find over the whole library runs in Find's own row, with
/// Cancel beside it, then lists every line of every function whose C holds the text; a click
/// shows that function's C on the match, the step kept. The controls: Cancel stops it and
/// nothing is listed; a text no C holds finds none; this function's Find is what it was.
#[test]
fn find_searches_the_c_of_every_function_of_the_library() {
    let size = tiny_fn("sceTinyDeviceSize");
    let mut h = open_with(Fake::tiny().paced(4), &size);
    find_in_library(&mut h, "10054");
    assert!(h.state().code.library_find.running(), "nothing runs");
    assert!(
        h.query_all_by_role_and_label(Role::Button, CANCEL_FIND)
            .next()
            .is_some(),
        "no Cancel in its row"
    );
    shot(&mut h, "xref-find-running");
    for _ in 0..60 {
        h.run_steps(1);
    }
    assert!(!h.state().code.library_find.running());
    let a = h.state().atlas.as_ref();
    let found = a
        .library_find(
            a.revision(),
            &atlas_api::FindAsk {
                library: "libSceTiny".into(),
                text: "10054".into(),
            },
        )
        .expect("found");
    assert!(has(&h, &words::found(&found)));
    let first = &found.functions[0];
    let row = format!(
        "found: {} {}",
        first.name,
        words::found_line(first.lines[0].line)
    );
    assert!(has(&h, &row), "{row} not listed");
    shot(&mut h, "xref-find-found");
    button(&mut h, &row);
    h.run_steps(6);
    assert_eq!(Some(&first.function), h.state().code.followed.as_ref());
    assert_eq!(
        Some(&size),
        h.state().sel.function.as_ref(),
        "the step moved"
    );
    assert!(h.state().code.find_current().is_some(), "not on the match");

    // Controls: cancelled, nothing is listed.
    let mut h = open_with(Fake::tiny().paced(50), &size);
    find_in_library(&mut h, "10054");
    button(&mut h, CANCEL_FIND);
    for _ in 0..10 {
        h.run_steps(1);
    }
    assert!(
        has(&h, words::CANCELLED),
        "the row does not say it was cancelled"
    );
    assert!(!has(&h, &row));
    // A text no C holds.
    let mut h = open_with(Fake::tiny(), &size);
    find_in_library(&mut h, "no_such_name_anywhere");
    for _ in 0..20 {
        h.run_steps(1);
    }
    assert!(h
        .query_all_by_label_contains("None found in the C of")
        .next()
        .is_some());
    // This function's Find counts its own matches, and runs nothing.
    let mut h = open_with(Fake::tiny(), &size);
    h.key_press_modifiers(Modifiers::COMMAND, Key::F);
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, "find")
        .type_text("10054");
    h.run_steps(3);
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert!(!h.state().code.library_find.running());
    assert!(h.state().code.library_find.ask.is_none());
}

/// The pointer rested on the first token labelled `label` of the C, past the delay.
fn rest_on(h: &mut H, label: &str) {
    h.query_all_by_label(label)
        .next()
        .unwrap_or_else(|| panic!("no {label:?} drawn"))
        .hover();
    h.run_steps(31);
}

/// ATL-59.11 (board `Menus`, "Hover a function that has no name yet"): the card of fn_ac0, which
/// sceTinyPassesFunction passes to fn_ad0, says among what is known that no call site of its
/// library calls it directly. The control: the card of fn_600, which sceTinyErrnoWrapper calls,
/// does not.
#[test]
fn the_card_of_a_function_no_call_site_calls_says_so() {
    let said = format!("{}.", words::NO_DIRECT_CALL);
    let mut h = open_with(Fake::tiny(), &tiny_fn("sceTinyPassesFunction"));
    rest_on(&mut h, "fn_ac0");
    assert!(h.state().code.card_open(), "no card opened");
    h.run_steps(3);
    assert!(has(&h, &said), "fn_ac0's card does not say it");
    assert!(has(&h, code::PASSED));
    shot(&mut h, "xref-card");
    // The control.
    let mut h = open_with(Fake::tiny(), &tiny_fn("sceTinyErrnoWrapper"));
    rest_on(&mut h, "fn_600");
    assert!(h.state().code.card_open(), "no card opened");
    h.run_steps(3);
    assert!(!has(&h, &said), "fn_600's card says it");
}
