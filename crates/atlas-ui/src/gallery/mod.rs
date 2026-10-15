//! The gallery (docs/ui/redesign.md 5.6, ATL-55.2): every atom and block in every state, drawn from
//! hand-written view models with no project, no atlas-fake and no backend. It is where a block is
//! built before it is wired to the domain, and each section is a snapshot test
//! (tests/gallery.rs). `cargo run -p atlas-ui --example gallery` opens it in a window.
//!
//! The sample content is libSceTiny's, the synthetic library of atlas-testkit's tiny.c: no code of
//! anybody's.

use egui::{Id, RichText, ScrollArea, Ui};

use crate::atoms::{
    Badge, Button, ButtonKind, DiffLine, Field, FieldAction, HintRow, KeyHint, Mark, Refusal, Tag,
};
use crate::blocks::{
    Confirmation, ConfirmationTone, Queue, QueueAction, QueueColumn, QueueGroup, QueueRow,
    QueueScope, Refused, RowTone, Shell, ShellAction,
};
use crate::theme::{Destination, Line, Look, SourceKind, Tokens, Tone};

/// One section of the gallery: an atom in each of its states.
pub struct Section {
    /// Its name: the snapshot's file name, and its heading.
    pub name: &'static str,
    /// The width it is drawn at; its snapshot is as tall as it is.
    pub width: f32,
    /// Draws it; what the person did, in words, where they did something.
    pub draw: fn(&mut Ui) -> Option<String>,
}

