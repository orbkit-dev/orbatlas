//! Name it (ATL-16): the dialog of a global of the C. It asks first what the datum is: a single
//! variable (its width at the address, the object's own size where an export or an import gives
//! one), which takes a name and a type only; or a field of a structure over the measured candidate
//! range, which the dialog says is inferred from the accesses around it and lets a person change.
//! An object the image exports or imports is named in names/ by its NID, any other datum in
//! annotations/ (decision-38). ATL-40: or an instance of a structure the image's annotations/ has
//! already, picked from them, its size and fields the structure's, the variable its own name, an
//! array of a count of them. The accesses are listed folded, with their count.

use egui::{Id, Ui};

use atlas_api::{
    Atlas, Command, Edit, FormFor, FunctionId, GlobalProposal, Part, Refusal, Revision,
};

use super::customize::Outcome;
use crate::components::pointer_type::Asked;
use crate::components::SourceChoice;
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
    /// Where the structure starts and ends asked to be changed: its fields shown.
    pub range_open: bool,
    /// Every measured access shown.
    pub accesses_open: bool,
    /// The type a pointer to a structure of the image, picked or made (owner, 2026-10-16).
    pub pointer: crate::components::pointer_type::PointerType,
    /// The structure Apply makes with the variable, while it is applied.
    making: Option<atlas_api::NewStructure>,
    trial: super::customize::PendingTrial,
}

/// The keys of the Take links, one per name proposed.
const TAKE_KEYS: &[&str] = &["take:0", "take:1", "take:2", "take:3", "take:4", "take:5"];

/// The dialog's title (section 3: Name it is Name…).
/// What an exported object's panel says of the header (board `Global`, decision-19).
pub const IN_THE_HEADER: &str = "The header declares it:";
pub const NOT_IN_THE_HEADER: &str = "The header does not declare it:";
pub const NAME_TITLE: &str = "Name…";

/// The words of the dialog's button that opens the Structures view at the structure laid there.
pub const EDIT_THE_STRUCTURE: &str = "Edit the structure";

