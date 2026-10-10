//! StepList (boards `Main`, `StepVariants`): every step of the item, each with where it stands,
//! what it holds and who says so; a click jumps to it. A skipped step stays visible and says how to
//! go back to it. It takes plain data and returns the row chosen.

use egui::{RichText, Sense, Ui, WidgetInfo, WidgetType};

use super::super::atoms::Tag;
use crate::theme::{SourceKind, Tokens};

/// The label the list is found by.
pub const LABEL: &str = "All steps";

/// The label a row is found by: `step <label>`, in lower case (`step argument 1`).
pub fn row_label(label: &str) -> String {
    format!("step {}", label.to_lowercase())
}

/// Where a step stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RowState {
    Done,
    /// The step the card asks now.
    Now,
    /// Still to do, later.
    Todo,
    /// Skipped by the person for now.
    Skipped,
    /// Waiting on a measurement that can still arrive.
    Waiting,
    /// Written with no source behind it: a save refuses it.
    Unsourced,
}

impl RowState {
    /// The mark the row starts with.
    pub fn glyph(self) -> &'static str {
        match self {
            RowState::Done => "✓",
            RowState::Now => "▸",
            RowState::Todo => "○",
            RowState::Skipped => "↷",
            RowState::Waiting => "◐",
            RowState::Unsourced => "×",
        }
    }
}

/// One step: its label, what it holds (or "now", "not yet"), where it stands, who says so.
#[derive(Clone, Copy, Debug)]
pub struct StepRow<'a> {
    pub label: &'a str,
    pub value: &'a str,
    pub state: RowState,
    pub kind: Option<SourceKind>,
}

#[derive(Clone, Debug)]
pub struct StepList<'a> {
    rows: &'a [StepRow<'a>],
    title: &'a str,
    count: Option<&'a str>,
}

impl<'a> StepList<'a> {
    pub fn new(rows: &'a [StepRow<'a>]) -> StepList<'a> {
        StepList {
            rows,
            title: LABEL,
            count: None,
        }
    }

    /// Another title than "All steps" (board `ModuleState`: "What the tool noticed"); the list is
    /// found by it.
    pub fn title(mut self, title: &'a str) -> StepList<'a> {
        self.title = title;
        self
    }

    /// What the head says of the rows, in place of how many are left ("2 open").
    pub fn count(mut self, count: &'a str) -> StepList<'a> {
        self.count = Some(count);
        self
    }

    /// How many are left: neither done nor skipped.
    pub fn left(rows: &[StepRow<'_>]) -> usize {
        rows.iter().filter(|r| r.state != RowState::Done).count()
    }

    /// Drawn the width of `ui`; the row clicked, by its index.
    pub fn show(self, ui: &mut Ui) -> Option<usize> {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let mut clicked = None;
        let r = egui::Frame::new()
            .fill(c.raised)
            .stroke(egui::Stroke::new(1.0, c.line))
            .corner_radius(f32::from(t.radius.card))
            .inner_margin(egui::Margin::symmetric(0, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 0.0;
                let left = StepList::left(self.rows);
                ui.horizontal(|ui| {
                    ui.add_space(t.space.card);
                    ui.label(
                        RichText::new(self.title)
                            .font(t.bold_in(ui.ctx(), t.text.body))
                            .color(c.bright),
                    );
                    let words = match (self.count, left) {
                        (Some(c), _) => c.to_string(),
                        (None, 0) => "nothing left".to_string(),
                        (None, n) => format!("{n} left"),
                    };
                    ui.label(
                        RichText::new(words)
                            .font(t.font(t.text.small))
                            .color(c.muted),
                    );
                });
                ui.add_space(t.space.small);
                for (k, row) in self.rows.iter().enumerate() {
                    if self::row(ui, &t, row) {
                        clicked = Some(k);
                    }
                }
            })
            .response;
        let title = self.title;
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, title));
        clicked
    }
}

/// One row; whether it was clicked.
fn row(ui: &mut Ui, t: &Tokens, row: &StepRow<'_>) -> bool {
    let c = &t.colour;
    let (glyph, label_colour, value_colour) = match row.state {
        RowState::Done => (c.green, c.fg, c.fg),
        RowState::Now => (c.teal, c.bright, c.teal),
        RowState::Todo => (c.muted, c.fg, c.muted),
        RowState::Skipped => (c.amber, c.fg, c.amber),
        RowState::Waiting => (c.amber, c.fg, c.muted),
        RowState::Unsourced => (c.red, c.fg, c.red_soft),
    };
    let height = 26.0;
    let width = ui.available_width();
    let (rect, r) = ui.allocate_exact_size(egui::vec2(width, height), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if row.state == RowState::Now {
            p.rect_filled(rect, 0.0, c.teal_fill);
        } else if r.hovered() {
            p.rect_filled(rect, 0.0, c.raised);
        }
        let mid = rect.center().y;
        let at = |x: f32| egui::pos2(rect.min.x + x, mid);
        let font = t.font(t.text.body);
        p.text(
            at(t.space.card),
            egui::Align2::LEFT_CENTER,
            row.state.glyph(),
            font.clone(),
            glyph,
        );
        p.text(
            at(t.space.card + 22.0),
            egui::Align2::LEFT_CENTER,
            row.label,
            font.clone(),
            label_colour,
        );
        // The value from a third of the way in, the kind at the right edge.
        let right = rect.max.x - t.space.card;
        let kind_width = if row.kind.is_some() { 76.0 } else { 0.0 };
        let value_x = rect.min.x + (width * 0.38).max(150.0);
        let room = (right - kind_width - value_x - t.space.gap).max(0.0);
        let value = egui::WidgetText::from(RichText::new(row.value).font(font).color(value_colour))
            .into_galley(
                ui,
                Some(egui::TextWrapMode::Truncate),
                room,
                t.font(t.text.body),
            );
        p.galley(
            egui::pos2(value_x, mid - value.size().y / 2.0),
            value,
            value_colour,
        );
        if let Some(k) = row.kind {
            let tag = egui::Rect::from_min_max(
                egui::pos2(right - kind_width, rect.min.y),
                egui::pos2(right, rect.max.y),
            );
            ui.put(tag, Tag::source(k));
        }
    }
    let words = row_label(row.label);
    let value = match row.kind {
        Some(k) => format!("{} · {} · {}", row.state.glyph(), row.value, k.words()),
        None => format!("{} · {}", row.state.glyph(), row.value),
    };
    r.widget_info(|| {
        let mut info = WidgetInfo::labeled(WidgetType::Button, true, &words);
        info.current_text_value = Some(value.clone());
        info
    });
    r.clicked()
}
