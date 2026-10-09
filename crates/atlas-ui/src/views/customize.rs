//! Customize variable (canvas LineMenu): a local's storage (decomp's, not edited), its name, its
//! type from the list or a new structure of the image, an array of N, decomp's C after the
//! pending name and type tried, and the source as one line, "change" opening the one source
//! form in the dialog. Apply writes the name, the type and the source in one command.

use egui::{Id, RichText, Ui};

use atlas_api::{
    Atlas, CodeLine, Command, CustomizeForm, CustomizeLocal, Edit, FormFor, Part, Refusal,
    Revision, Source, TrialAsk,
};

use crate::components::{panel, source_kind, SourceFormState};
use crate::theme::Theme;
use crate::LineAt;

/// The type list's entry that makes a new structure of the image.
pub const NEW_STRUCTURE: &str = "a new structure…";

pub struct Customize {
    pub form: CustomizeForm,
    /// The revision the form was read at: the command is made against it.
    pub against: Revision,
    pub name: String,
    pub ty: String,
    pub array: bool,
    pub count: String,
    /// The one source form, open in the dialog after "change".
    pub source_form: Option<SourceFormState>,
    /// A new structure of the image being made: its name and size.
    pub structure: Option<(String, String)>,
    pub refusal: Option<Refusal>,
    trial: Option<(Revision, TrialAsk, Result<Vec<CodeLine>, Refusal>)>,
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
            source_form: None,
            structure: None,
            refusal: None,
            trial: None,
            form,
        }
    }

    /// The type as typed now, as the C declares it.
    fn declared(&self) -> String {
        if self.array {
            format!("{} [{}]", self.ty.trim(), self.count.trim())
        } else {
            self.ty.trim().to_string()
        }
    }

    fn form_declared(&self) -> String {
        match self.form.array {
            Some(n) => format!("{} [{n}]", self.form.ty),
            None => self.form.ty.clone(),
        }
    }

    /// The source the dialog writes: the source form's pick where it is open, else the line.
    fn source(&self) -> Result<Source, Refusal> {
        match &self.source_form {
            Some(f) => f.source().map(|(s, _)| s).map_err(|r| Refusal::Refused {
                field: Some("source".into()),
                why: r.message,
            }),
            None => Ok(self.form.source.pick.clone()),
        }
    }

    pub fn ui(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        atlas: &mut dyn Atlas,
        line: Option<&LineAt>,
    ) -> Outcome {
        let about = format!("{} · for reading only", self.form.name);
        let r = panel(
            ui,
            t,
            Id::new("customize-variable"),
            "Rename or retype",
            &about,
            |ui| {
                egui::ScrollArea::vertical()
                    .max_height(ui.ctx().content_rect().height() * 0.6)
                    .show(ui, |ui| self.fields(ui, t, atlas, line));
                let mut out = Outcome::Open;
                ui.horizontal_wrapped(|ui| {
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
        let _ = t;
        let why = match &self.refusal {
            Some(Refusal::Refused { field: f, why }) if f.as_deref() == field => why.clone(),
            Some(Refusal::Refused { .. }) => return,
            Some(r) if field.is_none() => crate::words::refusal(r),
            _ => return,
        };
        crate::blocks::Refused::new(&crate::words::plain(&why))
            .precise(&crate::words::precise(&why))
            .note(crate::words::NOTHING_CHANGED)
            .show(ui);
    }

    fn fields(&mut self, ui: &mut Ui, t: &Theme, atlas: &mut dyn Atlas, line: Option<&LineAt>) {
        // ATL-55.5: held to the panel's width, so a row wraps there.
        let room = (ui.available_width() - 90.0).max(160.0);
        egui::Grid::new("customize-fields")
            .num_columns(2)
            .spacing([10.0, 8.0])
            .min_col_width(80.0)
            .max_col_width(room)
            .show(ui, |ui| {
                ui.label(RichText::new("storage").color(t.muted));
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(self.form.local.storage.words()).color(t.soft));
                    // ATL-24: the frame's slot the compiler made a canary.
                    if let Some(role) = &self.form.role {
                        ui.label(RichText::new(role).color(t.amber));
                    }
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
                    ui.horizontal_wrapped(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.ty)
                                .desired_width(200.0)
                                .id_salt("customize-type"),
                        )
                        .widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "type")
                        });
                        ui.checkbox(&mut self.array, "array of");
                        ui.add_enabled(
                            self.array,
                            egui::TextEdit::singleline(&mut self.count)
                                .desired_width(56.0)
                                .id_salt("customize-count"),
                        )
                        .widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "elements")
                        });
                    });
                    // The types it may be given from a list, in the dialog: no popup over it.
                    egui::ScrollArea::vertical()
                        .id_salt("customize-types")
                        .max_height(66.0)
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                let mut types = vec![self.form.ty.clone()];
                                types.extend(
                                    self.form
                                        .types
                                        .iter()
                                        .filter(|x| **x != self.form.ty)
                                        .cloned(),
                                );
                                for ty in types {
                                    let on = self.ty == ty;
                                    if ui
                                        .selectable_label(on, RichText::new(&ty).size(t.small))
                                        .clicked()
                                    {
                                        self.ty = ty;
                                    }
                                }
                            });
                        });
                    if ui.button(NEW_STRUCTURE).clicked() {
                        self.structure.get_or_insert_with(Default::default);
                    }
                    self.new_structure(ui, t, atlas);
                    self.refused(ui, t, Some("type"));
                    self.refused(ui, t, Some("array"));
                });
                ui.end_row();

                ui.label(RichText::new("source").color(t.muted));
                ui.vertical(|ui| {
                    // ATL-55.5: the line, and "change" under it, in the panel's width.
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("code I read, {}", self.form.source.label))
                                .color(t.soft),
                        )
                        .wrap(),
                    );
                    ui.horizontal(|ui| {
                        let open = self.source_form.is_some();
                        let link = if open { "keep this line" } else { "change" };
                        let r = ui.link(link);
                        let label = format!("{link}: the source");
                        r.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label)
                        });
                        if r.clicked() {
                            self.source_form = if open {
                                None
                            } else {
                                // The form's line: the name's, or the type's where only the type
                                // changes.
                                let part = if self.name.trim() == self.form.name
                                    && self.declared() != self.form_declared()
                                {
                                    Part::Type
                                } else {
                                    Part::Name
                                };
                                let mut f = SourceFormState::new(FormFor::Local {
                                    local: self.form.local.clone(),
                                    part,
                                });
                                f.prefer(source_kind(&self.form.source.pick));
                                Some(f)
                            };
                        }
                    });
                    self.refused(ui, t, Some("source"));
                });
                ui.end_row();
            });
        if let Some(f) = &mut self.source_form {
            f.ui(ui, t, atlas, self.refusal.as_ref(), line);
        }
        self.preview(ui, t, atlas);
        if !self.form.uses.is_empty() {
            let lines: Vec<String> = self.form.uses.iter().map(|l| (l + 1).to_string()).collect();
            ui.add(
                egui::Label::new(
                    RichText::new(format!("used on lines {}", lines.join(", ")))
                        .size(t.small)
                        .color(t.muted),
                )
                .wrap(),
            );
        }
        self.refused(ui, t, None);
    }

    /// A new structure of the image: its name and size, made with the dialog's source; the local
    /// is then typed as it.
    fn new_structure(&mut self, ui: &mut Ui, t: &Theme, atlas: &mut dyn Atlas) {
        let Some((name, size)) = &mut self.structure else {
            return;
        };
        let mut make = false;
        let mut cancel = false;
        egui::Frame::new()
            .fill(t.bg)
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.label(
                    RichText::new("a new structure of this image, a type a local may take")
                        .size(t.small)
                        .color(t.dim),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("structure").color(t.muted));
                    ui.add(
                        egui::TextEdit::singleline(name)
                            .desired_width(160.0)
                            .id_salt("structure-name"),
                    )
                    .widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "structure")
                    });
                    ui.label(RichText::new("bytes").color(t.muted));
                    ui.add(
                        egui::TextEdit::singleline(size)
                            .desired_width(56.0)
                            .id_salt("structure-size"),
                    )
                    .widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "bytes")
                    });
                    make = ui.button("Make the structure").clicked();
                    cancel = ui.small_button("cancel").clicked();
                });
            });
        if cancel {
            self.structure = None;
            return;
        }
        if !make {
            return;
        }
        let (name, size) = (name.trim().to_string(), size.trim().to_string());
        let Ok(size) = size.parse::<u64>() else {
            self.refusal = Some(Refusal::Refused {
                field: Some("type".into()),
                why: format!("{size:?} is not a size in bytes"),
            });
            return;
        };
        let source = match self.source() {
            Ok(s) => s,
            Err(r) => {
                self.refusal = Some(r);
                return;
            }
        };
        let edit = Edit::ImageStructure {
            function: self.form.local.function.clone(),
            name: name.clone(),
            size,
            source,
        };
        match atlas.command(Command {
            against: self.against,
            edit,
        }) {
            Ok(a) => {
                self.against = a.revision;
                self.ty = format!("struct {name}");
                self.structure = None;
                self.refusal = None;
            }
            Err(r) => {
                self.refusal = Some(match r {
                    Refusal::Refused { why, .. } => Refusal::Refused {
                        field: Some("type".into()),
                        why,
                    },
                    other => other,
                });
            }
        }
    }

    /// Decomp's C with the pending name and type tried and put back, read once per pending value
    /// and revision: the lines using the local, where it has uses.
    fn preview(&mut self, ui: &mut Ui, t: &Theme, atlas: &dyn Atlas) {
        let ask = TrialAsk {
            local: self.form.local.clone(),
            name: self.name.trim().to_string(),
            ty: self.declared(),
        };
        let rev = atlas.revision();
        let fresh = matches!(&self.trial, Some((r, a, t)) if *r == rev && *a == ask && !crate::cache::loading(t));
        if !fresh {
            let (answer, at) = crate::cache::answered(rev, || atlas.trial(rev, &ask));
            self.trial = Some((at, ask, answer));
        }
        ui.label(
            RichText::new("the C after: decomp's, the pending name and type tried and put back")
                .size(t.small)
                .color(t.dim),
        );
        let Some((_, _, answer)) = &self.trial else {
            return;
        };
        let uses = self.form.uses.clone();
        let name = self.name.trim().to_string();
        egui::Frame::new()
            .fill(t.bg)
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                match answer {
                    Ok(lines) => {
                        // The lines printing the name tried, else those the local is used on.
                        let named: Vec<usize> = lines
                            .iter()
                            .enumerate()
                            .filter(|(_, l)| {
                                l.tokens.iter().any(|x| !name.is_empty() && x.text == name)
                            })
                            .map(|(i, _)| i)
                            .take(6)
                            .collect();
                        let shown: Vec<usize> = if !named.is_empty() {
                            named
                        } else if uses.is_empty() {
                            (0..lines.len().min(6)).collect()
                        } else {
                            uses.iter()
                                .copied()
                                .filter(|l| *l < lines.len())
                                .take(6)
                                .collect()
                        };
                        for i in shown {
                            let text: String =
                                lines[i].tokens.iter().map(|t| t.text.as_str()).collect();
                            ui.label(
                                RichText::new(format!("{:>4}  {text}", i + 1))
                                    .font(t.mono(t.small))
                                    .color(t.soft),
                            );
                        }
                    }
                    Err(r) => {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("the C after: {}", crate::words::refusal(r)))
                                    .size(t.small)
                                    .color(t.amber),
                            )
                            .wrap(),
                        );
                    }
                }
            });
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
        let source = match self.source() {
            Ok(s) => s,
            Err(r) => {
                self.refusal = Some(r);
                return Outcome::Open;
            }
        };
        let command = Command {
            against: self.against,
            edit: Edit::Local(CustomizeLocal {
                local: self.form.local.clone(),
                name: self.name.trim().to_string(),
                ty: self.ty.clone(),
                array,
                source,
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
