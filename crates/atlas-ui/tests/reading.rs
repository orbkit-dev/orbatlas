//! ATL-59.14 to ATL-59.17, over atlas-fake's recording of atlas-app over tiny.c: FreeBSD's page on
//! demand has a tab for each pinned tree that has the page (board `Errors`); the assembly's
//! arguments strip says which registers are passed along, not arguments, and each instruction's
//! note is in a column of its own (board `Assembly`); a page proposed for SEE ALSO says what it
//! shares (board `Main`). Every check with its control.

mod support;

use atlas_api::{FunctionId, PassedAlong};
use atlas_fake::{Fake, Recording};
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use support::{harness_sized, has};

type H = Harness<'static, AtlasUi>;

fn tiny() -> Recording {
    Fake::tiny().recording().clone()
}

fn named(r: &Recording, name: &str) -> FunctionId {
    r.functions
        .iter()
        .find(|(_, n)| n == name)
        .map(|(f, _)| f.clone())
        .unwrap_or_else(|| panic!("{name} is not recorded"))
}

fn window(r: Recording, name: &str) -> H {
    let f = named(&r, name);
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    app.sel.function = Some(f);
    let mut h = harness_sized(app, (1440.0, 1400.0));
    h.run_steps(4);
    h
}

fn click(h: &mut H, label: &str) {
    h.query_all_by_label(label)
        .next()
        .unwrap_or_else(|| panic!("no {label:?} drawn"))
        .click();
    h.run_steps(4);
}

fn button(h: &mut H, label: &str) {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .unwrap_or_else(|| panic!("no button {label:?}"))
        .click();
    h.run_steps(4);
}

fn says(h: &H, words: &str) -> bool {
    h.query_all_by_label_contains(words).next().is_some()
}

/// FreeBSD's page on demand for the errno-wrapper's ERRORS step.
fn freebsd_page(r: Recording) -> H {
    let mut h = window(r, "sceTinyErrnoWrapper");
    click(&mut h, "step errors");
    h.state_mut().show_tab(Tab::Freebsd);
    h.run_steps(4);
    h
}

/// Board `Errors`: a tab for each tree that has the page, the matched tree's read first and the
/// step's section pulled from it; another tree's tab reads that tree's page, from which nothing
/// is pulled. The control: a page one tree has gets one tab.
#[test]
fn freebsd_s_page_has_a_tab_for_each_tree_that_has_it() {
    let mut h = freebsd_page(tiny());
    let tab = |h: &H, tree: &str| {
        h.query_all_by_role_and_label(Role::Button, tree)
            .next()
            .map(|n| n.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True))
    };
    assert_eq!(tab(&h, "synthetic"), Some(true), "the matched tree's tab");
    assert_eq!(tab(&h, "synthetic older"), Some(false));
    assert!(has(&h, "Pull into ERRORS"));
    // The older tree's page lists no EFAULT: read in place, its ERRORS say so.
    // (The manual page beside it lists EFAULT too: the panel's is counted apart.)
    let efault = |h: &H| {
        h.query_all_by_label_contains("points outside the process")
            .count()
    };
    let closed = efault(&h);
    click(&mut h, "FreeBSD's ERRORS");
    let matched = efault(&h);
    assert!(matched > closed, "the matched tree's ERRORS read in place");
    button(&mut h, "synthetic older");
    assert_eq!(tab(&h, "synthetic older"), Some(true));
    assert!(
        !has(&h, "Pull into ERRORS"),
        "pulled from a tree not matched"
    );
    assert!(says(&h, &atlas_ui::words::pulls_from("synthetic")));
    assert_eq!(
        efault(&h),
        closed,
        "the older tree's ERRORS are the matched tree's"
    );
    // Control: as one tree reads it, one tab.
    let mut one = tiny();
    for p in &mut one.pages {
        p.trees.truncate(1);
    }
    let h = freebsd_page(one);
    assert_eq!(tab(&h, "synthetic"), Some(true));
    assert_eq!(tab(&h, "synthetic older"), None);
}

/// The assembly beside the C, for the errno-wrapper's first argument.
fn both(r: Recording) -> H {
    let mut h = window(r, "sceTinyErrnoWrapper");
    click(&mut h, "step argument 1");
    button(&mut h, atlas_ui::MATERIAL_BOTH);
    assert!(h.state().code.both);
    h
}

/// Board `Assembly`: a register the listing says is passed along is in the arguments strip as
/// passed along, not an argument, with the count settled. The control: without the fact, the
/// strip names the arguments alone.
#[test]
fn the_arguments_strip_says_a_register_passed_along_is_no_argument() {
    let words = "passed along, not an argument (you settled on 1)";
    let h = both(tiny());
    assert!(has(&h, atlas_ui::views::code::ARRIVE));
    assert!(!has(&h, words), "a register passed along that no fact says");
    let mut r = tiny();
    let f = named(&r, "sceTinyErrnoWrapper");
    let listing = r
        .code_views
        .listings
        .iter_mut()
        .find(|(g, _)| *g == f)
        .and_then(|(_, l)| l.as_mut().ok())
        .expect("its listing");
    listing.passed_along.push(PassedAlong {
        register: "rsi".into(),
        position: 1,
        settled: 1,
        at: 0x4,
        callee: "tiny_errno_callee".into(),
        callee_position: 1,
    });
    let h = both(r);
    assert!(has(&h, "rsi"), "the register passed along");
    assert!(has(&h, words));
}