/// Every section, in the order of docs/ui/redesign.md 5.2's atoms.
pub const SECTIONS: &[Section] = &[
    Section {
        name: "tag",
        width: 560.0,
        draw: tags,
    },
    Section {
        name: "badge",
        width: 560.0,
        draw: badges,
    },
    Section {
        name: "key-hint",
        width: 560.0,
        draw: key_hints,
    },
    Section {
        name: "diff-line",
        width: 560.0,
        draw: diff_lines,
    },
    Section {
        name: "button",
        width: 560.0,
        draw: buttons,
    },
    Section {
        name: "field",
        width: 560.0,
        draw: fields,
    },
    // ATL-55.3: the first blocks.
    Section {
        name: "confirmation",
        width: 560.0,
        draw: confirmations,
    },
    Section {
        name: "refused",
        width: 560.0,
        draw: refusals,
    },
    // ATL-55.4: the step card in each state of its boards, the step list and the result.
    Section {
        name: "step-card",
        width: 600.0,
        draw: steps::proposed,
    },
    Section {
        name: "step-card-no-proposal",
        width: 600.0,
        draw: steps::no_proposal,
    },
    Section {
        name: "step-card-disagree",
        width: 600.0,
        draw: steps::disagree,
    },
    Section {
        name: "step-card-skipped",
        width: 600.0,
        draw: steps::skipped,
    },
    Section {
        name: "step-card-no-measurement",
        width: 600.0,
        draw: steps::no_measurement,
    },
    Section {
        name: "step-card-refused",
        width: 600.0,
        draw: steps::refused,
    },
    Section {
        name: "step-card-unnamed",
        width: 600.0,
        draw: steps::unnamed,
    },
    Section {
        name: "step-list",
        width: 600.0,
        draw: steps::list,
    },
    Section {
        name: "result-panel",
        width: 600.0,
        draw: steps::result,
    },
    // ATL-55.5: the shell, its queue folded to its rail and open.
    Section {
        name: "shell",
        width: 1400.0,
        draw: shell,
    },
    // ATL-55.6: the queue, a library's and a set's, with a conflict, and a search that finds
    // nothing.
    Section {
        name: "queue",
        width: 1000.0,
        draw: queue,
    },
    // ATL-55.7: the code view, its menus, cards and panels.
    Section {
        name: "code-view",
        width: 560.0,
        draw: code::code,
    },
    Section {
        name: "code-panel",
        width: 600.0,
        draw: code::code_panel,
    },
    Section {
        name: "token-menu",
        width: 1300.0,
        draw: code::menus,
    },
    Section {
        name: "hover-card",
        width: 1300.0,
        draw: code::hover_cards,
    },
    Section {
        name: "edit-panel-local",
        width: 1150.0,
        draw: code::local,
    },
    Section {
        name: "edit-panel-global",
        width: 1300.0,
        draw: code::global,
    },
    Section {
        name: "edit-panel-split",
        width: 1150.0,
        draw: code::split,
    },
    // ATL-55.8: the manual page as the material, and FreeBSD's page on demand.
    Section {
        name: "manual-page",
        width: 520.0,
        draw: manual::description,
    },
    Section {
        name: "manual-page-errors",
        width: 520.0,
        draw: manual::errors,
    },
    Section {
        name: "freebsd-page",
        width: 900.0,
        draw: manual::freebsd,
    },
    // ATL-55.9: Structures, Constants and Module state.
    Section {
        name: "byte-map",
        width: 900.0,
        draw: state::byte_map,
    },
    Section {
        name: "field-table",
        width: 1150.0,
        draw: state::field_table,
    },
    Section {
        name: "evidence-column",
        width: 700.0,
        draw: state::evidence,
    },
    Section {
        name: "choice-cards",
        width: 900.0,
        draw: state::choice_cards,
    },
    Section {
        name: "edit-panel-family",
        width: 800.0,
        draw: state::family,
    },
    // ATL-55.10: Project, Header and Review.
    Section {
        name: "job-row",
        width: 900.0,
        draw: screens::job_rows,
    },
    Section {
        name: "tally-table",
        width: 900.0,
        draw: screens::tally_tables,
    },
    Section {
        name: "info-card",
        width: 1150.0,
        draw: screens::info_cards,
    },
    Section {
        name: "item-list",
        width: 640.0,
        draw: screens::item_lists,
    },
    Section {
        name: "file-view",
        width: 700.0,
        draw: screens::file_view,
    },
    Section {
        name: "check-list",
        width: 420.0,
        draw: screens::check_list,
    },
    Section {
        name: "dialog-card",
        width: 900.0,
        draw: screens::dialog_cards,
    },
    // ATL-55.11: the palette and the shortcut sheet, saving, the empty and broken states, another
    // firmware.
    Section {
        name: "palette",
        width: 1000.0,
        draw: shell::palette,
    },
    Section {
        name: "shortcut-sheet",
        width: 560.0,
        draw: shell::shortcut_sheet,
    },
    Section {
        name: "saving",
        width: 1500.0,
        draw: shell::saving,
    },
    Section {
        name: "states",
        width: 1500.0,
        draw: shell::states,
    },
    Section {
        name: "firmware",
        width: 1300.0,
        draw: shell::firmware,
    },
    // ATL-55.14: the source panel, "How do you know?".
    Section {
        name: "source-panel",
        width: 900.0,
        draw: source::source_panel,
    },
];

mod code;
mod manual;
mod screens;
mod shell;
mod source;
mod state;
mod steps;

/// A section on the page: its heading, then the atom's states.
pub fn section(ui: &mut Ui, s: &Section) -> Option<String> {
    let t = Tokens::of(ui.ctx());
    egui::Frame::new()
        .fill(t.colour.bg)
        .inner_margin(egui::Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = egui::vec2(t.space.gap, t.space.gap);
            ui.label(
                RichText::new(s.name)
                    .font(t.bold(t.text.body))
                    .color(t.colour.bright),
            );
            (s.draw)(ui)
        })
        .inner
}

/// A section at its width, as tall as it is.
pub fn sized(ui: &mut Ui, s: &Section) -> Option<String> {
    ui.allocate_ui(egui::vec2(s.width, f32::INFINITY), |ui| {
        ui.set_width(s.width);
        section(ui, s)
    })
    .inner
}

