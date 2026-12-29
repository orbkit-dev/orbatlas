//! atl-107.85: a saved source that quotes a helper as `call fn_600` holds once the helper has a
//! label, so one submission labels it however many entries quote it.
use super::*;

const LABEL: &str = "tinyHelper";

/// The project with a second export that calls fn_600, beside sceTinyErrnoWrapper.
fn helper_project() -> atlas_testkit::temp::TempDir {
    let more = ["-DTINY_MERGED_VALUES"];
    project_built(false, &more, &["sceTinyMergedValues"], |raw| raw)
}

/// The first instruction of `function` that names `symbol`: where it is, as the listing prints it.
fn naming(app: &App, function: &FunctionId, symbol: &str) -> Option<Source> {
    let listing = app.listing(app.revision(), function).ok()?;
    listing.lines.iter().find_map(|line| {
        let insn = atlas_app::reading::instruction_text(
            line.address,
            line.note_at,
            line.line.tokens.iter().map(|t| t.text.as_str()),
        );
        insn.split_whitespace()
            .any(|word| word == symbol)
            .then(|| Source::ModelReading {
                model: "synthetic/model".into(),
                image: listing.image.clone().unwrap(),
                at: format!("{:#x}", line.address.unwrap()),
                insn,
            })
    })
}

/// Two exports that call fn_600, each with its source there.
fn callers(app: &App) -> [(&'static str, Source); 2] {
    ["sceTinyErrnoWrapper", "sceTinyMergedValues"]
        .map(|name| (name, naming(app, &f(name), "fn_600").unwrap()))
}

fn quoting(source: &Source, symbol: &str) -> Source {
    let mut source = source.clone();
    let Source::ModelReading { insn, .. } = &mut source else {
        unreachable!()
    };
    *insn = insn.replace("fn_600", symbol);
    source
}

fn note(function: &FunctionId, source: &Source) -> Edit {
    Edit::Doc {
        function: function.clone(),
        param: None,
        text: "Calls the helper.".into(),
        source: source.clone(),
        also: vec![],
    }
}

/// The internal function at `address` named `name`, by its own code; `within` is the function whose
/// C the edit is made in.
fn label(app: &App, within: &FunctionId, address: u64, name: &str) -> Edit {
    let own = FunctionId::base(tiny::TINY, format!("fn_{address:x}"));
    Edit::Label {
        function: within.clone(),
        address,
        name: name.into(),
        source: source(app, &own),
        prototype: None,
        description: None,
    }
}

fn refused(app: &mut App, edit: Edit) -> String {
    let command = Command {
        against: app.revision(),
        edit,
    };
    app.command(command).unwrap_err().to_string()
}

#[test]
fn one_submission_labels_a_helper_that_two_entries_quote() {
    let dir = helper_project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let callers = callers(&app);
    for (name, source) in &callers {
        let function = f(name);
        run(
            &mut app,
            Edit::FunctionName {
                function: function.clone(),
                name: (*name).into(),
            },
        );
        run(
            &mut app,
            Edit::Returns {
                function: function.clone(),
                ty: "int32_t".into(),
                source: source.clone(),
                also: vec![],
            },
        );
        run(&mut app, note(&function, source));
    }
    let edits = complete_internal(&app);
    submit(&mut app, &internal(), edits).unwrap();
    // The listing prints the label now, and both entries still quote the address name.
    for (name, source) in &callers {
        assert!(naming(&app, &f(name), "fn_600").is_none());
        assert!(naming(&app, &f(name), "synthetic_worker").is_some());
        run(&mut app, note(&f(name), source));
    }
    // The save holds every source to the image again.
    run(&mut app, Edit::Save { confirmed: vec![] });
    let names = std::fs::read_to_string(dir.join(tiny::REPO).join("names/libSceTiny.yaml"));
    assert_eq!(names.unwrap().matches("fn_600").count(), 4);
}

/// The quoted address is the label's, and only the label that stands is quoted. Each refusal has the
/// same source with the right symbol as its control.
#[test]
fn a_quoted_address_name_holds_only_for_the_function_the_label_is_of() {
    let dir = helper_project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let (name, called) = callers(&app)[0].clone();
    let function = f(name);
    run(
        &mut app,
        Edit::FunctionName {
            function: function.clone(),
            name: name.into(),
        },
    );
    let quote = |app: &mut App, symbol: &str, holds: bool| {
        let edit = note(&function, &quoting(&called, symbol));
        if holds {
            run(app, edit);
        } else {
            let why = refused(app, edit);
            assert!(why.contains("the listing prints"), "{symbol}: {why}");
        }
    };
    quote(&mut app, "fn_600", true);
    quote(&mut app, LABEL, false);
    let edit = label(&app, &function, 0x600, LABEL);
    run(&mut app, edit);
    quote(&mut app, "fn_600", true);
    quote(&mut app, LABEL, true);
    // The address name of another function.
    quote(&mut app, "fn_610", false);
    // Taken away: the address name holds, the label does not.
    let edit = label(&app, &function, 0x600, "");
    run(&mut app, edit);
    quote(&mut app, "fn_600", true);
    quote(&mut app, LABEL, false);
    // Moved to another function, whose address name is not this one's either.
    let other = app
        .listing(app.revision(), &f("sceTinyErrnoWrapper"))
        .unwrap()
        .lines
        .iter()
        .flat_map(|l| &l.line.tokens)
        .filter_map(|t| t.text.strip_prefix("fn_"))
        .filter_map(|at| u64::from_str_radix(at, 16).ok())
        .find(|at| *at != 0x600)
        .expect("a second internal function");
    let edit = label(&app, &function, other, LABEL);
    run(&mut app, edit);
    quote(&mut app, "fn_600", true);
    quote(&mut app, LABEL, false);
    quote(&mut app, &format!("fn_{other:x}"), false);
}

/// A choice of the same submission may quote the label it gives, in either order, and the address
/// name beside it. The control is the submission without the label.
#[test]
fn a_label_of_the_same_submission_counts() {
    let dir = helper_project();
    let app = tiny::open(&dir, &support::settings()).unwrap();
    let (name, called) = callers(&app)[0].clone();
    let function = f(name);
    let named = Edit::FunctionName {
        function: function.clone(),
        name: name.into(),
    };
    let labelled = label(&app, &function, 0x600, LABEL);
    let why = |edits: Vec<Edit>| {
        let preview = app
            .preview_submit_function(SubmitFunction {
                against: app.revision(),
                function: function.clone(),
                model: "synthetic/model".into(),
                batch: Edit::Batch { edits },
            })
            .unwrap();
        let Some(SubmitRefusal::Items { items }) = preview.refusal else {
            panic!("the steps are open")
        };
        items
            .into_iter()
            .filter(|i| i.why.contains("the listing prints"))
            .count()
    };
    for (symbol, alone) in [("fn_600", 0), (LABEL, 1)] {
        let quoted = note(&function, &quoting(&called, symbol));
        let with = [named.clone(), labelled.clone(), quoted.clone()];
        assert_eq!(why(with.to_vec()), 0, "{symbol} after the label");
        let with = [named.clone(), quoted.clone(), labelled.clone()];
        assert_eq!(why(with.to_vec()), 0, "{symbol} before the label");
        assert_eq!(why(vec![named.clone(), quoted]), alone, "{symbol}");
    }
}
