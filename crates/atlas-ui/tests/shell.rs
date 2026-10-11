//! ATL-2.2: the shell over atlas-fake, by accessibility label: the menu bar and the command
//! palette list every command, the standard keys reach them and no single letter does, the key map
//! is read from a file, every view is shown in its workspace's column (ATL-55.5), and the context
//! line picks the firmware. Every check is paired with a control.

mod support;

use atlas_api::{Choice, Edit, Subject, TokenAt};
use atlas_fake::Fake;
use atlas_ui::keys::KeyMap;
use atlas_ui::shell::{Menu, COMMANDS};
use atlas_ui::workspace::Workspace;
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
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
    // Control: a command atlas-ui does not have is in no menu.
    for menu in Menu::ALL {
        click_button(&mut h, menu.title());
        assert!(!button(&h, "Print…"));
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
    assert!(button(&h, "Rename or retype…"));
    for c in COMMANDS {
        let label = row(&h, c.id);
        let key = label.strip_prefix(c.title).unwrap_or_default().trim();
        assert!(key.chars().count() != 1, "{} has the key {key:?}", c.title);
    }
}

#[test]
fn the_palette_finds_a_command_and_enter_runs_it() {
    let mut h = harness();
    let open = h.state().queue.open;
    cmd(&mut h, Key::K);
    h.get_by_role_and_label(Role::TextInput, "command")
        .type_text("hide the queue");
    h.run_steps(2);
    assert!(button(&h, &row(&h, "view.queue")));
    assert!(
        !button(&h, &row(&h, "file.save")),
        "the palette did not narrow to what it finds"
    );
    press(&mut h, Key::Enter);
    h.run_steps(2);
    assert!(!h.state().palette.open);
    assert_ne!(h.state().queue.open, open, "the queue was not turned");
    // Control: Esc instead of Enter runs nothing.
    let mut h = harness();
    let open = h.state().queue.open;
    cmd(&mut h, Key::K);
    h.get_by_role_and_label(Role::TextInput, "command")
        .type_text("hide the queue");
    h.run_steps(2);
    press(&mut h, Key::Escape);
    h.run_steps(2);
    assert_eq!(h.state().queue.open, open);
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
        .type_text("retype");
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
    // ATL-55.7: Find is on its first match, "1 of n" (board `CodePanel`).
    assert!(has(&h, &format!("1 of {n}")), "Find does not say 1 of {n}");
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
    // ATL-55.3: what it did in the confirmation strip, plain, never in the status bar.
    assert_eq!(
        support::confirmed(&h).as_deref(),
        Some(atlas_ui::words::plain(&recorded).as_str())
    );
    assert_eq!(h.state().status, None);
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
    // The refusal where the confirmation strip is, saying nothing changed; the status bar says
    // nothing.
    let refused = h
        .state()
        .refused
        .clone()
        .expect("the save's refusal is drawn");
    assert!(
        refused.text.contains("was not recorded"),
        "{}",
        refused.text
    );
    assert!(refused.text.ends_with(atlas_ui::words::NOTHING_CHANGED));
    assert!(has(&h, &atlas_ui::blocks::refused::label(&refused.text)));
    assert_eq!(h.state().status, None);
}

/// Where the tab is drawn.
fn tab(h: &Harness<'_, AtlasUi>, t: Tab) -> egui::Rect {
    h.state()
        .tab_rect(t)
        .unwrap_or_else(|| panic!("no tab {t:?} drawn"))
}

#[test]
fn functions_draws_the_rail_the_code_the_steps_and_the_evidence_left_to_right() {
    // The spike's function is ready, so its queue opens by itself: folded here by a person.
    let mut app = support::app();
    app.show_tab(Tab::Evidence);
    let h = harness_of(app);
    let (code, steps, evidence) = (
        tab(&h, Tab::Code),
        tab(&h, Tab::Steps),
        tab(&h, Tab::Evidence),
    );
    // The queue is folded to its rail while the function is worked on.
    assert!(h.state().tab_rect(Tab::Functions).is_none());
    assert!(code.left() < 100.0, "the rail is wider than its 52 points");
    assert!(code.right() <= steps.left() && steps.right() <= evidence.left());
    // The C under its material's head (C, Assembly, Manual page), level with the steps.
    assert!(
        code.top() > steps.top() && code.top() - steps.top() < 60.0,
        "the C is not under its head: {code:?}, the steps {steps:?}"
    );
    // The views are drawn in them: the C in the material, the evidence on the right.
    let c = h.get_by_label(atlas_ui::views::code::HINT).rect();
    assert!(code.contains_rect(c));
    let e = h.get_by_label(atlas_ui::views::evidence::ONLY).rect();
    assert!(evidence.contains_rect(e));
    // Control: with the queue open the evidence is not drawn.
    let mut app = support::app();
    app.show_tab(Tab::Functions);
    let h = harness_of(app);
    assert!(h.state().tab_rect(Tab::Functions).is_some());
    assert!(h.state().tab_rect(Tab::Evidence).is_none());
    assert!(h.query_by_label(atlas_ui::views::evidence::ONLY).is_none());
}

