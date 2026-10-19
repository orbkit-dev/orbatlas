//! ATL-55.7's sections of the gallery: the code view (board `Main`: the current step's places,
//! a fold, a brace's other end, a selection's bar; board `CodePanel`: Find, after Follow it, a
//! read-only library), the token menus and the hover cards of board `Menus`, and the edit panels
//! of boards `Local`, `Global` and `Split`, from hand-written view models of libSceTiny, the
//! synthetic library of atlas-testkit's tiny.c.

use egui::{Id, Ui};

use super::caption;
use crate::atoms::Refusal;
use crate::blocks::code_view::{
    read_only_banner, CodeHead, CodeToken, FollowBanner, Ink, Look, Mark, Row, RowKind,
};
use crate::blocks::hover_card::{CardRow, CardState, Ink as CardInk};
use crate::blocks::token_menu::{MenuAside, MenuGroup, MenuItem};
use crate::blocks::{
    CodeView, EditPanel, FindBar, HoverCard, PanelField, PanelPart, SourceRow, TokenMenu,
};
use crate::theme::{Destination, SourceKind, Tone};

/// A line of code as runs of text and their colours.
type Line = &'static [(&'static str, Ink)];

const P: Ink = Ink::Plain;
const T: Ink = Ink::Type;
const C: Ink = Ink::Call;
const K: Ink = Ink::Keyword;
const N: Ink = Ink::Constant;

/// sceTinyCopyPath's C, synthetic: argument 2 handed to tiny_copy untouched.
const COPY_PATH: &[Line] = &[
    &[
        ("int32_t", T),
        (" ", P),
        ("sceTinyCopyPath", C),
        ("(", P),
        ("const char", T),
        (" *", P),
        ("from", P),
        (", ", P),
        ("char", T),
        (" *", P),
        ("param_2", P),
        (")", P),
    ],
    &[("{", P)],
    &[("  ", P), ("int32_t", T), (" iVar1;", P)],
    &[("  ", P), ("int32_t", T), (" *piVar2;", P)],
    &[],
    &[
        ("  iVar1 = ", P),
        ("tiny_copy", C),
        ("(", P),
        ("from", P),
        (", ", P),
        ("param_2", P),
        (");", P),
    ],
    &[
        ("  ", P),
        ("if", K),
        (" (", P),
        ("-1", N),
        (" < iVar1) {", P),
    ],
    &[("    ", P), ("return", K), (" iVar1;", P)],
    &[("  }", P)],
    &[("  piVar2 = ", P), ("__error", C), ("();", P)],
    &[("  iVar1 = *piVar2 + ", P), ("-0x7ffe0000", N), (";", P)],
    &[("  ", P), ("return", K), (" iVar1;", P)],
    &[("}", P)],
];

/// The tokens of a line, each with its look and whether it is a link.
fn tokens(line: Line, look: impl Fn(usize, &str) -> Look) -> Vec<CodeToken<'static>> {
    line.iter()
        .enumerate()
        .map(|(j, (text, ink))| CodeToken {
            text,
            ink: *ink,
            look: look(j, text),
            link: *ink == Ink::Call || *ink == Ink::Type,
        })
        .collect()
}

/// The pointer's actions on a code view, in words.
fn did_code(out: &crate::blocks::CodeOutput) -> Option<String> {
    if let Some((i, j)) = out.clicked {
        return Some(format!("token {j} of row {i} clicked"));
    }
    if let Some((i, j, _)) = out.secondary {
        return Some(format!("row {i} right clicked, token {j:?}"));
    }
    out.toggled.map(|i| format!("fold of row {i} toggled"))
}

