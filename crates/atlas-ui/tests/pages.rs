//! ATL-2.7, ATL-55.8: the page reader and FreeBSD's page on demand over atlas-fake's recording of
//! atlas-app over tiny.c (ATL-5.10b), by accessibility label. The reader, in the evidence column's
//! place where an evidence entry leads to a page, follows its links (an inline `.Xr` and SEE ALSO's) in
//! the view and back, draws a tag list with its text set in, a link inside a blockquote in the link
//! colour (ATL-55.13 follow-up: the reader draws through Prose), and selects text across paragraphs and copies it
//! as it is shown. FreeBSD's page on demand (board `Errors`) shows the page matched, section by
//! section, a click reading one in place, and where none matches the two ways on. Every check is
//! paired with a control.

mod support;

use atlas_api::{FunctionId, FunctionPages, ManualPage, PageId};
use atlas_fake::{Fake, Recording};
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::{Event, Modifiers, OutputCommand, PointerButton, Pos2};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{harness_of, has, press_at, shot};

fn tiny() -> Recording {
    Fake::tiny().recording().clone()
}

/// The pages of the function the synthetic FreeBSD page is written for: sceTinyTakesPath's.
fn paged(r: &Recording) -> usize {
    r.function_pages
        .iter()
        .position(|p| p.function.function == TAKES_PATH)
        .expect("sceTinyTakesPath's pages are recorded")
}

/// sceTinyTakesPath's NID.
const TAKES_PATH: &str = "MJ0kZzetO8g";

/// The function the synthetic FreeBSD page is written for: sceTinyTakesPath.
fn takes_path(r: &Recording) -> FunctionId {
    r.function_pages[paged(r)].function.clone()
}

fn page(name: &str, section: &str) -> PageId {
    PageId {
        name: name.into(),
        section: section.into(),
    }
}

/// The tiny recording with the manual page of sceTinyTakesPath replaced by one the test plants:
/// its DESCRIPTION links another page in the middle of a line (an inline `.Xr`), its ERRORS is a
/// tag list (`.Bl -tag`), and its SEE ALSO links FreeBSD's page, inside a blockquote.
fn with_manual() -> Recording {
    planted(PLANTED)
}

/// mandoc's Markdown of the planted page, as `-T markdown` writes it.
const PLANTED: &str = "SCETINYTAKESPATH(3) - Library Functions Manual\n\n# NAME\n\n\
                       **sceTinyTakesPath** - not described\n\n# DESCRIPTION\n\n\
                       It fails as\n[sceTinyErrnoWrapper(2)](man:sceTinyErrnoWrapper.2)\n\
                       does, never more.\n\n# ERRORS\n\n\\[`EINVAL`]\n\n\
                       > The path argument is empty.\n\n\\[`EFAULT`]\n\n\
                       > The path argument points outside the process.\n\n# SEE ALSO\n\n\
                       > [sceTinyTakesPath(2)](man:sceTinyTakesPath.2)\n\
                       > is FreeBSD's page for the function.\n";

/// The tiny recording with the manual page of sceTinyTakesPath replaced by `markdown`.
fn planted(markdown: &str) -> Recording {
    let mut r = tiny();
    r.pages.retain(|p| p.page != page("sceTinyTakesPath", "3"));
    r.pages.push(ManualPage {
        page: page("sceTinyTakesPath", "3"),
        from: "planted by the test".into(),
        markdown: markdown.into(),
        trees: Vec::new(),
    });
    let i = paged(&r);
    r.function_pages[i].manual = Some(page("sceTinyTakesPath", "3"));
    r
}

fn open(r: Recording, tab: Tab) -> Harness<'static, AtlasUi> {
    let function = takes_path(&r);
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    app.show_tab(tab);
    app.sel.function = Some(function);
    let mut h = harness_of(app);
    h.run_steps(3);
    h
}

/// The reader on `page`, as an evidence entry leads to it: in the evidence column's place.
fn read(r: Recording, page: PageId) -> Harness<'static, AtlasUi> {
    let mut h = open(r, Tab::Steps);
    h.state_mut().sel.page = Some(page);
    h.run_steps(4);
    h
}

fn click(h: &mut Harness<'_, AtlasUi>, label: &str) {
    h.query_all_by_label(label)
        .next()
        .unwrap_or_else(|| panic!("no {label:?} drawn"))
        .click();
    h.run_steps(3);
}

fn copied(h: &Harness<'_, AtlasUi>) -> Option<String> {
    h.output()
        .platform_output
        .commands
        .iter()
        .find_map(|c| match c {
            OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        })
}

