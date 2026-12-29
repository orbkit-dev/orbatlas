//! The approved review's interactions over invented API inputs, without a renderer or GPU.
mod support;

use atlas_api::{
    CodeLine, ComparedLine, ReviewChoice, ReviewChoiceKind, ReviewChoiceSource, ReviewMark, Source,
    Token, TokenKind,
};
use atlas_fake::{Fake, Recording};
use atlas_ui::{words, AtlasUi, Tab};
use egui::{accesskit::Role, Key};
use egui_kittest::{kittest::Queryable, Harness};

fn recording(with_choices: bool, long: bool) -> Recording {
    let mut recording = Fake::review().recording().clone();
    let mut review = recording
        .jobs
        .iter()
        .find_map(|(job, answer)| {
            matches!(job, atlas_api::Job::Review { pr } if pr == "pr/name")
                .then(|| answer.as_ref().unwrap().review.clone().unwrap())
        })
        .unwrap();
    let function = &mut review.functions.as_mut().unwrap()[0];
    function.name = "read_sample".into();
    function.summary.name = true;
    function.summary.prototype = true;
    function.summary.locals = 2;
    function.open_items = Some(1);
    function.head = "synthetic-reviewed-head".into();
    let mut second = function.clone();
    second.id.function.function = "fn_222".into();
    second.name = "next_sample".into();
    second.mark = ReviewMark::Ok;
    review.functions.as_mut().unwrap().push(second.clone());
    let mut third = second.clone();
    third.id.function.function = "fn_333".into();
    third.name = "unread_sample".into();
    third.mark = ReviewMark::Unread;
    review.functions.as_mut().unwrap().push(third.clone());
    let detail = review.function_details[0].1.as_mut().unwrap();
    let source = ReviewChoiceSource {
        source: Source::ModelReading {
            model: "example/reviewer".into(),
            image: "synthetic.sprx".into(),
            at: "0x128".into(),
            insn: "mov eax, 7".into(),
        },
        parts: vec!["name".into()],
        recorded: "{}".into(),
    };
    detail.choices = if with_choices {
        vec![ReviewChoice {
            entry: "stack:-8".into(),
            function: None,
            field: "name".into(),
            kind: ReviewChoiceKind::Local {
                storage: "stack -8".into(),
            },
            before: Some("old_value".into()),
            after: Some("sample_value".into()),
            sources: vec![source.clone()],
            before_sources: vec![],
            guess: None,
            warnings: vec!["breaks snake_case; use sample_value".into()],
            identifier: Some("sample_value".into()),
            identifier_lines: vec![1],
            identifier_tokens: vec![(1, 0)],
            evidence_lines: vec![if long { 90 } else { 2 }],
        }]
    } else {
        vec![]
    };
    detail.open_items = if with_choices {
        vec![atlas_api::ReviewOpenItem {
            written: None,
            stale: None,
            key: "documentation".into(),
            reason: "Documentation pass comes later.".into(),
            sources: vec![source],
            open: Some(true),
        }]
    } else {
        vec![]
    };
    detail.renamed = if with_choices {
        vec![atlas_api::ReviewIdentifier {
            choice: 0,
            before: Some("old_value".into()),
            after: "sample_value".into(),
        }]
    } else {
        vec![]
    };
    detail.after_c = (0..if long { 100 } else { 4 })
        .map(|i| CodeLine {
            tokens: vec![Token {
                text: match i {
                    0 => "int read_sample(void)".into(),
                    1 => "sample_value".into(),
                    2 => "return 7;".into(),
                    _ => format!("/* synthetic line {i} */"),
                },
                kind: if i == 1 {
                    TokenKind::Variable
                } else {
                    TokenKind::Syntax
                },
                said: None,
                subject: None,
                value: None,
            }],
            calls: vec![],
            addresses: vec![0x120 + i as u64],
        })
        .collect();
    detail.c_rows = detail
        .after_c
        .iter()
        .enumerate()
        .map(|(i, line)| ComparedLine {
            here: Some(if i == 1 {
                "old_value".into()
            } else if i > 2 && long {
                format!("/* old synthetic line {i} */")
            } else {
                line.tokens[0].text.clone()
            }),
            there: Some(line.tokens[0].text.clone()),
            differs: i == 1 || i > 2 && long,
        })
        .collect();
    let detail = detail.clone();
    review
        .function_details
        .push((second.id, Ok(detail.clone())));
    review.function_details.push((third.id, Ok(detail)));
    for function in review.functions.as_ref().unwrap() {
        for mark in [
            ReviewMark::Ok,
            ReviewMark::Unread,
            ReviewMark::Returned {
                comment: "Please explain.".into(),
            },
        ] {
            review.marks.push((
                atlas_api::MarkReview {
                    against: atlas_api::Revision(0),
                    pr: review.review.pr.clone(),
                    function: function.id.clone(),
                    head: function.head.clone(),
                    mark,
                },
                Ok("decision kept".into()),
            ));
        }
    }
    recording.review = Some(review);
    recording.pull_requests = Some(Ok(vec![]));
    recording
}

