//! ATL-55.6: the queue over atlas-fake's recording of tiny, by accessibility label
//! (docs/ui/redesign.md 5.4, boards `Main` and `States`). Its groups come in their order, the
//! conflicts first and only where there are any, one Later for what is in progress and what is not
//! opened yet; each row says what is left of its function as its steps say it; the scope and the
//! search narrow it; the rail counts the person's move. Every check is paired with a control.

mod support;

use atlas_api::{FunctionId, ListQuery};
use atlas_fake::{Fake, Recording};
use atlas_ui::views::functions::{groups, library_choice, set_choice, SEARCH};
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{harness_of, has, shot};

type H = Harness<'static, AtlasUi>;

/// sceTinyTakesPath: the person's move.
fn takes_path() -> FunctionId {
    FunctionId::base("libSceTiny", "MJ0kZzetO8g")
}

/// The queue open over `r`, sceTinyTakesPath worked on.
fn queue(r: Recording) -> H {
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    app.sel.function = Some(takes_path());
    app.show_tab(Tab::Functions);
    let mut h = harness_of(app);
    h.run_steps(3);
    h
}

fn tiny() -> Recording {
    Fake::tiny().recording().clone()
}

/// A widget key is opaque: opening a row keeps its image through to the code resolver.
/// Control: dropping only the image from the same row opens the recorded base function.
#[test]
fn clicking_an_alternate_image_row_reaches_the_resolver_with_its_image() {
    let base = support::function();
    let cases = [Some("alternate.sprx"), Some("other/alternate.sprx"), None]
        .into_iter()
        .flat_map(|image| [false, true].map(|close| (image, close)));
    for (image, close) in cases {
        let mut function = base.clone();
        function.image = image.map(str::to_string);
        let mut recording = tiny();
        for (_, answer) in &mut recording.function_views.lists {
            if let Ok(list) = answer {
                for group in &mut list.groups {
                    group.rows.retain(|r| r.function == base);
                    group.group = "exhausted".into();
                    for row in &mut group.rows {
                        row.function = function.clone();
                    }
                }
                list.groups.retain(|g| !g.rows.is_empty());
            }
        }
        let query = ListQuery::of("libSceTiny");
        let all = recording
            .function_views
            .lists
            .iter()
            .find(|(q, _)| *q == query)
            .expect("the default list")
            .1
            .as_ref()
            .unwrap()
            .clone();
        let row = all
            .groups
            .iter()
            .flat_map(|g| &g.rows)
            .find(|r| r.function == function)
            .expect("the planted row");
        let label = atlas_ui::words::entry(&row.name, &row.function, row.named);
        let search = if close { "PassesSeconx" } else { "" };
        if close {
            // Close matches come from the unfiltered answer, not the empty search result.
            let mut empty = all;
            empty.groups.clear();
            recording.function_views.lists.push((
                ListQuery {
                    search: search.into(),
                    ..query
                },
                Ok(empty),
            ));
        }
        let mut app = AtlasUi::new(Box::new(Fake::new(recording)));
        app.sel.function = Some(takes_path());
        app.functions.search = search.into();
        app.show_tab(Tab::Functions);
        // Navigation uses egui's pointer events and accessibility tree, with no pixels to render.
        let mut h = Harness::builder()
            .with_size(support::SIZE)
            .build_ui_state(|ui, app: &mut AtlasUi| app.ui(ui), app);
        h.run_steps(3);
        assert_eq!(has(&h, atlas_ui::words::CLOSE_MATCHES), close);
        h.get_by_role_and_label(Role::Button, &label).click();
        h.run_steps(3);
        assert_eq!(h.state().sel.function.as_ref(), Some(&function));
        h.state_mut().show_tab(Tab::Code);
        h.run_steps(3);
        let app = h.state();
        let resolved = app.atlas.function_c(
            app.atlas.revision(),
            app.sel.function.as_ref().expect("the clicked function"),
        );
        if image.is_some() {
            assert_eq!(
                resolved.unwrap_err(),
                function.require_base_image().unwrap_err()
            );
            assert!(h
                .query_all_by_label_contains("alternate image not yet supported")
                .next()
                .is_some());
        } else {
            assert_eq!(resolved.expect("base row opens").function, base);
            assert!(h
                .query_all_by_label_contains("alternate image not yet supported")
                .next()
                .is_none());
        }
    }
}

fn top(h: &H, label: &str) -> f32 {
    h.get_by_role_and_label(Role::Button, label).rect().top()
}

