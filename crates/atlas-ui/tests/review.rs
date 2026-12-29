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
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use support::has;

// Behaviour tests need no renderer; only the snapshot case below opts into wgpu.
fn harness_sized(app: AtlasUi, size: (f32, f32)) -> Harness<'static, AtlasUi> {
    let mut h = Harness::builder()
        .with_size(size)
        .build_ui_state(|ui, app: &mut AtlasUi| app.ui(ui), app);
    h.run_steps(2);
    h
}

/// The review project's recording over tiny's views, the window showing Review.
fn over() -> Harness<'static, AtlasUi> {
    over_recording(Fake::review().recording().clone())
}

fn over_recording(v: atlas_fake::Recording) -> Harness<'static, AtlasUi> {
    over_recording_rendered(v, false)
}

fn over_recording_rendered(v: atlas_fake::Recording, gpu: bool) -> Harness<'static, AtlasUi> {
    over_fake(v, gpu, |fake| fake.paced(4))
}

fn over_fake(
    v: atlas_fake::Recording,
    gpu: bool,
    paced: impl FnOnce(Fake) -> Fake,
) -> Harness<'static, AtlasUi> {
    let mut r = Fake::tiny().recording().clone();
    r.project = v.project;
    r.jobs = v.jobs;
    r.pull_requests = v.pull_requests;
    let mut app = AtlasUi::new(Box::new(paced(Fake::new(r))));
    app.show_tab(Tab::Review);
    // Tall enough that the result column's cards are in view whole: what is clicked is seen.
    let mut h = if gpu {
        support::harness_sized(app, (1440.0, 1500.0))
    } else {
        harness_sized(app, (1440.0, 1500.0))
    };
    h.run_steps(2);
    h
}

fn button(h: &mut Harness<'_, AtlasUi>, label: &str) {
    // The result's Header follows the workspace's Header in the accessibility tree.
    h.query_all_by_role_and_label(Role::Button, label)
        .last()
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
    let function = h
        .state()
        .atlas
        .review_functions(h.state().atlas.revision())
        .unwrap()[0]
        .clone();
    assert!(has(&h, &words::review_function_row(&function)));
    assert!(any_contains(&h, "prototype"));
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
    assert!(any_contains(&h, "unmeasured"));
    // The checker's own words, one click away.
    assert!(!any_contains(&h, "Either the name is misspelled"));
    button(&mut h, words::CHECKER_OWN);
    assert!(any_contains(&h, "Either the name is misspelled"));
}

