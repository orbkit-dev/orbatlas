//! Owner, 2026-10-15: a panel that edits opens in a floating window over every view, never in the
//! evidence column that Both and Call sites take away. Over atlas-fake's recording of the synthetic
//! project (tiny.c), by accessibility label: the family panel of a type of its own, opened from
//! the return type step, stays open with what is typed in it while the code view changes (Both,
//! Assembly, Call sites, Manual page, C) and while a call is followed; a line selected in Both's
//! assembly is what it cites; the step's own source panel takes the instruction the assembly's
//! menu cites while Both is shown. Every check with its control.

mod support;

use atlas_api::FunctionId;
use atlas_fake::{typed::own, Fake};
use atlas_ui::views::family_panel::{self, OWN_TYPE};
use atlas_ui::words::{self, OWN_TYPE_BUTTON};
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use support::{harness_sized, in_panel, value_of};

type H = Harness<'static, AtlasUi>;

/// Tall enough that the card and the panel are drawn whole.
const SIZE: (f32, f32) = (1440.0, 1500.0);

fn named(name: &str) -> FunctionId {
    Fake::tiny()
        .recording()
        .functions
        .iter()
        .find(|(_, n)| n == name)
        .map(|(f, _)| f.clone())
        .unwrap_or_else(|| panic!("tiny has no {name}"))
}

/// The steps beside the evidence, `name` chosen, its code the material, over tiny's recording.
fn window(name: &str) -> H {
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.show_tab(Tab::Code);
    app.show_tab(Tab::Steps);
    app.sel.function = Some(named(name));
    let mut h = harness_sized(app, SIZE);
    h.run_steps(4);
    h
}

fn button(h: &mut H, label: &str) {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .unwrap_or_else(|| panic!("no button {label:?}"))
        .click();
    h.run_steps(4);
}

fn type_into(h: &mut H, field: &str, text: &str) {
    support::input(h, field).click();
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(1);
    support::input(h, field).type_text(text);
    h.run_steps(4);
}

/// The family panel of a type of its own, opened from the return type step, its family and first
/// value typed.
fn family_typed(h: &mut H) {
    button(h, "step returns");
    button(h, OWN_TYPE_BUTTON);
    assert!(in_panel(h, OWN_TYPE), "the panel is not floating");
    type_into(h, "family", own::SET);
    type_into(h, "value 1", own::ROWS[0].0);
}

/// What the panel holds, read from its window: the family and the first value.
fn typed(h: &H) -> (Option<String>, Option<String>) {
    (value_of(h, "family"), value_of(h, "value 1"))
}

/// The panel stays open, what is typed in it kept, as the code view goes through every one of its
/// choices and a call is followed; the evidence column is drawn or not as the view says, never
/// for the panel. The control: closed by its window's ×, no view brings it back, and opened again
/// it holds nothing typed.
#[test]
fn the_family_panel_stays_open_over_every_view_of_the_code() {
    let mut h = window(own::FUNCTION);
    family_typed(&mut h);
    let kept = (Some(own::SET.to_string()), Some(own::ROWS[0].0.to_string()));
    assert_eq!(typed(&h), kept);
    let views = [
        atlas_ui::MATERIAL_BOTH,
        atlas_ui::views::code::ASSEMBLY,
        words::SITES_TAB,
        atlas_ui::MATERIAL_MANUAL,
        atlas_ui::MATERIAL_C,
    ];
    for v in views {
        button(&mut h, v);
        match v {
            atlas_ui::MATERIAL_BOTH => {
                assert!(h.state().code.both, "Both is not shown");
                assert!(
                    h.state().tab_rect(Tab::Evidence).is_none(),
                    "Both leaves the evidence column"
                );
            }
            words::SITES_TAB => assert!(h.state().shown(Tab::Sites)),
            atlas_ui::MATERIAL_MANUAL => assert!(h.state().shown(Tab::Manual)),
            _ => assert!(h.state().shown(Tab::Code)),
        }
        assert!(in_panel(&h, OWN_TYPE), "{v}: the panel is gone");
        assert_eq!(typed(&h), kept, "{v}: what was typed is lost");
    }
    // A call followed in the code: the code shows another function, the panel stays.
    let other = named("sceTinyErrnoWrapper");
    h.state_mut().code.followed = Some(other);
    h.run_steps(6);
    assert!(in_panel(&h, OWN_TYPE), "Follow put the panel away");
    assert_eq!(typed(&h), kept);
    h.state_mut().code.followed = None;
    h.run_steps(4);
    // The control: closed, no view brings it back; opened again, nothing typed in it.
    support::panel_button(&h, atlas_ui::blocks::floating::CLOSE).click();
    h.run_steps(4);
    assert!(!in_panel(&h, OWN_TYPE), "× left the panel open");
    assert!(h.state().function.own.is_none());
    for v in views {
        button(&mut h, v);
        assert!(!in_panel(&h, OWN_TYPE), "{v} opened a panel");
    }
    button(&mut h, OWN_TYPE_BUTTON);
    assert!(in_panel(&h, OWN_TYPE));
    assert_ne!(typed(&h), kept, "control: a new panel holds what was typed");
    support::shot(&mut h, "floating-family-panel");
}

