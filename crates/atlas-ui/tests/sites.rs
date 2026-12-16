//! ATL-84: the code view's Call sites over atlas-fake's recording of atlas-app over tiny.c, by
//! accessibility label: the tab beside C, Assembly, Both and Manual page; its list asked on its
//! first click and never before; how many sites each source holds said before they are listed; a
//! search narrowing them; a site clicked opening its caller's C beside its assembly at the call,
//! as a call followed is, read only where it is a title's, with Back. Every check with its control.

mod support;

use atlas_api::{CorpusImage, FunctionId, SiteSource};
use atlas_fake::Fake;
use atlas_ui::workspace::Material;
use atlas_ui::{words, AtlasUi, Tab};
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::probe::Probe;
use support::time::{settle, wait_for, Driver};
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

#[test]
fn project_export_caller_words_keep_main_names_and_nids_with_address_control() {
    use atlas_api::Atlas;

    let fake = Fake::tiny();
    let sites = fake.call_sites(fake.revision(), &takes_path()).unwrap();
    let callers: Vec<_> = sites
        .groups
        .iter()
        .filter(|g| matches!(g.source, SiteSource::Own | SiteSource::Libraries))
        .flat_map(|g| &g.sites)
        .collect();
    // These are tiny.c and tiny_caller.c's synthetic exports, as main's guide shows them.
    let expected = [
        "sceTinyPassesSecond",
        "JC2T1OVVGgc",
        "ojRZtAEqu7w",
        "B93woHfYt+A",
    ];
    assert_eq!(
        callers
            .iter()
            .map(|s| words::site_caller(s))
            .collect::<Vec<_>>(),
        expected
    );
    for (site, expected) in callers.into_iter().zip(expected) {
        let mut regressed = site.clone();
        let (name, start) = regressed.caller.as_mut().unwrap();
        *name = format!("fn_{start:x}");
        assert_ne!(
            words::site_caller(&regressed),
            expected,
            "control: replacing an export's display name by its address must fail the words check"
        );
        assert_eq!(regressed.caller_nid, site.caller_nid);
    }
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
    let (probe, _) = Probe::new(Fake::tiny());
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

/// A caller of the title recorded with its C, and that C.
fn titles_caller() -> atlas_api::FunctionC {
    Fake::tiny()
        .recording()
        .c
        .iter()
        .find(|c| CorpusImage::of(&c.function.library).is_some())
        .cloned()
        .expect("a title's caller recorded with its C")
}

/// The code view on `caller`, its C held until release, `kept` planted as the C an earlier
/// run kept (current or not).
fn kept_harness(caller: &FunctionId, kept: Option<(atlas_api::FunctionC, bool)>) -> (H, Driver) {
    let mut fake = Fake::tiny();
    if let Some((c, current)) = kept {
        fake = fake.with_kept(c, current);
    }
    let (probe, driver) = Driver::new(fake, atlas_ui::cache::CHEAP * 2);
    driver.hold_query("function_c");
    let mut app = driver.ui(probe);
    app.show_tab(Tab::Code);
    app.sel.function = Some(caller.clone());
    (harness_sized(app, SIZE), driver)
}

/// Wait for a state, with wall time used only as a failing watchdog.
fn until(h: &mut H, done: impl Fn(&H) -> bool) {
    wait_for(|| {
        h.run_steps(1);
        done(h)
    });
}

/// ATL-84: a caller's C an earlier run kept is shown at once while its C is asked, with a quiet
/// note where the names its image is told changed since, then replaced by the C decompiled
/// again. The controls: a kept C still current says nothing; with none kept, the code is Loading
/// until its C answers.
#[test]
fn a_kept_callers_c_is_shown_at_once_and_replaced() {
    let c = titles_caller();
    let mut kept = c.clone();
    kept.lines[0].tokens[0].text = "kept_from_before".into();
    let shows_kept = |h: &H| {
        h.state()
            .code
            .shown_text()
            .iter()
            .any(|l| l.contains("kept_from_before"))
    };

    let (mut h, driver) = kept_harness(&c.function, Some((kept.clone(), false)));
    until(&mut h, shows_kept);
    until(&mut h, |h| has(h, words::KEPT_STALE));
    // The replacement cannot complete while the kept C and its note are checked.
    assert!(shows_kept(&h));
    driver.release();
    settle(&mut h, &driver);
    assert!(!shows_kept(&h), "replaced by the C answered");
    assert!(!has(&h, words::KEPT_STALE), "the note gone with it");
    assert_eq!(c.lines.len(), h.state().code.shown_text().len());

    // The control: current, shown with no note while replacement is held too.
    let (mut h, driver) = kept_harness(&c.function, Some((kept, true)));
    until(&mut h, shows_kept);
    driver.wait_started("function_c", 1);
    h.run_steps(1);
    assert!(!has(&h, words::KEPT_STALE));
    driver.release();
    settle(&mut h, &driver);

    // The control: none kept, Loading until the C answers.
    let (mut h, driver) = kept_harness(&c.function, None);
    until(&mut h, |h| has(h, "Loading…"));
    assert!(h.state().code.shown_text().is_empty());
    driver.release();
    settle(&mut h, &driver);
    assert!(!h.state().code.shown_text().is_empty());
}

/// How a call is followed (ATL-84, the owner's 2026-10-14: every way works in a caller opened
/// from Call sites, as in the code view).
#[derive(Clone, Copy, Debug)]
enum Way {
    /// Its token's menu, Follow it clicked.
    Menu,
    /// Its token selected, the palette (Cmd+K), Follow it typed and Enter: the default key map
    /// binds no key of its own to Follow it.
    Keys,
    /// Its call card, opened from its menu, clicked.
    Card,
}

/// The title's site whose caller (tiny_caller.c's sceTinyCallerTwo as the title's eboot.bin)
/// calls a function of its own image, clicked in the Call sites of sceTinyTakesPath: the window,
/// asked through `probe`, on its caller's C at the call; the caller and its C.
fn titles_caller_opened(probe: Probe) -> (H, FunctionId, atlas_api::FunctionC) {
    let driver = probe.driven.clone();
    let mut app = match &driver {
        Some(driver) => driver.ui(probe),
        None => AtlasUi::new(Box::new(probe)),
    };
    app.show_tab(Tab::Sites);
    app.sel.function = Some(takes_path());
    let mut h = harness_sized(app, SIZE);
    if let Some(driver) = &driver {
        settle(&mut h, driver);
    }
    let recording = Fake::tiny().recording().clone();
    let c_of = |f: &FunctionId| recording.c.iter().find(|c| c.function == *f).cloned();
    let fake = Fake::tiny();
    let sites =
        atlas_api::Atlas::call_sites(&fake, atlas_api::Atlas::revision(&fake), &takes_path())
            .expect("its sites recorded");
    let (site, c) = sites
        .groups
        .iter()
        .filter(|g| matches!(g.source, SiteSource::Corpus { .. }))
        .flat_map(|g| &g.sites)
        .find_map(|s| {
            let opens = s.opens.as_ref()?;
            let c = c_of(opens)?;
            let own = c.lines.iter().flat_map(|l| &l.calls).any(|k| {
                k.target
                    .as_ref()
                    .is_some_and(|t| t.library == opens.library)
            });
            own.then(|| (s.clone(), c))
        })
        .expect("a title's caller that calls a function of its own image, recorded");
    h.state_mut().sites.search = "CUSA99999".into();
    h.run_steps(4);
    button(&mut h, &words::site_caller(&site));
    if let Some(driver) = &driver {
        settle(&mut h, driver);
    }
    let caller = c.function.clone();
    assert_eq!(Some(&caller), h.state().code.followed.as_ref());
    (h, caller, c)
}

/// The token, its text and where call of `c` leading into `library` goes.
fn call_into(c: &atlas_api::FunctionC, library: &str) -> (atlas_api::TokenAt, String, FunctionId) {
    c.lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| {
            let (k, to) = l.calls.iter().enumerate().find_map(|(k, x)| {
                x.target
                    .clone()
                    .filter(|t| t.library == library)
                    .map(|t| (k, t))
            })?;
            let j = l
                .tokens
                .iter()
                .position(|t| t.subject == Some(atlas_api::Subject::Call { call: k }))?;
            let at = atlas_api::TokenAt {
                function: c.function.clone(),
                line: i,
                token: j,
            };
            Some((at, l.tokens[j].text.trim().to_string(), to))
        })
        .unwrap_or_else(|| panic!("no call into {library}"))
}