#[test]
fn a_change_s_header_manual_page_and_c_are_shown_as_what_changes() {
    let mut h = over();
    review(&mut h, "pr/name");
    button(&mut h, words::TAB_HEADER);
    // The generated declaration's line removed and added.
    assert!(has(&h, "- int32_t sceTinyTakesPath(const char *path);"));
    assert!(has(&h, "+ int32_t sceTinyTakesPath(const char *src);"));
    assert!(has(&h, &words::diff_note("include/orbis/libSceTiny.h", 1)));
    // Control: the C is not shown until it is asked for.
    assert!(!has(&h, "- int32_t sceTinyTakesPath(char *path)"));
    button(&mut h, words::TAB_C);
    button(&mut h, "Diff");
    assert!(has(&h, "- int32_t sceTinyTakesPath(char *path)"));
    assert!(has(&h, "+ int32_t sceTinyTakesPath(char *src)"));
    assert!(has(&h, "+   return *src + 5;"));
    assert!(!has(&h, "  {"), "unchanged aligned lines stay out of Diff");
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

/// The running job waited for to its end, and the window let settle.
fn ended(h: &mut Harness<'_, AtlasUi>) -> JobState {
    let mut state = None;
    for _ in 0..400 {
        state = h
            .state()
            .jobs
            .ended
            .as_ref()
            .map(|e| e.progress.state.clone());
        if state.is_some() && !h.state().jobs.running() {
            break;
        }
        h.run_steps(1);
    }
    h.run_steps(4);
    state.unwrap_or_else(|| panic!("no job ended: {:?}", h.state().status))
}

/// Review what I changed (ATL-72) from Review's queue, to its end.
fn mine(h: &mut Harness<'_, AtlasUi>) {
    let ask = if has(h, words::REVIEW_MINE_AGAIN) {
        words::REVIEW_MINE_AGAIN
    } else {
        words::REVIEW_MINE
    };
    button(h, ask);
    assert!(matches!(ended(h), JobState::Succeeded { .. }));
}

/// ATL-72: the working tree against HEAD: ready to commit, the unsaved edits it leaves out said,
/// what it changes per library, Copy the summary giving a commit message. The control: a pull
/// request's review offers no commit.
#[test]
fn what_i_changed_is_reviewed_with_its_tally_and_offers_a_commit() {
    let mut h = over();
    mine(&mut h);
    assert!(h.state().shown(Tab::Review));
    assert!(has(&h, words::READY_TO_COMMIT), "no verdict");
    assert!(has(&h, words::MINE_BADGE));
    assert!(has(&h, &words::unsaved_out(0)));
    assert!(has(&h, "PS4 · libSceTiny"), "no tally row");
    assert!(has(
        &h,
        "function sceTinyTakesPath (changed) in names/libSceTiny.yaml"
    ));
    assert!(any_contains(&h, "HEAD "), "the base is HEAD");
    assert!(h
        .query_by_role_and_label(Role::TextInput, words::COMMIT_MESSAGE)
        .is_some());
    h.state_mut().status = None;
    h.run_steps(2);
    h.query_all_by_role_and_label(Role::Button, words::COPY_SUMMARY)
        .next()
        .expect("Copy the summary")
        .click();
    h.run_steps(1);
    let copied = h.output().platform_output.commands.iter().any(
        |c| matches!(c, egui::OutputCommand::CopyText(t) if t.starts_with("data: libSceTiny: 1 named\n\n")),
    );
    assert!(copied, "{:?}", h.output().platform_output.commands);
    // Control: a pull request's review has no Commit.
    review(&mut h, "pr/name");
    assert!(!has(&h, words::COMMIT));
    assert!(has(&h, words::READ_ONLY_REVIEW));
}

/// ATL-72: Commit runs as a job and the review then shows the commit made; one per library makes
/// one each. The control: a message with no first line is refused beside Commit, nothing made.
#[test]
fn a_commit_is_made_from_the_review_and_shown_and_an_empty_message_is_refused() {
    let mut h = over();
    mine(&mut h);
    // Control: the message emptied is refused in place.
    type_into(&mut h, words::COMMIT_MESSAGE, "");
    h.key_press(Key::Backspace);
    h.run_steps(2);
    button(&mut h, words::COMMIT);
    assert!(
        any_contains(&h, "a commit message begins with a line"),
        "no refusal"
    );
    assert!(!has(&h, words::COMMITTED));
    // The review's own message, committed.
    mine(&mut h);
    button(&mut h, words::COMMIT);
    assert!(matches!(ended(&mut h), JobState::Succeeded { .. }));
    assert!(has(&h, words::COMMITTED), "no commit shown");
    assert!(has(&h, "data: libSceTiny: 1 named"));
    assert!(any_contains(&h, "· 2 files"));
    // One per library: a commit each.
    mine(&mut h);
    assert!(
        !has(&h, words::COMMITTED),
        "a new review offers the commit again"
    );
    button(&mut h, words::COMMIT_PER_LIBRARY);
    assert!(h.state().review.per_library, "one per library chosen");
    assert!(h
        .query_by_role_and_label(Role::TextInput, "commit message PS4 libSceTiny")
        .is_some());
    button(&mut h, words::COMMIT);
    assert!(matches!(ended(&mut h), JobState::Succeeded { .. }));
    assert!(has(&h, "data: PS4 libSceTiny: 1 named"));
    assert!(any_contains(&h, "data: other files"));
}

/// ATL-72: Review what I changed is in the palette and in Project too.
#[test]
fn review_what_i_changed_is_in_the_palette_and_in_project() {
    let mut h = over();
    support::command(&mut h, words::REVIEW_MINE);
    assert!(matches!(ended(&mut h), JobState::Succeeded { .. }));
    assert!(has(&h, words::READY_TO_COMMIT));
    // Control: Project's button starts the same review.
    let mut h = over();
    h.state_mut().show_tab(Tab::Project);
    h.run_steps(3);
    assert!(!has(&h, words::READY_TO_COMMIT));
    button(&mut h, words::REVIEW_MINE);
    assert!(matches!(ended(&mut h), JobState::Succeeded { .. }));
    assert!(h.state().shown(Tab::Review));
    assert!(has(&h, words::READY_TO_COMMIT));
}

/// A library's names/ and annotations/ added (`pr/new-files`): each file one row (`a new file`),
/// then what it holds, its entry's row saying which file it is in; no row of a file's own keys
/// (`schema`, `library`, `image`); no two rows of one id; the structure's long name elided beside
/// its library, never over it. The control: the review of a name, whose file was there, has no
/// row of a file.
#[test]
fn new_files_are_a_row_each_with_no_id_clash_and_a_long_name_clear_of_its_library() {
    let mut h = over();
    assert!(matches!(
        review(&mut h, "pr/new-files"),
        JobState::Succeeded { .. }
    ));
    assert_eq!(support::clash::id_clashes(&h), Vec::<String>::new());
    for file in [
        "names/libSceTinyCaller.yaml",
        "annotations/ps4/11.00/libSceTinyCaller.yaml",
    ] {
        assert!(has(&h, &format!("file {file} (added)")), "no row of {file}");
    }
    assert!(any_contains(&h, "a new file"));
    for key in ["schema", "library", "image"] {
        assert!(
            !any_contains(&h, &format!("entry {key} ")),
            "a row of {key}"
        );
    }
    let long = "TinyCallerStateKeptAcrossEverySecondCall";
    assert!(has(
        &h,
        &format!("image structure {long} (added) in annotations/ps4/11.00/libSceTinyCaller.yaml")
    ));
    assert!(has(&h, "annotations ps4 11.00 · image structure added"));
    assert!(has(
        &h,
        "It changes 2 files and 1 entry. Every check passes, and nothing else moves."
    ));
    let name = h.get_by_role_and_label(Role::Label, long).rect();
    let libraries: Vec<egui::Rect> = h
        .query_all_by_role_and_label(Role::Label, "libSceTinyCaller")
        .map(|n| n.rect())
        .collect();
    assert!(!libraries.is_empty());
    for l in libraries {
        assert!(!name.intersects(l), "{name:?} over {l:?}");
    }
    // Control: a name's review has no row of a file.
    review(&mut h, "pr/name");
    assert!(!any_contains(&h, "a new file"));
    let function = h
        .state()
        .atlas
        .review_functions(h.state().atlas.revision())
        .unwrap()[0]
        .clone();
    assert!(has(&h, &words::review_function_row(&function)));
}

#[test]
fn review_shows_a_models_instruction_apart_from_a_persons_source() {
    let mut h = over();
    // Control: the person's batch says nothing about a model.
    assert!(matches!(
        review(&mut h, "pr/name"),
        JobState::Succeeded { .. }
    ));
    assert!(!any_contains(&h, "model-reading example/model"));
    assert!(matches!(
        review(&mut h, "pr/model-reading"),
        JobState::Succeeded { .. }
    ));
    assert!(any_contains(&h, "model example/model read libSceTiny.sprx"));
}

#[test]
fn every_open_pull_request_and_its_function_decision_are_in_the_queue() {
    let mut recording = Fake::review().recording().clone();
    let pulls = recording.pull_requests.as_mut().unwrap().as_mut().unwrap();
    pulls[0].functions[0].mark = atlas_api::ReviewMark::Ok;
    let returned = &mut pulls[1].functions[0];
    returned.mark = atlas_api::ReviewMark::Returned {
        comment: "Please clarify this choice.".into(),
    };
    let titles: Vec<_> = pulls
        .iter()
        .map(|p| words::pull_request_title(&p.pull_request.pr, &p.pull_request.title))
        .collect();
    let labels: Vec<_> = pulls
        .iter()
        .flat_map(|p| p.functions.iter().map(words::review_function_row))
        .collect();
    let mut app = AtlasUi::new(Box::new(Fake::new(recording.clone())));
    app.show_tab(Tab::Review);
    let h = harness_sized(app, (1440.0, 1800.0));
    for title in &titles {
        assert!(has(&h, title), "{title}");
    }
    for label in &labels {
        assert!(has(&h, label), "{label}");
    }
    // Control: an empty service answer removes the requests and shows the way on.
    recording.pull_requests = Some(Ok(vec![]));
    let mut app = AtlasUi::new(Box::new(Fake::new(recording)));
    app.show_tab(Tab::Review);
    let h = harness_sized(app, (1440.0, 1800.0));
    assert!(has(&h, words::NO_OPEN_PULL_REQUESTS));
    for title in &titles {
        assert!(!has(&h, title));
    }
}

#[test]
fn names_show_each_choice_and_its_source_and_a_returned_comment_survives_reopening() {
    let mut h = over();
    review(&mut h, "pr/model-reading");
    assert!(any_contains(&h, "model example/model read libSceTiny.sprx"));
    // A blank return is unavailable, and a decision does not set the function ready.
    assert!(h
        .get_by_role_and_label(Role::Button, words::REVIEW_RETURN)
        .accesskit_node()
        .is_disabled());
    type_into(&mut h, words::REVIEW_COMMENT, "Please clarify this choice.");
    button(&mut h, words::REVIEW_RETURN);
    assert!(any_contains(&h, "sceTinyTakesPath · returned"));
    review(&mut h, "pr/model-reading");
    assert!(any_contains(&h, "sceTinyTakesPath · returned"));
    assert_eq!(
        h.get_by_role_and_label(Role::TextInput, words::REVIEW_COMMENT)
            .value()
            .as_deref(),
        Some("Please clarify this choice.")
    );
    button(&mut h, words::REVIEW_OK);
    assert!(any_contains(&h, "sceTinyTakesPath · ok"));
    button(&mut h, words::REVIEW_UNREAD);
    assert!(any_contains(&h, "sceTinyTakesPath · unread"));
}

/// Recorded by `cargo xtask record --review-model-snapshot` on a machine with a GPU.
#[test]
fn committed_model_and_escalation_are_shown_with_model_only_control_and_snapshots() {
    const WRITE: &str = "ORBATLAS_SCREENSHOTS";
    let mut shots = vec![];
    for state in ["escalated", "model-only", "unreadable", "unknown"] {
        let escalated = state == "escalated";
        let unreadable = matches!(state, "unreadable" | "unknown");
        let mut recording = Fake::review().recording().clone();
        if !escalated {
            // Same model and choices; remove only the recorded path, as in a legacy commit.
            for (_, result) in &mut recording.jobs {
                if let Some(review) = result.as_mut().ok().and_then(|j| j.review.as_mut()) {
                    for function in review.functions.iter_mut().flatten() {
                        if let Some(run) = &mut function.model_run {
                            run.escalations.clear();
                        }
                        function.model_run_unreadable = unreadable;
                        if state == "unknown" {
                            function.model_run = None;
                        }
                    }
                }
            }
        }
        let mut h = over_recording_rendered(recording, true);
        review(&mut h, "pr/model-reading");
        assert_eq!(has(&h, "Chosen by example/model"), state != "unknown");
        assert_eq!(has(&h, "Choosing model unknown"), state == "unknown");
        assert_eq!(has(&h, "Model record could not be read"), unreadable);
        for line in [
            "Escalated from example/first: confidence 0.4 below 0.7",
            "Escalated from example/second: 2 refusals; last refused items: description, argument 1",
        ] {
            assert_eq!(has(&h, line), escalated, "{line}");
        }
        assert!(any_contains(&h, "model example/model read libSceTiny.sprx"));
        shots.push((
            state.into(),
            support::images::png(&h.render().expect("GPU renders review")),
        ));
    }
    let directory =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/review-model-snapshots");
    if std::env::var(WRITE).as_deref() == Ok("write") {
        support::images::write(&directory, &shots);
    }
    let shots: Vec<_> = shots
        .into_iter()
        .map(|(name, png)| (name, support::images::rgb_of(&png)))
        .collect();
    let differences = support::images::differences(&shots, &directory, "review-model-snapshots");
    assert!(
        differences.is_empty(),
        "{}\nRecord with cargo xtask record --review-model-snapshot",
        differences.join("\n")
    );
    support::images::controls(&shots, &directory, "review-model-snapshots");
}

#[test]
fn annotations_are_shown_as_choices_and_complete_after_c() {
    let mut h = over();
    review(&mut h, "pr/annotations");
    assert!(any_contains(&h, "review_counter"));
    assert!(any_contains(&h, "After this pull request"));
    button(&mut h, words::TAB_HEADER);
    // Control: choosing the header removes the after-C reader.
    assert!(!any_contains(&h, "After this pull request"));
}

#[test]
fn merge_is_offered_after_ok_and_requires_confirmation_before_acceptance() {
    let mut h = over();
    review(&mut h, "pr/name");
    assert!(!has(&h, words::MERGE_REVIEW));
    button(&mut h, words::REVIEW_OK);
    assert!(has(&h, words::MERGE_REVIEW));
    type_into(&mut h, words::REVIEW_COMMENT, "Please clarify this choice.");
    button(&mut h, words::REVIEW_RETURN);
    assert!(!has(&h, words::MERGE_REVIEW));
    button(&mut h, words::REVIEW_OK);
    button(&mut h, words::MERGE_REVIEW);
    assert!(has(&h, words::MERGE_CONFIRM));
    assert!(
        !h.state()
            .atlas
            .review(h.state().atlas.revision())
            .unwrap()
            .merged
    );
    // Control: cancelling leaves the batch unmerged.
    button(&mut h, words::CANCEL);
    assert!(!has(&h, words::MERGE_CONFIRM));
    assert!(
        !h.state()
            .atlas
            .review(h.state().atlas.revision())
            .unwrap()
            .merged
    );
    button(&mut h, words::MERGE_REVIEW);
    button(&mut h, words::MERGE_YES);
    assert!(has(&h, words::MERGED_REVIEW));
    assert!(
        h.state()
            .atlas
            .review(h.state().atlas.revision())
            .unwrap()
            .merged
    );
    assert!(!has(&h, words::MERGE_REVIEW));
}

#[test]
fn refresh_and_reopening_review_reask_the_external_list_without_a_local_edit() {
    use std::sync::{Arc, Mutex};
    let published = Fake::review()
        .recording()
        .pull_requests
        .clone()
        .unwrap()
        .unwrap();
    let external = Arc::new(Mutex::new(Vec::new()));
    let (mut probe, _) = support::probe::Probe::new(Fake::review());
    probe.pulls = Some(external.clone());
    let mut app = AtlasUi::new(Box::new(probe));
    app.show_tab(Tab::Review);
    let mut h = harness_sized(app, (1440.0, 1800.0));
    assert!(has(&h, words::NO_OPEN_PULL_REQUESTS));
    let revision = h.state().atlas.revision();
    *external.lock().unwrap() = published.clone();
    h.run_steps(3);
    // Control: another frame alone does not revalidate the revision's cached answer.
    assert!(has(&h, words::NO_OPEN_PULL_REQUESTS));
    button(&mut h, words::REFRESH_PULL_REQUESTS);
    assert!(!has(&h, words::NO_OPEN_PULL_REQUESTS));
    for pull in &published {
        assert!(has(
            &h,
            &words::pull_request_title(&pull.pull_request.pr, &pull.pull_request.title)
        ));
    }
    external.lock().unwrap().clear();
    h.state_mut().show_tab(Tab::Project);
    h.run_steps(2);
    h.state_mut().show_tab(Tab::Review);
    h.run_steps(3);
    assert!(has(&h, words::NO_OPEN_PULL_REQUESTS));
    assert_eq!(h.state().atlas.revision(), revision);
}

#[test]
fn open_reasons_are_in_the_function_card_with_missing_reason_control() {
    for present in [true, false] {
        let mut recording = Fake::review().recording().clone();
        let record = recording
            .jobs
            .iter_mut()
            .find_map(|(job, answer)| {
                matches!(job, atlas_api::Job::Review { pr } if pr == "pr/annotations")
                    .then(|| answer.as_mut().unwrap().review.as_mut().unwrap())
            })
            .unwrap();
        for (_, detail) in &mut record.function_details {
            detail.as_mut().unwrap().open_items = if present {
                vec![atlas_api::ReviewOpenItem {
                    written: None,
                    stale: None,
                    key: "documentation".into(),
                    reason: "Synthetic reason to defer documentation.".into(),
                    sources: vec![],
                    open: Some(true),
                }]
            } else {
                vec![]
            };
        }
        let mut h = over_recording(recording);
        review(&mut h, "pr/annotations");
        assert_eq!(
            any_contains(&h, "Synthetic reason to defer documentation."),
            present
        );
    }
}

#[test]
fn choice_sources_do_not_borrow_another_fields_provenance_and_the_comment_label_fits() {
    let mut h = over();
    review(&mut h, "pr/contradiction");
    assert!(has(&h, words::REVIEW_NO_CHOICE_SOURCE));
    let source = "the synthetic module's own source";
    assert_eq!(h.query_all_by_label_contains(source).count(), 1);
    let input = h
        .get_by_role_and_label(Role::TextInput, words::REVIEW_COMMENT)
        .rect();
    fn labels(
        shape: &egui::epaint::Shape,
        clip: egui::Rect,
        out: &mut Vec<(egui::Rect, egui::Rect)>,
    ) {
        match shape {
            egui::epaint::Shape::Text(t) if t.galley.text() == words::REVIEW_COMMENT => {
                out.push((t.galley.rect.translate(t.pos.to_vec2()), clip))
            }
            egui::epaint::Shape::Vec(shapes) => {
                for shape in shapes {
                    labels(shape, clip, out);
                }
            }
            _ => {}
        }
    }
    let mut painted = vec![];
    for shape in &h.output().shapes {
        labels(&shape.shape, shape.clip_rect, &mut painted);
    }
    assert_eq!(painted.len(), 1);
    let (label, clip) = painted[0];
    // The board's bar is one row: the words are the empty field's placeholder, whole inside it.
    let fits = |label: egui::Rect| {
        clip.contains_rect(label) && input.contains_rect(label) && label.left() > input.left()
    };
    assert!(
        fits(label),
        "comment placeholder {label:?} is clipped by {clip:?} or leaves the input {input:?}"
    );
    // Control: words running past the field's end are cut by it.
    assert!(!fits(
        label.translate(egui::vec2(input.right() - label.center().x, 0.0))
    ));
    review(&mut h, "pr/model-reading");
    assert!(any_contains(&h, "model example/model read libSceTiny.sprx"));
}

#[test]
fn the_same_function_in_two_pull_requests_has_distinct_widget_ids() {
    let mut recording = Fake::review().recording().clone();
    let pulls = recording.pull_requests.as_mut().unwrap().as_mut().unwrap();
    let first = pulls[0].clone();
    let mut other = first.clone();
    other.pull_request.pr = "synthetic-second-review".into();
    other.pull_request.title = "Same function, another request".into();
    *pulls = vec![first.clone(), other];
    let mut app = AtlasUi::new(Box::new(Fake::new(recording)));
    app.show_tab(Tab::Review);
    let mut h = harness_sized(app, (1440.0, 1800.0));
    h.run_steps(3);
    assert_eq!(
        h.query_all_by_label(&words::review_function_row(&first.functions[0]))
            .count(),
        2
    );
    assert!(support::clash::id_clashes(&h).is_empty());
    // Control: the detector reports an intentionally duplicated id.
    let mut control = egui_kittest::Harness::new_ui(|ui| {
        let id = egui::Id::new("synthetic-duplicate");
        ui.add(egui::TextEdit::singleline(&mut String::new()).id(id));
        ui.add(egui::TextEdit::singleline(&mut String::new()).id(id));
    });
    control.run_steps(2);
    assert!(!support::clash::id_clashes(&control).is_empty());
}

#[test]
fn the_review_result_switch_keeps_a_visible_button_named_c_above_the_choices() {
    let mut recording = Fake::tiny().recording().clone();
    let reviews = Fake::review().recording().clone();
    recording.project = reviews.project;
    recording.jobs = reviews.jobs;
    recording.pull_requests = reviews.pull_requests;
    let mut app = AtlasUi::new(Box::new(Fake::new(recording)));
    app.show_tab(Tab::Review);
    // The guide's normal window height, rather than the tall review test window.
    let mut h = harness_sized(app, support::SIZE);
    review(&mut h, "pr/name");
    let window = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0));
    let c_button = h.get_by_role_and_label(Role::Button, words::TAB_C).rect();
    for label in [words::TAB_HEADER, words::TAB_MANUAL, words::TAB_C] {
        // Header also names a workspace button above this result switch.
        let buttons: Vec<_> = h
            .query_all_by_role_and_label(Role::Button, label)
            .filter(|button| {
                (c_button.top()..=c_button.bottom()).contains(&button.rect().center().y)
            })
            .collect();
        assert_eq!(buttons.len(), 1, "one accessible button named {label}");
        assert!(
            window.contains_rect(buttons[0].rect()),
            "{label} is clipped"
        );
    }
    let comment = h
        .get_by_role_and_label(Role::TextInput, words::REVIEW_COMMENT)
        .rect();
    assert!(c_button.bottom() < comment.top());
    fn painted_c(
        shape: &egui::epaint::Shape,
        clip: egui::Rect,
        out: &mut Vec<(egui::Rect, egui::Rect)>,
    ) {
        match shape {
            egui::epaint::Shape::Text(text) if text.galley.text() == words::TAB_C => {
                out.push((text.galley.rect.translate(text.pos.to_vec2()), clip));
            }
            egui::epaint::Shape::Vec(shapes) => {
                for shape in shapes {
                    painted_c(shape, clip, out);
                }
            }
            _ => {}
        }
    }
    let mut painted = vec![];
    for shape in &h.output().shapes {
        painted_c(&shape.shape, shape.clip_rect, &mut painted);
    }
    assert_eq!(
        painted.len(),
        1,
        "the switch's C must not leak beside the comment"
    );
    let (label, clip) = painted[0];
    let visible = |rect| clip.contains_rect(rect) && c_button.contains_rect(rect);
    assert!(visible(label));
    // Control: a C painted beside the comment is outside its button, even if on screen.
    assert!(!visible(
        label.translate(comment.left_top() - label.left_top())
    ));
    button(&mut h, words::TAB_C);
    assert!(any_contains(&h, "After this pull request"));
    // Control: the Header button selects a different result, removing the C result's label.
    button(&mut h, words::TAB_HEADER);
    assert!(!any_contains(&h, "After this pull request"));
}

