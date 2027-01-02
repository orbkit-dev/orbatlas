//! A submission replaces the source of a value and nothing else of it, also in a set that other
//! functions use (atl-107.122).
use super::*;

const NAME: &str = "SCE_TINY_MODE_ONE";

/// [`two`]'s set, where 37 cites the first instruction of `first`, which shows no number, and both
/// functions use the set.
fn shared(mut of: Two) -> (Two, Source, Source) {
    let ours = source(&of.app, &of.first);
    let theirs = source(&of.app, &of.second);
    accepted(&mut of.app, &of.first, vec![own(&of.first, &ours)]);
    accepted(
        &mut of.app,
        &of.second,
        vec![returns(&of.second, SET, &theirs)],
    );
    let shows = naming(&of.app, &of.first, 37, false).expect("an instruction that shows 37");
    assert_ne!(shows, ours);
    run(&mut of.app, value(37, NAME, &ours));
    (of, ours, shows)
}

fn recorded(app: &App) -> atlas_api::ConstantValue {
    let set = app.constant_set(app.revision(), tiny::TINY, SET).unwrap();
    set.values.into_iter().find(|v| v.value == 37).unwrap()
}

/// Submit `edits` as they are: [`send`] would give a value the instruction that shows it.
fn as_given(app: &mut App, function: &FunctionId, edits: Vec<Edit>) -> SubmitResult {
    let mut all = whole(app, function, Vec::new());
    all.extend(edits);
    submit(app, function, all)
}

fn refused_as_given(app: &mut App, function: &FunctionId, edit: Edit) -> Vec<SubmitIssue> {
    let before = app.revision();
    let found = issues(as_given(app, function, vec![edit]));
    assert_eq!(app.revision(), before, "a refusal changes nothing");
    found
}

/// The source alone is replaced, by one that a new value could have. The controls: the same source
/// with another name, and with another number, a source that shows another number, and one of a
/// function that the submitted one does not call.
#[test]
fn a_better_source_is_taken_while_others_use_the_set() {
    let (mut of, ours, shows) = shared(two());
    let (app, first) = (&mut of.app, &of.first);
    let used = "is used by sceTinyStateSet too";
    let found = refused_as_given(app, first, value(37, "SCE_TINY_MODE_BUSY", &shows));
    why(&found, &["37 (SCE_TINY_MODE_ONE) is changed", used]);
    let mut moved = value(38, NAME, &shows);
    if let Edit::ConstantValue { was, .. } = &mut moved {
        *was = Some(37);
    }
    let found = refused_as_given(app, first, moved);
    why(&found, &["37 (SCE_TINY_MODE_ONE) is removed", used]);
    let zero = naming(app, first, 0, false).unwrap();
    let found = refused_as_given(app, first, value(37, NAME, &zero));
    why(
        &found,
        &["37 (SCE_TINY_MODE_ONE)", "does not show this number"],
    );
    let theirs = source(app, &of.second);
    let found = refused_as_given(app, first, value(37, NAME, &theirs));
    why(
        &found,
        &["the source of the value 37 (SCE_TINY_MODE_ONE) does not hold"],
    );
    assert_eq!(recorded(app).sources, [ours]);
    as_given(app, first, vec![value(37, NAME, &shows)]).unwrap_or_else(|r| panic!("{r:#?}"));
    assert_eq!(recorded(app).sources, [shows]);
}

/// A person's source stays, whether others use the set or not. The control is the model's source in
/// its place, which is replaced.
#[test]
fn a_persons_source_is_never_replaced() {
    let (mut of, ours, shows) = shared(two());
    let (app, first) = (&mut of.app, &of.first);
    let Source::ModelReading { image, at, .. } = ours.clone() else {
        panic!("a model's reading");
    };
    let persons = Source::Reading {
        corpus: None,
        image,
        at,
    };
    for alone in [false, true] {
        if alone {
            let theirs = source(app, &of.second);
            run(app, returns(&of.second, "int32_t", &theirs));
        }
        run(app, value(37, NAME, &persons));
        let found = refused_as_given(app, first, value(37, NAME, &shows));
        why(
            &found,
            &["a person gave the value 37 (SCE_TINY_MODE_ONE) its source"],
        );
        assert_eq!(recorded(app).sources, std::slice::from_ref(&persons));
        run(app, value(37, NAME, &ours));
        as_given(app, first, vec![value(37, NAME, &shows)]).unwrap_or_else(|r| panic!("{r:#?}"));
        assert_eq!(recorded(app).sources, std::slice::from_ref(&shows));
    }
}