/// The call at `at` (its token `text`), followed `way`.
fn follow(h: &mut H, way: Way, at: &atlas_api::TokenAt, text: &str, card_title: &str) {
    h.state_mut().sel.token = Some(at.clone());
    h.run_steps(2);
    match way {
        Way::Menu => {
            h.key_press(egui::Key::Enter);
            h.run_steps(5);
            assert!(h.state().code.menu_open(), "no menu of {text}");
            button(h, "Follow it");
        }
        Way::Keys => {
            h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
            h.run_steps(4);
            h.get_by_role_and_label(Role::TextInput, atlas_ui::blocks::palette::FIELD_NAME)
                .type_text("Follow it");
            h.run_steps(3);
            h.key_press(egui::Key::Enter);
            h.run_steps(5);
        }
        Way::Card => {
            h.key_press(egui::Key::Enter);
            h.run_steps(5);
            button(h, "Keep its card open");
            assert!(h.state().code.card_open(), "no card of {text}");
            button(h, card_title);
        }
    }
}

/// ATL-84, the owner's 2026-10-14: in a title's caller opened from Call sites, a call of a function
/// of the same image is followed by its menu, by the keys and by its card to that function of the
/// same image, read only, its C drawn; Back returns to the caller. The control: before, the code
/// shows the caller and none of the function followed to.
#[test]
fn a_call_in_a_titles_caller_is_followed_in_its_image_and_back_returns() {
    for way in [Way::Menu, Way::Keys, Way::Card] {
        let (mut h, caller, c) = titles_caller_opened(Probe::new(Fake::tiny()).0);
        let (at, text, to) = call_into(&c, &caller.library);
        assert!(to.function.starts_with("fn_"), "{to:?}");
        let head = format!("Read only · {}", words::code_library(&caller.library));
        let theirs = Fake::tiny()
            .recording()
            .c
            .iter()
            .find(|x| x.function == to)
            .cloned()
            .expect("the function followed to, recorded");
        let signature: String = theirs.lines[0]
            .tokens
            .iter()
            .map(|t| t.text.as_str())
            .collect();
        assert!(
            !h.state()
                .code
                .shown_text()
                .iter()
                .any(|l| l.contains(&signature)),
            "{way:?}: the control: {signature} drawn before"
        );
        follow(&mut h, way, &at, &text, &format!("{}(…)", to.function));
        h.run_steps(6);
        assert_eq!(Some(&to), h.state().code.followed.as_ref(), "{way:?}");
        assert!(
            h.state()
                .code
                .shown_text()
                .iter()
                .any(|l| l.contains(&signature)),
            "{way:?}: {signature} not drawn"
        );
        assert!(has(&h, &head), "{way:?}: no {head:?}");
        button(&mut h, atlas_ui::blocks::code_view::BACK);
        assert_eq!(Some(&caller), h.state().code.followed.as_ref(), "{way:?}");
    }
}