fn type_into(h: &mut H, field: &str, text: &str) {
    h.get_by_role_and_label(Role::TextInput, field).click();
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, field)
        .type_text(text);
    h.run_steps(3);
}

/// The list the queue asks now.
fn list(h: &H) -> atlas_api::FunctionList {
    let app = h.state();
    app.atlas
        .function_list(app.atlas.revision(), &app.functions.query("libSceTiny"))
        .expect("the list")
}

/// The groups in their order, no conflicts while there are none; a conflict planted is the first
/// group, its row saying what the check says, and opening it works on that function.
#[test]
fn the_groups_come_in_order_and_conflicts_first_only_when_there_are_any() {
    let mut h = queue(tiny());
    let order = ["Your move", "Later", "Ready", "Not yours"];
    let tops: Vec<f32> = order.iter().map(|g| top(&h, g)).collect();
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "{tops:?}");
    assert!(!has(&h, "Conflicts"), "an empty conflicts group is drawn");
    shot(&mut h, "queue");
    // Control: a conflict planted in the recording is the first group.
    let mut r = tiny();
    let why = "1 argument entered, the code reads 2";
    for (q, answer) in &mut r.function_views.lists {
        let (Ok(l), true) = (answer, q.library == "libSceTiny") else {
            continue;
        };
        let moved = l
            .groups
            .iter_mut()
            .find(|g| g.group == "in_progress")
            .and_then(|g| (!g.rows.is_empty()).then(|| g.rows.remove(0)));
        if let Some(mut row) = moved {
            row.contradiction = true;
            row.conflict = Some(atlas_api::ListConflict {
                code: "fewer-than-the-floor".into(),
                precise: "synthetic diagnostic".into(),
                arguments: Some(atlas_api::ArgumentConflict {
                    class: atlas_api::ArgumentClass::Integer,
                    entered: 1,
                    measured: 2,
                    bound: atlas_api::ArgumentBound::Minimum,
                }),
            });
            if let Some(g) = l.groups.iter_mut().find(|g| g.group == "contradicts") {
                g.rows.push(row);
            }
        }
    }
    let mut h = queue(r);
    assert!(has(&h, "Conflicts"), "the conflict planted is not drawn");
    assert!(top(&h, "Conflicts") < top(&h, "Your move"));
    assert!(has(&h, why), "the row does not say what it conflicts with");
    shot(&mut h, "queue-conflict");
}

/// In progress and not opened yet are one group, Later, holding both; the rail and the tally
/// count the queue's groups. The control: the backend's two groups are both there.
#[test]
fn later_is_one_group_of_what_is_in_progress_and_not_opened_yet() {
    let h = queue(tiny());
    let l = list(&h);
    let count = |id: &str| {
        l.groups
            .iter()
            .filter(|g| g.group == id)
            .map(|g| g.rows.len())
            .sum::<usize>()
    };
    assert!(
        count("in_progress") > 0 && count("untouched") > 0,
        "control"
    );
    let g = groups(&l, None);
    let later: Vec<_> = g.iter().filter(|g| g.title == "Later").collect();
    assert_eq!(later.len(), 1, "more than one Later");
    assert_eq!(later[0].count, count("in_progress") + count("untouched"));
    assert_eq!(
        h.query_all_by_role_and_label(Role::Button, "Later").count(),
        1
    );
    assert!(!has(&h, "later"), "the backend's word drawn as a group");
}

/// Each row says what is left of its function in plain words, as its steps say it; the control:
/// the person's own step, ready, is "your OK", and a function with no name yet is left everything.
#[test]
fn each_row_says_what_is_left_as_its_steps_say_it() {
    let h = queue(tiny());
    let l = list(&h);
    let path = l
        .groups
        .iter()
        .flat_map(|g| &g.rows)
        .find(|r| r.function == takes_path())
        .expect("listed");
    let note = atlas_ui::words::left(&path.left);
    assert!(note.starts_with("left: "), "{note}");
    assert!(note.ends_with("your OK"), "{note}");
    assert!(!note.contains('%'), "{note}");
    assert!(has(&h, &note), "{note:?} is not drawn");
    let steps = h
        .state()
        .atlas
        .steps(h.state().atlas.revision(), &takes_path())
        .expect("its steps");
    let open: Vec<String> = steps
        .steps
        .iter()
        .filter(|s| s.state != atlas_api::StepState::Done)
        .map(|s| atlas_ui::words::left_step(&s.kind, s.position))
        .collect();
    assert_eq!(note, format!("left: {}", open.join(", ")));
    // Control: a function with no name yet.
    assert!(has(&h, "left: a name, then everything"));
    assert!(has(&h, "QvUA3xYh1PI · no name yet"));
}