#[test]
fn freebsd_s_page_on_demand_shows_the_page_matched_section_by_section() {
    let mut h = open(tiny(), Tab::Freebsd);
    assert!(has(&h, "FreeBSD's page: sceTinyTakesPath(2)"), "the title");
    assert!(has(&h, "a reference, never edited"));
    for row in [
        "FreeBSD's NAME",
        "FreeBSD's SYNOPSIS",
        "FreeBSD's DESCRIPTION",
    ] {
        assert!(has(&h, row), "{row}");
    }
    // A section is read in place by a click on it (the manual page beside it shows the paragraph
    // to pull too).
    let shown = |h: &Harness<'_, AtlasUi>| {
        h.query_all_by_label_contains("reads the first byte")
            .count()
    };
    let before = shown(&h);
    click(&mut h, "FreeBSD's DESCRIPTION");
    assert_eq!(before + 1, shown(&h));
    shot(&mut h, "freebsd-page");
    // Control: a function no page is matched for says none matches, and offers the two ways on.
    let mut r = tiny();
    let f = takes_path(&r);
    let i = paged(&r);
    r.function_pages[i].freebsd = None;
    for (g, c) in &mut r.function_views.carries {
        if *g == f {
            if let Ok(c) = c {
                c.matched = None;
            }
        }
    }
    let h = open(r, Tab::Freebsd);
    assert!(has(&h, "none matches"));
    assert!(has(&h, "Write the sections yourself"));
    assert!(has(&h, "Point at a page yourself"));
    assert!(!has(&h, "FreeBSD's DESCRIPTION"));
}

#[test]
fn the_reader_follows_its_links_in_the_view_and_back() {
    let mut h = read(with_manual(), page("sceTinyTakesPath", "3"));
    assert_eq!(h.state().freebsd.page, page("sceTinyTakesPath", "3"));
    assert!(has(&h, "sceTinyTakesPath(3)"));
    // An inline link, in the middle of DESCRIPTION's paragraph: a link of its own over the line.
    assert!(has(
        &h,
        "It fails as sceTinyErrnoWrapper(2) does, never more."
    ));
    let link = h.get_by_role_and_label(Role::Link, "sceTinyErrnoWrapper(2)");
    let line = h
        .get_by_label("It fails as sceTinyErrnoWrapper(2) does, never more.")
        .rect();
    assert!(
        line.contains_rect(link.rect()) && link.rect().area() < line.area() / 2.0,
        "{line:?} {:?}",
        link.rect()
    );
    link.click();
    h.run_steps(3);
    assert_eq!(h.state().freebsd.page, page("sceTinyErrnoWrapper", "2"));
    assert!(has(&h, "sceTinyErrnoWrapper(2)"));
    click(&mut h, atlas_ui::views::manual::BACK);
    assert_eq!(h.state().freebsd.page, page("sceTinyTakesPath", "3"));
    // SEE ALSO's link, inside a blockquote.
    h.get_by_role_and_label(Role::Link, "sceTinyTakesPath(2)")
        .click();
    h.run_steps(3);
    assert_eq!(h.state().freebsd.page, page("sceTinyTakesPath", "2"));
    assert!(h
        .query_all_by_label_contains("a synthetic function of the fixtures")
        .next()
        .is_some());
    click(&mut h, atlas_ui::views::manual::BACK);
    assert_eq!(h.state().freebsd.page, page("sceTinyTakesPath", "3"));
    // Control: a click on the line beside the link, not on it, goes nowhere.
    let line = h
        .get_by_label("It fails as sceTinyErrnoWrapper(2) does, never more.")
        .rect();
    press_at(&mut h, line.left_top() + egui::vec2(4.0, 4.0));
    h.run_steps(2);
    assert_eq!(h.state().freebsd.page, page("sceTinyTakesPath", "3"));
    // Control: links off, the same words are no link and nothing is followed.
    h.state_mut().freebsd.links = false;
    h.run_steps(3);
    assert!(h
        .query_by_role_and_label(Role::Link, "sceTinyErrnoWrapper(2)")
        .is_none());
    // Control: Back to the evidence puts the evidence back, and the reader is gone.
    click(&mut h, "Back to the evidence");
    assert!(!has(&h, atlas_ui::views::manual::BACK));
    assert!(has(&h, "Evidence"));
}

#[test]
fn the_reader_draws_a_tag_list_its_text_set_in_under_each_tag() {
    let mut h = read(with_manual(), page("sceTinyTakesPath", "3"));
    let tag = h.get_by_label("[EINVAL]").rect();
    let text = h.get_by_label("The path argument is empty.").rect();
    let next = h.get_by_label("[EFAULT]").rect();
    assert!(text.top() >= tag.bottom(), "{tag:?} {text:?}");
    assert!(text.left() > tag.left() + 10.0, "set in: {tag:?} {text:?}");
    assert!(next.top() > text.bottom() && (next.left() - tag.left()).abs() < 1.0);
    shot(&mut h, "reader-tags");
    // Control: the same entries with their quotes taken away are paragraphs one under another,
    // none set in.
    let flat = PLANTED.replace("> The path", "The path");
    let h = read(planted(&flat), page("sceTinyTakesPath", "3"));
    let tag = h.get_by_label("[EINVAL]").rect();
    let text = h.get_by_label("The path argument is empty.").rect();
    assert!((text.left() - tag.left()).abs() < 1.0, "{tag:?} {text:?}");
}