#[test]
fn function_results_share_the_selected_image_for_names_annotations_and_all_tabs() {
    for (platform, firmware, annotations) in [("ps5", "1.00", false), ("ps4", "9.00", true)] {
        let mut recording = Fake::review().recording().clone();
        let mut reviewed = recording
            .jobs
            .iter()
            .find_map(|(job, answer)| {
                matches!(job, atlas_api::Job::Review { pr } if pr == "pr/name")
                    .then(|| answer.as_ref().unwrap().review.clone().unwrap())
            })
            .unwrap();
        let mut function = reviewed.functions.as_ref().unwrap()[0].clone();
        function.id.platform = platform.into();
        function.id.firmware = firmware.into();
        // A names-only PS5 row cannot navigate through ReviewChange::function. An older
        // firmware row may still point at the reference image. Neither is the selected image.
        for change in &mut reviewed.review.changes {
            if platform == "ps5" {
                change.function = None;
            }
        }
        if annotations {
            let mut annotation = reviewed.review.changes[0].clone();
            annotation.id = reviewed.review.changes.len();
            annotation.file = format!("annotations/{platform}/{firmware}/libSceTiny.yaml");
            annotation.kind = atlas_api::ChangeKind::Local;
            function.changes.push(annotation.id);
            reviewed.review.changes.push(annotation);
        }
        let mut exact = reviewed.function_details[0].1.as_ref().unwrap().clone();
        let line = |text: &str| atlas_api::DiffLine {
            kind: atlas_api::DiffKind::Added,
            text: text.into(),
        };
        exact.header = vec![line("selected image header")];
        exact.manual = vec![line("selected image manual")];
        exact.c = vec![line("selected image C")];
        exact.after_c = vec![atlas_api::CodeLine {
            tokens: vec![atlas_api::Token {
                text: "selected image C".into(),
                kind: atlas_api::TokenKind::Syntax,
                said: None,
                subject: None,
                value: None,
            }],
            calls: vec![],
            addresses: vec![],
        }];
        exact.c_rows = vec![atlas_api::ComparedLine {
            here: None,
            there: Some("selected image C".into()),
            differs: true,
        }];
        reviewed.function_details = vec![(function.id.clone(), Ok(exact))];
        // Control data for the retired entry route: a plausible answer from the wrong image.
        for (_, answer) in &mut reviewed.details {
            let detail = answer.as_mut().unwrap();
            detail.header = vec![line("wrong image header")];
            detail.manual = vec![line("wrong image manual")];
            detail.c = vec![line("wrong image C")];
        }
        reviewed.functions = Some(vec![function.clone()]);
        recording.pull_requests = Some(Ok(Vec::new()));
        for missing in [false, true] {
            let mut variant = recording.clone();
            let mut review = reviewed.clone();
            if missing {
                review.function_details.clear();
            }
            variant.review = Some(review);
            let mut app = AtlasUi::new(Box::new(Fake::new(variant)));
            app.show_tab(Tab::Review);
            let mut h = harness_sized(app, (1440.0, 1500.0));
            for (tab, text) in [
                (words::TAB_HEADER, "selected image header"),
                (words::TAB_MANUAL, "selected image manual"),
                (words::TAB_C, "selected image C"),
            ] {
                button(&mut h, tab);
                assert_eq!(
                    any_contains(&h, text),
                    !missing,
                    "{platform}/{firmware} {tab}"
                );
                assert!(!any_contains(&h, "wrong image"));
            }

            // Control: an absent exact-image answer refuses rather than using the entry answer.
            if missing {
                assert!(any_contains(
                    &h,
                    "not recorded: this function's review detail"
                ));
            }
        }
    }
}

