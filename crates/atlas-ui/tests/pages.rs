//! ATL-2.7, ATL-55.8: the page reader and FreeBSD's page on demand over atlas-fake's recording of
//! atlas-app over tiny.c (ATL-5.10b), by accessibility label. The reader, in the evidence column's
//! place where an evidence entry leads to a page, follows its links in the view and back, draws a
//! link inside a blockquote in the link colour, and selects text across paragraphs and copies it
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
/// its SEE ALSO links FreeBSD's page, inside a blockquote.
fn with_manual() -> Recording {
    let mut r = tiny();
    r.pages.retain(|p| p.page != page("sceTinyTakesPath", "3"));
    r.pages.push(ManualPage {
        page: page("sceTinyTakesPath", "3"),
        from: "planted by the test".into(),
        markdown: "SCETINYTAKESPATH(3) - Library Functions Manual\n\n# NAME\n\n\
                   **sceTinyTakesPath** - not described\n\n# SEE ALSO\n\n\
                   > [sceTinyTakesPath(2)](man:sceTinyTakesPath.2)\n\
                   > is FreeBSD's page for the function.\n"
            .into(),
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
fn the_reader_follows_its_links_in_the_view_and_back() {
    let mut h = read(with_manual(), page("sceTinyTakesPath", "3"));
    assert_eq!(h.state().freebsd.page, page("sceTinyTakesPath", "3"));
    assert!(has(&h, "sceTinyTakesPath(3)"));
    click(&mut h, "sceTinyTakesPath(2)");
    assert_eq!(h.state().freebsd.page, page("sceTinyTakesPath", "2"));
    assert!(h
        .query_all_by_label_contains("a synthetic function of the fixtures")
        .next()
        .is_some());
    click(&mut h, atlas_ui::views::manual::BACK);
    assert_eq!(h.state().freebsd.page, page("sceTinyTakesPath", "3"));
    // Control: Back to the evidence puts the evidence back, and the reader is gone.
    click(&mut h, "Back to the evidence");
    assert!(!has(&h, atlas_ui::views::manual::BACK));
    assert!(has(&h, "Evidence"));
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

/// How many pixels in the rect of the first node labelled `label` are near the link colour.
fn link_pixels(h: &mut Harness<'_, AtlasUi>, label: &str) -> usize {
    let rect = h.get_by_label(label).rect();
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
    let mut h = read(with_manual(), page("sceTinyTakesPath", "3"));
    let drawn = link_pixels(&mut h, "sceTinyTakesPath(2)");
    assert!(
        drawn > 20,
        "the quoted link has {drawn} pixels of the link colour"
    );
    shot(&mut h, "manual-quote");
    // Control: the quote drawn by egui_commonmark, as the spike had it: the link is weak.
    let mut h = read(with_manual(), page("sceTinyTakesPath", "3"));
    h.state_mut().freebsd.own_quotes = false;
    h.run_steps(3);
    let weak = link_pixels(&mut h, "sceTinyTakesPath(2)");
    assert!(weak < drawn / 4, "the control's link has {weak} of {drawn}");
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
