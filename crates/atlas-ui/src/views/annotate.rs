//! Two dialogs of the code view's menu (ATL-2.4): one value of a merged variable named alone
//! (ps4-abi ABI-156), and a name for an unexported function start a call leads to
//! (`fn_<address>`, ATL-5.10.2); a global's is [`super::global`]'s (ATL-16). Each writes annotations/ with the
//! source it is offered as one line, "change" opening the one source form for its subject
//! (ATL-2.9), and keeps a refusal beside the field it is about.

use egui::{Id, RichText, Ui};

use atlas_api::{
    Atlas, Command, CustomizeForm, Edit, FormFor, FunctionId, Internal, InternalPrototype, LocalId,
    MergedValue, Param, Part, Refusal, Revision,
};

use super::customize::Outcome;
use crate::components::{panel, source_words, SourceChoice};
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
        Refusal::Refused { field: Some(f), .. } if of.is_none() && f != "name" => {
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

    /// The panel (board `Split`, its third part): the one value named, the others keeping the
    /// variable's name; "name all at once" opens the split.
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        atlas: &mut dyn Atlas,
        line: Option<&LineAt>,
        changes: Option<&str>,
    ) -> Outcome {
        use crate::atoms::Refusal as FieldRefusal;
        use crate::blocks::{EditPanel, PanelAction, PanelField, PanelPart, SourceRow};
        // ATL-55.14: the source panel in the panel's place while it is open.
        let ask = crate::components::Ask {
            subject: None,
            said: Some(self.name.clone()),
        };
        if self
            .source
            .panel_ui(ui, &*atlas, &ask, self.refusal.as_ref(), line)
            .drawn()
        {
            return Outcome::Open;
        }
        let title = format!("Name one value of {}", self.value.variable);
        let writes = self.value.writes.join(", ");
        let others = match self.of.saturating_sub(1) {
            0 => String::new(),
            1 => format!(" The other one keeps the name {}.", self.value.variable),
            n => format!(" The other {n} keep the name {}.", self.value.variable),
        };
        let about = format!(
            "{} holds {} values in turn. This names the one written at {writes} and first used on line {}.{others}",
            self.value.variable,
            self.of,
            self.value.line + 1
        );
        let name_refused = match &self.refusal {
            Some(Refusal::Refused {
                field: Some(f),
                why,
            }) if f == "name" => Some(crate::words::plain(why)),
            _ => None,
        };
        let general = match &self.refusal {
            Some(Refusal::Refused { field: Some(f), .. }) if f == "name" => None,
            Some(r) => Some(crate::words::refusal(r)),
            None => None,
        };
        let mut parts = vec![PanelPart::Field(
            PanelField::new("name", "name", &self.name)
                .current(true)
                .refusal(
                    name_refused
                        .as_deref()
                        .map(|text| FieldRefusal { text, fixes: &[] }),
                ),
        )];
        if let Some(g) = &general {
            parts.push(PanelPart::Refused(g));
        }
        let (kind, text, open) = source_words(&self.source);
        let side = format!("name all {} at once", self.of);
        let mut panel = EditPanel::new(
            Id::new(("name-this-value", &self.function, self.index)),
            &title,
            crate::theme::Destination::Reading,
        )
        .about(Some(&about))
        .parts(parts)
        .source(Some(SourceRow {
            kind,
            text: &text,
            required: false,
            open,
        }))
        .changed(changes.filter(|_| !self.name.trim().is_empty()));
        if self.of > 1 {
            panel = panel.side("all", &side);
        }
        let action = panel.show(ui);
        match action {
            Some(PanelAction::Edited(_, text)) => {
                self.name = text;
                self.refusal = None;
                Outcome::Open
            }
            Some(PanelAction::ChangeSource) => {
                self.source.toggle();
                Outcome::Open
            }
            Some(PanelAction::Link(k)) if k == "all" => Outcome::SplitAll,
            Some(PanelAction::Apply) => self.apply(atlas),
            Some(PanelAction::Cancel) => Outcome::Close,
            _ => Outcome::Open,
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

/// The address of an unexported function start, from its identity `fn_<hex address>`; `None`
/// for an export.
pub fn unexported(f: &FunctionId) -> Option<u64> {
    u64::from_str_radix(f.function.strip_prefix("fn_")?, 16).ok()
}

/// Name this function: a name for an unexported start, a call of the function shown leads to or
/// the function shown itself, keyed in annotations/ by its address in that function's image, and
/// its prototype (ATL-39): a return type and parameters, each a type and a name. The names its
/// code's facts propose are offered beside, each taken with Take, saying its fact.
pub struct LabelDialog {
    /// The function shown, whose image the start is in.
    pub function: FunctionId,
    pub address: u64,
    pub against: Revision,
    pub name: String,
    pub returns: String,
    /// Each parameter's type and name.
    pub params: Vec<(String, String)>,
    /// The prototype annotations/ held when the dialog was filled: what an edit of it is told
    /// from.
    pub was: Option<InternalPrototype>,
    filled: bool,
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
            returns: String::new(),
            params: Vec::new(),
            was: None,
            filled: false,
            source,
            refusal: None,
        }
    }

    /// The unexported function itself, `fn_<address>` of the library shown.
    pub fn internal_id(&self) -> FunctionId {
        FunctionId {
            library: self.function.library.clone(),
            function: format!("fn_{:x}", self.address),
        }
    }

    /// Its fields filled from what annotations/ holds, once, when the answer comes; fields typed
    /// in before it came are kept.
    fn fill(&mut self, i: &Internal) {
        if self.filled {
            return;
        }
        self.filled = true;
        self.was = i.prototype.clone();
        let touched = !self.name.is_empty() || !self.returns.is_empty() || !self.params.is_empty();
        if touched {
            return;
        }
        self.name = i.name.clone().unwrap_or_default();
        if let Some(p) = &i.prototype {
            self.returns = p.returns.clone();
            self.params = p
                .params
                .iter()
                .map(|q| (q.ty.clone(), q.name.clone()))
                .collect();
        }
    }

    /// The prototype the edit carries: `None` where the fields say what annotations/ holds.
    pub fn prototype(&self) -> Option<InternalPrototype> {
        let typed = InternalPrototype {
            returns: self.returns.trim().to_string(),
            params: self
                .params
                .iter()
                .map(|(ty, name)| Param {
                    ty: ty.trim().to_string(),
                    name: name.trim().to_string(),
                })
                .collect(),
        };
        let empty = typed.returns.is_empty() && typed.params.is_empty();
        match &self.was {
            None if empty => None,
            Some(w) if *w == typed => None,
            _ => Some(typed),
        }
    }

    pub fn ui(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        atlas: &mut dyn Atlas,
        line: Option<&LineAt>,
    ) -> Outcome {
        // ATL-55.14: the source panel in the dialog's place while it is open.
        let ask = crate::components::Ask {
            subject: None,
            said: Some(self.name.trim().to_string()).filter(|n| !n.is_empty()),
        };
        if self
            .source
            .panel_ui(ui, &*atlas, &ask, self.refusal.as_ref(), line)
            .drawn()
        {
            return Outcome::Open;
        }
        let internal = atlas.internal(atlas.revision(), &self.internal_id());
        if let Ok(i) = &internal {
            self.fill(i);
        }
        let about = format!("fn_{:x} · for reading only", self.address);
        let r = panel(
            ui,
            t,
            Id::new("name-this-function"),
            "Name this function",
            &about,
            |ui| {
                let callers = match &internal {
                    Ok(i) => format!(", {} site(s) of the image call it", i.callers),
                    Err(_) => String::new(),
                };
                ui.label(
                    RichText::new(format!(
                        "a start at {:#x} the image does not export{callers}",
                        self.address
                    ))
                    .size(t.small)
                    .color(t.soft),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("name").color(t.muted));
                    field(ui, "name", &mut self.name, "label-name");
                });
                refused(ui, t, &self.refusal, Some("name"));
                let mut out = Outcome::Open;
                // The names its code's facts propose, each taken in one edit.
                if let Ok(i) = &internal {
                    for n in &i.names {
                        ui.horizontal_wrapped(|ui| {
                            if ui.button(format!("Take {}", n.name)).clicked() {
                                out = self.take(atlas, n.edit.clone());
                            }
                            ui.label(
                                RichText::new(crate::words::plain(&n.fact))
                                    .size(t.small)
                                    .color(t.dim),
                            );
                        });
                    }
                }
                ui.separator();
                ui.label(
                    RichText::new("prototype · for reading only, never a header's")
                        .size(t.small)
                        .color(t.muted),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("returns").color(t.muted));
                    field(ui, "returns", &mut self.returns, "label-returns");
                });
                let mut remove = None;
                // ATL-55.7: one under the other, in the evidence column's width.
                for (k, (ty, name)) in self.params.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("parameter {}", k + 1)).color(t.muted));
                        if ui.small_button("remove").clicked() {
                            remove = Some(k);
                        }
                    });
                    field(
                        ui,
                        &format!("parameter {} type", k + 1),
                        ty,
                        &format!("label-param-type-{k}"),
                    );
                    field(
                        ui,
                        &format!("parameter {} name", k + 1),
                        name,
                        &format!("label-param-name-{k}"),
                    );
                }
                if let Some(k) = remove {
                    self.params.remove(k);
                }
                let ceiling = internal.as_ref().ok().and_then(|i| i.ceiling);
                let room = ceiling.is_none_or(|c| self.params.len() < c as usize);
                if ui
                    .add_enabled(room, egui::Button::new("+ parameter"))
                    .clicked()
                {
                    self.params.push((String::new(), String::new()));
                }
                if let Ok(i) = &internal {
                    ui.label(
                        RichText::new(crate::words::plain(&i.measured))
                            .size(t.small)
                            .color(t.dim),
                    );
                }
                refused(ui, t, &self.refusal, Some("prototype"));
                self.source.ui(ui, t);
                refused(ui, t, &self.refusal, None);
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

    /// A name proposed, taken as its own edit.
    fn take(&mut self, atlas: &mut dyn Atlas, edit: Edit) -> Outcome {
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
            prototype: self.prototype(),
        };
        self.take(atlas, edit)
    }
}
