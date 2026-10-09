//! ATL-56.1: the result panel says its library is not written now, and why, where the check at
//! this revision refuses it (the redesign's rule 2). The control: with no refusal it says nothing
//! of it.

use atlas_ui::atoms::Mark;
use atlas_ui::blocks::{ResultPanel, Status};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;

fn panel(why: Option<&'static str>) -> Harness<'static> {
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
