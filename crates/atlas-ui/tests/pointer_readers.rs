// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-93: independent readers and instruction-access menus over atlas-fake. These checks
//! exercise accessibility and pointer input without rendering screenshots or needing a GPU.

use atlas_api::{
    Atlas, FunctionId, PointerAccess, PointerTarget, Subject, TokenAt, TouchKind, View,
};
use atlas_fake::Fake;
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;

type H = Harness<'static, AtlasUi>;

fn function(name: &str) -> FunctionId {
    Fake::tiny()
        .recording()
        .c
        .iter()
        .find(|c| c.name == name)
        .unwrap()
        .function
        .clone()
}

fn harness(fake: Fake, main: FunctionId) -> H {
    harness_context(fake, main).0
}

fn harness_context(fake: Fake, main: FunctionId) -> (H, egui::Context) {
    let context = std::sync::Arc::new(std::sync::OnceLock::new());
    let captured = context.clone();
    let mut app = AtlasUi::new(Box::new(fake));
    app.show_tab(Tab::Code);
    app.sel.function = Some(main);
    let mut h = Harness::builder()
        .with_size((1440.0, 1100.0))
        .build_ui_state(
            move |ui, app: &mut AtlasUi| {
                captured.get_or_init(|| ui.ctx().clone());
                app.ui(ui);
            },
            app,
        );
    h.run_steps(4);
    (h, context.get().unwrap().clone())
}

fn click(h: &mut H, label: &str) {
    h.query_all_by_role_and_label(Role::Button, label)
        .last()
        .unwrap_or_else(|| panic!("no {label}"))
        .click();
    h.run_steps(5);
}

fn reader_click(h: &mut H, label: &str) {
    h.query_all_by_role(Role::Window)
        .rfind(|w| {
            w.accesskit_node()
                .label()
                .is_some_and(|l| l.starts_with("Code ·"))
        })
        .expect("a floating reader")
        .query_all_by_label(label)
        .next()
        .unwrap_or_else(|| panic!("no reader {label}"))
        .click();
    h.run_steps(5);
}

#[test]
fn readers_keep_their_view_selection_and_history_and_close_independently() {
    let main = function("sceTinyPassesSecond");
    let other = function("sceTinyTakesPath");
    let mut h = harness(Fake::tiny(), main.clone());
    // Control: none exists before opening one, and opening changes neither main nor step.
    assert!(h.state().code.readers.is_empty());
    h.state_mut().code.open_reader(other.clone(), None);
    h.run_steps(4);
    reader_click(&mut h, "Assembly");
    assert_eq!(View::Listing, h.state().code.readers[0].code.view);
    assert_eq!(View::C, h.state().code.view);
    assert_eq!(Some(main.clone()), h.state().sel.function);
    h.state_mut().code.open_reader(main.clone(), None);
    h.run_steps(4);
    assert_eq!(2, h.state().code.readers.len());
    assert_eq!(View::C, h.state().code.readers[1].code.view);
    assert_eq!(View::Listing, h.state().code.readers[0].code.view);
    // Selection and navigation in one reader never reach the other or the main selection.
    h.state_mut().code.readers[1].selection.follow = Some(other.clone());
    h.run_steps(4);
    assert_eq!(Some(other.clone()), h.state().code.readers[1].code.followed);
    assert_eq!(1, h.state().code.readers[1].code.back.len());
    assert!(h.state().code.readers[0].code.back.is_empty());
    assert!(h.state().code.back.is_empty());
    reader_click(&mut h, atlas_ui::views::code::BACK);
    assert!(
        h.state().code.readers[1].code.followed.is_none(),
        "readers: {:?}",
        h.state()
            .code
            .readers
            .iter()
            .map(|r| (&r.selection.function, &r.code.followed, r.code.back.len()))
            .collect::<Vec<_>>()
    );
    let selection = TokenAt {
        function: main.clone(),
        line: 0,
        token: 0,
    };
    h.state_mut().code.readers[1].selection.token = Some(selection.clone());
    h.run_steps(3);
    assert_eq!(Some(selection), h.state().code.readers[1].selection.token);
    assert!(h.state().sel.token.is_none());
    assert!(h.state().code.readers[0].selection.token.is_none());
    reader_click(&mut h, atlas_ui::blocks::floating::CLOSE);
    assert_eq!(1, h.state().code.readers.len());
    assert_eq!(Some(other), h.state().code.readers[0].selection.function);
    assert_eq!(View::Listing, h.state().code.readers[0].code.view);
    assert_eq!(Some(main), h.state().sel.function);
    assert!(h.state().code.followed.is_none());
}

