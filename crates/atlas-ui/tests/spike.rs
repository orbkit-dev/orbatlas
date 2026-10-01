//! ATL-1: atlas-ui driven over atlas-fake's recording by accessibility labels. Every check is paired
//! with a control that shows it failing when what it tests is taken away.
//!
//! The recording holds Sony's code as decompiled C and lives under ~/.cache/orbatlas-spike; a test
//! that finds it missing fails and says how to make it. So do the screenshots, in its shots/.

mod support;

use std::collections::HashMap;

use atlas_api::{CallAt, CallCard, LocalId, PageId, Subject, TokenAt};
use atlas_ui::views::code::MenuClosing;
use atlas_ui::AtlasUi;
use egui::accesskit::Role;
use egui::{Event, Key, Modifiers, Pos2};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{app, harness, has, press_at, right_click, shot, OUTSIDE};

/// The C scrolled by the wheel, as a person scrolls it, until the first token labelled `label`
/// is drawn whole in the view; whether it is.
fn into_view(h: &mut Harness<'_, AtlasUi>, label: &str) -> bool {
    for _ in 0..40 {
        let shown = visible(h);
        let whole = h
            .query_all_by_label(label)
            .next()
            .is_some_and(|n| shown.contains_rect(n.rect()));
        if whole {
            return true;
        }
        h.hover_at(shown.center());
        h.event(Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -40.0),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::default(),
        });
        h.run_steps(2);
    }
    false
}

/// The part of the code view a token is drawn whole and under the pointer in: the C's tab, inside
/// its frame and clear of the scroll bar's band along its bottom edge, which takes the pointer
/// there. Asked of the layout drawn, so a bar over the views (the opening notes) moves it.
fn visible(h: &Harness<'_, AtlasUi>) -> egui::Rect {
    let tab = h
        .state()
        .tab_rect(atlas_ui::Tab::Code)
        .expect("the C is in the layout");
    let s = h.ctx.global_style().spacing.scroll;
    let band = s.bar_width + s.bar_inner_margin + s.bar_outer_margin;
    // The tab's frame: 8 points above and below (Viewer's inner margin).
    egui::Rect::from_min_max(
        tab.min + egui::vec2(0.0, 8.0),
        tab.max - egui::vec2(0.0, 8.0 + band),
    )
}

/// What the tests act on, picked from the recording rather than written here: the recording's
/// C is Sony's, and no fact of it enters this repository.
struct Picks {
    /// The first local declared as an array, as Customize variable is drawn on (LineMenu).
    local: String,
    local_at: TokenAt,
    /// Its menu's head.
    head: String,
    /// The first call drawn whole whose card has a one-line doc, and that doc.
    call: String,
    doc: String,
}

fn picks(h: &Harness<'_, AtlasUi>) -> Picks {
    let app = h.state();
    let a = &app.atlas;
    let rev = a.revision();
    let f = app.sel.function.clone().expect("a function is selected");

    let c = a.function_c(rev, &f).expect("the C is recorded");
    let at = |line, token| TokenAt {
        function: f.clone(),
        line,
        token,
    };
    let first_of = |text: &str| {
        c.lines
            .iter()
            .enumerate()
            .find_map(|(i, l)| l.tokens.iter().position(|t| t.text == text).map(|j| (i, j)))
    };
    let mut local = None;
    let mut call = None;
    for (i, l) in c.lines.iter().enumerate() {
        for (j, t) in l.tokens.iter().enumerate() {
            let first = first_of(&t.text) == Some((i, j));
            match &t.subject {
                Some(Subject::Local { storage }) if local.is_none() && first => {
                    let id = LocalId {
                        function: f.clone(),
                        storage: storage.clone(),
                    };
                    let form = a.customize_form(rev, &id).expect("a local's form");
                    if form.array.is_some() {
                        let menu = a.token_menu(rev, &at(i, j)).expect("a local's menu");
                        local = Some((t.text.clone(), at(i, j), menu.head));
                    }
                }
                Some(Subject::Call { call: k }) if call.is_none() && first => {
                    let card = a.call_card(
                        rev,
                        &CallAt {
                            function: f.clone(),
                            line: i,
                            call: *k,
                        },
                    );
                    if let Ok(CallCard { doc: Some(doc), .. }) = card {
                        call = Some((t.text.clone(), doc));
                    }
                }
                _ => {}
            }
        }
    }
    let (local, local_at, head) = local.expect("the recording has a local declared as an array");
    let (call, doc) = call.expect("the recording has a call with a card and a doc");
    Picks {
        local,
        local_at,
        head,
        call,
        doc,
    }
}

/// The menu is open after a right click, and after Esc it is `still open`.
fn menu_after_escape(closing: MenuClosing) -> (bool, bool) {
    let mut h = harness();
    let p = picks(&h);
    h.state_mut().code.closing = closing;
    right_click(&mut h, &p.local);
    let opened = has(&h, &p.head) && h.state().code.menu_open();
    h.key_press(Key::Escape);
    h.run_steps(2);
    (opened, has(&h, &p.head))
}

