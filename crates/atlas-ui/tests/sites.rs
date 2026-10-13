//! ATL-84: the code view's Call sites over atlas-fake's recording of atlas-app over tiny.c, by
//! accessibility label: the tab beside C, Assembly, Both and Manual page; its list asked on its
//! first click and never before; how many sites each source holds said before they are listed; a
//! search narrowing them; a site clicked opening its caller's C beside its assembly at the call,
//! as a call followed is, read only where it is a title's, with Back. Every check with its control.

mod support;

use std::time::Duration;

use atlas_api::{CorpusImage, FunctionId, SiteSource};
use atlas_fake::Fake;
use atlas_ui::workspace::Material;
use atlas_ui::{words, AtlasUi, Tab};
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::probe::Probe;
use support::{harness_sized, has};

type H = Harness<'static, AtlasUi>;

const SIZE: (f32, f32) = (1440.0, 1100.0);

fn tiny_fn(name: &str) -> FunctionId {
    Fake::tiny()
        .recording()
        .c
        .iter()
        .find(|c| c.name == name)
        .map(|c| c.function.clone())
        .unwrap_or_else(|| panic!("tiny has {name}"))
}

/// The function whose sites the tests read: sceTinyTakesPath, called in tiny's own image, by
/// libSceTinyCaller and by the synthetic title's eboot.bin.
fn takes_path() -> FunctionId {
    tiny_fn("sceTinyTakesPath")
}

fn button(h: &mut H, label: &str) {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .unwrap_or_else(|| panic!("no button {label:?}"))
        .click();
    h.run_steps(6);
}