#[test]
fn open_in_main_swaps_the_readers_and_preserves_the_worked_step() {
    let main = function("sceTinyPassesSecond");
    let other = function("sceTinyTakesPath");
    let mut h = harness(Fake::tiny(), main.clone());
    h.state_mut().sel.step = Some(1);
    h.state_mut().code.open_reader(other.clone(), None);
    h.run_steps(4);
    reader_click(&mut h, "Assembly");
    // Control: opening a reader did not replace the main view.
    assert!(h.state().code.followed.is_none());
    reader_click(&mut h, "Open in main view");
    assert_eq!(Some(other.clone()), h.state().code.followed);
    assert_eq!(View::Listing, h.state().code.view);
    assert_eq!(
        Some(main.clone()),
        h.state().code.readers[0].selection.function
    );
    assert_eq!(View::C, h.state().code.readers[0].code.view);
    assert_eq!(Some(main.clone()), h.state().sel.function);
    assert_eq!(Some(1), h.state().sel.step);
    reader_click(&mut h, "Open in main view");
    assert!(h.state().code.followed.is_none());
    assert_eq!(View::C, h.state().code.view);
    assert_eq!(Some(other), h.state().code.readers[0].selection.function);
    assert_eq!(View::Listing, h.state().code.readers[0].code.view);
    assert_eq!(Some(main), h.state().sel.function);
}

fn pointer_fake(globals: usize) -> (Fake, FunctionId, String, Vec<PointerTarget>) {
    let mut recording = Fake::tiny().recording().clone();
    let main = function("sceTinyDeviceSize");
    let c = recording.c.iter_mut().find(|c| c.function == main).unwrap();
    let (line, token) = c
        .lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| {
            l.tokens
                .iter()
                .position(|t| matches!(t.subject, Some(Subject::Global { .. })))
                .map(|j| (i, j))
        })
        .unwrap();
    c.lines[line].tokens[token].subject = Some(Subject::Field {
        structure: "Context".into(),
        offset: 0x18,
    });
    let text = c.lines[line].tokens[token].text.clone();
    let at = TokenAt {
        function: main.clone(),
        line,
        token,
    };
    let targets: Vec<_> = (0..globals)
        .map(|i| PointerTarget {
            library: main.library.clone(),
            global: 0x9000 + i as u64 * 8,
            name: format!("g_context_{i}"),
            offset: 0x18,
        })
        .collect();
    recording
        .code_views
        .pointer_targets
        .retain(|((v, t), _)| *v != View::C || *t != at);
    recording
        .code_views
        .pointer_targets
        .push(((View::C, at), Ok(targets.clone())));
    for target in &targets {
        let rows = [main.clone(), function("sceTinyTakesPath")]
            .into_iter()
            .enumerate()
            .map(|(i, f)| {
                let c = recording.c.iter().find(|c| c.function == f).unwrap();
                PointerAccess {
                    function: f,
                    name: c.name.clone(),
                    at: c.address,
                    width: 8,
                    kind: if i == 0 {
                        TouchKind::Read
                    } else {
                        TouchKind::Write
                    },
                }
            })
            .collect();
        recording
            .code_views
            .pointer_accesses
            .push((target.clone(), Ok(rows)));
    }
    (Fake::new(recording), main, text, targets)
}

fn menu(h: &mut H, text: &str) {
    h.query_all_by_label(text).next().unwrap().click_secondary();
    h.run_steps(5);
}

