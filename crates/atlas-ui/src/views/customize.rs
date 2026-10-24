//! Rename or retype (board `Local`, ATL-55.7): a local's name and type in the EditPanel, the type
//! from quick picks or a new structure of the image made in place, the source as one line with
//! "change" opening the source panel in its place (ATL-55.14). The pending name and type are tried on the
//! decompiler as they are typed, so a refusal arrives beside its field before Apply, and the C
//! they would make is the code view's preview. Apply writes the name, the type and the source in
//! one command.

use egui::{Id, Ui};

use atlas_api::{
    Atlas, CodeLine, Command, CustomizeForm, CustomizeLocal, Edit, FormFor, Part, Refusal,
    Revision, Source, Storage, TrialAsk,
};

use crate::atoms::Refusal as FieldRefusal;
use crate::blocks::{EditPanel, PanelAction, PanelField, PanelPart, SourceRow};
use crate::components::{source_words, Ask, SourceChoice};
use crate::theme::Destination;
use crate::LineAt;

/// The quick pick that makes a new structure of the image.
pub const NEW_STRUCTURE: &str = "a structure…";
/// The button of the box that makes it.
pub const MAKE_IT: &str = "Make it and use it";
/// What a refused panel says of what it left (board `Local`).
pub const KEPT: &str = "What you typed is kept. The code is unchanged.";

/// The types offered as quick picks, where the form offers them (board `Local`).
const PICKS: &[&str] = &[
    "int32_t", "uint32_t", "int64_t", "uint64_t", "size_t", "char *", "void *",
];

pub struct Customize {
    pub form: CustomizeForm,
    /// The revision the form was read at: the command is made against it.
    pub against: Revision,
    pub name: String,
    /// The type as typed, an array's count after it (`char [16]`).
    pub ty: String,
    /// The source: the line the form offers, or the pick kept from the source panel.
    pub source: SourceChoice,
    /// A new structure of the image being made: its name and size.
    pub structure: Option<(String, String)>,
    pub refusal: Option<Refusal>,
    trial: Option<(Revision, TrialAsk, Result<Vec<CodeLine>, Refusal>)>,
}

/// What the panel asks of the view once it is drawn.
pub enum Outcome {
    Open,
    Close,
    Applied(String),
    /// Name one value's "name all at once": the split of its variable asked for instead.
    SplitAll,
}

/// `T [n]` as `T` and `n`; any other type as itself.
fn split_array(ty: &str) -> (String, Option<u32>) {
    if let Some((element, n)) = ty.trim().strip_suffix(']').and_then(|t| t.rsplit_once('[')) {
        if let Ok(n) = n.trim().parse() {
            return (element.trim().into(), Some(n));
        }
    }
    (ty.trim().into(), None)
}

/// A refusal's words, where it is about `field` (or about no field, for `None`).
fn about(r: &Refusal, field: Option<&str>) -> Option<String> {
    match r {
        Refusal::Refused { field: f, why } if f.as_deref() == field => {
            Some(crate::words::plain(why))
        }
        Refusal::Refused { .. } => None,
        Refusal::Loading => None,
        other if field.is_none() => Some(crate::words::refusal(other)),
        _ => None,
    }
}

/// What a local is, in a sentence (board `Local`): where it lives, what the compiler made it, how
/// many lines use it.
pub fn local_words(form: &CustomizeForm) -> String {
    let mut out = match &form.local.storage {
        Storage::Register { at, .. } => {
            format!("A local variable in a register, first written at {at}.")
        }
        Storage::Stack { offset } => format!("A local variable on the stack, at {offset}."),
    };
    if let Some(role) = &form.role {
        out.push_str(&format!(" The compiler made it: {role}."));
    }
    match form.uses.len() {
        0 => {}
        1 => out.push_str(" Used on 1 line."),
        n => out.push_str(&format!(" Used on {n} lines.")),
    }
    out
}

impl Customize {
    pub fn new(form: CustomizeForm, against: Revision) -> Customize {
        let ty = match form.array {
            Some(n) => format!("{} [{n}]", form.ty),
            None => form.ty.clone(),
        };
        Customize {
            against,
            name: form.name.clone(),
            ty,
            source: SourceChoice::new(
                FormFor::Local {
                    local: form.local.clone(),
                    part: Part::Name,
                },
                Some(form.source.clone()),
            ),
            structure: None,
            refusal: None,
            trial: None,
            form,
        }
    }

    fn form_declared(&self) -> String {
        match self.form.array {
            Some(n) => format!("{} [{n}]", self.form.ty),
            None => self.form.ty.clone(),
        }
    }

