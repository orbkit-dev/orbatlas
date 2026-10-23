//! ATL-55.8: the manual page's and FreeBSD's page's blocks from hand-written view models, with no
//! project, no recording and no Atlas. The ManualPage returns a tick, a text typed and an Add, and
//! fills in place only the sections the step fills; the FreebsdPage reads a section in place on a
//! click, returns its button's pull, and where no page matches offers the two ways on, Use it held
//! until a page is typed and its source is complete. Every check with its control.

use atlas_ui::blocks::freebsd_page::{self as fp, FreebsdAction, FreebsdState, PageRow};
use atlas_ui::blocks::manual_page::{
    self as mp, ManualAction, Own, Pull, PullItem, Section, Stands,
};
use atlas_ui::blocks::{FreebsdPage, ManualPage};
use atlas_ui::gallery::prepare;
use egui::accesskit::Role;
use egui::Id;
use egui_kittest::kittest::{NodeT, Queryable};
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

/// What the page did, and whether its step's section is the step's.
struct Page {
    did: Vec<ManualAction>,
    now: bool,
}

fn page(now: bool) -> Harness<'static, Page> {
    harness(
        (520.0, 700.0),
        Page {
            did: Vec::new(),
            now,
        },
        |ui, s| {
            let items = [
                PullItem {
                    ticked: true,
                    label: "1.",
                    value: None,
                    text: &[atlas_ui::blocks::Prose::Para(vec![
                        "The first paragraph.".into()
                    ])],
                    note: None,
                    refused: None,
                },
                PullItem {
                    ticked: false,
                    label: "2.",
                    value: None,
                    text: &[atlas_ui::blocks::Prose::Para(vec!["About fd.".into()])],
                    note: Some("Left out: it names fd, which this function lacks."),
                    refused: None,
                },
            ];
            let body = [atlas_ui::blocks::Prose::Para(vec!["Not described.".into()])];
            let sections = [Section {
                title: "DESCRIPTION",
                status: if s.now { "fill this now" } else { "not yet" },
                stands: if s.now { Stands::Now } else { Stands::Later },
                body: &body,
                lead: false,
                folded: None,
                proposed: None,
                pull: Some(Pull {
                    title: Some("Pull from FreeBSD's x(2)"),
                    aside: None,
                    note: None,
                    columns: false,
                    items: &items,
                    more: None,
                    warning: None,
                    refused: &[],
                }),
                own: Some(Own::Text {
                    label: "or write your own",
                    value: "",
                }),
                refusal: None,
            }];
            if let Some(a) = ManualPage::new(Id::new("page"), &sections).show(ui) {
                s.did.push(a);
            }
        },
    )
}

#[test]
fn the_step_s_section_is_filled_in_place_and_says_what_was_done() {
    let mut h = page(true);
    assert!(has(&h, &mp::section_label("DESCRIPTION")));
    assert!(has(&h, mp::HINT));
    assert!(h
        .query_all_by_label_contains("Left out: it names fd")
        .next()
        .is_some());
    h.get_by_role_and_label(Role::CheckBox, &mp::tick_label("DESCRIPTION", "2."))
        .click();
    h.run_steps(2);
    assert_eq!(
        h.state().did,
        vec![ManualAction::Tick {
            section: 0,
            item: 1,
            ticked: true
        }]
    );
    let own = mp::own_label("DESCRIPTION", "or write your own");
    h.get_by_role_and_label(Role::TextInput, &own).click();
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, &own)
        .type_text("mine");
    h.run_steps(2);
    assert!(h.state().did.iter().any(
        |a| matches!(a, ManualAction::Typed { section: 0, field: 0, text } if text == "mine")
    ));
    // Control: the section of a later step shows its text, and nothing to pull or type.
    let h = page(false);
    assert!(has(&h, "Not described."));
    assert!(h
        .query_by_role_and_label(Role::CheckBox, &mp::tick_label("DESCRIPTION", "1."))
        .is_none());
    assert!(!has(&h, mp::HINT));
}

/// What the panel did.
struct Panel {
    did: Vec<FreebsdAction>,
    matched: bool,
    typed: String,
}

fn panel(matched: bool, typed: &str) -> Harness<'static, Panel> {
    harness(
        (420.0, 700.0),
        Panel {
            did: Vec::new(),
            matched,
            typed: typed.into(),
        },
        |ui, s| {
            let text = [atlas_ui::blocks::Prose::Para(vec![
                "The text of the section.".into(),
            ])];
            let rows = [
                PageRow {
                    title: "DESCRIPTION",
                    aside: Some("1 paragraph"),
                    status: "not pulled",
                    pulled: false,
                    step: false,
                    button: None,
                    text: &text,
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
            ];
            let trees = [("FreeBSD 11", true)];
            let typed = s.typed.clone();
            let state = if s.matched {
                FreebsdState::Page {
                    name: "x(2)",
                    trees: &trees,
                    matches: Some("matches this function: its name"),
                    rows: &rows,
                }
            } else {
                FreebsdState::None {
                    why: "No page describes it.",
                    how: None,
                    page: &typed,
                    source: Some(atlas_ui::blocks::SourceRow {
                        kind: Some(atlas_ui::theme::SourceKind::You),
                        text: "synthetic code",
                        required: true,
                        open: false,
                    }),
                    refusal: None,
                }
            };
            if let Some(a) = FreebsdPage::new(Id::new("panel"), state).show(ui) {
                if let FreebsdAction::Typed(t) = &a {
                    s.typed = t.clone();
                }
                s.did.push(a);
            }
        },
    )
}

