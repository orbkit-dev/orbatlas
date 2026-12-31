//! ATL-55.4's sections of the gallery: the step card in each state its boards show (`Main`,
//! `StepVariants`, `NoMeasurement`, `Refused`, `Unnamed`), the step list and the result panel,
//! from hand-written view models of libSceTiny, the synthetic library of atlas-testkit's tiny.c.

use egui::{Id, Ui};

use super::caption;
use crate::atoms::Mark;
use crate::blocks::step_card::{
    Choice, Input, Preview, Primary, Proposal, Refusal, Source, Tone, Way,
};
use crate::blocks::{ResultPanel, RowState, Status, StepCard, StepList, StepRow};
use crate::theme::SourceKind;

/// What the person did to a card, in words.
fn did(a: Option<crate::blocks::StepCardAction>) -> Option<String> {
    a.map(|a| format!("{a:?}"))
}

const BARE: &str = "int32_t sceTinyTakesPath();";
const FULL: &str = "int32_t sceTinyTakesPath(const char *path);";

/// Board `Main`: an argument proposed from FreeBSD's page, its after-preview, Enter to accept.
pub fn proposed(ui: &mut Ui) -> Option<String> {
    caption(
        ui,
        "a proposal, who says so, and what the header gets before it is accepted",
    );
    let lines = [(Mark::Removed, BARE), (Mark::Added, FULL)];
    StepCard::new(
        "Next step 4 of 8",
        "What is argument 1?",
        "FreeBSD declares it this way, and the code hands argument 1 to the kernel untouched.",
    )
    .proposal(Proposal::One("const char *path"))
    .source(Some(Source {
        kind: Some(SourceKind::Freebsd),
        text: "sceTinyTakesPath(2), synthetic. The same page backs the return type.",
        required: true,
        change: true,
    }))
    .preview(Some(Preview {
        title: "After this step, libSceTiny.h gets",
        lines: &lines,
        page: &[],
        note: None,
    }))
    .inputs(
        "or type your own",
        &[
            Input {
                label: "name",
                value: "path",
                refusal: None,
            },
            Input {
                label: "type",
                value: "const char *",
                refusal: None,
            },
        ],
    )
    .primary(Primary {
        label: "Accept const char *path",
        why_not: None,
    })
    .secondary(Some("Skip for now"))
    .show(ui, Id::new("gallery.card.proposed"))
    .map(|a| format!("{a:?}"))
}

/// Board `StepVariants`, first: nothing proposed; typed, with a source required, the button grey
/// until each is there, each missing one named.
pub fn no_proposal(ui: &mut Ui) -> Option<String> {
    caption(
        ui,
        "nothing proposed: you type it, and a source is required",
    );
    let lines = [
        (Mark::Removed, "int32_t sceTinyTakesBuffer();"),
        (Mark::Added, "int32_t sceTinyTakesBuffer(void *buf, ?);"),
    ];
    did(StepCard::new(
        "Next step 5 of 9",
        "What is argument 2?",
        "",
    )
    .proposal(Proposal::None(
        "No FreeBSD page matches this function, and no caller passes a value that has a name.",
    ))
    .notes(&["measured: the code uses 4 bytes of it, as a whole number"])
    // ATL-66.5: the function on the other platform the project holds.
    .sides(&[crate::blocks::Side {
        platform: "PS5 7.00",
        words: "measured there otherwise",
        differs: true,
        facts: &["the size of argument 2: 8 there, here 4".to_string()],
        // ATL-100.7: its code there against its code here.
        code: Some("the same code there, same references: 1 place differs"),
        // ATL-66.7: and its entry there, offered to take.
        take: Some(crate::blocks::SideTake {
            holds: "its entry there: the return type, 2 parameters",
            button: Some("Take PS5's entry"),
            replaces: false,
            note: Some(
                "Taken whole, its sources kept, recorded as taken from PS5; held to this \
                 platform's measurement.",
            ),
            refusal: None,
            waits: false,
            opens: &[],
        }),
        send: None,
    }])
    .source(Some(Source {
        kind: None,
        text: "pick the line selected in the code, a call site, a console run, a string in the image or a FreeBSD page",
        required: true,
        change: true,
    }))
    .inputs(
        "type it",
        &[
            Input {
                label: "name",
                value: "",
                refusal: None,
            },
            Input {
                label: "type",
                value: "uint32_t",
                refusal: None,
            },
        ],
    )
    .preview(Some(Preview {
        title: "After this step, libSceTiny.h gets",
        lines: &lines,
        page: &[],
        note: None,
    }))
    .primary(Primary {
        label: "Set argument 2",
        why_not: Some("needs a name and a source"),
    })
    .secondary(Some("Skip for now"))
    .show(ui, Id::new("gallery.card.none")))
}

