//! ATL-55.11, board `States`, over tiny's recordings with what each state needs planted: no
//! project, a function that cannot be shown, a library where nothing is named, nothing of the
//! person's move, a search that finds nothing; each says what to do next, and its way on works.
//! Board `Unnamed`: a name typed for an export is checked as it is typed. Every check with its
//! control.

mod support;

use atlas_fake::Fake;
use atlas_ui::{words, AtlasUi, Tab};
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use support::firmware::named;
use support::has;

type H = Harness<'static, AtlasUi>;

fn window(fake: Fake, f: &str, tab: Tab) -> H {
    let mut app = AtlasUi::new(Box::new(fake));
    app.show_tab(Tab::Code);
    app.sel.function = Some(named(f));
    let mut h = support::harness_of(app);
    h.run_steps(4);
    h.state_mut().show_tab(tab);
    h.run_steps(6);
    h
}

fn button(h: &mut H, label: &str) {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .unwrap_or_else(|| panic!("no button {label:?}"))
        .click();
    h.run_steps(5);
}

#[test]
fn no_project_says_so_and_offers_to_open_one() {
    let mut r = Fake::tiny().recording().clone();
    r.project = None;
    let mut h = window(Fake::new(r), "sceTinyTakesPath", Tab::Project);
    assert!(has(&h, words::NO_PROJECT));
    button(&mut h, words::OPEN_A_PROJECT);
    assert!(
        h.query_by_role_and_label(Role::TextInput, "project directory")
            .is_some(),
        "Open a project opened no dialog"
    );
    // Control: tiny's project says no such thing.
    let h = window(Fake::tiny(), "sceTinyTakesPath", Tab::Project);
    assert!(!has(&h, words::NO_PROJECT));
}

#[test]
fn a_function_that_cannot_be_shown_says_why_and_measures_its_library_again() {
    let mut r = Fake::tiny().recording().clone();
    let f = named("sceTinyTakesPath");
    r.steps.retain(|s| s.function != f);
    let mut h = window(Fake::new(r), "sceTinyTakesPath", Tab::Steps);
    assert!(has(&h, words::CANNOT_SHOW));
    assert!(has(&h, &words::names_safe("libSceTiny")));
    button(&mut h, words::OWN_MESSAGE);
    assert!(
        h.query_all_by_label_contains("was not recorded")
            .next()
            .is_some(),
        "the tool's own message is not shown"
    );
    button(&mut h, words::MEASURE_AGAIN);
    assert!(
        h.state().shown(Tab::Project),
        "Measure the library again did not lead to its row"
    );
    // Control: a function whose steps are recorded shows its card, not the state.
    let h = window(Fake::tiny(), "sceTinyTakesPath", Tab::Steps);
    assert!(!has(&h, words::CANNOT_SHOW));
}

/// tiny's lists with every row changed by `change`.
fn lists(change: impl Fn(&mut atlas_api::FunctionList)) -> Fake {
    let mut r = Fake::tiny().recording().clone();
    for (_, l) in &mut r.function_views.lists {
        if let Ok(l) = l {
            change(l);
        }
    }
    Fake::new(r)
}

#[test]
fn a_library_where_nothing_is_named_starts_with_the_first_of_your_move() {
    let fake = lists(|l| {
        for g in &mut l.groups {
            for row in &mut g.rows {
                row.named = false;
            }
        }
    });
    let h = window(fake, "sceTinyTakesPath", Tab::Functions);
    assert!(has(&h, &words::nothing_named("libSceTiny")));
    assert!(h.query_all_by_role(Role::Button).any(|n| n
        .accesskit_node()
        .label()
        .is_some_and(|l| l.starts_with("Start with "))));
    // Control: tiny names some of its functions: no such card.
    let h = window(Fake::tiny(), "sceTinyTakesPath", Tab::Functions);
    assert!(!has(&h, &words::nothing_named("libSceTiny")));
}

#[test]
fn nothing_of_your_move_says_what_waits_and_opens_it() {
    let fake = lists(|l| {
        let moved: Vec<_> = l
            .groups
            .iter_mut()
            .filter(|g| g.group == "exhausted")
            .flat_map(|g| std::mem::take(&mut g.rows))
            .collect();
        if let Some(g) = l.groups.iter_mut().find(|g| g.group == "in_progress") {
            g.rows.extend(moved);
        }
    });
    let mut h = window(fake, "sceTinyTakesPath", Tab::Functions);
    assert!(has(&h, &words::nothing_waiting("libSceTiny")));
    button(&mut h, words::SEE_WHAT_EACH_NEEDS);
    assert!(
        support::in_queue(&h, "sceTinyTakesPath"),
        "the functions left for later are not shown"
    );
    // Control: tiny has functions of your move: no such card.
    let h = window(Fake::tiny(), "sceTinyTakesPath", Tab::Functions);
    assert!(!has(&h, &words::nothing_waiting("libSceTiny")));
}

#[test]
fn a_search_that_finds_nothing_offers_the_names_close_to_it() {
    let mut h = window(Fake::tiny(), "sceTinyTakesPath", Tab::Functions);
    h.state_mut().functions.search = "Tkaes".into();
    h.run_steps(6);
    assert!(has(&h, "No function in libSceTiny matches \"Tkaes\"."));
    assert!(has(&h, words::CLOSE_MATCHES));
    assert!(support::in_queue(&h, "sceTinyTakesPath"));
    // Control: a search that finds functions offers no close matches.
    h.state_mut().functions.search = "Takes".into();
    h.run_steps(6);
    assert!(!has(&h, words::CLOSE_MATCHES));
}

#[test]
fn a_name_typed_for_an_export_is_checked_on_every_letter() {
    let f = named("pl1SObUN+Jg");
    let typed = |name: &str, hash: Option<&str>| {
        let mut r = Fake::tiny().recording().clone();
        if let Some(hash) = hash {
            r.nids.retain(|(n, _)| n != name);
            r.nids.push((name.into(), hash.into()));
        }
        let mut h = window(Fake::new(r), "pl1SObUN+Jg", Tab::Steps);
        h.query_all_by_role_and_label(Role::TextInput, "name")
            .next()
            .expect("the name field")
            .click();
        h.run_steps(2);
        h.query_all_by_role_and_label(Role::TextInput, "name")
            .next()
            .expect("the name field")
            .type_text(name);
        h.run_steps(8);
        h
    };
    let h = typed("sceTinyGetObject", None);
    assert!(
        has(&h, words::NOT_THIS_ONE),
        "no refusal of a name that does not hash"
    );
    assert!(has(&h, words::KEEP_TYPING));
    // Control: a name planted to hash to the export's NID is its proof.
    let h = typed("sceTinyGetObj", Some(&f.function));
    assert!(!has(&h, words::NOT_THIS_ONE));
    assert!(has(&h, words::HASH_IS_PROOF));
}
