//! ATL-2.8: the last edits of a session taken back one by one (⌘Z, Edit > Undo, the palette) and
//! done again (⇧⌘Z, Edit > Redo), over atlas-fake's history. Every check has its control.

mod support;

use atlas_api::{Command, Edit, Refusal, Subject};
use atlas_ui::AtlasUi;
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{harness, has};

/// A rename recorded as applied, made as the dialog makes it: the local's old and new names.
fn rename(h: &mut Harness<'_, AtlasUi>) -> (String, String) {
    let (edit, old) = {
        let app = h.state();
        let rev = app.atlas.revision();
        let f = app.sel.function.clone().expect("a function");
        let c = app.atlas.function_c(rev, &f).expect("the C");
        let r = support::fake();
        let found = r
            .recording()
            .commands
            .iter()
            .find_map(|(e, a)| match (e, a) {
                (Edit::Local(l), Ok(_)) if l.local.function == f && l.array.is_none() => {
                    let old =
                        c.lines
                            .iter()
                            .flat_map(|x| &x.tokens)
                            .find_map(|t| match &t.subject {
                                Some(Subject::Local { storage }) if *storage == l.local.storage => {
                                    Some(t.text.clone())
                                }
                                _ => None,
                            })?;
                    Some((e.clone(), old))
                }
                _ => None,
            });
        found.expect("a rename recorded")
    };
    let Edit::Local(l) = &edit else {
        unreachable!()
    };
    let new = l.name.clone();
    let against = h.state().atlas.revision();
    h.state_mut()
        .atlas
        .command(Command { against, edit })
        .expect("applied");
    h.run_steps(3);
    (old, new)
}

fn cmd(h: &mut Harness<'_, AtlasUi>, modifiers: Modifiers, key: Key) {
    h.key_press_modifiers(modifiers, key);
    h.run_steps(3);
}

fn menu_item(h: &mut Harness<'_, AtlasUi>, menu: &str, item: &str) -> bool {
    h.get_by_role_and_label(Role::Button, menu).click();
    h.run_steps(2);
    let label = {
        let ctx = h.ctx.clone();
        let id = atlas_ui::shell::COMMANDS
            .iter()
            .find(|c| c.title == item)
            .expect("a command")
            .id;
        match h.state().keys.words(&ctx, id) {
            Some(k) => format!("{item} {k}"),
            None => item.to_string(),
        }
    };
    let node = h.get_by_role_and_label(Role::Button, &label);
    let enabled = !node.accesskit_node().is_disabled();
    node.click();
    h.run_steps(3);
    enabled
}

use egui_kittest::kittest::NodeT;

#[test]
fn an_edit_is_undone_and_redone_by_its_keys() {
    let mut h = harness();
    let (old, new) = rename(&mut h);
    assert!(has(&h, &new) && !has(&h, &old));
    cmd(&mut h, Modifiers::COMMAND, Key::Z);
    assert!(has(&h, &old), "⌘Z did not bring {old:?} back");
    assert!(!has(&h, &new));
    // ATL-55.3: the confirmation strip says what it took back, never the status bar.
    assert!(
        support::confirmed(&h).is_some_and(|s| s.starts_with("Undone: ")),
        "{:?}",
        support::confirmed(&h)
    );
    cmd(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    assert!(has(&h, &new), "⇧⌘Z did not do it again");
    assert!(!has(&h, &old));
    // Control: an undo with nothing to undo changes nothing.
    let mut h = harness();
    let rev = h.state().atlas.revision();
    let before = support::fake().recording().c[0].lines.len();
    cmd(&mut h, Modifiers::COMMAND, Key::Z);
    assert_eq!(h.state().atlas.revision(), rev);
    assert_eq!(
        h.state()
            .atlas
            .function_c(rev, &h.state().sel.function.clone().expect("f"))
            .expect("the C")
            .lines
            .len(),
        before
    );
}

#[test]
fn undo_and_redo_are_in_the_edit_menu_disabled_with_nothing_to_do() {
    let mut h = harness();
    // Control: with no edit, both are disabled and do nothing.
    assert!(!menu_item(&mut h, "Edit", "Undo"));
    h.key_press(Key::Escape);
    h.run_steps(2);
    assert!(!menu_item(&mut h, "Edit", "Redo"));
    h.key_press(Key::Escape);
    h.run_steps(2);
    let (old, new) = rename(&mut h);
    assert!(
        menu_item(&mut h, "Edit", "Undo"),
        "Undo is disabled after an edit"
    );
    assert!(has(&h, &old));
    assert!(
        menu_item(&mut h, "Edit", "Redo"),
        "Redo is disabled after an undo"
    );
    assert!(has(&h, &new));
    // The palette lists both.
    cmd(&mut h, Modifiers::COMMAND, Key::K);
    assert!(h.query_all_by_label_contains("Undo").next().is_some());
    assert!(h.query_all_by_label_contains("Redo").next().is_some());
}

#[test]
fn an_undo_after_a_save_is_refused_saying_the_file_is_written() {
    let mut h = harness();
    rename(&mut h);
    let rev = h.state().atlas.revision();
    h.state_mut()
        .atlas
        .command(Command {
            against: rev,
            edit: Edit::Save { confirmed: vec![] },
        })
        .expect("saved");
    let rev = h.state().atlas.revision();
    let r = h.state_mut().atlas.command(Command {
        against: rev,
        edit: Edit::Undo,
    });
    assert!(
        matches!(&r, Err(Refusal::Refused { why, .. }) if why.contains("the file is written")),
        "{r:?}"
    );
    assert_eq!(h.state().atlas.revision(), rev);
    // Control: before the save, the same undo is applied.
    let mut h = harness();
    rename(&mut h);
    let rev = h.state().atlas.revision();
    assert!(h
        .state_mut()
        .atlas
        .command(Command {
            against: rev,
            edit: Edit::Undo,
        })
        .is_ok());
    // And an undo against a revision gone is stale, as every command.
    let r = h.state_mut().atlas.command(Command {
        against: rev,
        edit: Edit::Redo,
    });
    assert!(matches!(r, Err(Refusal::Stale { .. })), "{r:?}");
}
