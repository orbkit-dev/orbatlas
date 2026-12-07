//! Unconverted queries refuse explicit images; image-aware reads report an unknown image as
//! not found. Each successful recorded base-image question is the control. Recordings stay untouched.
use super::*;
use serde::{de::DeserializeOwned, Serialize};
use serde_json::Value;

const IMAGE: &str = "alternate-synthetic.sprx";

/// Change only FunctionIds, including ids nested in trials, forms, bindings and batches.
fn in_alternate<T: Serialize + DeserializeOwned>(input: &T) -> Option<T> {
    fn patch(value: &mut Value) -> bool {
        match value {
            Value::Object(object)
                if object.get("library").is_some_and(Value::is_string)
                    && object.get("function").is_some_and(Value::is_string) =>
            {
                object.insert("image".into(), IMAGE.into());
                true
            }
            Value::Object(object) => object.values_mut().map(patch).fold(false, |a, b| a | b),
            Value::Array(values) => values.iter_mut().map(patch).fold(false, |a, b| a | b),
            _ => false,
        }
    }
    let mut value = serde_json::to_value(input).unwrap();
    patch(&mut value).then(|| serde_json::from_value(value).unwrap())
}

fn refuses<T: std::fmt::Debug>(answer: Result<T, Refusal>, path: &str) {
    assert!(
        matches!(answer, Err(Refusal::Refused { ref field, ref why })
        if field.as_deref() == Some("image")
            && why.contains("alternate image not yet supported")
            && why.contains(IMAGE)),
        "{path}: {answer:?}"
    );
}

fn queries(app: &dyn Atlas, q: &Questions, image_reads: bool) {
    let at = app.revision();
    macro_rules! query {
        ($field:ident, $method:ident) => {
            query!($field, $method, |key| (key));
        };
        ($field:ident, $method:ident, |$key:ident| ($($args:expr),+)) => {{
            let mut controls = 0;
            for key in &q.$field {
                let Some(alternate) = in_alternate(key) else { continue };
                let $key = key;
                if app.$method(at, $($args),+).is_ok() {
                    controls += 1;
                    let $key = &alternate;
                    let answer = app.$method(at, $($args),+);
                    if image_reads && matches!(stringify!($method), "function_c" | "reading" | "listing" | "follow" | "token_menu" | "listing_menu" | "preview_url" | "call_card" | "listing_card" | "summary" | "type_card" | "call_sites" | "customize_form" | "steps" | "declaration" | "step_evidence" | "fill_in" | "carry" | "source_form" | "check_source" | "internal" | "split_panel" | "image_structures" | "image_structure" | "field_type_size") {
                        assert!(matches!(answer, Err(Refusal::NotFound { .. })), "{answer:?}");
                    } else {
                        refuses(answer, stringify!($method));
                    }
                    break;
                }
            }
            assert!(controls > 0, "{} needs a successful base-image control", stringify!($method));
        }};
    }
    query!(c, function_c);
    query!(cards, call_card);
    query!(menus, token_menu);
    query!(forms, customize_form);
    query!(readings, reading);
    query!(steps, steps);
    query!(declarations, declaration);
    query!(evidence, step_evidence);
    query!(fill_ins, fill_in);
    query!(carries, carry);
    query!(source_forms, source_form);
    query!(checks, check_source);
    query!(families, constant_family, |key| (
        &key.0,
        &key.1,
        key.2.as_ref()
    ));
    query!(headers, constant_headers, |key| (&key.0, &key.1, &key.2));
    query!(constant_arguments, constant_argument);
    query!(arg_values, arg_values);
    query!(function_pages, pages_of);
    query!(listings, listing);
    query!(listing_cards, listing_card);
    query!(listing_menus, listing_menu);
    query!(follows, follow, |key| (key.0, &key.1));
    query!(trials, trial);
    query!(globals, global_proposal);
    query!(types, type_card);
    query!(summaries, summary);
    query!(pointer_targets, pointer_targets, |key| (key.0, &key.1));
    query!(call_sites, call_sites);
    query!(internals, internal);
    query!(split_panels, split_panel);
    query!(image_structures, image_structures);
    query!(structure_tables, image_structure);
    query!(type_sizes, field_type_size);
    query!(preview_urls, preview_url);
    query!(results, result);
    query!(edit_previews, preview_edit);
    query!(other_sides, other_sides);
}

