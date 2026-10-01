//! ATL-5.11's first criterion, on the owner's store: orbatlas opens a project made from ps4-abi's
//! data at b2e04c4 over the store and shows sceRandomGetRandomNumber (libSceRandom, 11.00) as
//! atlas-fake's spike recording shows it (`cargo xtask record-spike`, atlas-app over the same data
//! and store since ATL-6): every question that recording answers of that function, asked of
//! atlas-app, is answered alike.
//!
//! ⚠ Ignored by `cargo test`: they read the store. `cargo xtask store-tests` runs them with
//! `$ORBATLAS_STORE` set; without it they fail, never skip.

mod support;

use std::process::Command;

use atlas_api::{Atlas, FormFor, FunctionId};
use atlas_fake::replay::{self, Questions};
use atlas_fake::Fake;

fn random() -> FunctionId {
    FunctionId {
        library: "libSceRandom".into(),
        function: "PI7jIZj4pcE".into(),
    }
}

/// The recording's questions about `f` alone: its C, the cards, menus, forms and steps of its
/// code, its trials and listing, and its function views.
fn about(q: &Questions, f: &FunctionId) -> Questions {
    let of = |g: &FunctionId| g == f;
    Questions {
        recorded_from: q.recorded_from.clone(),
        c: q.c.iter().filter(|g| of(g)).cloned().collect(),
        cards: q
            .cards
            .iter()
            .filter(|k| of(&k.function))
            .cloned()
            .collect(),
        menus: q
            .menus
            .iter()
            .filter(|k| of(&k.function))
            .cloned()
            .collect(),
        forms: q
            .forms
            .iter()
            .filter(|k| of(&k.function))
            .cloned()
            .collect(),
        steps: q.steps.iter().filter(|g| of(g)).cloned().collect(),
        lists: q
            .lists
            .iter()
            .filter(|l| l.library == f.library)
            .cloned()
            .collect(),
        declarations: q.declarations.iter().filter(|g| of(g)).cloned().collect(),
        evidence: q
            .evidence
            .iter()
            .filter(|s| of(&s.function))
            .cloned()
            .collect(),
        fill_ins: q
            .fill_ins
            .iter()
            .filter(|s| of(&s.function))
            .cloned()
            .collect(),
        carries: q.carries.iter().filter(|g| of(g)).cloned().collect(),
        source_forms: q
            .source_forms
            .iter()
            .filter(|s| match s {
                FormFor::Part { function, .. } => of(function),
                FormFor::Local { local, .. } => of(&local.function),
                _ => false,
            })
            .cloned()
            .collect(),
        arg_values: q.arg_values.iter().filter(|g| of(g)).cloned().collect(),
        function_pages: q.function_pages.iter().filter(|g| of(g)).cloned().collect(),
        listings: q.listings.iter().filter(|g| of(g)).cloned().collect(),
        listing_cards: q
            .listing_cards
            .iter()
            .filter(|k| of(&k.function))
            .cloned()
            .collect(),
        listing_menus: q
            .listing_menus
            .iter()
            .filter(|k| of(&k.function))
            .cloned()
            .collect(),
        follows: q
            .follows
            .iter()
            .filter(|(_, k)| of(&k.function))
            .cloned()
            .collect(),
        trials: q
            .trials
            .iter()
            .filter(|t| of(&t.local.function))
            .cloned()
            .collect(),
        globals: q
            .globals
            .iter()
            .filter(|k| of(&k.function))
            .cloned()
            .collect(),
        ..Questions::default()
    }
}

/// How many questions `q` asks.
fn count(q: &Questions) -> usize {
    q.c.len()
        + q.cards.len()
        + q.menus.len()
        + q.forms.len()
        + q.steps.len()
        + q.lists.len()
        + q.declarations.len()
        + q.evidence.len()
        + q.fill_ins.len()
        + q.carries.len()
        + q.source_forms.len()
        + q.arg_values.len()
        + q.function_pages.len()
        + q.listings.len()
        + q.listing_cards.len()
        + q.listing_menus.len()
        + q.follows.len()
        + q.trials.len()
        + q.globals.len()
}