/// Board `Main`: the argument step's places marked, the line changed by the last edit, a fold
/// that says what it folds, a brace's other end and a selection's bar.
pub fn code(ui: &mut Ui) -> Option<String> {
    let mut did = None;
    caption(ui, "Highlighted: every place argument 2 is used.");
    let kinds = vec![RowKind::Line; COPY_PATH.len()];
    let out = CodeView::new(Id::new("gallery-code-step"), &kinds, 52).show(ui, |i| Row::Line {
        number: i + 1,
        tokens: tokens(COPY_PATH[i], |_, _| Look::Plain),
        mark: if i == 0 || i == 5 {
            Mark::Step
        } else {
            Mark::None
        },
        tag: None,
    });
    did = did.or(did_code(&out));
    caption(
        ui,
        "Changed by your last edit: 2 lines; a fold; a brace; a selection",
    );
    let rows: Vec<RowKind> = vec![
        RowKind::Line,
        RowKind::Line,
        RowKind::Fold,
        RowKind::Line,
        RowKind::Line,
        RowKind::Bar,
        RowKind::Line,
    ];
    let out = CodeView::new(Id::new("gallery-code-marks"), &rows, 52).show(ui, |k| match k {
        0 => Row::Line {
            number: 1,
            tokens: tokens(COPY_PATH[0], |_, _| Look::Plain),
            mark: Mark::Changed,
            tag: None,
        },
        1 => Row::Line {
            number: 2,
            tokens: tokens(COPY_PATH[1], |_, _| Look::Brace),
            mark: Mark::Current,
            tag: Some("closes on line 13".into()),
        },
        2 => Row::Fold {
            label: "the compiler's stack protector · 6 lines folded".into(),
            folded: true,
        },
        3 => Row::Line {
            number: 6,
            tokens: tokens(COPY_PATH[5], |_, _| Look::Plain),
            mark: Mark::Selected,
            tag: None,
        },
        4 => Row::Line {
            number: 7,
            tokens: tokens(COPY_PATH[6], |_, _| Look::Plain),
            mark: Mark::Selected,
            tag: None,
        },
        5 => Row::Bar {
            text: "2 lines selected".into(),
            buttons: vec!["Copy", "Cite for the current step", "Show in the assembly"],
        },
        _ => Row::Line {
            number: 13,
            tokens: tokens(COPY_PATH[12], |_, _| Look::Brace),
            mark: Mark::None,
            tag: None,
        },
    });
    did.or(did_code(&out))
}

/// Board `CodePanel`: Find on its third match, the head and the banner after Follow it, and a
/// library nothing measures.
pub fn code_panel(ui: &mut Ui) -> Option<String> {
    let mut did = None;
    caption(ui, "Ctrl+F: find in the code");
    if let Some(a) = FindBar::new(Id::new("gallery-find"), 7, Some(2))
        .library(Some("not there yet"))
        .show(ui, "iVar1")
    {
        did = Some(format!("{a:?}"));
    }
    let kinds = [RowKind::Line, RowKind::Line, RowKind::Line];
    // The lines as the C splits them, a token a name.
    const FOUND: &[Line] = &[
        &[("  ", P), ("int32_t", T), (" ", P), ("iVar1", P), (";", P)],
        &[
            ("  ", P),
            ("iVar1", P),
            (" = ", P),
            ("tiny_copy", C),
            ("(from, param_2);", P),
        ],
        &[
            ("  ", P),
            ("if", K),
            (" (", P),
            ("-1", N),
            (" < ", P),
            ("iVar1", P),
            (") {", P),
        ],
    ];
    let numbers = [3usize, 6, 7];
    let out = CodeView::new(Id::new("gallery-find-code"), &kinds, 52).show(ui, |k| {
        let i = numbers[k] - 1;
        Row::Line {
            number: i + 1,
            tokens: tokens(FOUND[k], |_, text| {
                if text.contains("iVar1") {
                    if k == 1 {
                        Look::FoundCurrent
                    } else {
                        Look::Found
                    }
                } else {
                    Look::Plain
                }
            }),
            mark: if k == 1 { Mark::Current } else { Mark::None },
            tag: None,
        }
    });
    did = did.or(did_code(&out));
    caption(ui, "After Follow it: the way back to your step");
    if CodeHead::new(&["sceTinyCopyPath"], "tiny_copy").show(ui) {
        did = Some("Back".into());
    }
    if let Some(a) = FollowBanner::new("argument 2 of sceTinyCopyPath")
        .this(Some(
            "This function: libSceTiny · your move · left: a name, then everything",
        ))
        .show(ui)
    {
        did = Some(format!("{a:?}"));
    }
    caption(ui, "A followed call that lands in a read-only library");
    read_only_banner(
        ui,
        "libSceLibcInternal",
        "orbsdk uses FreeBSD's libc, so this library is not measured and nothing in it gets a name. You can read its code and follow its calls.",
    );
    did
}

