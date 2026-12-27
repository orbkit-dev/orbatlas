//! What the function shows open is what a reason is taken for, and a reason saved for it stays
//! until what its key names has left the function: a settled item and a step that is done keep
//! theirs. Over tiny, nothing recorded.
use super::*;
use atlas_api::{ReadingOpenStatus as Status, Refusal, StepState};

const REASON: &str = "Needs a synthetic caller";

fn open(dir: &std::path::Path) -> App {
    tiny::open(dir, &support::settings()).unwrap()
}

fn command(app: &mut App, edit: Edit) -> Result<(), Refusal> {
    let against = app.revision();
    app.command(Command { against, edit }).map(|_| ())
}

fn reason(app: &App, function: &FunctionId, key: &str, text: Option<&str>) -> Edit {
    let listing = app.listing(app.revision(), function).unwrap();
    Edit::ReadingOpen {
        function: function.clone(),
        item: key.into(),
        reason: text.map(str::to_string),
        source: source(&listing, true),
    }
}

/// The keys shown open, items and steps, and every other key of the two.
fn shown(app: &App, function: &FunctionId) -> (Vec<String>, Vec<String>) {
    let mut keys: Vec<(String, bool)> = reading(app, function)
        .items
        .iter()
        .map(|i| (i.key.clone(), !i.settled()))
        .collect();
    if !function.function.starts_with("fn_") {
        let steps = app.steps(app.revision(), function).unwrap().steps;
        keys.extend(
            steps
                .iter()
                .map(|s| (atlas_api::words::step_key(s), s.takes_reason())),
        );
    }
    let (open, rest): (Vec<_>, Vec<_>) = keys.into_iter().partition(|(_, open)| *open);
    let keys = |of: Vec<(String, bool)>| of.into_iter().map(|(key, _)| key).collect();
    (keys(open), keys(rest))
}

fn stale(app: &App, function: &FunctionId) -> Vec<(String, Status)> {
    let items = reading(app, function).items.into_iter();
    items
        .filter_map(|i| Some((i.key, i.stale?.status)))
        .collect()
}

/// A reason is taken for each key shown open and for no other.
fn takes_what_it_shows(app: &mut App, function: &FunctionId) -> Vec<String> {
    let (open, rest) = shown(app, function);
    for key in &open {
        let edit = reason(app, function, key, Some(REASON));
        command(app, edit).unwrap_or_else(|why| panic!("{key} is shown open: {why:?}"));
        run(app, Edit::Undo);
    }
    for key in &rest {
        let edit = reason(app, function, key, Some(REASON));
        assert!(command(app, edit).is_err(), "{key} is not shown open");
    }
    open
}

/// libc's variadic `open`: its declaration gives both parameters, so neither they nor a step is
/// shown open, and the refusal of a reason says that. Control: without the page they are shown
/// open and take one. Another export and an internal function are held to the same rule.
#[test]
fn a_reason_is_taken_for_what_is_shown_open_and_libc_s_parameters_are_not() {
    let dir = project();
    let function = f(tiny::TINY_DEVICE_CALLS[0]);
    let page = dir.join("freebsd/lib/libc/sys/open.2");
    let text = tiny::TINY_LIBC_PARAMS_PAGE_TEXT
        .replace(
            ".Fn sigreturn \"void *scp\"",
            ".Fn open \"const char *path\" \"int flags\" \"...\"",
        )
        .replace("SIGRETURN", "OPEN")
        .replace("sigreturn", "open");
    std::fs::write(&page, text).unwrap();
    let mut app = open(&dir);
    let steps = app.steps(app.revision(), &function).unwrap().steps;
    assert!(
        matches!(&steps[..], [one] if one.kind == "libc" && one.state == StepState::Done),
        "{steps:?}"
    );
    let read = reading(&app, &function);
    for name in ["path", "flags"] {
        let item = read
            .items
            .iter()
            .find(|i| i.label.starts_with(&format!("{name} (libc's `")))
            .unwrap_or_else(|| panic!("{name}: {read:?}"));
        assert!(item.settled() && item.label.contains("int flags, ...)"));
        let edit = reason(&app, &function, &item.key, Some(REASON));
        let why = format!("{:?}", command(&mut app, edit).unwrap_err());
        assert!(
            why.contains("settled") && why.contains("nothing to leave open"),
            "{why}"
        );
    }
    let of_libc = takes_what_it_shows(&mut app, &function);
    for other in [tiny::TINY_FUNCTION, tiny::TINY_DEVICE] {
        assert!(!takes_what_it_shows(&mut app, &f(other)).is_empty());
    }
    let (_, internal, _) = device(&app);
    assert!(!takes_what_it_shows(&mut app, &internal).is_empty());

    std::fs::remove_file(&page).unwrap();
    let mut app = open(&dir);
    let without = takes_what_it_shows(&mut app, &function);
    assert!(
        without.len() >= of_libc.len() + 2,
        "{of_libc:?} {without:?}"
    );
}