/// A line selected in the C beside the assembly (Both) while the panel is open is the line its rows
/// cite: the panel's "Cite the line selected in the code" says that line's image and address,
/// and taken, the row's source is a reading of it. The control: before a line is selected, it
/// says to select one.
#[test]
fn a_line_selected_in_both_is_cited_into_the_open_panel() {
    let mut h = window(own::FUNCTION);
    family_typed(&mut h);
    button(&mut h, atlas_ui::MATERIAL_BOTH);
    assert!(h.state().code.both);
    assert!(
        in_panel(&h, "select a line of the code first"),
        "control: a line is cited before one is selected"
    );
    let f = named(own::FUNCTION);
    let (at, span) = {
        let a = h.state().atlas.as_ref();
        let c = a.function_c(a.revision(), &f).expect("its C");
        c.lines
            .iter()
            .filter_map(|x| {
                let at = *x.addresses.first()?;
                x.tokens
                    .iter()
                    .map(|t| t.text.trim().to_string())
                    .find(|t| t.len() > 2 && h.query_all_by_label(t).count() == 1)
                    .map(|t| (at, t))
            })
            .next()
            .expect("a line of the C with an address, a token of it drawn once")
    };
    h.get_by_label(&span).click();
    h.run_steps(3);
    assert_eq!(
        h.state().sel.line.as_ref().and_then(|l| l.address),
        Some(at),
        "the line is not selected"
    );
    assert!(
        in_panel(&h, OWN_TYPE),
        "selecting a line put the panel away"
    );
    let said = format!("libSceTiny.sprx, {at:#x}");
    assert!(
        in_panel(&h, &said),
        "the panel does not say the line selected"
    );
    support::floating(&h)
        .expect("the window")
        .query_all_by_role_and_label(Role::RadioButton, family_panel::CITE_LINE)
        .next()
        .expect("the row's Cite the line selected in the code")
        .click();
    h.run_steps(6);
    let cited = words::opened_with(words::Opened::Cite);
    assert!(
        in_panel(&h, cited),
        "the row's source is not the line cited"
    );
    assert_eq!(
        value_of(&h, "address"),
        Some(format!("{at:#x}")),
        "the address read is not the line's"
    );
    support::shot(&mut h, "floating-over-both");
}

/// The owner's case: the return type step's source panel open, Both chosen to read the code, an
/// instruction of the assembly cited from its menu: the panel is still open and takes its
/// address. Call sites chosen after it, the panel is still there. The control: before the cite,
/// its address is not the instruction's.
#[test]
fn the_step_s_source_panel_takes_a_cite_from_both_s_assembly() {
    let mut h = window(own::FUNCTION);
    button(&mut h, "step returns");
    // The card's own answer typed: its source is then said, with "change" (D1).
    let own_input = h
        .query_all_by_role(Role::TextInput)
        .next()
        .and_then(|n| n.accesskit_node().label())
        .expect("the card's own answer");
    type_into(&mut h, &own_input, "int32_t");
    let change = ["change", "say how you know", "change: the source"]
        .into_iter()
        .find(|c| {
            h.query_all_by_role_and_label(Role::Button, c)
                .next()
                .is_some()
        })
        .expect("the card's source link");
    button(&mut h, change);
    let kickers = [
        words::opened_with(words::Opened::Change),
        words::opened_with(words::Opened::Required),
    ];
    assert!(
        kickers.iter().any(|k| in_panel(&h, k)),
        "no floating source panel"
    );
    button(&mut h, atlas_ui::MATERIAL_BOTH);
    assert!(h.state().code.both);
    assert!(
        kickers.iter().any(|k| in_panel(&h, k)),
        "Both put the source panel away"
    );
    let f = named(own::FUNCTION);
    let (at, mnemonic) = {
        let a = h.state().atlas.as_ref();
        let l = a.listing(a.revision(), &f).expect("its listing");
        l.lines
            .iter()
            .filter_map(|x| Some((x.address?, x.line.tokens.first()?.text.trim().to_string())))
            .find(|(_, t)| t.len() > 2 && h.query_all_by_label(t).count() == 1)
            .expect("an instruction drawn once")
    };
    assert_ne!(
        value_of(&h, "address"),
        Some(format!("{at:#x}")),
        "control: the address is the instruction's before it is cited"
    );
    let pos = h.get_by_label(&mnemonic).rect().center();
    h.hover_at(pos);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::default(),
        });
    }
    h.run_steps(4);
    button(&mut h, atlas_ui::views::code::CITE_INSTRUCTION);
    h.run_steps(6);
    assert!(
        in_panel(&h, words::opened_with(words::Opened::Cite)),
        "the cite did not reach the floating source panel"
    );
    assert_eq!(value_of(&h, "address"), Some(format!("{at:#x}")));
    button(&mut h, words::SITES_TAB);
    assert!(h.state().shown(Tab::Sites));
    assert!(
        in_panel(&h, words::opened_with(words::Opened::Cite)),
        "Call sites put the source panel away"
    );
    assert_eq!(value_of(&h, "address"), Some(format!("{at:#x}")));
    support::shot(&mut h, "floating-over-sites");
}
