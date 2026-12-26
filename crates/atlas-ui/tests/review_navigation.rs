//! Review selection and visible layout over synthetic answers, without a renderer or GPU.

use atlas_api::{DiffKind, DiffLine, MarkReview, ReviewMark, Revision};
use atlas_fake::{Fake, Recording, ReviewRecord};
use atlas_ui::{words, AtlasUi, Tab};
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;

fn recorded(pr: &str) -> ReviewRecord {
    Fake::review()
        .recording()
        .jobs
        .iter()
        .find_map(|(job, answer)| {
            matches!(job, atlas_api::Job::Review { pr: name } if name == pr)
                .then(|| answer.as_ref().unwrap().review.clone().unwrap())
        })
        .unwrap()
}

fn over(recording: Recording, size: (f32, f32)) -> Harness<'static, AtlasUi> {
    let mut app = AtlasUi::new(Box::new(Fake::new(recording)));
    app.show_tab(Tab::Review);
    let mut h = Harness::builder()
        .with_size(egui::vec2(size.0, size.1))
        .build_ui_state(|ui, app: &mut AtlasUi| app.ui(ui), app);
    h.run_steps(5);
    h
}

fn click(h: &mut Harness<'_, AtlasUi>, label: &str) {
    h.query_all_by_role_and_label(Role::Button, label)
        .last()
        .unwrap()
        .click();
    h.run_steps(5);
}

fn added(text: &str) -> DiffLine {
    DiffLine {
        kind: DiffKind::Added,
        text: text.into(),
    }
}

#[test]
fn opening_a_request_defaults_once_and_an_explicit_function_click_is_kept() {
    let mut recording = Fake::review().recording().clone();
    let mut review = recorded("pr/name");
    let mut second = review.functions.as_ref().unwrap()[0].clone();
    second.id.function.function = "synthetic-second-function".into();
    second.name = "sceSyntheticSecond".into();
    review.functions.as_mut().unwrap().push(second.clone());
    let mut detail = review.function_details[0].1.as_ref().unwrap().clone();
    detail.header = vec![added("second function result")];
    review
        .function_details
        .push((second.id.clone(), Ok(detail)));
    let pulls = recording.pull_requests.as_mut().unwrap().as_mut().unwrap();
    pulls.truncate(1);
    pulls[0].functions = review.functions.clone().unwrap();
    let request =
        words::pull_request_title(&pulls[0].pull_request.pr, &pulls[0].pull_request.title);
    for (job, answer) in &mut recording.jobs {
        if matches!(job, atlas_api::Job::Review { pr } if pr == "pr/name") {
            answer.as_mut().unwrap().review = Some(review.clone());
        }
    }
    let second_label = words::review_function_row(&second);
    for explicit in [false, true] {
        let mut h = over(recording.clone(), (1440.0, 900.0));
        click(&mut h, if explicit { &second_label } else { &request });
        for _ in 0..400 {
            h.run_steps(1);
            if h.state().jobs.ended.is_some() {
                break;
            }
        }
        h.run_steps(5);
        click(&mut h, words::TAB_HEADER);
        assert!(h.state().jobs.ended.as_ref().unwrap().finished.is_ok());
        assert_eq!(
            h.query_by_label("+ second function result").is_some(),
            explicit
        );
        // Control: opening the request itself defaults to its first function, not the second.
        assert_eq!(
            h.query_by_label("sceSyntheticSecond · unread").is_some(),
            explicit
        );
        assert!(
            h.query_by_role_and_label(Role::Button, &request).is_none(),
            "discovery lists other requests; this review has its own function list"
        );
    }
}

#[test]
fn a_standalone_change_keeps_its_own_result_until_a_function_is_selected() {
    let mut recording = Fake::review().recording().clone();
    let mut review = recorded("pr/name");
    let function = review.functions.as_ref().unwrap()[0].clone();
    let mut change = review.review.changes[0].clone();
    change.id = 123;
    change.kind = atlas_api::ChangeKind::Structure;
    change.subject = "SyntheticStructure".into();
    change.function = None;
    let label = atlas_ui::views::review::row_label(&change);
    let mut detail = review.details[0].1.as_ref().unwrap().clone();
    detail.header = vec![added("struct SyntheticStructure;")];
    review.details.push((change.id, Ok(detail)));
    review.review.changes.push(change);
    review.function_details[0].1.as_mut().unwrap().header = vec![added("function result")];
    recording.review = Some(review);
    recording.pull_requests = Some(Ok(vec![]));
    let mut h = over(recording, (1440.0, 900.0));
    click(&mut h, words::TAB_HEADER);
    // Opening defaults to the first function. The standalone result is a different request.
    assert!(h.query_by_label("+ function result").is_some());
    assert!(h.query_by_label("+ struct SyntheticStructure;").is_none());
    click(&mut h, &label);
    h.run_steps(10);
    assert!(h.query_by_label("+ struct SyntheticStructure;").is_some());
    assert!(h.query_by_label("+ function result").is_none());
    assert!(h
        .query_by_role_and_label(Role::Button, words::REVIEW_OK)
        .is_none());
    // Control: selecting the function restores its result and decisions.
    click(&mut h, &words::review_function_row(&function));
    assert!(h.query_by_label("+ function result").is_some());
    assert!(h.query_by_label("+ struct SyntheticStructure;").is_none());
    assert!(h
        .query_by_role_and_label(Role::Button, words::REVIEW_OK)
        .is_some());
}

