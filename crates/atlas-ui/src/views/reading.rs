//! The same reading answer a model's submission gate uses, drawn beside the steps.
use crate::atoms::{Button, ButtonKind};
use crate::blocks::reading_list::{ReadingList, ReadingRow};
use atlas_api::{Atlas, Command, Edit, FunctionId, Refusal, Source};
use egui::Ui;

#[derive(Default)]
pub struct ReadingView {
    editing: Option<(String, String)>,
    refused: Option<String>,
}
impl ReadingView {
    pub fn show(&mut self, ui: &mut Ui, atlas: &mut dyn Atlas, function: &FunctionId) {
        let rev = atlas.revision();
        let (answer, at) = crate::cache::answered(rev, || atlas.reading(rev, function));
        let reading = match answer {
            Ok(r) => r,
            Err(Refusal::Loading) => {
                crate::views::quiet(ui, "Reading: loading…");
                return;
            }
            Err(r) => {
                crate::views::quiet(
                    ui,
                    &format!("Reading unavailable: {}", crate::words::refusal(&r)),
                );
                return;
            }
        };
        if at != rev {
            crate::views::quiet(ui, "Reading: updating…");
        }
        let title = atlas_api::words::reading_title(&reading);
        let text: Vec<_> = reading
            .items
            .iter()
            .map(|i| {
                (
                    atlas_api::words::reading_label(i),
                    atlas_api::words::reading_needs(i),
                    atlas_api::words::reading_reason(i),
                )
            })
            .collect();
        let rows: Vec<_> = reading
            .items
            .iter()
            .zip(&text)
            .map(|(i, (label, needs, reason))| ReadingRow {
                key: &i.key,
                label,
                needs: needs.as_deref(),
                reason: reason.as_deref(),
                has_reason: i.left_open.is_some() || i.stale.is_some(),
            })
            .collect();
        if let Some(i) = (ReadingList {
            title: &title,
            rows: &rows,
        })
        .show(ui)
        {
            let item = &reading.items[i];
            self.editing = Some((
                item.key.clone(),
                item.left_open
                    .clone()
                    .or_else(|| item.stale.as_ref().map(|s| s.reason.clone()))
                    .unwrap_or_default(),
            ));
            self.refused = None;
        }
        let mut action = None;
        if let Some((key, text)) = &mut self.editing {
            crate::blocks::TextArea::new(
                egui::Id::new(("reading-reason", function, &*key)),
                "Why this remains open",
                2,
            )
            .show(ui, text);
            ui.horizontal(|ui| {
                if ui
                    .add(Button::new("Keep reason", ButtonKind::Primary).small())
                    .clicked()
                {
                    action = Some((key.clone(), Some(text.clone())));
                }
                if ui
                    .add(Button::new("Remove reason", ButtonKind::Secondary).small())
                    .clicked()
                {
                    action = Some((key.clone(), None));
                }
            });
        }
        if let Some((item, reason)) = action {
            let source = Source::Reading {
                corpus: None,
                image: reading.image,
                at: format!("{:#x}", reading.address),
            };
            match atlas.command(Command {
                against: at,
                edit: Edit::ReadingOpen {
                    function: function.clone(),
                    item,
                    reason,
                    source,
                },
            }) {
                Ok(_) => {
                    self.editing = None;
                    self.refused = None;
                }
                Err(r) => self.refused = Some(crate::words::refusal(&r)),
            }
        }
        if let Some(why) = &self.refused {
            crate::views::quiet(ui, why);
        }
    }
}