/// ATL-84: in a title's caller opened from Call sites, a call of an import from a library of the
/// project is followed to that library's function, which is not read only; Back returns. The
/// control: the caller's code was said read only.
#[test]
fn a_call_in_a_titles_caller_is_followed_into_a_library_of_the_project() {
    let (mut h, caller, c) = titles_caller_opened(Probe::new(Fake::tiny()).0);
    let tiny = takes_path().library;
    // Not the function worked on, which Follow would show as the step's own.
    let (at, text, to) = c
        .lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| {
            let (k, to) = l.calls.iter().enumerate().find_map(|(k, x)| {
                x.target
                    .clone()
                    .filter(|t| t.library == tiny && *t != takes_path())
                    .map(|t| (k, t))
            })?;
            let j = l
                .tokens
                .iter()
                .position(|t| t.subject == Some(atlas_api::Subject::Call { call: k }))?;
            let at = atlas_api::TokenAt {
                function: caller.clone(),
                line: i,
                token: j,
            };
            Some((at, l.tokens[j].text.trim().to_string(), to))
        })
        .expect("a call of another function of tiny");
    let read_only = format!("Read only · {}", words::code_library(&caller.library));
    assert!(has(&h, &read_only), "the control: the caller is read only");
    follow(&mut h, Way::Menu, &at, &text, "");
    h.run_steps(6);
    assert_eq!(Some(&to), h.state().code.followed.as_ref());
    assert!(!has(&h, &read_only));
    assert!(!h.state().code.shown_text().is_empty(), "its C drawn");
    button(&mut h, atlas_ui::blocks::code_view::BACK);
    assert_eq!(Some(&caller), h.state().code.followed.as_ref());
}

