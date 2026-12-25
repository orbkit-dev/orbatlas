//! ATL-55.7: the code view over atlas-fake's recording of atlas-app over tiny.c, by accessibility
//! label: the current step's places are marked and said; a local's pending name is tried and its
//! lines marked as what Apply would change, then as what the edit changed; Find counts and moves
//! between its matches; a line is cited for the current step, its address taken by the step's
//! source form; an argument of the function worked on is named in its step and its menu never
//! writes; a call followed keeps the step, its banner leads back or makes it the function worked
//! on. Every check with its control.

mod support;

use atlas_api::{FunctionId, Storage, Subject, TokenAt};
use atlas_fake::{typed, Fake};
use atlas_ui::views::code::{self, BACK_TO_STEP, CITE_LINE, GO_TO_STEP, PREVIEW_HINT, WORK_HERE};
use atlas_ui::views::code_diff;
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::{Event, Key, Modifiers, PointerButton};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use support::{harness_sized, has, right_click, shot};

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

/// sceTinyPassesSecond: `int4 sceTinyPassesSecond(int4 param_1,char *param_2)`, argument 2 handed
/// to sceTinyTakesPath, its local iVar1 written at 0x55b.
fn passes_second() -> FunctionId {
    tiny_fn("sceTinyPassesSecond")
}

fn open(f: &FunctionId) -> H {
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.show_tab(Tab::Code);
    app.sel.function = Some(f.clone());
    let mut h = harness_sized(app, SIZE);
    h.run_steps(3);
    h
}

fn button(h: &mut H, label: &str) {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .unwrap_or_else(|| panic!("no button {label:?}"))
        .click();
    h.run_steps(4);
}

fn marks(h: &H) -> code::Marks {
    let app = h.state();
    app.code.marks(app.atlas.as_ref(), &app.sel)
}

/// The lines of the C shown a token of which is `text`.
fn lines_with(h: &H, f: &FunctionId, text: &str) -> Vec<usize> {
    let app = h.state();
    let c = app
        .atlas
        .function_c(app.atlas.revision(), f)
        .expect("its C");
    c.lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.tokens.iter().any(|t| t.text.trim() == text))
        .map(|(i, _)| i)
        .collect()
}

/// The step of the function shown by its kind and position.
fn step(h: &H, f: &FunctionId, kind: &str, position: Option<usize>) -> usize {
    let app = h.state();
    app.atlas
        .steps(app.atlas.revision(), f)
        .expect("its steps")
        .steps
        .iter()
        .position(|s| s.kind == kind && s.position == position)
        .expect("the step")
}

/// Board `Main`: on argument 2's step every line using it is marked and the hint says so; on the
/// declaration's step its line. The control: a documentation step marks nothing in the code.
#[test]
fn the_current_steps_places_are_marked() {
    let f = passes_second();
    let mut h = open(&f);
    let k = step(&h, &f, "param", Some(1));
    h.state_mut().sel.step = Some(k);
    h.run_steps(3);
    let m = marks(&h);
    assert_eq!(m.places, lines_with(&h, &f, "param_2"));
    assert!(!m.places.is_empty());
    let hint = "Highlighted: every place argument 2 is used.";
    assert_eq!(m.hint.as_deref(), Some(hint));
    assert!(has(&h, hint), "the hint is not drawn");
    shot(&mut h, "places");
    // The name's step: the declaration.
    h.state_mut().sel.step = Some(step(&h, &f, "name", None));
    h.run_steps(3);
    assert_eq!(marks(&h).places, vec![0]);
    // The control.
    h.state_mut().sel.step = Some(step(&h, &f, "doc", None));
    h.run_steps(3);
    let m = marks(&h);
    assert!(m.places.is_empty() && m.hint.is_none(), "{m:?}");
    assert!(!has(&h, hint));
}

/// The text of the first token of iVar1 (sceTinyPassesSecond's local at 0x55b).
fn local_text(h: &H, f: &FunctionId) -> String {
    let app = h.state();
    let c = app
        .atlas
        .function_c(app.atlas.revision(), f)
        .expect("its C");
    c.lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find(|t| {
            matches!(&t.subject, Some(Subject::Local { storage: Storage::Register { at, .. } }) if at == "0x55b")
        })
        .map(|t| t.text.clone())
        .expect("the local")
}