fn over(recording: Recording, height: f32) -> Harness<'static, AtlasUi> {
    let mut app = AtlasUi::new(Box::new(Fake::new(recording)));
    app.show_tab(Tab::Review);
    let mut h = Harness::builder()
        .with_size(egui::vec2(1440.0, height))
        .build_ui_state(|ui, app: &mut AtlasUi| app.ui(ui), app);
    h.run_steps(5);
    h
}
fn click(h: &mut Harness<'_, AtlasUi>, label: &str) {
    h.get_by_role_and_label(Role::Button, label).click();
    h.run_steps(4);
}

#[test]
fn new_names_progress_sources_warnings_and_open_reasons_have_missing_data_controls() {
    for present in [true, false] {
        let h = over(recording(present, false), 1500.0);
        assert!(h.query_by_label("1 ok · 0 returned · 2 unread").is_some());
        assert!(h
            .query_all_by_label_contains("2 locals · 1 open")
            .next()
            .is_some());
        assert!(h
            .query_all_by_label_contains("→ read_sample")
            .next()
            .is_some());
        for text in [
            "0x128: mov eax, 7",
            "example/reviewer",
            "breaks snake_case",
            "Documentation pass comes later.",
        ] {
            assert_eq!(
                h.query_all_by_label_contains(text).next().is_some(),
                present,
                "{text}"
            );
        }
        assert!(h
            .query_by_label(&format!("Naming rule · {} warnings", usize::from(present)))
            .is_some());
        // Control removes only the structured choices/reasons; no source or warning is invented.
        assert_eq!(
            h.query_by_label("No structured choices recorded for this function.")
                .is_some(),
            !present
        );
    }
}

#[test]
fn choice_selection_scrolls_to_evidence_and_code_identifier_returns_to_its_row() {
    let mut h = over(recording(true, true), 900.0);
    // Lines of the C seen whole in the window.
    let seen = |h: &Harness<'_, AtlasUi>| {
        let window = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0));
        h.query_all_by_label_contains("/* synthetic line ")
            .filter(|n| window.contains_rect(n.rect()))
            .count()
    };
    // Control: under the sections, at first, the pane is mostly out of the window.
    assert!(seen(&h) < 25, "{}", seen(&h));
    assert!(h.query_by_label("Evidence for selected choice").is_none());
    h.get_by_label("Review choice stack:-8 · name").click();
    h.run_steps(5);
    assert!(h.query_by_label("Evidence for selected choice").is_some());
    // Scrolled to, the C fills the column (board `ReviewFunction`), not a few lines' box.
    assert!(seen(&h) >= 25, "{}", seen(&h));
    // The chosen evidence is line 91, far outside the initial code viewport. Removing the
    // supplied line reference is the control: selecting still works but cannot mark evidence.
    let mut missing = recording(true, true);
    missing.review.as_mut().unwrap().function_details[0]
        .1
        .as_mut()
        .unwrap()
        .choices[0]
        .evidence_lines
        .clear();
    let mut control = over(missing, 900.0);
    control
        .get_by_label("Review choice stack:-8 · name")
        .click();
    control.run_steps(5);
    assert!(control
        .query_by_label("Evidence for selected choice")
        .is_none());
    // A short card exposes the identifier. Clicking its code token returns to the choice.
    let mut h = over(recording(true, false), 1500.0);
    h.get_by_role_and_label(Role::Label, "sample_value").click();
    h.run_steps(5);
    let choice = h.get_by_label("Review choice stack:-8 · name");
    assert!(choice.rect().top() >= 0.0);
    assert!(h.query_by_label("Evidence for selected choice").is_some());
}