/// The tokens installed in `ctx`, and the page under every panel drawn in their background.
pub fn prepare(ctx: &egui::Context) {
    let t = Tokens::default();
    let mut style = (*ctx.global_style()).clone();
    style.visuals.panel_fill = t.colour.bg;
    ctx.set_global_style(style);
    t.install(ctx);
}

/// The whole gallery, with the last thing the person did in it.
pub fn show(ui: &mut Ui) {
    let t = Tokens::of(ui.ctx());
    let last = Id::new("atlas-ui.gallery.last");
    egui::Frame::new().fill(t.colour.bg).show(ui, |ui| {
        ui.set_min_size(ui.available_size());
        let said: Option<String> = ui.ctx().data(|d| d.get_temp(last));
        ui.label(
            RichText::new(said.unwrap_or_else(|| "Nothing done yet.".into()))
                .font(t.font(t.text.small))
                .color(t.colour.muted),
        );
        ScrollArea::vertical().show(ui, |ui| {
            for s in SECTIONS {
                if let Some(did) = sized(ui, s) {
                    ui.ctx().data_mut(|d| d.insert_temp(last, did));
                }
                ui.separator();
            }
        });
    });
}

/// The gallery in a window of its own.
pub fn run() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([620.0, 900.0])
            .with_title("orbatlas gallery"),
        ..Default::default()
    };
    eframe::run_native(
        "orbatlas gallery",
        options,
        Box::new(|cc| {
            prepare(&cc.egui_ctx);
            Ok(Box::new(Window))
        }),
    )
}

struct Window;

impl eframe::App for Window {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        show(ui);
    }
}

/// A state's caption, under or beside it.
pub(crate) fn caption(ui: &mut Ui, text: &str) {
    let t = Tokens::of(ui.ctx());
    ui.label(
        RichText::new(text)
            .font(t.font(t.text.small))
            .color(t.colour.muted),
    );
}

fn tags(ui: &mut Ui) -> Option<String> {
    caption(ui, "the three source kinds, in a border and bare");
    ui.horizontal(|ui| {
        for k in SourceKind::ALL {
            ui.add(Tag::source(k));
        }
        ui.add_space(16.0);
        for k in SourceKind::ALL {
            ui.add(Tag::source(k).bare());
        }
    });
    caption(ui, "every tone, solid and dashed");
    ui.horizontal(|ui| {
        for (word, tone) in TONES {
            ui.add(Tag::new(word, tone));
        }
    });
    ui.horizontal(|ui| {
        for (word, tone) in TONES {
            ui.add(Tag::new(word, tone).look(Look {
                tone,
                line: Line::Dashed,
            }));
        }
    });
    None
}

const TONES: [(&str, Tone); 7] = [
    ("neutral", Tone::Neutral),
    ("bright", Tone::Bright),
    ("teal", Tone::Teal),
    ("green", Tone::Green),
    ("amber", Tone::Amber),
    ("red", Tone::Red),
    ("blue", Tone::Blue),
];

fn badges(ui: &mut Ui) -> Option<String> {
    caption(ui, "where a name goes");
    ui.horizontal(|ui| {
        for d in Destination::ALL {
            ui.add(Badge::new(d));
        }
    });
    ui.horizontal(|ui| {
        ui.add(Badge::new(Destination::Header).words("a name here goes to the header"));
        ui.add(Badge::new(Destination::Reading).words("a name here is for reading only"));
    });
    None
}

