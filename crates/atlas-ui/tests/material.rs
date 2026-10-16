//! ATL-55.8, redesign stage 6, over atlas-fake's recording of atlas-app over tiny.c: the material
//! switches by step (the manual page for a documentation step, the code for the others) and the
//! person's choice holds for the step it was made at; an errno-wrapper's ERRORS are ticked on the
//! manual page, each error the value it returns, and the card takes what is ticked; FreeBSD's page
//! is asked for in the evidence column's place; the assembly beside the C follows a line clicked on
//! either side, and an instruction is cited for the step. Every check with its control.

mod support;

use atlas_api::{CarrySection, FunctionId};
use atlas_fake::Fake;
use atlas_ui::blocks::manual_page as mp;
use atlas_ui::workspace::Material;
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use support::{harness_sized, has};

type H = Harness<'static, AtlasUi>;

fn named(name: &str) -> FunctionId {
    let f = Fake::tiny();
    let r = f.recording();
    r.c.iter()
        .find(|c| c.name == name)
        .map(|c| c.function.clone())
        .or_else(|| {
            r.functions
                .iter()
                .find(|(_, n)| n == name)
                .map(|(f, _)| f.clone())
        })
        .unwrap_or_else(|| panic!("{name} is not recorded"))
}

fn window(name: &str) -> H {
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.sel.function = Some(named(name));
    // Tall enough that every step's row is drawn.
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

fn step(h: &mut H, label: &str) {
    click(h, &format!("step {label}"));
}

/// Docs/ui/redesign.md 4: the manual page for a documentation step, the code for the others; the
/// person's choice holds for the step it was made at, and the next step is by its kind again.
#[test]
fn the_material_switches_by_step_and_the_person_s_choice_holds_for_that_step() {
    let mut h = window("sceTinyTakesPath");
    step(&mut h, "description");
    assert_eq!(h.state().material, Material::Manual);
    assert!(h.state().shown(Tab::Manual));
    assert!(has(&h, &mp::section_label("DESCRIPTION")));
    step(&mut h, "name");
    assert_eq!(h.state().material, Material::Code);
    assert!(h.state().shown(Tab::Code));
    // The person's choice, for the step shown.
    step(&mut h, "description");
    button(&mut h, atlas_ui::MATERIAL_C);
    assert_eq!(h.state().material, Material::Code);
    h.run_steps(4);
    assert_eq!(
        h.state().material,
        Material::Code,
        "the choice did not hold"
    );
    // Control: another step, and back, is by the step again.
    step(&mut h, "name");
    step(&mut h, "description");
    assert_eq!(h.state().material, Material::Manual);
}

/// Board `Errors`: an errno-wrapper's ERRORS on the manual page, each error the value it
/// returns, those naming no argument it lacks ticked; the card proposes what is ticked, and its
/// button carries it, one edit. The control: before the button, a tick changes nothing.
#[test]
fn an_errno_wrapper_s_errors_are_ticked_on_the_page_and_taken_by_the_card() {
    let mut h = window("sceTinyErrnoWrapper");
    step(&mut h, "errors");
    assert_eq!(h.state().material, Material::Manual);
    for (code, value) in [("EINVAL", "0x80020016"), ("EAGAIN", "0x80020023")] {
        assert!(has(&h, code) && has(&h, value), "{code} {value}");
    }
    let tick = |code: &str| mp::tick_label("ERRORS", code);
    let ticked = |h: &H, code: &str| {
        h.get_by_role_and_label(Role::CheckBox, &tick(code))
            .accesskit_node()
            .toggled()
            == Some(egui::accesskit::Toggled::True)
    };
    assert!(ticked(&h, "EINVAL") && ticked(&h, "EAGAIN") && !ticked(&h, "EFAULT"));
    let says = |h: &H, words: &str| h.query_all_by_label_contains(words).next().is_some();
    assert!(says(
        &h,
        "2 errors of FreeBSD's ERRORS, as the values it returns"
    ));
    let rev = h.state().atlas.revision();
    h.get_by_role_and_label(Role::CheckBox, &tick("EAGAIN"))
        .click();
    h.run_steps(4);
    assert_eq!(
        h.state().atlas.revision(),
        rev,
        "a tick before the card is an edit"
    );
    assert!(says(
        &h,
        "1 error of FreeBSD's ERRORS, as the values it returns"
    ));
    button(&mut h, "Accept the ticked errors");
    assert_eq!(h.state().atlas.revision().0, rev.0 + 1);
    let f = named("sceTinyErrnoWrapper");
    let carried = {
        let app = h.state();
        app.atlas
            .carry(app.atlas.revision(), &f)
            .expect("the carry")
            .sections
            .into_iter()
            .find(|s| s.section == CarrySection::Errors)
            .expect("ERRORS")
    };
    assert!(carried.carried);
    let ids: Vec<String> = carried
        .paragraphs
        .iter()
        .filter(|p| p.ticked)
        .map(|p| p.id.clone())
        .collect();
    assert_eq!(vec!["EINVAL".to_string()], ids);
}

/// Board `Errors`: FreeBSD's page asked for in the evidence column's place, the step's section
/// pulled from it; Back to the evidence puts the evidence back.
#[test]
fn freebsd_s_page_is_asked_for_and_the_step_s_section_pulled_from_it() {
    let mut h = window("sceTinyErrnoWrapper");
    step(&mut h, "errors");
    h.state_mut().show_tab(Tab::Freebsd);
    h.run_steps(4);
    assert!(has(&h, "FreeBSD's page: sceTinyErrnoWrapper(2)"));
    assert!(has(&h, "FreeBSD's ERRORS"));
    let rev = h.state().atlas.revision();
    button(&mut h, "Pull into ERRORS");
    assert_eq!(
        h.state().atlas.revision().0,
        rev.0 + 1,
        "nothing was pulled"
    );
    button(&mut h, "Back to the evidence");
    assert!(h.state().shown(Tab::Evidence));
    // Control: a function no page matches says so, and its first way on opens the manual page.
    let mut h = window("sceTinyTakesMode");
    step(&mut h, "argument count");
    h.state_mut().show_tab(Tab::Freebsd);
    h.run_steps(4);
    assert!(has(&h, "none matches"));
    assert_eq!(h.state().material, Material::Code);
    button(&mut h, atlas_ui::blocks::freebsd_page::OPEN_MANUAL);
    assert_eq!(h.state().material, Material::Manual);
}

/// Board `Assembly`: the C and the assembly side by side; an instruction clicked outlines the line
/// of the C it came from, and its menu cites it for the current step, the step's source form
/// taking its address as code read. The control: a label of the assembly is no instruction, and
/// cannot be cited.
#[test]
fn the_assembly_beside_the_c_follows_a_click_and_an_instruction_is_cited() {
    let mut h = window("sceTinyErrnoWrapper");
    step(&mut h, "argument 1");
    button(&mut h, atlas_ui::MATERIAL_BOTH);
    assert!(h.state().code.both);
    assert!(has(&h, atlas_ui::views::code::ARRIVE));
    let lea = h
        .query_all_by_label("lea")
        .next()
        .expect("an instruction drawn")
        .rect();
    h.hover_at(lea.center());
    click(&mut h, "lea");
    let k = h.state().code.asm_pick.expect("the instruction picked");
    // Its menu: cite it for the current step.
    h.hover_at(lea.center());
    h.event(egui::Event::PointerButton {
        pos: lea.center(),
        button: egui::PointerButton::Secondary,
        pressed: true,
        modifiers: egui::Modifiers::default(),
    });
    h.event(egui::Event::PointerButton {
        pos: lea.center(),
        button: egui::PointerButton::Secondary,
        pressed: false,
        modifiers: egui::Modifiers::default(),
    });
    h.run_steps(4);
    assert!(has(&h, atlas_ui::views::code::CITE_INSTRUCTION));
    click(&mut h, atlas_ui::views::code::CITE_INSTRUCTION);
    h.run_steps(6);
    // The step's source panel takes it (ATL-55.14): open in the evidence column, its pick the
    // code read there.
    assert!(
        support::has_in(
            &h,
            support::panel(&h),
            atlas_ui::words::opened_with(atlas_ui::words::Opened::Cite)
        ),
        "the source panel is not open"
    );
    support::shot(&mut h, "source-cite");
    let pick = h
        .state()
        .function
        .editing
        .as_ref()
        .and_then(|e| e.form.as_ref())
        .and_then(|c| c.panel_pick())
        .expect("a pick");
    assert_eq!(pick.get("kind").map(String::as_str), Some("reading"));
    let _ = k;
    // Control: the function's label line has no address: its Cite is listed with why.
    let r = h
        .query_all_by_label_contains("sceTinyErrnoWrapper:")
        .next()
        .map(|n| n.rect())
        .expect("the assembly's label line");
    {
        h.event(egui::Event::PointerButton {
            pos: r.center(),
            button: egui::PointerButton::Secondary,
            pressed: true,
            modifiers: egui::Modifiers::default(),
        });
        h.event(egui::Event::PointerButton {
            pos: r.center(),
            button: egui::PointerButton::Secondary,
            pressed: false,
            modifiers: egui::Modifiers::default(),
        });
        h.run_steps(4);
        let cite = h
            .query_all_by_role_and_label(Role::Button, atlas_ui::views::code::CITE_INSTRUCTION)
            .next()
            .expect("the label's menu");
        assert!(cite.accesskit_node().is_disabled(), "a label is cited");
        assert_eq!(
            cite.accesskit_node().value().as_deref(),
            Some("this line is no instruction: it has no address")
        );
    }
}

/// The instruction drawn at `label` in the assembly beside the C, right-clicked: its menu.
fn instruction_menu(h: &mut H, label: &str) {
    let at = h
        .query_all_by_label(label)
        .last()
        .unwrap_or_else(|| panic!("no instruction {label:?} drawn"))
        .rect();
    h.hover_at(at.center());
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: at.center(),
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::default(),
        });
    }
    h.run_steps(4);
}

