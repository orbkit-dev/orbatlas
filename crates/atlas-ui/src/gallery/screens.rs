//! ATL-55.10's sections of the gallery: the blocks of Project, Header and Review (boards
//! `Project`, `ProjectDialogs`, `Header`, `Review`): a long job's row in each of its states, the
//! tables of sets and libraries, the card that says where something stands, the list of what a
//! file or a pull request holds, a generated file whole, the checks, and the project's dialogs,
//! from hand-written view models of libSceTiny, the synthetic library of atlas-testkit's tiny.c.

use std::borrow::Cow;

use egui::{Id, Ui};

use super::caption;
use crate::atoms::{ButtonKind, Field};
use crate::blocks::{
    dialog_card, CardLook, CardPart, CheckList, CheckRow, CountRow, DialogCard, FileLine, FileView,
    InfoCard, ItemList, JobRow, ListItem, ListSection, RowLook, TallyTable,
};
use crate::theme::Ink;

/// `n` columns side by side, each drawn by `each`; what the person did in any of them.
fn columns(
    ui: &mut Ui,
    n: usize,
    mut each: impl FnMut(&mut Ui, usize) -> Option<String>,
) -> Option<String> {
    let col = (ui.available_width() - (n as f32 - 1.0) * 24.0) / n as f32;
    let mut did = None;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 24.0;
        for k in 0..n {
            ui.vertical(|ui| {
                ui.set_width(col);
                if let Some(d) = each(ui, k) {
                    did = Some(d);
                }
            });
        }
    });
    did
}

/// Boards `Project` and `ProjectDialogs`: a long job in its row, before, while and after it
/// runs, and the measurements' card in the same states.
pub fn job_rows(ui: &mut Ui) -> Option<String> {
    let mut did = None;
    ui.spacing_mut().item_spacing.y = 2.0;
    caption(
        ui,
        "a library of the store: not measured, measuring, measured, not measured",
    );
    let rows: [(&str, RowLook, &str, ButtonKind, Option<&str>); 4] = [
        (
            "In the store, not measured yet. Nothing can be named until it is.",
            RowLook::Idle,
            "Measure",
            ButtonKind::Proposal,
            None,
        ),
        (
            "Measuring… its functions appear here when it finishes.",
            RowLook::Running,
            "Cancel",
            ButtonKind::Secondary,
            Some("2 of 3 files made"),
        ),
        (
            "Measured just now. Ready to open.",
            RowLook::Done,
            "Open",
            ButtonKind::Secondary,
            None,
        ),
        (
            "Not measured: Cancelled: nothing changed. Nothing changed.",
            RowLook::Failed,
            "Measure",
            ButtonKind::Proposal,
            None,
        ),
    ];
    for (text, look, button, kind, under) in rows {
        if JobRow::new(text, look)
            .name("libSceTinyCaller")
            .under(under)
            .button(button, kind, None)
            .show(ui)
            .button
        {
            did = Some(format!("pressed {button}"));
        }
    }
    JobRow::new(
        "Read only: nothing is named or measured here.",
        RowLook::ReadOnly,
    )
    .name("libSceTinyOuter")
    .show(ui);
    ui.add_space(12.0);
    caption(ui, "a dump being added, and added");
    JobRow::new("", RowLook::Running)
        .title("Adding PS4 9.00")
        .under(Some("3 of 4 files copied"))
        .button("Cancel", ButtonKind::Secondary, None)
        .show(ui);
    JobRow::new(
        "PS4 9.00 is in the store. Nothing is measured yet: measure a library when you want to compare it.",
        RowLook::Done,
    )
    .show(ui);
    ui.add_space(12.0);
    caption(
        ui,
        "the measurements' card: from an older orbatlas, regenerating, current",
    );
    ui.spacing_mut().item_spacing.y = 8.0;
    let out = JobRow::new(
        "Your names and sources are not affected. A measured fact may be out of date until you regenerate.",
        RowLook::Warning,
    )
    .title("The measurements come from an older orbatlas")
    .link("show the two build digests")
    .card()
    .button("Regenerate measurements", ButtonKind::Caution, None)
    .show(ui);
    if out.button {
        did = Some("pressed Regenerate measurements".into());
    }
    if out.link {
        did = Some("asked for the two build digests".into());
    }
    JobRow::new(
        "You can keep working. Functions refresh one library at a time.",
        RowLook::Running,
    )
    .title("Regenerating measurements…")
    .under(Some("2 of 6 files made"))
    .card()
    .button("Cancel", ButtonKind::Secondary, None)
    .show(ui);
    JobRow::new(
        "Measurements are current. Nothing you entered was changed.",
        RowLook::Done,
    )
    .card()
    .show(ui);
    did
}

