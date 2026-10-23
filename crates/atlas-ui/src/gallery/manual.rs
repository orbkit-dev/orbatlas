//! ATL-55.8's blocks in the gallery: the manual page as the material (board `Main`'s description
//! step, board `Errors`' ERRORS filled on the page) and FreeBSD's page on demand (board `Errors`:
//! a page matched, and none). The sample content is libSceTiny's, written for the gallery: no text
//! of anybody's.

use egui::{Id, Ui};

use crate::blocks::freebsd_page::{FreebsdPage, FreebsdState, PageRow};
use crate::blocks::manual_page::{
    ManualPage, Own, Proposed, Pull, PullItem, Section as ManualSection, Stands,
};
use crate::blocks::Prose;
use crate::theme::SourceKind;

/// A paragraph of one line.
fn para(line: &str) -> Prose {
    Prose::Para(vec![line.into()])
}

fn section<'a>(
    title: &'a str,
    status: &'a str,
    stands: Stands,
    body: &'a [Prose],
) -> ManualSection<'a> {
    ManualSection {
        title,
        status,
        stands,
        body,
        lead: false,
        folded: None,
        proposed: None,
        pull: None,
        own: None,
        refusal: None,
    }
}

/// Board `Main`'s description step: the paragraphs to pull ticked, one left out and why.
pub fn description(ui: &mut Ui) -> Option<String> {
    let items = [
        PullItem {
            ticked: true,
            label: "1.",
            value: None,
            text: &[para(
                "The sceTinyTakesPath() function of the synthetic test module reads the first \
                   byte of path.",
            )],
            note: None,
            refused: None,
        },
        PullItem {
            ticked: true,
            label: "2.",
            value: None,
            text: &[para("A path that is empty reads its terminating byte.")],
            note: None,
            refused: None,
        },
        PullItem {
            ticked: false,
            label: "3.",
            value: None,
            text: &[para("About the variant taking a descriptor fd.")],
            note: Some("Left out: it names fd, which this function lacks."),
            refused: None,
        },
    ];
    let name = [para("sceTinyTakesPath - not described yet")];
    let synopsis = [
        para("#include <orbis/libSceTiny.h>"),
        para("int32_t sceTinyTakesPath(const char *path);"),
    ];
    let mut sections = vec![
        section("NAME", "comes with the description", Stands::Later, &name),
        section("SYNOPSIS", "✓ from the prototype", Stands::Done, &synopsis),
        section("DESCRIPTION", "fill this now", Stands::Now, &[]),
        section("RETURN VALUES", "not yet", Stands::Later, &[]),
        section("SEE ALSO", "not yet", Stands::Later, &[]),
    ];
    sections[1].lead = true;
    sections[2].pull = Some(Pull {
        title: Some("Pull from FreeBSD's sceTinyTakesPath(2)"),
        aside: None,
        note: None,
        columns: false,
        items: &items,
        more: None,
        warning: None,
        refused: &[],
    });
    sections[2].own = Some(Own::Text {
        label: "or write your own",
        value: "",
    });
    ManualPage::new(Id::new("gallery-manual"), &sections)
        .show(ui)
        .map(|a| format!("{a:?}"))
}

