//! The header view (ATL-17): the library of the function selected, its headers as `atlas-cli
//! generate` would write them from the names as they are now, unsaved edits included; beside them
//! what its `_Static_assert`s say compiled alone for the console, or the generator's refusal.

use egui::{RichText, Ui};

use atlas_api::{Asserts, Atlas, HeaderPreview};

use crate::theme::Theme;
use crate::Selection;

#[derive(Default)]
pub struct HeaderView {
    /// The file picked, by name; else the library's own header.
    pub file: Option<String>,
}

/// What the asserts line says, and whether it is good news.
pub fn asserts_line(a: &Asserts) -> (String, Option<bool>) {
    match a {
        Asserts::Hold { count: 0, by } => (
            format!("✓ it compiles alone ({by}); it makes no _Static_assert"),
            Some(true),
        ),
        Asserts::Hold { count, by } => (
            format!("✓ every _Static_assert holds ({count}), compiled alone by {by}"),
            Some(true),
        ),
        Asserts::Fail { count, by, error } => (
            format!("✗ the header does not compile alone ({count} _Static_assert, {by}): {error}"),
            Some(false),
        ),
        Asserts::NotRun { why } => (format!("not compiled: {why}"), None),
    }
}

impl HeaderView {
    pub fn ui(&mut self, ui: &mut Ui, t: &Theme, atlas: &dyn Atlas, sel: &Selection) {
        let Some(f) = &sel.function else {
            ui.label(RichText::new("no function is selected").color(t.dim));
            return;
        };
        let h = match atlas.header(atlas.revision(), &f.library) {
            Ok(h) => h,
            Err(r) => {
                ui.label(RichText::new(crate::words::refusal(&r)).color(t.dim));
                return;
            }
        };
        self.show(ui, t, &h);
    }

    fn show(&mut self, ui: &mut Ui, t: &Theme, h: &HeaderPreview) {
        ui.label(
            RichText::new(format!(
                "{}: as atlas-cli generate would write it now",
                h.library
            ))
            .color(t.bright),
        );
        let (line, good) = asserts_line(&h.asserts);
        let colour = match good {
            Some(true) => t.green,
            Some(false) => t.red,
            None => t.dim,
        };
        ui.label(RichText::new(line).size(t.small).color(colour));
        if let Some(why) = &h.refused {
            ui.label(RichText::new("the generator refuses:").color(t.red));
            ui.label(RichText::new(why).monospace().size(t.small).color(t.red));
            return;
        }
        if h.files.is_empty() {
            ui.label(RichText::new("no header is written for this library").color(t.dim));
            return;
        }
        let picked = self
            .file
            .clone()
            .filter(|n| h.files.iter().any(|f| f.name == *n))
            .unwrap_or_else(|| h.files[0].name.clone());
        ui.horizontal_wrapped(|ui| {
            for file in &h.files {
                if ui
                    .selectable_label(file.name == picked, &file.name)
                    .clicked()
                {
                    self.file = Some(file.name.clone());
                }
            }
        });
        ui.separator();
        let Some(file) = h.files.iter().find(|f| f.name == picked) else {
            return;
        };
        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(RichText::new(&file.text).monospace().size(t.small))
                        .selectable(true),
                );
            });
    }
}