#[test]
fn before_after_and_folded_diff_use_the_api_alignment_with_expansion_control() {
    let mut h = over(recording(true, false), 1500.0);
    assert!(h
        .query_by_role_and_label(Role::Label, "sample_value")
        .is_some());
    // Control: After shows no base line; the table's Before cell is not one.
    assert!(h.query_by_label("  old_value").is_none());
    click(&mut h, words::REVIEW_BEFORE);
    assert!(h.query_by_label("  old_value").is_some());
    assert!(h
        .query_by_role_and_label(Role::Label, "sample_value")
        .is_none());
    click(&mut h, "Diff");
    assert!(h.query_by_label("- old_value").is_some());
    assert!(h.query_by_label("+ sample_value").is_some());
    // Control: unchanged API-aligned C is omitted, not printed as a changed line.
    assert!(h.query_by_label("+ int read_sample(void)").is_none());
    let mut h = over(recording(true, true), 1500.0);
    click(&mut h, "Diff");
    assert!(h
        .query_by_label_contains("196 changed C lines folded")
        .is_some());
    assert!(h.query_by_label("- old_value").is_none());
    click(
        &mut h,
        "Show 196 changed C lines · may include decompiler re-rendering",
    );
    assert!(h.query_by_label("- old_value").is_some());
}

#[test]
fn decisions_stay_on_screen_and_navigation_skips_read_functions_without_typing_shortcuts() {
    let mut h = over(recording(true, true), 900.0);
    let window = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0));
    for label in [
        words::REVIEW_COMMENT,
        words::REVIEW_OK,
        words::REVIEW_RETURN,
        words::REVIEW_NEXT,
    ] {
        let rect = h.get_by_label(label).rect();
        assert!(window.contains_rect(rect), "{label}: {rect:?}");
        // Control: pushing the same bar below a long function violates visible containment.
        assert!(!window.contains_rect(rect.translate(egui::vec2(0.0, 900.0))));
    }
    h.key_press(Key::J);
    h.run_steps(4);
    assert!(h.query_by_label("next_sample · ok").is_some());
    h.key_press(Key::K);
    h.run_steps(4);
    assert!(h.query_by_label("read_sample · unread").is_some());
    h.key_press(Key::N);
    h.run_steps(4);
    assert!(h.query_by_label("unread_sample · unread").is_some());
    h.get_by_role_and_label(Role::TextInput, words::REVIEW_COMMENT)
        .click();
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, words::REVIEW_COMMENT)
        .type_text("jkonr");
    h.run_steps(4);
    assert!(h.query_by_label("unread_sample · unread").is_some());
    assert_eq!(
        h.get_by_role_and_label(Role::TextInput, words::REVIEW_COMMENT)
            .value()
            .as_deref(),
        Some("jkonr")
    );
}

#[test]
fn ok_and_return_keys_use_existing_commands_and_empty_returns_are_refused() {
    let mut h = over(recording(true, false), 900.0);
    h.key_press(Key::R);
    h.run_steps(4);
    assert!(h
        .query_by_label("Add a comment before returning this function.")
        .is_some());
    assert_eq!(
        h.state()
            .atlas
            .review_functions(h.state().atlas.revision())
            .unwrap()[0]
            .mark,
        ReviewMark::Unread
    );
    h.get_by_label("Review choice stack:-8 · name").click();
    h.run_steps(3);
    h.key_press(Key::O);
    h.run_steps(4);
    assert_eq!(
        h.state()
            .atlas
            .review_functions(h.state().atlas.revision())
            .unwrap()[0]
            .mark,
        ReviewMark::Ok
    );
    h.get_by_role_and_label(Role::TextInput, words::REVIEW_COMMENT)
        .click();
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, words::REVIEW_COMMENT)
        .type_text("Please explain.");
    h.run_steps(3);
    click(&mut h, words::REVIEW_RETURN);
    assert_eq!(
        h.state()
            .atlas
            .review_functions(h.state().atlas.revision())
            .unwrap()[0]
            .mark,
        ReviewMark::Returned {
            comment: "Please explain.".into()
        }
    );
    // Control removes the recorded command answer; the same UI must surface its refusal.
    let mut missing = recording(true, false);
    missing.review.as_mut().unwrap().marks.clear();
    let mut control = over(missing, 900.0);
    control.key_press(Key::O);
    control.run_steps(4);
    assert_eq!(
        control
            .state()
            .atlas
            .review_functions(control.state().atlas.revision())
            .unwrap()[0]
            .mark,
        ReviewMark::Unread
    );
    assert!(control
        .query_all_by_label_contains("not recorded: this function review")
        .next()
        .is_some());
}

fn underlined(shape: &egui::epaint::Shape, value: &str) -> bool {
    match shape {
        egui::epaint::Shape::Text(text) => {
            text.galley.text() == value
                && text
                    .galley
                    .job
                    .sections
                    .iter()
                    .any(|s| s.format.underline.width > 0.0)
        }
        egui::epaint::Shape::Vec(shapes) => shapes.iter().any(|s| underlined(s, value)),
        _ => false,
    }
}

