//! Name it (ATL-16): the dialog of a global of the C. It asks first what the datum is: a single
//! variable (its width at the address, the object's own size where an export or an import gives
//! one), which takes a name and a type only; or a field of a structure over the measured candidate
//! range, which the dialog says is inferred from the accesses around it and lets a person change.
//! An object the image exports or imports is named in names/ by its NID, any other datum in
//! annotations/ (decision-38). ATL-40: or an instance of a structure the image's annotations/ has
//! already, picked from them, its size and fields the structure's, the variable its own name, an
//! array of a count of them. The accesses are listed folded, with their count.

use egui::{Id, RichText, Ui};

use atlas_api::{
    Atlas, Command, Edit, FormFor, FunctionId, GlobalProposal, Part, Refusal, Revision,
};

use super::customize::Outcome;
use crate::components::{dialog, SourceChoice};
use crate::theme::Theme;
use crate::LineAt;

/// What a person says the datum is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Variable,
    Field,
    /// An instance of a structure the file has (ATL-40).
    Instance,
}

pub struct GlobalDialog {
    pub function: FunctionId,
    pub proposal: GlobalProposal,
    pub against: Revision,
    pub kind: Kind,
    /// A variable's.
    pub name: String,
    pub ty: String,
    /// A field's: the structure's range, as typed, its name and the field's.
    pub start: String,
    pub size: String,
    pub structure: String,
    pub field: String,
    /// The variable's own name, where it is not the structure's (ATL-40).
    pub variable: String,
    /// An instance's (ATL-40): the structure picked, its first byte and how many.
    pub of: String,
    pub at: String,
    pub count: String,
    /// The source of every part written, asked once.
    pub source: SourceChoice,
    pub refusal: Option<Refusal>,
    /// Edit the structure clicked (ATL-42): the structure laid here, which the Structures view
    /// opens at.
    pub edit_structure: Option<String>,
}

/// The dialog's title (section 3: Name it is Name…).
pub const NAME_TITLE: &str = "Name…";

/// The words of the dialog's button that opens the Structures view at the structure laid there.
pub const EDIT_THE_STRUCTURE: &str = "Edit the structure";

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
        Refusal::Refused { field: Some(f), .. }
            if of.is_none()
                && ![
                    "name",
                    "type",
                    "structure",
                    "field",
                    "range",
                    "variable",
                    "at",
                ]
                .contains(&f.as_str()) =>
        {
            crate::words::refusal(r)
        }
        Refusal::Refused { .. } => return,
        other if of.is_none() => crate::words::refusal(other),
        _ => return,
    };
    let _ = t;
    crate::blocks::Refused::new(&crate::words::plain(&why))
        .precise(&crate::words::precise(&why))
        .note(crate::words::NOTHING_CHANGED)
        .show(ui);
}

fn run(atlas: &mut dyn Atlas, against: Revision, edit: Edit) -> Result<String, Refusal> {
    atlas.command(Command { against, edit }).map(|a| a.message)
}

/// `text` as an address or a count: `0x` and hex digits, or decimal digits.
fn number(text: &str) -> Option<u64> {
    let t = text.trim();
    match t.strip_prefix("0x") {
        Some(hex) => u64::from_str_radix(hex, 16).ok(),
        None => t.parse().ok(),
    }
}

/// A refusal of the dialog's own, beside the field it is about.
fn on(field: &str, why: impl Into<String>) -> Refusal {
    Refusal::Refused {
        field: Some(field.into()),
        why: why.into(),
    }
}

impl GlobalDialog {
    pub fn new(function: FunctionId, proposal: GlobalProposal, against: Revision) -> GlobalDialog {
        let p = &proposal;
        let at = p.object.as_ref().map_or(p.start, |o| o.reading_at);
        let source = SourceChoice::new(
            FormFor::Global {
                function: function.clone(),
                at,
                part: Part::Name,
            },
            p.source.clone(),
        );
        // A variable where the export's or the import's size gives it, or a person laid one; a
        // field where a structure is laid or a candidate range holds the address.
        let kind = if p.object.is_some()
            || p.variable.is_some()
            || (p.structure.is_none() && p.candidate.is_none())
        {
            Kind::Variable
        } else {
            Kind::Field
        };
        let (name, ty) = match (&p.object, &p.variable) {
            (Some(o), _) if o.person => (o.name.clone(), o.ty.clone().unwrap_or_default()),
            (Some(_), _) => (String::new(), String::new()),
            (None, Some(v)) => (v.name.clone(), v.ty.clone().unwrap_or_default()),
            (None, None) => (String::new(), String::new()),
        };
        GlobalDialog {
            source,
            kind,
            name,
            ty,
            variable: p
                .instance
                .as_ref()
                .map(|i| i.name.clone())
                .unwrap_or_default(),
            of: p
                .structures
                .first()
                .map(|s| s.name.clone())
                .unwrap_or_default(),
            at: format!("{:#x}", p.address),
            count: "1".into(),
            start: format!("{:#x}", p.start),
            size: p.size.to_string(),
            structure: p.structure.clone().unwrap_or_default(),
            field: p.field.clone().unwrap_or_default(),
            function,
            proposal,
            against,
            refusal: None,
            edit_structure: None,
        }
    }

