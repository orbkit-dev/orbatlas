//! ATL-55.3: plain words on the surface (docs/ui/redesign.md rule 10 and section 3). Every view
//! of the window, over tiny's recordings (tiny.c: no code of Sony's), is walked: each function's
//! steps with their cards and evidence, its C, its assembly and a menu of each kind of token,
//! its manual and FreeBSD's page, the header, every API structure and its steps, this image's
//! structures, every range of module state, every family of names and every argument callers pass
//! constants to, the project, the palette (ATL-55.11: no menu bar) and the shortcut sheet. No text
//! drawn that is not
//! material (the C, a header, a manual page: the tool's output or the decompiler's, which this
//! stage leaves as it is) holds a decision or task id or a word section 3 retired. The controls: a
//! word planted where the window draws it verbatim is found, and the matcher finds each retired
//! word and passes the words that only look like one.

mod support;

use std::collections::BTreeMap;

use atlas_api::{FunctionId, Subject, TokenAt};
use atlas_fake::{Fake, Recording};
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::Key;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use support::plain::{offenders, raw, raw_offenders, retired, Material};

type H = Harness<'static, AtlasUi>;

/// Tall, so a long view is drawn whole and every row of it is scanned.
const SIZE: (f32, f32) = (1440.0, 2400.0);

fn material() -> Material {
    Material::of(&[atlas_fake::TINY, atlas_fake::STALE, atlas_fake::REVIEW])
}

/// What was found, by the text, with where it was drawn first.
#[derive(Default)]
struct Found(BTreeMap<String, String>);

impl Found {
    fn scan(&mut self, h: &H, m: &Material, at: &str) {
        for o in offenders(h, m) {
            self.0.entry(o).or_insert_with(|| at.to_string());
        }
    }