#[test]
fn a_named_field_picks_one_global_and_its_access_opens_in_a_reader() {
    let (fake, main, text, targets) = pointer_fake(2);
    let mut h = harness(fake, main.clone());
    menu(&mut h, &text);
    for target in &targets {
        let label = format!("Every access through {} {:+#x}", target.name, target.offset);
        assert!(h
            .query_all_by_role_and_label(Role::Button, &label)
            .next()
            .is_some());
    }
    click(&mut h, "Every access through g_context_1 +0x18");
    assert_eq!(Some(targets[1].clone()), h.state().code.pointer_accesses);
    assert!(h.state().code.readers.is_empty());
    click(&mut h, "Open in floating window");
    assert_eq!(1, h.state().code.readers.len());
    assert_eq!(
        Some(function("sceTinyTakesPath")),
        h.state().code.readers[0].selection.function
    );
    assert_eq!(Some(main), h.state().sel.function);
    assert!(h.state().code.followed.is_none());
    // Control: no originating globals means no selectable search, with its reason said.
    let (fake, main, text, _) = pointer_fake(0);
    let mut h = harness(fake, main);
    menu(&mut h, &text);
    let item = h
        .query_all_by_role_and_label(Role::Button, "Every access through a global pointer")
        .next()
        .unwrap();
    assert!(item.accesskit_node().is_disabled());
    assert!(item
        .value()
        .is_some_and(|v| v.contains("No originating global load")));
}

#[test]
fn a_call_can_be_followed_in_a_new_window_without_moving_main() {
    let main = function("sceTinyPassesSecond");
    let fake = Fake::tiny();
    let c = fake.function_c(fake.revision(), &main).unwrap();
    let call = c
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find(|t| matches!(t.subject, Some(Subject::Call { .. })))
        .unwrap()
        .text
        .clone();
    let mut h = harness(fake, main.clone());
    menu(&mut h, &call);
    assert!(h.state().code.readers.is_empty());
    click(&mut h, "Follow in floating window");
    h.run_steps(4);
    assert_eq!(1, h.state().code.readers.len());
    assert_ne!(
        Some(main.clone()),
        h.state().code.readers[0].selection.function
    );
    assert_eq!(Some(main), h.state().sel.function);
    assert!(h.state().code.followed.is_none());
    assert!(h.state().code.back.is_empty());
}