/// atl-107.64: a review with nothing changed says so and why, and neither accepts nor merges; the
/// card says what a pull request is compared with. The control: the same review accepted.
#[test]
fn a_review_with_nothing_changed_is_no_accept_and_says_why() {
    let why = "its head is already in main, the branch it merges into";
    for nothing in [true, false] {
        let mut v = Fake::review().recording().clone();
        let (_, answer) = v
            .jobs
            .iter_mut()
            .find(|(job, _)| matches!(job, atlas_api::Job::Review { pr } if pr == "pr/name"))
            .unwrap();
        let record = answer.as_mut().unwrap().review.as_mut().unwrap();
        record.review.against = "main".into();
        if nothing {
            record.review.verdict = atlas_api::Verdict::Nothing { why: why.into() };
            record.review.checks.clear();
            record.review.changes.clear();
            record.review.files.clear();
            record.functions = Some(Vec::new());
        }
        let mut h = over_recording(v);
        assert!(matches!(
            review(&mut h, "pr/name"),
            JobState::Succeeded { .. }
        ));
        assert!(any_contains(&h, "compared with main · base "));
        assert_eq!(has(&h, words::NOTHING_TO_REVIEW), nothing);
        assert_eq!(any_contains(&h, why), nothing);
        assert_eq!(has(&h, words::ACCEPT), !nothing);
        assert_eq!(any_contains(&h, "every check passes"), !nothing);
        assert_eq!(any_contains(&h, words::MERGE_NOT_READY), !nothing);
        assert!(!has(&h, words::REJECT));
    }
}

