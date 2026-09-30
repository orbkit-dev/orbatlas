//! The evidence view: what the subject selected rests on, as the C marks it. It grows with the
//! function view (ATL-2.3): a field's measurement and its sources beside it.

use egui::{RichText, Ui};

use atlas_api::{Atlas, Said};

use crate::theme::Theme;
use crate::Selection;

pub fn evidence(ui: &mut Ui, t: &Theme, atlas: &dyn Atlas, sel: &Selection) {
    let Some(f) = &sel.function else {
        ui.label(RichText::new("choose a function").color(t.dim));
        return;
    };
    let c = match atlas.function_c(atlas.revision(), f) {
        Ok(c) => c,
        Err(r) => {
            ui.label(RichText::new(r.to_string()).color(t.red));
            return;
        }
    };
    let said_row = |ui: &mut Ui, what: &str, said: &Option<Said>| {
        ui.label(RichText::new(what).color(t.bright));
        match said {
            Some(s) => {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&s.mark).color(t.said(&s.kind)));
                    ui.label(RichText::new(&s.words).color(t.soft));
                });
            }
            None => {
                ui.label(RichText::new("the C marks nothing it rests on").color(t.dim));
            }
        }
    };
    said_row(ui, &c.name, &c.said);
    ui.separator();
    let token = sel
        .token
        .as_ref()
        .filter(|at| at.function == *f)
        .and_then(|at| c.lines.get(at.line)?.tokens.get(at.token));
    match token {
        Some(tok) => said_row(ui, &tok.text, &tok.said),
        None => {
            ui.label(RichText::new("select a token of the C").color(t.dim));
        }
    }
}