/// Board `Project`: the sets and the libraries counted, one row still being counted.
pub fn tally_tables(ui: &mut Ui) -> Option<String> {
    let mut did = None;
    caption(ui, "the sets");
    let sets = [CountRow {
        name: "tiny",
        counts: [2, 0, 0, 2, 1],
        button: Some(("Work on it", ButtonKind::Proposal, "Work on tiny".into())),
        dim: false,
    }];
    if TallyTable::new(
        [
            "set",
            "functions",
            "ready",
            "your move",
            "later",
            "libraries",
        ],
        &sets,
    )
    .show(ui)
    .is_some()
    {
        did = Some("worked on tiny".into());
    }
    caption(ui, "the libraries, the last still being counted (dimmed)");
    let libraries = [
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
            dim: true,
        },
    ];
    if let Some(i) = TallyTable::new(
        [
            "library",
            "functions",
            "ready",
            "your move",
            "later",
            "not yours",
        ],
        &libraries,
    )
    .show(ui)
    {
        did = Some(format!("opened {}", libraries[i].name));
    }
    did
}

/// Boards `Project`, `Header`, `Review`: where something stands and the one thing to do.
pub fn info_cards(ui: &mut Ui) -> Option<String> {
    let mut did = None;
    caption(ui, "Pick up where you left off: the button beside");
    if InfoCard::new(CardLook::Next)
        .head("Pick up where you left off", Ink::Teal)
        .title("sceTinyTakesPath", true)
        .part(CardPart::Text(
            "libSceTiny · set tiny · left: description, see also",
            Ink::Soft,
        ))
        .primary("Continue", ButtonKind::Primary, Some("Enter"))
        .beside()
        .show(ui)
        .primary
    {
        did = Some("continued".into());
    }
    columns(ui, 3, |ui, k| {
        match k {
            0 => {
                caption(ui, "a declaration that says less than entered");
                let out = InfoCard::new(CardLook::Partial)
                    .head("This declaration", Ink::Teal)
                    .state("partial", Ink::Amber)
                    .title("sceTinyTakesMode", false)
                    .part(CardPart::Pairs(vec![
                        ("the header says", "int32_t sceTinyTakesMode();"),
                        ("you entered", "int32_t sceTinyTakesMode(int32_t mode);"),
                    ]))
                    .part(CardPart::Text(
                        "The header says less than you entered.",
                        Ink::Amber,
                    ))
                    .part(CardPart::Text(
                        "The argument list is left out until the argument count is settled.",
                        Ink::Soft,
                    ))
                    .primary(
                        "Go to its next step: argument count",
                        ButtonKind::Primary,
                        Some("Enter"),
                    )
                    .show(ui);
                out.primary.then(|| "went to its next step".to_string())
            }
            1 => {
                caption(ui, "a verdict: accept, and nothing to fix");
                let out = InfoCard::new(CardLook::Good)
                    .head("Verdict", Ink::Green)
                    .state("5 of 5 pass", Ink::Muted)
                    .title("Accept", true)
                    .part(CardPart::Text(
                        "Argument 1 renamed. Every check passes, and nothing else moves.",
                        Ink::Fg,
                    ))
                    .primary(
                        "Copy the summary",
                        ButtonKind::Primary,
                        Some("to paste into the pull request"),
                    )
                    .show(ui);
                InfoCard::new(CardLook::Plain)
                    .title("Nothing for you to fix", false)
                    .part(CardPart::Text(
                        "It keeps its source (code read at libSceTiny.sprx 0x0), so the claim is as well backed after the change as before it.",
                        Ink::Soft,
                    ))
                    .show(ui);
                out.primary.then(|| "copied the summary".to_string())
            }
            _ => {
                caption(ui, "why it fails, its ways to fix, the checker's own words a click away");
                let out = InfoCard::new(CardLook::Bad)
                    .head("Why it fails", Ink::RedSoft)
                    .title("libSceTiny has no sceTinyNoSuchFunction", false)
                    .part(CardPart::Text(
                        "The name hashes to the NID RJ49XndouCY, and nothing measured in this library has that NID.",
                        Ink::Fg,
                    ))
                    .part(CardPart::Numbered(
                        "One of three things is true, and each has its own fix:",
                        vec![
                            "The name is misspelled. Correct it.",
                            "The function belongs to another library. Move the entry there.",
                            "It exists but was never measured.",
                        ],
                    ))
                    .part(CardPart::Link("show the checker's own message"))
                    .show(ui);
                out.link.map(|_| "asked for the checker's own message".to_string())
            }
        }
    })
    .or(did)
}