fn arity(function: &FunctionId, arity: u32, source: Source) -> Edit {
    Edit::Arity {
        function: function.clone(),
        arity,
        source,
        also: vec![],
    }
}

/// A lower count takes an argument's step away. The batch that lowers it removes the reason too,
/// at any place, and one that saves a reason for the argument after it is refused. Control: the
/// arguments that stay keep theirs.
#[test]
fn an_argument_s_reason_is_an_orphan_once_a_lower_count_leaves_it_out() {
    let dir = project();
    let mut app = open(&dir);
    let function = f(tiny::TINY_FUNCTION);
    let cited = source(&app.listing(app.revision(), &function).unwrap(), true);
    let named = Edit::FunctionName {
        function: function.clone(),
        name: tiny::TINY_FUNCTION.into(),
    };
    run(&mut app, named);
    run(&mut app, arity(&function, 3, cited.clone()));
    let [stays, goes] = ["step:param:1", "step:param:2"];
    let edits = [stays, goes]
        .map(|key| reason(&app, &function, key, Some(REASON)))
        .to_vec();
    run(&mut app, Edit::Batch { edits });
    assert_eq!(stale(&app, &function), []);
    let lower = arity(&function, 2, cited);
    let removal = reason(&app, &function, goes, None);

    run(&mut app, lower.clone());
    assert_eq!(stale(&app, &function), [(goes.to_string(), Status::Orphan)]);
    let new = reason(&app, &function, goes, Some("A new synthetic reason"));
    let why = format!("{:?}", command(&mut app, new.clone()).unwrap_err());
    assert!(why.contains("has no such item"), "{why}");
    run(&mut app, removal.clone());
    assert_eq!(stale(&app, &function), []);
    assert_eq!(reading(&app, &function).unlisted_reasons, [stays]);
    run(&mut app, Edit::Undo);
    run(&mut app, Edit::Undo);

    for edits in [
        vec![removal.clone(), lower.clone()],
        vec![lower.clone(), removal.clone()],
    ] {
        run(&mut app, Edit::Batch { edits });
        assert_eq!(stale(&app, &function), []);
        assert_eq!(reading(&app, &function).unlisted_reasons, [stays]);
        run(&mut app, Edit::Undo);
    }
    // The step is there when the batch is asked, and gone where the reason is applied.
    let edits = vec![removal, lower, new];
    let why = format!(
        "{:?}",
        command(&mut app, Edit::Batch { edits }).unwrap_err()
    );
    assert!(why.contains("has no such item"), "{why}");
}

/// The addresses of the globals the C of `function` refers to.
fn globals(app: &App, function: &FunctionId) -> Vec<u64> {
    let items = reading(app, function).items.into_iter();
    items
        .filter_map(|i| u64::from_str_radix(i.key.strip_prefix("global:0x")?, 16).ok())
        .collect()
}

