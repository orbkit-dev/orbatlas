//! Saved variable reasons that went stale: the first pass clears them, the documentation pass
//! leaves the function alone. Over tiny, with scripted answers.
use super::retries::{commits, corrected, Corrections};
use super::*;
use crate::describe::{answer as typed, batch, context, instructions};
use atlas_api::{Atlas, Command, Edit, ReadingOpenStatus as Status, Source};

/// `entry` added to the saved reasons of tiny's annotations in `root`, as the file is written.
fn add_reason(root: &Path, entry: &Value) {
    let path = root.join(format!("annotations/ps4/11.00/{}.yaml", tiny::TINY));
    let text = std::fs::read_to_string(&path).unwrap();
    let section = "\nreading_open:\n";
    assert_eq!(text.matches(section).count(), 1, "{text}");
    std::fs::write(
        &path,
        text.replace(section, &format!("{section}- {entry}\n")),
    )
    .unwrap();
}

/// A saved variable reason the current C has no variable for.
fn orphan(read: &atlas_api::Reading) -> Value {
    let at = format!("{:#x}", read.address);
    json!({"function":at, "item":"variable:vanished_synthetic_variable",
        "reason":"An earlier synthetic reason",
        "sources":[{"for":["reason"],"kind":"reading","image":read.image,"at":at}],
        "fingerprint":{"type":"struct SyntheticGone *","first_use":"0x1"}})
}

/// The reasons of the open variables are saved, one of them then made stale by hand; the answer's
/// own choices make another one an orphan. The converter removes both, and the pure conversion
/// without that step is the control the gate refuses.
#[test]
fn a_typed_answer_clears_stale_variable_reasons_with_its_pure_conversion_as_control() {
    let mut fixture = Fixture::new();
    let scope = Scope::read(&fixture.source, tiny::TINY).unwrap();
    // An internal function whose parameters are the open variables.
    let (id, answer) = fixture
        .script(&scope)
        .into_iter()
        .find(|(id, _)| id.function.function == "fn_600")
        .expect("tiny's internal worker is queued");
    let answer = corrected(&fixture, &id, answer).unwrap();
    let scope = Scope {
        selection: None,
        members: Some(BTreeSet::from([id.function.clone()])),
        ..scope
    };
    let root = fixture.dir.path().join(tiny::REPO);
    let mut app = fixture.app_at(&root, &id, 700).unwrap();
    let read = app.reading(app.revision(), &id.function).unwrap();
    let source = Source::Reading {
        corpus: None,
        image: read.image.clone(),
        at: format!("{:#x}", read.address),
    };
    let edits = read
        .items
        .iter()
        .filter(|i| i.key.starts_with("variable:"))
        .map(|i| Edit::ReadingOpen {
            function: id.function.clone(),
            item: i.key.clone(),
            reason: Some("An earlier synthetic reason".into()),
            source: source.clone(),
        })
        .collect();
    for edit in [Edit::Batch { edits }, Edit::Save { confirmed: vec![] }] {
        app.command(Command {
            against: app.revision(),
            edit,
        })
        .unwrap();
    }
    add_reason(&root, &orphan(&read));
    git_at(&root, &["add", "."]);
    git_at(&root, &["commit", "-m", "Earlier synthetic reasons"]);
    fixture.source = fixture.app_at(&root, &id, 701).unwrap();

    // Control: the same answer converted without the removals.
    let mut app = fixture.app_at(&root, &id, 702).unwrap();
    let read = context(&app, &id.function).unwrap();
    let pure = batch::convert(
        typed::parse(&answer.to_string(), &instructions(&read.assembly)).unwrap(),
        &id.function,
        "synthetic/model",
        read.c.image.as_deref().unwrap(),
    )
    .unwrap();
    let submission = SubmitFunction {
        against: app.revision(),
        function: id.function.clone(),
        model: "synthetic/model".into(),
        batch: pure.batch,
    };
    let stale: BTreeSet<String> = app
        .preview_submit_function(submission.clone())
        .unwrap()
        .reading
        .items
        .into_iter()
        .filter(|i| {
            i.stale
                .as_ref()
                .is_some_and(|s| matches!(s.status, Status::Orphan | Status::Moved))
        })
        .map(|i| i.key)
        .collect();
    assert!(stale.contains("variable:vanished_synthetic_variable"));
    assert!(
        stale.len() > 1,
        "the answer's own choices make a saved reason stale: {stale:?}"
    );
    assert!(app.submit_function(submission).is_err());

    let transport = Corrections::new([answer]);
    let (report, paths) =
        execute_with_transport(&fixture, &scope, &transport, Some(1), 1.try_into().unwrap());
    assert_eq!(report.accepted.len(), 1, "{report:#?}");
    assert_eq!(commits(&paths[0]), 1);
    let saved = fixture.app_at(&paths[0], &id, 703).unwrap();
    let read = saved.reading(saved.revision(), &id.function).unwrap();
    assert!(read.may_submit());
    assert!(read.items.iter().all(|i| i.stale.is_none()));
}

/// The first pass's accepted function with one more saved reason: skipped before any request.
/// The same reference without that reason is the control, sent and accepted.
#[test]
fn doc_pass_skips_a_function_with_a_stale_reason_with_its_removal_as_control() {
    for stale in [true, false] {
        let f = Fixture::new();
        let (scope, id, first, _) = doc_pass::first_pass(&f);
        doc_pass::merge(&f);
        let root = f.dir.path().join(tiny::REPO);
        if stale {
            let app = f.app_at(&root, &id, 710).unwrap();
            let read = app.reading(app.revision(), &id.function).unwrap();
            add_reason(&root, &orphan(&read));
            git_at(&root, &["add", "."]);
            git_at(&root, &["commit", "-m", "An earlier synthetic reason"]);
        }
        let (reference, source) = doc_pass::snapshot(&f, &id);
        let transport = doc_pass::scripted(&id, doc_pass::answer(&source, &id, &first));
        let (report, _) = doc_pass::run_doc(&f, &reference, &source, &scope, &transport, false);
        assert_eq!(
            transport.requests.borrow().len(),
            usize::from(!stale),
            "{report:#?}"
        );
        assert_eq!(report.accepted.len(), usize::from(!stale), "{report:#?}");
        assert_eq!(report.skipped.iter().any(|s| s.id == id), stale);
        assert_eq!(
            report.functions.len(),
            usize::from(!stale),
            "a skipped function is not counted to the limit"
        );
        if stale {
            let why = &report.skipped.iter().find(|s| s.id == id).unwrap().reason;
            assert!(
                why.contains("variable:vanished_synthetic_variable")
                    && why.contains(Status::Orphan.words()),
                "{why}"
            );
            // Its C is read, which finds the stale reason, only once the run reaches it: a run
            // whose limit is used up never does. The run above, without a limit, is the control.
            let mut queued = Report::default();
            let queue = documentation_queue(&source, &scope, &mut queued).unwrap();
            assert!(queue.iter().any(|i| i.id == id) && queued.skipped.is_empty());
            let (report, _) = doc_pass::run_doc_within(
                &f,
                &reference,
                &source,
                &scope,
                &transport,
                false,
                Some(0),
            );
            assert!(report.skipped.is_empty(), "{report:#?}");
        }
    }
}
