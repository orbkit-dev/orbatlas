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