#[test]
fn owned_structure_header_remains_independently_selectable_beside_a_changed_prototype() {
    for keep_structure_hunk in [true, false] {
        let mut recording = Fake::review().recording().clone();
        let mut review = recorded("pr/name");
        let mut structure = review.review.changes[0].clone();
        structure.id = 123;
        structure.kind = atlas_api::ChangeKind::Structure;
        structure.subject = "SyntheticContext".into();
        structure.function = None;
        let label = atlas_ui::views::review::row_label(&structure);
        let mut detail = review.details[0].1.as_ref().unwrap().clone();
        detail.header = if keep_structure_hunk {
            vec![added("struct SyntheticContext { int flags; };")]
        } else {
            vec![]
        };
        review.details.push((structure.id, Ok(detail)));
        let function = &mut review.functions.as_mut().unwrap()[0];
        function.changes.push(structure.id);
        function.summary.prototype = true;
        let function_label = words::review_function_row(function);
        review.review.changes.push(structure);
        // The distant type definition is outside the function-name-filtered hunk.
        review.function_details[0].1.as_mut().unwrap().header = vec![added(
            "int synthetic_function(struct SyntheticContext *context);",
        )];
        recording.review = Some(review);
        recording.pull_requests = Some(Ok(vec![]));
        let mut h = over(recording, (1440.0, 1200.0));
        click(&mut h, words::TAB_HEADER);
        let prototype = "+ int synthetic_function(struct SyntheticContext *context);";
        let definition = "+ struct SyntheticContext { int flags; };";
        assert!(h.query_by_label(prototype).is_some());
        assert!(h.query_by_label(definition).is_none());
        click(&mut h, &label);
        assert!(h.query_by_label(prototype).is_none());
        // Control: removing the structure's own hunk removes only its definition.
        assert_eq!(h.query_by_label(definition).is_some(), keep_structure_hunk);
        click(&mut h, &function_label);
        assert!(h.query_by_label(prototype).is_some());
        assert!(h.query_by_label(definition).is_none());
    }
}

#[test]
fn local_annotation_functions_remain_reachable_without_hosted_discovery() {
    for (pr, missing) in [
        ("synthetic-local-branch", false),
        ("/synthetic/clone", false),
        ("synthetic-control", true),
    ] {
        let mut recording = Fake::review().recording().clone();
        let mut review = recorded("pr/annotations");
        review.review.pr = pr.into();
        let mut second = review.functions.as_ref().unwrap()[0].clone();
        second.id.function.function = "synthetic-second-function".into();
        second.name = "sceSyntheticSecond".into();
        let mut annotation = review.review.changes[0].clone();
        annotation.id = 123;
        annotation.subject = "synthetic_second_local".into();
        let annotation_label = atlas_ui::views::review::row_label(&annotation);
        second.changes = vec![annotation.id];
        review.review.changes.push(annotation);
        let mut detail = review.function_details[0].1.as_ref().unwrap().clone();
        detail.c_rows = vec![atlas_api::ComparedLine {
            here: None,
            there: Some("second function C".into()),
            differs: true,
        }];
        review
            .function_details
            .push((second.id.clone(), Ok(detail)));
        if !missing {
            review.functions.as_mut().unwrap().push(second.clone());
        }
        for mark in [
            ReviewMark::Ok,
            ReviewMark::Returned {
                comment: "Please clarify this choice.".into(),
            },
        ] {
            review.marks.push((
                MarkReview {
                    against: Revision(0),
                    pr: pr.into(),
                    function: second.id.clone(),
                    head: second.head.clone(),
                    mark,
                },
                Ok("decision kept".into()),
            ));
        }
        let base_head = words::base_head(
            &review.review.against,
            &review.review.base,
            &review.review.head,
        );
        recording.review = Some(review);
        recording.pull_requests = Some(Err(atlas_api::Refusal::NotFound {
            why: "synthetic hosted discovery unavailable".into(),
        }));
        let mut h = over(recording, (1440.0, 900.0));
        assert!(h.query_by_label(words::REVIEW_FUNCTIONS).is_some());
        assert!(h.query_by_label(&base_head).is_some());
        if missing {
            // Control: an annotation without a drawn owner stays a standalone selectable row.
            assert!(h
                .query_by_label(&words::review_function_row(&second))
                .is_none());
            assert!(h
                .query_by_role_and_label(Role::Button, &annotation_label)
                .is_some());
            continue;
        }
        assert!(h.query_by_label(&annotation_label).is_none());
        click(&mut h, &words::review_function_row(&second));
        click(&mut h, "Diff");
        assert!(h.query_by_label_contains("second function C").is_some());
        click(&mut h, words::REVIEW_OK);
        let functions = h
            .state()
            .atlas
            .review_functions(h.state().atlas.revision())
            .unwrap();
        assert_eq!(functions[1].mark, ReviewMark::Ok);
        assert_eq!(functions[0].mark, ReviewMark::Unread);
        h.get_by_role_and_label(Role::TextInput, words::REVIEW_COMMENT)
            .click();
        h.run_steps(1);
        h.get_by_role_and_label(Role::TextInput, words::REVIEW_COMMENT)
            .type_text("Please clarify this choice.");
        h.run_steps(3);
        click(&mut h, words::REVIEW_RETURN);
        let functions = h
            .state()
            .atlas
            .review_functions(h.state().atlas.revision())
            .unwrap();
        assert!(matches!(functions[1].mark, ReviewMark::Returned { .. }));
        assert_eq!(functions[0].mark, ReviewMark::Unread);
    }
}