/// Board `StepVariants`, second: two sources agree on the name and disagree on the type; the
/// one recommended first, the other kept in the evidence as not chosen.
pub fn disagree(ui: &mut Ui) -> Option<String> {
    caption(ui, "two sources disagree: both shown, one recommended");
    let choices = [
        Choice {
            value: "const char *path",
            kind: SourceKind::Freebsd,
            text: "sceTinyTakesPath(2): the manual page, what callers are told",
            recommended: true,
        },
        Choice {
            value: "char *path",
            kind: SourceKind::Freebsd,
            text: "syscalls.master: the kernel's table, what the call receives",
            recommended: false,
        },
    ];
    let lines = [(Mark::Added, "const char *path")];
    did(StepCard::new(
        "Next step 4 of 8",
        "What is argument 1?",
        "Why the first: a header is written for callers, and the manual page is what callers are promised.",
    )
    .proposal(Proposal::Pick(&choices, 0))
    .preview(Some(Preview {
        title: "After this step, libSceTiny.h gets, as the first argument of sceTinyTakesPath",
        lines: &lines,
        page: &[],
        note: None,
    }))
    .primary(Primary {
        label: "Accept const char *path",
        why_not: None,
    })
    .secondary(Some("Skip for now"))
    .footnote(Some(
        "The source you did not pick stays in the evidence, marked \"not chosen\".",
    ))
    .show(ui, Id::new("gallery.card.disagree")))
}

/// Board `StepVariants`, third: ready asked while a part of the prototype is skipped.
pub fn skipped(ui: &mut Ui) -> Option<String> {
    caption(
        ui,
        "a skipped part of the prototype blocks ready; a skipped description does not",
    );
    let lines = [(Mark::Plain, "int32_t sceTinyTakesBuffer();")];
    did(StepCard::new(
        "Next step 9 of 9",
        "Not ready yet",
        "Argument 2 was skipped, so the header still leaves the whole argument list out.",
    )
    .tone(Tone::Blocked)
    .preview(Some(Preview {
        title: "libSceTiny.h now says",
        lines: &lines,
        page: &[],
        note: None,
    }))
    .primary(Primary {
        label: "Go to argument 2",
        why_not: None,
    })
    .secondary(Some("Leave it for later"))
    .show(ui, Id::new("gallery.card.skipped")))
}

