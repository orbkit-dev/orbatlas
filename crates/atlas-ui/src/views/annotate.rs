//! Two dialogs of the code view's menu (ATL-2.4): one value of a merged variable named alone
//! (ps4-abi ABI-156), and a name for an unexported function start a call leads to
//! (`fn_<address>`, ATL-5.10.2); a global's is [`super::global`]'s (ATL-16). Each writes annotations/ with the
//! source it is offered as one line, "change" opening the one source form for its subject
//! (ATL-2.9), and keeps a refusal beside the field it is about.

use egui::{Id, Ui};

use atlas_api::{
    Atlas, Command, CustomizeForm, Edit, FormFor, FunctionId, Internal, InternalPrototype, LocalId,
    MergedValue, Param, Part, Refusal, Revision,
};

use super::customize::Outcome;
use crate::components::{source_words, SourceChoice};
use crate::LineAt;

/// The panel's title, the line over the prototype, and the link that adds a parameter.
pub const TITLE: &str = "Name this function";
pub const PROTOTYPE: &str = "Its prototype, for reading only: never a header's.";
pub const ADD_PARAMETER: &str = "+ parameter";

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
    trial: super::customize::PendingTrial,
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
            trial: Default::default(),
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
        super::customize::trial_refusal(ui, self.tried(atlas));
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
            required: true,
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

    pub(crate) fn tried(
        &self,
        atlas: &dyn Atlas,
    ) -> Option<Result<Vec<atlas_api::CodeLine>, Refusal>> {
        if self.name.trim().is_empty() {
            return None;
        }
        let storage = self.value.storage.clone()?;
        let source = match super::customize::trial_source(&self.source) {
            Ok(source) => source,
            Err(r) => return Some(Err(r)),
        };
        Some(self.trial.read(
            atlas,
            atlas_api::TrialAsk::Edits {
                function: self.function.clone(),
                edit: Box::new(Edit::Value {
                    function: self.function.clone(),
                    storage,
                    name: self.name.trim().into(),
                    source,
                }),
            },
        ))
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

/// The description for reading only, and the sources backing it.
pub fn description(ui: &mut Ui, description: &atlas_api::Description) {
    let tk = crate::theme::Tokens::of(ui.ctx());
    ui.add(
        egui::Label::new(
            egui::RichText::new(&description.text)
                .font(tk.font(tk.text.body))
                .color(tk.colour.bright),
        )
        .wrap(),
    );
    for source in &description.sources {
        ui.add(
            egui::Label::new(
                egui::RichText::new(&source.label)
                    .font(tk.font(tk.text.small))
                    .color(tk.colour.soft),
            )
            .wrap(),
        )
        .on_hover_text(&source.text);
    }
}

/// Name this function: its name, prototype and description in annotations/, in one edit.
pub struct LabelDialog {
    pub description: String,
    was_description: String,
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
            description: String::new(),
            was_description: String::new(),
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

    /// The unexported function itself, `fn_<address>` in the same library and image.
    pub fn internal_id(&self) -> FunctionId {
        let mut function = self.function.clone();
        function.function = format!("fn_{:x}", self.address);
        function
    }

    /// Its fields filled from what annotations/ holds, once, when the answer comes; fields typed
    /// in before it came are kept.
    fn fill(&mut self, i: &Internal) {
        if self.filled {
            return;
        }
        self.filled = true;
        self.was = i.prototype.clone();
        self.was_description = i
            .description
            .as_ref()
            .map(|d| d.text.clone())
            .unwrap_or_default();
        if self.description.is_empty() {
            self.description = self.was_description.clone();
        }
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

    /// The panel (ATL-55.13, board `Unnamed`'s label for reading only, drawn as the code's other
    /// edit panels): the name, the names its code's facts propose (each taken with Take, saying
    /// its fact), the prototype for reading only, the source, Apply and Cancel.
    pub fn ui(&mut self, ui: &mut Ui, atlas: &mut dyn Atlas, line: Option<&LineAt>) -> Outcome {
        use crate::atoms::Refusal as FieldRefusal;
        use crate::blocks::{EditPanel, PanelAction, PanelField, PanelPart, SourceRow};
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
        let callers = match &internal {
            Ok(i) if i.callers == 1 => ", called from 1 place in the image".to_string(),
            Ok(i) => format!(", called from {} places in the image", i.callers),
            Err(_) => String::new(),
        };
        let about = format!(
            "A start at {:#x} the image does not export{callers}.",
            self.address
        );
        let field_refused = |of: &str| match &self.refusal {
            Some(Refusal::Refused {
                field: Some(f),
                why,
            }) if f == of => Some(crate::words::plain(why)),
            _ => None,
        };
        let name_refused = field_refused("name");
        let prototype_refused = field_refused("prototype");
        let description_refused = field_refused("description");
        let general = match &self.refusal {
            Some(Refusal::Refused { field: Some(f), .. })
                if f == "name" || f == "prototype" || f == "description" =>
            {
                None
            }
            Some(r) => Some(crate::words::refusal(r)),
            None => None,
        };
        let names: Vec<(String, String, Edit)> = match &internal {
            Ok(i) => i
                .names
                .iter()
                .enumerate()
                .map(|(k, n)| (format!("take-{k}"), n.clone()))
                .map(|(k, n)| (k, crate::words::plain(&n.fact), n.edit))
                .collect(),
            Err(_) => Vec::new(),
        };
        let proposed: Vec<String> = match &internal {
            Ok(i) => i.names.iter().map(|n| n.name.clone()).collect(),
            Err(_) => Vec::new(),
        };
        let measured = internal
            .as_ref()
            .ok()
            .map(|i| crate::words::plain(&i.measured));
        let ceiling = internal.as_ref().ok().and_then(|i| i.ceiling);
        let room = ceiling.is_none_or(|c| self.params.len() < c as usize);
        let keys: Vec<[String; 5]> = (0..self.params.len())
            .map(|k| {
                [
                    format!("parameter {}", k + 1),
                    format!("param-type-{k}"),
                    format!("param-name-{k}"),
                    format!("parameter {} type", k + 1),
                    format!("parameter {} name", k + 1),
                ]
            })
            .collect();
        let removes: Vec<(String, String)> = (0..self.params.len())
            .map(|k| (format!("remove-{k}"), format!("remove parameter {}", k + 1)))
            .collect();
        let mut parts = vec![PanelPart::Field(
            PanelField::new("name", "name", &self.name)
                .current(true)
                .refusal(
                    name_refused
                        .as_deref()
                        .map(|text| FieldRefusal { text, fixes: &[] }),
                ),
        )];
        for ((key, why, _), name) in names.iter().zip(&proposed) {
            parts.push(PanelPart::Offer { key, name, why });
        }
        parts.push(PanelPart::Field(
            PanelField::new("description", "description", &self.description).refusal(
                description_refused
                    .as_deref()
                    .map(|text| FieldRefusal { text, fixes: &[] }),
            ),
        ));
        parts.push(PanelPart::Text(PROTOTYPE));
        parts.push(PanelPart::Field(PanelField::new(
            "returns",
            "returns",
            &self.returns,
        )));
        for (k, (ty, name)) in self.params.iter().enumerate() {
            let [title, ty_key, name_key, ty_label, name_label] = &keys[k];
            parts.push(PanelPart::Group {
                title,
                tag: None,
                text: "",
                fields: vec![
                    PanelField::new(ty_key, "type", ty).accessible(ty_label),
                    PanelField::new(name_key, "name", name).accessible(name_label),
                ],
                marked: false,
            });
            parts.push(PanelPart::Link {
                key: &removes[k].0,
                text: &removes[k].1,
            });
        }
        if room {
            parts.push(PanelPart::Link {
                key: "add",
                text: ADD_PARAMETER,
            });
        }
        if let Some(m) = &measured {
            parts.push(PanelPart::Measured(m));
        }
        if let Some(p) = &prototype_refused {
            parts.push(PanelPart::Refused(p));
        }
        if let Some(g) = &general {
            parts.push(PanelPart::Refused(g));
        }
        let (kind, text, open) = source_words(&self.source);
        let action = EditPanel::new(
            Id::new(("name-this-function", &self.function, self.address)),
            TITLE,
            crate::theme::Destination::Reading,
        )
        .about(Some(&about))
        .parts(parts)
        .source(Some(SourceRow {
            kind,
            text: &text,
            required: true,
            open,
        }))
        .show(ui);
        match action {
            Some(PanelAction::Edited(key, text)) => {
                match key.as_str() {
                    "name" => self.name = text,
                    "description" => self.description = text,
                    "returns" => self.returns = text,
                    k => {
                        let at = |p: &str| k.strip_prefix(p).and_then(|n| n.parse::<usize>().ok());
                        if let Some(p) = at("param-type-").and_then(|n| self.params.get_mut(n)) {
                            p.0 = text;
                        } else if let Some(p) =
                            at("param-name-").and_then(|n| self.params.get_mut(n))
                        {
                            p.1 = text;
                        }
                    }
                }
                self.refusal = None;
                Outcome::Open
            }
            Some(PanelAction::Link(k)) if k == "add" => {
                self.params.push((String::new(), String::new()));
                Outcome::Open
            }
            Some(PanelAction::Link(k)) => {
                if let Some(n) = k
                    .strip_prefix("remove-")
                    .and_then(|n| n.parse::<usize>().ok())
                {
                    if n < self.params.len() {
                        self.params.remove(n);
                    }
                    return Outcome::Open;
                }
                match names.into_iter().find(|(key, _, _)| *key == k) {
                    Some((_, _, edit)) => self.take(atlas, edit),
                    None => Outcome::Open,
                }
            }
            Some(PanelAction::ChangeSource) => {
                self.source.toggle();
                Outcome::Open
            }
            Some(PanelAction::Apply) => self.apply(atlas),
            Some(PanelAction::Cancel) => Outcome::Close,
            _ => Outcome::Open,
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
            description: (self.description.trim() != self.was_description)
                .then(|| self.description.trim().to_string()),
            function: self.function.clone(),
            address: self.address,
            name: self.name.trim().to_string(),
            source,
            prototype: self.prototype(),
        };
        self.take(atlas, edit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn internal_label_target_keeps_the_callers_image_with_base_control() {
        let base = FunctionId::base("libSynthetic", "inventedNid");
        let alternate = FunctionId::in_image(&base.library, &base.function, "alternate.sprx");
        let target = LabelDialog::new(alternate, 0x100, Revision(0)).internal_id();
        assert_eq!(
            target,
            FunctionId::in_image("libSynthetic", "fn_100", "alternate.sprx")
        );
        let control = LabelDialog::new(base, 0x100, Revision(0)).internal_id();
        assert_eq!(control, FunctionId::base("libSynthetic", "fn_100"));
        assert_ne!(target, control);
    }
}