/// The source of the name and the note stay where the submission leaves them out, whichever model
/// took the name. The controls: another source of the name, and another note.
#[test]
fn the_source_of_the_name_and_the_note_are_kept() {
    let (mut of, ours, shows) = shared(constant_names::two_named());
    let (app, first) = (&mut of.app, &of.first);
    let mut from = constant_names::one();
    if let Source::SonyConstant { model, .. } = &mut from {
        *model = Some("synthetic/other".into());
    }
    let text = "Seen in two places.";
    let with = |source: &Source, from: Option<Source>, text: Option<&str>| {
        let mut edit = value(37, NAME, source);
        if let Edit::ConstantValue {
            name_source, note, ..
        } = &mut edit
        {
            (*name_source, *note) = (from, text.map(String::from));
        }
        edit
    };
    run(app, with(&ours, Some(from.clone()), Some(text)));
    let used = "is used by sceTinyStateSet too";
    for wrong in [
        with(&shows, Some(constant_names::one()), None),
        with(&shows, None, Some("Another note.")),
    ] {
        why(&refused_as_given(app, first, wrong), &[used]);
    }
    as_given(app, first, vec![with(&shows, None, None)]).unwrap_or_else(|r| panic!("{r:#?}"));
    let now = recorded(app);
    assert_eq!(now.sources, [shows]);
    assert_eq!(now.name_source, Some(from));
    assert_eq!(now.note.as_deref(), Some(text));
}

/// A source that is there already is no edit. The control is the source that was there before it.
#[test]
fn a_source_that_is_there_already_changes_nothing() {
    let (mut of, _, shows) = shared(two());
    let (app, first) = (&mut of.app, &of.first);
    as_given(app, first, vec![value(37, NAME, &shows)]).unwrap_or_else(|r| panic!("{r:#?}"));
    let found = refused_as_given(app, first, value(37, NAME, &shows));
    why(
        &found,
        &[
            "SCE_TINY_MODE_ONE of the set SceTinyMode",
            "changes nothing",
        ],
    );
    assert_eq!(recorded(app).sources, [shows]);
}

/// Nor is a person's source taken away with its value, or given again as a model's, in a set that
/// only the submitted function uses. The control of each is a model's source in its place, with
/// which the value is removed, moved and named anew.
#[test]
fn a_persons_source_is_never_taken_away() {
    let (mut of, ours, shows) = shared(constant_names::two_named());
    let (app, first) = (&mut of.app, &of.first);
    let theirs = source(app, &of.second);
    run(app, returns(&of.second, "int32_t", &theirs));
    let Source::ModelReading { image, at, .. } = ours.clone() else {
        panic!("a model's reading");
    };
    let persons = Source::Reading {
        corpus: None,
        image,
        at,
    };
    let by = |who: Option<&str>| {
        let mut from = constant_names::one();
        if let Source::SonyConstant { model, .. } = &mut from {
            *model = who.map(String::from);
        }
        from
    };
    let named = |source: &Source, from: Source| {
        let mut edit = value(37, NAME, source);
        if let Edit::ConstantValue { name_source, .. } = &mut edit {
            *name_source = Some(from);
        }
        edit
    };
    let removed = Edit::ConstantRemoveValue {
        library: tiny::TINY.into(),
        set: SET.into(),
        value: 37,
    };
    let shows_3 = naming(app, first, 3, false).expect("an instruction that shows 3");
    let mut moved = value(3, NAME, &shows_3);
    if let Edit::ConstantValue { was, .. } = &mut moved {
        *was = Some(37);
    }
    let again = named(&shows, constant_names::one());
    let other = by(Some("synthetic/other"));
    // What is recorded: a person's source of the number or of the name, and a model's there.
    for (case, edit, person, model) in [
        (
            "removed",
            removed.clone(),
            value(37, NAME, &persons),
            value(37, NAME, &shows),
        ),
        (
            "moved",
            moved,
            value(37, NAME, &persons),
            value(37, NAME, &shows),
        ),
        (
            "named again",
            again,
            named(&shows, by(None)),
            named(&shows, other.clone()),
        ),
        (
            "removed with its name",
            removed,
            named(&shows, by(None)),
            named(&shows, other),
        ),
    ] {
        run(app, person);
        let before = recorded(app);
        let found = refused_as_given(app, first, edit.clone());
        let says = "a person gave the value 37 (SCE_TINY_MODE_ONE) its source";
        assert!(
            found.iter().any(|i| i.why.contains(says)),
            "{case}: {found:#?}"
        );
        assert_eq!(recorded(app), before, "{case}");
        run(app, model);
        let before = recorded(app);
        as_given(app, first, vec![edit]).unwrap_or_else(|r| panic!("{case}: {r:#?}"));
        let set = app.constant_set(app.revision(), tiny::TINY, SET).unwrap();
        let now = set.values.into_iter().find(|v| v.value == 37);
        assert_ne!(now, Some(before), "{case}");
        // The value is there for the next case, and its name on no other number.
        if case == "moved" {
            run(
                app,
                Edit::ConstantRemoveValue {
                    library: tiny::TINY.into(),
                    set: SET.into(),
                    value: 3,
                },
            );
        }
    }
}