/// The pick of the step's source panel, as Cite it for the current step left it.
fn cited_pick(h: &H) -> atlas_api::Pick {
    h.state()
        .function
        .editing
        .as_ref()
        .and_then(|e| e.form.as_ref())
        .and_then(|c| c.panel_pick())
        .expect("a pick")
}

/// The first instruction's mnemonic of `f`'s listing, drawn once in the window.
fn mnemonic_of(h: &H, f: &FunctionId) -> String {
    let a = h.state().atlas.as_ref();
    let l = a.listing(a.revision(), f).expect("its listing");
    l.lines
        .iter()
        .filter(|l| l.address.is_some())
        .flat_map(|l| &l.line.tokens)
        .map(|t| t.text.trim().to_string())
        .find(|t| t.len() > 2 && h.query_all_by_label(t).count() == 1)
        .expect("a mnemonic drawn once")
}

/// An instruction of a library nothing measures (read only), followed from the step's function
/// and cited for its step from the assembly's menu, is read in that library's image, the step's
/// source panel saying so: never the image of the step's own library with the other's address.
/// The control: an instruction of the step's own function is cited in its own image.
#[test]
fn an_instruction_of_a_library_nothing_measures_is_cited_in_its_image() {
    let fake = Fake::tiny();
    let unmeasured = fake
        .recording()
        .c
        .iter()
        .find(|c| c.banner.is_some() && atlas_api::CorpusImage::of(&c.function.library).is_none())
        .map(|c| c.function.clone())
        .expect("a library nothing measures recorded");
    let mut h = window("sceTinyErrnoWrapper");
    step(&mut h, "argument 1");
    button(&mut h, atlas_ui::MATERIAL_BOTH);
    h.state_mut().code.followed = Some(unmeasured.clone());
    h.run_steps(6);
    assert!(has(&h, "Read only · libSceTinyUnmeasured"));
    let mnemonic = mnemonic_of(&h, &unmeasured);
    instruction_menu(&mut h, &mnemonic);
    click(&mut h, atlas_ui::views::code::CITE_INSTRUCTION);
    h.run_steps(6);
    let pick = cited_pick(&h);
    assert_eq!(pick.get("kind").map(String::as_str), Some("reading"));
    assert_eq!(
        pick.get("image").map(String::as_str),
        Some("libSceTinyUnmeasured.sprx"),
        "the image the line is read in"
    );
    assert_eq!(None, pick.get("corpus"));
    let row = atlas_ui::words::cited_row(None, "libSceTinyUnmeasured.sprx");
    assert!(has(&h, &row), "the panel says where the line is read");
    support::shot(&mut h, "source-cite-unmeasured");
    // The control: the step's own function, an instruction of it cited in its own image.
    let mut h = window("sceTinyErrnoWrapper");
    step(&mut h, "argument 1");
    button(&mut h, atlas_ui::MATERIAL_BOTH);
    let own = named("sceTinyErrnoWrapper");
    let mnemonic = mnemonic_of(&h, &own);
    instruction_menu(&mut h, &mnemonic);
    click(&mut h, atlas_ui::views::code::CITE_INSTRUCTION);
    h.run_steps(6);
    let pick = cited_pick(&h);
    assert_eq!(
        pick.get("image").map(String::as_str),
        Some("libSceTiny.sprx")
    );
    assert!(!has(&h, &row));
}