    /// Whether what is typed differs from the local as it is: an edit is pending.
    pub fn pending(&self) -> bool {
        self.name.trim() != self.form.name || self.ty.trim() != self.form_declared()
    }

    /// The C the pending name and type make, where the decompiler tried them.
    pub fn tried(&self) -> Option<&Result<Vec<CodeLine>, Refusal>> {
        self.trial
            .as_ref()
            .filter(|_| self.pending())
            .map(|(_, _, a)| a)
            .filter(|a| !crate::cache::loading(a))
    }

    /// The source the panel writes: the pick kept from the source panel, else the line.
    fn source(&self) -> Result<Source, Refusal> {
        self.source.source().map(|(s, _)| s)
    }

    /// The pending name and type tried on the decompiler, once per value and revision.
    fn try_it(&mut self, atlas: &dyn Atlas) {
        if !self.pending() {
            return;
        }
        let ask = TrialAsk::Local {
            local: self.form.local.clone(),
            name: self.name.trim().to_string(),
            ty: self.ty.trim().to_string(),
        };
        let rev = atlas.revision();
        let fresh = matches!(&self.trial, Some((r, a, t)) if *r == rev && *a == ask && !crate::cache::loading(t));
        if !fresh {
            let (answer, at) = crate::cache::answered(rev, || atlas.trial(rev, &ask));
            self.trial = Some((at, ask, answer));
        }
    }

    /// The refusal of a field: the last command's, else the trial's (live, before Apply).
    fn refused(&self, field: &str) -> Option<String> {
        if let Some(why) = self.refusal.as_ref().and_then(|r| about(r, Some(field))) {
            return Some(why);
        }
        match self.tried() {
            Some(Err(r)) => about(r, Some(field)),
            _ => None,
        }
    }