#[test]
fn freebsd_s_page_reads_a_section_in_place_and_pulls_the_step_s() {
    let mut h = panel(true, "");
    assert!(has(&h, "FreeBSD's page: x(2)"));
    assert!(has(&h, fp::REFERENCE));
    assert!(!has(&h, "The text of the section."));
    h.get_by_label(&fp::row_label("DESCRIPTION")).click();
    h.run_steps(2);
    assert!(has(&h, "The text of the section."), "not read in place");
    h.get_by_role_and_label(Role::Button, "Pull into ERRORS")
        .click();
    h.run_steps(2);
    assert_eq!(h.state().did, vec![FreebsdAction::Pull(1)]);
    h.get_by_role_and_label(Role::Button, fp::BACK).click();
    h.run_steps(2);
    assert_eq!(h.state().did.last(), Some(&FreebsdAction::Back));
    // Control: a row not the step's has no button, only its status.
    assert!(h
        .query_all_by_role_and_label(Role::Button, "Pull into DESCRIPTION")
        .next()
        .is_none());
}

#[test]
fn where_no_page_matches_the_two_ways_on_are_offered() {
    let mut h = panel(false, "");
    assert!(has(&h, "none matches"));
    assert!(has(&h, fp::WRITE) && has(&h, fp::POINT));
    // Use it is held until a page is typed.
    let use_it = h.get_by_role_and_label(Role::Button, fp::USE_IT);
    assert!(use_it.accesskit_node().is_disabled());
    h.get_by_role_and_label(Role::Button, fp::OPEN_MANUAL)
        .click();
    h.run_steps(2);
    assert_eq!(h.state().did, vec![FreebsdAction::Write]);
    // Control: a page typed, Use it is pressed.
    let mut h = panel(false, "random(4)");
    let use_it = h.get_by_role_and_label(Role::Button, fp::USE_IT);
    assert!(!use_it.accesskit_node().is_disabled());
    use_it.click();
    h.run_steps(2);
    assert_eq!(h.state().did, vec![FreebsdAction::UseIt]);
}

