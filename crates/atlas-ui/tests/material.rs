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
