//! Reading items beside the steps. Plain data in; the row acted on out.
use crate::atoms::{Button, ButtonKind};
use crate::theme::Tokens;
use egui::{RichText, Ui};

pub struct ReadingRow<'a> {
    pub key: &'a str,
    pub label: &'a str,
    pub needs: &'a str,
    pub reason: Option<&'a str>,
}

pub struct ReadingList<'a> {
    pub open: usize,
    pub rows: &'a [ReadingRow<'a>],
}
impl ReadingList<'_> {
    pub fn show(self, ui: &mut Ui) -> Option<usize> {
        let t = Tokens::of(ui.ctx());
        let mut clicked = None;
        ui.label(
            RichText::new(format!("Reading · {} open", self.open))
                .font(t.bold_in(ui.ctx(), t.text.body))
                .color(t.colour.bright),
        );
        ui.add(crate::atoms::Badge::new(crate::theme::Destination::Reading));
        for (i, row) in self.rows.iter().enumerate() {
            ui.push_id(("reading-item", row.key), |ui| {
                ui.label(
                    RichText::new(format!(
                        "{} · {}",
                        row.label,
                        if row.needs.is_empty() {
                            "settled"
                        } else {
                            "open"
                        }
                    ))
                    .font(t.font(t.text.body))
                    .color(t.colour.fg),
                );
                if !row.needs.is_empty() {
                    ui.label(
                        RichText::new(format!("Needs {}", row.needs))
                            .font(t.font(t.text.small))
                            .color(t.colour.muted),
                    );
                    if let Some(reason) = row.reason {
                        ui.label(
                            RichText::new(format!("Left open: {reason}"))
                                .font(t.font(t.text.small))
                                .color(t.colour.muted),
                        );
                    }
                }
                if !row.needs.is_empty() || row.reason.is_some() {
                    let label = if row.reason.is_some() {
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