    fn report(&self) -> String {
        self.0
            .iter()
            .map(|(o, at)| format!("{at}: {o}"))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// The window over `r` showing `tabs` alone, `function` selected.
fn window(r: &Recording, tabs: Vec<Tab>, function: Option<FunctionId>) -> H {
    let mut app = AtlasUi::new(Box::new(Fake::new(r.clone())));
    for t in tabs.iter().rev() {
        app.show_tab(*t);
    }
    if let Some(f) = function {
        app.sel.function = Some(f);
    }
    let mut h = support::harness_sized(app, SIZE);
    h.run_steps(4);
    h
}

/// The labels of the buttons drawn that start with `prefix`, in order, once each.
fn buttons(h: &H, prefix: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for n in h.query_all_by_role(Role::Button) {
        if let Some(l) = n.accesskit_node().label() {
            if l.starts_with(prefix) && !out.contains(&l) {
                out.push(l);
            }
        }
    }
    out
}

fn press(h: &mut H, label: &str) -> bool {
    let pressed = match h.query_all_by_role_and_label(Role::Button, label).next() {
        Some(n) => {
            n.click();
            true
        }
        None => false,
    };
    if pressed {
        h.run_steps(4);
    }
    pressed
}

/// A store typed into the store's check (ATL-55.10), checked as it is typed.
fn type_store(h: &mut H, path: &str) {
    let found = match h
        .query_all_by_role_and_label(Role::TextInput, "store directory")
        .next()
    {
        Some(n) => {
            n.click();
            true
        }
        None => false,
    };
    if found {
        h.run_steps(1);
        h.get_by_role_and_label(Role::TextInput, "store directory")
            .type_text(path);
        h.run_steps(4);
    }
}

/// Every step of the view shown, its card and its evidence (ATL-55.4: drawn beside it), each
/// scanned.
fn steps(h: &mut H, m: &Material, found: &mut Found, at: &str) {
    for step in buttons(h, "step ") {
        if !press(h, &step) {
            continue;
        }
        found.scan(h, m, &format!("{at}, {step}"));
    }
}

/// The functions tiny records steps of, and those it records the C of.
fn functions(r: &Recording) -> Vec<FunctionId> {
    let mut out: Vec<FunctionId> = r.steps.iter().map(|s| s.function.clone()).collect();
    for c in &r.c {
        if !out.contains(&c.function) {
            out.push(c.function.clone());
        }
    }
    out
}

/// The walk over `r`: everything found, by where it was drawn.
fn walk(r: &Recording) -> Found {
    let m = material();
    let mut found = Found::default();
    // Each function: its steps, and the views of its side of the subject.
    for f in functions(r) {
        let name = &f.function;
        // ATL-55.4: the steps beside their evidence, so each step's evidence is scanned with it.
        let mut h = window(r, vec![Tab::Steps], Some(f.clone()));
        h.state_mut().show_tab(Tab::Evidence);
        h.state_mut().show_tab(Tab::Steps);
        h.run_steps(4);
        found.scan(&h, &m, &format!("{name}: Steps"));
        steps(&mut h, &m, &mut found, &format!("{name}: Steps"));
        for tab in [
            Tab::Evidence,
            Tab::Manual,
            Tab::Freebsd,
            Tab::Header,
            Tab::Functions,
        ] {
            let h = window(r, vec![tab], Some(f.clone()));
            found.scan(&h, &m, &format!("{name}: {tab:?}"));
        }
        // The C, the assembly, and a menu of each kind of token the C has.
        let mut h = window(r, vec![Tab::Code], Some(f.clone()));
        found.scan(&h, &m, &format!("{name}: the C"));
        let kinds: Vec<TokenAt> =
            r.c.iter()
                .filter(|c| c.function == f)
                .flat_map(|c| {
                    let mut seen: Vec<std::mem::Discriminant<Subject>> = Vec::new();
                    let mut at = Vec::new();
                    for (i, l) in c.lines.iter().enumerate() {
                        for (j, t) in l.tokens.iter().enumerate() {
                            let Some(s) = &t.subject else { continue };
                            let d = std::mem::discriminant(s);
                            if !seen.contains(&d) {
                                seen.push(d);
                                at.push(TokenAt {
                                    function: f.clone(),
                                    line: i,
                                    token: j,
                                });
                            }
                        }
                    }
                    at
                })
                .collect();
        for token in kinds {
            h.state_mut().sel.token = Some(token.clone());
            h.run_steps(2);
            h.key_press(Key::Enter);
            h.run_steps(4);
            found.scan(&h, &m, &format!("{name}: the menu of {token:?}"));
            h.key_press(Key::Escape);
            h.run_steps(2);
        }
        h.state_mut().sel.token = None;
        if press(&mut h, atlas_ui::views::code::ASSEMBLY) {
            found.scan(&h, &m, &format!("{name}: the assembly"));
        }
    }
    let first = functions(r).into_iter().next();
    // The functions list in each of its views.
    for view in atlas_api::ListView::ALL {
        let mut app = AtlasUi::new(Box::new(Fake::new(r.clone())));
        app.show_tab(Tab::Functions);
        app.sel.function = first.clone();
        app.functions.view = view;
        let mut h = support::harness_sized(app, SIZE);
        h.run_steps(4);
        found.scan(&h, &m, &format!("the functions list, {view:?}"));
    }
    // Every API structure and its steps, and this image's structures.
    for l in &r.layout {
        let mut h = window(r, vec![Tab::Structures], first.clone());
        h.state_mut().sel.edit_api_structure(&l.key);
        h.run_steps(4);
        found.scan(&h, &m, &format!("Structures, {}", l.key));
        steps(&mut h, &m, &mut found, &format!("Structures, {}", l.key));
    }
    for s in &r.structures.lists {
        let Ok(list) = &s.1 else { continue };
        for st in &list.structures {
            let mut h = window(r, vec![Tab::Structures], Some(s.0.clone()));
            h.state_mut().sel.edit_image_structure(&st.name);
            h.run_steps(4);
            found.scan(&h, &m, &format!("Structures, this image's {}", st.name));
        }
    }
    // Every range of module state and its steps.
    for (library, ranges) in &r.module_state {
        for range in ranges {
            let f = r
                .functions
                .iter()
                .map(|(f, _)| f.clone())
                .find(|f| f.library == *library);
            let mut h = window(r, vec![Tab::ModuleState], f);
            h.state_mut().sel.range = Some((range.start, range.end));
            h.run_steps(4);
            let at = format!("Module state, {:#x}", range.start);
            found.scan(&h, &m, &at);
            steps(&mut h, &m, &mut found, &at);
        }
    }
    // Every family of names and its steps, every argument callers pass constants to.
    let constants_of = r
        .arg_values
        .first()
        .map(|v| v.function.clone())
        .or(first.clone());
    let mut h = window(r, vec![Tab::Constants], constants_of.clone());
    found.scan(&h, &m, "Constants");
    let rows: Vec<String> = r
        .constants
        .iter()
        .flat_map(|c| {
            c.groups
                .iter()
                .flat_map(|g| g.rows.iter().map(|row| row.name.clone()))
                .chain(c.arguments.iter().map(|a| {
                    format!(
                        "{} · {}",
                        a.function,
                        atlas_ui::words::argument(a.argument.1)
                    )
                }))
                .collect::<Vec<_>>()
        })
        .collect();
    for row in rows {
        let mut h2 = window(r, vec![Tab::Constants], constants_of.clone());
        if press(&mut h2, &row) {
            found.scan(&h2, &m, &format!("Constants, {row}"));
            steps(&mut h2, &m, &mut found, &format!("Constants, {row}"));
            for b in [
                atlas_ui::views::constants::MY_OWN,
                atlas_ui::views::constants::FAMILY_FOR_IT,
            ] {
                if press(&mut h2, b) {
                    found.scan(&h2, &m, &format!("Constants, {row}, {b}"));
                    h2.key_press(Key::Escape);
                    h2.run_steps(3);
                }
            }
        }
    }
    if press(&mut h, atlas_ui::views::constants::NEW_FAMILY) {
        found.scan(&h, &m, "Constants, a new family");
    }
    // The project, the menus of the menu bar, the palette.
    let mut h = window(r, vec![Tab::Project, Tab::Steps], first.clone());
    found.scan(&h, &m, "Project");
    // ATL-55.10: the project's dialogs, each in the result's place.
    for (panel, close) in [
        (atlas_ui::words::OPEN_ANOTHER, atlas_ui::words::CANCEL),
        (atlas_ui::words::ADD_DUMP, atlas_ui::words::CANCEL),
        (atlas_ui::words::ADD_TITLE, atlas_ui::words::CANCEL),
    ] {
        if press(&mut h, panel) {
            found.scan(&h, &m, &format!("Project, {panel}"));
            press(&mut h, close);
        }
    }
    if press(&mut h, atlas_ui::words::ANOTHER_STORE) {
        type_store(&mut h, "../store");
        found.scan(&h, &m, "Project, another store");
        press(&mut h, &atlas_ui::words::keep_store("../store"));
    }
    // ATL-55.10: the header, each declaration selected.
    let mut hd = window(r, vec![Tab::Header], first.clone());
    found.scan(&hd, &m, "Header");
    for d in buttons(&hd, "declaration ") {
        if press(&mut hd, &d) {
            found.scan(&hd, &m, &format!("Header, {d}"));
        }
    }
    // ATL-55.11: no menu bar. The palette, nothing typed, each group's commands found and the
    // functions a search finds; the shortcut sheet; what the context line opens.
    h.state_mut().palette.show();
    h.run_steps(4);
    found.scan(&h, &m, "the palette");
    for g in atlas_ui::shell::Group::ALL {
        h.state_mut().palette.query = g.title().into();
        h.run_steps(3);
        found.scan(&h, &m, &format!("the palette, {}", g.title()));
    }
    h.state_mut().palette.query = "Takes".into();
    h.run_steps(3);
    found.scan(&h, &m, "the palette, functions found");
    // ATL-103: an address typed, in a function and in none.
    for q in ["0xba4", "0x100000"] {
        h.state_mut().palette.query = q.into();
        h.run_steps(3);
        found.scan(&h, &m, &format!("the palette, {q}"));
    }
    h.state_mut().palette.open = false;
    h.state_mut().sheet = true;
    h.run_steps(3);
    found.scan(&h, &m, "the shortcut sheet");
    h.state_mut().sheet = false;
    h.state_mut().versions_open = true;
    h.run_steps(3);
    found.scan(&h, &m, "what is looked at");
    h.state_mut().versions_open = false;
    found
}

/// No view of the window over tiny's recordings draws a decision or task id or a retired word.
#[test]
fn every_view_draws_plain_words() {
    let found = walk(Fake::tiny().recording());
    assert!(
        found.0.is_empty(),
        "words section 3 retired, drawn:\n{}",
        found.report()
    );
}

/// The control: a function named with a task id and a retired word, which the list draws as it is
/// given, is found; and so is a refusal whose words the window takes off only where it words them.
#[test]
fn control_a_word_planted_where_it_is_drawn_verbatim_is_found() {
    let mut r = Fake::tiny().recording().clone();
    let planted = "planted ATL-99 exhausted";
    let (f, _) = r.functions[0].clone();
    for (g, n) in &mut r.functions {
        if *g == f {
            *n = planted.into();
        }
    }
    for (_, l) in &mut r.function_views.lists {
        if let Ok(l) = l {
            for g in &mut l.groups {
                for row in &mut g.rows {
                    if row.function == f {
                        row.name = planted.into();
                    }
                }
            }
        }
    }
    let m = material();
    let mut found = Found::default();
    let h = window(&r, vec![Tab::Functions], Some(f.clone()));
    found.scan(&h, &m, "the functions list, planted");
    assert!(
        found.0.keys().any(|o| o.contains(planted)),
        "the planted name is not found:\n{}",
        found.report()
    );
    // And the same recording unplanted draws none of it.
    let mut found = Found::default();
    let h = window(Fake::tiny().recording(), vec![Tab::Functions], Some(f));
    found.scan(&h, &m, "the functions list");
    assert!(found.0.is_empty(), "{}", found.report());
}

/// The matcher: each retired word is found as a word, the ids by their number; a word that only
/// looks like one (a file's path, a word inside another, an id with no number) is not.
#[test]
fn the_matcher_finds_each_retired_word_and_only_it() {
    for (text, words) in [
        ("see decision-14", vec!["decision-#"]),
        ("ABI-152's candidate", vec!["ABI-#"]),
        ("(ATL-46)", vec!["ATL-#"]),
        ("3 exhausted", vec!["exhausted"]),
        ("arg 0 name", vec!["arg #"]),
        ("floor 2 .. no ceiling", vec!["floor", "ceiling"]),
        ("the arity", vec!["arity"]),
        ("from names/", vec!["names/"]),
        (
            "iVar1 · annotations/, this image only",
            vec!["annotations/", "this image only"],
        ),
        ("Ghidra's guess", vec!["Ghidra's guess"]),
        ("Customize variable…", vec!["Customize variable"]),
        ("Name it…", vec!["Name it"]),
        ("the listing", vec!["the listing"]),
        ("Bind to set…", vec!["Bind"]),
        ("3 untouched", vec!["untouched"]),
        ("the gap at +0x34", vec!["gap"]),
        ("no after-preview: refused", vec!["after-preview"]),
    ] {
        assert_eq!(retired(text), words, "{text:?}");
    }
    for text in [
        "names/libSceTiny.yaml",
        "saved in annotations/ps4/11.00/libSceTiny.yaml",
        "argument 1",
        "ABI-x",
        "arguments",
        "the floors of a house",
        "ceilinged",
        "argue 0",
        // Board Main's own words: an argument handed on as it is.
        "Argument 2 goes to rename untouched.",
        // ATL-55.13 (12.5): bytes no field claims.
        "4 untouched bytes at +0x34",
        "Leave them untouched",
        "a gapless run",
    ] {
        assert_eq!(retired(text), Vec::<&str>::new(), "{text:?}");
    }
}

/// A documentation step's result draws the page rendered, as the Manual view does: its headings'
/// words and no mdoc, its file-header comment (which says an id) nowhere. The material is that
/// rendered page, so a comment of its mdoc drawn would be found. The controls: the mdoc comment is
/// not material, and the rendered page's own line is.
#[test]
fn a_documentation_step_s_result_draws_the_rendered_page() {
    let fake = Fake::tiny();
    let r = fake.recording();
    let m = material();
    let (f, result) = r
        .results
        .iter()
        .find_map(|(f, x)| {
            x.as_ref()
                .ok()
                .filter(|x| !x.page.is_empty())
                .map(|x| (f, x))
        })
        .expect("a function with a page");
    let mut h = window(r, vec![Tab::Steps], Some(f.clone()));
    let doc = buttons(&h, "step ")
        .into_iter()
        .find(|b| b.contains("escription"))
        .expect("a description step");
    assert!(press(&mut h, &doc), "{doc}");
    let drawn = support::plain::drawn(&h);
    let lines: Vec<&str> = drawn.iter().flat_map(|t| t.lines()).collect();
    let mdoc = |l: &&&str| {
        let l = l.trim_start_matches(['+', '-', ' ']);
        l.starts_with(".Sh") || l.starts_with(".\\\"") || l.starts_with(".Nm")
    };
    assert!(
        !lines.iter().any(|l| mdoc(&l)),
        "mdoc drawn: {:?}",
        lines.iter().filter(mdoc).collect::<Vec<_>>()
    );
    // NAME's heading and its line, as the Manual view shows them (the panel scrolls: what is
    // drawn is its top).
    let at = result
        .page
        .iter()
        .position(|l| l == "# NAME")
        .expect("a NAME");
    let name = result.page[at + 1..]
        .iter()
        .find(|l| !l.trim().is_empty())
        .map(|l| atlas_ui::blocks::prose::inline(l.trim()))
        .expect("NAME's line");
    for shown in ["NAME", name.as_str()] {
        assert!(
            lines.iter().any(|l| l.trim() == shown),
            "{shown}: {lines:?}"
        );
    }
    let comment = result
        .manual
        .iter()
        .find(|l| l.starts_with(".\\\"") && !retired(l).is_empty())
        .expect("an mdoc comment saying an id");
    assert!(!m.holds(comment), "the mdoc comment is material: {comment}");
    let shown = atlas_ui::blocks::prose::page_blocks(&result.page)
        .iter()
        .map(|b| b.prose.words())
        .find(|l| !retired(l).is_empty())
        .expect("a block of the page saying an id");
    assert!(m.holds(&shown), "{shown}");
}

/// ATL-55.12: the step card and the evidence of every step of every function tiny records (each
/// step shown, its evidence beside it) say what was measured in sentences: no key of measured/
/// or names/, no argument counted from 0, no firmware tag. Every other text drawn with them is
/// scanned too, the material left out.
fn raw_walk(r: &Recording) -> Found {
    let m = material();
    let mut found = Found::default();
    for f in functions(r) {
        let name = &f.function;
        let mut h = window(r, vec![Tab::Steps], Some(f.clone()));
        h.state_mut().show_tab(Tab::Evidence);
        h.state_mut().show_tab(Tab::Steps);
        h.run_steps(4);
        for step in buttons(&h, "step ") {
            if !press(&mut h, &step) {
                continue;
            }
            for o in raw_offenders(&h, &m) {
                found
                    .0
                    .entry(o)
                    .or_insert_with(|| format!("{name}, {step}"));
            }
        }
    }
    found
}

#[test]
fn the_card_and_the_evidence_say_no_raw_terms() {
    let found = raw_walk(Fake::tiny().recording());
    assert!(
        found.0.is_empty(),
        "raw terms in the card or the evidence:\n{}",
        found.report()
    );
}

/// The control: a use the front end has no word for, worded with a key, a 0-based argument and a
/// firmware tag, planted in one step's evidence, is found where the evidence draws it.
#[test]
fn control_a_raw_term_planted_in_the_evidence_is_found() {
    let mut r = Fake::tiny().recording().clone();
    let planted = "float_ceiling #0 [ps4 11.00]";
    let (at, entries) = r
        .function_views
        .evidence
        .iter_mut()
        .find_map(|(at, e)| {
            e.as_mut()
                .ok()
                .filter(|e| !e.is_empty())
                .map(|e| (at.clone(), e))
        })
        .expect("a step with evidence");
    entries[0].fact = atlas_api::Fact::Use {
        position: 0,
        float: false,
        how: atlas_api::UseKind::Other(planted.into()),
    };
    let m = material();
    let mut h = window(&r, vec![Tab::Evidence], Some(at.function.clone()));
    h.state_mut().sel.step = Some(at.step);
    h.run_steps(6);
    let found = raw_offenders(&h, &m);
    assert!(
        found
            .iter()
            .any(|o| o.contains("float_ceiling") && o.contains("#N")),
        "the planted term is not found: {found:?}"
    );
}

/// The matcher: a key, a 0-based argument and a firmware tag are found; a C type, a function's
/// label, a path and a sentence are not.
#[test]
fn the_raw_matcher_finds_keys_counts_from_zero_and_tags() {
    for (text, words) in [
        ("float_ceiling 0", vec!["float_ceiling"]),
        ("classes #0 int", vec!["#N"]),
        ("no (prologue) [ps4 11.00]", vec!["[ps4…]"]),
        ("see_also", vec!["see_also"]),
        ("params.0: name and type", vec!["params.N"]),
    ] {
        assert_eq!(raw(text), words, "{text:?}");
    }
    for text in [
        "uint32_t len",
        "size_t n",
        "libSceTiny.sprx fn_6e0",
        "int32_t",
        "The code uses 8 bytes of argument 2.",
        "#ifdef __cplusplus",
        "param_2",
        "params. of a page",
        "sce_symbols at 5ce500000000, its hash is this NID",
    ] {
        assert_eq!(raw(text), Vec::<String>::new(), "{text:?}");
    }
}

/// ATL-55.10: Review over the review project's recording, each of its pull requests reviewed and
/// each tab of what a change does, draws plain words. The control is the walk's: a word planted
/// where it is drawn verbatim is found.
#[test]
fn review_draws_plain_words() {
    let mut r = Fake::tiny().recording().clone();
    let v = Fake::review().recording().clone();
    r.project = v.project;
    r.jobs = v.jobs;
    let m = material();
    let mut found = Found::default();
    let mut h = window(&r, vec![Tab::Review], None);
    found.scan(&h, &m, "Review, none");
    for pr in ["pr/name", "pr/contradiction"] {
        {
            let app = h.state_mut();
            let mut status = None;
            let job = atlas_api::Job::Review { pr: pr.into() };
            app.jobs.start(&mut *app.atlas, job, &mut status);
        }
        for _ in 0..400 {
            if h.state().jobs.ended.is_some() {
                break;
            }
            h.run_steps(1);
        }
        h.run_steps(4);
        found.scan(&h, &m, &format!("Review, {pr}"));
        for tab in [atlas_ui::words::TAB_MANUAL, atlas_ui::words::TAB_C] {
            if press(&mut h, tab) {
                found.scan(&h, &m, &format!("Review, {pr}, {tab}"));
            }
        }
        press(&mut h, atlas_ui::words::CHECKER_OWN);
        found.scan(&h, &m, &format!("Review, {pr}, the checker's own"));
        for o in raw_offenders(&h, &m) {
            found
                .0
                .entry(o)
                .or_insert_with(|| format!("Review, {pr}, raw"));
        }
    }
    assert!(
        found.0.is_empty(),
        "words section 3 retired, drawn:\n{}",
        found.report()
    );
}