/// The view's menu of the C line drawn with `token`, opened by a right click right of it.
fn c_line_menu(h: &mut H, token: &str) {
    let at = h
        .query_all_by_label(token)
        .next()
        .unwrap_or_else(|| panic!("no {token:?} drawn"))
        .rect();
    let pos = egui::pos2(at.right() + 120.0, at.center().y);
    h.hover_at(pos);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::default(),
        });
    }
    h.run_steps(5);
    assert!(h.state().code.view_menu_open(), "no menu of the line");
}

/// The C of `f` as the fake records it.
fn c_of(h: &H, f: &FunctionId) -> atlas_api::FunctionC {
    let a = h.state().atlas.as_ref();
    a.function_c(a.revision(), f).expect("its C")
}

/// A token of line `line` of `c` drawn once in all of `c`, longer than three characters, not the
/// function's name (drawn in the view's title too).
fn token_once(c: &atlas_api::FunctionC, line: usize) -> String {
    let once = |text: &str| {
        c.lines
            .iter()
            .flat_map(|l| &l.tokens)
            .filter(|t| t.text.trim() == text)
            .count()
            == 1
    };
    c.lines[line]
        .tokens
        .iter()
        .map(|t| t.text.trim())
        .find(|t| t.len() > 3 && *t != c.name && once(t))
        .map(str::to_string)
        .unwrap_or_else(|| panic!("a token of line {line} drawn once"))
}