/// `a`'s answers to `q`, the function list left out (the recording lists every function it holds,
/// the application those of the library open), and the sets a list offers taken out, which are
/// returned: the recording's are those of ps4-abi's working tree, which holds an uncommitted one.
fn answers(q: &Questions, a: &dyn Atlas) -> (atlas_fake::Recording, Vec<Vec<String>>) {
    let mut r = replay::ask_queries(q, a);
    r.functions.clear();
    let mut sets = Vec::new();
    for (_, list) in &mut r.function_views.lists {
        if let Ok(list) = list {
            sets.push(std::mem::take(&mut list.sets));
        }
    }
    (r, sets)
}

#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn orbatlas_shows_sce_random_get_random_number_as_the_fake_did() {
    let store = support::store();
    let project = support::project();
    // As the desktop opens it: the project the working directory, so nothing names where it lies.
    std::env::set_current_dir(project).expect("cd into the project");
    let locator = atlas_app::commands::Locator {
        home: std::env::var_os("HOME").map(Into::into),
        store_var: Some(store.clone().into_os_string()),
    };
    let opened = atlas_app::commands::project::open(
        std::path::Path::new("."),
        Some("libSceRandom"),
        &locator,
        atlas_app::settings::Settings::located(),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let app = &opened.app;
    // The first function shown, which the window selects.
    assert_eq!(
        app.functions().first(),
        Some(&(random(), "sceRandomGetRandomNumber".to_string()))
    );
    let fake = Fake::load_spike().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        fake.functions().first(),
        app.functions().first(),
        "the fake showed it first too"
    );
    let q = about(&Questions::of(fake.recording()), &random());
    assert!(!q.c.is_empty() && !q.cards.is_empty() && !q.menus.is_empty() && !q.steps.is_empty());
    assert!(count(&q) > 50, "{} questions", count(&q));
    let (theirs, their_sets) = answers(&q, &fake);
    let (ours, our_sets) = answers(&q, app);
    assert_eq!(replay::differences(&theirs, &ours), Vec::<String>::new());
    // The sets offered are the project's sets/, as ps4-abi's were its working tree's.
    let mut listed: Vec<String> = std::fs::read_dir(project.join("sets"))
        .expect("sets/")
        .flatten()
        .filter_map(|e| {
            e.file_name()
                .to_string_lossy()
                .strip_suffix(".list")
                .map(str::to_string)
        })
        .collect();
    listed.sort();
    assert!(
        !our_sets.is_empty() && our_sets.iter().all(|s| *s == listed),
        "{our_sets:?}"
    );
    assert_eq!(their_sets.len(), our_sets.len());

    // The control: one token of the recording's C changed is a difference the comparison names.
    let mut changed = fake.recording().clone();
    let c = changed
        .c
        .iter_mut()
        .find(|c| c.function == random())
        .expect("its C is recorded");
    let token = c
        .lines
        .iter_mut()
        .flat_map(|l| l.tokens.iter_mut())
        .find(|t| t.text == "sceRandomGetRandomNumber")
        .expect("the C names the function");
    token.text = "sceRandomGetRandomNumbers".into();
    let changed = Fake::new(changed);
    let found = replay::differences(&answers(&q, &changed).0, &ours);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("c[0]"), "{found:?}");
}

/// The binary itself, without a window: it opens the project over the store and names what the
/// window would show first. The control: the same project with no store located is refused.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn the_binary_opens_the_project_over_the_store() {
    let store = support::store();
    let home = support::Scratch::new("binary-home");
    std::fs::create_dir_all(&home.0).expect("a home");
    let run = |store: Option<&std::path::Path>| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_orbatlas"));
        c.arg(support::project())
            .args(["--library", "libSceRandom", "--no-window"])
            .env_remove("ORBATLAS_STORE");
        match store {
            Some(s) => {
                c.env("ORBATLAS_STORE", s);
            }
            // A home with no configuration: no store is located.
            None => {
                c.env("HOME", &home.0);
            }
        }
        c.output().expect("orbatlas runs")
    };
    let ok = run(Some(&store));
    let out = String::from_utf8_lossy(&ok.stdout);
    assert_eq!(
        ok.status.code(),
        Some(0),
        "{out}{}",
        String::from_utf8_lossy(&ok.stderr)
    );
    assert!(
        out.starts_with("libSceRandom: sceRandomGetRandomNumber (PI7jIZj4pcE), "),
        "{out}"
    );
    let refused = run(None);
    assert_eq!(refused.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("no store configured"),
        "{}",
        String::from_utf8_lossy(&refused.stderr)
    );
}
