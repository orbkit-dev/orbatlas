//! ATL-55.10: the blocks of Project, Header and Review from hand-written view models, with no
//! project, no recording and no Atlas. A job's row returns its button and says what its state is
//! in its border; a table returns the row whose button was pressed; a card returns its button and
//! its link; a list returns the item clicked; a file returns the line clicked and draws only the
//! rows in view; the checks say pass or fail by mark and words; a dialog's card holds its fields.
//! Every check with its control.

#[path = "support/clash.rs"]
mod clash;

use std::borrow::Cow;

use atlas_ui::atoms::ButtonKind;
use atlas_ui::blocks::{
    CardLook, CardPart, CheckList, CheckRow, CountRow, FileLine, FileView, InfoCard, ItemList,
    JobRow, ListItem, ListSection, RowLook, TallyTable,
};
use atlas_ui::gallery::prepare;
use atlas_ui::theme::Ink;
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;

fn harness<S: 'static>(
    size: (f32, f32),
    state: S,
    mut draw: impl FnMut(&mut egui::Ui, &mut S) + 'static,
) -> Harness<'static, S> {
    let mut fresh = true;
    let mut h = Harness::builder().with_size(size).build_ui_state(
        move |ui, s: &mut S| {
            if std::mem::take(&mut fresh) {
                prepare(ui.ctx());
                return;
            }
            draw(ui, s)
        },
        state,
    );
    h.run_steps(3);
    h
}

fn has<S>(h: &Harness<'_, S>, label: &str) -> bool {
    h.query_all_by_label(label).next().is_some()
}

#[test]
fn a_job_row_returns_its_button_and_its_link() {
    let mut h = harness((700.0, 300.0), (0, 0), |ui, n: &mut (usize, usize)| {
        let out = JobRow::new("Measuring…", RowLook::Running)
            .name("libSceTinyCaller")
            .button(
                "Cancel",
                ButtonKind::Secondary,
                Some("Cancel measuring libSceTinyCaller"),
            )
            .show(ui);
        if out.button {
            n.0 += 1;
        }
        let out = JobRow::new("Out of date.", RowLook::Warning)
            .title("The measurements come from an older orbatlas")
            .link("show the two build digests")
            .card()
            .show(ui);
        if out.link {
            n.1 += 1;
        }
    });
    // Found by the name its words are short of.
    h.get_by_role_and_label(Role::Button, "Cancel measuring libSceTinyCaller")
        .click();
    h.run_steps(2);
    assert_eq!(h.state().0, 1);
    h.get_by_role_and_label(Role::Button, "show the two build digests")
        .click();
    h.run_steps(2);
    assert_eq!(h.state().1, 1);
    // Control: the short words alone find no button.
    assert!(h.query_by_role_and_label(Role::Button, "Cancel").is_none());
}

#[test]
fn a_table_returns_the_row_whose_button_was_pressed() {
    let mut h = harness((900.0, 300.0), None, |ui, picked: &mut Option<usize>| {
        let rows = [
            CountRow {
                name: "libSceTiny",
                counts: [68, 0, 1, 61, 6],
                button: Some(("Open", ButtonKind::Secondary, "Open libSceTiny".into())),
                dim: false,
            },
            CountRow {
                name: "libSceTinyCaller",
                counts: [3, 0, 0, 3, 0],
                button: Some((
                    "Open",
                    ButtonKind::Secondary,
                    "Open libSceTinyCaller".into(),
                )),
                dim: false,
            },
        ];
        let heads = [
            "library",
            "functions",
            "ready",
            "your move",
            "later",
            "not yours",
        ];
        if let Some(i) = TallyTable::new(heads, &rows).show(ui) {
            *picked = Some(i);
        }
    });
    assert!(has(&h, "61") && has(&h, "not yours"));
    h.get_by_role_and_label(Role::Button, "Open libSceTinyCaller")
        .click();
    h.run_steps(2);
    assert_eq!(h.state(), &Some(1));
    // Control: the first row's is the first.
    h.get_by_role_and_label(Role::Button, "Open libSceTiny")
        .click();
    h.run_steps(2);
    assert_eq!(h.state(), &Some(0));
}