#[test]
fn resolving_queries_reject_unknown_images_with_base_image_controls() {
    let fake = Fake::tiny();
    let q = Questions::of(fake.recording());
    queries(&open(), &q, true);
    queries(&fake, &q, false);
}

#[test]
fn commands_refuse_unknown_images_before_lowering_or_mutating() {
    let recorded = Fake::tiny().recording().clone();
    let mut controls = std::collections::BTreeSet::new();
    for (edit, answer) in &recorded.commands {
        if answer.is_err() || controls.contains(edit.family()) {
            continue;
        }
        let Some(alternate) = in_alternate(edit) else {
            continue;
        };
        // Each command has its own app, as in the recording contract, with its prerequisites.
        for (index, mut app) in [
            Box::new(open()) as Box<dyn Atlas>,
            Box::new(Fake::new(recorded.clone())),
        ]
        .into_iter()
        .enumerate()
        {
            if let Some((_, setup)) = recorded.setups.iter().find(|(e, _)| e == edit) {
                for first in setup {
                    app.command(Command {
                        against: app.revision(),
                        edit: first.clone(),
                    })
                    .unwrap();
                }
            }
            let revision = app.revision();
            let before = app.unsaved(revision).unwrap();
            let answer = app.command(Command {
                against: revision,
                edit: alternate.clone(),
            });
            if index == 0 && matches!(&answer, Err(Refusal::NotFound { .. })) {
                assert!(answer.unwrap_err().to_string().contains(IMAGE));
            } else {
                // Recorded answers and the still-guarded copy/binding commands retain the
                // compatibility refusal; image-aware editors resolve and reject the unknown image.
                refuses(answer, edit.family());
            }
            assert_eq!(app.revision(), revision);
            assert_eq!(app.unsaved(revision).unwrap(), before);
            app.command(Command {
                against: revision,
                edit: edit.clone(),
            })
            .unwrap();
            controls.insert(edit.family());
        }
    }
    assert!(controls.contains("function_name"), "{controls:?}");
    assert!(controls.contains("local"), "{controls:?}");
}

#[test]
fn nested_trial_images_refuse_while_the_outer_function_stays_base() {
    let app = open();
    let mut recorded = Fake::tiny().recording().clone();
    let (edit, function) = recorded
        .commands
        .iter()
        .find_map(|(edit, answer)| {
            if answer.is_err() {
                return None;
            }
            match edit {
                Edit::GlobalScalar { function, .. } => Some((edit.clone(), function.clone())),
                _ => None,
            }
        })
        .expect("a successful synthetic global edit");
    let trial = atlas_api::TrialAsk::Edits {
        function: function.clone(),
        edit: Box::new(edit.clone()),
    };
    let code = app.trial(app.revision(), &trial).unwrap();
    let edit_trial = atlas_api::EditTrial {
        of: atlas_api::TrialOf::Code {
            function: function.clone(),
        },
        edits: vec![edit],
    };
    let tried = app.try_edits(app.revision(), &edit_trial).unwrap();
    recorded.code_views.trials.push((trial.clone(), Ok(code)));
    recorded.edit_trials.push((edit_trial.clone(), Ok(tried)));
    let fake = Fake::new(recorded);
    for app in [&app as &dyn Atlas, &fake] {
        let at = app.revision();
        assert!(app.trial(at, &trial).is_ok());
        assert!(app.try_edits(at, &edit_trial).is_ok());
        let atlas_api::TrialAsk::Edits { function, edit } = &trial else {
            unreachable!()
        };
        let nested = atlas_api::TrialAsk::Edits {
            function: function.clone(),
            edit: in_alternate(edit).unwrap(),
        };
        refuses(app.trial(at, &nested), "trial's nested edit");
        let outer = atlas_api::TrialAsk::Edits {
            function: in_alternate(function).unwrap(),
            edit: edit.clone(),
        };
        refuses(app.trial(at, &outer), "trial's function");
        let nested = atlas_api::EditTrial {
            of: edit_trial.of.clone(),
            edits: in_alternate(&edit_trial.edits).unwrap(),
        };
        refuses(app.try_edits(at, &nested), "try_edits' nested edit");
        let outer = atlas_api::EditTrial {
            of: in_alternate(&edit_trial.of).unwrap(),
            edits: edit_trial.edits.clone(),
        };
        refuses(app.try_edits(at, &outer), "try_edits' function");
    }
}