/// Board `NoMeasurement`: a step the tool cannot finish says so and offers three ways on.
pub fn no_measurement(ui: &mut Ui) -> Option<String> {
    caption(
        ui,
        "a measurement that cannot come: three ways on, never a wait",
    );
    let lines = [
        (Mark::Removed, "int32_t sceTinyTakesMode();"),
        (Mark::Added, "int32_t sceTinyTakesMode(int32_t mode);"),
    ];
    let ways = [
        Way {
            title: "Measure it on the console",
            kind: Some(SourceKind::Measured),
            text: "A console run can confirm the count later. It then replaces your reading, or says they disagree.",
            button: "Copy the run command",
            enabled: false,
        },
        Way {
            title: "Park it",
            kind: None,
            text: "The header keeps the empty list. The function stays in your queue as \"needs a console run\".",
            button: "Park and open the next function",
            enabled: true,
        },
    ];
    did(StepCard::new(
        "Next step 3 of 8",
        "How many arguments does it take?",
        "The code shows at least 1. The tool cannot find the upper limit, because nothing in the store calls this function. Waiting will not change that.",
    )
    .tone(Tone::Blocked)
    .source(Some(Source {
        kind: Some(SourceKind::You),
        text: "Settle it yourself: you read the code and it uses one argument. The header says so, marked as your reading.",
        required: true,
        change: true,
    }))
    .inputs(
        "settle it yourself",
        &[Input {
            label: "count",
            value: "1",
            refusal: None,
        }],
    )
    .preview(Some(Preview {
        title: "After this step, libSceTiny.h gets",
        lines: &lines,
        page: &[],
        note: None,
    }))
    .primary(Primary {
        label: "Settle as 1 argument",
        why_not: None,
    })
    .ways(&ways)
    .show(ui, Id::new("gallery.card.no-measurement")))
}

/// Board `Refused`: the typed value stays, the result is unchanged, nothing is saved, and the
/// card says all three, the fix beside it.
pub fn refused(ui: &mut Ui) -> Option<String> {
    caption(
        ui,
        "an edit refused: the cause, what holds, and the fix beside it",
    );
    let lines = [
        (Mark::Removed, "int32_t sceTinyPassesSecond();"),
        (
            Mark::Added,
            "int32_t sceTinyPassesSecond(int32_t a, int32_t b);",
        ),
    ];
    did(StepCard::new(
        "Edit not applied · sceTinyPassesSecond · argument count",
        "How many arguments does it take?",
        "",
    )
    .tone(Tone::Blocked)
    .inputs(
        "your count",
        &[Input {
            label: "count",
            value: "1",
            refusal: Some("1 argument cannot be right: the code reads 2."),
        }],
    )
    .refusal(Some(Refusal {
        title: "Edit not applied",
        why: "You entered 1 argument. The code reads 2: it uses the second argument register before writing to it.",
        said: &[
            "What you typed stays in the field.",
            "The result is unchanged.",
            "Nothing was saved.",
        ],
        fixes: &["Use 2", "Clear what I typed"],
    }))
    .preview(Some(Preview {
        title: "With 2 arguments, libSceTiny.h gets",
        lines: &lines,
        page: &[],
        note: None,
    }))
    .show(ui, Id::new("gallery.card.refused")))
}

/// Board `Unnamed`: a function known only by its NID, the name the tool found proposed; and,
/// below, one with none, checked as it is typed.
pub fn unnamed(ui: &mut Ui) -> Option<String> {
    caption(ui, "the tool found the name itself");
    let lines = [(Mark::Added, "int32_t sceTinyTakesMode();")];
    let mut said = did(StepCard::new(
        "Next step 1 of 8",
        "What is this function called?",
        "The console knows it only by a code, Zvyo9tPRsR8. The tool tried every string in the image, and this one hashes to the code.",
    )
    .proposal(Proposal::One("sceTinyTakesMode"))
    .source(Some(Source {
        kind: Some(SourceKind::Measured),
        text: "a string in libSceTiny.sprx, checked against the code",
        required: false,
        change: false,
    }))
    .preview(Some(Preview {
        title: "After this step, libSceTiny.h gets",
        lines: &lines,
        page: &[],
        note: None,
    }))
    .primary(Primary {
        label: "Accept sceTinyTakesMode",
        why_not: None,
    })
    .show(ui, Id::new("gallery.card.unnamed")));
    caption(ui, "no name found: you try candidates, checked as you type");
    let other = did(StepCard::new(
        "Next step 1 of 8",
        "What is this function called?",
        "The console knows it only by a code, GQli4UAXTfQ. A name that hashes to it needs no other source: the hash is the proof.",
    )
    .proposal(Proposal::None("No name the tool knows hashes to GQli4UAXTfQ."))
    .inputs(
        "type a candidate",
        &[Input {
            label: "name",
            value: "sceTinyGetMode",
            refusal: Some("Not this one: it hashes to a different code."),
        }],
    )
    .primary(Primary {
        label: "Set the name",
        why_not: Some("needs a name that matches"),
    })
    .secondary(Some("Skip for now"))
    .show(ui, Id::new("gallery.card.unnamed-typed")));
    if other.is_some() {
        said = other;
    }
    said
}