/// The section drawn from `markdown` (mandoc's, under a heading), and the rects of its lines.
fn drawn(markdown: &'static str) -> Harness<'static, ()> {
    harness((520.0, 600.0), (), move |ui, _| {
        let lines: Vec<&str> = markdown.lines().collect();
        let body = atlas_ui::blocks::prose::of_markdown(&lines);
        let sections = [Section {
            title: "ERRORS",
            status: "✓ filled",
            stands: Stands::Done,
            body: &body,
            lead: false,
            folded: None,
            proposed: None,
            pull: None,
            own: None,
            refusal: None,
        }];
        ManualPage::new(Id::new("page"), &sections).show(ui);
    })
}

/// The owner's sceKernelUnlink (ATL-55.8 follow-up, "we lose the formatting"): a tagged list
/// (`.Bl -tag`), as mandoc 1.14.6 writes it to Markdown, is drawn an entry at a time, each tag on
/// its own line and its text set in under it, and the paragraph after the list is a paragraph of
/// its own. The control: the same entries flattened into one paragraph are drawn as one line of
/// text, no tag on a line of its own.
#[test]
fn a_tagged_list_is_drawn_entry_by_entry_its_text_set_in() {
    const LIST: &str = "On failure it returns one of these\n(*orbis/kernel\\_error.h*):\n\n\
                        `ORBIS_KERNEL_ERROR_ENOTDIR` (0x80020014)\n\n\
                        > A component of the path prefix is not a directory.\n\n\
                        `ORBIS_KERNEL_ERROR_EISDIR` (0x80020015)\n\n\
                        > The named file is a directory.\n\n\
                        The 2 entries above are FreeBSD's.\n";
    let h = drawn(LIST);
    let rect = |label: &str| {
        h.query_all_by_label(label)
            .next()
            .unwrap_or_else(|| panic!("{label:?} is not drawn alone"))
            .rect()
    };
    let lead = rect("On failure it returns one of these (orbis/kernel_error.h):");
    let tag = rect("ORBIS_KERNEL_ERROR_ENOTDIR (0x80020014)");
    let text = rect("A component of the path prefix is not a directory.");
    let next = rect("ORBIS_KERNEL_ERROR_EISDIR (0x80020015)");
    let after = rect("The 2 entries above are FreeBSD's.");
    assert!(tag.top() > lead.bottom() && text.top() >= tag.bottom());
    assert!(
        text.left() > tag.left() + 10.0,
        "the text is set in: {text:?} {tag:?}"
    );
    assert_eq!(tag.left(), next.left());
    assert_eq!(
        after.left(),
        lead.left(),
        "the paragraph after the list is not set in"
    );
    assert!(next.top() > text.bottom() && after.top() > next.bottom());
    // Control: flattened, as the page was read before, it is one paragraph.
    const FLAT: &str = "On failure it returns one of these\n\
                        `ORBIS_KERNEL_ERROR_ENOTDIR` (0x80020014)\n\
                        A component of the path prefix is not a directory.\n";
    let h = drawn(FLAT);
    assert!(!has(&h, "ORBIS_KERNEL_ERROR_ENOTDIR (0x80020014)"));
    assert!(has(
        &h,
        "On failure it returns one of these ORBIS_KERNEL_ERROR_ENOTDIR (0x80020014) A component of \
         the path prefix is not a directory."
    ));
}

/// Two paragraphs (`.Pp`), a display (`.Bd -literal`) and SYNOPSIS (`.In` twice, `.Ft`, `.Fn`) as
/// mandoc writes them: the paragraphs a space apart, the display's lines as written, the includes
/// together with no space between them. The control: lines of one paragraph sit closer than two
/// paragraphs do.
#[test]
fn paragraphs_a_display_and_a_synopsis_keep_mandoc_s_structure() {
    const PAGE: &str = "**#include &lt;orbis/a.h>**  \n**#include &lt;orbis/b.h>**\n\n\
                        *int*  \n**f**(*char \\*path*);\n\n\
                        The first paragraph.\n\nThe second.\n\n\
                        \tint x = 1;\n\t  f(x);\n";
    let h = drawn(PAGE);
    let rect = |label: &str| {
        h.query_all_by_label(label)
            .next()
            .unwrap_or_else(|| panic!("{label:?} is not drawn alone"))
            .rect()
    };
    let a = rect("#include <orbis/a.h>");
    let b = rect("#include <orbis/b.h>");
    let int = rect("int");
    let f = rect("f(char *path);");
    let one = rect("The first paragraph.");
    let two = rect("The second.");
    let x = rect("int x = 1;");
    let fx = rect("  f(x);");
    let within = b.top() - a.bottom();
    let between = two.top() - one.bottom();
    assert!(within < between, "{within} {between}");
    assert!(
        int.top() - b.bottom() > within,
        "a space before the prototype"
    );
    assert!(f.top() >= int.bottom());
    assert!(x.top() > two.bottom() && fx.top() >= x.bottom());
    // Control: one paragraph's lines are not held apart.
    let h = drawn("The first\nparagraph.\n");
    assert!(has(&h, "The first paragraph."));
}

/// The owner's unlink(2) (ATL-55.8 follow-up): a paragraph offered for pulling that holds a list
/// (`.Bl -tag` with AT_REMOVEDIR), as mandoc writes it to Markdown, is drawn beside its checkbox
/// with the structure mandoc gives it: the tag on a line of its own, its text set in under it.
/// The control: the paragraph's lines joined, as the checkbox's text was before, draw no tag
/// alone.
#[test]
fn a_paragraph_offered_for_pulling_keeps_its_list() {
    const PARA: &str = "The\n*flag*\nargument may include:\n\n\
                        `AT_REMOVEDIR`\n\n\
                        > Remove the directory entry instead.\n";
    let lines: Vec<&str> = PARA.lines().collect();
    let structured = atlas_ui::blocks::prose::of_markdown(&lines);
    let flat = vec![atlas_ui::blocks::Prose::Para(vec![
        "The flag argument may include: AT_REMOVEDIR Remove the directory entry instead.".into(),
    ])];
    let offered = |text: Vec<atlas_ui::blocks::Prose>| {
        harness((520.0, 500.0), text, |ui, text| {
            let items = [PullItem {
                ticked: true,
                label: "3.",
                value: None,
                text,
                note: None,
                refused: None,
            }];
            let sections = [Section {
                title: "DESCRIPTION",
                status: "fill this now",
                stands: Stands::Now,
                body: &[],
                lead: false,
                folded: None,
                proposed: None,
                pull: Some(Pull {
                    title: Some("Pull from FreeBSD's x(2)"),
                    aside: None,
                    note: None,
                    columns: false,
                    items: &items,
                    more: None,
                    warning: None,
                    refused: &[],
                }),
                own: None,
                refusal: None,
            }];
            ManualPage::new(Id::new("page"), &sections).show(ui);
        })
    };
    let h = offered(structured);
    let rect = |label: &str| {
        h.query_all_by_label(label)
            .next()
            .unwrap_or_else(|| panic!("{label:?} is not drawn alone"))
            .rect()
    };
    let lead = rect("The flag argument may include:");
    let tag = rect("AT_REMOVEDIR");
    let text = rect("Remove the directory entry instead.");
    let label = rect("3.");
    assert!(tag.top() > lead.bottom() && text.top() >= tag.bottom());
    assert!(text.left() > tag.left() + 10.0, "set in: {text:?} {tag:?}");
    assert!(lead.left() > label.right(), "beside its label");
    // Control: joined, no tag is drawn alone.
    let h = offered(flat);
    assert!(!has(&h, "AT_REMOVEDIR"));
}