    /// The width of a variable at the address: the object's own size, else the widest access.
    pub fn width(&self) -> u64 {
        let p = &self.proposal;
        p.object
            .as_ref()
            .and_then(|o| o.size)
            .or(p.width)
            .unwrap_or(8)
    }

    /// Whether a structure may be laid over it: an import lies in another library, not here.
    pub fn may_be_field(&self) -> bool {
        !self.proposal.object.as_ref().is_some_and(|o| o.imported)
    }

    /// The field the address is in the structure as typed: its offset, or why there is none.
    fn offset(&self) -> Result<(u64, u64), Refusal> {
        let start = number(&self.start).ok_or_else(|| {
            on(
                "range",
                format!("{:?} is no address: 0x and hex digits", self.start),
            )
        })?;
        let size = number(&self.size)
            .filter(|s| *s > 0)
            .ok_or_else(|| on("range", format!("{:?} is no size in bytes", self.size)))?;
        let at = self.proposal.address;
        if at < start || at >= start.saturating_add(size) {
            return Err(on(
                "range",
                format!("[{start:#x}, {:#x}) does not hold {at:#x}", start + size),
            ));
        }
        Ok((start, size))
    }

    pub fn ui(
        &mut self,
        ctx: &egui::Context,
        t: &Theme,
        atlas: &mut dyn Atlas,
        line: Option<&LineAt>,
    ) -> Outcome {
        let p = self.proposal.clone();
        let about = match &p.object {
            Some(_) => format!("{:#x} · goes to the header, by its NID", p.address),
            None => format!("{:#x} · for reading only", p.address),
        };
        let r = dialog(
            ctx,
            t,
            Id::new("global-name-it"),
            NAME_TITLE,
            &about,
            580.0,
            |ui| {
                if let Some(o) = &p.object {
                    let size = o
                        .size
                        .map_or_else(|| "no size given".into(), |s| format!("{s} bytes"));
                    ui.label(
                        RichText::new(format!("{} · {size}", crate::words::plain(&o.from)))
                            .size(t.small)
                            .color(t.soft),
                    );
                    if !o.person {
                        ui.label(
                            RichText::new(format!(
                                "named {} now; a name typed here wins over it",
                                o.name
                            ))
                            .size(t.small)
                            .color(t.dim),
                        );
                    }
                }
                // ATL-29: the names what the code does with it proposes, each taken in one edit.
                if !p.names.is_empty() {
                    if let Some(out) = self.names_ui(ui, t, atlas) {
                        return out;
                    }
                    ui.separator();
                }
                // ATL-42: a structure laid here is edited whole in the Structures view.
                if let Some(s) = &p.structure {
                    let mut edit = false;
                    ui.horizontal_wrapped(|ui| {
                        edit = ui
                            .button(EDIT_THE_STRUCTURE)
                            .on_hover_text("its fields, its gaps and what they propose")
                            .clicked();
                        ui.label(
                            RichText::new(format!(
                                "{s}: every field, gap and instance, in Structures · this \
                                 image's"
                            ))
                            .size(t.small)
                            .color(t.dim),
                        );
                    });
                    if edit {
                        self.edit_structure = Some(s.clone());
                        return Outcome::Close;
                    }
                }
                ui.label(RichText::new("What is it?").color(t.muted));
                let width = self.width();
                ui.horizontal_wrapped(|ui| {
                    let v = ui.radio(self.kind == Kind::Variable, "a single variable");
                    if v.clicked() {
                        self.kind = Kind::Variable;
                    }
                    ui.label(
                        RichText::new(format!("{width} bytes at {:#x}", p.address))
                            .size(t.small)
                            .color(t.dim),
                    );
                });
                ui.add_enabled_ui(self.may_be_field(), |ui| {
                    let f = ui.radio(self.kind == Kind::Field, "a field of a structure");
                    if f.clicked() {
                        self.kind = Kind::Field;
                    }
                });
                // ATL-40: an instance of a structure the file has, where it has one.
                let any = !p.structures.is_empty() && p.instance.is_none();
                ui.add_enabled_ui(self.may_be_field() && any, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let i = ui.radio(
                            self.kind == Kind::Instance,
                            "an instance of an existing structure",
                        );
                        if i.clicked() {
                            self.kind = Kind::Instance;
                        }
                        if !any {
                            ui.label(
                                RichText::new(if p.instance.is_some() {
                                    "one is laid here"
                                } else {
                                    "nothing for reading has a structure yet"
                                })
                                .size(t.small)
                                .color(t.dim),
                            );
                        }
                    });
                });
                ui.separator();
                match self.kind {
                    Kind::Variable => self.variable_ui(ui, t),
                    Kind::Field => self.field_ui(ui, t),
                    Kind::Instance => self.instance_ui(ui, t),
                }
                let label = match p.access_count {
                    1 => "1 measured access".to_string(),
                    n => format!("{n} measured accesses"),
                };
                egui::CollapsingHeader::new(RichText::new(label).size(t.small).color(t.dim))
                    .id_salt("global-accesses")
                    .default_open(false)
                    .show(ui, |ui| {
                        for a in &p.accesses {
                            ui.label(
                                RichText::new(access_line(a))
                                    .font(t.mono(t.small))
                                    .color(t.muted),
                            );
                        }
                        if p.access_count > p.accesses.len() {
                            ui.label(
                                RichText::new(format!(
                                    "and {} more",
                                    p.access_count - p.accesses.len()
                                ))
                                .size(t.small)
                                .color(t.dim),
                            );
                        }
                    });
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

