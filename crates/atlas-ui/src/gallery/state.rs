//! ATL-55.9's sections of the gallery: the blocks of Structures, Constants and Module state
//! (boards `Structures`, `FieldMenu`, `ModuleState`, `Ranges`, `Constants`, `Family`): the byte
//! map, the field table, the evidence column, one question's answers as cards, and the family
//! panel's table and difference, from hand-written view models of libSceTiny, the synthetic
//! library of atlas-testkit's tiny.c.

use egui::{Id, Ui};

use super::caption;
use crate::atoms::Mark;
use crate::blocks::{
    ByteCell, ByteMap, CardField, CellMark, ChoiceCard, ChoiceCards, EditPanel, EvidenceColumn,
    EvidenceItem, FieldRow, FieldTable, PanelField, PanelPart, RowMark, SourceRow,
};
use crate::theme::{Destination, SourceKind};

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

/// TinyObject's 24 bytes: `+0` 4 bytes read, `+4` 4 no code touches, `+8` 8 written, `+16` 8
/// read; the step's bytes outlined, or the last edit's marked.
fn cells(outlined: Option<usize>, changed: Option<usize>) -> Vec<ByteCell> {
    let fields: [(usize, char, bool); 4] = [
        (4, 'R', false),
        (4, '·', true),
        (8, 'W', false),
        (8, 'R', false),
    ];
    let mut out = Vec::new();
    let mut at = 0;
    for (k, (n, ch, untouched)) in fields.into_iter().enumerate() {
        for _ in 0..n {
            out.push(ByteCell {
                label: format!("+{at:x}"),
                ch,
                field: k,
                untouched,
                mark: if outlined == Some(k) {
                    CellMark::Outlined
                } else if changed == Some(k) {
                    CellMark::Changed
                } else {
                    CellMark::Plain
                },
            });
            at += 1;
        }
    }
    out
}

/// Board `Structures`: the byte map, as the step leaves it, its step's bytes outlined, and the
/// last edit's marked.
pub fn byte_map(ui: &mut Ui) -> Option<String> {
    columns(ui, 3, |ui, k| {
        let (title, c) = match k {
            0 => ("TinyObject, 24 bytes", cells(None, None)),
            1 => ("the step's field outlined (+8)", cells(Some(2), None)),
            _ => ("the last edit's bytes marked (+16)", cells(None, Some(3))),
        };
        caption(ui, title);
        ByteMap::new(&c)
            .show(ui)
            .map(|a| format!("byte map {k}: {a:?}"))
    })
}

fn row(offset: &str, bytes: &str, decl: &str, dim: bool, note: &str, mark: RowMark) -> FieldRow {
    FieldRow {
        offset: offset.into(),
        bytes: bytes.into(),
        decl: decl.into(),
        dim,
        note: note.into(),
        mark,
    }
}

/// Board `Structures` and `ModuleState`: the field table, a filler dim, the step's row, a new one.
pub fn field_table(ui: &mut Ui) -> Option<String> {
    let rows = [
        row(
            "+0x00",
            "4",
            "uint32_t flags;",
            false,
            "read by sceTinyTakesPath",
            RowMark::Plain,
        ),
        row(
            "+0x04",
            "4",
            "uint8_t _pad4[4];",
            true,
            "no code touches it",
            RowMark::Plain,
        ),
        row(
            "+0x08",
            "8",
            "uint64_t _unk8;",
            false,
            "written by fn_ba0",
            RowMark::Now,
        ),
        row(
            "+0x10",
            "8",
            "const char *path;",
            false,
            "passed to unlink, argument 1",
            RowMark::New,
        ),
    ];
    columns(ui, 2, |ui, k| {
        if k == 0 {
            caption(
                ui,
                "TinyObject's fields, the step's row and the last edit's",
            );
            FieldTable::new(&rows)
                .show(ui)
                .map(|a| format!("field table: {a:?}"))
        } else {
            caption(ui, "the same, its heads Module state's");
            FieldTable::new(&rows[..2])
                .heads(["offset", "bytes", "field", "who reads or writes it"])
                .show(ui)
                .map(|a| format!("field table, module state: {a:?}"))
        }
    })
}

/// Board `Structures`: the evidence column, for the step shown; and with nothing to show.
pub fn evidence(ui: &mut Ui) -> Option<String> {
    let items = vec![
        EvidenceItem {
            kind: Some(SourceKind::Measured),
            text: "sceTinyTakesPath reads 4 bytes at +0x00".into(),
            place: "libSceTiny.sprx 0x5f4".into(),
            jump: true,
            hover: Some("*(uint32_t *)(param_1 + 0)".into()),
        },
        EvidenceItem {
            kind: Some(SourceKind::Freebsd),
            text: "unlink(2) takes a path at argument 1".into(),
            place: "lib/libc/sys/unlink.2".into(),
            jump: false,
            hover: None,
        },
        EvidenceItem {
            kind: Some(SourceKind::You),
            text: "your reading: the field is the path".into(),
            place: "line 9".into(),
            jump: true,
            hover: None,
        },
    ];
    columns(ui, 2, |ui, k| {
        if k == 0 {
            caption(ui, "for the step: the field at +0x10");
            EvidenceColumn::new("for this step: the field at +0x10", &items)
                .note("Hover a line for the code it is read from.")
                .show(ui)
                .map(|i| format!("evidence: {i} jumped to"))
        } else {
            caption(ui, "nothing measured yet");
            EvidenceColumn::new("for this step: its name", &[])
                .empty("No code reads or writes these bytes yet.")
                .show(ui)
                .map(|i| format!("evidence (empty): {i}"))
        }
    })
}

