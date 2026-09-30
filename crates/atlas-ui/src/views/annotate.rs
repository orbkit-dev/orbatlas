//! Two dialogs of the code view's menu (ATL-2.4): one value of a merged variable named alone
//! (ABI-156), and a global's structure and field (ABI-153). Each writes annotations/ with the
//! source it is offered as one line, and keeps a refusal beside the field it is about.

use egui::{Id, RichText, Ui};

use atlas_api::{
    Atlas, Command, CustomizeForm, Edit, FunctionId, GlobalProposal, MergedValue, Part, Refusal,
    Revision,
};

use super::customize::Outcome;
use crate::components::dialog;
use crate::theme::Theme;

fn field(ui: &mut Ui, label: &str, text: &mut String, salt: &str) -> egui::Response {
    let r = ui.add(
        egui::TextEdit::singleline(text)
            .desired_width(f32::INFINITY)
            .id_salt(salt),
    );
    let l = label.to_string();
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, &l));
    r
}

fn refused(ui: &mut Ui, t: &Theme, r: &Option<Refusal>, of: Option<&str>) {
    let Some(r) = r else { return };
    let why = match r {
        Refusal::Refused { field, why } if field.as_deref() == of => why.clone(),
        Refusal::Refused { field: Some(f), .. } if of.is_none() && f != "name" => r.to_string(),
        Refusal::Refused { .. } => return,
        other if of.is_none() => other.to_string(),
        _ => return,
    };
    ui.label(RichText::new(format!("× {why}")).size(t.small).color(t.red));
}

fn run(atlas: &mut dyn Atlas, against: Revision, edit: Edit) -> Result<String, Refusal> {
    atlas.command(Command { against, edit }).map(|a| a.message)
}

/// Name this value only: a name for one value of a variable decomp merged from several, keyed
/// by that value's register and usepoint.
pub struct ValueDialog {
    pub function: FunctionId,
    pub index: usize,
    pub value: MergedValue,
    /// How many values the variable has.
    pub of: usize,
    pub form: CustomizeForm,
    pub against: Revision,
    pub name: String,
    pub refusal: Option<Refusal>,
}

impl ValueDialog {
    pub fn new(
        function: FunctionId,
        index: usize,
        value: MergedValue,
        all: &[MergedValue],
        form: CustomizeForm,
        against: Revision,
    ) -> Option<ValueDialog> {
        value.storage.as_ref()?;
        let of = all.iter().filter(|v| v.variable == value.variable).count();
        Some(ValueDialog {
            function,
            index,
            name: String::new(),
            of,
            value,
            form,
            against,
            refusal: None,
        })
    }