/// The scope: the set, then the library again; the search by a name and by a NID. The controls:
/// the library lists more than the set; a search keeps out what it does not name.
#[test]
fn the_scope_and_the_search_narrow_the_queue() {
    let mut h = queue(tiny());
    let rows = |h: &H| list(h).groups.iter().map(|g| g.rows.len()).sum::<usize>();
    let all = rows(&h);
    assert!(has(&h, &format!("{all} exported functions of libSceTiny.")));
    h.get_by_role_and_label(Role::Button, &set_choice("tiny"))
        .click();
    h.run_steps(3);
    let set = rows(&h);
    assert!(set > 0 && set < all, "{set} of {all}");
    assert!(has(
        &h,
        &format!("{set} functions of set tiny in 2 libraries.")
    ));
    shot(&mut h, "queue-set");
    h.get_by_role_and_label(Role::Button, &library_choice("libSceTiny"))
        .click();
    h.run_steps(3);
    assert_eq!(rows(&h), all);
    // The search, by a name and by a NID.
    type_into(&mut h, SEARCH, "Takes");
    let found = rows(&h);
    assert!(found > 0 && found < all, "{found}");
    assert!(has(&h, "sceTinyTakesPath"));
    assert!(!has(&h, "QvUA3xYh1PI · no name yet"), "the search kept it");
    type_into(&mut h, SEARCH, "MJ0kZ");
    assert_eq!(rows(&h), 1);
    assert!(has(&h, "sceTinyTakesPath"));
    // Control: the search cleared, every function again.
    h.get_by_role_and_label(Role::TextInput, SEARCH).click();
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.key_press(Key::Backspace);
    h.run_steps(3);
    assert_eq!(rows(&h), all);
    let q = ListQuery::of("libSceTiny");
    assert_eq!(h.state().functions.query("libSceTiny"), q);
}

/// The rail says the scope and how many are the person's move in it; the control: the set's.
#[test]
fn the_rail_counts_the_person_s_move_in_the_scope() {
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.sel.function = Some(takes_path());
    let mut h = harness_of(app);
    h.run_steps(3);
    assert!(has(&h, "libSceTiny · 5 your move"));
    h.state_mut().functions.set = Some("tiny".into());
    h.run_steps(3);
    let n = list(&h)
        .groups
        .iter()
        .filter(|g| g.group == "exhausted")
        .map(|g| g.rows.len())
        .sum::<usize>();
    assert!(has(&h, &format!("set tiny · {n} your move")));
    assert!(!has(&h, "libSceTiny · 5 your move"));
}

/// ATL-65, board Unnamed: a function only sce_symbols names reads its NID in the queue until its
/// name is taken, and the search finds it by the name proposed. The control: a function no list
/// names is not found by it.
#[test]
fn a_function_sce_symbols_names_is_found_by_the_name_proposed() {
    let mut h = queue(tiny());
    type_into(&mut h, SEARCH, "LoneA");
    let rows: Vec<String> = list(&h)
        .groups
        .iter()
        .flat_map(|g| &g.rows)
        .map(|r| r.function.function.clone())
        .collect();
    assert_eq!(rows, ["InSuHaB0TEk"]);
    h.get_by_role_and_label(Role::Button, "Later").click();
    h.run_steps(3);
    assert!(has(&h, "InSuHaB0TEk · no name yet"));
    assert!(!has(&h, "pl1SObUN+Jg · no name yet"), "the search kept it");
}