#[test]
fn renamed_identifiers_are_underlined_only_when_the_api_marks_them_renamed() {
    for renamed in [true, false] {
        let mut recording = recording(true, false);
        if !renamed {
            recording.review.as_mut().unwrap().function_details[0]
                .1
                .as_mut()
                .unwrap()
                .renamed
                .clear();
        }
        let h = over(recording, 1500.0);
        assert_eq!(
            h.output()
                .shapes
                .iter()
                .any(|s| underlined(&s.shape, "sample_value")),
            renamed
        );
    }
}

#[test]
fn callers_calls_and_global_accesses_have_missing_context_controls() {
    for (present, scope) in [
        (true, "matching"),
        (false, "matching"),
        (true, "platform"),
        (true, "firmware"),
    ] {
        let mut recording = recording(true, false);
        let review = recording.review.as_mut().unwrap();
        let id = review.functions.as_ref().unwrap()[0].id.clone();
        let function = id.function.clone();
        review.function_callers.clear();
        let detail = review.function_details[0].1.as_mut().unwrap();
        if present {
            detail.after_c[2].calls.push(atlas_api::Call {
                name: "synthetic_callee".into(),
                said: None,
                target: None,
                passed: false,
            });
            detail.after_c[2].tokens.push(Token {
                text: "g_synthetic_state".into(),
                kind: TokenKind::Global,
                said: None,
                subject: None,
                value: None,
            });
        }
        recording.code_views.call_sites.clear();
        recording.code_views.summaries.clear();
        if present {
            let mut sites = Fake::tiny()
                .recording()
                .code_views
                .call_sites
                .iter()
                .filter_map(|(_, r)| r.as_ref().ok())
                .find(|s| s.count() > 0)
                .unwrap()
                .clone();
            sites.function = function.clone();
            for group in &mut sites.groups {
                for site in &mut group.sites {
                    site.caller = Some(("synthetic_caller".into(), 0x200));
                }
            }
            // The review's own answer, on the function's image (atl-107.64): the project's list
            // stays empty.
            let review = recording.review.as_mut().unwrap();
            review.function_callers.push((id, Ok(sites)));
            recording.code_views.summaries.push((
                function.clone(),
                Ok(atlas_api::Summary {
                    function,
                    demangled: None,
                    direct: None,
                    same: None,
                    sections: vec![atlas_api::SummarySection {
                        kind: atlas_api::SummaryKind::Writes,
                        title: "writes".into(),
                        entries: vec![atlas_api::SummaryEntry {
                            text: "synthetic measured global".into(),
                            detail: "4 bytes".into(),
                            line: None,
                            function: None,
                        }],
                    }],
                }),
            ));
        }
        let project = recording.project.as_mut().unwrap();
        match scope {
            "platform" => project.platform = "ps5".into(),
            "firmware" => project.firmware = Some("synthetic-other-firmware".into()),
            _ => {}
        }
        let h = over(recording, 1500.0);
        for value in [
            "synthetic_caller",
            "synthetic_callee",
            "g_synthetic_state",
            "synthetic measured global",
        ] {
            assert_eq!(
                h.query_all_by_label_contains(value).next().is_some(),
                present
                    && (scope == "matching"
                        || matches!(
                            value,
                            "synthetic_caller" | "synthetic_callee" | "g_synthetic_state"
                        )),
                "{value} in {scope}"
            );
        }
        // Control: callers the review cannot answer say so, never "none recorded".
        assert_eq!(
            h.query_by_label_contains("this review function's callers")
                .is_some(),
            !present
        );
        assert_eq!(
            h.query_by_label_contains("Measured accesses unavailable:")
                .is_some(),
            scope != "matching"
        );
    }
}

fn styled_tokens(shape: &egui::epaint::Shape, value: &str, selected: bool) -> usize {
    match shape {
        egui::epaint::Shape::Text(text) => text
            .galley
            .job
            .sections
            .iter()
            .filter(|section| {
                &text.galley.job.text[section.byte_range.start.0..section.byte_range.end.0] == value
                    && if selected {
                        section.format.background != egui::Color32::TRANSPARENT
                    } else {
                        section.format.underline.width > 0.0
                    }
            })
            .count(),
        egui::epaint::Shape::Vec(shapes) => shapes
            .iter()
            .map(|s| styled_tokens(s, value, selected))
            .sum(),
        _ => 0,
    }
}