/// The step list (boards `Main`, `StepVariants`): each step's state, value and source kind; a
/// skipped one says so.
pub fn list(ui: &mut Ui) -> Option<String> {
    caption(
        ui,
        "every step: done, now, skipped, later, waiting, written with no source",
    );
    let rows = [
        StepRow {
            label: "Name",
            value: "sceTinyTakesBuffer",
            state: RowState::Done,
            kind: Some(SourceKind::Measured),
        },
        StepRow {
            label: "Returns",
            value: "int32_t",
            state: RowState::Done,
            kind: Some(SourceKind::Freebsd),
        },
        StepRow {
            label: "Argument 1",
            value: "void *buf",
            state: RowState::Done,
            kind: Some(SourceKind::You),
        },
        StepRow {
            label: "Argument 2",
            value: "skipped by you · go to it",
            state: RowState::Skipped,
            kind: None,
        },
        StepRow {
            label: "Argument count",
            value: "waiting for a console run",
            state: RowState::Waiting,
            kind: None,
        },
        StepRow {
            label: "Description",
            value: "written, no source yet",
            state: RowState::Unsourced,
            kind: None,
        },
        StepRow {
            label: "See also",
            value: "not yet",
            state: RowState::Todo,
            kind: None,
        },
        StepRow {
            label: "Ready",
            value: "now",
            state: RowState::Now,
            kind: None,
        },
    ];
    StepList::new(&rows)
        .show(ui)
        .map(|k| format!("jump to {}", rows[k].label))
}

/// The result panel (board `Main`): what the generator writes now, a line the last step changed
/// and one the step now asked will change, the C++ spelling folded; a status line each way.
pub fn result(ui: &mut Ui) -> Option<String> {
    caption(
        ui,
        "the header's lines: changed by the last step, about to change, folded",
    );
    let lines = [
        (
            Mark::Plain,
            "/* evidence: abi.orbkit.dev/libSceTiny/sceTinyTakesPath.html#evidence */",
        ),
        (Mark::Plain, "/**"),
        (
            Mark::Changed,
            " * @brief a synthetic function of the fixtures' test module",
        ),
        (Mark::Plain, " */"),
        (Mark::WillChange, FULL),
    ];
    let mut said = ResultPanel::new(
        "libSceTiny.h, exactly what orbsdk gets",
        &lines,
        Status::Matches,
    )
    // A change tried: it is checked when it is applied.
    .when_applied(true)
    .show(ui)
    .map(|k| format!("line {k}"));
    caption(ui, "what is left out, and why");
    let folded = [
        (
            Mark::Plain,
            "/* evidence: abi.orbkit.dev/libSceTiny/sceTinyTakesMode.html#evidence */",
        ),
        (
            Mark::Folded,
            "C++: int32_t sceTinyTakesMode(...); · 3 lines folded",
        ),
        (Mark::Plain, "int32_t sceTinyTakesMode();"),
        (Mark::Plain, "#endif"),
    ];
    if let Some(k) = ResultPanel::new(
        "libSceTiny.h, exactly what orbsdk gets",
        &folded,
        Status::LeftOut(
            "the header claims nothing of its arguments until the argument count is settled",
        ),
    )
    .show(ui)
    {
        said = Some(format!("line {k}"));
    }
    said
}
