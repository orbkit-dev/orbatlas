//! ATL-55.11's sections of the gallery: the palette (board `Palette`, nothing typed and a name
//! typed) and the shortcut sheet; the unsaved edits and the cards that ask (board `Saving`); the
//! empty and broken states (board `States`); and another firmware, picked, listed and compared
//! (board `Firmware`); from hand-written view models of libSceTiny, the synthetic library of
//! atlas-testkit's tiny.c.

use egui::{Id, Ui};

use super::caption;
use crate::atoms::ButtonKind;
use crate::blocks::{
    AskButton, AskCard, AskLine, AskLook, CardLook, CardPart, CodeCompare, CommandPalette,
    CompareLine, CompareList, CompareRow, FirmwarePick, InfoCard, PaletteRow, PaletteSection,
    ShortcutSheet, UnsavedItem, UnsavedList,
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

/// Board `Palette`: nothing typed (what can be done here, Show, Go to), and a name typed (the
/// functions it finds, their FreeBSD pages, the commands, none of which match).
pub fn palette(ui: &mut Ui) -> Option<String> {
    columns(ui, 2, |ui, k| {
        let key = |t| Some(t);
        let (caption_words, sections, footer, typed) = if k == 0 {
            let here = vec![
                PaletteRow::new("Accept const char *path").hint(key("Enter")),
                PaletteRow::new("Skip this step"),
                PaletteRow::new("Undo the last edit")
                    .hint(key("Ctrl+Z"))
                    .enabled(false),
                PaletteRow::new("Save").hint(key("Ctrl+S")),
            ];
            let show = vec![
                PaletteRow::new("The assembly next to the C"),
                PaletteRow::new("The manual page"),
                PaletteRow::new("FreeBSD's page for this function"),
                PaletteRow::new("The compiler's folded code"),
                PaletteRow::new("The list on the left").hint(key("Ctrl+L")),
            ];
            let go = vec![PaletteRow::new("The next function in your queue")];
            let places = vec![
                PaletteRow::new("Structures"),
                PaletteRow::new("Constants"),
                PaletteRow::new("Module state"),
                PaletteRow::new("Project"),
            ];
            let files = vec![
                PaletteRow::new("The whole header"),
                PaletteRow::new("Review a pull request…"),
            ];
            (
                "Ctrl+K, nothing typed: what you can do right here comes first",
                vec![
                    PaletteSection::new("Here: sceTinyTakesPath, step \"argument 1\"", here),
                    PaletteSection::new("Show", show),
                    PaletteSection::new("Go to", go),
                    PaletteSection::new("", places).inline(),
                    PaletteSection::new("", files).inline(),
                ],
                "↑ ↓ to move · Enter to run · Esc to close",
                String::new(),
            )
        } else {
            let functions = vec![
                PaletteRow::new("sceTinyTakesPath")
                    .under(Some("libSceTiny · left: description"))
                    .tag(Some(("your move", Ink::Teal))),
                PaletteRow::new("sceTinyTakesMode")
                    .under(Some("libSceTiny"))
                    .tag(Some(("ready", Ink::Green))),
            ];
            let pages = vec![PaletteRow::new("open(2)").tag(Some(("FreeBSD", Ink::Muted)))];
            (
                "Typing: one box finds functions, pages and commands",
                vec![
                    PaletteSection::new("Functions", functions),
                    PaletteSection::new("FreeBSD pages", pages),
                    PaletteSection::new("Commands", Vec::new()).empty("none match \"Takes\""),
                ],
                "Enter opens it · Ctrl+Enter opens it without leaving your step",
                "Takes".to_string(),
            )
        };
        caption(ui, caption_words);
        let id = Id::new(("gallery-palette", k));
        let mut query: String = ui.data(|d| d.get_temp(id)).unwrap_or(typed);
        let mut row: usize = 0;
        let out = CommandPalette::new(&mut query, &mut row, &sections)
            .footer(footer)
            .show(ui);
        ui.data_mut(|d| d.insert_temp(id, query));
        out.chosen
            .map(|(s, r)| format!("ran {}", sections[s].rows[r].title))
    })
}

/// Board `Palette`: the `?` key's sheet: the keys, and where the old menus went.
pub fn shortcut_sheet(ui: &mut Ui) -> Option<String> {
    let keys: Vec<(String, &str)> = vec![
        (
            "Enter".into(),
            "accept the proposal, or open the menu of the name selected",
        ),
        ("F2".into(), "name the thing under the cursor"),
        ("Ctrl+K".into(), "find or do anything"),
        ("Ctrl+F".into(), "find in the code"),
        ("Ctrl+Z".into(), "undo the last edit"),
        ("Ctrl+S".into(), "save"),
        ("Ctrl+L".into(), "show or hide the list on the left"),
        ("Ctrl+[".into(), "back to where you came from"),
        ("arrows".into(), "move through the code, name by name"),
        ("Esc".into(), "close a panel without applying it"),
        ("?".into(), "this sheet"),
    ];
    let menus = crate::words::menus("Ctrl+K", "Ctrl+[");
    let menus: Vec<(&str, &str)> = menus.iter().map(|(m, w)| (*m, w.as_str())).collect();
    caption(ui, "The ? key: shortcuts, and where the old menus went");
    ui.allocate_ui(egui::vec2(470.0, 0.0), |ui| {
        ShortcutSheet::new(&keys, &menus).show(ui);
    });
    None
}

/// Board `Saving`: the unsaved edits, Discard all asking, leaving with edits, a save that wrote
/// what passed and refused a file (ATL-62).
pub fn saving(ui: &mut Ui) -> Option<String> {
    columns(ui, 4, |ui, k| match k {
        0 => {
            caption(ui, "Click \"3 unsaved edits\" in the top bar");
            let items = [
                UnsavedItem {
                    title: "Named sceTinyTakesPath",
                    under: "libSceTiny · just now",
                    undo: true,
                },
                UnsavedItem {
                    title: "Argument 1 is const char *path",
                    under: "libSceTiny · 2 minutes ago",
                    undo: false,
                },
                UnsavedItem {
                    title: "Field +4 is int32_t mode",
                    under: "libSceTiny · 9 minutes ago",
                    undo: false,
                },
            ];
            UnsavedList::new(&items)
                .files(Some("Saving writes 1 file: names/libSceTiny.yaml."))
                .save_key(Some("Ctrl+S"))
                .note(Some(crate::words::UNSAVED_NOTE))
                .show(ui)
                .map(|a| format!("{a:?}"))
        }
        1 => {
            caption(ui, "Discard all: the one place that asks twice");
            let lines = [
                AskLine {
                    words: "Named sceTinyTakesPath · libSceTiny",
                    ink: Ink::Soft,
                    mark: None,
                },
                AskLine {
                    words: "Argument 1 is const char *path · libSceTiny",
                    ink: Ink::Soft,
                    mark: None,
                },
            ];
            let rows = [vec![
                AskButton {
                    label: "Discard 2 edits",
                    kind: ButtonKind::Danger,
                    hint: None,
                },
                AskButton {
                    label: crate::words::KEEP_THEM,
                    kind: ButtonKind::Primary,
                    hint: Some("Esc"),
                },
            ]];
            AskCard::new(AskLook::Danger, "Discard 2 unsaved edits?")
                .body(Some(crate::words::DISCARD_BODY))
                .lines(&lines)
                .rows(&rows)
                .note(Some(crate::words::DISCARD_NOTE))
                .show(ui)
                .button
                .map(|b| format!("pressed {b:?}"))
        }
        2 => {
            caption(
                ui,
                "Quitting, or opening another project, with unsaved edits",
            );
            let rows = [
                vec![AskButton {
                    label: crate::quit::SAVE_AND_QUIT,
                    kind: ButtonKind::Primary,
                    hint: Some("Enter"),
                }],
                vec![
                    AskButton {
                        label: crate::quit::QUIT_WITHOUT_SAVING,
                        kind: ButtonKind::Secondary,
                        hint: None,
                    },
                    AskButton {
                        label: crate::quit::STAY,
                        kind: ButtonKind::Secondary,
                        hint: None,
                    },
                ],
            ];
            AskCard::new(AskLook::Plain, "3 edits are not saved")
                .body(Some("In libSceTiny."))
                .link(Some(crate::quit::SHOW_THEM))
                .rows(&rows)
                .show(ui)
                .button
                .map(|b| format!("pressed {b:?}"))
        }
        _ => {
            caption(ui, "A save that cannot take everything");
            let lines = [
                AskLine {
                    words: "Described sceTinyTakesPath · libSceTiny",
                    ink: Ink::GreenSoft,
                    mark: Some("✓"),
                },
                AskLine {
                    words: "Argument 1 is const char *path · libSceTiny",
                    ink: Ink::GreenSoft,
                    mark: Some("✓"),
                },
                AskLine {
                    words: "Named sceTinyPassesSecond · libSceTiny",
                    ink: Ink::RedSoft,
                    mark: Some("✗"),
                },
            ];
            let after = format!(
                "names/libSceTiny.yaml was not written: a return type is required. {}",
                crate::words::SAVED_PARTLY_AFTER
            );
            let rows = [vec![
                AskButton {
                    label: crate::words::GO_TO_IT,
                    kind: ButtonKind::Primary,
                    hint: Some("Enter"),
                },
                AskButton {
                    label: crate::words::UNDO_THAT_EDIT,
                    kind: ButtonKind::Secondary,
                    hint: None,
                },
            ]];
            AskCard::new(AskLook::Warn, &crate::words::saved_of(2, 3))
                .lines(&lines)
                .after(Some(&after))
                .rows(&rows)
                .note(Some(crate::words::SAVED_PARTLY_NOTE))
                .show(ui)
                .button
                .map(|b| format!("pressed {b:?}"))
        }
    })
}

/// Board `States`: no project, a library where nothing is named, nothing of the person's move,
/// a function that cannot be shown.
pub fn states(ui: &mut Ui) -> Option<String> {
    columns(ui, 4, |ui, k| {
        let out = match k {
            0 => {
                caption(ui, "First start: no project is open");
                InfoCard::new(CardLook::Plain)
                    .title(crate::words::NO_PROJECT, true)
                    .part(CardPart::Text(crate::words::NO_PROJECT_BODY, Ink::Soft))
                    .primary(crate::words::OPEN_A_PROJECT, ButtonKind::Primary, None)
                    .secondary(crate::words::START_A_NEW_ONE)
                    .show(ui)
            }
            1 => {
                caption(ui, "A library where nothing is named yet");
                let title = crate::words::nothing_named("libSceTinyCaller");
                let body = crate::words::nothing_named_body(3);
                let start = crate::words::start_with("ojRZtAEqu7w · no name yet");
                InfoCard::new(CardLook::Plain)
                    .title(&title, false)
                    .part(CardPart::Text(&body, Ink::Soft))
                    .primary(
                        &start,
                        ButtonKind::Primary,
                        Some(crate::words::START_WITH_WHY),
                    )
                    .show(ui)
            }
            2 => {
                caption(ui, "The queue is empty, but the work is not done");
                let title = crate::words::nothing_waiting("set tiny");
                let body = crate::words::still_waiting(9, true);
                let all = crate::words::work_on_all("libSceTiny");
                InfoCard::new(CardLook::Plain)
                    .head("Your move", Ink::Bright)
                    .state("0", Ink::Bright)
                    .title(&title, false)
                    .part(CardPart::Text(&body, Ink::Soft))
                    .primary(
                        crate::words::SEE_WHAT_EACH_NEEDS,
                        ButtonKind::Proposal,
                        None,
                    )
                    .secondary(&all)
                    .show(ui)
            }
            _ => {
                caption(ui, "Measurements for this function are missing");
                let safe = crate::words::names_safe("libSceTinyCaller");
                InfoCard::new(CardLook::Warn)
                    .title(crate::words::CANNOT_SHOW, false)
                    .part(CardPart::Text(crate::words::cannot_show(true), Ink::Fg))
                    .part(CardPart::Small(&safe, Ink::Soft))
                    .primary(crate::words::MEASURE_AGAIN, ButtonKind::Primary, None)
                    .after(crate::words::OWN_MESSAGE, None)
                    .show(ui)
            }
        };
        (out.primary || out.secondary || out.after).then(|| format!("card {k} pressed"))
    })
}

/// Board `Firmware`: what the context line opens, another firmware's functions, and the C
/// compared while working.
pub fn firmware(ui: &mut Ui) -> Option<String> {
    columns(ui, 3, |ui, k| match k {
        0 => {
            caption(ui, "Click \"PS4 11.00\" in the top bar");
            let firmwares = ["11.00", "9.00"];
            let words = [
                crate::words::FIRMWARE,
                crate::words::COMPARE_WITH,
                crate::words::OWN_FIRMWARE,
                crate::words::OTHER_FIRMWARE,
                crate::words::MARKS_DIFFERS,
                crate::words::PLATFORM_IN_PROJECT,
            ];
            // ATL-66.5: above it, the platforms the project holds; ATL-66.8: what to compare with.
            let platforms = ["PS4 11.00", "PS5 7.00"];
            let platform = crate::blocks::PlatformPick::new(&platforms, 0, crate::words::PLATFORM)
                .compare(
                    crate::words::COMPARE_WITH,
                    crate::words::SIDE_BY_SIDE,
                    Some(1),
                )
                .show(ui)
                .map(|i| format!("platform {i:?}"));
            ui.add_space(6.0);
            FirmwarePick::new(&firmwares, 0, 0, None, words)
                .show(ui)
                .map(|a| format!("{a:?}"))
                .or(platform)
        }
        1 => {
            caption(ui, "Looking at another firmware: its functions, marked");
            let rows = [
                CompareRow {
                    name: "sceTinyTakesPath",
                    mark: "the same as in 11.00",
                    ink: Ink::Green,
                    selected: true,
                    named: true,
                    detail: None,
                },
                CompareRow {
                    name: "sceTinyPassesSecond",
                    mark: "its measured facts differ",
                    ink: Ink::Amber,
                    selected: false,
                    named: true,
                    detail: Some("PS4 2 arguments · PS5 1 argument"),
                },
                CompareRow {
                    name: "sceTinyTakesMode",
                    mark: "not in 9.00",
                    ink: Ink::Red,
                    selected: false,
                    named: true,
                    detail: None,
                },
                CompareRow {
                    name: "AAAAAAAAAAA · no name yet",
                    mark: "only in 9.00",
                    ink: Ink::Blue,
                    selected: false,
                    named: false,
                    detail: None,
                },
            ];
            CompareList::new("Functions in 9.00", &rows)
                .show(ui)
                .map(|r| format!("picked {r}"))
        }
        _ => {
            caption(ui, "Comparing while you work in 11.00");
            let lines = [
                CompareLine {
                    here: Some("int4 sceTinyPassesSecond(int4 param_1,char *param_2)"),
                    there: Some("int4 sceTinyPassesSecond(int4 param_1)"),
                    differs: true,
                },
                CompareLine {
                    here: Some("{"),
                    there: Some("{"),
                    differs: false,
                },
                CompareLine {
                    here: Some("  iVar1 = sceTinyTakesPath(param_2);"),
                    there: None,
                    differs: true,
                },
                CompareLine {
                    here: Some("}"),
                    there: Some("}"),
                    differs: false,
                },
            ];
            let buttons = ["Show 9.00 side by side", crate::words::STOP_COMPARING];
            CodeCompare::new(
                "differs from 9.00 in 2 places",
                Ink::Amber,
                &lines,
                "11.00",
                "9.00",
            )
            .buttons(&buttons)
            .show(ui)
            .map(|b| format!("pressed {b}"))
        }
    })
}