/// The working tree the same: nothing saved since HEAD is nothing to commit.
#[test]
fn a_working_tree_with_nothing_changed_offers_no_commit() {
    let why = "no file of the data differs from HEAD";
    for nothing in [true, false] {
        let mut v = Fake::review().recording().clone();
        let (_, answer) = v
            .jobs
            .iter_mut()
            .find(|(job, _)| matches!(job, atlas_api::Job::ReviewChanges))
            .unwrap();
        let record = answer.as_mut().unwrap().review.as_mut().unwrap();
        if nothing {
            record.review.verdict = atlas_api::Verdict::Nothing { why: why.into() };
            record.review.checks.clear();
            record.review.changes.clear();
            record.review.files.clear();
        }
        let mut h = over_recording(v);
        button(&mut h, words::REVIEW_MINE);
        for _ in 0..400 {
            if h.state().jobs.ended.is_some() {
                break;
            }
            h.run_steps(1);
        }
        h.run_steps(4);
        assert_eq!(has(&h, words::NOTHING_TO_COMMIT), nothing);
        assert_eq!(any_contains(&h, why), nothing);
        assert_eq!(has(&h, words::READY_TO_COMMIT), !nothing);
        assert_eq!(any_contains(&h, words::COMMIT_NOTE), !nothing);
        assert!(!has(&h, words::NOT_READY));
    }
}