fn drag(h: &mut H, at: egui::Pos2, by: egui::Vec2) {
    h.hover_at(at);
    h.event(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    h.run_steps(1);
    for k in 1..=4 {
        h.hover_at(at + by * (k as f32 / 4.0));
        h.run_steps(1);
    }
    h.event(egui::Event::PointerButton {
        pos: at + by,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    h.run_steps(4);
}

fn reader_rect(h: &H) -> egui::Rect {
    let window = h
        .query_all_by_role(Role::Window)
        .find(|w| {
            w.accesskit_node()
                .label()
                .is_some_and(|l| l.starts_with("Code ·"))
        })
        .unwrap();
    let bottom = window
        .query_all_by_label(atlas_ui::blocks::floating::RESIZE_DOWN)
        .next()
        .unwrap()
        .rect();
    let close = window
        .query_all_by_label(atlas_ui::blocks::floating::CLOSE)
        .next()
        .unwrap()
        .rect();
    egui::Rect::from_min_max(
        egui::pos2(bottom.left(), close.top()),
        bottom.right_bottom(),
    )
}

#[test]
fn a_reader_moves_and_resizes_without_changing_the_main_view() {
    let main = function("sceTinyPassesSecond");
    let mut h = harness(Fake::tiny(), main.clone());
    h.state_mut()
        .code
        .open_reader(function("sceTinyTakesPath"), None);
    h.run_steps(5);
    let before = reader_rect(&h);
    drag(
        &mut h,
        before.min + egui::vec2(100.0, 10.0),
        egui::vec2(-150.0, 30.0),
    );
    let moved = reader_rect(&h);
    assert!(
        moved.left() < before.left() - 50.0,
        "{before:?} -> {moved:?}"
    );
    let grip = h
        .query_all_by_label(atlas_ui::blocks::floating::RESIZE)
        .next()
        .unwrap()
        .rect()
        .center();
    drag(&mut h, grip, egui::vec2(-80.0, -100.0));
    let resized = reader_rect(&h);
    assert!(
        resized.width() < moved.width() - 40.0,
        "{moved:?} -> {resized:?}"
    );
    assert!(
        resized.height() < moved.height() - 40.0,
        "{moved:?} -> {resized:?}"
    );
    // Control: a later frame with no drag leaves the geometry and main context alone.
    h.run_steps(5);
    assert_eq!(resized, reader_rect(&h));
    assert_eq!(Some(main), h.state().sel.function);
    assert_eq!(View::C, h.state().code.view);
    assert!(h.state().code.back.is_empty());
}

#[test]
fn an_access_row_reads_its_instruction_in_main_and_keeps_the_step() {
    let (fake, main, text, targets) = pointer_fake(1);
    let row = fake.pointer_accesses(fake.revision(), &targets[0]).unwrap()[1].clone();
    let mut h = harness(fake, main.clone());
    menu(&mut h, &text);
    click(&mut h, "Every access through g_context_0 +0x18");
    assert!(h.state().code.followed.is_none());
    let label = format!(
        "{} · {:#x} · {} · {} bytes",
        row.name,
        row.at,
        atlas_ui::words::touch_kind(&row.kind),
        row.width
    );
    click(&mut h, &label);
    assert_eq!(Some(row.function.clone()), h.state().code.followed);
    assert_eq!(Some(main), h.state().sel.function);
    assert!(h.state().code.readers.is_empty());
    let token = h
        .state()
        .sel
        .token
        .as_ref()
        .expect("the row selects its code");
    assert_eq!(row.function, token.function);
    let c = h
        .state()
        .atlas
        .function_c(h.state().atlas.revision(), &row.function)
        .unwrap();
    assert!(c.lines[token.line].addresses.iter().any(|at| *at >= row.at));
}

#[test]
fn a_reader_follows_a_call_and_goes_back_without_moving_main() {
    let main = function("sceTinyPassesSecond");
    let fake = Fake::tiny();
    let c = fake.function_c(fake.revision(), &main).unwrap();
    let call = c
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find(|t| matches!(t.subject, Some(Subject::Call { .. })))
        .unwrap()
        .text
        .clone();
    let mut h = harness(fake, main.clone());
    h.state_mut().code.open_reader(main.clone(), None);
    h.run_steps(4);
    h.query_all_by_role(Role::Window)
        .find(|w| {
            w.accesskit_node()
                .label()
                .is_some_and(|l| l.starts_with("Code ·"))
        })
        .unwrap()
        .query_all_by_label(&call)
        .next()
        .unwrap()
        .click_secondary();
    h.run_steps(5);
    assert!(h.state().code.readers[0].code.followed.is_none());
    click(&mut h, "Follow it");
    assert!(h.state().code.readers[0].code.followed.is_some());
    assert_eq!(1, h.state().code.readers[0].code.back.len());
    assert!(h.state().code.followed.is_none());
    assert!(h.state().code.back.is_empty());
    assert_eq!(Some(main.clone()), h.state().sel.function);
    reader_click(&mut h, atlas_ui::views::code::BACK);
    assert!(h.state().code.readers[0].code.followed.is_none());
    assert!(h.state().code.readers[0].code.back.is_empty());
    assert_eq!(Some(main), h.state().sel.function);
}

#[test]
fn an_access_reader_can_choose_assembly_alone_and_return_to_c() {
    let main = function("sceTinyPassesSecond");
    let other = function("sceTinyTakesPath");
    let fake = Fake::tiny();
    let at = fake.function_c(fake.revision(), &other).unwrap().address;
    let mut h = harness(fake, main);
    h.state_mut().code.open_reader(other, Some(at));
    h.run_steps(5);
    // Control: opening at an instruction starts with the linked C and assembly.
    assert!(h.state().code.readers[0].code.both);
    reader_click(&mut h, "Assembly");
    assert!(!h.state().code.readers[0].code.both);
    assert_eq!(View::Listing, h.state().code.readers[0].code.view);
    h.run_steps(5);
    assert_eq!(View::Listing, h.state().code.readers[0].code.view);
    reader_click(&mut h, "C");
    assert!(!h.state().code.readers[0].code.both);
    assert_eq!(View::C, h.state().code.readers[0].code.view);
}

fn long_fake(functions: &[FunctionId]) -> Fake {
    let mut recording = Fake::tiny().recording().clone();
    for f in functions {
        let c = recording.c.iter_mut().find(|c| &c.function == f).unwrap();
        let line = c
            .lines
            .iter()
            .find(|l| !l.tokens.is_empty())
            .unwrap()
            .clone();
        c.lines = (0..300)
            .map(|i| {
                let mut line = line.clone();
                for (j, token) in line.tokens.iter_mut().enumerate() {
                    token.text = format!("row_{i}_token_{j}");
                    token.subject = None;
                }
                line
            })
            .collect();
        c.folds.clear();
    }
    Fake::new(recording)
}

fn scroll_code(h: &mut H, in_reader: bool, amount: f32) {
    let token = h
        .query_all_by_label("row_0_token_0")
        .find(|n| {
            let rect = reader_rect(h);
            rect.contains(n.rect().center()) == in_reader
        })
        .unwrap_or_else(|| {
            panic!(
                "unscrolled reader={in_reader}, rows={:?}, rect={:?}",
                h.query_all_by_label("row_0_token_0")
                    .map(|n| n.rect())
                    .collect::<Vec<_>>(),
                reader_rect(h)
            )
        })
        .rect()
        .center();
    h.hover_at(token);
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -amount),
        modifiers: egui::Modifiers::NONE,
        phase: egui::TouchPhase::Move,
    });
    h.run_steps(12);
}

