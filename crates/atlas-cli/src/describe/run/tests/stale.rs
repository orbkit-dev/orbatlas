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

const VARIABLE: &str = "variable:vanished_synthetic_variable";
const LOCAL: &str = "local:stack:-0x7f8";
/// An address no global and no function is at, and an argument no function has.
const OTHERS: [&str; 3] = ["global:0xfffffff0", "function:0xfffffff0", "step:param:99"];

/// A saved reason the function has nothing for, as its save writes it.
fn orphan(read: &atlas_api::Reading, key: &str) -> Value {
    let at = format!("{:#x}", read.address);
    let mut entry = json!({"function":at, "item":key,
        "reason":"An earlier synthetic reason",
        "sources":[{"for":["reason"],"kind":"reading","image":read.image,"at":at}]});
    if key == VARIABLE {
        entry["fingerprint"] = json!({"type":"struct SyntheticGone *","first_use":"0x1"});
    }
    entry
}

/// The reasons of the open variables are saved, one of them then made stale by hand; the answer's
/// own choices make another one an orphan. The converter removes both, and the pure conversion
/// without that step is the control the gate refuses.
#[test]
fn a_typed_answer_clears_stale_variable_reasons_with_its_pure_conversion_as_control() {
    typed_answer_clears(VARIABLE);
}

/// The same with a local's reason as the only one saved: no variable's reason leads to it.
#[test]
fn a_typed_answer_clears_a_local_s_orphan_reason_with_its_pure_conversion_as_control() {
    typed_answer_clears(LOCAL);
}

/// The same with a reason of each other kind the function no longer has what it names of.
#[test]
fn a_typed_answer_clears_a_global_s_a_function_s_and_a_step_s_orphan_reason() {
    for gone in OTHERS {
        typed_answer_clears(gone);
    }
}