/// Boards `FieldMenu` and `Ranges`: one question, its answers as cards, the chosen asking its
/// fields; one that cannot be chosen says why; a reading-only answer dashed.
pub fn choice_cards(ui: &mut Ui) -> Option<String> {
    let kinds = [
        ChoiceCard {
            title: "A structure its callers see",
            text: "Its fields are declared in the header.",
            code: Some("struct TinyObject { … };"),
            fields: Vec::new(),
            disabled: None,
        },
        ChoiceCard {
            title: "Opaque",
            text: "Callers only pass a pointer to it. The header names it and nothing more.",
            code: Some("typedef struct TinyObject TinyObject;"),
            fields: Vec::new(),
            disabled: None,
        },
        ChoiceCard {
            title: "A union",
            text: "Its fields overlap.",
            code: None,
            fields: Vec::new(),
            disabled: Some("two of its fields would overlap nothing"),
        },
    ];
    let ranges = [
        ChoiceCard {
            title: "One structure",
            text: "The bytes are fields of one thing.",
            code: None,
            fields: vec![CardField {
                key: "name",
                label: "name",
                value: "TinyState",
            }],
            disabled: None,
        },
        ChoiceCard {
            title: "Two things side by side",
            text: "Cut it where the second begins.",
            code: None,
            fields: Vec::new(),
            disabled: None,
        },
        ChoiceCard {
            title: "One value",
            text: "A single variable, as wide as the range.",
            code: None,
            fields: Vec::new(),
            disabled: None,
        },
    ];
    columns(ui, 2, |ui, k| {
        if k == 0 {
            caption(ui, "What kind of structure is it?");
            ChoiceCards::new(Id::new("g-kinds"), &kinds, 1)
                .legend(Some("TinyObject is…"))
                .show(ui)
                .map(|a| format!("kinds: {a:?}"))
        } else {
            caption(
                ui,
                "One question with three answers (a range, for reading only)",
            );
            ChoiceCards::new(Id::new("g-ranges"), &ranges, 0)
                .legend(Some("0x10030 .. 0x10040 is…"))
                .dashed(true)
                .show(ui)
                .map(|a| format!("ranges: {a:?}"))
        }
    })
}

/// Board `Family`: the panel in the evidence's place, FreeBSD's names of what callers pass in
/// its table, and one's own names with what the header gets.
pub fn family(ui: &mut Ui) -> Option<String> {
    columns(ui, 2, |ui, k| {
        if k == 0 {
            caption(ui, "A family from FreeBSD");
            EditPanel::new(
                Id::new("g-family-1"),
                "A family from FreeBSD",
                Destination::Header,
            )
            .badge("names from FreeBSD's header")
            .about(Some(
                "For clock_gettime, argument 1. Callers pass 0, 4, 12 and 19.",
            ))
            .parts(vec![
                PanelPart::Field(PanelField::new(
                    "header",
                    "or another header",
                    "sys/sys/time.h",
                )),
                PanelPart::Field(PanelField::new("prefix", "prefix", "CLOCK_")),
                PanelPart::Table {
                    rows: vec![
                        ("0", "CLOCK_REALTIME", true),
                        ("4", "CLOCK_MONOTONIC", true),
                        ("12", "CLOCK_MONOTONIC_FAST", true),
                        ("19", "no name in this header", false),
                    ],
                },
            ])
            .source(Some(SourceRow {
                kind: Some(SourceKind::Freebsd),
                text: "FreeBSD 11, sys/sys/time.h:384",
                required: false,
                open: false,
            }))
            .apply("Use this family", None)
            .show(ui)
            .map(|a| format!("family panel: {a:?}"))
        } else {
            caption(ui, "Your own names");
            EditPanel::new(Id::new("g-family-2"), "Your own names", Destination::Header)
                .badge("go to the header")
                .about(Some(
                    "For sceTinyTakesMode, argument 1. Each row becomes a #define.",
                ))
                .parts(vec![
                    PanelPart::Group {
                        title: "",
                        tag: None,
                        text: "",
                        fields: vec![
                            PanelField::new("value 1", "value", "99").width(96.0),
                            PanelField::new("name 1", "name", "SCE_TINY_MODE_99"),
                        ],
                        marked: false,
                    },
                    PanelPart::Diff {
                        title: "libSceTiny.h gets",
                        lines: vec![(Mark::Added, "#define SCE_TINY_MODE_99 99")],
                    },
                ])
                .source(Some(SourceRow {
                    kind: Some(SourceKind::You),
                    text: "you, code read",
                    required: true,
                    open: false,
                }))
                .apply("Apply", None)
                .show(ui)
                .map(|a| format!("own names panel: {a:?}"))
        }
    })
}
