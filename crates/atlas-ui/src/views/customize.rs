//! Customize variable: a local's name, type and array count, with its source, in a Dialog.

use egui::{Id, RichText, Ui};

use atlas_api::{Atlas, Command, CustomizeForm, CustomizeLocal, Edit, Refusal, Revision};

use crate::components::dialog;
use crate::theme::Theme;

pub struct Customize {
    pub form: CustomizeForm,
    /// The revision the form was read at: the command is made against it.
    pub against: Revision,
    pub name: String,
    pub ty: String,
    pub array: bool,
    pub count: String,
    pub changing_source: bool,
    pub refusal: Option<Refusal>,
}

/// What the dialog asks of the view once it is drawn.
pub enum Outcome {
    Open,
    Close,
    Applied(String),
}

impl Customize {
    pub fn new(form: CustomizeForm, against: Revision) -> Customize {
        Customize {
            against,
            name: form.name.clone(),
            ty: form.ty.clone(),
            array: form.array.is_some(),
            count: form.array.map(|n| n.to_string()).unwrap_or_default(),
            changing_source: false,
            refusal: None,
            form,
        }
    }

    pub fn ui(&mut self, ctx: &egui::Context, t: &Theme, atlas: &mut dyn Atlas) -> Outcome {
        let about = format!("{} · annotations/, this image only", self.form.name);
        let r = dialog(
            ctx,
            t,
            Id::new("customize-variable"),
            "Customize variable",
            &about,
            520.0,
            |ui| {
                self.fields(ui, t);
                let mut out = Outcome::Open;
                ui.horizontal(|ui| {
                    let apply = egui::Button::new(RichText::new("Apply").color(t.bg).strong())
                        .fill(t.green);
                    if ui.add(apply).clicked() {
                        out = self.apply(atlas);
                    }
                    if ui.button("Cancel").clicked() {
                        out = Outcome::Close;
                    }
                });
                out
            },
        );
        if r.should_close {
            Outcome::Close
        } else {
            r.inner
        }
    }

    fn refused(&self, ui: &mut Ui, t: &Theme, field: Option<&str>) {
        if let Some(Refusal::Refused { field: f, why }) = &self.refusal {
            if f.as_deref() == field {
                ui.label(RichText::new(why).size(t.small).color(t.red));
            }
        } else if let (Some(r), None) = (&self.refusal, field) {
            ui.label(RichText::new(r.to_string()).size(t.small).color(t.red));
        }
    }

    fn fields(&mut self, ui: &mut Ui, t: &Theme) {
        egui::Grid::new("customize-fields")
            .num_columns(2)
            .spacing([10.0, 8.0])
            .min_col_width(80.0)
            .show(ui, |ui| {
                ui.label(RichText::new("storage").color(t.muted));
                ui.horizontal(|ui| {
                    ui.label(RichText::new(self.form.local.storage.words()).color(t.soft));
                    ui.label(
                        RichText::new("(measured by decomp; not edited)")
                            .size(t.small)
                            .color(t.dim),
                    );
                });
                ui.end_row();

                ui.label(RichText::new("name").color(t.muted));
                ui.vertical(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.name)
                            .desired_width(f32::INFINITY)
                            .id_salt("customize-name"),
                    )
                    .widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "name")
                    });
                    self.refused(ui, t, Some("name"));
                });
                ui.end_row();

                ui.label(RichText::new("type").color(t.muted));
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("customize-type")
                            .selected_text(&self.ty)
                            .width(220.0)
                            .show_ui(ui, |ui| {
                                let mut types = vec![self.form.ty.clone()];
                                types.extend(
                                    self.form.types.iter().filter(|x| **x != self.form.ty).cloned(),
                                );
                                for ty in types {
                                    ui.selectable_value(&mut self.ty, ty.clone(), ty);
                                }
                            });
                        ui.checkbox(&mut self.array, "array of");
                        ui.add_enabled(
                            self.array,
                            egui::TextEdit::singleline(&mut self.count)
                                .desired_width(56.0)
                                .id_salt("customize-count"),
                        );
                    });
                    self.refused(ui, t, Some("type"));
                    self.refused(ui, t, Some("array"));
                });
                ui.end_row();

                ui.label(RichText::new("source").color(t.muted));
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&self.form.source.label).color(t.soft));
                        if ui.link("change").clicked() {
                            self.changing_source = !self.changing_source;
                        }
                    });
                    if self.changing_source {
                        ui.label(
                            RichText::new(
                                "the source form (reuse · FreeBSD · code I read · …) is not in the spike",
                            )
                            .size(t.small)
                            .color(t.dim),
                        );
                    }
                });
                ui.end_row();
            });
        if !self.form.uses.is_empty() {
            let lines: Vec<String> = self.form.uses.iter().map(|l| (l + 1).to_string()).collect();
            egui::Frame::new()
                .fill(t.bg)
                .inner_margin(egui::Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("used on lines {}", lines.join(", ")))
                                .size(t.small)
                                .color(t.muted),
                        )
                        .wrap(),
                    );
                });
        }
        self.refused(ui, t, None);
    }

    fn apply(&mut self, atlas: &mut dyn Atlas) -> Outcome {
        let array = if self.array {
            match self.count.trim().parse() {
                Ok(n) => Some(n),
                Err(_) => {
                    self.refusal = Some(Refusal::Refused {
                        field: Some("array".into()),
                        why: format!("{:?} is not a count", self.count),
                    });
                    return Outcome::Open;
                }
            }
        } else {
            None
        };
        let command = Command {
            against: self.against,
            edit: Edit::Local(CustomizeLocal {
                local: self.form.local.clone(),
                name: self.name.trim().to_string(),
                ty: self.ty.clone(),
                array,
                source: self.form.source.pick.clone(),
            }),
        };
        match atlas.command(command) {
            Ok(applied) => Outcome::Applied(applied.message),
            Err(Refusal::Stale { now }) => {
                // The project changed since the form was read: read it again, keep what was typed.
                if let Ok(form) = atlas.customize_form(now, &self.form.local) {
                    self.form = form;
                }
                self.against = now;
                self.refusal = Some(Refusal::Stale { now });
                Outcome::Open
            }
            Err(r) => {
                self.refusal = Some(r);
                Outcome::Open
            }
        }
    }
}
