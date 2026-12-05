//! Reading items beside the steps. Plain data in; the row acted on out.
use crate::atoms::{Button, ButtonKind};
use crate::theme::Tokens;
use egui::{RichText, Ui};

pub struct ReadingRow<'a> {
    pub key: &'a str,
    pub label: &'a str,
    pub needs: Option<&'a str>,
    pub reason: Option<&'a str>,
    pub has_reason: bool,
}

pub struct ReadingList<'a> {
    pub title: &'a str,
    pub rows: &'a [ReadingRow<'a>],
}
impl ReadingList<'_> {
    pub fn show(self, ui: &mut Ui) -> Option<usize> {
        let t = Tokens::of(ui.ctx());
        let mut clicked = None;
        ui.label(
            RichText::new(self.title)
                .font(t.bold_in(ui.ctx(), t.text.body))
                .color(t.colour.bright),
        );
        ui.add(crate::atoms::Badge::new(crate::theme::Destination::Reading));
        for (i, row) in self.rows.iter().enumerate() {
            ui.push_id(("reading-item", row.key), |ui| {
                ui.label(
                    RichText::new(row.label)
                        .font(t.font(t.text.body))
                        .color(t.colour.fg),
                );
                if let Some(needs) = row.needs {
                    ui.label(
                        RichText::new(needs)
                            .font(t.font(t.text.small))
                            .color(t.colour.muted),
                    );
                    if let Some(reason) = row.reason {
                        ui.label(
                            RichText::new(reason)
                                .font(t.font(t.text.small))
                                .color(t.colour.muted),
                        );
                    }
                }
                if row.needs.is_some() || row.has_reason {
                    let label = if row.has_reason {
                        "Edit reason"
                    } else {
                        "Leave open with a reason"
                    };
                    if ui
                        .add(Button::new(label, ButtonKind::Secondary).small())
                        .clicked()
                    {
                        clicked = Some(i);
                    }
                }
            });
        }
        clicked
    }
}