/// Board `Errors`: an errno-wrapper's ERRORS filled on the page, each error the value returned.
pub fn errors(ui: &mut Ui) -> Option<String> {
    let items = [
        PullItem {
            ticked: true,
            label: "EINVAL",
            value: Some("0x80020016"),
            text: &[para("The x argument is negative.")],
            note: None,
            refused: None,
        },
        PullItem {
            ticked: true,
            label: "EAGAIN",
            value: Some("0x80020023"),
            text: &[para("The synthetic module is busy.")],
            note: None,
            refused: None,
        },
        PullItem {
            ticked: false,
            label: "EFAULT",
            value: Some("0x8002000e"),
            text: &[para("The y argument points outside the process.")],
            note: Some("Left out: it names y, which this function lacks."),
            refused: None,
        },
    ];
    let fields = [("error", ""), ("when", "")];
    let mut sections = vec![
        section("RETURN VALUES", "fill this now", Stands::Now, &[]),
        section("ERRORS", "fill this now", Stands::Now, &[]),
    ];
    sections[0].proposed = Some(Proposed {
        title: "Written from the code",
        kind: SourceKind::Measured,
        text: "On failure it returns 0x80020000 | errno.",
        note: Some(
            "FreeBSD's RETURN VALUES is not offered here: Sony's function changes the value.",
        ),
    });
    sections[1].pull = Some(Pull {
        title: Some("Pull from FreeBSD's sceTinyErrnoWrapper(2)"),
        aside: None,
        note: Some(
            "The function returns 0x80020000 | errno, so each error is shown with the value a \
             caller gets back.",
        ),
        columns: true,
        items: &items,
        more: None,
        warning: Some((
            "not measured",
            "Which of these the console returns is unknown: the page says \"as FreeBSD lists \
             them\".",
        )),
        refused: &[],
    });
    sections[1].own = Some(Own::Add {
        label: "add one of your own",
        fields: &fields,
        button: "Add, with a source",
        why_not: None,
    });
    ManualPage::new(Id::new("gallery-manual-errors"), &sections)
        .hint(None)
        .show(ui)
        .map(|a| format!("{a:?}"))
}

/// Board `Errors`: FreeBSD's page on demand, its section for the step to pull from; and none
/// matching, with the two ways on.
pub fn freebsd(ui: &mut Ui) -> Option<String> {
    let text = [para(
        "The sceTinyErrnoWrapper() function returns x where it is not negative.",
    )];
    let rows = [
        PageRow {
            title: "NAME",
            aside: None,
            status: "yours comes from the description",
            pulled: false,
            step: false,
            button: None,
            text: &[],
        },
        PageRow {
            title: "SYNOPSIS",
            aside: None,
            status: "yours comes from the prototype",
            pulled: false,
            step: false,
            button: None,
            text: &[],
        },
        PageRow {
            title: "DESCRIPTION",
            aside: Some("1 paragraph"),
            status: "1 pulled",
            pulled: true,
            step: false,
            button: None,
            text: &text,
        },
        PageRow {
            title: "RETURN VALUES",
            aside: None,
            status: "not offered: Sony's differ",
            pulled: false,
            step: false,
            button: None,
            text: &[],
        },
        PageRow {
            title: "ERRORS",
            aside: Some("the list for this step"),
            status: "not pulled",
            pulled: false,
            step: true,
            button: Some("Pull into ERRORS"),
            text: &[],
        },
        PageRow {
            title: "LIBRARY, SEE ALSO",
            aside: None,
            status: "never pulled",
            pulled: false,
            step: false,
            button: None,
            text: &[],
        },
    ];
    let trees = [("FreeBSD 11", true), ("FreeBSD 9", false)];
    let mut out = None;
    ui.horizontal_top(|ui| {
        ui.allocate_ui(egui::vec2(420.0, f32::INFINITY), |ui| {
            if let Some(a) = FreebsdPage::new(
                Id::new("gallery-freebsd"),
                FreebsdState::Page {
                    name: "sceTinyErrnoWrapper(2)",
                    trees: &trees,
                    matches: Some("matches this function: its name"),
                    rows: &rows,
                },
            )
            .show(ui)
            {
                out = Some(format!("{a:?}"));
            }
        });
        ui.allocate_ui(egui::vec2(420.0, f32::INFINITY), |ui| {
            if let Some(a) = FreebsdPage::new(
                Id::new("gallery-freebsd-none"),
                FreebsdState::None {
                    why: "No page describes a function that takes these arguments and is \
                          reached this way.",
                    how: Some(
                        "The tool matches by what the code does and by the name, and no page \
                         of the pinned FreeBSD trees fits either.",
                    ),
                    page: "random(4)",
                    source: Some(crate::blocks::SourceRow {
                        kind: Some(crate::theme::SourceKind::You),
                        text: "code you read, libSceTiny.sprx 0x0",
                        required: true,
                        open: false,
                    }),
                    refusal: None,
                },
            )
            .show(ui)
            {
                out = Some(format!("{a:?}"));
            }
        });
    });
    out
}