/// `pr/name`'s review as recorded, changed by `change`.
fn with_review(change: impl Fn(&mut atlas_fake::ReviewRecord)) -> atlas_fake::Recording {
    let mut recording = Fake::review().recording().clone();
    for (job, answer) in &mut recording.jobs {
        if matches!(job, atlas_api::Job::Review { pr } if pr == "pr/name") {
            change(answer.as_mut().unwrap().review.as_mut().unwrap());
        }
    }
    recording
}

/// atl-107.65: every check passed and the open items are being read, or never were: nothing says
/// that nothing is left. The control: they were read, and there is none.
#[test]
fn open_items_not_read_are_never_none() {
    for (pending, unread) in [(true, None), (false, Some("cancelled")), (false, None)] {
        let mut h = over_recording(with_review(|r| {
            r.review.readings_pending = pending;
            r.review.readings_unread = unread.map(str::to_string);
        }));
        review(&mut h, "pr/name");
        assert!(has(&h, words::ACCEPT), "every check passed");
        let read = !pending && unread.is_none();
        assert_eq!(has(&h, words::NOTHING_TO_FIX), read, "{pending} {unread:?}");
        assert_eq!(has(&h, words::OPEN_ITEMS_UNREAD), unread.is_some());
    }
}

/// atl-107.65: a side's C that could not be read is said to be unknown, never removed or added.
/// The control: nothing says so of one that was read.
#[test]
fn a_c_that_could_not_be_read_is_not_shown_as_removed() {
    use atlas_api::ReviewSide::After;
    for unread in [vec![After], vec![]] {
        let mut h = over_recording(with_review(|r| {
            let detail = r.function_details[0].1.as_mut().unwrap();
            if !unread.is_empty() {
                detail.after_c.clear();
                detail.c.clear();
                detail.c_rows.clear();
            }
            detail.c_unread = unread.clone();
        }));
        review(&mut h, "pr/name");
        button(&mut h, words::TAB_C);
        let unknown = !unread.is_empty();
        assert_eq!(has(&h, words::c_not_known(&[After])), unknown);
        button(&mut h, "Diff");
        assert_eq!(has(&h, words::c_not_known(&[After])), unknown);
        assert_eq!(has(&h, "- int32_t sceTinyTakesPath(char *path)"), !unknown);
        button(&mut h, words::REVIEW_BEFORE);
        assert!(has(&h, "  int32_t sceTinyTakesPath(char *path)"));
    }
}