#[test]
fn same_line_field_and_local_link_and_highlight_only_their_resolved_tokens() {
    for identities in [true, false] {
        let mut recording = recording(true, false);
        let detail = recording.review.as_mut().unwrap().function_details[0]
            .1
            .as_mut()
            .unwrap();
        let local = &mut detail.choices[0];
        local.identifier = Some("value".into());
        local.after = Some("value".into());
        // Both identities occur on line 1; only token 3 belongs to this local.
        local.identifier_tokens = if identities { vec![(1, 3)] } else { vec![] };
        let mut field = local.clone();
        field.entry = "synthetic-structure".into();
        field.kind = ReviewChoiceKind::Field {
            structure: "synthetic-structure".into(),
            offset: "4".into(),
        };
        field.before = field.after.clone();
        field.identifier_tokens = if identities { vec![(1, 1)] } else { vec![] };
        field.evidence_lines.clear();
        field.sources.clear();
        detail.choices.push(field);
        detail.renamed[0].after = "value".into();
        detail.after_c[1].tokens = [
            ("ctx->", None),
            (
                "value",
                Some(atlas_api::Subject::Field {
                    structure: "Synthetic".into(),
                    offset: 4,
                }),
            ),
            (" = ", None),
            (
                "value",
                Some(atlas_api::Subject::Local {
                    storage: atlas_api::Storage::Stack {
                        offset: "-0x8".into(),
                    },
                }),
            ),
            (";", None),
        ]
        .into_iter()
        .map(|(text, subject)| Token {
            text: text.into(),
            kind: TokenKind::Variable,
            said: None,
            subject,
            value: None,
        })
        .collect();
        let mut h = over(recording, 1700.0);
        assert_eq!(
            h.output()
                .shapes
                .iter()
                .map(|s| styled_tokens(&s.shape, "value", false))
                .sum::<usize>(),
            usize::from(identities)
        );
        h.get_by_label("Review choice stack:-8 · name").click();
        h.run_steps(4);
        assert!(h.query_by_label("Evidence for selected choice").is_some());
        assert_eq!(
            h.output()
                .shapes
                .iter()
                .map(|s| styled_tokens(&s.shape, "value", true))
                .sum::<usize>(),
            usize::from(identities)
        );
        // Clicking the same-spelled field must select its own row, even with a preferred local.
        h.get_all_by_role_and_label(Role::Label, "value")
            .next()
            .unwrap()
            .click();
        h.run_steps(4);
        assert_eq!(
            h.query_by_label("Evidence for selected choice").is_some(),
            !identities
        );
        h.get_all_by_role_and_label(Role::Label, "value")
            .nth(1)
            .unwrap()
            .click();
        h.run_steps(4);
        assert!(h.query_by_label("Evidence for selected choice").is_some());
    }
}

#[test]
fn removed_and_replaced_open_reasons_show_both_sides_evidence_beside_current_reasons() {
    for (removed, evidence) in [(true, true), (false, true), (false, false)] {
        let mut recording = recording(true, false);
        let detail = recording.review.as_mut().unwrap().function_details[0]
            .1
            .as_mut()
            .unwrap();
        let mut reason = detail.choices[0].clone();
        reason.kind = ReviewChoiceKind::ReadingOpen {
            key: "documentation".into(),
            was: None,
        };
        reason.field = "reason".into();
        reason.before = Some("Earlier reason needs review".into());
        reason.after = (!removed).then(|| "Replacement reason needs review".into());
        reason.sources[0].parts = vec!["reason".into()];
        reason.before_sources = reason.sources.clone();
        if let Source::ModelReading { model, .. } = &mut reason.before_sources[0].source {
            *model = "example/previous-reviewer".into();
        }
        if removed {
            reason.sources.clear();
            detail.open_items.clear();
        } else {
            detail.open_items[0].reason = reason.after.clone().unwrap();
        }
        if !evidence {
            reason.before_sources.clear();
            reason.sources.clear();
            detail.open_items[0].sources.clear();
        }
        detail.choices = vec![reason];
        let h = over(recording, 1900.0);
        // Left open is one list: a replaced reason is its item's line with what it was, a removed
        // one a line of its own, no longer open, with what it was.
        if removed {
            assert!(h
                .query_by_label_contains(
                    "documentation · no longer open: Earlier reason needs review"
                )
                .is_some());
            assert!(h.query_by_label_contains("Before: ").is_none());
        } else {
            assert!(h
                .query_by_label_contains("Before: Earlier reason needs review")
                .is_some());
            assert!(h.query_by_label_contains("no longer open").is_none());
        }
        assert_eq!(
            h.query_by_label_contains("example/previous-reviewer")
                .is_some(),
            evidence
        );
        assert_eq!(
            h.query_all_by_label_contains("example/reviewer")
                .next()
                .is_some(),
            evidence && !removed
        );
        if !removed {
            assert!(h
                .query_by_label_contains("open: Replacement reason needs review")
                .is_some());
        }
    }
}