#[test]
fn submitted_identity_and_recorded_cache_and_review_refuse_alternate_images() {
    let app = open();
    let base = atlas_api::FunctionId::base(tiny::TINY, atlas_shared::nid(tiny::TINY_PAGE));
    assert!(app.submitted_function(&base).is_ok());
    assert!(matches!(
        app.submitted_function(&in_alternate(&base).unwrap()),
        Err(Refusal::NotFound { .. })
    ));

    let fake = Fake::tiny();
    let c = fake.recording().c[0].clone();
    let base = c.function.clone();
    let fake = fake.with_kept(c, true);
    assert!(fake.kept_c(fake.revision(), &base).is_ok());
    assert!(fake.kept_current(fake.revision(), &base).is_ok());
    let alternate = in_alternate(&base).unwrap();
    refuses(fake.kept_c(fake.revision(), &alternate), "fake kept_c");
    refuses(
        fake.kept_current(fake.revision(), &alternate),
        "fake kept_current",
    );

    let mut fake = Fake::review();
    let started = fake
        .start_job(atlas_api::StartJob {
            against: fake.revision(),
            job: atlas_api::Job::Review {
                pr: "pr/name".into(),
            },
        })
        .unwrap();
    while !started.watch.progress().state.ended() {
        std::thread::yield_now();
    }
    fake.finish_job(started.id).unwrap();
    let functions = fake.review_functions(fake.revision()).unwrap();
    let base = functions
        .iter()
        .find(|f| fake.review_function_detail(fake.revision(), &f.id).is_ok())
        .unwrap();
    refuses(
        fake.review_function_detail(fake.revision(), &in_alternate(&base.id).unwrap()),
        "fake review_function_detail",
    );
}

#[test]
fn recorded_submissions_refuse_images_with_successful_base_controls() {
    let recorded = Fake::tiny().recording().clone();
    let mut controls = 0;
    for (submission, answer) in &recorded.submissions {
        if answer.is_err() {
            continue;
        }
        let mut fake = Fake::new(recorded.clone());
        let mut submission = submission.clone();
        submission.against = fake.revision();
        let mut alternate = submission.clone();
        alternate.function.image = Some(IMAGE.into());
        let answer = fake.submit_function(alternate);
        let Err(atlas_api::SubmitRefusal::Request { why }) = answer else {
            panic!("{answer:?}")
        };
        refuses::<()>(Err(why), "fake submission");
        let mut alternate = submission.clone();
        alternate.batch = in_alternate(&alternate.batch).unwrap();
        let answer = fake.submit_function(alternate);
        let Err(atlas_api::SubmitRefusal::Request { why }) = answer else {
            panic!("{answer:?}")
        };
        refuses::<()>(Err(why), "fake submission's batch");
        fake.submit_function(submission.clone()).unwrap();
        controls += 1;
    }
    assert!(controls > 0);
}