fn key_hints(ui: &mut Ui) -> Option<String> {
    let t = Tokens::of(ui.ctx());
    let mut did = None;
    caption(ui, "a key beside an action, and in the shortcut sheet");
    ui.horizontal(|ui| {
        ui.add(Button::new("Use const char *path", ButtonKind::Primary).small());
        ui.add(KeyHint::new("Enter"));
        ui.add_space(24.0);
        ui.add(KeyHint::new("Ctrl+K").strong());
        caption(ui, "find or do anything");
    });
    caption(
        ui,
        "the rows of a menu: a key, a note, the current row, one not to be chosen",
    );
    egui::Frame::new()
        .fill(t.colour.menu)
        .stroke(egui::Stroke::new(1.0, t.colour.line_strong))
        .corner_radius(f32::from(t.radius.card))
        .inner_margin(egui::Margin::symmetric(0, 6))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let rows = [
                (
                    "Follow it",
                    HintRow::new("Follow it").hint("Enter").current(true),
                ),
                ("Name…", HintRow::new("Name…").hint("F2")),
                (
                    "Show every call to it",
                    HintRow::new("Show every call to it").hint("in this function"),
                ),
                (
                    "Take the name away",
                    HintRow::new("Take the name away").disabled("it has none"),
                ),
            ];
            for (title, row) in rows {
                if ui.add(row).clicked() {
                    did = Some(format!("chose {title}"));
                }
            }
        });
    did
}

fn diff_lines(ui: &mut Ui) -> Option<String> {
    let t = Tokens::of(ui.ctx());
    caption(
        ui,
        "a result: plain, changed by the last step, to change, folded",
    );
    egui::Frame::new()
        .fill(t.colour.sunken)
        .stroke(egui::Stroke::new(1.0, t.colour.line))
        .corner_radius(f32::from(t.radius.frame))
        .inner_margin(egui::Margin::symmetric(0, 6))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add(DiffLine::new(Mark::Plain, "/* libSceTiny.h */"));
            ui.add(DiffLine::new(
                Mark::Changed,
                "int sceTinyTakesPath(const char *path);",
            ));
            ui.add(DiffLine::new(Mark::WillChange, "int sceTinyTakesMode();"));
            ui.add(DiffLine::new(
                Mark::Folded,
                "3 more declarations folded, all of them in the file",
            ));
        });
    caption(ui, "a difference: its hunk, context, removed, added");
    egui::Frame::new()
        .fill(t.colour.sunken)
        .stroke(egui::Stroke::new(1.0, t.colour.line))
        .corner_radius(f32::from(t.radius.frame))
        .inner_margin(egui::Margin::symmetric(0, 6))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add(DiffLine::new(Mark::Hunk, "@@ libSceTiny.h @@"));
            ui.add(DiffLine::new(
                Mark::Context,
                "int sceTinyTakesPath(const char *path);",
            ));
            ui.add(DiffLine::new(Mark::Removed, "int sceTinyTakesMode();"));
            ui.add(DiffLine::new(
                Mark::Added,
                "int sceTinyTakesMode(int mode);",
            ));
        });
    None
}

fn buttons(ui: &mut Ui) -> Option<String> {
    let mut did = None;
    caption(
        ui,
        "primary, secondary, a proposed fix; each enabled, then not",
    );
    for enabled in [true, false] {
        ui.horizontal(|ui| {
            for (label, kind) in [
                ("Use 2: int fd, int mode", ButtonKind::Primary),
                ("Undo my edit", ButtonKind::Secondary),
                ("Use uint64_t", ButtonKind::Proposal),
            ] {
                if ui.add(Button::new(label, kind).enabled(enabled)).clicked() {
                    did = Some(format!("pressed {label}"));
                }
            }
        });
    }
    ui.horizontal(|ui| {
        caption(ui, "small:");
        for (label, kind) in [
            ("Use uint64_t", ButtonKind::Proposal),
            ("Split at +12 first", ButtonKind::Secondary),
        ] {
            if ui.add(Button::new(label, kind).small()).clicked() {
                did = Some(format!("pressed {label}"));
            }
        }
    });
    did
}