#[test]
fn an_owned_callees_open_reasons_keep_their_function_and_text_with_own_and_removed_controls() {
    for (callee, before, after) in [
        (true, None, Some("Callee reason")),
        (true, Some("Earlier callee reason"), Some("Callee reason")),
        (true, Some("Earlier callee reason"), None),
        (false, Some("Earlier callee reason"), Some("Callee reason")),
    ] {
        let mut recording = recording(true, false);
        let review = recording.review.as_mut().unwrap();
        let own = review.functions.as_ref().unwrap()[0].id.clone();
        let detail = review.function_details[0].1.as_mut().unwrap();
        let mut reason = detail.choices[0].clone();
        reason.entry = "0x200 documentation".into();
        // The reviewed function leaves an item of the same key open.
        reason.kind = ReviewChoiceKind::ReadingOpen {
            key: "documentation".into(),
            was: None,
        };
        reason.field = "reason".into();
        let mut function = own.clone();
        if callee {
            function.function.function = "fn_200".into();
        }
        reason.function = Some(function);
        reason.before = before.map(str::to_string);
        reason.after = after.map(str::to_string);
        detail.choices.push(reason);
        let h = over(recording, 1900.0);
        let has = |text: &str| h.query_all_by_label_contains(text).next().is_some();
        assert!(has("documentation · open: Documentation pass comes later."));
        if !callee {
            // Control: the reviewed function's own reason is its item's line, not one more.
            assert!(has("Before: Earlier callee reason"));
            assert!(!has("of fn_200"));
            continue;
        }
        // The same key of another function neither hides its reason nor changes the own item's.
        assert_eq!(
            has("documentation of fn_200 · status unavailable: Callee reason"),
            after.is_some()
        );
        assert_eq!(
            has("documentation of fn_200 · no longer open: Earlier callee reason"),
            after.is_none()
        );
        assert_eq!(
            has("Before: Earlier callee reason"),
            before.is_some() && after.is_some()
        );
    }
}

#[test]
fn a_combined_rows_type_sources_are_reachable_with_a_name_only_control() {
    for with_type in [true, false] {
        let mut recording = recording(true, false);
        let detail = recording.review.as_mut().unwrap().function_details[0]
            .1
            .as_mut()
            .unwrap();
        let record = |part: &str, side: &str| {
            serde_json::json!({"for": [part], "note": format!("synthetic {side} {part} note")})
                .to_string()
        };
        let source = detail.choices[0].sources[0].clone();
        let sourced = |part: &str, side: &str| {
            let mut source = source.clone();
            source.recorded = record(part, side);
            vec![source]
        };
        let name = &mut detail.choices[0];
        name.before_sources = sourced("name", "before");
        name.sources = sourced("name", "after");
        let mut ty = name.clone();
        ty.field = "type".into();
        ty.before = Some("int".into());
        ty.after = Some("uint32_t".into());
        ty.before_sources = sourced("type", "before");
        ty.sources = sourced("type", "after");
        if with_type {
            detail.choices.push(ty);
        }
        let mut h = over(recording, 1900.0);
        h.get_by_label("Review choice stack:-8 · name").click();
        h.run_steps(4);
        assert!(h.query_by_label(&record("type", "after")).is_none());
        h.get_by_label("Recorded sources").click();
        h.run_steps(5);
        for side in ["before", "after"] {
            assert!(h.query_by_label(&record("name", side)).is_some());
            // Control: without a type choice in the row there is no type record to show.
            assert_eq!(h.query_by_label(&record("type", side)).is_some(), with_type);
        }
        assert_eq!(h.query_by_label("Before · type").is_some(), with_type);
    }
}

#[test]
fn after_never_requests_alignment_until_before_or_diff_is_selected() {
    let (probe, _) = support::probe::Probe::new(Fake::new(recording(true, false)));
    let order = probe.order.clone();
    let mut app = AtlasUi::new(Box::new(probe));
    app.show_tab(Tab::Review);
    let mut h = Harness::builder()
        .with_size(egui::vec2(1440.0, 1500.0))
        .build_ui_state(|ui, app: &mut AtlasUi| app.ui(ui), app);
    h.run_steps(5);
    assert!(order.lock().unwrap().contains(&"review_function_after"));
    assert!(!order.lock().unwrap().contains(&"review_function_detail"));
    assert!(h
        .query_by_role_and_label(Role::Label, "sample_value")
        .is_some());
    // Controls: each comparison tab really asks the alignment query; reopening After does not.
    for mode in [words::REVIEW_BEFORE, "Diff"] {
        order.lock().unwrap().clear();
        click(&mut h, mode);
        // Diff may reuse Before's cached alignment; its rendered lines prove the same answer.
        if mode == words::REVIEW_BEFORE {
            assert!(order.lock().unwrap().contains(&"review_function_detail"));
        }
        assert!(h
            .query_by_label(if mode == "Diff" {
                "- old_value"
            } else {
                "  old_value"
            })
            .is_some());
        click(&mut h, words::REVIEW_AFTER);
    }
}

