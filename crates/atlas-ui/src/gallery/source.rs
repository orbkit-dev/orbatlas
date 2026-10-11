//! ATL-55.14's section of the gallery: the source panel (board `Source`), "How do you know?", from
//! hand-written view models of libSceTiny, the synthetic library of atlas-testkit's tiny.c: a
//! page already on the function chosen, at the board's width; and in the evidence column's width,
//! the line selected in the code chosen, its address refused.

use egui::{Id, Ui};

use super::caption;
use crate::blocks::source_panel::{
    BackBox, Record, SourceAction, SourceField, SourceLevel, SourceOption, SourcePanel,
    SourceRowItem,
};
use crate::theme::SourceKind;

fn said(a: Option<SourceAction>) -> Option<String> {
    a.map(|a| format!("source panel: {a:?}"))
}

fn option<'a>(
    title: &'a str,
    kind: SourceKind,
    line: Option<&'a str>,
    levels: Vec<SourceLevel<'a>>,
) -> SourceOption<'a> {
    SourceOption {
        title,
        kind: Some(kind),
        says: None,
        line,
        chosen: !levels.is_empty(),
        levels,
    }
}

fn row<'a>(text: &'a str, note: Option<&'a str>, on: bool) -> SourceRowItem<'a> {
    SourceRowItem {
        text,
        note,
        on,
        hover: None,
    }
}

pub fn source_panel(ui: &mut Ui) -> Option<String> {
    let mut did = None;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 24.0;
        ui.vertical(|ui| {
            ui.set_width(560.0);
            caption(ui, "A page already on this function");
            let pages = SourceLevel {
                rows: vec![
                    row("FreeBSD 11 open(2)", Some("backs argument 1's type"), true),
                    row("FreeBSD 11 syscalls.master:5", Some("backs returns"), false),
                    row("FreeBSD 9 open(2)", None, false),
                    row("another page, or another line of one", None, false),
                ],
                ..SourceLevel::default()
            };
            let options = [
                option(
                    "A page already on this function",
                    SourceKind::Freebsd,
                    None,
                    vec![pages],
                ),
                option(
                    "The line selected in the code",
                    SourceKind::You,
                    Some("0x44  call sceTinyOpen"),
                    Vec::new(),
                ),
                option("A console run", SourceKind::Measured, None, Vec::new()),
                option(
                    "A string in Sony's image",
                    SourceKind::Measured,
                    None,
                    Vec::new(),
                ),
            ];
            let backs = [
                BackBox {
                    label: "argument 1's name",
                    on: true,
                    fixed: true,
                },
                BackBox {
                    label: "argument 1's type",
                    on: true,
                    fixed: false,
                },
                BackBox {
                    label: "the description",
                    on: false,
                    fixed: false,
                },
            ];
            let a = SourcePanel::new(
                Id::new("g-source-1"),
                "How do you know argument 1 is const char *path?",
                &options,
            )
            .kicker("Source · opened with \"change\"")
            .about(Some(
                "The last source used on this function is picked for you, so most steps never \
                 open this.",
            ))
            .backs(&backs)
            .record(Record {
                text: Some("FreeBSD 11 open(2) · argument 1's name and argument 1's type"),
                line: Some("sources: [{kind: freebsd, file: lib/libc/sys/open.2, line: 42}]"),
                ..Record::default()
            })
            .show(ui);
            did = did.take().or(said(a));
        });
        ui.vertical(|ui| {
            ui.set_width(300.0);
            caption(ui, "In the evidence column: an address refused");
            let reading = vec![
                SourceLevel {
                    rows: vec![
                        row("reading libSceTiny.sprx 0x40", Some("backs arity"), false),
                        row("another address", None, true),
                    ],
                    ..SourceLevel::default()
                },
                SourceLevel {
                    label: Some("image"),
                    rows: vec![row("libSceTiny.sprx · 11.00 (this function's)", None, true)],
                    ..SourceLevel::default()
                },
                SourceLevel {
                    field: Some(SourceField {
                        key: "at",
                        label: "address",
                        value: "zz",
                    }),
                    refusal: Some("\"zz\" is not an address: 0x followed by hex digits"),
                    ..SourceLevel::default()
                },
            ];
            let options = [
                option("A FreeBSD page", SourceKind::Freebsd, None, Vec::new()),
                option(
                    "The line selected in the code",
                    SourceKind::You,
                    Some("no line is selected in the code view: select one, or type an address"),
                    reading,
                ),
                option("A console run", SourceKind::Measured, None, Vec::new()),
            ];
            let a = SourcePanel::new(
                Id::new("g-source-2"),
                "How do you know the description?",
                &options,
            )
            .kicker("Source · required")
            .about(Some("Nothing says it yet: pick where you know it from."))
            .record(Record {
                refused: Some("\"zz\" is not an address: 0x followed by hex digits"),
                ..Record::default()
            })
            .why_not(Some("fix what is refused first"))
            .show(ui);
            did = did.take().or(said(a));
        });
    });
    did
}