/// Boards `Header` and `Review`: what a file declares, and what a pull request changes.
pub fn item_lists(ui: &mut Ui) -> Option<String> {
    columns(ui, 2, |ui, k| {
        let sections = if k == 0 {
            caption(ui, "a header's declarations, one selected");
            vec![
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
                    count: Some(4),
                    note: None,
                    items: vec![
                        ListItem {
                            title: "sceTinyTakesPath",
                            note: "complete · not marked ready".into(),
                            ink: Ink::Green,
                            aside: None,
                            selected: false,
                            label: "declaration sceTinyTakesPath".into(),
                        },
                        ListItem {
                            title: "sceTinyTakesMode",
                            note: "partial · argument list left out".into(),
                            ink: Ink::Amber,
                            aside: None,
                            selected: true,
                            label: "declaration sceTinyTakesMode".into(),
                        },
                    ],
                    more: Some("and 2 more declarations".into()),
                },
            ]
        } else {
            caption(ui, "a pull request and what it changes");
            vec![
                ListSection {
                    title: "Pull request",
                    count: None,
                    note: None,
                    items: vec![ListItem {
                        title: "pr/contradiction",
                        note: "reject · 2 checks fail".into(),
                        ink: Ink::RedSoft,
                        aside: None,
                        selected: true,
                        label: "pull request pr/contradiction".into(),
                    }],
                    more: None,
                },
                ListSection {
                    title: "What it changes",
                    count: Some(1),
                    note: Some("base f18f779fbe90 → head 97a36feaf341".into()),
                    items: vec![ListItem {
                        title: "sceTinyNoSuchFunction",
                        note: "names · added · not in the measurements".into(),
                        ink: Ink::RedSoft,
                        aside: Some("libSceTiny"),
                        selected: true,
                        label: "function sceTinyNoSuchFunction (added) in names/libSceTiny.yaml"
                            .into(),
                    }],
                    more: None,
                },
            ]
        };
        ItemList::new(&sections)
            .show(ui)
            .map(|(s, i)| format!("picked {}", sections[s].items[i].title))
    })
}