#[test]
fn source_only_replacements_show_before_and_after_evidence_with_missing_side_controls() {
    for keep_before in [true, false] {
        let mut recording = recording(true, false);
        let detail = recording.review.as_mut().unwrap().function_details[0]
            .1
            .as_mut()
            .unwrap();
        let choice = &mut detail.choices[0];
        choice.before = choice.after.clone();
        let mut before = choice.sources[0].clone();
        if let Source::ModelReading { at, insn, .. } = &mut before.source {
            *at = "0x104".into();
            *insn = "mov eax, 3".into();
        }
        choice.before_sources = if keep_before { vec![before] } else { vec![] };
        let h = over(recording, 1500.0);
        assert!(h.query_by_label("Review choice stack:-8 · name").is_some());
        assert_eq!(
            h.query_all_by_label_contains("0x104: mov eax, 3")
                .next()
                .is_some(),
            keep_before
        );
        assert!(h.query_all_by_label_contains("After:").next().is_some());
        assert!(h
            .query_all_by_label_contains("0x128: mov eax, 7")
            .next()
            .is_some());
    }
}

#[test]
fn source_metadata_changes_are_marked_and_complete_records_expand_on_both_sides() {
    for field in ["commit", "note", "flow"] {
        for changed in [true, false] {
            let mut recording = recording(true, false);
            let detail = recording.review.as_mut().unwrap().function_details[0]
                .1
                .as_mut()
                .unwrap();
            detail.open_items.clear();
            let choice = &mut detail.choices[0];
            choice.before = choice.after.clone();
            choice.warnings.clear();
            let mut before_record = serde_json::json!({
                "kind": "freebsd", "commit": "a".repeat(40),
                "at": "synthetic/example.c:17", "for": ["name"],
                "note": "earlier synthetic note"
            });
            if field == "flow" {
                before_record = serde_json::json!({
                    "kind": "argument-flow", "for": ["name"],
                    "chain": "synthetic argument reaches a callee",
                    "flow": {"callees": ["synthetic_before"], "named": "names"}
                });
            }
            let mut after_record = before_record.clone();
            if changed {
                after_record[field] = match field {
                    "commit" => serde_json::json!("b".repeat(40)),
                    "note" => serde_json::json!("later synthetic note"),
                    _ => serde_json::json!({"callees": ["synthetic_after"], "named": "names"}),
                };
            }
            let source = |record: &serde_json::Value| ReviewChoiceSource {
                source: if field == "flow" {
                    Source::ArgumentFlow {
                        chain: record["chain"].as_str().unwrap().into(),
                    }
                } else {
                    Source::Freebsd {
                        commit: record["commit"].as_str().unwrap().into(),
                        file: "synthetic/example.c".into(),
                        line: 17,
                    }
                },
                parts: vec!["name".into()],
                recorded: record.to_string(),
            };
            choice.before_sources = vec![source(&before_record)];
            choice.sources = vec![source(&after_record)];
            let mut h = over(recording, 1900.0);
            // Same values and same short citation; each metadata field alone must mark a change.
            assert_eq!(
                h.query_all_by_label_contains("source changed")
                    .next()
                    .is_some(),
                changed
            );
            assert!(h.query_by_label(&before_record.to_string()).is_none());
            h.get_by_label("Review choice stack:-8 · name").click();
            h.run_steps(4);
            assert!(h.query_by_label(&before_record.to_string()).is_none());
            h.get_by_label("Recorded sources").click();
            h.run_steps(5);
            for record in [&before_record, &after_record] {
                assert!(h.query_all_by_label(&record.to_string()).next().is_some());
                let citation = source(record).source.words();
                assert!(h.query_all_by_label(&citation).next().is_some());
            }
            // Control: folding removes the complete records while keeping the choice visible.
            h.get_by_label("Recorded sources").click();
            h.run_steps(5);
            assert!(h.query_by_label(&before_record.to_string()).is_none());
        }
    }
}

