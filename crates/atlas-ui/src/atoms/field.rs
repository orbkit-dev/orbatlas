//! Field: a label, an input and, under the input, its refusal in plain words with the fixes as
//! buttons (rule 5: a refusal sits next to its cause). The text being typed lives in egui's memory
//! under the caller's id (5.3 rule 4); the value the field shows when nothing is typed is the view
//! model's, and when that value changes what was typed gives way to it.

use egui::{Id, Response, Ui, WidgetInfo, WidgetType};

use super::{Button, ButtonKind};
use crate::theme::Tokens;

/// The widest a field's input grows to fill its row: a long name and then some.
pub const MOST: f32 = 560.0;

/// Why a value is refused, and what would fix it: the first fix is the one proposed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refusal<'a> {
    pub text: &'a str,
    pub fixes: &'a [&'a str],
}

/// What the person did to a field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldAction {
    /// The text typed changed.
    Edited(String),
    /// Enter, with this text in the field.
    Submitted(String),
    /// The refusal's fix of this index chosen.
    Fix(usize),
}

pub struct FieldOutput {
    /// The input's response.
    pub input: Response,
    pub action: Option<FieldAction>,
}

/// What the field keeps between frames: the text typed, and the value it was typed over.
#[derive(Clone, Debug, Default)]
struct Typed {
    over: String,
    text: String,
}

#[derive(Clone, Debug)]
pub struct Field<'a> {
    id: Id,
    label: &'a str,
    value: &'a str,
    refusal: Option<Refusal<'a>>,
    note: Option<&'a str>,
    width: Option<f32>,
    label_width: Option<f32>,
    current: bool,
    accessible: Option<&'a str>,
}

impl<'a> Field<'a> {
    /// A field keyed by `id` (derived from what it edits: a NID and a storage, a structure's name),
    /// labelled `label`, showing `value` until something else is typed.
    pub fn new(id: Id, label: &'a str, value: &'a str) -> Field<'a> {
        Field {
            id,
            label,
            value,
            refusal: None,
            note: None,
            width: None,
            label_width: None,
            current: false,
            accessible: None,
        }
    }

    /// The name the input is found by, where it says more than its label ("name of the
    /// definition at 0xd59" for a label "name").
    pub fn accessible(mut self, name: Option<&'a str>) -> Field<'a> {
        self.accessible = name;
        self
    }

    pub fn refusal(mut self, refusal: Option<Refusal<'a>>) -> Field<'a> {
        self.refusal = refusal;
        self
    }

    /// A note after the input ("bytes, taken from the variable").
    pub fn note(mut self, note: &'a str) -> Field<'a> {
        self.note = Some(note);
        self
    }

    /// A short input of this width, a number's; the input takes the row otherwise.
    pub fn width(mut self, width: f32) -> Field<'a> {
        self.width = Some(width);
        self
    }

    /// The label's column, where the labels of one form are longer than the tokens' default.
    pub fn label_width(mut self, width: f32) -> Field<'a> {
        self.label_width = Some(width);
        self
    }

    /// The field the panel is about, drawn as the boards draw it: in teal, as if focused.
    pub fn current(mut self, current: bool) -> Field<'a> {
        self.current = current;
        self
    }

    /// What was typed into the field `id` dropped: it shows its value again.
    pub fn forget(ctx: &egui::Context, id: Id) {
        ctx.data_mut(|d| d.remove::<Typed>(id));
    }

    pub fn show(self, ui: &mut Ui) -> FieldOutput {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let input_id = self.id.with("input");
        let mut typed = ui
            .ctx()
            .data_mut(|d| d.get_temp::<Typed>(self.id))
            .filter(|typed| typed.over == self.value)
            .unwrap_or_else(|| Typed {
                over: self.value.to_string(),
                text: self.value.to_string(),
            });
        let focused = ui.ctx().memory(|m| m.has_focus(input_id));
        let border = if self.refusal.is_some() {
            c.red
        } else if focused || self.current {
            c.teal
        } else {
            c.line
        };
        let label_width = self.label_width.unwrap_or(t.space.label);
        let mut action = None;
        let input = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = t.space.gap;
                // As tall as the input, so the label sits on its middle: a row is laid out in
                // one pass, and a shorter label would stay where the row began.
                let row = ui.ctx().fonts_mut(|f| f.row_height(&t.font(t.text.body)));
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(label_width, row + 2.0 * t.space.input.y + 2.0),
                    egui::Sense::hover(),
                );
                let label = egui::WidgetText::from(self.label).into_galley(
                    ui,
                    Some(egui::TextWrapMode::Extend),
                    f32::INFINITY,
                    t.font(t.text.body),
                );
                let at = egui::Align2::LEFT_CENTER.align_size_within_rect(label.size(), rect);
                ui.painter().galley(at.min, label, c.muted);
                let frame = egui::Frame::new()
                    .fill(c.sunken)
                    .stroke(egui::Stroke::new(1.0, border))
                    .corner_radius(f32::from(t.radius.control))
                    .inner_margin(egui::Margin::symmetric(
                        t.space.input.x as i8,
                        t.space.input.y as i8,
                    ));
                let width = match self.width {
                    Some(w) => w - 2.0 * t.space.input.x,
                    None => {
                        let note = if self.note.is_some() { 160.0 } else { 0.0 };
                        // The row's width, up to a long name's (a window made wide does not
                        // stretch a name's box across it).
                        (ui.available_width() - note - 2.0 * t.space.input.x - 2.0)
                            .clamp(40.0, MOST)
                    }
                };
                let out = egui::TextEdit::singleline(&mut typed.text)
                    .id(input_id)
                    .font(t.font(t.text.body))
                    .text_color(c.bright)
                    .frame(frame)
                    .desired_width(width)
                    .show(ui);
                let r = out.response.response;
                if r.changed() {
                    action = Some(FieldAction::Edited(typed.text.clone()));
                }
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    action = Some(FieldAction::Submitted(typed.text.clone()));
                }
                // The note wraps in what the input leaves of the row (owner, 2026-10-16: a note
                // laid out whole pushed the floating panel's body out of its window).
                if let Some(note) = self.note {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(note)
                                .font(t.font(t.text.small))
                                .color(c.soft),
                        )
                        .wrap(),
                    );
                }
                let label = self.accessible.unwrap_or(self.label).to_string();
                let value = typed.text.clone();
                r.widget_info(|| {
                    let mut info = WidgetInfo::labeled(WidgetType::TextEdit, true, &label);
                    info.current_text_value = Some(value.clone());
                    info
                });
                r
            })
            .inner;
        if let Some(refusal) = self.refusal {
            ui.horizontal(|ui| {
                ui.add_space(label_width + t.space.gap);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(t.space.small, t.space.small);
                    ui.label(
                        egui::RichText::new(refusal.text)
                            .font(t.font(t.text.small))
                            .color(c.red_soft),
                    );
                    if !refusal.fixes.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = t.space.small;
                            for (i, fix) in refusal.fixes.iter().enumerate() {
                                let kind = if i == 0 {
                                    ButtonKind::Proposal
                                } else {
                                    ButtonKind::Secondary
                                };
                                if ui.add(Button::new(fix, kind).small()).clicked() {
                                    action = Some(FieldAction::Fix(i));
                                }
                            }
                        });
                    }
                });
            });
        }
        ui.ctx().data_mut(|d| d.insert_temp(self.id, typed));
        FieldOutput { input, action }
    }
}