/// How many pixels in `rect` are near the link colour.
fn link_pixels(h: &mut Harness<'_, AtlasUi>, rect: egui::Rect) -> usize {
    let ppp = h.ctx.pixels_per_point();
    let image = h.render().expect("wgpu renders the page");
    let link = h.state().theme.colour.teal; // the boards' link colour (ATL-55.6)
    let near = |a: u8, b: u8| a.abs_diff(b) < 40;
    let mut n = 0;
    for y in (rect.top() * ppp) as u32..(rect.bottom() * ppp) as u32 {
        for x in (rect.left() * ppp) as u32..(rect.right() * ppp) as u32 {
            if x >= image.width() || y >= image.height() {
                continue;
            }
            let p = image.get_pixel(x, y).0;
            if near(p[0], link.r()) && near(p[1], link.g()) && near(p[2], link.b()) {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn a_link_inside_a_blockquote_is_drawn_in_the_link_colour() {
    let quoted = "sceTinyTakesPath(2) is FreeBSD's page for the function.";
    let mut h = read(with_manual(), page("sceTinyTakesPath", "3"));
    let rect = h.get_by_label(quoted).rect();
    let drawn = link_pixels(&mut h, rect);
    assert!(
        drawn > 20,
        "the quoted link has {drawn} pixels of the link colour"
    );
    shot(&mut h, "manual-quote");
    // Control: links off, the link is drawn as the text around it.
    let mut h = read(with_manual(), page("sceTinyTakesPath", "3"));
    h.state_mut().freebsd.links = false;
    h.run_steps(3);
    let rect = h.get_by_label(quoted).rect();
    let plain = link_pixels(&mut h, rect);
    assert!(
        plain < drawn / 4,
        "the control's link has {plain} of {drawn}"
    );
}

/// A press at `from`, a drag to `to` and a release there.
fn drag(h: &mut Harness<'_, AtlasUi>, from: Pos2, to: Pos2) {
    h.hover_at(from);
    h.event(Event::PointerButton {
        pos: from,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::default(),
    });
    h.run_steps(1);
    for i in 1..=4 {
        h.hover_at(from + (to - from) * (i as f32 / 4.0));
        h.run_steps(1);
    }
    h.event(Event::PointerButton {
        pos: to,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::default(),
    });
    h.run_steps(2);
}

fn copy(h: &mut Harness<'_, AtlasUi>) {
    h.event(Event::Copy);
    h.step();
}

#[test]
fn a_page_s_text_is_selected_across_paragraphs_and_copied_as_shown() {
    let mut h = read(tiny(), page("sceTinyTakesPath", "2"));
    let end = h.get_by_label("It returns that byte plus five.").rect();
    let to = end.right_center();
    // The page's own heading: the result beside it (its manual page rendered) has one too.
    let from = h
        .query_all_by_label("DESCRIPTION")
        .map(|n| n.rect())
        .min_by(|a, b| {
            (a.left() - end.left())
                .abs()
                .total_cmp(&(b.left() - end.left()).abs())
        })
        .expect("the page's DESCRIPTION")
        .left_center()
        + egui::vec2(1.0, 0.0);
    drag(&mut h, from, to);
    copy(&mut h);
    let text = copied(&h).expect("the selection was copied");
    assert!(text.contains("DESCRIPTION"), "{text:?}");
    assert!(text.contains("RETURN VALUES"), "{text:?}");
    assert!(text.contains("plus five"), "{text:?}");
    // Control: a click alone selects across nothing: egui copies the one label clicked, never
    // the paragraphs after it.
    let mut h = read(tiny(), page("sceTinyTakesPath", "2"));
    press_at(&mut h, from);
    copy(&mut h);
    let one = copied(&h).unwrap_or_default();
    assert!(!one.contains("plus five"), "{one:?}");
    assert!(!one.contains("RETURN VALUES"), "{one:?}");
}

#[test]
fn copy_the_page_copies_its_text_without_markup() {
    let mut h = open(tiny(), Tab::Freebsd);
    h.get_by_role_and_label(Role::Button, "Copy the page")
        .click();
    h.step();
    let text = copied(&h).expect("the page was copied");
    assert!(text.contains("SCETINYTAKESPATH(2) - System Calls Manual"));
    assert!(text.contains("sceTinyTakesPath - a synthetic function"));
    assert!(!text.contains("**"), "{text:?}");
    // Control: a page not recorded copies nothing.
    let mut r = tiny();
    r.pages.clear();
    let mut h = open(r, Tab::Freebsd);
    if let Some(b) = h.query_by_role_and_label(Role::Button, "Copy the page") {
        b.click();
        h.step();
    }
    assert_eq!(None, copied(&h));
}

#[test]
fn a_function_s_pages_are_asked_of_the_api() {
    // The pages the views follow are atlas-api's answer, not the view's guess.
    let r = with_manual();
    let fake = Fake::new(r.clone());
    use atlas_api::Atlas;
    let pages = fake
        .pages_of(fake.revision(), &takes_path(&r))
        .expect("recorded");
    assert_eq!(
        pages,
        FunctionPages {
            function: takes_path(&r),
            manual: Some(page("sceTinyTakesPath", "3")),
            freebsd: Some(page("sceTinyTakesPath", "2")),
        }
    );
    // Control: a function with none recorded is not guessed.
    let other = r.functions[0].0.clone();
    assert!(fake.pages_of(fake.revision(), &other).is_err());
}