fn global(
    function: &FunctionId,
    listing: &Listing,
    at: u64,
    size: u64,
    name: &str,
    ty: &str,
) -> Edit {
    Edit::GlobalVariable {
        function: function.clone(),
        at,
        size,
        name: name.into(),
        ty: Some(ty.into()),
        source: source(listing, true),
        structure: None,
    }
}

/// tiny's function run once and the internal one it passes, which sets the globals.
fn device(app: &App) -> (FunctionId, FunctionId, u64) {
    let function = f(tiny::TINY_DEVICE);
    let items = reading(app, &function).items;
    let init = items.iter().find_map(|i| i.key.strip_prefix("function:0x"));
    let init = u64::from_str_radix(init.expect("the function it passes"), 16).unwrap();
    let internal = FunctionId::base(tiny::TINY, format!("fn_{init:x}"));
    (function, internal, init)
}

/// The control of every orphan below: naming the global and the function, and the choice that makes
/// a step done, settle what the keys name and leave their reasons as they are.
#[test]
fn a_reason_of_a_settled_item_or_a_done_step_is_no_orphan() {
    let dir = project();
    let mut app = open(&dir);
    let (function, internal, init) = device(&app);
    let (keys, _) = shown(&app, &function);
    let edits = keys
        .iter()
        .map(|key| reason(&app, &function, key, Some(REASON)))
        .collect();
    run(&mut app, Edit::Batch { edits });
    let listing = app.listing(app.revision(), &function).unwrap();
    let of_init = app.listing(app.revision(), &internal).unwrap();
    let at = *globals(&app, &function).last().unwrap();
    let edits = vec![
        global(&function, &listing, at, 4, "synthetic_once", "int32_t"),
        Edit::Label {
            function: internal.clone(),
            address: init,
            name: "synthetic_init".into(),
            prototype: Some(InternalPrototype {
                returns: "void".into(),
                params: vec![],
            }),
            description: Some("Sets the synthetic state.".into()),
            source: source(&of_init, true),
        },
        arity(&function, 0, source(&listing, true)),
    ];
    run(&mut app, Edit::Batch { edits });
    let read = reading(&app, &function);
    for key in [format!("global:{at:#x}"), format!("function:{init:#x}")] {
        assert!(keys.contains(&key), "{key} was open: {keys:?}");
        let item = read.items.iter().find(|i| i.key == key).unwrap();
        assert!(item.settled() && item.left_open.is_some(), "{item:?}");
    }
    let steps = app.steps(app.revision(), &function).unwrap().steps;
    let arity = steps.iter().find(|s| s.kind == "arity").unwrap();
    assert_eq!(arity.state, StepState::Done);
    let key = "step:arity".to_string();
    assert!(keys.contains(&key) && read.unlisted_reasons.contains(&key));
    assert_eq!(stale(&app, &function), []);
}

/// An array typed over a global's address takes its key away: the reason is an orphan, removed
/// alone and in a batch, and a new one is refused. Control: the array's own global keeps its.
#[test]
fn a_global_s_reason_is_an_orphan_once_another_global_covers_it() {
    let dir = project();
    let mut app = open(&dir);
    let (_, function, _) = device(&app);
    let [first, at, last] = globals(&app, &function)[..3] else {
        panic!("tiny keeps three descriptors");
    };
    assert_eq!((at, last), (first + 4, first + 8));
    let [stays, one, two] = [first, at, last].map(|at| format!("global:{at:#x}"));
    let edits = [&stays, &one, &two]
        .map(|key| reason(&app, &function, key, Some(REASON)))
        .to_vec();
    run(&mut app, Edit::Batch { edits });
    assert_eq!(stale(&app, &function), []);
    let removals = [&one, &two].map(|key| reason(&app, &function, key, None));
    let listing = app.listing(app.revision(), &function).unwrap();
    let cover = global(
        &function,
        &listing,
        first,
        12,
        "synthetic_fds",
        "int32_t [3]",
    );

    run(&mut app, cover.clone());
    let orphan = |key: &String| (key.clone(), Status::Orphan);
    assert_eq!(stale(&app, &function), [orphan(&one), orphan(&two)]);
    let new = reason(&app, &function, &one, Some("A new synthetic reason"));
    let why = format!("{:?}", command(&mut app, new.clone()).unwrap_err());
    assert!(why.contains("has no such item"), "{why}");
    run(&mut app, removals[0].clone());
    assert_eq!(stale(&app, &function), [orphan(&two)]);
    // Nothing is saved for it any more, so there is nothing to remove.
    assert!(command(&mut app, removals[0].clone()).is_err());
    run(&mut app, Edit::Undo);
    run(&mut app, Edit::Undo);

    // In the batch that types the array, before the choice that takes the keys away and after it.
    let [a, b] = removals;
    let edits = vec![a.clone(), cover.clone(), b];
    run(&mut app, Edit::Batch { edits });
    assert_eq!(stale(&app, &function), []);
    let read = reading(&app, &function);
    let kept = read.items.iter().find(|i| i.key == stays).unwrap();
    assert!(kept.settled() && kept.left_open.is_some(), "{kept:?}");
    run(&mut app, Edit::Undo);
    let edits = vec![a, cover, new];
    let why = format!(
        "{:?}",
        command(&mut app, Edit::Batch { edits }).unwrap_err()
    );
    assert!(why.contains("has no such item"), "{why}");
}