/// The panel's link that takes away the name a person gave the global, its bytes unnamed again.
pub const TAKE_THE_NAME_AWAY: &str = "Take the name away";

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
            // An instance laid here keeps its name where it is made one value.
            (None, None) => (
                p.instance
                    .as_ref()
                    .map(|i| i.name.clone())
                    .unwrap_or_default(),
                String::new(),
            ),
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
            range_open: false,
            accesses_open: false,
            pointer: Default::default(),
            making: None,
            trial: Default::default(),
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

    /// The panel (board `Global`, ATL-55.7): what the datum is, its fields by that answer, what
    /// is proposed and measured, the source, Apply.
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
            said: Some(self.name.trim().to_string()).filter(|n| !n.is_empty()),
        };
        if self
            .source
            .panel_ui(ui, &*atlas, &ask, self.refusal.as_ref(), line)
            .drawn()
        {
            return Outcome::Open;
        }
        let p = self.proposal.clone();
        let width = self.width();
        let (title, destination, about) = match &p.object {
            Some(o) => {
                let size = o.size.map_or_else(
                    || "Its size is not given".to_string(),
                    |s| format!("{s} bytes"),
                );
                let how = if o.imported {
                    "that this library takes from another, by its NID"
                } else {
                    "that this library exports, so other libraries can see them"
                };
                (
                    format!("Name the object at {:#x}", p.address),
                    crate::theme::Destination::Header,
                    format!("{size} {how}. Its NID is {}.", o.nid),
                )
            }
            None => {
                let named = p.variable.is_some() || p.structure.is_some();
                (
                    format!("Name the global at {:#x}", p.address),
                    crate::theme::Destination::Reading,
                    format!(
                        "{width} bytes of this library's own memory.{}",
                        if named {
                            ""
                        } else {
                            " No name covers them yet."
                        }
                    ),
                )
            }
        };
        let refused = |field: &str| -> Option<String> {
            match &self.refusal {
                Some(Refusal::Refused {
                    field: Some(f),
                    why,
                }) if f == field => Some(crate::words::plain(why)),
                _ => None,
            }
        };
        let general = match &self.refusal {
            Some(Refusal::Refused { field: Some(f), .. })
                if [
                    "name",
                    "type",
                    "structure",
                    "field",
                    "range",
                    "variable",
                    "at",
                    "source",
                ]
                .contains(&f.as_str()) =>
            {
                None
            }
            Some(r) => Some(crate::words::refusal(r)),
            None => None,
        };
        let r_name = refused("name");
        let r_type = refused("type");
        let r_structure = refused("structure");
        let r_field = refused("field");
        let r_range = refused("range");
        let r_variable = refused("variable");
        let r_at = refused("at");
        fn fr(r: &Option<String>) -> Option<FieldRefusal<'_>> {
            r.as_deref().map(|text| FieldRefusal { text, fixes: &[] })
        }
        // Owner, 2026-10-16: a variable's type the decompiler is told nothing of is kept, as
        // annotations/ keeps any type, and said before Apply, with what it can be instead.
        let untold = (self.kind == Kind::Variable && p.object.is_none())
            .then(|| atlas_api::held_type(&self.ty))
            .flatten()
            .filter(|held| {
                atlas
                    .type_card(
                        self.against,
                        &atlas_api::TypeAt {
                            function: self.function.clone(),
                            name: held.clone(),
                        },
                    )
                    .is_ok_and(|c| c.untold())
            })
            .map(|held| crate::words::untold_type(&held, &self.name, width));
        let pointer_words = {
            let names: Vec<String> = p.structures.iter().map(|s| s.name.clone()).collect();
            self.pointer.words(&self.ty, &names)
        };
        let any = !p.structures.is_empty() && p.instance.is_none();
        let kinds = [Kind::Variable, Kind::Field, Kind::Instance];
        let field_why = (!self.may_be_field()).then_some("an import lies in another library");
        let instance_why = if !self.may_be_field() {
            Some("an import lies in another library")
        } else if p.instance.is_some() {
            Some("one is laid here")
        } else if !any {
            Some("nothing for reading has a structure yet")
        } else {
            None
        };
        let mut parts: Vec<PanelPart<'_>> = Vec::new();
        // decision-19: what the library's header declares of an exported object.
        let header = p
            .object
            .as_ref()
            .and_then(|o| o.header.as_ref())
            .map(|h| match h {
                atlas_api::ObjectHeader::Declared { line } => {
                    format!(
                        "{IN_THE_HEADER} {}",
                        line.split(" /*").next().unwrap_or(line)
                    )
                }
                atlas_api::ObjectHeader::Out { why } => {
                    format!("{NOT_IN_THE_HEADER} {}", crate::words::plain(why))
                }
            });
        if let Some(h) = &header {
            parts.push(PanelPart::Text(h));
        }
        if p.object.is_none() {
            parts.push(PanelPart::Choice {
                key: "kind",
                title: "What is it?",
                options: vec![
                    ("A variable of its own", None),
                    ("A field of a structure", field_why),
                    ("One of several alike", instance_why),
                ],
                chosen: kinds.iter().position(|k| *k == self.kind).unwrap_or(0),
            });
        }
        // ATL-29: what the code does with it proposes, each taken in one edit.
        let takes: Vec<String> = p.names.iter().map(|n| format!("Take {}", n.name)).collect();
        let facts: Vec<String> = p
            .names
            .iter()
            .map(|n| crate::words::plain(&n.fact))
            .collect();
        let candidate = p
            .candidate
            .map(|(a, b)| format!("{a:#x} to {:#x}", b.saturating_sub(1)));
        let field_line = match self.offset() {
            Ok((start, _)) => format!(
                "This field is at +{:#x} and is {} bytes.",
                if start == p.start {
                    p.offset
                } else {
                    p.address - start
                },
                width
            ),
            Err(_) => format!("This field is at {:#x} and is {width} bytes.", p.address),
        };
        let said = match (&p.structure, p.candidate) {
            (Some(s), _) => format!("{s} is laid there by you."),
            (None, Some(_)) => String::new(),
            (None, None) => "No measured range holds it: the address alone.".to_string(),
        };
        let structure_rows: Vec<(String, String)> = p
            .structures
            .iter()
            .map(|s| {
                (
                    s.name.clone(),
                    format!("{} bytes, {} fields", s.size, s.fields),
                )
            })
            .collect();
        let count_note = "more than 1 makes an array";
        let pointer_lines: Vec<String> = p
            .pointer
            .iter()
            .map(|a| {
                let direction = match a.kind {
                    atlas_api::TouchKind::Read => "read",
                    atlas_api::TouchKind::Write => "write",
                    atlas_api::TouchKind::ReadWrite => "read/write",
                    _ => "access",
                };
                format!(
                    "{:+#x}, {} bytes: {direction} at {:#x} in fn_{:x}, \
                     after the load at {:#x}",
                    a.offset, a.width, a.at, a.function, a.loaded_at
                )
            })
            .collect();
        let observed = atlas_api::pointer_fields(&p.pointer);
        if !pointer_lines.is_empty() {
            parts.push(PanelPart::Proposal {
                name: "A pointer to a structure",
                why: "the code accesses the loaded value; neighbouring globals stay separate",
            });
            for line in &pointer_lines {
                parts.push(PanelPart::Text(line));
            }
            if let Err(why) = &observed {
                parts.push(PanelPart::Text(why));
            }
        }
        // ATL-29: what the code does with it proposes, whatever it is: each taken in one edit.
        if let Some(n) = p.names.first() {
            parts.push(PanelPart::Proposal {
                name: &n.name,
                why: &facts[0],
            });
        }
        for (k, label) in takes.iter().enumerate() {
            parts.push(PanelPart::Link {
                key: TAKE_KEYS[k.min(TAKE_KEYS.len() - 1)],
                text: label,
            });
        }
        match self.kind {
            Kind::Variable => {
                parts.push(PanelPart::Field(
                    PanelField::new("name", "name", &self.name)
                        .current(true)
                        .refusal(fr(&r_name)),
                ));
                parts.push(PanelPart::Field(
                    PanelField::new("type", "type", &self.ty)
                        .refusal(fr(&r_type))
                        .warning(untold.as_ref().map(|(t, w, _)| (t.as_str(), w.as_str()))),
                ));
                if let Some((_, _, Some(link))) = &untold {
                    parts.push(PanelPart::Link {
                        key: "untold-pointer",
                        text: link,
                    });
                }
                // A pointer's 8 bytes: a structure it points to, picked or made.
                if width == 8 && !p.object.as_ref().is_some_and(|o| o.imported) {
                    parts.extend(
                        self.pointer
                            .parts_observed(&pointer_words, observed.is_ok()),
                    );
                    if let Some(r) = &self.pointer.refused {
                        parts.push(PanelPart::Refused(r));
                    }
                }
            }
            Kind::Field => {
                if let Some(c) = &candidate {
                    parts.push(PanelPart::Proposal {
                        name: c,
                        why: "the accesses around it look like one structure",
                    });
                }
                if !said.is_empty() {
                    parts.push(PanelPart::Text(&said));
                }
                parts.push(PanelPart::Field(
                    PanelField::new("structure", "structure", &self.structure)
                        .refusal(fr(&r_structure)),
                ));
                parts.push(PanelPart::Field(
                    PanelField::new("variable", "variable", &self.variable)
                        .refusal(fr(&r_variable)),
                ));
                parts.push(PanelPart::Field(
                    PanelField::new("field", "this field", &self.field)
                        .current(true)
                        .accessible("field")
                        .refusal(fr(&r_field)),
                ));
                parts.push(PanelPart::Text(&field_line));
                if self.range_open || r_range.is_some() {
                    parts.push(PanelPart::Field(
                        PanelField::new("start", "starts", &self.start)
                            .accessible("start")
                            .refusal(fr(&r_range)),
                    ));
                    parts.push(PanelPart::Field(
                        PanelField::new("size", "bytes", &self.size)
                            .accessible("size")
                            .width(96.0),
                    ));
                } else {
                    parts.push(PanelPart::Link {
                        key: "range",
                        text: "change where the structure starts or ends",
                    });
                }
            }
            Kind::Instance => {
                parts.push(PanelPart::Options {
                    key: "of",
                    title: "It is a",
                    options: structure_rows
                        .iter()
                        .map(|(a, b)| (a.as_str(), b.as_str()))
                        .collect(),
                    chosen: p.structures.iter().position(|s| s.name == self.of),
                    more: None,
                });
                parts.push(PanelPart::Field(
                    PanelField::new("name", "name", &self.name)
                        .current(true)
                        .refusal(fr(&r_name)),
                ));
                parts.push(PanelPart::Field(
                    PanelField::new("count", "count", &self.count)
                        .width(96.0)
                        .note(count_note)
                        .refusal(fr(&r_at)),
                ));
                parts.push(PanelPart::Text(
                    "Its size and fields come from the structure. Only the variable gets a name.",
                ));
            }
        }
        // A name a person gave here taken away, the bytes unnamed again: one edit, one Undo.
        if p.object.is_none() && (p.variable.is_some() || p.instance.is_some()) {
            parts.push(PanelPart::Link {
                key: "unname",
                text: TAKE_THE_NAME_AWAY,
            });
        }
        // ATL-42: a structure laid here is edited whole in Structures.
        if p.structure.is_some() {
            parts.push(PanelPart::Link {
                key: "edit",
                text: EDIT_THE_STRUCTURE,
            });
        }
        // What is measured of the bytes the title names; the range around them, apart and said to
        // be that range's, where it holds more.
        let measured = match (measured_here(&p.here), p.accesses.first()) {
            (Some(m), _) => m,
            (None, Some(a)) => {
                let mut m = format!(
                    "{} {} of {} bytes, in {} at {:#x}",
                    p.access_count,
                    if p.access_count == 1 {
                        "access"
                    } else {
                        "accesses"
                    },
                    a.width.unwrap_or(width),
                    a.function,
                    a.at
                );
                if let Some(role) = &a.role {
                    m.push_str(&format!(" ({role})"));
                }
                m
            }
            (None, None) => format!("{} measured accesses", p.access_count),
        };
        parts.push(PanelPart::Measured(&measured));
        let around = (!p.here.is_empty() && p.access_count > p.here.len()).then(|| {
            format!(
                "In the range around them, [{:#x}, {:#x}): {} accesses",
                p.start,
                p.start + p.size,
                p.access_count
            )
        });
        if let Some(a) = &around {
            parts.push(PanelPart::Text(a));
        }
        // Every access measured, on demand.
        let accesses_link = format!(
            "{} every measured access ({})",
            if self.accesses_open { "▾" } else { "▸" },
            p.access_count
        );
        let lines: Vec<String> = p.accesses.iter().map(access_line).collect();
        let more = (p.access_count > p.accesses.len())
            .then(|| format!("and {} more", p.access_count - p.accesses.len()));
        if p.access_count > 1 {
            parts.push(PanelPart::Link {
                key: "accesses",
                text: &accesses_link,
            });
            if self.accesses_open {
                for l in &lines {
                    parts.push(PanelPart::Text(l));
                }
                if let Some(m) = &more {
                    parts.push(PanelPart::Text(m));
                }
            }
        }
        if let Some(g) = &general {
            parts.push(PanelPart::Refused(g));
        }
        let (kind, text, open) = crate::components::source_words(&self.source);
        let required = self.source.offered.is_none();
        let note = if required && destination == crate::theme::Destination::Header {
            Some("Because this reaches the header, there is no default source. Pick one before Apply.")
        } else {
            None
        };
        if let Some(n) = note {
            parts.push(PanelPart::Text(n));
        }
        let missing = self
            .source
            .source()
            .err()
            .map(|r| crate::words::refusal(&r));
        let why_not = missing.as_deref().filter(|_| required);
        let action = EditPanel::new(Id::new(("global-name-it", p.address)), &title, destination)
            .about(Some(&about))
            .parts(parts)
            .source(Some(SourceRow {
                kind,
                text: &text,
                required,
                open,
            }))
            .apply("Apply", why_not)
            .changed(changes)
            .show(ui);
        // The pointer's structure, picked or made with the variable.
        if let Some(a) = &action {
            let names: Vec<String> = p.structures.iter().map(|s| s.name.clone()).collect();
            match self.pointer.act(a, &mut self.ty, &names) {
                Asked::Not => {}
                Asked::Handled => {
                    self.refusal = None;
                    return Outcome::Open;
                }
                Asked::Make(_) if self.name.trim().is_empty() => {
                    self.pointer.refused = Some("name the variable first".into());
                    return Outcome::Open;
                }
                Asked::Make(mut s) => {
                    s.observed = observed.is_ok();
                    self.making = Some(s);
                    let out = self.apply(atlas);
                    self.making = None;
                    if !matches!(out, Outcome::Open) {
                        self.pointer.made();
                    }
                    return out;
                }
            }
        }
        match action {
            Some(PanelAction::Edited(k, text)) => {
                match k.as_str() {
                    "name" => self.name = text,
                    "type" => self.ty = text,
                    "structure" => self.structure = text,
                    "variable" => self.variable = text,
                    "field" => self.field = text,
                    "start" => self.start = text,
                    "size" => self.size = text,
                    "count" => self.count = text,
                    _ => {}
                }
                self.refusal = None;
                Outcome::Open
            }
            Some(PanelAction::Picked(k, i)) if k == "kind" => {
                self.kind = kinds[i.min(2)];
                Outcome::Open
            }
            Some(PanelAction::Picked(k, i)) if k == "of" => {
                if let Some(s) = p.structures.get(i) {
                    self.of = s.name.clone();
                }
                Outcome::Open
            }
            Some(PanelAction::Link(k)) if k == "accesses" => {
                self.accesses_open = !self.accesses_open;
                Outcome::Open
            }
            Some(PanelAction::Link(k)) if k == "range" => {
                self.range_open = true;
                Outcome::Open
            }
            Some(PanelAction::Link(k)) if k == "untold-pointer" => {
                if let Some(held) = atlas_api::held_type(&self.ty) {
                    self.ty = format!("struct {held} *");
                    self.refusal = None;
                }
                Outcome::Open
            }
            Some(PanelAction::Link(k)) if k == "unname" => self.unname(atlas),
            Some(PanelAction::Link(k)) if k == "edit" => {
                self.edit_structure = p.structure.clone();
                Outcome::Close
            }
            Some(PanelAction::Link(k)) => {
                let i = TAKE_KEYS.iter().position(|x| *x == k).unwrap_or(0);
                match p.names.get(i) {
                    Some(n) => match run(atlas, self.against, n.edit.clone()) {
                        Ok(m) => Outcome::Applied(m),
                        Err(r) => {
                            if let Refusal::Stale { now } = r {
                                self.against = now;
                            }
                            self.refusal = Some(r);
                            Outcome::Open
                        }
                    },
                    None => Outcome::Open,
                }
            }
            Some(PanelAction::ChangeSource) => {
                self.source.toggle();
                Outcome::Open
            }
            Some(PanelAction::Apply) if why_not.is_none() => self.apply(atlas),
            Some(PanelAction::Cancel) => Outcome::Close,
            _ => Outcome::Open,
        }
    }

    /// The name a person gave here taken away (an instance's at its first byte), its bytes
    /// unnamed again: one edit.
    fn unname(&mut self, atlas: &mut dyn Atlas) -> Outcome {
        let p = &self.proposal;
        let at = p.instance.as_ref().map_or(p.address, |i| i.at);
        let source = match self.source.source() {
            Ok((s, _)) => s,
            Err(r) => {
                self.refusal = Some(r);
                return Outcome::Open;
            }
        };
        let edit = Edit::GlobalVariable {
            function: self.function.clone(),
            at,
            size: self.width(),
            name: String::new(),
            ty: None,
            source,
            structure: None,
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

    /// The same pending choices as Apply, read as C without keeping them.
    pub(crate) fn tried(
        &self,
        atlas: &dyn Atlas,
    ) -> Option<Result<Vec<atlas_api::CodeLine>, Refusal>> {
        if self.name.trim().is_empty()
            && self.field.trim().is_empty()
            && self.variable.trim().is_empty()
            && self.structure.trim().is_empty()
        {
            return None;
        }
        // The trial's reading is never saved or picked for Apply. A header name can be seen
        // before its source is chosen, just as a local's trial needs no source.
        let source = match super::customize::trial_source(&self.source).or_else(|refusal| {
            let c = atlas.function_c(atlas.revision(), &self.function)?;
            let image = c.image.ok_or(refusal)?;
            Ok(atlas_api::Source::Reading {
                corpus: None,
                image,
                at: format!("{:#x}", c.address),
            })
        }) {
            Ok(source) => source,
            Err(r) => return Some(Err(r)),
        };
        let size = self.pending_size(atlas);
        let edits = match self.edits(source, size) {
            Ok(edits) if edits.is_empty() => return None,
            Ok(edits) => edits,
            Err(r) => return Some(Err(r)),
        };
        Some(self.trial.read(
            atlas,
            atlas_api::TrialAsk::Edits {
                function: self.function.clone(),
                edit: Box::new(Edit::Batch {
                    edits: edits.into_iter().map(|(_, e)| e).collect(),
                }),
            },
        ))
    }

    fn pending_size(&self, atlas: &dyn Atlas) -> u64 {
        let ty = self.ty.trim();
        (!ty.is_empty())
            .then(|| {
                atlas.field_type_size(
                    self.against,
                    &atlas_api::TypeSizeAt {
                        function: self.function.clone(),
                        spelling: ty.to_string(),
                    },
                )
            })
            .and_then(|r| r.ok())
            .flatten()
            .filter(|n| *n > 0)
            .unwrap_or_else(|| self.width())
    }

    fn apply(&mut self, atlas: &mut dyn Atlas) -> Outcome {
        let source = match self.source.source() {
            Ok((s, _)) => s,
            Err(r) => {
                self.refusal = Some(r);
                return Outcome::Open;
            }
        };
        // A variable covers the bytes its type's size gives, where the image can say it (as Module
        // state's field panel sizes a field): `uint8_t` one byte, whatever range the panel offers;
        // the panel's range is the extent only of a variable with no type, or of one whose size
        // the image cannot say.
        let size = self.pending_size(atlas);
        let edits = match self.edits(source, size) {
            Ok(e) => e,
            Err(r) => {
                self.refusal = Some(r);
                return Outcome::Open;
            }
        };
        if edits.is_empty() {
            return Outcome::Close;
        }
        let field = edits[0].0;
        let edit = match edits.as_slice() {
            [(_, edit)] => edit.clone(),
            _ => Edit::Batch {
                edits: edits.into_iter().map(|(_, edit)| edit).collect(),
            },
        };
        match run(atlas, self.against, edit) {
            Ok(message) => Outcome::Applied(message),
            Err(r) => {
                if let Refusal::Stale { now } = r {
                    self.against = now;
                }
                self.refusal = Some(match r {
                    Refusal::Refused { field: f, why } => Refusal::Refused {
                        field: Some(f.unwrap_or(field.into())),
                        why,
                    },
                    other => other,
                });
                Outcome::Open
            }
        }
    }

    /// The edits Apply makes, each with the field a refusal of it is shown beside: a variable's
    /// name and type (`size` the bytes the variable covers), else the structure over the range and
    /// then its field.
    fn edits(
        &self,
        source: atlas_api::Source,
        size: u64,
    ) -> Result<Vec<(&'static str, Edit)>, Refusal> {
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
                    structure: self.making.clone(),
                    source,
                },
            )),
            // Its name and its type in one edit, one Undo; an instance laid here made one value.
            (Kind::Variable, None) => {
                let now = p.variable.as_ref();
                let typed = now.and_then(|v| v.ty.as_deref()).unwrap_or("");
                let same = now.is_some_and(|v| v.name == name) && ty == typed;
                let named = now.is_some() || p.instance.is_some();
                if self.making.is_some() || !(same || (name.is_empty() && !named)) {
                    out.push((
                        "name",
                        Edit::GlobalVariable {
                            function,
                            at: p.address,
                            size,
                            name: name.into(),
                            ty: Some(ty.to_string()).filter(|t| !t.is_empty()),
                            source,
                            structure: self.making.clone(),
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

/// A measured access as the dialog lists it, with what the compiler made it where it did (ATL-24):
/// `read +0 8B in sceKernelGetProcessTime at 0x14d69 · stack protector`.
/// What is measured of the bytes a panel names, from every access touching them: how many, by
/// width (an access alone in its width said with its kind and instruction), and the first of them
/// (`6 accesses: 5 of 1 byte, 1 write of 2 bytes at 0x1209; first a read in fn_cf0 at 0xd06`).
/// `None` where none touches them.
pub fn measured_here(here: &[atlas_api::Access]) -> Option<String> {
    let first = here.first()?;
    let bytes = |w: u64| format!("{w} byte{}", if w == 1 { "" } else { "s" });
    let role = |a: &atlas_api::Access| a.role.as_ref().map_or(String::new(), |r| format!(" ({r})"));
    if let [a] = here {
        return Some(format!(
            "1 {}{}, in {} at {:#x}{}",
            a.access,
            a.width
                .map_or(String::new(), |w| format!(" of {}", bytes(w))),
            a.function,
            a.at,
            role(a)
        ));
    }
    let mut widths: Vec<Option<u64>> = here.iter().map(|a| a.width).collect();
    widths.sort_unstable();
    widths.dedup();
    let groups: Vec<String> = widths
        .iter()
        .map(|w| {
            let of: Vec<&atlas_api::Access> = here.iter().filter(|a| a.width == *w).collect();
            match (of.as_slice(), w) {
                ([a], Some(w)) => format!("1 {} of {} at {:#x}", a.access, bytes(*w), a.at),
                ([a], None) => format!("1 taking its address at {:#x}", a.at),
                (_, Some(w)) => format!("{} of {}", of.len(), bytes(*w)),
                (_, None) => format!("{} taking its address", of.len()),
            }
        })
        .collect();
    Some(format!(
        "{} accesses: {}; first a {} in {} at {:#x}{}",
        here.len(),
        groups.join(", "),
        first.access,
        first.function,
        first.at,
        role(first)
    ))
}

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