fn menu_after_press_outside(closing: MenuClosing) -> (bool, bool) {
    let mut h = harness();
    let p = picks(&h);
    h.state_mut().code.closing = closing;
    right_click(&mut h, &p.local);
    let opened = has(&h, &p.head);
    press_at(&mut h, OUTSIDE);
    (opened, has(&h, &p.head))
}

#[test]
fn a_right_click_opens_the_menu_and_esc_closes_it() {
    assert_eq!(menu_after_escape(MenuClosing::default()), (true, false));
}

#[test]
fn control_the_menu_stays_after_esc_when_esc_does_not_close_it() {
    let closing = MenuClosing {
        on_escape: false,
        ..MenuClosing::default()
    };
    assert_eq!(menu_after_escape(closing), (true, true));
}

#[test]
fn a_press_outside_closes_the_menu() {
    assert_eq!(
        menu_after_press_outside(MenuClosing::default()),
        (true, false)
    );
}

#[test]
fn control_the_menu_stays_after_a_press_outside_when_that_does_not_close_it() {
    let closing = MenuClosing {
        on_press_outside: false,
        ..MenuClosing::default()
    };
    assert_eq!(menu_after_press_outside(closing), (true, true));
}

#[test]
fn a_press_inside_the_menu_does_not_close_it() {
    // The control of the one above from the other side: the press must be outside.
    let mut h = harness();
    let p = picks(&h);
    right_click(&mut h, &p.local);
    let head = h.get_by_label(&p.head).rect().center();
    press_at(&mut h, head);
    assert!(has(&h, &p.head));
}

#[test]
fn a_click_selects_the_token_and_a_click_on_the_gutter_does_not() {
    let mut h = harness();
    let p = picks(&h);
    h.query_all_by_label(&p.local)
        .next()
        .expect("drawn")
        .click();
    h.run_steps(2);
    assert_eq!(h.state().sel.token.as_ref(), Some(&p.local_at));
    // Control: a press on the same line's number, in the gutter, selects nothing. The gutter
    // starts where the view's header does.
    let mut h = harness();
    let token = h.query_all_by_label(&p.local).next().expect("drawn").rect();
    let view = h.get_by_label("Ghidra's C").rect();
    press_at(&mut h, Pos2::new(view.left() + 20.0, token.center().y));
    assert_eq!(h.state().sel.token, None);
}

#[test]
fn the_card_opens_after_a_rest_on_a_call_and_closes_on_leave() {
    let mut h = harness();
    let p = picks(&h);
    shot(&mut h, "main");
    assert!(into_view(&mut h, &p.call), "the call is never drawn whole");
    h.query_all_by_label(&p.call).next().expect("drawn").hover();
    h.step();
    // Control of the delay: at once, nothing.
    assert!(!has(&h, &p.doc), "the card opened before the delay");
    h.run_steps(3);
    assert!(has(&h, &p.doc), "the card did not open after the delay");
    // A card over its call takes a frame or two to know its height.
    h.run_steps(2);
    shot(&mut h, "card");
    // Control of the leave: the pointer moved onto the card keeps it.
    let card = h.get_by_label(&p.doc).rect().center();
    h.hover_at(card);
    h.run_steps(2);
    assert!(has(&h, &p.doc), "the card closed with the pointer on it");
    h.hover_at(OUTSIDE);
    h.run_steps(2);
    assert!(!has(&h, &p.doc), "the card stayed after the pointer left");
}

/// Control of [`visible`]: it is asked of the layout drawn, not fixed. Opening notes planted over
/// the views take room from the C, and the call is still scrolled into view whole.
#[test]
fn control_the_view_a_call_is_drawn_in_follows_the_layout() {
    let with_notes = |notes: Vec<String>| {
        let mut r = support::fake().recording().clone();
        if let Some(project) = r.project.as_mut() {
            project.notes = notes;
        }
        let mut h = support::harness_of(AtlasUi::new(Box::new(atlas_fake::Fake::new(r))));
        h.run_steps(3);
        h
    };
    let plain = with_notes(Vec::new());
    let mut noted = with_notes(vec!["a note planted by the test".into()]);
    assert!(has(&noted, "note: a note planted by the test"));
    assert!(
        visible(&noted).height() < visible(&plain).height(),
        "the notes took no room from the C"
    );
    let p = picks(&noted);
    assert!(into_view(&mut noted, &p.call));
}

#[test]
fn control_resting_on_a_token_that_is_no_call_opens_no_card() {
    let mut h = harness();
    let p = picks(&h);
    h.query_all_by_label(&p.local)
        .next()
        .expect("drawn")
        .hover();
    h.run_steps(4);
    assert!(!h.state().code.card_open());
}