#[test]
fn swapping_moves_each_readers_scroll_position_in_both_directions() {
    let main = function("sceTinyPassesSecond");
    let other = function("sceTinyTakesPath");
    let (mut h, ctx) = harness_context(long_fake(&[main.clone(), other.clone()]), main.clone());
    h.state_mut().code.open_reader(other.clone(), None);
    h.run_steps(5);
    let memory = |f: &FunctionId, instance| {
        let id = egui::Id::new(("code", f, true));
        let id = if instance == 0 {
            id
        } else {
            id.with(("reader", instance))
        };
        id.with("reader-scroll")
    };
    let main_id = memory(&main, 0u64);
    let other_id = memory(&other, 1u64);
    let offset = |id| egui::scroll_area::State::load(&ctx, id).unwrap().offset.y;
    // Control: neither long reader is scrolled just by opening it.
    assert_eq!(0.0, offset(main_id));
    assert_eq!(0.0, offset(other_id));
    scroll_code(&mut h, false, 400.0);
    scroll_code(&mut h, true, 850.0);
    let before = (offset(main_id), offset(other_id));
    assert!(
        before.0 > 200.0 && before.1 > before.0 + 200.0,
        "{before:?}"
    );
    reader_click(&mut h, "Open in main view");
    assert_eq!(Some(other.clone()), h.state().code.followed);
    assert!(
        (offset(main_id) - before.0).abs() < 1.0,
        "before={before:?} after={:?}",
        (offset(main_id), offset(other_id))
    );
    assert!((offset(other_id) - before.1).abs() < 1.0);
    // The visible rows, not just cached offsets, move to the other destination.
    let floating = reader_rect(&h);
    let main_row = h
        .query_all_by_label("row_20_token_0")
        .next()
        .unwrap()
        .rect();
    let other_row = h
        .query_all_by_label("row_40_token_0")
        .next()
        .unwrap()
        .rect();
    assert!(floating.contains(main_row.center()));
    assert!(!floating.contains(other_row.center()));
    reader_click(&mut h, "Open in main view");
    assert!(h.state().code.followed.is_none());
    assert!(
        (offset(main_id) - before.0).abs() < 1.0,
        "before={before:?} after={:?}",
        (offset(main_id), offset(other_id))
    );
    assert!((offset(other_id) - before.1).abs() < 1.0);
}