fn type_into(h: &mut H, field: &str, text: &str) {
    support::input(h, field).click();
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(1);
    support::input(h, field).type_text(text);
    h.run_steps(4);
}

/// Board `Local`: the code is the pending edit's preview. A name typed is tried on the decompiler,
/// the code shows it and marks the lines Apply would change, and the panel counts them; applied,
/// the lines it changed are marked and said. The controls: before anything is typed nothing is
/// marked, and a name nothing was tried for marks the local's uses but shows nothing new.
#[test]
fn a_pending_name_is_previewed_in_the_code_and_its_lines_marked() {
    let f = passes_second();
    let mut h = open(&f);
    let local = local_text(&h, &f);
    right_click(&mut h, &local);
    button(&mut h, "Rename or retype…");
    assert!(h.state().code.customize_open());
    // The control: nothing typed, nothing pending.
    assert!(
        marks(&h).will.is_empty(),
        "marked before anything was typed"
    );
    assert!(!has(&h, PREVIEW_HINT));
    type_into(&mut h, "name", &typed::local(0));
    let m = marks(&h);
    let tried = lines_with(&h, &f, &local);
    assert!(!m.will.is_empty(), "nothing marked as what Apply changes");
    assert!(has(&h, PREVIEW_HINT));
    assert!(
        h.query_all_by_label(&typed::local(0)).count() >= 2,
        "the code does not show the name tried"
    );
    let n = m.will.len();
    let words = if n == 1 {
        "1 line changes".to_string()
    } else {
        format!("{n} lines change")
    };
    assert!(has(&h, &words), "the panel does not say {words:?}");
    shot(&mut h, "preview");
    button(&mut h, "Apply");
    assert!(!h.state().code.customize_open(), "Apply left the panel");
    let m = marks(&h);
    assert_eq!(m.changed, lines_with(&h, &f, &typed::local(0)));
    assert!(!m.changed.is_empty());
    // Tokens, not lines: the name at each of its places, and the declaration's type, which is the
    // person's now where it was decomp's reading.
    assert!(m.change.lines.is_empty(), "{m:?}");
    let marked = marked_tokens(&h, &f, &m.change);
    let named = marked.iter().filter(|t| **t == typed::local(0)).count();
    assert_eq!(named, local_places(&h, &f, &typed::local(0)), "{marked:?}");
    assert_eq!(marked.len(), named + 1, "{marked:?}");
    let said = code::changed_words(&format!("{} lines", m.changed.len()));
    assert!(has(&h, &said), "the hint does not say {said:?}");
    assert!(!tried.is_empty());
}

/// How many tokens of the C shown print `text`.
fn local_places(h: &H, f: &FunctionId, text: &str) -> usize {
    let app = h.state();
    let c = app
        .atlas
        .function_c(app.atlas.revision(), f)
        .expect("its C");
    c.lines
        .iter()
        .flat_map(|l| &l.tokens)
        .filter(|t| t.text.trim() == text)
        .count()
}

/// The texts of the tokens `change` marks on their own, in the C shown now.
fn marked_tokens(h: &H, f: &FunctionId, change: &code_diff::CodeChange) -> Vec<String> {
    let app = h.state();
    let c = app
        .atlas
        .function_c(app.atlas.revision(), f)
        .expect("its C");
    change
        .tokens
        .iter()
        .map(|(i, j)| c.lines[*i].tokens[*j].text.trim().to_string())
        .collect()
}

fn places(n: usize) -> String {
    if n == 1 {
        "1 place".to_string()
    } else {
        format!("{n} places")
    }
}