/// ATL-84: a Follow whose answer is still asked (the project busy, as with a large title's image)
/// says Loading… in the status line, and goes once it answers. The control: answered at once,
/// nothing is said.
#[test]
fn a_follow_waiting_for_its_answer_says_so() {
    let (probe, driver) = Driver::new(Fake::tiny(), atlas_ui::cache::CHEAP * 2);
    let (mut h, caller, c) = titles_caller_opened(probe);
    driver.hold_query("follow");
    let (at, text, to) = call_into(&c, &caller.library);
    follow(&mut h, Way::Menu, &at, &text, "");
    assert_eq!(
        Some(&caller),
        h.state().code.followed.as_ref(),
        "not gone yet"
    );
    let loading = atlas_api::Refusal::Loading.to_string();
    assert_eq!(Some(&loading), h.state().status.as_ref());
    driver.release();
    settle(&mut h, &driver);
    assert_eq!(Some(&to), h.state().code.followed.as_ref());
    assert_ne!(Some(&loading), h.state().status.as_ref());
    // The control: answered at once.
    let (mut h, caller, c) = titles_caller_opened(Probe::new(Fake::tiny()).0);
    let (at, text, to) = call_into(&c, &caller.library);
    follow(&mut h, Way::Menu, &at, &text, "");
    assert_eq!(Some(&to), h.state().code.followed.as_ref());
    assert_ne!(Some(&loading), h.state().status.as_ref());
}

/// The view's menu of the line `token` is on, opened by a right click right of it.
fn line_menu(h: &mut H, token: &str) {
    use egui::{Event, Modifiers, PointerButton};
    let at = h
        .query_all_by_label(token)
        .next()
        .expect("the token drawn")
        .rect();
    let pos = egui::pos2(at.right() + 120.0, at.center().y);
    h.hover_at(pos);
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos,
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::default(),
        });
    }
    h.run_steps(5);
    assert!(h.state().code.view_menu_open(), "no menu of the line");
}