/// Confirmation (board `Main`): an edit made, with Undo; one taken back, neutral, with none.
fn confirmations(ui: &mut Ui) -> Option<String> {
    let mut did = None;
    caption(ui, "an edit made: what changed, and Undo");
    if Confirmation::new(
        "Argument 2 is const char *to. The header now carries both arguments.",
        ConfirmationTone::Good,
    )
    .undo(true)
    .show(ui)
    {
        did = Some("Undo".to_string());
    }
    caption(ui, "an edit taken back, or written: said, with no Undo");
    Confirmation::new(
        "Undone: Named sceTinyPassesSecond",
        ConfirmationTone::Neutral,
    )
    .show(ui);
    did
}

/// Refused (board `Refused`): beside the control that caused it, saying nothing changed, with
/// the fixes as buttons.
fn refusals(ui: &mut Ui) -> Option<String> {
    let mut did = None;
    caption(ui, "a refused edit: why, and that nothing changed");
    Refused::new("name the function first: every other choice hangs on its name")
        .note("Not applied: nothing changed, nothing saved.")
        .show(ui);
    caption(ui, "with its fixes");
    if let Some(k) = Refused::new("1 argument cannot be right: the code reads 2.")
        .note("Not applied: nothing changed, nothing saved.")
        .fixes(&["Use 2", "Show the line"])
        .show(ui)
    {
        did = Some(format!("fix {k}"));
    }
    did
}

fn fields(ui: &mut Ui) -> Option<String> {
    let mut did = None;
    let mut say = |name: &str, action: Option<FieldAction>| {
        if let Some(a) = action {
            did = Some(format!("{name}: {a:?}"));
        }
    };
    let id = Id::new("gallery.field");
    caption(
        ui,
        "a field, the field the panel is about, a short one with a note",
    );
    let out = Field::new(id.with("type"), "type", "int32_t").show(ui);
    say("type", out.action);
    let out = Field::new(id.with("name"), "name", "path")
        .current(true)
        .show(ui);
    say("name", out.action);
    let out = Field::new(id.with("size"), "size", "32")
        .width(56.0)
        .note("bytes, taken from the variable")
        .show(ui);
    say("size", out.action);
    caption(ui, "refused: in plain words, and with the fixes");
    let out = Field::new(id.with("bad-name"), "name", "1bad")
        .refusal(Some(Refusal {
            text: "Not a C name: it cannot start with a digit.",
            fixes: &[],
        }))
        .show(ui);
    say("bad-name", out.action);
    let out = Field::new(id.with("bad-type"), "type", "uint32_t")
        .refusal(Some(Refusal {
            text: "uint32_t is 4 bytes. The code reads 8 here.",
            fixes: &["Use uint64_t", "Split at +12 first"],
        }))
        .show(ui);
    say("bad-type", out.action);
    did
}