/// A key the function never had, with nothing saved under it, is refused in the same words.
#[test]
fn a_reason_for_what_was_never_there_is_refused_as_for_what_is_gone() {
    let dir = project();
    let mut app = open(&dir);
    let function = f(tiny::TINY_DEVICE);
    for key in ["global:0xfffffff0", "step:param:99"] {
        let edit = reason(&app, &function, key, Some(REASON));
        let why = format!("{:?}", command(&mut app, edit).unwrap_err());
        assert!(
            why.contains("has no such item: leave this reason out"),
            "{why}"
        );
        // Control: with nothing saved there is nothing to leave out or to remove.
        let edit = reason(&app, &function, key, None);
        let why = format!("{:?}", command(&mut app, edit).unwrap_err());
        assert!(why.contains("not an open reading item"), "{why}");
    }
}

/// A form libc's declaration replaces leaves the reasons of its steps orphans, the reading's own
/// items apart, removed alone and in a batch. Control: without the page each step is there and
/// nothing is said of its reason.
#[test]
fn a_step_s_reason_is_an_orphan_once_libc_declares_the_function() {
    let dir = project();
    let page = dir.join("freebsd/lib/libc/sys/sigreturn.2");
    let text = std::fs::read_to_string(&page).unwrap();
    let function = f(tiny::TINY_LIBC_PARAMS);
    std::fs::remove_file(&page).unwrap();
    let mut app = open(&dir);
    let steps = app.steps(app.revision(), &function).unwrap().steps;
    let keys: Vec<_> = steps
        .iter()
        .filter(|s| s.takes_reason())
        .map(atlas_api::words::step_key)
        .collect();
    if keys.is_empty() {
        panic!("without its page the function's form is a person's: {steps:?}");
    }
    let edits = keys
        .iter()
        .map(|key| reason(&app, &function, key, Some(REASON)))
        .collect();
    run(&mut app, Edit::Batch { edits });
    run(&mut app, Edit::Save { confirmed: vec![] });
    assert_eq!(stale(&app, &function), []);
    assert_eq!(reading(&app, &function).unlisted_reasons.len(), keys.len());

    std::fs::write(&page, text).unwrap();
    let mut app = open(&dir);
    let mut expected: Vec<_> = keys.iter().map(|k| (k.clone(), Status::Orphan)).collect();
    expected.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(stale(&app, &function), expected);
    let first = reason(&app, &function, &keys[0], None);
    run(&mut app, first);
    assert_eq!(stale(&app, &function).len(), keys.len() - 1);
    let edits = keys[1..]
        .iter()
        .map(|key| reason(&app, &function, key, None))
        .collect();
    run(&mut app, Edit::Batch { edits });
    assert_eq!(stale(&app, &function), []);
}