#[test]
fn heading_uses_the_reviewed_functions_before_name_with_callee_and_missing_name_controls() {
    for own_before in [Some("old_caller"), None] {
        let mut recording = recording(true, false);
        let detail = recording.review.as_mut().unwrap().function_details[0]
            .1
            .as_mut()
            .unwrap();
        detail.before_name = own_before.map(str::to_string);
        let mut callee = detail.choices[0].clone();
        callee.entry = "0x222".into();
        callee.kind = ReviewChoiceKind::Name;
        callee.before = Some("old_callee".into());
        callee.after = Some("new_callee".into());
        detail.choices.insert(0, callee);
        let identity = recording
            .review
            .as_ref()
            .unwrap()
            .functions
            .as_ref()
            .unwrap()[0]
            .id
            .function
            .function
            .clone();
        let h = over(recording, 1500.0);
        let expected = format!("{} → read_sample", own_before.unwrap_or(&identity));
        assert!(h.query_by_label(&expected).is_some());
        assert!(h.query_by_label("old_callee → read_sample").is_none());
        assert_eq!(
            h.query_by_label("old_caller → read_sample").is_some(),
            own_before.is_some()
        );
    }
}

#[test]
fn oversized_comparison_shows_its_replacement_notice_only_in_comparison_modes() {
    let mut recording = recording(true, false);
    recording.review.as_mut().unwrap().function_details[0]
        .1
        .as_mut()
        .unwrap()
        .notes
        .push(atlas_api::words::REVIEW_ALIGNMENT_FALLBACK.into());
    let mut h = over(recording, 1500.0);
    assert!(h
        .query_by_label(atlas_api::words::REVIEW_ALIGNMENT_FALLBACK)
        .is_none());
    click(&mut h, "Diff");
    assert!(h
        .query_by_label(atlas_api::words::REVIEW_ALIGNMENT_FALLBACK)
        .is_some());
    click(&mut h, words::REVIEW_AFTER);
    assert!(h
        .query_by_label(atlas_api::words::REVIEW_ALIGNMENT_FALLBACK)
        .is_none());
}

#[test]
fn review_shows_stale_reason_status_with_the_same_reason_verified_as_control() {
    use atlas_api::ReadingOpenStatus as Status;
    for status in [Status::Orphan, Status::Moved, Status::Unverified] {
        let mut r = recording(true, false);
        r.review.as_mut().unwrap().function_details[0]
            .1
            .as_mut()
            .unwrap()
            .open_items[0]
            .stale = Some(status);
        let h = over(r, 1500.0);
        assert!(h
            .query_all_by_label_contains(status.words())
            .next()
            .is_some());
        assert!(h
            .query_all_by_label_contains("Documentation pass comes later.")
            .next()
            .is_some());
        let h = over(recording(true, false), 1500.0);
        assert!(h
            .query_all_by_label_contains(status.words())
            .next()
            .is_none());
        assert!(h
            .query_all_by_label_contains("Documentation pass comes later.")
            .next()
            .is_some());
    }
}

/// atl-107.77: a reason saved under its variable's new name is one line, said to be renamed.
/// Controls: with no old name nothing is said, and a stale one says that it is stale.
#[test]
fn a_reason_of_a_renamed_variable_says_so_on_its_own_line() {
    use atlas_api::ReadingOpenStatus as Status;
    for (was, stale) in [
        (Some("variable:uVar1"), None),
        (Some("variable:uVar1"), Some(Status::Moved)),
        (None, None),
    ] {
        let mut recording = recording(true, false);
        let detail = recording.review.as_mut().unwrap().function_details[0]
            .1
            .as_mut()
            .unwrap();
        let mut reason = detail.choices[0].clone();
        reason.kind = ReviewChoiceKind::ReadingOpen {
            key: "variable:uVar2".into(),
            was: was.map(str::to_string),
        };
        reason.field = "reason".into();
        reason.before = Some("Needs a caller".into());
        reason.after = reason.before.clone();
        detail.choices = vec![reason];
        // Numbered once more since: the item is under the variable's name of now.
        let item = &mut detail.open_items[0];
        item.key = "variable:uVar3".into();
        item.written = Some("variable:uVar2".into());
        item.reason = "Needs a caller".into();
        item.stale = stale;
        let h = over(recording, 1900.0);
        let count = |text: &str| h.query_all_by_label_contains(text).count();
        assert_eq!(
            count("renamed, same reason · was") > 0,
            was.is_some() && stale.is_none()
        );
        assert_eq!(count(Status::Moved.words()) > 0, stale.is_some());
        // One line of it: neither a removed reason nor one more under the file's name.
        assert_eq!(count("no longer open"), 0);
        assert_eq!(count("status unavailable"), 0);
        assert_eq!(count("Before: "), 0);
    }
}