    pub fn ui(
        &mut self,
        ui: &mut Ui,
        atlas: &mut dyn Atlas,
        line: Option<&LineAt>,
        changes: Option<&str>,
    ) -> Outcome {
        self.try_it(atlas);
        // ATL-55.14: the source panel in the panel's place while it is open.
        let ask = Ask {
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
        let title = format!("Rename or retype {}", self.form.name);
        let about_words = local_words(&self.form);
        let name_refused = self.refused("name");
        let type_refused = self.refused("type").or_else(|| self.refused("array"));
        let general = self
            .refusal
            .as_ref()
            .and_then(|r| about(r, None))
            .or_else(|| match self.tried() {
                Some(Err(r)) => about(r, None),
                _ => None,
            });
        let mut picks: Vec<String> = vec![self.form.ty.clone()];
        for p in PICKS {
            if picks.len() >= 5 {
                break;
            }
            if !picks.iter().any(|x| x == p)
                && (self.form.types.iter().any(|x| x == p) || self.form.types.is_empty())
            {
                picks.push(p.to_string());
            }
        }
        let chosen = picks.iter().position(|p| *p == self.ty.trim());
        let mut parts = vec![
            PanelPart::Field(
                PanelField::new("name", "name", &self.name)
                    .current(true)
                    .refusal(
                        name_refused
                            .as_deref()
                            .map(|text| FieldRefusal { text, fixes: &[] }),
                    ),
            ),
            PanelPart::Field(
                PanelField::new("type", "type", &self.ty).refusal(
                    type_refused
                        .as_deref()
                        .map(|text| FieldRefusal { text, fixes: &[] }),
                ),
            ),
            PanelPart::Picks {
                key: "picks",
                options: picks.iter().map(|s| s.as_str()).collect(),
                chosen,
                more: Some(NEW_STRUCTURE),
            },
        ];
        let new_title = match &self.structure {
            Some((n, _)) if !n.trim().is_empty() => format!("{} does not exist yet", n.trim()),
            _ => "A new structure of this image".to_string(),
        };
        if let Some((name, size)) = &self.structure {
            parts.push(PanelPart::New {
                key: "make",
                title: &new_title,
                fields: vec![
                    PanelField::new("structure", "structure", name),
                    PanelField::new("bytes", "size", size)
                        .width(72.0)
                        .note("bytes"),
                ],
                text: "It starts as bytes without names. Name its fields here as you meet them in the code, or later in Module state.",
                button: MAKE_IT,
            });
        }
        let refused = name_refused.is_some() || type_refused.is_some() || general.is_some();
        if let Some(g) = &general {
            parts.push(PanelPart::Refused(g));
        }
        if refused {
            parts.push(PanelPart::Text(KEPT));
        }
        let why_not = if name_refused.is_some() {
            Some("fix the name first")
        } else if type_refused.is_some() {
            Some("pick a type that fits")
        } else {
            None
        };
        let (kind, source_text, open) = source_words(&self.source);
        let source = SourceRow {
            kind,
            text: &source_text,
            required: true,
            open,
        };
        let id = Id::new(("customize", &self.form.local));
        let action = EditPanel::new(id, &title, Destination::Reading)
            .about(Some(&about_words))
            .parts(parts)
            .source(Some(source))
            .apply("Apply", why_not)
            .changed(changes.filter(|_| self.pending()))
            .show(ui);
        match action {
            Some(PanelAction::Edited(k, text)) => {
                match k.as_str() {
                    "name" => self.name = text,
                    "type" => self.ty = text,
                    "structure" => {
                        if let Some(s) = &mut self.structure {
                            s.0 = text;
                        }
                    }
                    "bytes" => {
                        if let Some(s) = &mut self.structure {
                            s.1 = text;
                        }
                    }
                    _ => {}
                }
                self.refusal = None;
                Outcome::Open
            }
            Some(PanelAction::Picked(_, k)) => {
                if let Some(p) = picks.get(k) {
                    self.ty = p.clone();
                    self.refusal = None;
                }
                Outcome::Open
            }
            Some(PanelAction::More(_)) => {
                self.structure.get_or_insert_with(|| {
                    let size = match &self.form.local.storage {
                        Storage::Stack { .. } => String::new(),
                        Storage::Register { .. } => "8".into(),
                    };
                    (String::new(), size)
                });
                Outcome::Open
            }
            Some(PanelAction::Link(k)) if k == "make" => {
                self.make_structure(atlas);
                Outcome::Open
            }
            Some(PanelAction::ChangeSource) => {
                // The form's line: the name's, or the type's where only the type changes.
                let part = if self.name.trim() == self.form.name
                    && self.ty.trim() != self.form_declared()
                {
                    Part::Type
                } else {
                    Part::Name
                };
                let of = FormFor::Local {
                    local: self.form.local.clone(),
                    part,
                };
                self.source.about(of, Some(self.form.source.clone()));
                self.source.toggle();
                Outcome::Open
            }
            Some(PanelAction::Apply) if why_not.is_none() => self.apply(atlas),
            Some(PanelAction::Cancel) => Outcome::Close,
            _ => Outcome::Open,
        }
    }

    /// A new structure of the image: its name and size, made with the panel's source; the local
    /// is then typed as it.
    fn make_structure(&mut self, atlas: &mut dyn Atlas) {
        let Some((name, size)) = &self.structure else {
            return;
        };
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

    fn apply(&mut self, atlas: &mut dyn Atlas) -> Outcome {
        let (ty, array) = split_array(&self.ty);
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
                ty,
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

type TrialAnswer = (Revision, TrialAsk, Result<Vec<CodeLine>, Refusal>);

/// One pending answer per revision and value; `Loading` is asked again on the next frame.
#[derive(Default)]
pub(crate) struct PendingTrial(std::cell::RefCell<Option<TrialAnswer>>);

impl PendingTrial {
    pub(crate) fn read(&self, atlas: &dyn Atlas, ask: TrialAsk) -> Result<Vec<CodeLine>, Refusal> {
        let rev = atlas.revision();
        let mut kept = self.0.borrow_mut();
        if let Some((at, old, answer)) = kept.as_ref() {
            if *at == rev && *old == ask && !crate::cache::loading(answer) {
                return answer.clone();
            }
        }
        let (answer, at) = crate::cache::answered(rev, || atlas.trial(rev, &ask));
        *kept = Some((at, ask, answer.clone()));
        answer
    }
}

pub(crate) fn trial_refusal(ui: &mut Ui, trial: Option<Result<Vec<CodeLine>, Refusal>>) {
    if let Some(Err(r)) = trial.filter(|a| !crate::cache::loading(a)) {
        crate::blocks::Refused::new(&crate::words::refusal(&r)).show(ui);
    }
}

/// A trial keeps using the offered reading while its source panel is open. Apply still needs
/// the panel closed and its source kept; nothing of a trial's source is saved.
pub(crate) fn trial_source(choice: &SourceChoice) -> Result<Source, Refusal> {
    choice.source().map(|(source, _)| source).or_else(|r| {
        choice
            .offered
            .as_ref()
            .map(|line| line.pick.clone())
            .ok_or(r)
    })
}