/// Shell (board `Main`, ATL-55.5): the top bar and the four columns, with the queue folded to its
/// rail beside the evidence, then open with the evidence not drawn; and where a panel that edits
/// first floats (owner, 2026-10-15: over the evidence, which stays). Each column says what it is.
fn shell(ui: &mut Ui) -> Option<String> {
    let t = Tokens::of(ui.ctx());
    let mut did = None;
    let workspaces = [
        "Functions",
        "Structures",
        "Constants",
        "Module state",
        "Project",
        "Header",
        "Review",
    ];
    for (i, (caption_text, open, editing)) in [
        (
            "a function worked on: the queue folded to its rail",
            false,
            false,
        ),
        ("the queue open: the evidence is not drawn", true, false),
        (
            "a panel that edits floats over the evidence, which stays",
            false,
            true,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        caption(ui, caption_text);
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), 230.0),
            egui::Sense::hover(),
        );
        let out = ui
            .scope_builder(
                egui::UiBuilder::new().max_rect(rect).id_salt(("shell", i)),
                |ui| {
                    let out = Shell::new(&workspaces, 0)
                        .apart(5)
                        .context("libSceTiny · PS4 11.00")
                        .unsaved(i)
                        .palette(Some("Ctrl+K"))
                        .queue(Some(QueueColumn {
                            title: "Functions",
                            name: "function list",
                            rail: "libSceTiny · 3 your move",
                            open,
                            fixed: false,
                        }))
                        .show(ui);
                    // Each column says what it is, drawn where the shell laid it out.
                    let c = out.columns;
                    let evidence = if editing {
                        "evidence for this step, a panel that edits floating over it"
                    } else {
                        "evidence for this step"
                    };
                    for (r, words) in [
                        (c.queue, "the queue: what is left to name"),
                        (Some(c.material), "material: the code, the manual page"),
                        (c.result, "result: what orbsdk gets, the next step"),
                        (c.evidence, evidence),
                    ] {
                        if let Some(r) = r {
                            crate::blocks::shell::column(ui, r, |ui| {
                                ui.label(
                                    RichText::new(words)
                                        .font(t.font(t.text.small))
                                        .color(t.colour.muted),
                                );
                            });
                        }
                    }
                    out
                },
            )
            .inner;
        if let Some(a) = out.action {
            did = Some(match a {
                ShellAction::Workspace(w) => workspaces[w].to_string(),
                ShellAction::Save => "Save".into(),
                ShellAction::ToggleQueue => "the queue turned".into(),
                ShellAction::Context => "what is looked at".into(),
                ShellAction::Palette => "the palette".into(),
                ShellAction::Unsaved => "the unsaved edits".into(),
            });
        }
    }
    did
}

/// A state of the gallery's queue: its caption, groups, scope, search and empty words.
type QueueState<'a> = (
    &'a str,
    Vec<QueueGroup>,
    QueueScope,
    &'a str,
    Option<&'a str>,
);

/// A row of the gallery's queues.
fn row(title: &str, side: Option<&str>, note: &str, tag: Option<&str>, selected: bool) -> QueueRow {
    QueueRow {
        key: title.into(),
        title: title.into(),
        side: side.map(str::to_string),
        note: note.into(),
        tag: tag.map(str::to_string),
        selected,
        hover: None,
        remark: None,
    }
}

fn group(title: &str, note: &str, tone: RowTone, rows: Vec<QueueRow>, folded: bool) -> QueueGroup {
    QueueGroup {
        key: title.into(),
        title: title.into(),
        count: rows.len(),
        note: note.into(),
        tone,
        rows,
        folded,
        apart: folded,
    }
}

/// The groups folded under the person's move: Later, Ready, Not yours (board `Main`).
fn folded(later: usize, ready: usize) -> Vec<QueueGroup> {
    let some = |n: usize| {
        (0..n)
            .map(|i| row(&format!("f{i}"), None, "", None, false))
            .collect()
    };
    vec![
        group(
            "Later",
            "Needs a measurement first, or not opened yet.",
            RowTone::Plain,
            some(later),
            true,
        ),
        group(
            "Ready",
            "In the header, signed off by you.",
            RowTone::Ready,
            some(ready),
            true,
        ),
    ]
}