/// The owner, 2026-10-16: a function named marks its name where the C prints it and nothing else
/// of its C, and the hint says so. The control: before the edit nothing is marked.
#[test]
fn a_function_named_marks_its_name_alone() {
    let f = tiny_fn("QHb0dComj3M");
    let mut h = open(&f);
    let name = "sceTinyLogs";
    // The control: nothing changed yet.
    let m = marks(&h);
    assert!(m.change.is_empty() && m.changed.is_empty(), "{m:?}");
    assert!(!has(&h, "Changed by your last edit"));
    let against = h.state().atlas.revision();
    h.state_mut()
        .atlas
        .command(atlas_api::Command {
            against,
            edit: atlas_api::Edit::FunctionName {
                function: f.clone(),
                name: name.into(),
            },
        })
        .expect("named");
    h.run_steps(4);
    let m = marks(&h);
    let lines = lines_with(&h, &f, name);
    assert!(!lines.is_empty(), "the C does not print the name");
    assert_eq!(m.changed, lines);
    assert!(
        m.change.lines.is_empty() && m.change.comments.is_empty(),
        "{m:?}"
    );
    let marked = marked_tokens(&h, &f, &m.change);
    assert!(marked.iter().all(|t| t == name), "{marked:?}");
    let said = code::changed_words(&format!("{name} at {}", places(marked.len())));
    assert!(has(&h, &said), "the hint does not say {said:?}");
    shot(&mut h, "function-named");
}

/// Board `CodePanel`: Find counts the matches and is on the first, Enter and the arrows move
/// between them, Esc closes it. The control: a word the code does not hold finds none.
#[test]
fn find_counts_its_matches_and_moves_between_them() {
    let f = passes_second();
    let mut h = open(&f);
    let n = lines_with(&h, &f, "param_2").len();
    assert!(n >= 2, "{n}");
    h.key_press_modifiers(Modifiers::COMMAND, Key::F);
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, "find")
        .type_text("param_2");
    h.run_steps(3);
    assert!(has(&h, &format!("1 of {n}")));
    assert_eq!(h.state().code.find_current(), Some(0));
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert!(has(&h, &format!("2 of {n}")), "Enter did not move on");
    button(&mut h, atlas_ui::blocks::code_view::PREVIOUS_MATCH);
    assert!(has(&h, &format!("1 of {n}")), "↑ did not move back");
    shot(&mut h, "find-matches");
    button(&mut h, "Esc");
    assert!(h.state().code.find.is_none(), "Esc left Find open");
    // The control.
    h.key_press_modifiers(Modifiers::COMMAND, Key::F);
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, "find")
        .type_text("atlas_nowhere");
    h.run_steps(3);
    assert!(has(&h, "none found"));
    assert_eq!(h.state().code.find_current(), None);
}

/// The view's menu of line `line`, opened by a right click right of its last token.
fn line_menu(h: &mut H, token: &str) {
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

/// A line cited for the current step: the step's source form opens under its card, Code I read,
/// the line's first address typed. The control: a line that prints no instruction cannot be
/// cited, and says why.
#[test]
fn a_line_is_cited_for_the_current_step() {
    let f = tiny_fn("sceTinyTakesPath");
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.show_tab(Tab::Code);
    app.show_tab(Tab::Steps);
    app.sel.function = Some(f.clone());
    let mut h = harness_sized(app, (1600.0, 1600.0));
    h.run_steps(3);
    // The step shown is its description, which takes a source.
    let c = {
        let app = h.state();
        app.atlas
            .function_c(app.atlas.revision(), &f)
            .expect("its C")
    };
    let (line, first) = c
        .lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| l.addresses.first().map(|a| (i, *a)))
        .expect("a line printing an instruction");
    let token = c.lines[line]
        .tokens
        .iter()
        .rev()
        .find(|t| !t.text.trim().is_empty())
        .map(|t| t.text.trim().to_string())
        .expect("a token");
    line_menu(&mut h, &token);
    button(&mut h, CITE_LINE);
    assert_eq!(
        h.query_all_by_role_and_label(Role::TextInput, "address")
            .next()
            .and_then(|n| n.value()),
        Some(format!("{first:#x}")),
        "the line's address is not taken"
    );
    // The control: the declaration prints no instruction.
    let mut h = {
        let mut app = AtlasUi::new(Box::new(Fake::tiny()));
        app.show_tab(Tab::Code);
        app.sel.function = Some(f.clone());
        harness_sized(app, (1600.0, 1600.0))
    };
    h.run_steps(3);
    line_menu(&mut h, "sceTinyTakesPath");
    let cite = h.get_by_role_and_label(Role::Button, CITE_LINE);
    assert!(
        cite.accesskit_node().is_disabled(),
        "a declaration is cited"
    );
    assert_eq!(
        cite.value().as_deref(),
        Some("this line prints no instruction")
    );
}