/// ATL-84, the owner's 2026-10-14: in a title's caller opened from Call sites, read only, the
/// line's menu offers Cite this line for the current step; it opens the step's source panel with
/// the title's image chosen and the line's address taken. The control: the library's own line is
/// cited as a_line_is_cited_for_the_current_step has it (code_view.rs), in the library's image.
#[test]
fn a_line_of_a_titles_caller_is_cited_from_its_menu() {
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.show_tab(Tab::Steps);
    app.show_tab(Tab::Sites);
    app.sel.function = Some(takes_path());
    let mut h = harness_sized(app, (1600.0, 1600.0));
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
    h.state_mut().sites.search = "CUSA99999".into();
    h.run_steps(4);
    button(&mut h, &words::site_caller(&site));
    h.run_steps(6);
    h.state_mut().code.both = false;
    h.run_steps(4);
    let c = {
        let a = h.state().atlas.as_ref();
        a.function_c(a.revision(), &caller).expect("its C")
    };
    let line = c
        .lines
        .iter()
        .position(|l| l.addresses.contains(&site.at))
        .expect("the call's line");
    let first = c.lines[line].addresses[0];
    let once = |text: &str| {
        c.lines
            .iter()
            .flat_map(|l| &l.tokens)
            .filter(|t| t.text.trim() == text)
            .count()
            == 1
    };
    let token = c.lines[line]
        .tokens
        .iter()
        .find(|t| t.text.trim().len() > 3 && once(t.text.trim()))
        .map(|t| t.text.trim().to_string())
        .expect("a token");
    line_menu(&mut h, &token);
    button(&mut h, atlas_ui::views::code::CITE_LINE);
    h.run_steps(6);
    let image = CorpusImage::of(&caller.library).expect("a title's image");
    assert!(
        has(&h, &words::corpus_row(&image)),
        "the title's image is not chosen"
    );
    assert_eq!(
        h.query_all_by_role_and_label(Role::TextInput, "address")
            .next()
            .and_then(|n| n.value()),
        Some(format!("{first:#x}")),
        "the line's address is not taken"
    );
}

/// ATL-84: in a title's caller opened from Call sites, read only, the call's menu offers Cite this
/// call for the current step, as the line's menu does: the step's source panel chooses the title's
/// image and takes the call's address. The control: the corpus kept, never the library's image
/// (the reading's pick names the corpus).
#[test]
fn a_call_of_a_titles_caller_is_cited_from_its_menu() {
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.show_tab(Tab::Steps);
    app.show_tab(Tab::Sites);
    app.sel.function = Some(takes_path());
    let mut h = harness_sized(app, (1600.0, 1600.0));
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
    h.state_mut().sites.search = "CUSA99999".into();
    h.run_steps(4);
    button(&mut h, &words::site_caller(&site));
    h.run_steps(6);
    h.state_mut().code.both = false;
    h.run_steps(4);
    let c = {
        let a = h.state().atlas.as_ref();
        a.function_c(a.revision(), &caller).expect("its C")
    };
    let (line, call) = c
        .lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.addresses.contains(&site.at))
        .find_map(|(i, l)| {
            l.tokens
                .iter()
                .find(|t| matches!(t.subject, Some(atlas_api::Subject::Call { .. })))
                .map(|t| (i, t.text.trim().to_string()))
        })
        .expect("the call's token on its line");
    let first = c.lines[line].addresses[0];
    support::right_click(&mut h, &call);
    button(&mut h, atlas_ui::views::code::CITE_CALL);
    h.run_steps(6);
    let image = CorpusImage::of(&caller.library).expect("a title's image");
    assert!(
        has(&h, &words::corpus_row(&image)),
        "the title's image is not chosen"
    );
    assert_eq!(
        h.query_all_by_role_and_label(Role::TextInput, "address")
            .next()
            .and_then(|n| n.value()),
        Some(format!("{first:#x}")),
        "the call's address is not taken"
    );
    let pick = h
        .state()
        .function
        .editing
        .as_ref()
        .and_then(|e| e.form.as_ref())
        .and_then(|f| f.panel_pick())
        .expect("a pick");
    assert_eq!(
        pick.get("corpus"),
        Some(&image.corpus),
        "the corpus is lost"
    );
    assert_eq!(pick.get("image"), Some(&image.image));
}
