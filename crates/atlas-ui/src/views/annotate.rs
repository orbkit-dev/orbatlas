//! Three dialogs of the code view's menu (ATL-2.4): one value of a merged variable named alone
//! (ps4-abi ABI-156), a global's structure and field (ps4-abi ABI-153), and a name for an unexported function
//! start a call leads to (`fn_<address>`, ATL-5.10.2). Each writes annotations/ with the
//! source it is offered as one line, "change" opening the one source form for its subject
//! (ATL-2.9), and keeps a refusal beside the field it is about.

use egui::{Id, RichText, Ui};

use atlas_api::{
    Atlas, Command, CustomizeForm, Edit, FormFor, FunctionId, GlobalProposal, LocalId, MergedValue,
    Part, Refusal, Revision,
};

use super::customize::Outcome;
use crate::components::{dialog, SourceChoice};
use crate::theme::Theme;
use crate::LineAt;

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
    pub source: SourceChoice,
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
        let storage = value.storage.clone()?;
        let of = all.iter().filter(|v| v.variable == value.variable).count();
        // One value is a local of its own register and usepoint.
        let source = SourceChoice::new(
            FormFor::Local {
                local: LocalId {
                    function: function.clone(),
                    storage,
                },
                part: Part::Name,
            },
            Some(form.source.clone()),
        );
        Some(ValueDialog {
            source,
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

    pub fn ui(
        &mut self,
        ctx: &egui::Context,
        t: &Theme,
        atlas: &mut dyn Atlas,
        line: Option<&LineAt>,
    ) -> Outcome {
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
                self.source.ui(ui, t, atlas, self.refusal.as_ref(), line);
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
        let source = match self.source.source() {
            Ok((s, _)) => s,
            Err(r) => {
                self.refusal = Some(r);
                return Outcome::Open;
            }
        };
        let edit = Edit::Value {
            function: self.function.clone(),
            storage,
            name: self.name.trim().to_string(),
            source,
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
    /// The source of both, asked for the structure over the range.
    pub source: SourceChoice,
    pub refusal: Option<Refusal>,
}

impl GlobalDialog {
    pub fn new(function: FunctionId, proposal: GlobalProposal, against: Revision) -> GlobalDialog {
        let source = SourceChoice::new(
            FormFor::Global {
                function: function.clone(),
                at: proposal.start,
                part: Part::Name,
            },
            proposal.source.clone(),
        );
        GlobalDialog {
            source,
            function,
            structure: proposal.structure.clone().unwrap_or_default(),
            field: proposal.field.clone().unwrap_or_default(),
            proposal,
            against,
            refusal: None,
        }
    }

    pub fn ui(
        &mut self,
        ctx: &egui::Context,
        t: &Theme,
        atlas: &mut dyn Atlas,
        line: Option<&LineAt>,
    ) -> Outcome {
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
                self.source.ui(ui, t, atlas, self.refusal.as_ref(), line);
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
        let source = match self.source.source() {
            Ok((s, _)) => s,
            Err(r) => {
                self.refusal = Some(r);
                return Outcome::Open;
            }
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

/// The address of an unexported function start, from its identity `fn_<hex address>`; `None`
/// for an export.
pub fn unexported(f: &FunctionId) -> Option<u64> {
    u64::from_str_radix(f.function.strip_prefix("fn_")?, 16).ok()
}

/// Name this function: a name for the unexported start `address` a call of the function shown
/// leads to, keyed in annotations/ by its address in that function's image.
pub struct LabelDialog {
    /// The function shown, whose image the start is in.
    pub function: FunctionId,
    pub address: u64,
    pub against: Revision,
    pub name: String,
    pub source: SourceChoice,
    pub refusal: Option<Refusal>,
}

impl LabelDialog {
    pub fn new(function: FunctionId, address: u64, against: Revision) -> LabelDialog {
        let source = SourceChoice::new(
            FormFor::Label {
                function: function.clone(),
                address,
            },
            None,
        );
        LabelDialog {
            function,
            address,
            against,
            name: String::new(),
            source,
            refusal: None,
        }
    }

    pub fn ui(
        &mut self,
        ctx: &egui::Context,
        t: &Theme,
        atlas: &mut dyn Atlas,
        line: Option<&LineAt>,
    ) -> Outcome {
        let about = format!("fn_{:x} · annotations/, this image only", self.address);
        let r = dialog(
            ctx,
            t,
            Id::new("name-this-function"),
            "Name this function",
            &about,
            480.0,
            |ui| {
                ui.label(
                    RichText::new(format!(
                        "a start at {:#x} the image does not export",
                        self.address
                    ))
                    .size(t.small)
                    .color(t.soft),
                );
                ui.horizontal(|ui| {
                    ui.label(RichText::new("name").color(t.muted));
                    field(ui, "name", &mut self.name, "label-name");
                });
                refused(ui, t, &self.refusal, Some("name"));
                self.source.ui(ui, t, atlas, self.refusal.as_ref(), line);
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
        let source = match self.source.source() {
            Ok((s, _)) => s,
            Err(r) => {
                self.refusal = Some(r);
                return Outcome::Open;
            }
        };
        let edit = Edit::Label {
            function: self.function.clone(),
            address: self.address,
            name: self.name.trim().to_string(),
            source,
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