    /// The names proposed, each with its fact and a Take that makes its one edit; the outcome
    /// of a Take clicked.
    fn names_ui(&mut self, ui: &mut Ui, t: &Theme, atlas: &mut dyn Atlas) -> Option<Outcome> {
        ui.label(RichText::new("Proposed from what the code does").color(t.muted));
        let mut taken = None;
        for n in &self.proposal.names {
            ui.horizontal_top(|ui| {
                let label = format!("Take {}", n.name);
                let b = ui.add(egui::Button::new(RichText::new(&label).color(t.bright)));
                b.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
                if b.clicked() {
                    taken = Some(n.edit.clone());
                }
                ui.vertical(|ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(crate::words::plain(&n.fact))
                                .size(t.small)
                                .color(t.soft),
                        )
                        .wrap(),
                    );
                    ui.label(RichText::new(writes(&n.edit)).size(t.small).color(t.dim));
                });
            });
        }
        let edit = taken?;
        Some(match run(atlas, self.against, edit) {
            Ok(m) => Outcome::Applied(m),
            Err(r) => {
                if let Refusal::Stale { now } = r {
                    self.against = now;
                }
                self.refusal = Some(r);
                Outcome::Open
            }
        })
    }

    fn variable_ui(&mut self, ui: &mut Ui, t: &Theme) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("name").color(t.muted));
            field(ui, "name", &mut self.name, "global-variable-name");
        });
        refused(ui, t, &self.refusal, Some("name"));
        ui.horizontal(|ui| {
            ui.label(RichText::new("type").color(t.muted));
            field(ui, "type", &mut self.ty, "global-variable-type");
        });
        refused(ui, t, &self.refusal, Some("type"));
    }

    fn field_ui(&mut self, ui: &mut Ui, t: &Theme) {
        let p = &self.proposal;
        let said = match (&p.structure, p.candidate) {
            (Some(s), _) => format!("the structure {s} a person laid there"),
            (None, Some(_)) => "inferred from the accesses around it (the candidate range): \
                                a proposal, change it as you read it"
                .to_string(),
            (None, None) => "the address alone: no candidate range holds it".to_string(),
        };
        ui.label(RichText::new(said).size(t.small).color(t.soft));
        ui.horizontal(|ui| {
            ui.label(RichText::new("range from").color(t.muted));
            ui.add_sized([110.0, 18.0], egui::TextEdit::singleline(&mut self.start))
                .widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "start")
                });
            ui.label(RichText::new("bytes").color(t.muted));
            ui.add_sized([60.0, 18.0], egui::TextEdit::singleline(&mut self.size))
                .widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "size")
                });
        });
        refused(ui, t, &self.refusal, Some("range"));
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
        // ATL-40: the variable's own name; empty, it is named as its structure.
        ui.horizontal(|ui| {
            ui.label(RichText::new("variable").color(t.muted));
            field(ui, "variable", &mut self.variable, "global-variable-of");
        });
        refused(ui, t, &self.refusal, Some("variable"));
        let field_line = match self.offset() {
            Ok((start, _)) => format!(
                "field +{} = {:#x} ({} bytes)",
                if start == p.start {
                    p.offset
                } else {
                    p.address - start
                },
                p.address,
                self.width()
            ),
            Err(_) => format!("field at {:#x} ({} bytes)", p.address, self.width()),
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(field_line).color(t.muted));
            field(ui, "field", &mut self.field, "global-field-name");
        });
        refused(ui, t, &self.refusal, Some("field"));
    }

    /// ATL-40: the structure picked from the file's, where the instance begins, how many, and the
    /// variable's own name.
    fn instance_ui(&mut self, ui: &mut Ui, t: &Theme) {
        ui.label(
            RichText::new("its size and fields are the structure's; the variable has its own name")
                .size(t.small)
                .color(t.soft),
        );
        ui.label(RichText::new("structure").color(t.muted));
        ui.horizontal_wrapped(|ui| {
            for s in &self.proposal.structures {
                let label = format!("{} · {} bytes, {} field(s)", s.name, s.size, s.fields);
                let r = ui.selectable_label(self.of == s.name, &label);
                r.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::WidgetType::RadioButton,
                        true,
                        self.of == s.name,
                        &label,
                    )
                });
                if r.clicked() {
                    self.of = s.name.clone();
                }
            }
        });
        refused(ui, t, &self.refusal, Some("structure"));
        ui.horizontal(|ui| {
            ui.label(RichText::new("at").color(t.muted));
            ui.add_sized([110.0, 18.0], egui::TextEdit::singleline(&mut self.at))
                .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "at"));
            ui.label(RichText::new("count").color(t.muted));
            ui.add_sized([60.0, 18.0], egui::TextEdit::singleline(&mut self.count))
                .widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "count")
                });
        });
        refused(ui, t, &self.refusal, Some("at"));
        ui.horizontal(|ui| {
            ui.label(RichText::new("name").color(t.muted));
            field(ui, "name", &mut self.name, "global-instance-name");
        });
        refused(ui, t, &self.refusal, Some("name"));
    }

    fn apply(&mut self, atlas: &mut dyn Atlas) -> Outcome {
        let source = match self.source.source() {
            Ok((s, _)) => s,
            Err(r) => {
                self.refusal = Some(r);
                return Outcome::Open;
            }
        };
        let edits = match self.edits(source) {
            Ok(e) => e,
            Err(r) => {
                self.refusal = Some(r);
                return Outcome::Open;
            }
        };
        let mut messages = Vec::new();
        for (field, edit) in edits {
            match run(atlas, self.against, edit) {
                Ok(m) => {
                    messages.push(m);
                    self.against = atlas.revision();
                }
                Err(r) => {
                    if let Refusal::Stale { now } = r {
                        self.against = now;
                    }
                    self.refusal = Some(match r {
                        Refusal::Refused { field: f, why } => Refusal::Refused {
                            field: Some(f.filter(|f| f == "source").unwrap_or(field.into())),
                            why,
                        },
                        other => other,
                    });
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

    /// The edits Apply makes, each with the field a refusal of it is shown beside: a variable's
    /// name and type, else the structure over the range and then its field.
    fn edits(&self, source: atlas_api::Source) -> Result<Vec<(&'static str, Edit)>, Refusal> {
        let p = &self.proposal;
        let function = self.function.clone();
        let (name, ty) = (self.name.trim(), self.ty.trim());
        let mut out = Vec::new();
        match (self.kind, &p.object) {
            (Kind::Variable, Some(o)) => out.push((
                "name",
                Edit::Object {
                    function,
                    nid: o.nid.clone(),
                    library: o.imported_from.clone(),
                    name: name.into(),
                    ty: Some(ty.to_string()).filter(|t| !t.is_empty()),
                    source,
                },
            )),
            (Kind::Variable, None) => {
                let now = p.variable.as_ref();
                if now.map(|v| v.name.as_str()) != Some(name) {
                    out.push((
                        "name",
                        Edit::GlobalScalar {
                            function: function.clone(),
                            at: p.address,
                            size: self.width(),
                            part: Part::Name,
                            text: name.into(),
                            source: source.clone(),
                        },
                    ));
                }
                let typed = now.and_then(|v| v.ty.as_deref()).unwrap_or("");
                if !name.is_empty() && ty != typed {
                    out.push((
                        "type",
                        Edit::GlobalScalar {
                            function,
                            at: p.address,
                            size: self.width(),
                            part: Part::Type,
                            text: ty.into(),
                            source,
                        },
                    ));
                }
            }
            (Kind::Instance, _) => {
                let at = number(&self.at).ok_or_else(|| {
                    on(
                        "at",
                        format!("{:?} is no address: 0x and hex digits", self.at),
                    )
                })?;
                let count = number(&self.count).filter(|c| *c > 0).ok_or_else(|| {
                    on("at", format!("{:?} is no count of structures", self.count))
                })?;
                if self.of.is_empty() {
                    return Err(on("structure", "pick the structure it is an instance of"));
                }
                if name.is_empty() {
                    return Err(on("name", "the variable has a name of its own"));
                }
                out.push((
                    "name",
                    Edit::GlobalInstance {
                        function,
                        at,
                        structure: self.of.clone(),
                        name: name.into(),
                        count,
                        source,
                    },
                ));
            }
            (Kind::Field, _) => {
                let (start, size) = self.offset()?;
                let structure = self.structure.trim();
                let moved = start != p.start || size != p.size;
                if !structure.is_empty() && (Some(structure) != p.structure.as_deref() || moved) {
                    out.push((
                        "structure",
                        Edit::Global {
                            function: function.clone(),
                            at: start,
                            size,
                            name: structure.into(),
                            source: source.clone(),
                        },
                    ));
                }
                // ATL-40: the variable's own name, where it is not its structure's.
                let variable = self.variable.trim();
                let now = p.instance.as_ref().map_or(structure, |i| i.name.as_str());
                let of = if structure.is_empty() {
                    p.structure.clone().unwrap_or_default()
                } else {
                    structure.to_string()
                };
                if !variable.is_empty() && variable != now && !of.is_empty() {
                    out.push((
                        "variable",
                        Edit::GlobalInstance {
                            function: function.clone(),
                            at: start,
                            structure: of,
                            name: variable.into(),
                            count: p.instance.as_ref().map_or(1, |i| i.count),
                            source: source.clone(),
                        },
                    ));
                }
                let field = self.field.trim();
                if !field.is_empty() && Some(field) != p.field.as_deref() {
                    out.push((
                        "field",
                        Edit::GlobalField {
                            function,
                            at: start,
                            // A field a person laid there keeps its own offset.
                            offset: if start == p.start {
                                p.offset
                            } else {
                                p.address - start
                            },
                            size: self.width(),
                            part: Part::Name,
                            text: field.into(),
                            source,
                        },
                    ));
                }
            }
        }
        Ok(out)
    }
}

/// What taking a proposed name writes, in words (ATL-29).
fn writes(edit: &Edit) -> String {
    match edit {
        Edit::GlobalScalar { at, size, .. } => {
            format!("takes it as a single variable, {size} bytes at {at:#x}, for reading only")
        }
        Edit::GlobalField { at, offset, .. } => {
            format!("takes it as the field +{offset} of the structure at {at:#x}")
        }
        Edit::Global { at, size, .. } => format!(
            "takes it as a structure over [{at:#x}, {:#x}), for reading only",
            at + size
        ),
        Edit::Object { nid, .. } => format!("takes it for the header, by its NID {nid}"),
        Edit::GlobalInstance {
            at,
            structure,
            count,
            ..
        } => {
            let array = if *count > 1 {
                format!("an array of {count} of {structure}")
            } else {
                format!("an instance of {structure}")
            };
            format!("takes it as {array} at {at:#x}, for reading only")
        }
        _ => String::new(),
    }
}

/// A measured access as the dialog lists it, with what the compiler made it where it did (ATL-24):
/// `read +0 8B in sceKernelGetProcessTime at 0x14d69 · stack protector`.
pub fn access_line(a: &atlas_api::Access) -> String {
    let mut out = format!(
        "{} +{} {} in {} at {:#x}",
        a.access,
        a.offset,
        a.width.map_or("—".into(), |w| format!("{w}B")),
        a.function,
        a.at
    );
    if let Some(role) = &a.role {
        out.push_str(&format!(" · {role}"));
    }
    out
}