fn typed_answer_clears(gone: &str) {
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
    let saved = |i: &atlas_api::ReadingItem| Edit::ReadingOpen {
        function: id.function.clone(),
        item: i.key.clone(),
        reason: Some("An earlier synthetic reason".into()),
        source: source.clone(),
    };
    let own = format!("function:{:#x}", read.address);
    let other = read.items.iter().filter(|i| i.key == own).map(saved);
    let other = other.collect();
    let edits = read
        .items
        .iter()
        .filter(|i| gone == VARIABLE && i.key.starts_with("variable:"))
        .map(|i| Edit::ReadingOpen {
            function: id.function.clone(),
            item: i.key.clone(),
            reason: Some("An earlier synthetic reason".into()),
            source: source.clone(),
        })
        .collect();
    // An internal callee's reason is saved beside, so the file has its section either way.
    let edits = if gone == VARIABLE { edits } else { other };
    for edit in [Edit::Batch { edits }, Edit::Save { confirmed: vec![] }] {
        app.command(Command {
            against: app.revision(),
            edit,
        })
        .unwrap();
    }
    add_reason(&root, &orphan(&read, gone));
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
    assert!(stale.contains(gone));
    assert!(
        stale.len() > usize::from(gone == VARIABLE),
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

/// A local given a reason and then another local's name is not listed, so the reading before the
/// answer says nothing of it. A batch that takes both names back makes it an orphan: the converter
/// removes it, and the batch without the removal is the control the gate refuses.
#[test]
fn the_converter_clears_a_reason_the_reading_did_not_list_with_its_batch_alone_as_control() {
    use atlas_api::{FunctionId, ReviewFunctionId, SplitPart, Storage, Subject};
    let name = "sceTinyLocalLoops";
    let fixture = Fixture::with(&["-DTINY_LOCAL_LOOPS"], &[name]);
    let nid = fixture.source.nid_of(fixture.source.revision(), name);
    let function = FunctionId::base(tiny::TINY, nid.unwrap());
    let id = ReviewFunctionId {
        platform: "ps4".into(),
        firmware: "11.00".into(),
        function: function.clone(),
    };
    let root = fixture.dir.path().join(tiny::REPO);
    let mut app = fixture.app_at(&root, &id, 720).unwrap();
    let first = context(&app, &function).unwrap();
    let (address, insn) = instructions(&first.assembly).into_iter().next().unwrap();
    let source = Source::ModelReading {
        model: "synthetic/model".into(),
        image: first.c.image.clone().unwrap(),
        at: format!("{address:#x}"),
        insn: insn.to_string(),
    };
    let pointers = |app: &App| {
        let c = app.function_c(app.revision(), &function).unwrap();
        let mut found: Vec<Storage> = Vec::new();
        for t in c.lines.iter().flat_map(|l| &l.tokens) {
            match &t.subject {
                Some(Subject::Local { storage })
                    if matches!(storage, Storage::Register { register, .. } if register == "RSI")
                        && !found.contains(storage) =>
                {
                    found.push(storage.clone())
                }
                _ => {}
            }
        }
        found
    };
    let named = |storages: &[Storage], name: &str| Edit::SplitLocal {
        function: function.clone(),
        parts: storages
            .iter()
            .map(|storage| SplitPart {
                storage: storage.clone(),
                range: None,
                name: name.into(),
                ty: (!name.is_empty()).then(|| "uint8_t *".into()),
            })
            .collect(),
        source: source.clone(),
    };
    let left_open = |key: &str| Edit::ReadingOpen {
        function: function.clone(),
        item: key.into(),
        reason: Some("An earlier synthetic reason".into()),
        source: source.clone(),
    };
    let run = |app: &mut App, edit: Edit| {
        let against = app.revision();
        app.command(Command { against, edit }).unwrap();
    };
    let one = pointers(&app)[..1].to_vec();
    run(&mut app, named(&one, "next_byte"));
    let both = pointers(&app);
    let copy = both.iter().find(|s| **s != one[0]);
    let copy = copy.expect("naming one pointer shows the other").clone();
    let Storage::Register { register, at } = &copy else {
        unreachable!()
    };
    let hidden = format!("local:register:{register}:{at}");
    run(&mut app, left_open(&hidden));
    run(&mut app, named(std::slice::from_ref(&copy), "next_byte"));
    let read = context(&app, &function).unwrap();
    assert!(
        !read.reading.has_reasons(),
        "the case this is about: no item says the reason: {:?}",
        read.reading
    );

    let submission = |app: &App, edits: Vec<Edit>| SubmitFunction {
        against: app.revision(),
        function: function.clone(),
        model: "synthetic/model".into(),
        batch: Edit::Batch { edits },
    };
    let mut edits = vec![named(&[one[0].clone(), copy.clone()], "")];
    let preview = app
        .preview_submit_function(submission(&app, edits.clone()))
        .unwrap();
    let open = preview.reading.items.iter();
    let open = open.filter(|i| !i.settled() && i.stale.is_none());
    edits.extend(open.map(|i| left_open(&i.key)));
    let steps = preview.steps.unwrap().steps;
    let steps = steps.iter().filter(|s| {
        use atlas_api::StepState::{Done, Waiting};
        s.form && s.kind != "ready" && !matches!(s.state, Done | Waiting)
    });
    edits.extend(steps.map(|s| left_open(&atlas_api::words::step_key(s))));
    let refusal = app.submit_function(submission(&app, edits.clone()));
    let refusal = format!("{:?}", refusal.unwrap_err());
    assert!(
        refusal.contains(&hidden) && refusal.contains("orphan"),
        "{refusal}"
    );

    let choice = |value: Value| json!({"value":value,"confidence":0.5,"evidence":[{"address":address,"instruction":insn}]});
    let answer = json!({"name":choice(json!(name)),
        "signature":choice(json!({"return_type":"int","parameter_types":[],"variadic":false})),
        "parameters":[],"locals":[],"internal_functions":[],"globals":[],"open_items":[]});
    let answer = typed::parse(&answer.to_string(), &instructions(&read.assembly)).unwrap();
    let mut proposal = batch::Proposal {
        answer: typed::TypedAnswer::First(answer),
        batch: Edit::Batch {
            edits: edits.clone(),
        },
    };
    // Control: with the function's own reading from before anything was saved no preview is made,
    // or it would have found this same orphan.
    let nothing_saved = &first.reading;
    assert!(!nothing_saved.may_go_stale() && read.reading.may_go_stale());
    batch::remove_stale_reasons(&app, nothing_saved, "synthetic/model", &mut proposal).unwrap();
    assert_eq!(
        proposal.batch,
        Edit::Batch {
            edits: edits.clone()
        }
    );
    batch::remove_stale_reasons(&app, &read.reading, "synthetic/model", &mut proposal).unwrap();
    let Edit::Batch { edits: converted } = &proposal.batch else {
        unreachable!()
    };
    assert!(
        matches!(&converted[0], Edit::ReadingOpen { item, reason: None, .. } if *item == hidden)
    );
    assert_eq!(converted[1..], edits[..]);
    app.submit_function(submission(&app, converted.clone()))
        .unwrap();
    let read = app.reading(app.revision(), &function).unwrap();
    assert!(read.may_submit() && read.items.iter().all(|i| i.key != hidden));
}

/// The first pass's accepted function with one more saved reason: skipped before any request.
/// The same reference without that reason is the control, sent and accepted.
#[test]
fn doc_pass_skips_a_function_with_a_stale_reason_with_its_removal_as_control() {
    for gone in [Some(VARIABLE), Some(LOCAL), Some(OTHERS[2]), None] {
        let stale = gone.is_some();
        let f = Fixture::new();
        let (scope, id, first, _) = doc_pass::first_pass(&f);
        doc_pass::merge(&f);
        let root = f.dir.path().join(tiny::REPO);
        if let Some(gone) = gone {
            let app = f.app_at(&root, &id, 710).unwrap();
            let read = app.reading(app.revision(), &id.function).unwrap();
            add_reason(&root, &orphan(&read, gone));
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
        if let Some(gone) = gone {
            let why = &report.skipped.iter().find(|s| s.id == id).unwrap().reason;
            assert!(
                why.contains(gone) && why.contains(Status::Orphan.words()),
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
