// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ABI-105: the function list grouped by abi-core's progress model (ABI-104), and a set narrowing
//! the lists (ABI-129, ABI-137, ABI-138). Every test works on a scratch copy of names/libSceIme.yaml
//! over the committed measurement, read only; each check has a control that shows it failing when
//! what it tests is taken away.

mod support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use atlas_app::layouts::Tone;
use atlas_app::workbench::{Entry, Tab, Workbench};
use atlas_app::{NamesPath, Session};
use atlas_choices::names::nid;
use atlas_generate::progress::Group;

fn root() -> PathBuf {
    support::root().to_path_buf()
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "ps4-abi-session-progress-{name}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(dir.join("names")).expect("mkdir");
        std::fs::copy(
            root().join("names/libSceIme.yaml"),
            dir.join("names/libSceIme.yaml"),
        )
        .expect("copy");
        Scratch(dir)
    }

    fn names(&self) -> PathBuf {
        self.0.join("names")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn wb(dir: &Path) -> Workbench {
    let path = NamesPath::new(dir.join("names/libSceIme.yaml")).expect("a names path");
    let session = Session::open(path, &root().join("measured/libSceIme.json"))
        .expect("opens")
        .with_external(&root().join("external/ps4libdoc"))
        .expect("external/ps4libdoc reads");
    Workbench::new(session)
}

fn row_of(wb: &Workbench, name: &str) -> usize {
    let n = nid(name);
    wb.marks()
        .rows
        .iter()
        .position(|r| r.nid == n)
        .expect("measured")
}

fn group_of(wb: &Workbench, name: &str) -> Group {
    wb.marks().rows[row_of(wb, name)].group
}

fn select(wb: &mut Workbench, name: &str) {
    let i = row_of(wb, name);
    wb.select(i);
}

/// The groups ps4-abi progress computes from disk for the same names file: what the list must show.
fn from_disk(names_dir: &Path) -> BTreeMap<String, Group> {
    atlas_generate::progress::load(
        &root().join("measured"),
        names_dir,
        &root().join("external/ps4libdoc"),
        &[],
        atlas_app::settings::headers(),
        "libSceIme",
    )
    .expect("loads")
    .entries
    .into_iter()
    .filter(|e| e.row.kind == atlas_generate::progress::Kind::Function)
    .map(|e| (e.row.key, e.group))
    .collect()
}

#[test]
fn the_list_is_the_progress_models_five_groups_each_row_in_one() {
    let dir = Scratch::new("groups");
    let wb = wb(&dir.0);
    let disk = from_disk(&dir.names());
    let marks = wb.marks();
    for r in &marks.rows {
        assert_eq!(disk.get(&r.nid), Some(&r.group), "{}", r.shown());
    }
    let entries = wb.entries();
    let headings: Vec<Group> = entries
        .iter()
        .filter_map(|e| match e {
            Entry::Group { group, .. } => Some(*group),
            _ => None,
        })
        .collect();
    assert_eq!(Group::ALL.to_vec(), headings);
    let mut seen: Vec<usize> = entries
        .iter()
        .filter_map(|e| match e {
            Entry::Row { row, .. } => Some(*row),
            _ => None,
        })
        .collect();
    seen.sort_unstable();
    assert_eq!((0..marks.rows.len()).collect::<Vec<_>>(), seen);
    // Each row under its own group's heading.
    let mut under = None;
    for e in &entries {
        match e {
            Entry::Group { group, .. } => under = Some(*group),
            Entry::Row { row, .. } => assert_eq!(under, Some(marks.rows[*row].group)),
            Entry::Library { .. } => {}
        }
    }
    // In progress by percentage, highest first.
    let in_progress: Vec<u32> = entries
        .iter()
        .filter_map(|e| match e {
            Entry::Row { row, .. } if marks.rows[*row].group == Group::InProgress => {
                Some(marks.rows[*row].permille)
            }
            _ => None,
        })
        .collect();
    assert!(in_progress.len() > 1);
    assert!(
        in_progress.windows(2).all(|w| w[0] >= w[1]),
        "{in_progress:?}"
    );
    // The control: the order grouped() makes is not the list order it was given.
    let order: Vec<usize> = entries
        .iter()
        .filter_map(|e| match e {
            Entry::Row { row, .. } => Some(*row),
            _ => None,
        })
        .collect();
    assert_ne!((0..marks.rows.len()).collect::<Vec<_>>(), order);
}

#[test]
fn a_planted_edit_moves_an_entry_as_check_and_the_generator_would() {
    let dir = Scratch::new("moves");
    let mut wb = wb(&dir.0);
    assert_eq!(Group::InProgress, group_of(&wb, "sceImeGetPanelSize"));
    assert_eq!(Group::InProgress, group_of(&wb, "sceImeClose"));
    // Two parameters where the floor is three: check's fewer-than-the-floor.
    wb.session
        .remove_param(&nid("sceImeGetPanelSize"), 2)
        .expect("removed");
    assert_eq!(Group::Contradicts, group_of(&wb, "sceImeGetPanelSize"));
    // Marked ready; marked again, the mark is taken away.
    select(&mut wb, "sceImeClose");
    wb.toggle_ready().expect("toggled");
    assert_eq!(Group::Ready, group_of(&wb, "sceImeClose"));
    assert!(
        wb.progress_line().starts_with("ready 1 / "),
        "{}",
        wb.progress_line()
    );
    wb.toggle_ready().expect("toggled");
    assert_eq!(Group::InProgress, group_of(&wb, "sceImeClose"));
    assert!(
        wb.progress_line().starts_with("ready 0 / "),
        "{}",
        wb.progress_line()
    );
    // Marked ready on the contradicting entry: still contradicts, and nothing can be saved.
    select(&mut wb, "sceImeGetPanelSize");
    wb.toggle_ready().expect("toggled");
    assert_eq!(Group::Contradicts, group_of(&wb, "sceImeGetPanelSize"));
    assert!(wb
        .session
        .faults()
        .iter()
        .any(|f| f.code == "ready-with-a-contradiction"));
}

#[test]
fn a_folded_group_is_left_out_and_the_groups_are_stepped_through() {
    let dir = Scratch::new("fold");
    let mut wb = wb(&dir.0);
    let untouched = |wb: &Workbench| {
        wb.entries()
            .iter()
            .filter(|e| {
                matches!(e, Entry::Row { row, .. }
                         if wb.marks().rows[*row].group == Group::Untouched)
            })
            .count()
    };
    let before = untouched(&wb);
    assert!(before > 0);
    wb.toggle_group(Tab::Functions, Group::Untouched);
    assert_eq!(0, untouched(&wb));
    assert!(wb.collapsed[0].contains(&Group::Untouched));
    // The heading stays, with its count, and the control: folding it again unfolds it.
    assert!(wb.entries().contains(&Entry::Group {
        library: "libSceIme".into(),
        group: Group::Untouched
    }));
    assert_eq!(before, wb.group_count("libSceIme", Group::Untouched));
    wb.toggle_group(Tab::Functions, Group::Untouched);
    assert_eq!(before, untouched(&wb));

    // Forward from the exhausted group reaches the first row of in progress, back comes back.
    let first = |wb: &Workbench, g: Group| {
        wb.visible()
            .into_iter()
            .find(|i| wb.marks().rows[*i].group == g)
            .expect("a row")
    };
    let exhausted = first(&wb, Group::Exhausted);
    wb.select(exhausted);
    wb.jump_group(Tab::Functions, true).expect("a group");
    assert_eq!(first(&wb, Group::InProgress), wb.selected[0]);
    wb.jump_group(Tab::Functions, true).expect("a group");
    assert_eq!(first(&wb, Group::Untouched), wb.selected[0]);
    wb.jump_group(Tab::Functions, false).expect("a group");
    wb.jump_group(Tab::Functions, false).expect("a group");
    assert_eq!(first(&wb, Group::Exhausted), wb.selected[0]);
    // Down within a group walks its rows in the grouped order, not by address.
    let order: Vec<usize> = wb
        .visible()
        .into_iter()
        .filter(|i| wb.marks().rows[*i].group == Group::Exhausted)
        .collect();
    assert!(order.len() > 1);
    wb.move_by(1).expect("moves");
    assert_eq!(order[1], wb.selected[0]);
}

#[test]
fn the_group_and_position_survive_a_save_and_a_library_switch() {
    let dir = Scratch::new("survive");
    let mut wb = wb(&dir.0);
    wb.toggle_group(Tab::Functions, Group::Untouched);
    select(&mut wb, "sceImeOpen");
    let open = wb.selected[0];
    let group = group_of(&wb, "sceImeOpen");
    // An edit, then a save.
    wb.session
        .toggle_function_flag(&nid("sceImeOpen"), "unsure")
        .expect("toggled");
    let saved = wb.save(&[]);
    assert!(!wb.session.is_dirty(), "{}", saved.message);
    assert_eq!(open, wb.selected[0]);
    assert_eq!(group, group_of(&wb, "sceImeOpen"));
    assert!(wb.collapsed[0].contains(&Group::Untouched));
    // Away to another library and back.
    wb.open_library("libSceKeyboard").expect("opens");
    assert_eq!("libSceKeyboard", wb.session.library());
    wb.open_library("libSceIme").expect("opens");
    assert_eq!(open, wb.selected[0]);
    assert_eq!(group, group_of(&wb, "sceImeOpen"));
    assert!(wb.collapsed[0].contains(&Group::Untouched));
    // The control: a library opened fresh starts at its first row shown, which is not this one.
    assert_ne!(Some(&open), wb.visible().first());
}

#[test]
fn the_progress_line_is_ready_exhausted_total_and_the_mean() {
    let dir = Scratch::new("line");
    let wb = wb(&dir.0);
    let lib = atlas_generate::progress::load(
        &root().join("measured"),
        &dir.names(),
        &root().join("external/ps4libdoc"),
        &[],
        atlas_app::settings::headers(),
        "libSceIme",
    )
    .expect("loads");
    assert_eq!(
        format!(
            "ready {} / exhausted {} / {} · mean {:.1}%",
            lib.count(Group::Ready),
            lib.count(Group::Exhausted),
            lib.entries.len(),
            lib.mean_percent()
        ),
        wb.progress_line()
    );
}

#[test]
fn an_entrys_progress_lists_each_missing_element_with_its_methods() {
    let dir = Scratch::new("evidence");
    let mut wb = wb(&dir.0);
    select(&mut wb, "sceImeClose");
    let marks = wb.marks();
    let lines = atlas_app::marks::progress_lines(
        marks
            .function_progress(&nid("sceImeClose"))
            .expect("an entry"),
    );
    assert!(
        lines[0].contains("in progress") && lines[0].contains("next: integer ceiling"),
        "{lines:?}"
    );
    assert!(lines.iter().any(|l| l.contains(
        "○ integer ceiling — no callers in any corpus: only from a console run or a new corpus"
    )));
    // The control: an established element is not listed as missing.
    assert!(!lines.iter().any(|l| l.contains("○ name ")));
    assert!(
        !lines.iter().any(|l| l.contains("○ return type ")),
        "{lines:?}"
    );

    // A layout's findings say the same of it: SceImeParam's console two-fills run.
    let key = "libSceIme:WmYDzdC4EHI:arg0";
    let i = wb
        .session
        .structures()
        .iter()
        .position(|r| r.key == key)
        .expect("the layout");
    wb.select_layout(i);
    let items = wb.layout_findings();
    assert!(
        items
            .iter()
            .any(|l| l.tone == Tone::Heading && l.text.starts_with("── progress — ")),
        "{items:?}"
    );
    assert!(
        items
            .iter()
            .any(|l| l.text.contains("○ console size — console two-fills run")),
        "{items:?}"
    );
    // And its list is grouped too: five headings, every layout once.
    let entries = wb.layout_entries();
    assert_eq!(5, entries.iter().filter(|(_, i)| i.is_none()).count());
    let mut rows: Vec<usize> = entries.iter().filter_map(|(_, i)| *i).collect();
    rows.sort_unstable();
    assert_eq!((0..wb.layouts().rows.len()).collect::<Vec<_>>(), rows);
}

/// The functions the list shows, by name or NID.
fn listed(wb: &Workbench) -> Vec<String> {
    let marks = wb.marks();
    wb.entries()
        .iter()
        .filter_map(|e| match e {
            Entry::Row { row, .. } => Some(marks.rows[*row].shown().to_string()),
            _ => None,
        })
        .collect()
}

/// ABI-129: a set narrows the function list to the set's functions of this library.
#[test]
fn a_set_narrows_the_list_to_its_functions_and_widens_again() {
    let dir = Scratch::new("set");
    let all = listed(&wb(&dir.0));
    assert!(all.len() > 50, "{}", all.len());
    // Two of libSceIme's, and one listed for another library, which must not show here.
    let members = [
        ("libSceIme", "sceImeOpen"),
        ("libSceIme", "sceImeUpdate"),
        ("libkernel", "sceImeClose"),
    ]
    .iter()
    .map(|(l, n)| (l.to_string(), nid(n)))
    .collect();
    let mut wb = wb(&dir.0).with_set("t", members);
    let mut shown = listed(&wb);
    shown.sort();
    assert_eq!(vec!["sceImeOpen", "sceImeUpdate"], shown);
    // The selection is kept on a row the set shows.
    assert!(wb.visible().contains(&wb.selected[0]));
    // The control: toggled, every function shows again, and toggled once more it narrows back.
    let said = wb.toggle_set().expect("a set");
    assert_eq!(all, listed(&wb));
    assert!(said.contains("every function"), "{said}");
    wb.toggle_set().expect("a set");
    assert_eq!(2, listed(&wb).len());
}

/// The set of two of libSceIme's functions the set tests narrow the list to.
fn two(dir: &Path) -> Workbench {
    let members = [("libSceIme", "sceImeOpen"), ("libSceIme", "sceImeUpdate")]
        .iter()
        .map(|(l, n)| (l.to_string(), nid(n)))
        .collect();
    wb(dir).with_set("t", members)
}

/// ABI-137: a jump out of the set shows the function without switching the set off, marked as
/// outside it. Going back is the browser's since ABI-136.15. The control: a member of the set is
/// not marked outside it.
#[test]
fn following_a_call_out_of_the_set_keeps_the_set_on() {
    let dir = Scratch::new("follow");
    let mut wb = two(&dir.0);
    select(&mut wb, "sceImeOpen");
    wb.set_search("Ime");
    let outside = nid("sceImeKeyboardOpen");
    wb.jump_to("libSceIme", &outside).expect("measured");
    // The set stays on: its functions and the one followed to, marked as outside it.
    assert!(wb.set.as_ref().is_some_and(|s| s.on));
    let mut shown = listed(&wb);
    shown.sort();
    assert_eq!(
        vec!["sceImeKeyboardOpen", "sceImeOpen", "sceImeUpdate"],
        shown
    );
    assert!(wb.outside_set("libSceIme", &outside));
    assert!(!wb.outside_set("libSceIme", &nid("sceImeOpen")));
}

/// ABI-137: the followed function is listed only until the person moves away from it.
#[test]
fn a_followed_function_leaves_the_list_when_the_person_moves_away() {
    let dir = Scratch::new("away");
    let mut wb = two(&dir.0);
    select(&mut wb, "sceImeOpen");
    wb.jump_to("libSceIme", &nid("sceImeKeyboardOpen"))
        .expect("measured");
    assert_eq!(3, listed(&wb).len());
    let at = wb.selected[0];
    wb.move_by(-1).expect("moves");
    assert_ne!(at, wb.selected[0]);
    assert_eq!(2, listed(&wb).len(), "{:?}", listed(&wb));
    assert!(wb.visible().contains(&wb.selected[0]));
    // The control: a jump to a member of the set lists nothing beyond it.
    select(&mut wb, "sceImeOpen");
    wb.jump_to("libSceIme", &nid("sceImeUpdate"))
        .expect("measured");
    assert_eq!(2, listed(&wb).len());
    assert!(wb.followed.is_none());
}

/// The layouts listed, by key.
fn layouts_listed(wb: &Workbench) -> Vec<String> {
    let layouts = wb.layouts();
    let mut keys: Vec<String> = wb
        .layout_rows()
        .iter()
        .map(|i| layouts.rows[*i].key.clone())
        .collect();
    keys.sort();
    keys
}

/// The total of a progress line, `ready R / exhausted E / T · mean M%`.
fn total(line: &str) -> usize {
    line.split(" / ")
        .nth(2)
        .and_then(|t| t.split(' ').next())
        .and_then(|t| t.parse().ok())
        .expect("a progress line")
}

/// ABI-138: with a set on, the layout list holds the layouts its functions reach, and its progress
/// line counts them; toggled off, every layout again.
#[test]
fn a_set_of_one_function_lists_only_that_functions_layouts() {
    let dir = Scratch::new("set-layouts");
    let function = "ziPDcIjO0Vk";
    let members = [("libSceIme".to_string(), function.to_string())].into();
    let mut wb = wb(&dir.0).with_set("t", members);
    wb.tab = Tab::Structures;
    let own: Vec<String> = (0..3)
        .map(|a| format!("libSceIme:{function}:arg{a}"))
        .collect();
    assert_eq!(own, layouts_listed(&wb));
    assert!(wb.layout_rows().contains(&wb.selected[1]));
    assert_eq!(3, total(&wb.layout_progress_line()));

    // The control: toggled off, every layout, and the line counts the library's rows again.
    let said = wb.toggle_set().expect("a set");
    assert!(said.contains("every layout"), "{said}");
    let every = layouts_listed(&wb);
    assert_eq!(wb.layouts().rows.len(), every.len());
    assert!(every.len() > own.len());
    assert_eq!(
        wb.marks().progress.entries.len(),
        total(&wb.layout_progress_line())
    );
    // And a workbench without a set lists every layout.
    let plain = self::wb(&dir.0);
    assert_eq!(every, layouts_listed(&plain));
}