/// What was chosen in a menu, in words.
fn chosen(name: &str, c: Option<crate::blocks::Chosen>) -> Option<String> {
    c.map(|c| format!("{name}: group {} item {}", c.group, c.item))
}

/// Board `Menus`: the six context menus.
pub fn menus(ui: &mut Ui) -> Option<String> {
    let mut did = None;
    let col = (ui.available_width() - 2.0 * 24.0) / 3.0;
    let copy = |what: &'static str| MenuItem::new(what).hint(Some("Ctrl+C"));
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 24.0;
        ui.vertical(|ui| {
            ui.set_width(col);
            caption(ui, "Right click a call");
            did = did.clone().or(chosen(
                "call",
                TokenMenu::new("tiny_copy")
                    .aside(MenuAside::Words("a call · libSceTiny"))
                    .width(col)
                    .groups(vec![
                        MenuGroup {
                            title: "Go",
                            items: vec![
                                MenuItem::new("Follow it").hint(Some("Enter")),
                                MenuItem::new("Keep its card open"),
                                MenuItem::new("Show every call to it")
                                    .hint(Some("in this function")),
                            ],
                        },
                        MenuGroup {
                            title: "Use",
                            items: vec![MenuItem::new("Cite this call for the current step")
                                .detail("recorded as a call site you read")],
                        },
                        MenuGroup {
                            title: "Copy",
                            items: vec![
                                copy("Copy the name"),
                                MenuItem::new("Copy the line"),
                                MenuItem::new("Copy the function"),
                            ],
                        },
                    ])
                    .show(ui),
            ));
        });
        ui.vertical(|ui| {
            ui.set_width(col);
            caption(ui, "Right click a local variable");
            did = did.clone().or(chosen(
                "local",
                TokenMenu::new("iVar1")
                    .aside(MenuAside::Badge(
                        Destination::Reading,
                        "a name here is for reading only",
                    ))
                    .about(Some(
                        "A local variable in a register. It holds 3 different values in turn.",
                    ))
                    .width(col)
                    .groups(vec![
                        MenuGroup {
                            title: "Name",
                            items: vec![
                                MenuItem::new("Rename or retype…").hint(Some("F2")),
                                MenuItem::new("Name only the value used here…")
                                    .detail("the one written just before this line"),
                                MenuItem::new("Split it into its 3 values…")
                                    .detail("each becomes a variable of its own"),
                            ],
                        },
                        MenuGroup {
                            title: "Go",
                            items: vec![MenuItem::new("Show every use").hint(Some("7 lines"))],
                        },
                        MenuGroup {
                            title: "Copy",
                            items: vec![
                                copy("Copy the name"),
                                MenuItem::new("Copy the line"),
                                MenuItem::new("Copy the function"),
                            ],
                        },
                    ])
                    .show(ui),
            ));
        });
        ui.vertical(|ui| {
            ui.set_width(col);
            caption(ui, "Right click a global");
            did = did.clone().or(chosen(
                "global",
                TokenMenu::new("0x10068")
                    .aside(MenuAside::Badge(
                        Destination::Reading,
                        "a name here is for reading only",
                    ))
                    .about(Some("A global of this library."))
                    .width(col)
                    .groups(vec![
                        MenuGroup {
                            title: "Name",
                            items: vec![
                                MenuItem::new("Accept device_size")
                                    .detail("sceTinyDeviceSize returns it unchanged")
                                    .hint(Some("proposed · Enter"))
                                    .proposal(true),
                                MenuItem::new("Name…").hint(Some("F2")).detail(
                                    "a variable, a field of a structure, or one of several alike",
                                ),
                            ],
                        },
                        MenuGroup {
                            title: "Copy",
                            items: vec![copy("Copy the address"), MenuItem::new("Copy the line")],
                        },
                    ])
                    .show(ui),
            ));
        });
    });
    ui.add_space(16.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 24.0;
        ui.vertical(|ui| {
            ui.set_width(col);
            caption(ui, "Right click an argument of the function you are naming");
            did = did.clone().or(chosen(
                "argument",
                TokenMenu::new("param_2")
                    .aside(MenuAside::Badge(
                        Destination::Header,
                        "a name here goes to the header",
                    ))
                    .about(Some(
                        "Argument 2 of sceTinyCopyPath. Its name and type are set in one place: its step.",
                    ))
                    .width(col)
                    .groups(vec![
                        MenuGroup {
                            title: "Name",
                            items: vec![
                                MenuItem::new("Accept const char *to")
                                    .detail("from FreeBSD's sceTinyCopyPath(2), synthetic")
                                    .hint(Some("proposed · Enter"))
                                    .proposal(true),
                                MenuItem::new("Go to its step").hint(Some("F2")),
                            ],
                        },
                        MenuGroup {
                            title: "Go",
                            items: vec![MenuItem::new("Show every use").hint(Some("2 lines"))],
                        },
                        MenuGroup {
                            title: "Copy",
                            items: vec![copy("Copy the name"), MenuItem::new("Copy the line")],
                        },
                    ])
                    .show(ui),
            ));
        });
        ui.vertical(|ui| {
            ui.set_width(col);
            caption(ui, "Right click a number passed to a function");
            did = did.clone().or(chosen(
                "number",
                TokenMenu::new("0xf")
                    .value(Some("= 15"))
                    .aside(MenuAside::Words("a constant"))
                    .width(col)
                    .groups(vec![
                        MenuGroup {
                            title: "Go",
                            items: vec![MenuItem::new("Open this argument in Constants")],
                        },
                        MenuGroup {
                            title: "Copy",
                            items: vec![copy("Copy the value"), MenuItem::new("Copy the line")],
                        },
                    ])
                    .show(ui),
            ));
        });
        ui.vertical(|ui| {
            ui.set_width(col);
            caption(ui, "Right click a line, or a selection of lines");
            did = did.clone().or(chosen(
                "line",
                TokenMenu::new("line 11")
                    .aside(MenuAside::Words("libSceTiny 0x162f6"))
                    .width(col)
                    .groups(vec![
                        MenuGroup {
                            title: "Use",
                            items: vec![MenuItem::new("Cite this line for the current step")
                                .detail("recorded as code you read")],
                        },
                        MenuGroup {
                            title: "Go",
                            items: vec![MenuItem::new("Show it in the assembly")],
                        },
                        MenuGroup {
                            title: "Copy",
                            items: vec![
                                MenuItem::new("Copy the line").hint(Some("Ctrl+C")),
                                MenuItem::new("Copy the function"),
                                MenuItem::new("Select everything").hint(Some("Ctrl+A")),
                            ],
                        },
                    ])
                    .show(ui),
            ));
        });
    });
    ui.add_space(16.0);
    caption(
        ui,
        "A read-only library: naming is off; a follow refused says why",
    );
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 24.0;
        ui.vertical(|ui| {
            ui.set_width(col);
            did = did.clone().or(chosen(
                "read only",
                TokenMenu::new("paxVar52")
                    .note(Some("Naming is off in a read-only library."))
                    .width(col)
                    .groups(vec![MenuGroup {
                        title: "Copy",
                        items: vec![copy("Copy the name"), MenuItem::new("Copy the line")],
                    }])
                    .show(ui),
            ));
        });
        ui.vertical(|ui| {
            ui.set_width(col);
            did = did.clone().or(chosen(
                "refused",
                TokenMenu::new("tiny_jump")
                    .aside(MenuAside::Words("a call"))
                    .width(col)
                    .groups(vec![MenuGroup {
                        title: "Go",
                        items: vec![MenuItem::new("Follow it")
                            .disabled(Some("it jumps to an address no function starts at"))],
                    }])
                    .show(ui),
            ));
        });
    });
    did
}

