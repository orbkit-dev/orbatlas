//! First-pass deferral through the real gate and per-function transaction, over tiny.
use super::retries::{commits, corrected};
use super::*;

#[test]
fn first_pass_commits_with_doc_open_and_missing_doc_reason_is_refused() {
    for with_reason in [false, true] {
        let fixture = Fixture::new();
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
        let mut answer = corrected(&fixture, &id, answer).unwrap();
        let reasons = answer["open_items"].as_array_mut().unwrap();
        assert!(reasons
            .iter()
            .any(|r| r["item"] == "step:doc" && r["reason"]["value"] == "documentation pass"));
        if !with_reason {
            // Control: keep every choice and every other reason; remove only doc's.
            reasons.retain(|r| r["item"] != "step:doc");
        }
        let scope = Scope {
            members: Some(BTreeSet::from([id.function.clone()])),
            ..scope
        };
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
            let doc = steps.steps.iter().find(|s| s.kind == "doc").unwrap();
            assert_ne!(doc.state, atlas_api::StepState::Done);
            assert!(doc.notes.iter().any(|n| n.contains("documentation pass")));
            let declaration = saved.declaration(saved.revision(), &id.function).unwrap();
            assert!(declaration.in_header.unwrap().c.contains(tiny::TINY_LONE));
            let diff = git_at(&paths[0], &["show", "--format=", "HEAD"]);
            assert!(diff.contains("documentation pass"));
            assert!(!diff.contains("ready: true"));
        } else {
            assert_eq!(report.refused.len(), 1);
            for refusal in &report.refused {
                let Failure::Submission(SubmitRefusal::Items { items }) = &refusal.refusal else {
                    panic!("expected a gate refusal: {refusal:?}");
                };
                assert_eq!(items.len(), 1, "only the doc reason was removed: {items:?}");
                assert!(matches!(&items[0].item,
                    atlas_api::SubmitItem::Step { kind, .. } if kind == "doc"));
                assert_eq!(items[0].label, "description");
            }
            assert!(git_at(&paths[0], &["diff", "fixture-base"]).is_empty());
        }
    }
}
