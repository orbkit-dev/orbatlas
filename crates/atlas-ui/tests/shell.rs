//! ATL-2.2: the shell over atlas-fake, by accessibility label: the menu bar and the command
//! palette list every command, the standard keys reach them and no single letter does, the key map
//! is read from a file, the default layout is restored, rearranged, saved and reset, and the status
//! bar picks the version. Every check is paired with a control.

mod support;

use atlas_api::{Choice, Edit, Subject, TokenAt};
use atlas_fake::Fake;
use atlas_ui::keys::KeyMap;
use atlas_ui::shell::{Menu, COMMANDS};
use atlas_ui::{default_layout, AtlasUi, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{fake, harness, harness_of, has, right_click, shot};

fn cmd(h: &mut Harness<'_, AtlasUi>, key: Key) {
    h.key_press_modifiers(Modifiers::COMMAND, key);
    h.run_steps(2);
}

fn press(h: &mut Harness<'_, AtlasUi>, key: Key) {
    h.key_press(key);
    h.run_steps(2);
}

/// A command's row in the menu bar or the palette, as it is labelled: its title and its key.
fn row(h: &Harness<'_, AtlasUi>, id: &str) -> String {
    let c = atlas_ui::shell::command(id).expect("a command");
    match h.state().keys.words(&h.ctx, id) {
        Some(k) => format!("{} {k}", c.title),
        None => c.title.to_string(),
    }
}

fn button(h: &Harness<'_, AtlasUi>, label: &str) -> bool {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .is_some()
}

fn click_button(h: &mut Harness<'_, AtlasUi>, label: &str) {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .unwrap_or_else(|| panic!("no button {label:?}"))
        .click();
    h.run_steps(2);
}

/// The first local of the C drawn, its text and where it is.
fn first_local(h: &Harness<'_, AtlasUi>) -> (String, TokenAt) {
    let app = h.state();
    let rev = app.atlas.revision();
    let f = app.sel.function.clone().expect("selected");
    let c = app.atlas.function_c(rev, &f).expect("the C");
    for (i, l) in c.lines.iter().enumerate() {
        for (j, t) in l.tokens.iter().enumerate() {
            if matches!(t.subject, Some(Subject::Local { .. })) {
                return (
                    t.text.clone(),
                    TokenAt {
                        function: f.clone(),
                        line: i,
                        token: j,
                    },
                );
            }
        }
    }
    panic!("the C has no local")
}

fn select(h: &mut Harness<'_, AtlasUi>, text: &str) {
    h.query_all_by_label(text)
        .next()
        .unwrap_or_else(|| panic!("no {text:?} drawn"))
        .click();
    h.run_steps(2);
}

#[test]
fn the_menu_bar_lists_every_command_under_its_menu() {
    let mut h = harness();
    for menu in Menu::ALL {
        click_button(&mut h, menu.title());
        for c in COMMANDS.iter().filter(|c| c.menu == menu) {
            assert!(
                button(&h, &row(&h, c.id)),
                "{} is not in the {} menu",
                c.title,
                menu.title()
            );
        }
        if menu == Menu::File {
            shot(&mut h, "menu-file");
        }
        press(&mut h, Key::Escape);
    }
    // Control: a command atlas-ui does not have is in no menu (there is no undo in atlas-api).
    for menu in Menu::ALL {
        click_button(&mut h, menu.title());
        assert!(!button(&h, "Undo"));
        press(&mut h, Key::Escape);
    }
}

#[test]
fn cmd_k_opens_the_palette_listing_every_command_and_esc_closes_it() {
    let mut h = harness();
    assert!(!has(&h, "Command palette"));
    cmd(&mut h, Key::K);
    assert!(h.state().palette.open, "⌘K did not open the palette");
    for c in COMMANDS {
        assert!(button(&h, &row(&h, c.id)), "the palette lacks {}", c.title);
    }
    shot(&mut h, "palette");
    press(&mut h, Key::Escape);
    assert!(!h.state().palette.open, "Esc left the palette open");
}

#[test]
fn the_palette_shows_a_key_only_where_the_key_map_gives_one() {
    let mut h = harness();
    cmd(&mut h, Key::K);
    let ctx = h.ctx.clone();
    let save = h
        .state()
        .keys
        .words(&ctx, "file.save")
        .expect("Save has a key");
    assert!(
        button(&h, &format!("Save {save}")),
        "Save's row shows no {save:?}"
    );
    // Control: a command with no key is its title alone, and no row carries a single letter.
    assert!(button(&h, "Customize variable…"));
    for c in COMMANDS {
        let label = row(&h, c.id);
        let key = label.strip_prefix(c.title).unwrap_or_default().trim();
        assert!(key.chars().count() != 1, "{} has the key {key:?}", c.title);
    }
}

#[test]
fn the_palette_finds_a_command_and_enter_runs_it() {
    let mut h = harness();
    h.state_mut().dock = default_layout();
    h.state_mut().dock.main_surface_mut().split_below(
        egui_dock::NodeIndex::root(),
        0.7,
        vec![Tab::Steps],
    );
    let arranged = h.state().layout();
    cmd(&mut h, Key::K);
    h.get_by_role_and_label(Role::TextInput, "command")
        .type_text("reset");
    h.run_steps(2);
    assert!(button(&h, "Reset the layout"));
    assert!(
        !button(&h, &row(&h, "file.save")),
        "the palette did not narrow to what it finds"
    );
    press(&mut h, Key::Enter);
    assert!(!h.state().palette.open);
    assert_eq!(
        AtlasUi::shape(&h.state().dock),
        AtlasUi::shape(&default_layout())
    );
    // Control: Esc instead of Enter runs nothing.
    let mut h = harness();
    h.state_mut().dock.main_surface_mut().split_below(
        egui_dock::NodeIndex::root(),
        0.7,
        vec![Tab::Steps],
    );
    h.run_steps(2);
    let arranged2 = AtlasUi::shape(&h.state().dock);
    cmd(&mut h, Key::K);
    h.get_by_role_and_label(Role::TextInput, "command")
        .type_text("reset");
    h.run_steps(2);
    press(&mut h, Key::Escape);
    assert_eq!(AtlasUi::shape(&h.state().dock), arranged2);
    assert_ne!(
        AtlasUi::shape(&ron::from_str(&arranged).expect("a layout")),
        AtlasUi::shape(&default_layout())
    );
}

#[test]
fn the_key_map_is_read_from_a_file_and_changes_the_keys() {
    let dir = std::env::temp_dir().join(format!("orbatlas-keys-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let path = dir.join("keys.ron");
    std::fs::write(
        &path,
        atlas_ui::keys::DEFAULT.replace("\"Cmd+K\"", "\"Cmd+P\""),
    )
    .expect("write");
    let keys = KeyMap::load(&path).expect("the file reads");
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = support::app();
    app.keys = keys;
    let mut h = harness_of(app);
    cmd(&mut h, Key::P);
    assert!(
        h.state().palette.open,
        "the file's ⌘P did not open the palette"
    );
    press(&mut h, Key::Escape);
    // Control: the key the file took away does nothing now.
    cmd(&mut h, Key::K);
    assert!(!h.state().palette.open, "⌘K still opens the palette");
}

#[test]
fn no_single_letter_reaches_a_command() {
    let mut h = harness();
    let (local, _) = first_local(&h);
    select(&mut h, &local);
    for key in [Key::Y, Key::U, Key::C, Key::K, Key::V] {
        press(&mut h, key);
        assert!(!h.state().code.customize_open(), "{key:?} opened Customize");
        assert!(!h.state().code.menu_open(), "{key:?} opened a menu");
        assert!(!h.state().palette.open, "{key:?} opened the palette");
    }
    assert_eq!(h.state().status, None);
    // Control: the same command is reached by the palette.
    cmd(&mut h, Key::K);
    h.get_by_role_and_label(Role::TextInput, "command")
        .type_text("customize");
    h.run_steps(2);
    press(&mut h, Key::Enter);
    assert!(
        h.state().code.customize_open(),
        "the palette did not reach Customize"
    );
}

#[test]
fn the_token_menu_shows_the_standard_copy_key_and_no_letter() {
    let mut h = harness();
    let (local, _) = first_local(&h);
    right_click(&mut h, &local);
    assert!(h.state().code.menu_open());
    let ctx = h.ctx.clone();
    let copy = h
        .state()
        .keys
        .words(&ctx, "edit.copy")
        .expect("Copy has ⌘C");
    assert!(has(&h, &copy), "the menu does not show {copy:?} for Copy");
    for letter in ["y", "u", "c", "v", "K"] {
        assert!(
            h.query_by_label(letter).is_none(),
            "the menu shows {letter:?}"
        );
    }
    // Control: a key map that gives Customize a key shows it there.
    let mut app = support::app();
    app.keys = KeyMap::parse(&atlas_ui::keys::DEFAULT.replace(
        "\"go.open\": \"Enter\",",
        "\"go.open\": \"Enter\", \"token.customize\": \"Cmd+Y\",",
    ))
    .expect("reads");
    let mut h = harness_of(app);
    right_click(&mut h, &local);
    let ctx = h.ctx.clone();
    let y = h
        .state()
        .keys
        .words(&ctx, "token.customize")
        .expect("bound");
    assert!(has(&h, &y), "the menu does not show {y:?}");
}

#[test]
fn arrows_move_the_selection_and_enter_opens_its_menu() {
    let mut h = harness();
    let (local, at) = first_local(&h);
    select(&mut h, &local);
    assert_eq!(h.state().sel.token.as_ref(), Some(&at));
    press(&mut h, Key::ArrowRight);
    let moved = h.state().sel.token.clone().expect("a token");
    assert_ne!(moved, at, "→ did not move the selection");
    assert!(moved.line > at.line || moved.token > at.token);
    press(&mut h, Key::ArrowLeft);
    assert_eq!(
        h.state().sel.token.as_ref(),
        Some(&at),
        "← did not move back"
    );
    press(&mut h, Key::ArrowDown);
    assert_eq!(
        h.state().sel.token.as_ref().map(|t| t.line),
        Some(at.line + 1)
    );
    press(&mut h, Key::ArrowUp);
    press(&mut h, Key::Enter);
    assert!(
        h.state().code.menu_open(),
        "Enter did not open the token's menu"
    );
    press(&mut h, Key::Escape);
    assert!(!h.state().code.menu_open());
    // Control: while a field takes text, an arrow is the field's.
    cmd(&mut h, Key::F);
    let before = h.state().sel.token.clone();
    press(&mut h, Key::ArrowRight);
    assert_eq!(
        h.state().sel.token,
        before,
        "→ in the find field moved the selection"
    );
}

#[test]
fn cmd_f_finds_in_the_c() {
    let mut h = harness();
    assert!(h.query_by_role_and_label(Role::TextInput, "find").is_none());
    let (local, _) = first_local(&h);
    let app = h.state();
    let f = app.sel.function.clone().expect("selected");
    let c = app
        .atlas
        .function_c(app.atlas.revision(), &f)
        .expect("the C");
    let n = c
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .filter(|t| t.text.to_lowercase().contains(&local.to_lowercase()))
        .count();
    cmd(&mut h, Key::F);
    h.get_by_role_and_label(Role::TextInput, "find")
        .type_text(&local);
    h.run_steps(2);
    assert!(
        has(&h, &format!("{n} found")),
        "Find does not say {n} found"
    );
    shot(&mut h, "find");
    // Control: Esc in the field closes Find.
    press(&mut h, Key::Escape);
    assert!(h.query_by_role_and_label(Role::TextInput, "find").is_none());
}

#[test]
fn save_from_the_file_menu_and_by_cmd_s() {
    let recorded = fake()
        .recording()
        .commands
        .iter()
        .find(|(e, _)| matches!(e, Edit::Save { .. }))
        .and_then(|(_, a)| a.clone().ok())
        .expect("a save is recorded");
    let mut h = harness();
    let before = h.state().atlas.revision();
    click_button(&mut h, "File");
    let save = row(&h, "file.save");
    click_button(&mut h, &save);
    assert_eq!(h.state().status.as_deref(), Some(recorded.as_str()));
    assert_eq!(h.state().atlas.revision().0, before.0 + 1);
    cmd(&mut h, Key::S);
    assert_eq!(
        h.state().atlas.revision().0,
        before.0 + 2,
        "⌘S did not save"
    );
    // Control: with no save recorded, the fake refuses and nothing changes.
    let mut r = fake().recording().clone();
    r.commands.retain(|(e, _)| !matches!(e, Edit::Save { .. }));
    let mut h = harness_of(AtlasUi::new(Box::new(Fake::new(r))));
    let before = h.state().atlas.revision();
    cmd(&mut h, Key::S);
    assert_eq!(h.state().atlas.revision(), before);
    assert!(h
        .state()
        .status
        .as_deref()
        .is_some_and(|s| s.starts_with("not found")));
}

/// Where the tab is drawn.
fn tab(h: &Harness<'_, AtlasUi>, t: Tab) -> egui::Rect {
    h.state()
        .tab_rect(t)
        .unwrap_or_else(|| panic!("no tab {t:?} drawn"))
}

#[test]
fn the_default_layout_puts_functions_and_steps_left_code_centre_evidence_and_manual_right() {
    let h = harness();
    let (functions, steps, code, evidence, manual) = (
        tab(&h, Tab::Functions),
        tab(&h, Tab::Steps),
        tab(&h, Tab::Code),
        tab(&h, Tab::Evidence),
        tab(&h, Tab::Manual),
    );
    assert!(functions.right() < code.left() && steps.right() < code.left());
    assert!(
        functions.top() < steps.top(),
        "Steps is not under Functions"
    );
    assert!(evidence.left() > code.right() && manual.left() > code.right());
    assert!(
        evidence.top() < manual.top(),
        "Manual is not under Evidence"
    );
    // The views are drawn in them: the C in the centre, the evidence on the right.
    let c = h.get_by_label("Ghidra's C").rect();
    assert!(code.contains_rect(c));
    let e = h.get_by_label("select a token of the C").rect();
    assert!(evidence.contains_rect(e));
    // Control: a layout without the evidence draws none.
    let mut app = support::app();
    app.dock = egui_dock::DockState::new(vec![Tab::Manual, Tab::Code]);
    let h = harness_of(app);
    assert!(h.state().tab_rect(Tab::Evidence).is_none());
    assert!(h.query_by_label("select a token of the C").is_none());
}

#[test]
fn the_layout_is_rearranged_saved_restored_and_reset() {
    let mut h = harness();
    let default = AtlasUi::shape(&h.state().dock);
    h.state_mut().dock.main_surface_mut().split_below(
        egui_dock::NodeIndex::root(),
        0.7,
        vec![Tab::Steps],
    );
    let arranged = h.state().layout();
    assert_ne!(AtlasUi::shape(&h.state().dock), default);
    let mut second = support::app();
    second.restore_layout(&arranged).expect("the layout reads");
    assert_eq!(
        second.layout(),
        arranged,
        "the layout saved is not restored"
    );
    click_button(&mut h, "View");
    click_button(&mut h, "Reset the layout");
    assert_eq!(
        AtlasUi::shape(&h.state().dock),
        AtlasUi::shape(&default_layout()),
        "Reset did not bring the default back"
    );
    // Control: a restored layout that does not read leaves the one there.
    let mut third = support::app();
    assert!(third.restore_layout("{not a layout").is_err());
    assert_eq!(AtlasUi::shape(&third.dock), default);
}

#[test]
fn the_status_bar_picks_the_version() {
    let mut r = fake().recording().clone();
    let first = r.versions[0].firmwares[0].clone();
    r.versions[0].firmwares.push(Choice {
        id: "9.00".into(),
        text: "9.00 (planted by the test)".into(),
    });
    let mut h = harness_of(AtlasUi::new(Box::new(Fake::new(r))));
    let picker = h.get_by_role_and_label(Role::ComboBox, "firmware");
    assert_eq!(picker.value().as_deref(), Some(first.text.as_str()));
    picker.click();
    h.run_steps(2);
    shot(&mut h, "versions");
    h.query_all_by_label("9.00 (planted by the test)")
        .next()
        .expect("the other firmware offered")
        .click();
    h.run_steps(2);
    let pick = h.state().version.clone().expect("a version picked");
    assert_eq!(pick.firmware, "9.00");
    assert_eq!(pick.platform, "ps4");
    assert_eq!(
        h.get_by_role_and_label(Role::ComboBox, "firmware")
            .value()
            .as_deref(),
        Some("9.00 (planted by the test)")
    );
    for label in ["platform", "SDK", "compare"] {
        assert!(
            h.query_by_role_and_label(Role::ComboBox, label).is_some(),
            "no {label} picker"
        );
    }
    // Control: compare offers the firmwares but the one shown.
    h.get_by_role_and_label(Role::ComboBox, "compare").click();
    h.run_steps(2);
    assert!(
        h.query_by_label(&first.text).is_some(),
        "compare lacks the other firmware"
    );
    assert!(
        h.query_by_label("9.00 (planted by the test)").is_none(),
        "compare offers the firmware shown"
    );
}
