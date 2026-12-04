//! The views, each drawn in a column of its workspace (ATL-55.5, [`crate::workspace`]).

pub mod annotate;
pub mod base_panel;
pub mod code;
pub mod code_diff;
pub mod constants;
pub mod customize;
pub mod error_name;
pub mod evidence;
pub mod family_panel;
pub mod field_of;
pub mod firmware;
pub mod function;
pub mod functions;
pub mod global;
pub mod header;
pub mod jobs;
pub mod layouts;
pub mod manual;
pub mod manual_material;
pub mod module_state;
pub mod own;
pub mod palette;
pub mod platforms;
pub mod project;
pub mod reading;
pub mod review;
pub mod sites;
pub mod split;
pub mod step_model;
pub mod structure_model;
pub mod structures;

/// ATL-55.11, board `States`: what did not load, said where it would have been drawn, with the
/// way on (no dead end); while it is still asked, Loading.
pub fn unread(ui: &mut egui::Ui, r: &atlas_api::Refusal) {
    let t = crate::theme::Tokens::of(ui.ctx());
    if matches!(r, atlas_api::Refusal::Loading) {
        ui.label(
            egui::RichText::new("Loading…")
                .font(t.font(t.text.body))
                .color(t.colour.muted),
        );
        return;
    }
    let why = format!("{} {}", crate::words::NOT_LOADED, crate::words::refusal(r));
    crate::blocks::Refused::new(&why)
        .note(crate::words::NOT_LOADED_NOTE)
        .show(ui);
}
pub mod xref;

/// What stands where nothing is shown yet ("choose a function", "Loading…", "no library"): muted,
/// as the boards set a note (ATL-55.13: no faint text on the boards).
pub fn quiet(ui: &mut egui::Ui, words: &str) {
    let t = crate::theme::Tokens::of(ui.ctx());
    ui.label(
        egui::RichText::new(words)
            .font(t.font(t.text.body))
            .color(t.colour.muted),
    );
}