/// Board `Assembly`: an instruction's note is in the column beside the instructions, under its
/// head, not on the instruction's line. The control: a listing whose notes are not apart draws
/// them on the line, left of the column.
#[test]
fn an_instruction_s_note_is_in_a_column_of_its_own() {
    let note = "errno template: 0x80020000 | errno";
    let where_ = |h: &H| {
        let lea = h.query_all_by_label("lea").next().expect("the lea").rect();
        let n = h.query_all_by_label(note).next().expect("its note").rect();
        (lea, n)
    };
    let h = both(tiny());
    assert!(has(&h, atlas_ui::views::code::ASM_WHAT));
    let head = h
        .query_all_by_label(atlas_ui::views::code::ASM_WHAT)
        .next()
        .map(|n| n.rect());
    let (lea, n) = where_(&h);
    assert!(
        (lea.center().y - n.center().y).abs() < 2.0,
        "on the lea's row"
    );
    assert!(n.left() > lea.right() + 80.0, "{n:?} beside {lea:?}");
    if let Some(head) = head {
        assert!((head.left() - n.left()).abs() < 2.0, "under its head");
    }
    // Control: no note apart, it is a token of the line.
    let mut r = tiny();
    for (_, l) in &mut r.code_views.listings {
        if let Ok(l) = l {
            for line in &mut l.lines {
                line.note_at = None;
                line.notes.clear();
            }
        }
    }
    // The lea's row: whether the `;` that sets a note off is drawn on it.
    let set_off = |h: &H| {
        let lea = h.query_all_by_label("lea").next().expect("the lea").rect();
        h.query_all_by_label(";")
            .any(|s| (s.rect().center().y - lea.center().y).abs() < 2.0)
    };
    assert!(!set_off(&h), "the note is on the instruction's line");
    let h = both(r);
    let _ = where_(&h);
    assert!(set_off(&h), "the control draws the note on the line");
    assert!(!has(&h, atlas_ui::views::code::ASM_WHAT) || head.is_some());
}

/// Board `Main`: each page proposed for SEE ALSO says what it shares with the function: the
/// FreeBSD page matched to it, the start of its name longer than the library's prefix (ATL-63;
/// tiny's six names share sceTiny, so sceTinyTakes is a start of its own), the caller that calls
/// both (over a recording that says so: tiny's start ranks first). The control: an answer that
/// does not say why says only that it is proposed.
#[test]
fn a_proposed_see_also_page_says_what_it_shares() {
    let open = |r: Recording, name: &str| {
        let mut h = window(r, name);
        click(&mut h, "step see also");
        h
    };
    // Every reason a page is proposed for, rewritten by `why` (None: unsaid).
    let rewritten = |why: Option<atlas_api::SeeAlsoWhy>| {
        let mut r = tiny();
        for s in r.steps.iter_mut().flat_map(|s| &mut s.steps) {
            for b in s.take.iter_mut().flat_map(|t| &mut t.by) {
                if let atlas_api::By::Shares { why: w } = b {
                    *w = why.clone();
                }
            }
        }
        let list = |w: &mut Vec<atlas_api::SeeAlsoProposal>| match &why {
            Some(why) => w.iter_mut().for_each(|p| p.why = why.clone()),
            None => w.clear(),
        };
        for (_, e) in &mut r.function_views.evidence {
            for e in e.iter_mut().flatten() {
                if let atlas_api::Fact::SeeAlso { why, .. } = &mut e.fact {
                    list(why);
                }
            }
        }
        for (_, fill) in &mut r.function_views.fill_ins {
            if let Ok(fill) = fill {
                if let Some(s) = fill.see_also.as_mut() {
                    list(&mut s.why);
                }
                for b in fill.take.iter_mut().flat_map(|t| &mut t.by) {
                    if let atlas_api::By::Shares { why: w } = b {
                        *w = why.clone();
                    }
                }
            }
        }
        r
    };
    let start = "shares the start of its name: sceTinyTakes";
    let caller = "called with it by system/libSceTiny.sprx fn_640";
    let h = open(tiny(), "sceTinyTakesPath");
    assert!(says(&h, "the FreeBSD page matched to it"));
    let h = open(tiny(), "sceTinyTakesMode");
    assert!(says(&h, start));
    let h = open(
        rewritten(Some(atlas_api::SeeAlsoWhy::Caller {
            caller: "system/libSceTiny.sprx fn_640".into(),
        })),
        "sceTinyTakesMode",
    );
    assert!(says(&h, caller));
    let h = open(rewritten(None), "sceTinyTakesMode");
    assert!(!says(&h, caller));
    assert!(!says(&h, start));
}