/// ATL-74: with the set chosen, its functions from both libraries in one queue, each row naming
/// its library, the note counting the libraries and its hover each one's tally; the search over the
/// whole set; a row of the other library opens that library at it, one of this library is only
/// selected. The controls: the library chosen again lists its own alone, no row naming a library;
/// the search cleared lists the whole set again.
#[test]
fn a_set_lists_its_functions_from_every_library_in_one_queue() {
    use atlas_ui::views::functions::note_hover;
    use atlas_ui::words;
    let caller = "libSceTinyCaller";
    let mut h = queue(tiny());
    h.get_by_role_and_label(Role::Button, &set_choice("tiny"))
        .click();
    h.run_steps(3);
    // Later opened: the rows clicked below are in it.
    h.get_by_role_and_label(Role::Button, "Later").click();
    h.run_steps(3);
    let l = list(&h);
    let names: Vec<&str> = l.libraries.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["libSceTiny", caller]);
    let rows: Vec<&atlas_api::ListRow> = l.groups.iter().flat_map(|g| &g.rows).collect();
    assert_eq!(rows.len(), 3, "{rows:?}");
    let counted: usize = l
        .libraries
        .iter()
        .flat_map(|(_, t)| &t.groups)
        .map(|(_, n)| n)
        .sum();
    assert_eq!(counted, rows.len(), "the tallies count the rows listed");
    assert!(has(&h, "3 functions of set tiny in 2 libraries."));
    // Each row names its library before what is left of it.
    for g in groups(&l, None) {
        for r in &g.rows {
            let (of, _) = r.key.split_once('/').expect("a key");
            assert!(r.note.starts_with(&format!("{of} · ")), "{r:?}");
        }
    }
    let other = rows
        .iter()
        .find(|r| r.function.library == caller)
        .map(|r| (*r).clone())
        .expect("a row of the caller");
    assert!(has(
        &h,
        &words::in_library(caller, &words::left(&other.left))
    ));
    let hover = note_hover(&l, Some("tiny"));
    let lines: Vec<&str> = hover.lines().collect();
    assert_eq!(lines.len(), 2, "{hover}");
    assert!(
        lines[1].starts_with(&format!("{caller}: your move ")),
        "{hover}"
    );
    // The search over the whole set, by a NID: the caller's row alone.
    type_into(&mut h, SEARCH, &other.function.function[..5]);
    let found = list(&h);
    let found: Vec<&atlas_api::ListRow> = found.groups.iter().flat_map(|g| &g.rows).collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].function.library, caller);
    assert!(has(&h, &format!("1 function of set tiny in {caller}.")));
    // Control: the search cleared, the whole set again.
    h.get_by_role_and_label(Role::TextInput, SEARCH).click();
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.key_press(Key::Backspace);
    h.run_steps(3);
    assert!(has(&h, "3 functions of set tiny in 2 libraries."));
    // A row of this library is selected, no library opened.
    let here = rows
        .iter()
        .find(|r| r.function.library == "libSceTiny" && r.function != takes_path())
        .expect("another row of libSceTiny");
    h.get_by_role_and_label(
        Role::Button,
        &words::entry(&here.name, &here.function, here.named),
    )
    .click();
    h.run_steps(5);
    assert_eq!(h.state().sel.function.as_ref(), Some(&here.function));
    assert!(h.state().opening.is_none());
    assert_ne!(h.state().status.as_deref(), Some("libSceTiny opened"));
    // A row of the other library opens that library at it, the set kept.
    h.state_mut().queue.turn(true);
    h.run_steps(3);
    h.get_by_role_and_label(
        Role::Button,
        &words::entry(&other.name, &other.function, other.named),
    )
    .click();
    h.run_steps(8);
    assert_eq!(h.state().sel.function.as_ref(), Some(&other.function));
    assert_eq!(h.state().status.as_deref(), Some("libSceTinyCaller opened"));
    assert_eq!(h.state().functions.set.as_deref(), Some("tiny"));
    assert_eq!(list(&h), l, "the set's queue changed with the library");
    // Control: the library chosen, its own functions alone, no row naming a library.
    h.state_mut().queue.turn(true);
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, &library_choice(caller))
        .click();
    h.run_steps(3);
    assert!(h.state().functions.set.is_none());
    let own = h
        .state()
        .atlas
        .function_list(
            h.state().atlas.revision(),
            &h.state().functions.query(caller),
        )
        .expect("the caller's list");
    assert!(own.libraries.is_empty());
    for g in groups(&own, None) {
        for r in &g.rows {
            assert!(!r.note.starts_with(&format!("{caller} · ")), "{r:?}");
        }
    }
}

/// ATL-77: a set's members no library measures are counted in the note and named on its hover.
/// The control: the same set with every member measured says neither.
#[test]
fn a_sets_members_not_measured_are_counted_and_named() {
    use atlas_ui::views::functions::note_hover;
    let missing = [
        "sceTinyMissingOne".to_string(),
        "sceTinyMissingTwo".to_string(),
    ];
    let mut r = tiny();
    for (q, answer) in &mut r.function_views.lists {
        if let (Ok(l), Some("tiny")) = (answer, q.set.as_deref()) {
            l.unmeasured = missing.to_vec();
        }
    }
    let mut h = queue(r);
    h.get_by_role_and_label(Role::Button, &set_choice("tiny"))
        .click();
    h.run_steps(3);
    assert!(
        has(
            &h,
            "3 functions of set tiny in 2 libraries, 2 not measured."
        ),
        "the note does not count them"
    );
    let hover = note_hover(&list(&h), Some("tiny"));
    assert_eq!(
        hover.lines().last(),
        Some("not measured: sceTinyMissingOne, sceTinyMissingTwo"),
        "{hover}"
    );
    // Control: the set as recorded, every member measured.
    let mut h = queue(tiny());
    h.get_by_role_and_label(Role::Button, &set_choice("tiny"))
        .click();
    h.run_steps(3);
    assert!(has(&h, "3 functions of set tiny in 2 libraries."));
    assert!(!note_hover(&list(&h), Some("tiny")).contains("not measured"));
}

