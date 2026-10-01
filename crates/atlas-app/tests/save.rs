// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-98: a save never loses a person's work. names/ cannot be regenerated, so a save that
//! truncated the file, overwrote somebody else's edit, dropped a comment or wrote another library's
//! file would lose work for good. Each check has its control. Every test works on a scratch copy.

mod support;

use std::path::{Path, PathBuf};

use atlas_app::workbench::Workbench;
use atlas_app::{NamesPath, Session, CHANGED_ON_DISK};
use atlas_shared::nid;

fn root() -> PathBuf {
    support::root().to_path_buf()
}

/// names/ and measured/ for libSceIme in a scratch directory of their own.
struct Tree {
    dir: PathBuf,
}

impl Tree {
    fn new(name: &str) -> Tree {
        let dir = std::env::temp_dir().join(format!("ps4-abi-save-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for sub in ["names", "measured"] {
            std::fs::create_dir_all(dir.join(sub)).expect("mkdir");
        }
        std::fs::copy(
            atlas_testkit::synthetic("libSceIme.names.yaml"),
            dir.join("names/libSceIme.yaml"),
        )
        .expect("copy");
        std::fs::copy(
            root().join("measured/libSceIme.json"),
            dir.join("measured/libSceIme.json"),
        )
        .expect("copy");
        Tree { dir }
    }

    fn names(&self) -> PathBuf {
        self.dir.join("names/libSceIme.yaml")
    }

    fn session(&self) -> Result<Session, String> {
        let path = NamesPath::new(self.names())?;
        Session::open(path, &self.dir.join("measured/libSceIme.json"))
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).expect("read")
}

/// An edit `check` accepts: sceImeClose marked unsure.
fn edit(session: &mut Session) {
    session
        .toggle_function_flag(&nid("sceImeClose"), "unsure")
        .expect("an edit");
    assert!(session.is_dirty());
}

/// A save writes a temporary file beside the names file and renames it over: where the temporary
/// file cannot be written, the names file is left whole and the save says so. The control removes
/// the obstacle: the same save then writes, and leaves no temporary file behind.
#[test]
fn a_save_that_cannot_complete_leaves_the_file_whole() {
    let tree = Tree::new("atomic");
    let before = read(&tree.names());
    let mut session = tree.session().expect("opens");
    edit(&mut session);
    let temp = tree.dir.join(format!(
        "names/.libSceIme.yaml.saving-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(temp.join("in-the-way")).expect("plant");
    let refused = session
        .save()
        .expect_err("the temporary file cannot be created");
    assert!(refused.0.starts_with("not saved"), "{refused}");
    assert_eq!(before, read(&tree.names()), "the names file is whole");
    assert!(session.is_dirty(), "the edit is kept to save again");

    std::fs::remove_dir_all(&temp).expect("unplant");
    session.save().expect("saves");
    let after = read(&tree.names());
    assert_ne!(before, after, "control: the edit is written");
    assert!(after.contains("\"unsure\": true") || after.contains("unsure: true"));
    let left: Vec<_> = std::fs::read_dir(tree.dir.join("names"))
        .expect("names/")
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(1, left.len(), "no temporary file is left: {left:?}");
}

/// A file somebody changed since it was read is not overwritten: the save is refused with the
/// reason, the file named as changed on disk, and the other edit is still on disk. A save
/// confirming that file overwrites it; a save confirming nothing does not. The control is the same
/// save with no planted edit.
#[test]
fn a_concurrent_edit_is_never_overwritten_without_confirmation() {
    let tree = Tree::new("concurrent");
    let mut wb = Workbench::new(tree.session().expect("opens"));
    edit(&mut wb.session);
    let planted = format!("{}# written by somebody else\n", read(&tree.names()));
    std::fs::write(tree.names(), &planted).expect("plant a concurrent edit");

    let saved = wb.save(&[]);
    assert!(saved.message.contains(CHANGED_ON_DISK), "{}", saved.message);
    assert_eq!(vec![tree.names()], saved.changed_on_disk);
    assert_eq!(planted, read(&tree.names()), "the other edit is kept");
    assert!(wb.session.is_dirty());
    // A save that confirms nothing overwrites nothing.
    let again = wb.save(&[]);
    assert!(again.message.contains(CHANGED_ON_DISK), "{}", again.message);
    assert_eq!(
        planted,
        read(&tree.names()),
        "an unconfirmed save overwrites nothing"
    );

    let confirmed = wb.save(&again.changed_on_disk);
    assert!(
        confirmed.message.starts_with("saved"),
        "{}",
        confirmed.message
    );
    assert!(confirmed.changed_on_disk.is_empty());
    assert_ne!(planted, read(&tree.names()), "confirmed: overwritten");
    assert!(!wb.session.is_dirty());

    // Control: with nothing planted, a save goes through at once, and a second edit saves over
    // the file this session wrote.
    let tree = Tree::new("concurrent-control");
    let mut wb = Workbench::new(tree.session().expect("opens"));
    edit(&mut wb.session);
    let saved = wb.save(&[]);
    assert!(saved.message.starts_with("saved"), "{}", saved.message);
    edit(&mut wb.session);
    let saved = wb.save(&[]);
    assert!(saved.message.starts_with("saved"), "{}", saved.message);
}

/// ps4-abi ABI-111: a confirmation covers the change the refusal reported and no other. A second edit made
/// on disk after the refusal is refused again, and kept; confirmed once more, now that it was
/// reported, it is overwritten. The control is the first test's: a confirmation right after the
/// refusal overwrites.
#[test]
fn a_confirmation_overwrites_only_the_change_it_was_shown() {
    let tree = Tree::new("reported");
    let mut wb = Workbench::new(tree.session().expect("opens"));
    edit(&mut wb.session);
    let first = format!("{}# the first edit elsewhere\n", read(&tree.names()));
    std::fs::write(tree.names(), &first).expect("plant");
    let saved = wb.save(&[]);
    assert!(saved.message.contains(CHANGED_ON_DISK), "{}", saved.message);

    let second = format!("{first}# the second edit elsewhere\n");
    std::fs::write(tree.names(), &second).expect("plant again");
    let saved = wb.save(&saved.changed_on_disk);
    assert!(saved.message.contains(CHANGED_ON_DISK), "{}", saved.message);
    assert_eq!(second, read(&tree.names()), "the later edit is kept");

    let saved = wb.save(&saved.changed_on_disk);
    assert!(saved.message.starts_with("saved"), "{}", saved.message);
    assert_ne!(second, read(&tree.names()), "confirmed: overwritten");
}

/// ps4-abi ABI-111: a names path that is a symbolic link is not saved over: the rename would leave a regular
/// file where the link was. The link and the file it points at are left as they were. The control
/// is the same edit saved to the file itself, which goes through.
#[cfg(unix)]
#[test]
fn a_symlinked_names_file_is_refused() {
    let tree = Tree::new("symlink");
    let target = tree.dir.join("elsewhere.yaml");
    std::fs::rename(tree.names(), &target).expect("move");
    std::os::unix::fs::symlink(&target, tree.names()).expect("link");
    let before = read(&target);
    let mut session = tree.session().expect("opens through the link");
    edit(&mut session);
    let refused = session.save().expect_err("a link");
    assert!(refused.0.contains("symbolic link"), "{refused}");
    assert!(std::fs::symlink_metadata(tree.names())
        .expect("still there")
        .file_type()
        .is_symlink());
    assert_eq!(before, read(&target));

    std::fs::remove_file(tree.names()).expect("unlink");
    std::fs::rename(&target, tree.names()).expect("back");
    let mut session = tree.session().expect("opens");
    edit(&mut session);
    session.save().expect("control: a regular file saves");
}

/// A file deleted since it was read, or created since a session began without one, is a change on
/// disk too.
#[test]
fn a_file_created_or_deleted_since_it_was_read_is_a_change() {
    let tree = Tree::new("deleted");
    let mut session = tree.session().expect("opens");
    edit(&mut session);
    std::fs::remove_file(tree.names()).expect("delete");
    let refused = session.save().expect_err("deleted since read");
    assert!(refused.0.contains(CHANGED_ON_DISK), "{refused}");
    assert!(!tree.names().exists());
}

/// A body comment survives a save through the interface. The control is the file without the
/// comment, which saves to text without it: the comment in the saved file is the one read.
#[test]
fn a_body_comment_survives_a_save() {
    let tree = Tree::new("comment");
    let text = read(&tree.names()).replacen(
        "- function: \"sceImeClose\"",
        "# a person's note about sceImeClose\n- function: \"sceImeClose\"",
        1,
    );
    assert!(text.contains("# a person's note"), "planted");
    std::fs::write(tree.names(), &text).expect("write");
    let mut session = tree.session().expect("opens");
    edit(&mut session);
    session.save().expect("saves");
    let saved = read(&tree.names());
    assert!(
        saved.contains("# a person's note about sceImeClose\n- function: \"sceImeClose\""),
        "{saved}"
    );

    let control = Tree::new("comment-control");
    let mut session = control.session().expect("opens");
    edit(&mut session);
    session.save().expect("saves");
    assert!(!read(&control.names()).contains("# a person's note"));
}

/// A names path whose stem is not the library is refused when opened, before any edit; so is a file
/// that says it is another library's. The control opens the right file.
#[test]
fn a_names_file_of_another_library_is_refused_before_any_edit() {
    let tree = Tree::new("stem");
    let wrong = tree.dir.join("names/libScePad.yaml");
    std::fs::copy(tree.names(), &wrong).expect("copy");
    let measured: serde_json::Value =
        serde_json::from_str(&read(&tree.dir.join("measured/libSceIme.json"))).expect("JSON");
    let path = NamesPath::new(&wrong).expect("a names path");
    let refused = Session::from_parts(path, measured.clone(), Some(&read(&wrong)))
        .err()
        .expect("another library's file");
    assert!(refused.contains("not the names file"), "{refused}");

    let says = read(&tree.names()).replacen("\"libSceIme\"", "\"libScePad\"", 1);
    let path = NamesPath::new(tree.names()).expect("a names path");
    let refused = Session::from_parts(path, measured.clone(), Some(&says))
        .err()
        .expect("says it is another library's");
    assert!(refused.contains("libScePad"), "{refused}");

    tree.session().expect("control: the right file opens");
}
