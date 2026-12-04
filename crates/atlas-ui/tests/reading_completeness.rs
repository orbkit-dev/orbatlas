//! The reading panel uses the recording of atlas_app::tiny. Each visible rule has a control.
mod support;
use atlas_api::{Atlas, ReadingNeed};
use atlas_fake::Fake;
use atlas_ui::{cache::Cached, views::reading::ReadingView};
use egui::accesskit::Role;
use egui_kittest::{kittest::Queryable, Harness};

fn panel(fake: Fake) -> Harness<'static, (ReadingView, Cached, atlas_api::FunctionId)> {
    let function = fake.recording().readings.first().unwrap().function.clone();
    let mut h = Harness::builder()
        .with_size((600.0, 1800.0))
        .wgpu()
        .build_ui_state(
            |ui, (view, atlas, f): &mut (ReadingView, Cached, atlas_api::FunctionId)| {
                view.show(ui, atlas, f)
            },
            (
                ReadingView::default(),
                Cached::inline(Box::new(fake)),
                function,
            ),
        );
    h.run_steps(3);
    h
}
fn says(h: &Harness<'_, (ReadingView, Cached, atlas_api::FunctionId)>, text: &str) -> bool {
    h.query_all_by_label_contains(text).next().is_some()
}

#[test]
fn reading_items_show_needs_and_explicit_reasons_stay_open() {
    let fake = Fake::tiny();
    let reading = fake
        .recording()
        .readings
        .iter()
        .find(|r| r.open() > 0)
        .unwrap();
    let mut more = fake.recording().clone();
    more.readings.retain(|r| r.function == reading.function);
    let r = more
        .readings
        .iter_mut()
        .find(|r| r.function == reading.function)
        .unwrap();
    r.items.truncate(1);
    r.items[0].needs = vec![
        ReadingNeed::Name,
        ReadingNeed::Prototype,
        ReadingNeed::Description,
        ReadingNeed::Type,
    ];
    r.items[0].left_open = Some("Needs a caller that shows the meaning".into());
    let h = panel(Fake::new(more.clone()));
    assert!(says(&h, "Reading · 1 open"));
    assert!(says(
        &h,
        "Needs a chosen name, a prototype, a description, a type"
    ));
    assert!(says(&h, "Left open: Needs a caller that shows the meaning"));
    for need in [
        ReadingNeed::Name,
        ReadingNeed::Prototype,
        ReadingNeed::Description,
        ReadingNeed::Type,
    ] {
        let mut less = more.clone();
        let i = &mut less
            .readings
            .iter_mut()
            .find(|r| r.function == reading.function)
            .unwrap()
            .items[0];
        i.needs.retain(|n| *n != need);
        let h = panel(Fake::new(less));
        assert!(!says(
            &h,
            &format!(
                "Needs {}",
                [
                    ReadingNeed::Name,
                    ReadingNeed::Prototype,
                    ReadingNeed::Description,
                    ReadingNeed::Type
                ]
                .iter()
                .map(|n| n.words())
                .collect::<Vec<_>>()
                .join(", ")
            )
        ));
    }
    let r = more
        .readings
        .iter_mut()
        .find(|r| r.function == reading.function)
        .unwrap();
    r.items[0].left_open = None;
    let h = panel(Fake::new(more.clone()));
    assert!(!says(&h, "Left open:"));
    assert!(says(&h, "Reading · 1 open"));
    more.readings[0].items[0].needs.clear();
    let h = panel(Fake::new(more));
    assert!(says(&h, "Reading · 0 open"));
    assert!(says(&h, "settled"));
    assert!(!says(&h, "Needs a chosen name"));
}

#[test]
fn keeping_a_reason_uses_the_recorded_edit_and_undo_restores_the_open_item() {
    let fake = Fake::tiny();
    let (edit, _) = fake
        .recording()
        .commands
        .iter()
        .find(|(e, a)| matches!(e, atlas_api::Edit::ReadingOpen { .. }) && a.is_ok())
        .unwrap();
    let atlas_api::Edit::ReadingOpen {
        function,
        item,
        reason,
        ..
    } = edit
    else {
        unreachable!()
    };
    let mut recording = fake.recording().clone();
    recording.readings.retain(|r| r.function == *function);
    // Show one row so the button is unambiguous.
    recording.readings[0].items.retain(|i| i.key == *item);
    for (_, after) in &mut recording.readings_after {
        for r in after {
            if r.function == *function {
                r.items.retain(|i| i.key == *item);
            }
        }
    }
    let mut h = panel(Fake::new(recording));
    h.get_by_label("Leave open with a reason").click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, "Why this remains open")
        .click();
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, "Why this remains open")
        .type_text(reason.as_deref().unwrap());
    h.run_steps(2);
    h.get_by_label("Keep reason").click();
    h.run_steps(3);
    assert!(says(
        &h,
        &format!("Left open: {}", reason.as_deref().unwrap())
    ));
    assert!(says(&h, "Reading · 1 open"));
    let (_, atlas, _) = h.state_mut();
    atlas
        .command(atlas_api::Command {
            against: atlas.revision(),
            edit: atlas_api::Edit::Undo,
        })
        .unwrap();
    h.run_steps(3);
    assert!(!says(&h, "Left open:"));
}