#[test]
fn a_card_returns_its_button_and_its_link_and_lays_its_parts_out() {
    let mut h = harness(
        (420.0, 600.0),
        (false, None),
        |ui, s: &mut (bool, Option<usize>)| {
            let out = InfoCard::new(CardLook::Bad)
                .head("Why it fails", Ink::RedSoft)
                .title("libSceTiny has no sceTinyNoSuchFunction", false)
                .part(CardPart::Pairs(vec![("the header says", "int32_t f();")]))
                .part(CardPart::Numbered(
                    "One of three:",
                    vec!["Correct it.", "Move it."],
                ))
                .part(CardPart::Link("show the checker's own message"))
                .primary(
                    "Copy the summary",
                    ButtonKind::Primary,
                    Some("to paste into the pull request"),
                )
                .show(ui);
            if out.primary {
                s.0 = true;
            }
            if out.link.is_some() {
                s.1 = out.link;
            }
        },
    );
    assert!(has(&h, "int32_t f();") && has(&h, "Move it.") && has(&h, "2"));
    // Control: nothing pressed yet.
    assert_eq!(h.state(), &(false, None));
    h.get_by_role_and_label(Role::Button, "show the checker's own message")
        .click();
    h.run_steps(2);
    assert_eq!(h.state().1, Some(0));
    h.get_by_role_and_label(Role::Button, "Copy the summary")
        .click();
    h.run_steps(2);
    assert!(h.state().0);
    // The note beside its button goes under it where the card is narrow: nothing is drawn past
    // the card's right.
    let card = h.get_by_label("to paste into the pull request").rect();
    assert!(card.right() <= 420.0, "{card:?}");
}

#[test]
fn a_list_returns_the_item_clicked() {
    let mut h = harness(
        (320.0, 400.0),
        None,
        |ui, picked: &mut Option<(usize, usize)>| {
            let sections = vec![
                ListSection {
                    title: "Structures",
                    count: Some(1),
                    note: None,
                    items: vec![ListItem {
                        title: "TinyObject",
                        note: "complete · 2 regions are filler".into(),
                        ink: Ink::Green,
                        aside: None,
                        selected: false,
                        label: "declaration TinyObject".into(),
                    }],
                    more: None,
                },
                ListSection {
                    title: "Functions",
                    count: Some(2),
                    note: None,
                    items: vec![ListItem {
                        title: "sceTinyTakesMode",
                        note: "partial · argument list left out".into(),
                        ink: Ink::Amber,
                        aside: Some("libSceTiny"),
                        selected: true,
                        label: "declaration sceTinyTakesMode".into(),
                    }],
                    more: Some("and 1 more declaration".into()),
                },
            ];
            if let Some(p) = ItemList::new(&sections).show(ui) {
                *picked = Some(p);
            }
        },
    );
    assert!(has(&h, "and 1 more declaration"));
    h.get_by_label("declaration sceTinyTakesMode").click();
    h.run_steps(2);
    assert_eq!(h.state(), &Some((1, 0)));
    // Control: the other section's item is its own.
    h.get_by_label("declaration TinyObject").click();
    h.run_steps(2);
    assert_eq!(h.state(), &Some((0, 0)));
}