/// Facts determine the sentence; removing them selects the fallback and keeps precise detail.
#[test]
fn conflicts_are_worded_from_counts_and_keep_the_exact_diagnostic_on_hover() {
    use atlas_api::{ArgumentBound, ArgumentClass, ArgumentConflict, ListConflict};
    let mut r = tiny();
    let l = r
        .function_views
        .lists
        .iter_mut()
        .find_map(|(q, a)| {
            (q.library == "libSceTiny")
                .then(|| a.as_mut().ok())
                .flatten()
        })
        .expect("tiny list");
    let row = l
        .groups
        .iter_mut()
        .flat_map(|g| &mut g.rows)
        .next()
        .expect("row");
    row.conflict = Some(ListConflict {
        code: "synthetic-code".into(),
        precise: "keep `this` diagnostic exactly: 900, 800".into(),
        arguments: Some(ArgumentConflict {
            class: ArgumentClass::Integer,
            entered: 1,
            measured: 2,
            bound: ArgumentBound::Minimum,
        }),
    });
    let key = format!("{}/{}", row.function.library, row.function.function);
    let rows = groups(l, None);
    let shown = rows
        .iter()
        .flat_map(|g| &g.rows)
        .find(|r| r.key == key)
        .unwrap();
    assert!(shown.note.contains("1 argument entered, the code reads 2"));
    assert!(shown
        .hover
        .as_ref()
        .unwrap()
        .contains("synthetic-code: keep `this` diagnostic exactly: 900, 800"));
    assert!(!shown.note.contains("900"));
    let conflict = l
        .groups
        .iter_mut()
        .flat_map(|g| &mut g.rows)
        .next()
        .unwrap()
        .conflict
        .as_mut()
        .unwrap();
    conflict.arguments = None;
    let fallback = groups(l, None);
    let shown = fallback
        .iter()
        .flat_map(|g| &g.rows)
        .find(|r| r.key == key)
        .unwrap();
    assert!(shown
        .note
        .contains("This entry conflicts with the evidence"));
    assert!(!shown.note.contains("the code reads"));
    assert!(shown
        .hover
        .as_ref()
        .unwrap()
        .contains("keep `this` diagnostic exactly: 900, 800"));
    for (class, word) in [
        (ArgumentClass::Float, "float "),
        (ArgumentClass::Stack, "stack "),
    ] {
        let conflict = ListConflict {
            code: "ignored".into(),
            precise: "ignored".into(),
            arguments: Some(ArgumentConflict {
                class,
                entered: 3,
                measured: 2,
                bound: ArgumentBound::Maximum,
            }),
        };
        assert_eq!(
            atlas_ui::words::queue_conflict(&conflict),
            format!("3 {word}arguments entered, callers pass at most 2")
        );
    }
}

#[test]
fn unavailable_images_are_visible_beside_rows_with_omitted_diagnostic_control() {
    use atlas_ui::views::functions::scope_note;
    let recording = tiny();
    let mut list = recording
        .function_views
        .lists
        .iter()
        .find(|(q, _)| *q == ListQuery::of("libSceTiny"))
        .unwrap()
        .1
        .as_ref()
        .unwrap()
        .clone();
    let original = scope_note(&list, None);
    let rows = list.groups.clone();
    list.unavailable_images.push(atlas_api::UnavailableImage {
        library: "libSceTiny".into(),
        platform: "ps4".into(),
        firmware: "11.00".into(),
        image: "libSceTiny_sys.sprx".into(),
        reason: "synthetic binary not found".into(),
    });
    for set in [None, Some("tiny")] {
        let note = scope_note(&list, set);
        assert!(note.contains("libSceTiny_sys.sprx"));
        assert!(note.contains("synthetic binary not found"));
    }
    assert_eq!(list.groups, rows);
    list.unavailable_images.clear();
    assert_eq!(scope_note(&list, None), original);
    assert!(!original.contains("not found"));
}
