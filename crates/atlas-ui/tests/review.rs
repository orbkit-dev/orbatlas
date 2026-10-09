//! ATL-51: the Review view over atlas-fake's review recording, by accessibility label: File >
//! Review pull request… asks for one and runs its review with progress, and the Review view then
//! shows its verdict, its checks and its changes; a change clicked opens its header, its manual
//! page and its C as the lines that differ; Copy summary copies the text. A pull request named as an
//! option is refused at its field. Every check is paired with a control.

mod support;

use atlas_api::JobState;
use atlas_fake::Fake;
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{harness_of, has};

/// The review project's recording over tiny's views, the window holding the project and the
/// Review view.
fn over() -> Harness<'static, AtlasUi> {
    let mut r = Fake::tiny().recording().clone();
    let v = Fake::review().recording().clone();
    r.project = v.project;
    r.jobs = v.jobs;
    let mut app = AtlasUi::new(Box::new(Fake::new(r).paced(4)));
    app.show_tab(Tab::Project);
    let mut h = harness_of(app);
    h.run_steps(2);
    h
}

fn button(h: &mut Harness<'_, AtlasUi>, label: &str) {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .unwrap_or_else(|| panic!("no button {label:?}"))
        .click();
    h.run_steps(2);
}

fn type_into(h: &mut Harness<'_, AtlasUi>, field: &str, text: &str) {
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, field).click();
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, field)
        .type_text(text);
    h.run_steps(2);
}

/// `pr` reviewed from File > Review pull request…, its progress closed once it ended.
fn review(h: &mut Harness<'_, AtlasUi>, pr: &str) -> JobState {
    button(h, "File");
    // The menu's item, drawn over the view's own button of the same words (ATL-55.5).
    h.query_all_by_role_and_label(Role::Button, "Review pull request…")
        .last()
        .expect("the File menu's item")
        .click();
    h.run_steps(2);
    assert!(has(h, "Review a pull request"), "no form");
    type_into(h, "pull request", pr);
    button(h, "Start");
    let mut state = None;
    for _ in 0..400 {
        state = h
            .state()
            .jobs
            .progress()
            .map(|p| p.state.clone())
            .filter(JobState::ended);
        if state.is_some() {
            break;
        }
        h.run_steps(1);
    }
    h.run_steps(2);
    let state = state.unwrap_or_else(|| panic!("no review ended: {:?}", h.state().status));
    button(h, "Close");
    h.run_steps(4);
    state
}

fn any_contains(h: &Harness<'_, AtlasUi>, text: &str) -> bool {
    h.query_all_by_label_contains(text).next().is_some()
}

#[test]
fn a_pull_request_reviewed_from_the_file_menu_shows_its_verdict_checks_and_changes() {
    let mut h = over();
    h.state_mut().show_tab(Tab::Review);
    h.run_steps(2);
    // Control: before a review there is none, and the view says how to start one.
    assert!(any_contains(&h, "no pull request is under review"));
    assert!(matches!(
        review(&mut h, "pr/name"),
        JobState::Succeeded { .. }
    ));
    assert!(h.state().shown(Tab::Review));
    assert!(has(&h, "accept: every check passes"), "no verdict");
    assert!(any_contains(&h, "[pass] check: no new conflict"));
    assert!(
        has(&h, "function sceTinyTakesPath (changed)"),
        "no change row"
    );
    assert!(any_contains(&h, "params.0.name: path → src"));
    // A pull request that adds a contradiction is rejected, its failing check open.
    assert!(matches!(
        review(&mut h, "pr/contradiction"),
        JobState::Succeeded { .. }
    ));
    assert!(any_contains(&h, "reject: check FAIL"), "no reject");
    assert!(
        any_contains(&h, "not-measured"),
        "the new contradiction is not said"
    );
}

#[test]
fn a_change_clicked_opens_its_header_manual_and_c_as_what_changes() {
    let mut h = over();
    review(&mut h, "pr/name");
    // Control: no change is open until one is clicked, and its C is not shown.
    assert!(!has(&h, "Manual"));
    assert!(!any_contains(&h, "-int32_t sceTinyTakesPath(char *path)"));
    button(&mut h, "function sceTinyTakesPath (changed)");
    h.run_steps(4);
    assert!(has(&h, "Manual"), "no manual page");
    assert!(has(&h, "C"), "no C");
    // The C is what changes, as a diff: the parameter's line removed and added, a line the same
    // on both sides shown once, as the same.
    assert!(
        any_contains(&h, "-int32_t sceTinyTakesPath(char *path)"),
        "the C's old line is not shown"
    );
    assert!(any_contains(&h, "+int32_t sceTinyTakesPath(char *src)"));
    assert!(any_contains(&h, "+  return *src + 5;"));
    assert!(has(&h, " {"), "a line the same is not shown as the same");
    // Control: neither side is shown whole, unmarked.
    assert!(!has(&h, "int32_t sceTinyTakesPath(char *src)"));
    assert!(!has(&h, "  return *path + 5;"));
    assert!(
        any_contains(&h, "+.Fn sceTinyTakesPath \"const char *src\""),
        "the manual page's new name is not shown"
    );
    assert!(any_contains(
        &h,
        "-.Fn sceTinyTakesPath \"const char *path\""
    ));
    // Clicked again, it closes.
    button(&mut h, "function sceTinyTakesPath (changed)");
    h.run_steps(4);
    assert!(!has(&h, "Manual"));
}

#[test]
fn copy_summary_copies_the_review_s_text() {
    let mut h = over();
    review(&mut h, "pr/name");
    h.state_mut().status = None;
    h.query_all_by_role_and_label(Role::Button, "Copy summary")
        .next()
        .expect("Copy summary")
        .click();
    h.run_steps(1);
    assert_eq!(
        h.state().status.as_deref(),
        Some(atlas_ui::views::review::COPIED)
    );
    let copied = h.output().platform_output.commands.iter().any(
        |c| matches!(c, egui::OutputCommand::CopyText(t) if t.starts_with("Review of pr/name")),
    );
    assert!(copied, "{:?}", h.output().platform_output.commands);
}

#[test]
fn a_pull_request_named_as_an_option_is_refused_at_its_field() {
    let mut h = over();
    button(&mut h, "File");
    button(&mut h, "Review pull request…");
    type_into(&mut h, "pull request", "--upload-pack=x");
    button(&mut h, "Start");
    assert!(any_contains(&h, "it reads as an option"), "no refusal");
    assert!(
        h.state().jobs.progress().is_none(),
        "a refused review started"
    );
    // Control: a pull request recorded starts.
    type_into(&mut h, "pull request", "pr/name");
    button(&mut h, "Start");
    assert!(h.state().jobs.progress().is_some());
}