/// What the probe was asked, by name.
fn asked(p: &std::sync::Arc<std::sync::Mutex<Vec<&'static str>>>) -> Vec<&'static str> {
    p.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The tab is beside C, Assembly, Both and Manual page; its list is asked on its first click,
/// never at the function's opening, and says how many sites each source holds before any is
/// listed. The control: before the click, nothing asked for it.
#[test]
fn the_list_is_read_on_the_tabs_first_click() {
    let (probe, _) = Probe::new(Fake::tiny(), Duration::ZERO);
    let order = probe.order.clone();
    let mut app = AtlasUi::new(Box::new(probe));
    app.show_tab(Tab::Code);
    app.sel.function = Some(takes_path());
    let mut h = harness_sized(app, SIZE);
    h.run_steps(6);
    for label in ["C", "Assembly", "Both", "Manual page", words::SITES_TAB] {
        assert!(
            h.query_all_by_role_and_label(Role::Button, label)
                .next()
                .is_some(),
            "no {label} in the material's head"
        );
    }
    // The control: the function opened, its code and steps read, its sites not asked.
    assert!(asked(&order).contains(&"function_c"));
    assert!(
        !asked(&order).contains(&"call_sites"),
        "{:?}",
        asked(&order)
    );
    button(&mut h, words::SITES_TAB);
    assert_eq!(Material::Sites, h.state().material);
    assert!(asked(&order).contains(&"call_sites"));
    let sites = {
        let a = h.state().atlas.as_ref();
        a.call_sites(a.revision(), &takes_path()).expect("recorded")
    };
    assert!(sites.count() > 0);
    assert!(has(&h, &words::sites_summary(&sites)), "no summary");
    for g in &sites.groups {
        assert!(has(&h, &words::site_source(&g.source)), "{:?}", g.source);
    }
}

/// A search narrows the sites to those it names (the title), and says so where it names none.
/// The control: with nothing typed, the other libraries' sites are listed too.
#[test]
fn a_search_narrows_the_sites() {
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.show_tab(Tab::Sites);
    app.sel.function = Some(takes_path());
    let mut h = harness_sized(app, SIZE);
    h.run_steps(6);
    let sites = {
        let a = h.state().atlas.as_ref();
        a.call_sites(a.revision(), &takes_path()).expect("recorded")
    };
    let library_note = sites
        .groups
        .iter()
        .find(|g| g.source == SiteSource::Libraries)
        .and_then(|g| g.sites.first())
        .map(words::site_note)
        .expect("a library's site");
    assert!(has(&h, &library_note), "the control: every site listed");
    h.state_mut().sites.search = "CUSA99999".into();
    h.run_steps(4);
    assert!(!has(&h, &library_note), "the search names the title alone");
    h.state_mut().sites.search = "nothing calls from here".into();
    h.run_steps(4);
    assert!(has(&h, words::SITES_NONE_FOUND));
}

/// A site of the title clicked: its caller's C beside its assembly, at the call, as a call
/// followed is, said to be the title's and read only; Back returns to the function worked on.
/// The control: before the click the code shows the function worked on, nothing followed.
#[test]
fn a_titles_site_opens_its_callers_code_at_the_call_read_only() {
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.show_tab(Tab::Sites);
    app.sel.function = Some(takes_path());
    let mut h = harness_sized(app, SIZE);
    h.run_steps(6);
    let sites = {
        let a = h.state().atlas.as_ref();
        a.call_sites(a.revision(), &takes_path()).expect("recorded")
    };
    let site = sites
        .groups
        .iter()
        .filter(|g| matches!(g.source, SiteSource::Corpus { .. }))
        .flat_map(|g| &g.sites)
        .find(|s| {
            let a = h.state().atlas.as_ref();
            s.opens
                .as_ref()
                .is_some_and(|o| a.function_c(a.revision(), o).is_ok())
        })
        .expect("a title's site recorded with its caller's C")
        .clone();
    let caller = site.opens.clone().expect("in a function");
    assert!(CorpusImage::of(&caller.library).is_some());
    assert_eq!(
        None,
        h.state().code.followed,
        "the control: nothing followed"
    );
    h.state_mut().sites.search = "CUSA99999".into();
    h.run_steps(4);
    button(&mut h, &words::site_caller(&site));
    h.run_steps(6);
    assert_eq!(Material::Code, h.state().material);
    assert!(h.state().code.both, "the C beside its assembly");
    assert_eq!(Some(&caller), h.state().code.followed.as_ref());
    let c = {
        let a = h.state().atlas.as_ref();
        a.function_c(a.revision(), &caller).expect("its C")
    };
    let line = h
        .state()
        .sel
        .token
        .as_ref()
        .map(|t| t.line)
        .expect("a line selected");
    assert!(
        c.lines[line].addresses.contains(&site.at),
        "line {line} is not the call at {:#x}",
        site.at
    );
    let head = format!("Read only · {}", words::code_library(&caller.library));
    assert!(head.contains("retail title CUSA99999"), "{head}");
    assert!(has(&h, &head), "no {head:?}");
    // Back to the function worked on.
    button(&mut h, atlas_ui::blocks::code_view::BACK);
    assert_eq!(None, h.state().code.followed);
}

/// How many of a queue's 3000 rows are drawn, its group opened whole, once it is settled; with the
/// rows in view alone drawn where `in_view`.
fn rows_drawn(in_view: bool) -> usize {
    use atlas_ui::blocks::queue::{self, Queue, QueueGroup, QueueRow, RowTone};
    let group = QueueGroup {
        key: "many".into(),
        title: "Many".into(),
        count: 3000,
        note: String::new(),
        tone: RowTone::Plain,
        rows: (0..3000)
            .map(|i| QueueRow {
                key: format!("{i}"),
                title: format!("row-{i}"),
                side: Some(format!("{i:#x}")),
                note: "eboot.bin · result read as 32 bits".into(),
                ..QueueRow::default()
            })
            .collect(),
        folded: false,
        apart: false,
    };
    let mut h = Harness::builder().with_size((600.0, 600.0)).build_ui_state(
        move |ui, g: &mut QueueGroup| {
            atlas_ui::gallery::prepare(ui.ctx());
            queue::unfold(ui.ctx(), "many-rows", "many");
            egui::ScrollArea::vertical().show(ui, |ui| {
                let groups = [g.clone()];
                let mut q = Queue::new("many-rows", &groups);
                if in_view {
                    q = q.rows_in_view();
                }
                q.show(ui);
            });
        },
        group,
    );
    h.run_steps(4);
    h.query_all_by_label_contains("row-").count()
}

/// ATL-84: a list of thousands of sites draws only the rows in view, each other one taking the
/// room it took. The control: the same list drawn whole registers every row.
#[test]
fn a_long_list_draws_only_the_rows_in_view() {
    let in_view = rows_drawn(true);
    assert!(in_view > 0 && in_view < 100, "{in_view} rows drawn");
    assert_eq!(3000, rows_drawn(false), "the control: every row drawn");
}
