// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-105: the function list grouped by abi-core's progress model (ps4-abi ABI-104), and a set's layouts
//! (ps4-abi ABI-138). What a list shows, folds and selects is atlas-ui's (decision-10); the grouping and
//! the set's reach are computed here. Every test works on a scratch copy of names/libSceIme.yaml
//! over the committed measurement, read only; each check has a control that shows it failing when
//! what it tests is taken away.

mod support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use atlas_app::layouts::Tone;
use atlas_app::workbench::{grouped, Workbench};
use atlas_app::{NamesPath, Session};
use atlas_generate::progress::Group;
use atlas_shared::nid;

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
        .with_tools(support::tools().clone())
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

/// The groups ps4-abi progress computes from disk for the same names file: what the list must show.
fn from_disk(names_dir: &Path) -> BTreeMap<String, Group> {
    atlas_generate::progress::load(
        &root().join("measured"),
        names_dir,
        &root().join("external/ps4libdoc"),
        &[],
        support::tools().headers(),
        "libSceIme",
    )
    .expect("loads")
    .entries
    .into_iter()
    .filter(|e| e.row.kind == atlas_choices::names::Kind::Function)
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
    let order = grouped(0..marks.rows.len(), |i| {
        (marks.rows[i].group, marks.rows[i].permille)
    });
    let mut seen = order.clone();
    seen.sort_unstable();
    assert_eq!((0..marks.rows.len()).collect::<Vec<_>>(), seen);
    // Each group's rows together, the groups in the progress model's order.
    let groups: Vec<usize> = order
        .iter()
        .map(|i| {
            Group::ALL
                .iter()
                .position(|g| *g == marks.rows[*i].group)
                .expect("a group")
        })
        .collect();
    assert!(groups.windows(2).all(|w| w[0] <= w[1]), "{groups:?}");
    // In progress by percentage, highest first.
    let in_progress: Vec<u32> = order
        .iter()
        .filter(|i| marks.rows[**i].group == Group::InProgress)
        .map(|i| marks.rows[*i].permille)
        .collect();
    assert!(in_progress.len() > 1);
    assert!(
        in_progress.windows(2).all(|w| w[0] >= w[1]),
        "{in_progress:?}"
    );
    // The control: the order grouped() makes is not the list order it was given.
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
    // Marking ready a function the header declares with unspecified arguments is refused, with
    // why (ATL-54); the mark planted all the same is check's ready-but-unspecified, and taking it
    // away is never refused. arity.rs marks a declared one ready.
    let close = nid("sceImeClose");
    let refused = wb.toggle_ready(&close).expect_err("unspecified");
    assert!(
        refused.contains("`int32_t sceImeClose();`")
            && refused.contains("the names entry lists no parameter"),
        "{refused}"
    );
    assert_eq!(Group::InProgress, group_of(&wb, "sceImeClose"));
    wb.session
        .toggle_function_flag(&close, "ready")
        .expect("planted");
    assert!(wb
        .session
        .faults()
        .iter()
        .any(|f| f.code == "ready-but-unspecified" && f.at == "functions.sceImeClose.ready"));
    wb.toggle_ready(&close).expect("taken away");
    assert_eq!(Group::InProgress, group_of(&wb, "sceImeClose"));
    assert!(!wb
        .session
        .faults()
        .iter()
        .any(|f| f.code == "ready-but-unspecified"));
    assert!(
        wb.progress_line().starts_with("ready 0 / "),
        "{}",
        wb.progress_line()
    );
    // Marked ready on the contradicting entry: still contradicts, and nothing can be saved.
    wb.toggle_ready(&nid("sceImeGetPanelSize"))
        .expect("toggled");
    assert_eq!(Group::Contradicts, group_of(&wb, "sceImeGetPanelSize"));
    assert!(wb
        .session
        .faults()
        .iter()
        .any(|f| f.code == "ready-with-a-contradiction"));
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
        support::tools().headers(),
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
    let wb = wb(&dir.0);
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
    let items = wb.layout_findings(key);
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
    // And its list is grouped too: in the five queued groups only, every layout once.
    let layouts = wb.layouts();
    let order = grouped(0..layouts.rows.len(), |i| {
        (layouts.rows[i].group, layouts.rows[i].permille)
    });
    assert!(order.iter().all(|i| layouts.rows[*i].group.queued()));
    assert_eq!(5, Group::ALL.iter().filter(|g| g.queued()).count());
    let mut rows = order.clone();
    rows.sort_unstable();
    assert_eq!((0..layouts.rows.len()).collect::<Vec<_>>(), rows);
}

/// ps4-abi ABI-138: with a set, the layouts its functions reach are the set's; the control: without one,
/// none is.
#[test]
fn a_set_of_one_function_reaches_only_that_functions_layouts() {
    let dir = Scratch::new("set-layouts");
    let function = "ziPDcIjO0Vk";
    let members = [("libSceIme".to_string(), function.to_string())].into();
    let wb = wb(&dir.0);
    let marks = wb.marks();
    let in_set = |members: Option<&std::collections::BTreeSet<(String, String)>>| {
        let mut keys: Vec<String> =
            atlas_app::layouts::Layouts::build(&wb.session, &marks, members)
                .rows
                .into_iter()
                .filter(|r| r.in_set)
                .map(|r| r.key)
                .collect();
        keys.sort();
        keys
    };
    let own: Vec<String> = (0..3)
        .map(|a| format!("libSceIme:{function}:arg{a}"))
        .collect();
    assert_eq!(own, in_set(Some(&members)));
    assert!(wb.layouts().rows.len() > own.len());
    assert!(in_set(None).is_empty());
}