#[test]
fn unified_review_c_draws_each_before_line_above_its_after_line() {
    let mut recording = Fake::review().recording().clone();
    recording.review = Some(recorded("pr/name"));
    recording.pull_requests = Some(Ok(vec![]));
    let mut h = over(recording, (1440.0, 900.0));
    click(&mut h, words::TAB_C);
    click(&mut h, "Diff");
    for (before, after) in [
        (
            "int32_t sceTinyTakesPath(char *path)",
            "int32_t sceTinyTakesPath(char *src)",
        ),
        ("  return *path + 5;", "  return *src + 5;"),
    ] {
        let before = h.get_by_label(&format!("- {before}")).rect();
        let after = h.get_by_label(&format!("+ {after}")).rect();
        let ordered = |before: egui::Rect, after: egui::Rect| before.bottom() <= after.top();
        assert!(ordered(before, after));
        // Control: the visible order predicate rejects the reversed rows from the review.
        assert!(!ordered(after, before));
    }
}

#[test]
fn the_opened_reviews_changes_and_base_to_head_are_visible_before_hosted_requests() {
    let mut recording = Fake::review().recording().clone();
    let review = recorded("pr/name");
    let base_head = words::base_head(
        &review.review.against,
        &review.review.base,
        &review.review.head,
    );
    let change = words::review_function_row(&review.functions.as_ref().unwrap()[0]);
    recording.review = Some(review);
    let mut h = over(recording, (1440.0, 900.0));
    let discovery = h.get_by_label(words::OPEN_PULL_REQUESTS).rect();
    let window = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0));
    let visible_before_discovery =
        |rect: egui::Rect| window.contains_rect(rect) && rect.bottom() < discovery.top();
    for label in [words::REVIEW_FUNCTIONS, &base_head, &change] {
        assert!(
            visible_before_discovery(h.query_all_by_label(label).next().unwrap().rect()),
            "{label} is below discovery or outside the normal window"
        );
    }
    // Control: placing the opened list below discovery violates the same visible-order check.
    let own = h.get_by_label(words::REVIEW_FUNCTIONS).rect();
    assert!(!visible_before_discovery(
        own.translate(egui::vec2(0.0, discovery.bottom()))
    ));
    h.state_mut().show_tab(Tab::Project);
    h.run_steps(3);
    assert!(h.query_by_label(words::REVIEW_FUNCTIONS).is_none());
}

fn texts(
    shape: &egui::epaint::Shape,
    clip: egui::Rect,
    out: &mut Vec<(String, egui::Rect, egui::Rect)>,
) {
    match shape {
        egui::epaint::Shape::Text(text) => out.push((
            text.galley.text().into(),
            text.galley.rect.translate(text.pos.to_vec2()),
            clip,
        )),
        egui::epaint::Shape::Vec(shapes) => {
            for shape in shapes {
                texts(shape, clip, out);
            }
        }
        _ => {}
    }
}

