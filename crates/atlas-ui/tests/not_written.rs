//! ATL-56.1: the result panel says its library is not written now, and why, where the check at
//! this revision refuses it (the redesign's rule 2). The control: with no refusal it says nothing
//! of it. While a change is tried, a line under the status says it is checked when applied (owner,
//! 2026-10-09); the control: with nothing tried, no such line.

use atlas_ui::atoms::Mark;
use atlas_ui::blocks::{ResultPanel, Status};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;

fn panel(why: Option<&'static str>) -> Harness<'static> {
    panel_of(why, false)
}

fn panel_of(why: Option<&'static str>, tried: bool) -> Harness<'static> {
    // The fonts are the context's from the frame after they are set: the first frame sets them.
    let mut fresh = true;
    let mut h = Harness::builder()
        .with_size((560.0, 300.0))
        .build_ui(move |ui| {
            if std::mem::take(&mut fresh) {
                atlas_ui::gallery::prepare(ui.ctx());
                return;
            }
            let lines = [(Mark::Plain, "int32_t sceTinyTakesPath(const char *path);")];
            ResultPanel::new(
                "libSceTiny.h, exactly what orbsdk gets",
                &lines,
                Status::Matches,
            )
            .not_written(why)
            .when_applied(tried)
            .show(ui);
        });
    h.run_steps(2);
    h
}

#[test]
fn a_library_not_written_now_is_said_under_the_status() {
    let refused = panel(Some("names/libSceTiny.yaml contradicts the measurement"));
    let said = refused
        .query_by_label_contains("Not written now: names/libSceTiny.yaml contradicts")
        .is_some();
    assert!(said, "the refusal is not said");
    let clean = panel(None);
    assert!(
        clean.query_by_label_contains("Not written now").is_none(),
        "control: no refusal, nothing said"
    );
    assert!(clean
        .query_by_label_contains("Matches everything you entered")
        .is_some());
}

#[test]
fn a_change_tried_says_under_the_status_that_it_is_checked_when_applied() {
    use atlas_ui::blocks::result_panel::WHEN_APPLIED;
    let tried = panel_of(None, true);
    let line = tried
        .query_by_label(WHEN_APPLIED)
        .expect("the line is not drawn")
        .rect();
    let status = tried
        .query_by_label_contains("Matches everything you entered")
        .expect("the status")
        .rect();
    assert!(
        line.top() >= status.bottom(),
        "the line is not under the status"
    );
    assert!(
        panel_of(None, false).query_by_label(WHEN_APPLIED).is_none(),
        "control: nothing tried, nothing said"
    );
}

/// Where the library is not written now only for a step not done, the panel says that in plain
/// words in the refusal's place, with a link to the step, and reports the link clicked. The
/// control: with the same refusal and no such work, it says "Not written now", and no link.
#[test]
fn a_function_not_finished_is_said_with_a_link_to_its_step() {
    use std::cell::Cell;
    use std::rc::Rc;
    let words = "sceTinyTakesPath is not finished: its return type is the next step.";
    let link = "Go to its return type";
    let build = |unfinished: bool| {
        let clicked = Rc::new(Cell::new(false));
        let seen = clicked.clone();
        let mut fresh = true;
        let mut h = Harness::builder()
            .with_size((560.0, 300.0))
            .build_ui(move |ui| {
                if std::mem::take(&mut fresh) {
                    atlas_ui::gallery::prepare(ui.ctx());
                    return;
                }
                let lines = [(Mark::Plain, "int32_t sceTinyTakesPath(const char *path);")];
                let shown = ResultPanel::new("libSceTiny.h", &lines, Status::Matches)
                    .not_written(Some("names/libSceTiny.yaml conflicts with the measurement"))
                    .unfinished(unfinished.then_some((words, link)))
                    .show_all(ui);
                if shown.step {
                    seen.set(true);
                }
            });
        h.run_steps(2);
        (h, clicked)
    };
    let (h, clicked) = build(true);
    assert!(h.query_by_label_contains(words).is_some(), "not said");
    assert!(
        h.query_by_label_contains("Not written now").is_none(),
        "said as a refusal"
    );
    h.query_by_label(link).expect("no link").click();
    let mut h = h;
    h.run_steps(2);
    assert!(clicked.get(), "the link's click is not reported");
    let (h, clicked) = build(false);
    assert!(h.query_by_label_contains("Not written now").is_some());
    assert!(h.query_by_label(link).is_none(), "control: a link");
    assert!(!clicked.get());
}