/// Two items of one title and one label (a library's names/ and annotations/ both new, each with
/// `schema`) are two controls, never one id drawn twice; a title too long for the row beside what
/// is on the right is elided and what is on the right goes under it, never over it. The
/// controls: a clash drawn on purpose is found, and a short title keeps its library on its line.
#[test]
fn items_of_one_label_are_two_controls_and_a_long_title_never_overlaps_its_library() {
    const LONG: &str = "TinyCallerStateKeptAcrossEverySecondCall";
    let mut h = harness(
        (300.0, 500.0),
        None,
        |ui, picked: &mut Option<(usize, usize)>| {
            let item = |title, aside, label: &str| ListItem {
                title,
                note: "entry added".into(),
                ink: Ink::Soft,
                aside: Some(aside),
                selected: false,
                label: label.into(),
            };
            let sections = vec![ListSection {
                title: "What it changes",
                count: Some(4),
                note: None,
                items: vec![
                    item(LONG, "libSceTinyCaller", "structure long"),
                    item("schema", "libSceTiny", "entry schema (added)"),
                    item("schema", "libSceTiny", "entry schema (added)"),
                    item("g_x", "libSceTinyOther", "global g_x"),
                ],
                more: None,
            }];
            if let Some(p) = ItemList::new(&sections).show(ui) {
                *picked = Some(p);
            }
        },
    );
    assert_eq!(clash::id_clashes(&h), Vec::<String>::new());
    let twins: Vec<_> = h.query_all_by_label("entry schema (added)").collect();
    assert_eq!(twins.len(), 2, "two items, two controls");
    twins[1].click();
    h.run_steps(2);
    assert_eq!(h.state(), &Some((0, 2)));
    let rect = |h: &Harness<'_, Option<(usize, usize)>>, label: &str| {
        h.query_by_role_and_label(Role::Label, label)
            .unwrap_or_else(|| panic!("no text {label:?}"))
            .rect()
    };
    let (long, library) = (rect(&h, LONG), rect(&h, "libSceTinyCaller"));
    assert!(!long.intersects(library), "{long:?} over {library:?}");
    assert!(
        long.right() <= 300.0,
        "the title runs out of the row: {long:?}"
    );
    assert!(
        library.top() >= long.bottom(),
        "the library is under the title"
    );
    // Control: a short title keeps its library on its line, on the right.
    let (short, other) = (rect(&h, "g_x"), rect(&h, "libSceTinyOther"));
    assert!(other.top() < short.bottom() && other.left() > short.right());
    // Control: a clash drawn on purpose is found.
    let h = harness((300.0, 200.0), (), |ui, _| {
        let id = egui::Id::new("twice");
        let at = |y: f32| egui::Rect::from_min_size(egui::pos2(10.0, y), egui::vec2(50.0, 20.0));
        ui.interact(at(10.0), id, egui::Sense::click());
        ui.interact(at(80.0), id, egui::Sense::click());
    });
    assert!(
        !clash::id_clashes(&h).is_empty(),
        "a clash drawn is not found"
    );
}

#[test]
fn a_file_returns_the_line_clicked_and_draws_only_the_rows_in_view() {
    let mut h = harness((600.0, 300.0), None, |ui, picked: &mut Option<usize>| {
        let texts: Vec<String> = (0..500).map(|k| format!("line {k}")).collect();
        let lines: Vec<FileLine> = texts
            .iter()
            .enumerate()
            .map(|(k, t)| FileLine {
                text: Cow::Borrowed(t.as_str()),
                ink: Ink::Fg,
                folded: false,
                tag: (k == 2).then_some(("partial", Ink::Amber)),
                selected: k == 2,
            })
            .collect();
        if let Some(k) = FileView::new("libX.h", &lines).show(ui) {
            *picked = Some(k);
        }
    });
    let tag = h.get_by_label("line 2").value();
    assert_eq!(tag.as_deref(), Some("partial"), "the tag of line 2");
    assert_eq!(h.get_by_label("line 3").value(), None);
    h.get_by_label("line 3").click();
    h.run_steps(2);
    assert_eq!(h.state(), &Some(3));
    // Control: a line far below the view is not drawn.
    assert!(!has(&h, "line 400"));
}

#[test]
fn the_checks_say_pass_or_fail_by_mark_and_words() {
    let h = harness((420.0, 300.0), (), |ui, _| {
        let rows = [
            CheckRow {
                pass: true,
                label: "Files",
                note: "1 file changed, a plain data file".into(),
            },
            CheckRow {
                pass: false,
                label: "Conflicts",
                note: "1 new: a function the measurements do not have".into(),
            },
        ];
        CheckList::new("Checks", &rows).show(ui);
    });
    assert!(has(&h, "✓ Files: 1 file changed, a plain data file"));
    assert!(has(
        &h,
        "✗ Conflicts: 1 new: a function the measurements do not have"
    ));
    assert!(has(&h, "1 of 2 pass"));
    // Control: a failing check is not said to pass.
    assert!(!has(
        &h,
        "✓ Conflicts: 1 new: a function the measurements do not have"
    ));
}