/// Board `Menus`: the three hover cards.
pub fn hover_cards(ui: &mut Ui) -> Option<String> {
    let mut did = None;
    let col = (ui.available_width() - 2.0 * 24.0) / 3.0;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 24.0;
        ui.vertical(|ui| {
            ui.set_width(col);
            caption(ui, "Hover a call");
            let rows = [
                CardRow {
                    key: "from",
                    value: "\"/dev/tiny0\"",
                    dim: false,
                    link: None,
                },
                CardRow {
                    key: "to",
                    value: "acStack_38",
                    dim: false,
                    link: None,
                },
            ];
            let (a, _) = HoverCard::new("libSceTiny · lp4hRLjSAeI")
                .state(CardState::Words("declared by libc", Tone::Green))
                .title(vec![
                    ("int32_t ", CardInk::Type),
                    ("tiny_copy", CardInk::Name),
                    ("(", CardInk::Plain),
                    ("const char", CardInk::Type),
                    (" *from, ", CardInk::Plain),
                    ("char", CardInk::Type),
                    (" *to)", CardInk::Plain),
                ])
                .about(Some("copy a path"))
                .rows(Some("at this call"), rows.to_vec(), 64.0)
                .source(Some((SourceKind::Freebsd, "FreeBSD 11, synthetic.3:1")))
                .footer("click: follow it · right click: more · move away: close")
                .width(col)
                .show(ui);
            did = did.clone().or(a.map(|a| format!("call card: {a:?}")));
        });
        ui.vertical(|ui| {
            ui.set_width(col);
            caption(ui, "Hover a function that has no name yet");
            let rows = [
                CardRow {
                    key: "",
                    value: "Passed here by its address, not called.",
                    dim: false,
                    link: None,
                },
                CardRow {
                    key: "",
                    value: "Not exported: no other library can call it.",
                    dim: false,
                    link: None,
                },
            ];
            let (a, _) = HoverCard::new("libSceTiny · 0xac0")
                .state(CardState::Words("no name yet", Tone::Amber))
                .title(vec![("fn_ac0(…)", CardInk::Name)])
                .about(Some(
                    "Nothing declares it. What you see in its code is the decompiler's guess.",
                ))
                .rows(Some("what is known"), rows.to_vec(), 0.0)
                // ATL-100.7: the known function with the same code.
                .same(
                    "the same code as",
                    vec![CardRow {
                        key: "same references",
                        value: "sceInventedInit (libSceInvented.sprx)",
                        dim: false,
                        link: None,
                    }],
                )
                .badge(Some((
                    Destination::Reading,
                    "a name here is for reading only",
                )))
                .footer("click: follow it · F2: name it · move away: close")
                .width(col)
                .show(ui);
            did = did.clone().or(a.map(|a| format!("unnamed card: {a:?}")));
        });
        ui.vertical(|ui| {
            ui.set_width(col);
            caption(ui, "Hover a structure type");
            let rows = [
                CardRow {
                    key: "+0x00",
                    value: "4 bytes no field names",
                    dim: true,
                    link: None,
                },
                CardRow {
                    key: "+0x04",
                    value: "int32_t mode",
                    dim: false,
                    link: None,
                },
                CardRow {
                    key: "+0x08",
                    value: "16 bytes without a name",
                    dim: true,
                    link: None,
                },
            ];
            let (a, _) = HoverCard::new("libSceTiny · 24 bytes")
                .state(CardState::Badge(Destination::Header, "in the header"))
                .title(vec![
                    ("struct ", CardInk::Keyword),
                    ("TinyObject", CardInk::Strong),
                ])
                .rows(None, rows.to_vec(), 48.0)
                .source(Some((
                    SourceKind::Measured,
                    "size and offsets come from the code",
                )))
                .footer("click: open it in Structures · move away: close")
                .width(col)
                .show(ui);
            did = did.clone().or(a.map(|a| format!("type card: {a:?}")));
        });
    });
    did
}