/// Queue (board `Main`, `States`; ATL-55.6): a library's queue, the function worked on selected,
/// its rows saying what is left; a set's, each row's library on its right; the conflicts first;
/// a search that finds nothing.
fn queue(ui: &mut Ui) -> Option<String> {
    let mut did = None;
    let library = {
        let mut g = vec![group(
            "Your move",
            "Only a decision of yours is missing.",
            RowTone::Move,
            vec![
                row(
                    "sceTinyTakesPath",
                    None,
                    "left: description, return values, see also, your OK",
                    None,
                    true,
                ),
                // A person's note: its mark, the first line on hover.
                QueueRow {
                    remark: Some("returns an error code: come back to it later".into()),
                    ..row(
                        "sceTinyTakesMode",
                        None,
                        "left: argument 1, description",
                        None,
                        false,
                    )
                },
                row(
                    "sceTinyTakesBuffer",
                    None,
                    "waits for a measurement: argument 1",
                    Some("needs a console run"),
                    false,
                ),
                row(
                    "QvUA3xYh1PI · no name yet",
                    None,
                    "left: a name, then everything",
                    None,
                    false,
                ),
            ],
            false,
        )];
        g.extend(folded(64, 0));
        g.push(group(
            "Not yours",
            "2 come from libc.",
            RowTone::Plain,
            vec![row("clock_gettime", None, "", None, false); 2],
            true,
        ));
        g
    };
    let set = {
        let mut g = vec![group(
            "Your move",
            "Only a decision of yours is missing.",
            RowTone::Move,
            vec![
                row(
                    "sceTinyTakesPath",
                    Some("libSceTiny"),
                    "left: your OK",
                    None,
                    false,
                ),
                row(
                    "sceTinyCallerTakes",
                    Some("libSceTinyCaller"),
                    "left: arguments 2 to 4, description",
                    None,
                    false,
                ),
            ],
            false,
        )];
        g.extend(folded(3, 1));
        g
    };
    let conflict = {
        let mut g = vec![
            group(
                "Conflicts",
                "Something you entered disagrees with a measurement.",
                RowTone::Conflict,
                vec![row(
                    "sceTinyTakesMode",
                    None,
                    "1 argument entered, the code reads 2",
                    None,
                    false,
                )],
                false,
            ),
            group(
                "Your move",
                "Only a decision of yours is missing.",
                RowTone::Move,
                vec![row(
                    "sceTinyTakesPath",
                    None,
                    "left: description, see also",
                    None,
                    false,
                )],
                false,
            ),
        ];
        g.extend(folded(64, 0));
        g
    };
    let scope = |set_chosen: bool, note: &str| QueueScope {
        label: "Show the functions of".into(),
        choices: vec!["set: tiny".into(), "library: libSceTiny".into()],
        chosen: if set_chosen { 0 } else { 1 },
        menus: vec![Vec::new(), Vec::new()],
        menu_first: vec![false, false],
        note: note.into(),
        note_hover: None,
    };
    let states: [QueueState; 4] = [
        (
            "a library's queue, the function worked on selected",
            library,
            scope(false, "68 exported functions of libSceTiny."),
            "",
            None,
        ),
        (
            "a set's, each row's library on its right",
            set,
            scope(true, "6 functions of set tiny."),
            "",
            None,
        ),
        (
            "a conflict: the first group",
            conflict,
            scope(false, "68 exported functions of libSceTiny."),
            "",
            None,
        ),
        (
            "a search that finds nothing",
            Vec::new(),
            scope(false, "0 exported functions of libSceTiny."),
            "mmpa",
            Some("No function in libSceTiny matches \"mmpa\"."),
        ),
    ];
    ui.horizontal_top(|ui| {
        for (i, (words, groups, scope, search, empty)) in states.iter().enumerate() {
            ui.allocate_ui(egui::vec2(232.0, f32::INFINITY), |ui| {
                ui.set_width(232.0);
                ui.vertical(|ui| {
                    caption(ui, words);
                    let key = format!("gallery-{i}");
                    let a = Queue::new(&key, groups)
                        .scope(Some(scope))
                        .search("Find a function or NID", search)
                        .empty(*empty)
                        .show(ui);
                    if let Some(a) = a {
                        did = Some(match a {
                            QueueAction::Open(k) => format!("opened {k}"),
                            QueueAction::Scope(c) => format!("scope {c}"),
                            QueueAction::ScopeItem { choice, item } => {
                                format!("scope {choice}, item {item}")
                            }
                            QueueAction::Search(s) => format!("searched {s}"),
                            QueueAction::View(v) => format!("view {v}"),
                            QueueAction::Platforms(p) => format!("platforms {p}"),
                        });
                    }
                });
            });
        }
    });
    did
}