#[test]
fn request_rows_are_compact_and_their_elided_titles_stay_inside_the_queue() {
    let mut recording = Fake::review().recording().clone();
    let pulls = recording.pull_requests.as_mut().unwrap().as_mut().unwrap();
    pulls.truncate(2);
    for pull in pulls.iter_mut() {
        pull.pull_request.title =
            "A synthetic request title far too long to fit inside the queue column".into();
    }
    let labels: Vec<_> = pulls
        .iter()
        .map(|p| words::pull_request_title(&p.pull_request.pr, &p.pull_request.title))
        .collect();
    let functions: Vec<_> = pulls
        .iter()
        .map(|p| words::review_function_row(&p.functions[0]))
        .collect();
    let h = over(recording, (1440.0, 900.0));
    let mut painted = vec![];
    for shape in &h.output().shapes {
        texts(&shape.shape, shape.clip_rect, &mut painted);
    }
    let mut last = None;
    for (label, function) in labels.iter().zip(&functions) {
        let row = h.get_by_role_and_label(Role::Button, label).rect();
        let function = h
            .query_all_by_role_and_label(Role::Button, function)
            .find(|f| f.rect().top() >= row.bottom())
            .unwrap()
            .rect();
        let queue_right = h
            .get_by_role_and_label(Role::Button, words::REVIEW_ONE)
            .rect()
            .left()
            + h.state().theme.space.queue
            - 2.0 * h.state().theme.space.section;
        let inside = |rect: egui::Rect| rect.left() >= row.left() && rect.right() <= queue_right;
        assert!(
            inside(row),
            "request row {row:?} exceeds queue right {queue_right}"
        );
        let text = painted
            .iter()
            .find(|(text, rect, _)| text == label && rect.intersects(row))
            .expect("the request title is painted");
        assert!(
            row.contains_rect(text.1) && text.2.contains_rect(text.1),
            "title {:?} outside row {row:?} or clip {:?}",
            text.1,
            text.2
        );
        let compact = |before: egui::Rect, after: egui::Rect| {
            after.top() >= before.bottom()
                && after.top() - before.bottom() <= h.state().theme.space.gap
        };
        assert!(
            compact(row, function),
            "empty gap before function: {row:?} {function:?}"
        );
        // Control: a blank heading's worth of space is not a compact pair of queue rows.
        assert!(!compact(
            row,
            function.translate(egui::vec2(0.0, 3.0 * h.state().theme.space.section))
        ));
        if let Some(bottom) = last {
            assert!(row.top() - bottom <= h.state().theme.space.gap);
        }
        last = Some(function.bottom());
        // Control: a request row expanded beyond the column is rejected by the same predicate.
        assert!(!inside(row.expand2(egui::vec2(500.0, 0.0))));
    }
}

#[test]
fn unnamed_review_functions_say_no_name_yet() {
    let mut recording = Fake::review().recording().clone();
    let pulls = recording.pull_requests.as_mut().unwrap().as_mut().unwrap();
    pulls.truncate(1);
    let function = &mut pulls[0].functions[0];
    function.name = function.id.function.function.clone();
    let label = words::review_function_row(function);
    let name = words::entry(&function.name, &function.id.function, false);
    let mut review = recorded("pr/name");
    review.review.pr = "synthetic-local-review".into();
    review.functions = Some(vec![function.clone()]);
    recording.review = Some(review);
    let h = over(recording, (1440.0, 1500.0));
    assert_eq!(
        h.query_all_by_role_and_label(Role::Button, &label).count(),
        2
    );
    assert!(h.query_all_by_label(&name).count() >= 2);
    // Control: a named function keeps its name without the unnamed suffix.
    assert_eq!(
        words::entry(
            "sceSyntheticNamed",
            &h.state()
                .atlas
                .review_functions(h.state().atlas.revision())
                .unwrap()[0]
                .id
                .function,
            false
        ),
        "sceSyntheticNamed"
    );
}

#[test]
fn the_read_only_banner_is_painted_inside_its_dashed_box() {
    let mut recording = Fake::review().recording().clone();
    recording.review = Some(recorded("pr/name"));
    let h = over(recording, (1440.0, 900.0));
    let badge = h.get_by_label(words::READ_ONLY_REVIEW).rect();
    let mut painted = vec![];
    for shape in &h.output().shapes {
        texts(&shape.shape, shape.clip_rect, &mut painted);
    }
    let (_, rect, clip) = painted
        .iter()
        .find(|(text, _, _)| text == words::READ_ONLY_REVIEW)
        .expect("the read-only banner is painted");
    let inside = |rect| badge.contains_rect(rect) && clip.contains_rect(rect);
    assert!(
        inside(*rect),
        "banner {rect:?} outside box {badge:?} or clip {clip:?}"
    );
    // Control: the former full-width text spills beyond the allocated badge.
    assert!(!inside(rect.expand2(egui::vec2(badge.width(), 0.0))));
}