/// The panels side by side, each in a column of its own.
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

fn you(text: &str) -> Option<SourceRow<'_>> {
    Some(SourceRow {
        kind: Some(SourceKind::You),
        text,
        required: false,
        open: false,
    })
}

/// Board `Local`: a proposal and quick picks, a name refused, a type refused with its fix, a new
/// structure made in place.
pub fn local(ui: &mut Ui) -> Option<String> {
    columns(ui, 3, |ui, k| {
        let did = match k {
            0 => {
                caption(ui, "F2 on a local: the panel opens where the evidence was");
                EditPanel::new(
                    Id::new("g-local-1"),
                    "Rename or retype iVar1",
                    Destination::Reading,
                )
                .about(Some(
                    "A local variable in a register, first written at 0x186. Used on 7 lines.",
                ))
                .parts(vec![
                    PanelPart::Field(PanelField::new("name", "name", "copied").current(true)),
                    PanelPart::Field(PanelField::new("type", "type", "int32_t")),
                    PanelPart::Proposal {
                        name: "int32_t",
                        why: "it receives what tiny_copy returns",
                    },
                    PanelPart::Picks {
                        key: "picks",
                        options: vec!["int32_t", "uint32_t", "int64_t", "size_t", "char *"],
                        chosen: Some(0),
                        more: Some("a structure…"),
                    },
                ])
                .source(you("code you read, libSceTiny.sprx 0x186"))
                .changed(Some("3 lines change"))
                .show(ui)
            }
            1 => {
                caption(
                    ui,
                    "Refused, with the reason under the field that caused it",
                );
                let a = EditPanel::new(
                    Id::new("g-local-2"),
                    "Rename or retype iVar1",
                    Destination::Reading,
                )
                .parts(vec![
                    PanelPart::Field(PanelField::new("name", "name", "1bad").refusal(Some(
                        Refusal {
                            text: "Not a C name: it cannot start with a digit.",
                            fixes: &[],
                        },
                    ))),
                    PanelPart::Field(PanelField::new("type", "type", "int32_t")),
                ])
                .apply("Apply", Some("fix the name first"))
                .show(ui);
                let b = EditPanel::new(Id::new("g-local-3"), "Rename or retype iVar1", Destination::Reading)
                    .parts(vec![
                        PanelPart::Field(PanelField::new("name", "name", "obj")),
                        PanelPart::Field(PanelField::new("type", "type", "TinyObject").refusal(Some(Refusal {
                            text: "The decompiler cannot put a 24-byte structure into an 8-byte register.",
                            fixes: &["Use TinyObject * instead"],
                        }))),
                        PanelPart::Text("What you typed is kept. The code is unchanged."),
                    ])
                    .apply("Apply", Some("pick a type that fits"))
                    .show(ui);
                a.or(b)
            }
            _ => {
                caption(ui, "A new structure, made without leaving the code");
                EditPanel::new(Id::new("g-local-4"), "Rename or retype acStack_38", Destination::Reading)
                    .about(Some("A local variable on the stack, at -0x38. Used on 10 lines."))
                    .parts(vec![
                        PanelPart::Field(PanelField::new("name", "name", "path_buf")),
                        PanelPart::Field(PanelField::new("type", "type", "TinyPath")),
                        PanelPart::New {
                            key: "make",
                            title: "TinyPath does not exist yet",
                            fields: vec![PanelField::new("size", "size", "32").width(72.0).note("bytes, taken from the variable")],
                            text: "It starts as 32 bytes without names. Name its fields here as you meet them in the code, or later in Module state.",
                            button: "Make it and use it",
                        },
                    ])
                    .source(you("code you read, libSceTiny.sprx 0x150"))
                    .changed(Some("10 lines change"))
                    .show(ui)
            }
        };
        did.map(|a| format!("local panel {k}: {a:?}"))
    })
}