    pub fn ui(&mut self, ctx: &egui::Context, t: &Theme, atlas: &mut dyn Atlas) -> Outcome {
        let about = format!("{} · annotations/, this image only", self.value.variable);
        let r = dialog(
            ctx,
            t,
            Id::new("name-this-value"),
            "Name this value only",
            &about,
            480.0,
            |ui| {
                let writes = self.value.writes.join(", ");
                ui.label(
                    RichText::new(format!(
                        "one of the {} values decomp merged into {}: written at {writes}, first printed on line {}",
                        self.of,
                        self.value.variable,
                        self.value.line + 1
                    ))
                    .size(t.small)
                    .color(t.soft),
                );
                ui.horizontal(|ui| {
                    ui.label(RichText::new("name").color(t.muted));
                    field(ui, "name", &mut self.name, "value-name");
                });
                refused(ui, t, &self.refusal, Some("name"));
                ui.horizontal(|ui| {
                    ui.label(RichText::new("source").color(t.muted));
                    ui.label(RichText::new(&self.form.source.label).color(t.soft));
                });
                refused(ui, t, &self.refusal, None);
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

    fn apply(&mut self, atlas: &mut dyn Atlas) -> Outcome {
        let Some(storage) = self.value.storage.clone() else {
            return Outcome::Close;
        };
        let edit = Edit::Value {
            function: self.function.clone(),
            storage,
            name: self.name.trim().to_string(),
            source: self.form.source.pick.clone(),
        };
        match run(atlas, self.against, edit) {
            Ok(m) => Outcome::Applied(m),
            Err(r) => {
                if let Refusal::Stale { now } = r {
                    self.against = now;
                }
                self.refusal = Some(r);
                Outcome::Open
            }
        }
    }
}

/// A global's structure and field: the range a structure over it covers (the person's, else the
/// measured candidate range, else the address alone) and the field the widest access there gives.
pub struct GlobalDialog {
    pub function: FunctionId,
    pub proposal: GlobalProposal,
    pub against: Revision,
    pub structure: String,
    pub field: String,
    pub refusal: Option<Refusal>,
}

impl GlobalDialog {
    pub fn new(function: FunctionId, proposal: GlobalProposal, against: Revision) -> GlobalDialog {
        GlobalDialog {
            function,
            structure: proposal.structure.clone().unwrap_or_default(),
            field: proposal.field.clone().unwrap_or_default(),
            proposal,
            against,
            refusal: None,
        }
    }

    pub fn ui(&mut self, ctx: &egui::Context, t: &Theme, atlas: &mut dyn Atlas) -> Outcome {
        let p = self.proposal.clone();
        let about = format!("{:#x} · annotations/, this image only", p.address);
        let r = dialog(
            ctx,
            t,
            Id::new("global-structure"),
            "A global's structure",
            &about,
            560.0,
            |ui| {
                ui.label(
                    RichText::new(format!(
                        "range [{:#x}, {:#x}), {} bytes · {}",
                        p.start,
                        p.start + p.size,
                        p.size,
                        p.from
                    ))
                    .size(t.small)
                    .color(t.soft),
                );
                ui.horizontal(|ui| {
                    ui.label(RichText::new("structure").color(t.muted));
                    field(
                        ui,
                        "structure",
                        &mut self.structure,
                        "global-structure-name",
                    );
                });
                refused(ui, t, &self.refusal, Some("structure"));
                let width = p
                    .width
                    .map_or_else(|| "no width measured".to_string(), |w| format!("{w} bytes"));
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("field +{} ({width})", p.offset)).color(t.muted),
                    );
                    field(ui, "field", &mut self.field, "global-field-name");
                });
                refused(ui, t, &self.refusal, Some("name"));
                ui.label(
                    RichText::new(format!(
                        "{} measured accesses to the range; the first:",
                        p.access_count
                    ))
                    .size(t.small)
                    .color(t.dim),
                );
                for a in p.accesses.iter().take(6) {
                    ui.label(
                        RichText::new(format!(
                            "{} +{} {} in {} at {:#x}",
                            a.access,
                            a.offset,
                            a.width.map_or("—".into(), |w| format!("{w}B")),
                            a.function,
                            a.at
                        ))
                        .font(t.mono(t.small))
                        .color(t.muted),
                    );
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new("source").color(t.muted));
                    let label = p
                        .source
                        .as_ref()
                        .map_or("no source offered", |s| s.label.as_str());
                    ui.label(RichText::new(label).color(t.soft));
                });
                refused(ui, t, &self.refusal, None);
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

    /// The structure named first, then its field: a field is laid in a structure.
    fn apply(&mut self, atlas: &mut dyn Atlas) -> Outcome {
        let p = &self.proposal;
        let Some(source) = p.source.as_ref().map(|s| s.pick.clone()) else {
            self.refusal = Some(Refusal::Refused {
                field: None,
                why: "no source is offered for this range".into(),
            });
            return Outcome::Open;
        };
        let mut messages = Vec::new();
        let structure = self.structure.trim().to_string();
        if !structure.is_empty() && Some(&structure) != p.structure.as_ref() {
            let edit = Edit::Global {
                function: self.function.clone(),
                at: p.start,
                size: p.size,
                name: structure,
                source: source.clone(),
            };
            match run(atlas, self.against, edit) {
                Ok(m) => {
                    messages.push(m);
                    self.against = atlas.revision();
                }
                Err(r) => {
                    self.refusal = Some(match r {
                        Refusal::Refused { why, .. } => Refusal::Refused {
                            field: Some("structure".into()),
                            why,
                        },
                        other => other,
                    });
                    return Outcome::Open;
                }
            }
        }
        let field = self.field.trim().to_string();
        if !field.is_empty() && Some(&field) != p.field.as_ref() {
            let edit = Edit::GlobalField {
                function: self.function.clone(),
                at: p.start,
                offset: p.offset,
                size: p.width.unwrap_or(8),
                part: Part::Name,
                text: field,
                source,
            };
            match run(atlas, self.against, edit) {
                Ok(m) => messages.push(m),
                Err(r) => {
                    self.refusal = Some(r);
                    return Outcome::Open;
                }
            }
        }
        if messages.is_empty() {
            Outcome::Close
        } else {
            Outcome::Applied(messages.join(" · "))
        }
    }
}