/// Docs/ui/redesign.md 6: an argument of the function worked on is named in its step alone. Its
/// menu goes to the step, says the name goes to the header, and writes nothing. The control: a
/// local's menu names it for reading only, in place.
#[test]
fn an_arguments_menu_goes_to_its_step_and_writes_nothing() {
    let f = passes_second();
    let mut h = open(&f);
    let before = h.state().atlas.revision();
    let at = {
        let lines = lines_with(&h, &f, "param_2");
        let app = h.state();
        let c = app.atlas.function_c(app.atlas.revision(), &f).expect("C");
        let i = lines[0];
        TokenAt {
            function: f.clone(),
            line: i,
            token: c.lines[i]
                .tokens
                .iter()
                .position(|t| t.text.trim() == "param_2")
                .expect("param_2"),
        }
    };
    h.state_mut().sel.token = Some(at);
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(5);
    assert!(has(&h, "a name here goes to the header"));
    assert!(has(&h, GO_TO_STEP));
    assert!(
        !has(&h, "Rename or retype…"),
        "an argument is renamed in place"
    );
    button(&mut h, GO_TO_STEP);
    assert_eq!(h.state().sel.step, Some(step(&h, &f, "param", Some(1))));
    assert_eq!(h.state().atlas.revision(), before, "the menu wrote");
    // The control.
    let local = local_text(&h, &f);
    right_click(&mut h, &local);
    assert!(has(&h, "a name here is for reading only"));
    assert!(has(&h, "Rename or retype…"));
}

/// sceTinyPassesSecond over a recording whose C declares it with `parts` before `param_1`, and
/// whose first argument's step holds a take of the name `first`.
fn with_parameters_before(parts: &[(&str, atlas_api::TokenKind)]) -> (H, FunctionId) {
    let f = passes_second();
    let mut r = Fake::tiny().recording().clone();
    for c in r.c.iter_mut().filter(|c| c.function == f) {
        let line = c
            .lines
            .iter_mut()
            .find(|l| l.tokens.iter().any(|t| t.text == "param_1"))
            .expect("the declaration");
        let open = line.tokens.iter().position(|t| t.text == "(").expect("(");
        for (i, (text, kind)) in parts.iter().enumerate() {
            let mut token = line.tokens[open].clone();
            token.text = text.to_string();
            token.kind = *kind;
            line.tokens.insert(open + 1 + i, token);
        }
    }
    let steps = r.steps.iter_mut().find(|s| s.function == f).expect("steps");
    let first = steps
        .steps
        .iter_mut()
        .find(|s| s.kind == "param" && s.position == Some(0))
        .expect("argument 1's step");
    first.take = Some(atlas_api::StepTake {
        value: "first".into(),
        from: vec!["a test".into()],
        by: vec![],
        origin: atlas_api::Origin::Measured,
        edit: atlas_api::Edit::TakeSuggestion {
            function: f.clone(),
            index: 1,
            rank: 1,
        },
    });
    // Every token of the C answers its menu as a parameter does: with nothing of its own.
    let empty = r
        .menus
        .iter()
        .find(|(_, m)| matches!(m, Ok(m) if m.items.is_empty()))
        .expect("a menu of nothing")
        .1
        .clone();
    r.menus.retain(|(t, _)| t.function != f);
    let c = r.c.iter().find(|c| c.function == f).expect("its C");
    for (line, l) in c.lines.iter().enumerate() {
        for token in 0..l.tokens.len() {
            let at = TokenAt {
                function: f.clone(),
                line,
                token,
            };
            r.menus.push((at, empty.clone()));
        }
    }
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    app.show_tab(Tab::Code);
    app.sel.function = Some(f.clone());
    let mut h = harness_sized(app, SIZE);
    h.run_steps(3);
    (h, f)
}

