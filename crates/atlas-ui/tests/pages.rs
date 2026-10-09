//! ATL-2.7: the manual view and FreeBSD's page view over atlas-fake's recording of atlas-app over
//! tiny.c (ATL-5.10b), by accessibility label: each follows the function selected to its page, its
//! links are followed in the view and back, a link inside a blockquote is drawn in the link
//! colour, and the text is selected across paragraphs and copied as it is shown. Every check is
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
fn the_manual_view_follows_the_function_and_its_links_lead_in_the_view_and_back() {
    let mut h = open(with_manual(), Tab::Manual);
    assert_eq!(h.state().manual.page, page("sceTinyTakesPath", "3"));
    assert!(has(&h, "sceTinyTakesPath(3)"));
    click(&mut h, "sceTinyTakesPath(2)");
    assert_eq!(h.state().manual.page, page("sceTinyTakesPath", "2"));
    assert!(h
        .query_all_by_label_contains("a synthetic function of the fixtures")
        .next()
        .is_some());
    click(&mut h, "← back");
    assert_eq!(h.state().manual.page, page("sceTinyTakesPath", "3"));
    // Control: a function no manual page is written for says so and goes to none.
    let mut r = tiny();
    let i = paged(&r);
    r.function_pages[i].manual = None;
    let h = open(r, Tab::Manual);
    assert!(has(&h, "no manual page is written for this function yet"));
    assert_eq!(h.state().manual.page, page("unlink", "2"));
}

#[test]
fn freebsd_s_page_view_shows_the_page_matched_for_the_function() {
    let mut h = open(tiny(), Tab::Freebsd);
    assert_eq!(h.state().freebsd.page, page("sceTinyTakesPath", "2"));
    assert!(h
        .query_all_by_label_contains("a synthetic function of the fixtures")
        .next()
        .is_some());
    shot(&mut h, "freebsd-page");
    // Control: a function no page is matched for stays where it was.
    let mut r = tiny();
    let i = paged(&r);
    r.function_pages[i].freebsd = None;
    let h = open(r, Tab::Freebsd);
    assert!(has(&h, "no FreeBSD page is matched for this function"));
    assert_eq!(h.state().freebsd.page, page("unlink", "2"));
}

/// How many pixels in the rect of the first node labelled `label` are near the link colour.
fn link_pixels(h: &mut Harness<'_, AtlasUi>, label: &str) -> usize {
    let rect = h.get_by_label(label).rect();
    let ppp = h.ctx.pixels_per_point();
    let image = h.render().expect("wgpu renders the page");
    let link = h.state().theme.teal; // the boards' link colour (ATL-55.6)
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
    let mut h = open(with_manual(), Tab::Manual);
    let drawn = link_pixels(&mut h, "sceTinyTakesPath(2)");
    assert!(
        drawn > 20,
        "the quoted link has {drawn} pixels of the link colour"
    );
    shot(&mut h, "manual-quote");
    // Control: the quote drawn by egui_commonmark, as the spike had it: the link is weak.
    let mut h = open(with_manual(), Tab::Manual);
    h.state_mut().manual.own_quotes = false;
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
    let mut h = open(tiny(), Tab::Freebsd);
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
    let mut h = open(tiny(), Tab::Freebsd);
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
    // Control: a page not recorded offers nothing to copy.
    let mut r = tiny();
    r.pages.clear();
    let h = open(r, Tab::Freebsd);
    assert!(h
        .query_by_role_and_label(Role::Button, "Copy the page")
        .is_none());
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
