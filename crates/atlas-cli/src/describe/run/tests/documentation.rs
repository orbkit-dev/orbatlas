//! First-pass deferral through the real gate and per-function transaction, over tiny.
use super::retries::{commits, corrected};
use super::*;

pub(super) fn public_target(fixture: &Fixture) -> (Scope, ReviewFunctionId, Value) {
    let scope = Scope::read(&fixture.source, tiny::TINY).unwrap();
    let nid = fixture
        .source
        .nid_of(fixture.source.revision(), tiny::TINY_LONE)
        .unwrap();
    let (id, answer) = fixture
        .script(&scope)
        .into_iter()
        .find(|(id, _)| id.function.function == nid)
        .expect("the synthetic unnamed export is queued");
    let answer = corrected(fixture, &id, answer).unwrap();
    let scope = Scope {
        selection: None,
        members: Some(BTreeSet::from([id.function.clone()])),
        ..scope
    };
    (scope, id, answer)
}

#[test]
fn first_pass_doc_reason_is_exact_with_missing_and_restored_controls() {
    documentation_reason("doc");
}

#[test]
fn first_pass_errors_reason_is_exact_with_missing_and_restored_controls() {
    documentation_reason("errors");
}

#[test]
fn first_pass_see_also_reason_is_exact_with_missing_and_restored_controls() {
    documentation_reason("see_also");
}

fn documentation_reason(kind: &str) {
    let key = format!("step:{kind}");
    for (reason, with_reason) in [
        (None, false),
        (Some("Needs documentation"), false),
        (Some("Documentation pass"), false),
        (Some("documentation  pass"), false),
        (Some("documentation pass"), true),
        (Some("documentation pass "), true),
        (Some(" \tdocumentation pass\r\n\u{2003}"), true),
    ] {
        let fixture = Fixture::new();
        let (scope, id, mut answer) = public_target(&fixture);
        let reasons = answer["open_items"].as_array_mut().unwrap();
        assert!(reasons
            .iter()
            .any(|r| r["item"] == key && r["reason"]["value"] == "documentation pass"));
        if let Some(reason) = reason {
            reasons.iter_mut().find(|r| r["item"] == key).unwrap()["reason"]["value"] =
                json!(reason);
        } else {
            // Control: keep every choice and every other reason; remove only this step's.
            reasons.retain(|r| r["item"] != key);
        }
        let (report, _, paths) = execute(&fixture, &scope, &[(id.clone(), answer)], None, false);
        assert_eq!(
            report.accepted.len(),
            usize::from(with_reason),
            "{report:#?}"
        );
        assert_eq!(commits(&paths[0]), usize::from(with_reason));
        let saved = fixture.app_at(&paths[0], &id, 100).unwrap();
        if with_reason {
            let steps = saved.steps(saved.revision(), &id.function).unwrap();
            let doc = steps.steps.iter().find(|s| s.kind == kind).unwrap();
            assert_ne!(doc.state, atlas_api::StepState::Done);
            assert!(doc
                .notes
                .contains(&atlas_api::words::left_open("documentation pass")));
            let declaration = saved.declaration(saved.revision(), &id.function).unwrap();
            assert!(declaration.in_header.unwrap().c.contains(tiny::TINY_LONE));
            let diff = git_at(&paths[0], &["show", "--format=", "HEAD"]);
            assert!(diff.contains("documentation pass"));
            assert!(!diff.contains("ready: true"));
        } else if reason.is_none() {
            assert_eq!(report.refused.len(), 1);
            for refusal in &report.refused {
                let Failure::Submission(SubmitRefusal::Items { items }) = &refusal.refusal else {
                    panic!("expected a gate refusal: {refusal:?}");
                };
                assert_eq!(items.len(), 1, "only this reason was removed: {items:?}");
                assert!(matches!(&items[0].item,
                    atlas_api::SubmitItem::Step { kind: refused, .. } if refused == kind));
                assert_eq!(
                    items[0].label,
                    atlas_api::words::step_label(kind, None, kind)
                );
            }
            assert!(git_at(&paths[0], &["diff", "fixture-base"]).is_empty());
        } else {
            assert_eq!(report.refused.len(), 1);
            assert!(matches!(&report.refused[0].refusal, Failure::Answer(why)
                if why == crate::describe::batch::FIRST_PASS_REFUSAL));
            assert!(git_at(&paths[0], &["diff", "fixture-base"]).is_empty());
        }
    }
}