/// atl-107.65: the pull request is read while its checks run. What is not known is said to be so,
/// never as none or as passed, and nothing merges. The control: its checks ended, the same review
/// has its verdict and merges.
#[test]
fn a_pull_request_is_read_while_its_checks_run_and_nothing_passes_or_merges_yet() {
    for cancel in [false, true] {
        let recording = Fake::review().recording().clone();
        let mut h = over_fake(recording, false, |fake| fake.paced(12).listing_early(6));
        button(&mut h, words::REVIEW_ONE);
        type_into(&mut h, words::REVIEW_FIELD, "pr/name");
        button(&mut h, words::REVIEW_START);
        for _ in 0..400 {
            if has(&h, words::CHECKING) {
                break;
            }
            h.run_steps(1);
        }
        h.run_steps(2);
        assert!(h.state().jobs.running(), "opened before its checks ended");
        assert!(has(&h, words::CHECKING));
        assert!(has(&h, &words::checks_ended(0, 5)));
        assert!(any_contains(&h, "Not ended yet: Files, Conflicts"));
        assert!(any_contains(&h, "checking · 0 ended"));
        assert!(any_contains(&h, "open items not read yet"));
        assert!(any_contains(&h, "Open items read in 0 of 1 functions"));
        for wrong in ["0 open", "every check passes", "0 of 0"] {
            assert!(!any_contains(&h, wrong), "{wrong}");
        }
        for wrong in [words::ACCEPT, words::REJECT, words::NOTHING_TO_FIX] {
            assert!(!has(&h, wrong), "{wrong}");
        }
        // The function is read and marked, and the mark merges nothing.
        assert!(has(&h, words::REVIEW_COMMENT));
        button(&mut h, words::REVIEW_OK);
        assert!(h.state().jobs.running());
        assert!(any_contains(&h, words::MERGE_NOT_CHECKED));
        assert!(!has(&h, words::MERGE_REVIEW));
        if cancel {
            button(&mut h, "Cancel the review");
            // The review is asked again within REVIEW_AGAIN.
            let since = std::time::Instant::now();
            while has(&h, words::CHECKING) && since.elapsed().as_secs() < 20 {
                h.run_steps(1);
            }
            h.run_steps(4);
            assert!(has(&h, words::NO_VERDICT) && !has(&h, words::CHECKING));
            assert!(any_contains(&h, "no verdict · the checks were stopped"));
            assert!(has(&h, words::OPEN_ITEMS_UNREAD));
            assert!(any_contains(&h, words::MERGE_NOT_CHECKED));
            assert!(!has(&h, words::MERGE_REVIEW) && !has(&h, words::ACCEPT));
            continue;
        }
        for _ in 0..800 {
            if !h.state().jobs.running() {
                break;
            }
            h.run_steps(1);
        }
        h.run_steps(4);
        assert!(has(&h, words::ACCEPT) && !has(&h, words::CHECKING));
        assert!(has(&h, "5 of 5 pass"));
        assert!(!any_contains(&h, "not read yet"));
        assert!(has(&h, words::MERGE_REVIEW), "the mark given before counts");
    }
}