/// Selects the first token of the C whose text is `text`.
fn select(h: &mut H, f: &FunctionId, text: &str) {
    let line = lines_with(h, f, text)[0];
    let token = {
        let app = h.state();
        let c = app.atlas.function_c(app.atlas.revision(), f).expect("C");
        c.lines[line]
            .tokens
            .iter()
            .position(|t| t.text.trim() == text)
            .expect("the token")
    };
    h.state_mut().sel.token = Some(TokenAt {
        function: f.clone(),
        line,
        token,
    });
    h.run_steps(2);
}

/// atl-107.57: a float in the C's declaration has no step, and those after it keep theirs. Over
/// f(double ratio, int4 param_1, char *param_2) the menu and F2 on `ratio` offer no argument's take
/// and go to no step, those on param_1 are argument 1's, and argument 1's card marks param_1's
/// lines, not ratio's. The controls: a pointer to a double in the float's place is argument 1
/// itself, and with nothing before it param_1 is.
#[test]
fn a_float_in_the_c_has_no_step_and_moves_none() {
    use atlas_api::TokenKind::{Operator, Parameter, Syntax, Type};
    let float = [
        ("double", Type),
        (" ", Syntax),
        ("ratio", Parameter),
        (",", Syntax),
    ];
    let guessed = [("float8", Type), float[1], float[2], float[3]];
    let pointer = [float[0], float[1], ("*", Operator), float[2], float[3]];
    let accept = "Accept first";
    // What the menu of `text` offers: argument 1's take, and a step to go to; then where F2 goes.
    let offered = |parts: &[(&str, atlas_api::TokenKind)], text: &str| {
        let (mut h, f) = with_parameters_before(parts);
        select(&mut h, &f, text);
        h.key_press(Key::Enter);
        h.run_steps(5);
        let menu = (has(&h, accept), has(&h, GO_TO_STEP));
        let (mut h, f) = with_parameters_before(parts);
        select(&mut h, &f, text);
        let before = h.state().sel.step;
        h.key_press(Key::F2);
        h.run_steps(4);
        let sel = h.state().sel.step;
        let position = sel.filter(|_| sel != before).and_then(|i| {
            let app = h.state();
            let steps = app.atlas.steps(app.atlas.revision(), &f).expect("steps");
            steps.steps[i].position
        });
        (menu, position)
    };
    for parts in [&float, &guessed] {
        assert_eq!(((false, false), None), offered(parts, "ratio"));
        assert_eq!(((true, true), Some(0)), offered(parts, "param_1"));
        assert_eq!(((false, true), Some(1)), offered(parts, "param_2"));
    }
    assert_eq!(((true, true), Some(0)), offered(&pointer, "ratio"));
    assert_eq!(((false, true), Some(1)), offered(&pointer, "param_1"));
    assert_eq!(((true, true), Some(0)), offered(&[], "param_1"));

    let marked = |parts: &[(&str, atlas_api::TokenKind)], argument: usize, text: &str| {
        let (mut h, f) = with_parameters_before(parts);
        let k = step(&h, &f, "param", Some(argument));
        h.state_mut().sel.step = Some(k);
        h.run_steps(3);
        assert!(!lines_with(&h, &f, text).is_empty());
        marks(&h).places == lines_with(&h, &f, text)
    };
    assert!(marked(&float, 0, "param_1"));
    assert!(!marked(&float, 0, "ratio"));
    assert!(marked(&pointer, 0, "ratio"));
    assert!(marked(&float, 1, "param_2"));
    assert!(!marked(&pointer, 1, "param_2"));
    assert!(marked(&pointer, 1, "param_1"));
    assert!(marked(&[], 1, "param_2"));
}