#[test]
fn the_view_menu_shows_every_view_in_its_workspace() {
    // Every view is in the View menu.
    for tab in Tab::ALL {
        let c = atlas_ui::shell::command(tab.command()).expect("a command");
        assert_eq!(c.menu, Menu::View, "{tab:?}");
    }
    let mut h = harness();
    for tab in Tab::ALL {
        click_button(&mut h, "View");
        // The menu's item, drawn over the top bar's workspace of the same name.
        let item = row(&h, tab.command());
        h.query_all_by_role_and_label(Role::Button, &item)
            .last()
            .unwrap_or_else(|| panic!("no item {item:?}"))
            .click();
        h.run_steps(2);
        assert_eq!(
            h.state().workspace,
            Workspace::of(tab),
            "{tab:?} is not in its workspace"
        );
        assert!(h.state().shown(tab), "{tab:?} is not shown");
        assert!(h.state().tab_rect(tab).is_some(), "{tab:?} is not drawn");
    }
    // Control: a view of another workspace is not drawn.
    assert!(!h.state().shown(Tab::Code));
    assert!(h.state().tab_rect(Tab::Code).is_none());
    // Reset the layout is gone with the layout.
    assert!(atlas_ui::shell::command("view.reset").is_none());
}

#[test]
fn the_context_line_picks_the_firmware_and_project_the_platform() {
    let mut r = fake().recording().clone();
    let first = r.versions[0].firmwares[0].clone();
    r.versions[0].firmwares.push(Choice {
        id: "9.00".into(),
        text: "9.00 (planted by the test)".into(),
    });
    let mut h = harness_of(AtlasUi::new(Box::new(Fake::new(r))));
    // No picker in the footer any more.
    for label in ["platform", "SDK", "compare", "firmware"] {
        assert!(
            h.query_by_role_and_label(Role::ComboBox, label).is_none(),
            "a {label} picker outside Project"
        );
    }
    let context = h
        .query_all_by_role(Role::Button)
        .find(|n| {
            n.accesskit_node()
                .label()
                .map(|l| l.to_string())
                .is_some_and(|l| l.contains(&format!(" {}", first.id)))
        })
        .and_then(|n| n.accesskit_node().label().map(|l| l.to_string()))
        .expect("the context line names the firmware");
    h.get_by_role_and_label(Role::Button, &context).click();
    h.run_steps(2);
    shot(&mut h, "versions");
    assert!(has(&h, atlas_ui::VERSIONS_TITLE), "the popover is not open");
    // The firmware's, above the comparison's of the same words.
    h.query_all_by_role_and_label(Role::RadioButton, "9.00 (planted by the test)")
        .next()
        .expect("the firmware offered")
        .click();
    h.run_steps(2);
    let pick = h.state().version.clone().expect("a version picked");
    assert_eq!(pick.firmware, "9.00");
    assert_eq!(pick.platform, "ps4");
    assert!(
        h.query_all_by_role(Role::Button).any(|n| n
            .accesskit_node()
            .label()
            .map(|l| l.to_string())
            .is_some_and(|l| l.ends_with(" 9.00"))),
        "the context line does not say the firmware picked"
    );
    // Control: compare offers the firmwares but the one looked at.
    let compare: Vec<String> = h
        .query_all_by_role(Role::RadioButton)
        .filter_map(|n| n.accesskit_node().label().map(|l| l.to_string()))
        .collect();
    assert_eq!(
        compare.iter().filter(|l| l.as_str() == first.text).count(),
        2,
        "compare lacks the other firmware: {compare:?}"
    );
    assert_eq!(
        compare
            .iter()
            .filter(|l| l.as_str() == "9.00 (planted by the test)")
            .count(),
        1,
        "compare offers the firmware looked at: {compare:?}"
    );
    // Esc closes it; Open Project there shows the platform and the SDK level.
    press(&mut h, Key::Escape);
    assert!(!has(&h, atlas_ui::VERSIONS_TITLE));
    let context = h
        .query_all_by_role(Role::Button)
        .find(|n| {
            n.accesskit_node()
                .label()
                .map(|l| l.to_string())
                .is_some_and(|l| l.ends_with(" 9.00"))
        })
        .and_then(|n| n.accesskit_node().label().map(|l| l.to_string()))
        .expect("the context line");
    h.get_by_role_and_label(Role::Button, &context).click();
    h.run_steps(2);
    click_button(&mut h, "Open Project");
    h.run_steps(2);
    assert_eq!(h.state().workspace, Workspace::Project);
    // ATL-55.10, board Project: picked there as choices, the firmware the names are for fixed.
    for label in ["platform", "SDK level", "compare to"] {
        assert!(has(&h, label), "no {label} in Project");
    }
    assert!(has(&h, atlas_ui::words::EVERY_SDK));
    assert!(h
        .query_by_role_and_label(Role::ComboBox, "platform")
        .is_none());
}