/// Board `Header`: the file whole, folded where the generator repeats itself, the declaration
/// selected marked and tagged.
pub fn file_view(ui: &mut Ui) -> Option<String> {
    let line = |text: &'static str, ink: Ink, selected: bool| FileLine {
        text: Cow::Borrowed(text),
        ink,
        folded: false,
        tag: None,
        selected,
    };
    let folded = |text: &'static str, selected: bool| FileLine {
        text: Cow::Borrowed(text),
        ink: Ink::Muted,
        folded: true,
        tag: None,
        selected,
    };
    let mut lines = vec![
        line(
            "/* include/orbis/libSceTiny.h -- generated by orbatlas. */",
            Ink::Soft,
            false,
        ),
        folded(
            "9 more comment lines folded, all of them in the file",
            false,
        ),
        line("#ifndef ORBIS_LIBSCETINY_H", Ink::Fg, false),
        line("struct TinyObject {", Ink::Bright, false),
        line("\tuint8_t unmeasured0[4];  /* +0x00 */", Ink::Bright, false),
        line("\tint32_t mode;  /* +0x04 */", Ink::Bright, false),
        line("};", Ink::Bright, false),
        folded(
            "4 _Static_asserts folded, 16 lines, all of them in the file",
            false,
        ),
        line(
            "int32_t sceTinyTakesPath(const char *path);",
            Ink::Bright,
            false,
        ),
        line("int32_t sceTinyTakesMode();", Ink::Bright, true),
        folded(
            "its C++ spelling folded, 4 lines, all of them in the file",
            true,
        ),
        line("#endif", Ink::Fg, false),
    ];
    lines[3].tag = Some(("complete", Ink::Green));
    lines[8].tag = Some(("complete", Ink::Green));
    lines[9].tag = Some(("partial", Ink::Amber));
    caption(ui, "libSceTiny.h, sceTinyTakesMode selected");
    let clicked = ui
        .allocate_ui(egui::vec2(ui.available_width(), 270.0), |ui| {
            FileView::new("libSceTiny.h", &lines).show(ui)
        })
        .inner;
    clicked.map(|k| format!("clicked line {}", k + 1))
}

/// Board `Review`: the checks, two failing.
pub fn check_list(ui: &mut Ui) -> Option<String> {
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
        CheckRow {
            pass: false,
            label: "Generated result",
            note: "the generator refuses libSceTiny: 6 files gone".into(),
        },
        CheckRow {
            pass: true,
            label: "Measurements",
            note: "measured/ is not changed".into(),
        },
        CheckRow {
            pass: true,
            label: "Console runs",
            note: "none added or changed".into(),
        },
    ];
    CheckList::new("Checks", &rows)
        .show(ui)
        .map(|i| format!("clicked {}", rows[i].label))
}

/// Board `ProjectDialogs`: a new project's store and firmware, and another store checked.
pub fn dialog_cards(ui: &mut Ui) -> Option<String> {
    columns(ui, 2, |ui, k| {
        if k == 0 {
            DialogCard::new("Open another project, or start one", "Start a new one").show(
                ui,
                |ui| {
                    Field::new(Id::new("gallery-new-dir"), "folder", "fresh")
                        .label_width(84.0)
                        .show(ui);
                    Field::new(Id::new("gallery-new-store"), "store", "../store")
                        .label_width(84.0)
                        .show(ui);
                    let picked =
                        dialog_card::choices(ui, "firmware", 84.0, &["PS4 11.00", "PS4 9.00"], Some(0));
                    caption(
                        ui,
                        "The firmware you pick is the one your names are for. It cannot be changed later, only compared.",
                    );
                    picked.map(|p| format!("picked firmware {p}"))
                },
            )
        } else {
            DialogCard::new(
                "Point at another store: checked before anything changes",
                "Where the console's files are",
            )
            .note("The project keeps its old store until a new one passes this check.")
            .show(ui, |ui| {
                Field::new(Id::new("gallery-store"), "store", "~/other-store")
                    .label_width(84.0)
                    .current(true)
                    .show(ui);
                dialog_card::found(
                    ui,
                    "Found in that folder",
                    &[
                        ("✓ PS4 firmware 9.00".into(), Ink::GreenSoft),
                        (
                            "✗ PS4 firmware 11.00, the one this project is for".into(),
                            Ink::RedSoft,
                        ),
                    ],
                );
                None
            })
        }
    })
}