/// The step `argument 1` of sceTinyErrnoWrapper, its C shown, and the function of a library
/// nothing measures followed into (read only).
fn unmeasured_followed() -> (H, FunctionId) {
    let fake = Fake::tiny();
    let unmeasured = fake
        .recording()
        .c
        .iter()
        .find(|c| c.banner.is_some() && atlas_api::CorpusImage::of(&c.function.library).is_none())
        .map(|c| c.function.clone())
        .expect("a library nothing measures recorded");
    let mut h = window("sceTinyErrnoWrapper");
    step(&mut h, "argument 1");
    button(&mut h, atlas_ui::MATERIAL_C);
    h.state_mut().code.followed = Some(unmeasured.clone());
    h.run_steps(6);
    assert!(has(&h, "Read only · libSceTinyUnmeasured"));
    (h, unmeasured)
}

/// In the C of a library nothing measures (read only), the line's menu offers Cite this line,
/// as the assembly's menu does: the step's source panel reads the line's first address in that
/// library's image. The controls: a line printing no instruction (its declaration) offers Cite
/// disabled and says why; a line of the step's own function, measured, is cited in its own image,
/// its menu unchanged.
#[test]
fn a_c_line_of_a_library_nothing_measures_is_cited_from_its_menu() {
    use atlas_ui::views::code::CITE_LINE;
    let (mut h, unmeasured) = unmeasured_followed();
    let c = c_of(&h, &unmeasured);
    let (line, first) = c
        .lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| l.addresses.first().map(|a| (i, *a)))
        .expect("a line printing an instruction");
    c_line_menu(&mut h, &token_once(&c, line));
    let cite = h.get_by_role_and_label(Role::Button, CITE_LINE);
    assert!(!cite.accesskit_node().is_disabled(), "Cite is not offered");
    button(&mut h, CITE_LINE);
    h.run_steps(6);
    let pick = cited_pick(&h);
    assert_eq!(pick.get("kind").map(String::as_str), Some("reading"));
    assert_eq!(
        pick.get("image").map(String::as_str),
        Some("libSceTinyUnmeasured.sprx"),
        "the image the line is read in"
    );
    assert_eq!(pick.get("at"), Some(&format!("{first:#x}")));
    assert_eq!(None, pick.get("corpus"));
    let row = atlas_ui::words::cited_row(None, "libSceTinyUnmeasured.sprx");
    assert!(has(&h, &row), "the panel says where the line is read");
    support::shot(&mut h, "source-cite-unmeasured-c");
    // The control: the declaration prints no instruction; Cite says so.
    let (mut h, unmeasured) = unmeasured_followed();
    let c = c_of(&h, &unmeasured);
    let decl = c
        .lines
        .iter()
        .position(|l| l.addresses.is_empty() && l.tokens.iter().any(|t| t.text.trim() == c.name))
        .expect("the declaration's line");
    c_line_menu(&mut h, &token_once(&c, decl));
    let cite = h.get_by_role_and_label(Role::Button, CITE_LINE);
    assert!(
        cite.accesskit_node().is_disabled(),
        "a declaration is cited"
    );
    assert_eq!(
        cite.value().as_deref(),
        Some("this line prints no instruction")
    );
    // The control: the step's own function, measured, its line cited in its own image.
    let mut h = window("sceTinyErrnoWrapper");
    step(&mut h, "argument 1");
    button(&mut h, atlas_ui::MATERIAL_C);
    let own = named("sceTinyErrnoWrapper");
    let c = c_of(&h, &own);
    let line = c
        .lines
        .iter()
        .position(|l| !l.addresses.is_empty())
        .expect("a line printing an instruction");
    c_line_menu(&mut h, &token_once(&c, line));
    button(&mut h, CITE_LINE);
    h.run_steps(6);
    let pick = cited_pick(&h);
    assert_eq!(
        pick.get("image").map(String::as_str),
        Some("libSceTiny.sprx")
    );
    assert!(!has(&h, &row));
}