#[test]
fn customize_variable_is_a_modal_with_the_form() {
    let mut h = harness();
    let p = picks(&h);
    right_click(&mut h, &p.local);
    shot(&mut h, "menu");
    h.get_by_role_and_label(Role::Button, "Customize variable…")
        .click();
    h.run_steps(2);
    assert!(h.state().code.customize_open());
    assert!(has(&h, "Customize variable"));
    assert_eq!(
        h.get_by_role_and_label(Role::TextInput, "name")
            .value()
            .as_deref(),
        Some(p.local.as_str())
    );
    assert!(has(&h, "array of"));
    assert!(has(&h, "change: the source"));
    shot(&mut h, "dialog");
    h.key_press(Key::Escape);
    h.run_steps(2);
    assert!(!h.state().code.customize_open());
}

#[test]
fn control_a_menu_with_no_customize_opens_no_dialog() {
    let mut h = harness();
    let p = picks(&h);
    assert!(into_view(&mut h, &p.call), "the call is never drawn whole");
    right_click(&mut h, &p.call);
    assert!(h
        .query_by_role_and_label(Role::Button, "Customize variable…")
        .is_none());
    assert!(!h.state().code.customize_open());
}

/// The manual view on unlink(2), a FreeBSD page with links in its paragraphs and quotes: the
/// view follows the function selected to its own page first (ATL-2.7).
fn unlink() -> Harness<'static, AtlasUi> {
    let mut h = harness();
    h.state_mut().manual.go(PageId {
        name: "unlink".into(),
        section: "2".into(),
    });
    h.run_steps(3);
    h
}

#[test]
fn the_manual_links_inside_a_paragraph_lead_to_the_page() {
    let mut h = unlink();
    // chflags(2) is a link in the ERRORS paragraph and in SEE ALSO.
    let links: Vec<_> = h.query_all_by_label("chflags(2)").collect();
    assert_eq!(links.len(), 2, "chflags(2) is not drawn as two links");
    drop(links);
    // Scrolled to the ERRORS paragraph by the wheel, as a person would.
    let page = h
        .get_by_label_contains("remove directory entry")
        .rect()
        .center();
    while h
        .query_all_by_label("chflags(2)")
        .next()
        .expect("drawn")
        .rect()
        .bottom()
        > 700.0
    {
        h.hover_at(page);
        h.event(Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -200.0),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::default(),
        });
        h.run_steps(2);
    }
    h.run_steps(8);
    shot(&mut h, "manual");

    h.query_all_by_label("chflags(2)")
        .next()
        .expect("drawn")
        .click();
    h.run_steps(2);
    assert_eq!(
        h.state().manual.page,
        PageId {
            name: "chflags".into(),
            section: "2".into()
        }
    );
}

#[test]
fn control_a_click_on_prose_that_is_no_link_goes_nowhere() {
    let mut h = unlink();
    h.get_by_label_contains("remove directory entry").click();
    h.run_steps(2);
    assert_eq!(h.state().manual.page.name, "unlink");
}

#[derive(Default)]
struct Memory(HashMap<String, String>);

impl eframe::Storage for Memory {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }
    fn set_string(&mut self, key: &str, value: String) {
        self.0.insert(key.into(), value);
    }
    fn remove_string(&mut self, key: &str) {
        self.0.remove(key);
    }
    fn flush(&mut self) {}
}

#[test]
fn the_layout_is_remembered() {
    let mut first = app();
    let before = first.layout();
    first.dock.main_surface_mut().split_below(
        egui_dock::NodeIndex::root(),
        0.7,
        vec![atlas_ui::Tab::Steps],
    );
    let arranged = first.layout();
    assert_ne!(arranged, before);
    let mut storage = Memory::default();
    eframe::App::save(&mut first, &mut storage);

    let mut second = app();
    let saved = storage
        .get_string(atlas_ui::LAYOUT_KEY)
        .expect("the layout is saved");
    second.restore_layout(&saved).expect("the layout reads");
    assert_eq!(second.layout(), arranged);
    // Control: a layout that does not read is refused and the default stays.
    let mut third = app();
    assert!(third.restore_layout("{not a layout").is_err());
    assert_eq!(third.layout(), before);
}

use eframe::Storage as _;

/// The layout after a drag from `from` to `to`.
fn layout_after_drag(from: Pos2, to: Pos2) -> (String, String) {
    let mut h = harness();
    let before = h.state().layout();
    h.drag_at(from);
    h.run_steps(1);
    for k in 1..=4 {
        h.hover_at(from + (to - from) * (k as f32 / 4.0));
        h.run_steps(1);
    }
    h.drop_at(to);
    h.run_steps(2);
    (before, h.state().layout())
}

#[test]
fn the_panels_resize_by_dragging_the_line_between_them() {
    // The line between the C and the manual, as the default layout places it.
    let (before, after) = layout_after_drag(Pos2::new(953.0, 450.0), Pos2::new(800.0, 450.0));
    assert_ne!(
        before, after,
        "dragging the line between two panels changed nothing"
    );
}

#[test]
fn control_a_drag_inside_a_panel_resizes_nothing() {
    let (before, after) = layout_after_drag(Pos2::new(150.0, 600.0), Pos2::new(60.0, 600.0));
    assert_eq!(before, after);
}
