//! The queue's search field keeps room to type in a narrow column (owner, 2026-10-12: with the view
//! and platform filters inside it, a 232-point column left the text 40 points and no visible
//! field). Where the text keeps SEARCH_ROOM beside the filters they sit at its right; with less,
//! they go under it, inside the field. The control: in a wide column the filters stay on the
//! text's line.

use atlas_ui::blocks::queue::{QueueGroup, SEARCH_HINT, SEARCH_ROOM};
use atlas_ui::blocks::Queue;
use atlas_ui::gallery::prepare;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;

const SEARCH: &str = "Find a function or NID";

fn drawn(width: f32) -> (egui::Rect, egui::Rect) {
    let views = vec!["all".to_string(), "named".to_string()];
    let platforms = vec!["every platform".to_string(), "PS4 only".to_string()];
    let groups: Vec<QueueGroup> = Vec::new();
    let mut fresh = true;
    let mut h = Harness::builder()
        .with_size((width + 40.0, 400.0))
        .build_ui(move |ui| {
            if std::mem::take(&mut fresh) {
                prepare(ui.ctx());
                return;
            }
            ui.allocate_ui(egui::vec2(width, 400.0), |ui| {
                ui.set_width(width);
                Queue::new("search", &groups)
                    .search(SEARCH, "")
                    .views("view", &views, 0)
                    .platforms("platform", &platforms, 0)
                    .show(ui);
            });
        });
    h.run_steps(3);
    let text = h
        .query_all_by_label(SEARCH)
        .find(|n| n.accesskit_node().role() == egui::accesskit::Role::TextInput)
        .expect("the search field")
        .rect();
    let filter = h.get_by_label("platform").rect();
    (text, filter)
}

#[test]
fn a_narrow_column_puts_the_filters_under_the_text_and_keeps_room_to_type() {
    let (text, filter) = drawn(232.0);
    assert!(
        text.width() >= SEARCH_ROOM,
        "the text is {} wide, less than {SEARCH_ROOM}",
        text.width()
    );
    assert!(
        filter.top() >= text.bottom(),
        "{filter:?} is not under {text:?}"
    );
    assert!(!SEARCH_HINT.is_empty());
}

#[test]
fn control_a_wide_column_keeps_the_filters_on_the_texts_line() {
    let (text, filter) = drawn(600.0);
    assert!(filter.top() < text.bottom(), "{filter:?} is under {text:?}");
    assert!(
        filter.left() >= text.right(),
        "{filter:?} is not right of {text:?}"
    );
}
