//! ATL-2.9: one source form for any subject, answered from the recordings; and the edits of SEE
//! ALSO and ready. Each check is paired with a control.

use atlas_api::{Atlas, Command, Edit, FormFor, Part, Refusal};
use atlas_fake::{source_subjects, Fake};

/// The kind of subject, as the form names it.
fn family(of: &FormFor) -> &'static str {
    match of {
        FormFor::Part { .. } => "part",
        FormFor::Local { .. } => "local",
        FormFor::Structure { .. } => "structure",
        FormFor::Field { .. } => "field",
        FormFor::Label { .. } => "label",
        FormFor::Global { .. } => "global",
        FormFor::GlobalField { .. } => "global_field",
        FormFor::ConstantValue { .. } => "constant_value",
        FormFor::Binding { .. } => "binding",
        FormFor::OwnValue { .. } => "own_value",
    }
}

/// Every kind of subject answered by the one query, tiny's and the spike's together.
#[test]
fn the_one_query_answers_a_form_of_every_kind_of_subject() {
    let mut answered = std::collections::BTreeSet::new();
    let spike = Fake::load_spike().unwrap_or_else(|e| panic!("{e}"));
    for fake in [Fake::tiny(), spike] {
        let r = fake.recording();
        let mut subjects = source_subjects(r);
        subjects.extend(
            r.function_views
                .source_forms
                .iter()
                .map(|(of, _)| of.clone()),
        );
        for of in subjects {
            let form = fake
                .source_form(fake.revision(), &of)
                .unwrap_or_else(|e| panic!("{}: {e}", of.words()));
            assert_eq!(form.of, of);
            answered.insert(family(&of));
        }
    }
    let every = [
        "part",
        "local",
        "structure",
        "field",
        "label",
        "global",
        "global_field",
        "constant_value",
        "binding",
        "own_value",
    ];
    assert_eq!(answered.into_iter().collect::<Vec<_>>(), {
        let mut e = every.to_vec();
        e.sort();
        e
    });
}

#[test]
fn control_a_subject_not_recorded_has_no_form_and_a_form_taken_away_is_a_gap() {
    let fake = Fake::tiny();
    let r = fake.recording().clone();
    let field = r
        .function_views
        .source_forms
        .iter()
        .find_map(|(of, _)| match of {
            FormFor::Field { layout, .. } => Some(layout.clone()),
            _ => None,
        })
        .expect("tiny records a field's form");
    let other = FormFor::Field {
        layout: field,
        index: 99,
        part: Part::Name,
    };
    assert!(matches!(
        fake.source_form(fake.revision(), &other),
        Err(Refusal::NotFound { .. })
    ));
    let no_form = |f: &Fake| {
        f.gaps()
            .into_iter()
            .filter(|g| g.starts_with("no source form"))
            .collect::<Vec<_>>()
    };
    assert_eq!(no_form(&fake), Vec::<String>::new());
    let mut less = r.clone();
    let (taken, _) = less
        .function_views
        .source_forms
        .iter()
        .find(|(of, _)| matches!(of, FormFor::Binding { .. }))
        .cloned()
        .expect("tiny records a binding's form");
    less.function_views
        .source_forms
        .retain(|(of, _)| *of != taken);
    assert_eq!(
        no_form(&Fake::new(less)),
        vec![format!("no source form of {}", taken.words())]
    );
}

fn edit(fake: &mut Fake, edit: Edit) -> Result<String, Refusal> {
    let against = fake.revision();
    fake.command(Command { against, edit }).map(|a| a.message)
}

#[test]
fn see_also_and_ready_are_edits_by_identity_and_the_other_way_is_not_recorded() {
    let mut fake = Fake::tiny();
    let (function, page) = fake
        .recording()
        .commands
        .iter()
        .find_map(|(e, a)| match (e, a) {
            (
                Edit::SeeAlso {
                    function,
                    page,
                    listed: true,
                },
                Ok(_),
            ) => Some((function.clone(), page.clone())),
            _ => None,
        })
        .expect("tiny records a see also added");
    let added = Edit::SeeAlso {
        function: function.clone(),
        page: page.clone(),
        listed: true,
    };
    assert_eq!(edit(&mut fake, added), Ok("see also added".into()));
    let ready = Edit::Ready {
        function: function.clone(),
        ready: true,
    };
    assert!(edit(&mut fake, ready).is_ok());
    // Control: the other way of each is no recorded answer, and changes nothing.
    let before = fake.revision();
    let removed = Edit::SeeAlso {
        function: function.clone(),
        page,
        listed: false,
    };
    assert!(matches!(
        edit(&mut fake, removed),
        Err(Refusal::NotFound { .. })
    ));
    let unready = Edit::Ready {
        function,
        ready: false,
    };
    assert!(matches!(
        edit(&mut fake, unready),
        Err(Refusal::NotFound { .. })
    ));
    assert_eq!(fake.revision(), before);
}
