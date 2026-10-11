//! ATL-51, ATL-55.10: the Review workspace over atlas-fake's review recording (board `Review`), by
//! accessibility label: a pull request asked for in place (the palette's Review a pull request… reaches it),
//! its review running in its row with Cancel; then its verdict, its checks in plain words, what it
//! changes listed by what each change does, and what a change does to the header, the manual page
//! and the C as the lines that differ; a rejected one says why it fails and the ways to fix it.
//! Copy the summary copies the text; nothing is sent. Every check is paired with a control.

mod support;

use atlas_api::JobState;
use atlas_fake::Fake;
use atlas_ui::{words, AtlasUi, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{harness_sized, has};

/// The review project's recording over tiny's views, the window showing Review.
fn over() -> Harness<'static, AtlasUi> {
    let mut r = Fake::tiny().recording().clone();
    let v = Fake::review().recording().clone();
    r.project = v.project;
    r.jobs = v.jobs;
    let mut app = AtlasUi::new(Box::new(Fake::new(r).paced(4)));
    app.show_tab(Tab::Review);
    // Tall enough that the result column's cards are in view whole: what is clicked is seen.
    let mut h = harness_sized(app, (1440.0, 1500.0));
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

/// `pr` asked for in Review's queue and reviewed to its end.
fn review(h: &mut Harness<'_, AtlasUi>, pr: &str) -> JobState {
    if h.query_by_role_and_label(Role::TextInput, words::REVIEW_FIELD)
        .is_none()
    {
        let ask = if has(h, words::REVIEW_ANOTHER) {
            words::REVIEW_ANOTHER
        } else {
            words::REVIEW_ONE
        };
        button(h, ask);
    }
    type_into(h, words::REVIEW_FIELD, pr);
    button(h, words::REVIEW_START);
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
    h.run_steps(4);
    state.unwrap_or_else(|| panic!("no review ended: {:?}", h.state().status))
}

fn any_contains(h: &Harness<'_, AtlasUi>, text: &str) -> bool {
    h.query_all_by_label_contains(text).next().is_some()
}

#[test]
fn a_pull_request_reviewed_shows_its_verdict_checks_and_changes() {
    let mut h = over();
    // Control: before a review there is none, and the screen says how to start one.
    assert!(any_contains(&h, words::NO_REVIEW));
    assert!(!has(&h, words::VERDICT));
    // The palette's Review a pull request… asks for it in place (ATL-55.11: no menu bar).
    support::command(&mut h, "Review a pull request…");
    assert!(h
        .query_by_role_and_label(Role::TextInput, words::REVIEW_FIELD)
        .is_some());
    type_into(&mut h, words::REVIEW_FIELD, "pr/name");
    button(&mut h, words::REVIEW_START);
    // Its review runs in its row, with Cancel, never in a window.
    assert!(has(&h, &words::reviewing("pr/name")), "no row");
    assert!(has(&h, "Cancel the review"));
    for _ in 0..400 {
        if h.state().jobs.ended.is_some() {
            break;
        }
        h.run_steps(1);
    }
    h.run_steps(4);
    assert!(h.state().shown(Tab::Review));
    assert!(has(&h, words::ACCEPT), "no verdict");
    assert!(has(&h, "5 of 5 pass"));
    assert!(has(&h, "✓ Conflicts: nothing conflicts with a measurement"));
    assert!(
        has(&h, "function sceTinyTakesPath (changed)"),
        "no change row"
    );
    assert!(has(&h, "argument 1 renamed: path → src"));
    assert!(has(&h, words::NOTHING_TO_FIX));
    // A pull request that adds a conflict is rejected, and says why and how to fix it.
    assert!(matches!(
        review(&mut h, "pr/contradiction"),
        JobState::Succeeded { .. }
    ));
    assert!(has(&h, words::REJECT), "no reject");
    assert!(has(&h, "3 of 5 pass"));
    assert!(has(
        &h,
        "✗ Conflicts: 1 new: a function the measurements do not have"
    ));
    assert!(has(&h, "libSceTiny has no sceTinyNoSuchFunction"));
    assert!(any_contains(&h, "The name hashes to the NID RJ49XndouCY"));
    for fix in words::THREE_FIXES {
        assert!(has(&h, fix), "{fix}");
    }
    assert!(has(&h, "- include/orbis/libSceTiny.h"), "the files lost");
    assert!(has(&h, "added · not in the measurements"));
    // The checker's own words, one click away.
    assert!(!any_contains(&h, "Either the name is misspelled"));
    button(&mut h, words::CHECKER_OWN);
    assert!(any_contains(&h, "Either the name is misspelled"));
}

#[test]
fn a_change_s_header_manual_page_and_c_are_shown_as_what_changes() {
    let mut h = over();
    review(&mut h, "pr/name");
    // The header first: the declaration's line removed and added.
    assert!(has(&h, "- int32_t sceTinyTakesPath(const char *path);"));
    assert!(has(&h, "+ int32_t sceTinyTakesPath(const char *src);"));
    assert!(has(&h, &words::diff_note("include/orbis/libSceTiny.h", 1)));
    // Control: the C is not shown until it is asked for.
    assert!(!has(&h, "- int32_t sceTinyTakesPath(char *path)"));
    button(&mut h, words::TAB_C);
    assert!(has(&h, "- int32_t sceTinyTakesPath(char *path)"));
    assert!(has(&h, "+ int32_t sceTinyTakesPath(char *src)"));
    assert!(has(&h, "+   return *src + 5;"));
    assert!(has(&h, "  {"), "a line the same is not shown as the same");
    button(&mut h, words::TAB_MANUAL);
    assert!(any_contains(
        &h,
        "+ .Fn sceTinyTakesPath \"const char *src\""
    ));
    assert!(any_contains(
        &h,
        "- .Fn sceTinyTakesPath \"const char *path\""
    ));
}

#[test]
fn copy_the_summary_copies_the_review_s_text() {
    let mut h = over();
    review(&mut h, "pr/name");
    h.state_mut().status = None;
    // ATL-55.11: what the status said goes with it from the strip: the page settles first.
    h.run_steps(2);
    h.query_all_by_role_and_label(Role::Button, words::COPY_SUMMARY)
        .next()
        .expect("Copy the summary")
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
    button(&mut h, words::REVIEW_ONE);
    type_into(&mut h, words::REVIEW_FIELD, "--upload-pack=x");
    button(&mut h, words::REVIEW_START);
    assert!(any_contains(&h, "it reads as an option"), "no refusal");
    assert!(
        h.state().jobs.progress().is_none(),
        "a refused review started"
    );
    // Control: a pull request recorded starts.
    type_into(&mut h, words::REVIEW_FIELD, "pr/name");
    button(&mut h, words::REVIEW_START);
    assert!(h.state().jobs.progress().is_some());
}

/// Board Review: a review reads and runs nothing, and the top bar says so; it saves nothing.
/// The control: another workspace has Save.
#[test]
fn review_is_read_only_and_says_so() {
    let mut h = over();
    review(&mut h, "pr/name");
    assert!(has(&h, words::READ_ONLY_REVIEW));
    assert!(has(&h, "pr/name · libSceTiny"), "the context line");
    assert!(!has(&h, atlas_ui::blocks::shell::SAVE));
    h.state_mut().show_tab(Tab::Code);
    h.run_steps(3);
    assert!(has(&h, atlas_ui::blocks::shell::SAVE));
    assert!(!has(&h, words::READ_ONLY_REVIEW));
}