/// Board `Global`: a variable with a proposal, a field of a structure, one of several alike, an
/// exported object that needs a source.
pub fn global(ui: &mut Ui) -> Option<String> {
    let what = |chosen: usize| PanelPart::Choice {
        key: "kind",
        title: "What is it?",
        options: vec![
            ("A variable of its own", None),
            ("A field of a structure", None),
            ("One of several alike", None),
        ],
        chosen,
    };
    columns(ui, 4, |ui, k| {
        let did = match k {
            0 => {
                caption(ui, "A variable of its own, with a proposal");
                EditPanel::new(
                    Id::new("g-global-1"),
                    "Name the global at 0x10068",
                    Destination::Reading,
                )
                .about(Some(
                    "8 bytes of this library's own memory. No name covers them yet.",
                ))
                .parts(vec![
                    what(0),
                    PanelPart::Proposal {
                        name: "device_size",
                        why: "sceTinyDeviceSize returns it unchanged",
                    },
                    PanelPart::Field(PanelField::new("name", "name", "device_size").current(true)),
                    PanelPart::Field(PanelField::new("type", "type", "uint64_t")),
                    PanelPart::Measured("1 access of 8 bytes, in sceTinyDeviceSize at 0xcc7"),
                ])
                .source(you("code you read, 0x10068"))
                .show(ui)
            }
            1 => {
                caption(ui, "A field of a structure the tool can see around it");
                EditPanel::new(
                    Id::new("g-global-2"),
                    "Name the global at 0x10068",
                    Destination::Reading,
                )
                .parts(vec![
                    what(1),
                    PanelPart::Proposal {
                        name: "0x10050 to 0x10070",
                        why: "the accesses around it look like one structure",
                    },
                    PanelPart::Field(PanelField::new("structure", "structure", "TinyDevice")),
                    PanelPart::Field(PanelField::new("variable", "variable", "g_device")),
                    PanelPart::Field(PanelField::new("field", "this field", "size").current(true)),
                    PanelPart::Text("This field is at +0x18 and is 8 bytes."),
                    PanelPart::Link {
                        key: "range",
                        text: "change where the structure starts or ends",
                    },
                ])
                .source(you("code you read, 0x10050"))
                .show(ui)
            }
            2 => {
                caption(ui, "One of several alike: it takes an existing structure");
                EditPanel::new(Id::new("g-global-3"), "Name the global at 0x10030", Destination::Reading)
                    .parts(vec![
                        what(2),
                        PanelPart::Options {
                            key: "of",
                            title: "It is a",
                            options: vec![("TinyPair", "16 bytes, 2 fields")],
                            chosen: Some(0),
                            more: Some("another structure…"),
                        },
                        PanelPart::Field(PanelField::new("name", "name", "g_pair").current(true)),
                        PanelPart::Field(PanelField::new("count", "count", "1").width(72.0).note("more than 1 makes an array")),
                        PanelPart::Measured("4 accesses here, and all of them fit TinyPair's fields"),
                        PanelPart::Text("Its size and fields come from the structure. Only the variable gets a name."),
                    ])
                    .source(you("code you read, 0x10030"))
                    .show(ui)
            }
            _ => {
                caption(ui, "An exported object: this one goes to the header");
                EditPanel::new(Id::new("g-global-4"), "Name the object at 0x10018", Destination::Header)
                    .about(Some("4 bytes that this library exports, so other libraries can see them. Its NID is NssxzaJ25go."))
                    .parts(vec![
                        PanelPart::Field(PanelField::new("name", "name", "sceTinyFlags").current(true)),
                        PanelPart::Field(PanelField::new("type", "type", "uint32_t")),
                        PanelPart::Measured("3 accesses of 4 bytes"),
                        PanelPart::Text("Because this reaches the header, there is no default source. Pick one before Apply."),
                    ])
                    .source(Some(SourceRow {
                        kind: None,
                        text: "",
                        required: true,
                        open: false,
                    }))
                    .apply("Apply", Some("needs a source"))
                    .show(ui)
            }
        };
        did.map(|a| format!("global panel {k}: {a:?}"))
    })
}