/// In the C of a library nothing measures (read only), a call's menu offers Cite this call: the
/// step's source panel reads the call's line in that library's image. The control: the call's
/// menu still offers nothing that names there (Naming is off, as the read-only banner says).
#[test]
fn a_call_of_a_library_nothing_measures_is_cited_from_its_menu() {
    use atlas_ui::views::code::CITE_CALL;
    let (mut h, unmeasured) = unmeasured_followed();
    let c = c_of(&h, &unmeasured);
    let (line, call) = c
        .lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| {
            l.tokens
                .iter()
                .find(|t| matches!(t.subject, Some(atlas_api::Subject::Call { .. })))
                .map(|t| (i, t.text.trim().to_string()))
        })
        .expect("a call in the C");
    let first = c.lines[line].addresses[0];
    support::right_click(&mut h, &call);
    let cite = h.get_by_role_and_label(Role::Button, CITE_CALL);
    assert!(!cite.accesskit_node().is_disabled(), "Cite is not offered");
    button(&mut h, CITE_CALL);
    h.run_steps(6);
    let pick = cited_pick(&h);
    assert_eq!(
        pick.get("image").map(String::as_str),
        Some("libSceTinyUnmeasured.sprx")
    );
    assert_eq!(pick.get("at"), Some(&format!("{first:#x}")));
    // The control: naming stays off in the read-only code.
    let (mut h, _) = unmeasured_followed();
    support::right_click(&mut h, &call);
    assert!(
        has(&h, atlas_ui::views::code::NAMING_OFF),
        "the call's menu names in read-only code"
    );
}