/// Board `CodePanel`: a call followed shows the callee's code under a banner, the step card and
/// the evidence staying on the function worked on; Back to my step returns, Work on this one
/// instead makes the callee the function worked on. The control: before the follow, no banner.
#[test]
fn a_call_followed_keeps_the_step_and_its_banner_leads_back() {
    let f = tiny_fn("pl1SObUN+Jg");
    let callee = tiny_fn("sceTinyTakesMode");
    let follow = |h: &mut H| {
        let at = {
            let app = h.state();
            let c = app.atlas.function_c(app.atlas.revision(), &f).expect("C");
            c.lines
                .iter()
                .enumerate()
                .find_map(|(i, l)| {
                    l.tokens
                        .iter()
                        .position(|t| {
                            t.text == "sceTinyTakesMode"
                                && matches!(t.subject, Some(Subject::Call { .. }))
                        })
                        .map(|j| TokenAt {
                            function: f.clone(),
                            line: i,
                            token: j,
                        })
                })
                .expect("the call")
        };
        h.state_mut().sel.token = Some(at);
        h.run_steps(2);
        h.key_press(Key::Enter);
        h.run_steps(5);
        button(h, "Follow it");
    };
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.sel.function = Some(f.clone());
    let mut h = harness_sized(app, SIZE);
    h.run_steps(3);
    assert!(!has(&h, BACK_TO_STEP), "a banner before any follow");
    follow(&mut h);
    assert_eq!(h.state().code.followed, Some(callee.clone()));
    assert_eq!(h.state().sel.function, Some(f.clone()), "the step moved");
    assert!(has(&h, BACK_TO_STEP));
    assert!(h
        .query_all_by_label_contains("You followed a call. Your open step is still")
        .next()
        .is_some());
    shot(&mut h, "followed-banner");
    button(&mut h, BACK_TO_STEP);
    assert_eq!(h.state().code.followed, None);
    assert!(h.state().code.back.is_empty());
    assert!(!has(&h, BACK_TO_STEP));
    follow(&mut h);
    button(&mut h, WORK_HERE);
    assert_eq!(h.state().sel.function, Some(callee));
    assert_eq!(h.state().code.followed, None);
}

/// The token `name`'s first place in the C of `f`.
fn token_at(h: &H, f: &FunctionId, name: &str) -> TokenAt {
    let app = h.state();
    let c = app.atlas.function_c(app.atlas.revision(), f).expect("C");
    c.lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| {
            l.tokens
                .iter()
                .position(|t| t.text.trim() == name)
                .map(|j| TokenAt {
                    function: f.clone(),
                    line: i,
                    token: j,
                })
        })
        .unwrap_or_else(|| panic!("no {name}"))
}

/// A local decomp keeps in a temporary (pl1SObUN+Jg's uVar1): its menu says so, lists
/// Rename or retype with why it cannot be chosen, and F2 opens nothing. The control: the
/// register local iVar2 of the same function is renamed in place.
#[test]
fn a_temporarys_menu_says_why_it_is_not_named() {
    let f = tiny_fn("pl1SObUN+Jg");
    let mut h = open(&f);
    let menu = |h: &mut H, name: &str| {
        h.state_mut().sel.token = Some(token_at(h, &f, name));
        h.run_steps(2);
        h.key_press(Key::Enter);
        h.run_steps(5);
    };
    menu(&mut h, "mode");
    assert!(
        h.query_all_by_label_contains("a local decomp keeps in a temporary")
            .next()
            .is_some(),
        "the menu does not say what it is"
    );
    let rename = h.get_by_role_and_label(Role::Button, "Rename or retype…");
    assert!(
        rename.accesskit_node().is_disabled(),
        "a temporary is renamed"
    );
    assert_eq!(rename.value().as_deref(), Some(atlas_app_why()));
    shot(&mut h, "temporary-menu");
    h.key_press(Key::Escape);
    h.run_steps(3);
    h.key_press(Key::F2);
    h.run_steps(4);
    assert!(!h.state().code.customize_open(), "a temporary was renamed");
    // The control.
    menu(&mut h, "iVar2");
    assert!(h
        .query_all_by_label_contains("a local decomp keeps in a temporary")
        .next()
        .is_none());
    let rename = h.get_by_role_and_label(Role::Button, "Rename or retype…");
    assert!(!rename.accesskit_node().is_disabled());
    shot(&mut h, "temporary-menu-control");
    h.key_press(Key::Escape);
    h.run_steps(3);
    h.key_press(Key::F2);
    h.run_steps(4);
    assert!(h.state().code.customize_open(), "iVar2 is not renamed");
}

/// The reason atlas-app gives, as recorded.
fn atlas_app_why() -> &'static str {
    "decomp keeps it in a temporary, with no register or stack slot to key a name by"
}