/// Board `Split`: a register reused for two values, a stretch of stack used for two things, one
/// value named alone.
pub fn split(ui: &mut Ui) -> Option<String> {
    columns(ui, 3, |ui, k| {
        let did = match k {
            0 => {
                caption(ui, "A register reused for two values");
                EditPanel::new(Id::new("g-split-1"), "Split iVar3", Destination::Reading)
                    .about(Some("The register RAX holds two different values in turn. The decompiler shows them under one name. Give each its own and it becomes a variable of its own."))
                    .parts(vec![
                        PanelPart::Group {
                            title: "Value 1",
                            tag: None,
                            text: "written at 0xd59 by fn_cf0, then passed to fn_d10 at 0xd69",
                            fields: vec![PanelField::new("n1", "name", "handle"), PanelField::new("t1", "type", "int64_t")],
                            marked: false,
                        },
                        PanelPart::Group {
                            title: "Value 2",
                            tag: None,
                            text: "written at 0xd79 by fn_d10, then used in the return on line 18",
                            fields: vec![PanelField::new("n2", "name", "total"), PanelField::new("t2", "type", "int64_t")],
                            marked: false,
                        },
                    ])
                    .source(you("code you read, libSceTiny.sprx 0xd59"))
                    .apply("Apply the split", None)
                    .show(ui)
            }
            1 => {
                caption(ui, "A piece of stack used for two things");
                EditPanel::new(Id::new("g-split-2"), "Split aiStack_10", Destination::Reading)
                    .about(Some("Its address is passed to ioctl and to fn_d90, so the decompiler has to keep one variable. You can still name each stretch of code that uses it for one thing."))
                    .parts(vec![
                        PanelPart::Group {
                            title: "First use, 0xda8 to 0xdc3",
                            tag: Some("type proposed"),
                            text: "8 bytes set to 0, filled in by ioctl, then read",
                            fields: vec![PanelField::new("n1", "name", "ioctl_out"), PanelField::new("t1", "type", "uint64_t")],
                            marked: false,
                        },
                        PanelPart::Group {
                            title: "Second use, 0xdc9 to 0xdd0",
                            tag: Some("type proposed"),
                            text: "4 bytes written, then passed to fn_d90 by address",
                            fields: vec![PanelField::new("n2", "name", "scaled"), PanelField::new("t2", "type", "uint32_t")],
                            marked: false,
                        },
                        PanelPart::Text("To change the declaration too, give the variable a union type in Rename or retype."),
                    ])
                    .source(you("code you read, libSceTiny.sprx 0xda0"))
                    .apply("Apply the split", None)
                    .show(ui)
            }
            _ => {
                caption(ui, "Name only the value used here");
                EditPanel::new(Id::new("g-split-3"), "Name one value of iVar2", Destination::Reading)
                    .about(Some("iVar2 holds 3 values in turn. This names the one written at 0x27d and first used on line 37. The other 2 keep the name iVar2."))
                    .parts(vec![PanelPart::Field(PanelField::new("name", "name", "fd").current(true))])
                    .source(you("code you read, libSceTiny.sprx 0x27d"))
                    .side("all", "name all 3 at once")
                    .show(ui)
            }
        };
        did.map(|a| format!("split panel {k}: {a:?}"))
    })
}
