//! Module state (docs/ui/redesign.md 4, 6; boards `ModuleState` and `Ranges`, ATL-55.9): what the
//! image keeps in its own data, for reading only: its structures (moved here from Structures), the
//! globals a person named, the ranges the code touches that have no name yet, and those an
//! exported function hands out, which belong in a header. There is no order and no ready: the
//! tool's proposals are optional, Accept and Dismiss equal, a dismissed one the viewer's own until
//! a new measurement changes it (11.8). The material is the structure's or the range's bytes and
//! fields; the result is the C of a function that uses it, as it will read; a range asks one
//! question with three answers. Every change is one of atlas-api's commands.

use egui::{Id, RichText, Ui};

use atlas_api::{
    Atlas, Command, DiffKind, Edit, EditTrial, FieldProposal, FieldRow, FunctionId, ImageStructure,
    ImageStructures, Part, Range, RangeDetail, Refusal, Revision, Source, StructureAt,
    StructureChange, TrialOf, TypeSizeAt,
};

use super::function::{draw, Card, CardProposal};
use super::own::Own;
use super::structure_model as model;
use crate::atoms::Mark;
use crate::blocks::shell::column;
use crate::blocks::step_card::Tone;
use crate::blocks::token_menu::MenuItem;
use crate::blocks::{
    ByteAction, ByteMap, CardField, ChoiceAction, ChoiceCard, ChoiceCards, Columns, EditPanel,
    EvidenceColumn, EvidenceItem, FieldTable, FloatingPanel, MenuAside, MenuGroup, PanelAction,
    PanelField, PanelPart, Queue, QueueAction, QueueGroup, QueueRow, ResultPanel, RowMark,
    RowState, RowTone, SourceRow, Status, StepCardAction, StepList as StepListBlock, StepRow,
    TableAction, TokenMenu as MenuBlock,
};
use crate::components::pointer_type::Asked;
use crate::theme::{Destination, SourceKind, Tokens};
use crate::Selection;

/// What the queue says above its groups (board `ModuleState`).
pub const NOTE: &str =
    "No order and no \"ready\" here. Name things when it helps you read the code.";
/// The top bar's badge (board `ModuleState`).
pub const BADGE: &str = "reading aids: nothing here reaches a header";
/// The groups' notes (board `ModuleState`).
pub const UNNAMED_NOTE: &str =
    "Memory the code touches that has no name yet. Open one when you meet it in the code.";
pub const HEADER_NOTE: &str = "An exported function hands out a pointer into these, so callers \
                               see them. Each one has a single button: move it to Structures.";
/// The material's note under a structure's table (board `ModuleState`).
pub const TABLE_NOTE: &str = "Click a field to rename or retype it. A typed edit is recorded as \
                              your reading of the code unless you change the source.";
/// What the result says of a structure of the image (board `ModuleState`).
pub const NO_HEADER: &str = "No header line exists for this structure, and none will.";
/// Under the proposals (board `ModuleState`).
pub const DISMISSED_NOTE: &str =
    "A dismissed proposal stays dismissed. It comes back only if a new measurement changes it.";
/// The card where nothing is open (board `ModuleState`).
pub const NOTHING_OPEN: &str = "No open proposals";
pub const NOTHING_OPEN_WHY: &str = "There is no \"ready\" to reach here. Edit a field in the \
                                    table whenever the code tells you more; the C above follows.";
/// The button that moves a structure to Structures, and its card (board `Ranges`).
pub const MOVE: &str = "Move to Structures…";
pub const MOVE_IT: &str = "Move it to Structures";
pub const NOT_NOW: &str = "Not now";
/// After the move (board `Ranges`).
pub const OPEN_IN_STRUCTURES: &str = "Open in Structures";
/// The question a range asks, and its answers (board `Ranges`).
pub const WHAT_IS_IT: &str = "What is it?";
pub const ONE_STRUCTURE: &str = "One structure";
pub const TWO_THINGS: &str = "Two separate things";
pub const ONE_VALUE: &str = "A single value";
/// The field menu's items for a structure of the image.
pub const RENAME: &str = "Rename or retype…";
pub const SPLIT: &str = "Split it at…";
pub const JOIN: &str = "Join with the field after it";
pub const TAKE_AWAY: &str = "Take the name away";
/// A named global's buttons: its name and type changed in place, or its name taken away, its
/// bytes unnamed again (the code's Name… panel says the same, `global::TAKE_THE_NAME_AWAY`).
pub const RENAME_GLOBAL: &str = "Rename or retype the global…";
pub const UNNAME_GLOBAL: &str = "Take the global's name away";
/// A structure's buttons: renamed, or removed after a question.
pub const RENAME_STRUCTURE: &str = "Rename the structure…";
/// A structure's button that adds a field at an offset typed (owner, 2026-10-16).
pub const ADD_FIELD: &str = "Add a field…";
pub const REMOVE_STRUCTURE: &str = "Remove the structure…";
/// The question's buttons.
pub const REMOVE_IT: &str = "Remove it";
pub const KEEP_IT: &str = "Keep it";

/// What Module state works on: a structure of the image, a named global, or a range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    Structure(String),
    Global(u64),
    Range(u64, u64),
}

impl Item {
    /// Its key, as the queue's rows and the viewer's place say it.
    pub fn key(&self) -> String {
        match self {
            Item::Structure(n) => format!("structure:{n}"),
            Item::Global(at) => format!("global:{at:x}"),
            Item::Range(s, e) => format!("range:{s:x}-{e:x}"),
        }
    }

    fn of(key: &str) -> Option<Item> {
        let (kind, rest) = key.split_once(':')?;
        let hex = |s: &str| u64::from_str_radix(s, 16).ok();
        match kind {
            "structure" => Some(Item::Structure(rest.to_string())),
            "global" => hex(rest).map(Item::Global),
            "range" => {
                let (a, b) = rest.split_once('-')?;
                Some(Item::Range(hex(a)?, hex(b)?))
            }
            _ => None,
        }
    }
}

/// A range's answer: one structure (its name, the variable's), two things cut at an offset (each
/// named), or one value (its name).
#[derive(Default)]
struct Answer {
    chosen: usize,
    structure: String,
    variable: String,
    cut: String,
    first: String,
    second: String,
    value: String,
    refusal: Option<String>,
    /// The source the answer is written with: the reading the range offers, or the one source
    /// form, opened by "change".
    source: Option<crate::components::SourceChoice>,
}

/// A field of a structure being renamed or retyped, in the floating panel.
struct FieldPanel {
    old_name: Option<String>,
    structure: String,
    offset: u64,
    /// A field added (Add a field…): its offset as typed, else the row's.
    adding: Option<String>,
    size: String,
    name: String,
    ty: String,
    refusal: Option<Refusal>,
}

/// A named global being renamed or retyped, in the floating panel: where it is, its bytes, the
/// structure it is an instance of (`count` of them), and what is typed.
struct GlobalPanel {
    at: u64,
    size: u64,
    structure: Option<String>,
    count: u64,
    name: String,
    ty: String,
    refusal: Option<Refusal>,
    /// The type a pointer to a structure of the image, picked or made (owner, 2026-10-16).
    pointer: crate::components::pointer_type::PointerType,
}

/// A structure of the image being renamed, in the floating panel.
struct RenamePanel {
    structure: String,
    name: String,
    refusal: Option<Refusal>,
}

/// What a named global's buttons asked.
enum GlobalAct {
    Rename,
    Unname,
}

/// What a structure's buttons asked.
enum StructureAct {
    Rename,
    Remove,
    Add,
}

#[derive(Default)]
pub struct ModuleStateView {
    item: Option<Item>,
    /// A named global renamed or retyped in the floating panel.
    global_panel: Option<GlobalPanel>,
    /// A structure renamed in the floating panel.
    rename: Option<RenamePanel>,
    /// Remove the structure… asked: the question in the result, and why the last answer was
    /// refused.
    removing: Option<String>,
    remove_refused: Option<String>,
    /// The global shown, where a structure is shown as one of its instances.
    shown_global: Option<atlas_api::NamedGlobal>,
    /// What the global's buttons asked this frame.
    asked: Option<GlobalAct>,
    /// The proposal jumped to from the list, by its key.
    jumped: Option<String>,
    answer: Answer,
    panel: Option<FieldPanel>,
    /// A field's menu open: its row, at the pointer, whether it was drawn.
    menu: Option<(usize, egui::Pos2, bool)>,
    /// The move card asked for the structure shown ("Move to Structures…").
    moving: bool,
    /// Why the last Move it to Structures was refused (decision-18).
    move_refused: Option<String>,
    /// The structure before the last edit made here, and the revision that edit made: what the
    /// map, the table and the C mark green.
    before: Option<(Revision, ImageStructure)>,
    refused: Option<String>,
}

fn send(atlas: &mut dyn Atlas, edit: Edit) -> Result<(), Refusal> {
    let against = atlas.revision();
    atlas.command(Command { against, edit }).map(|_| ())
}

/// A proposal's key, as the viewer's own state keeps it dismissed: the structure, where, what it
/// proposes and the fact it rests on, so a new measurement makes it another.
pub fn dismissed_key(image: &str, structure: &str, p: &FieldProposal) -> String {
    format!(
        "dismissed:{image}:{structure}:{:#x}:{}:{}:{}:{}",
        p.offset,
        p.size,
        p.name,
        p.ty.clone().unwrap_or_default(),
        p.fact
    )
}

/// Every proposal of a structure's gaps, in offset order.
pub fn proposals(s: &ImageStructure) -> Vec<&FieldProposal> {
    let mut out: Vec<&FieldProposal> = s.rows.iter().flat_map(|r| &r.proposals).collect();
    out.sort_by_key(|p| (p.offset, p.ty.is_none()));
    out
}

/// A proposal in the card's words: the bytes, and what they look like; padding's, that nothing
/// touches them (ATL-59.21).
pub fn proposal_question(p: &FieldProposal) -> String {
    if p.padding.is_some() {
        return format!(
            "{} at +{:#x} {} never touched",
            bytes_words(p.size),
            p.offset,
            if p.size == 1 { "is" } else { "are" }
        );
    }
    let span = format!("Bytes +{:#x} to +{:#x}", p.offset, p.offset + p.size);
    match &p.ty {
        Some(t) if t.contains('[') => format!("{span} look like an array"),
        Some(_) => format!("{span} look like one value"),
        None => format!("{span} are one field"),
    }
}

/// What a proposal proposes, as the card shows it: `int32_t mib[10]`, `field_0x4`, `padding,
/// uint8_t pad_34[4]`.
pub fn proposal_value(p: &FieldProposal) -> String {
    let declared = match &p.ty {
        Some(t) => model::declaration(&t.replace(" [", "["), &p.name),
        None => p.name.clone(),
    };
    match p.padding {
        Some(_) => format!("padding, {declared}"),
        None => declared,
    }
}

/// A structure's size in words: `16 bytes`, or that none is given yet (owner, 2026-10-16).
pub fn size_words(size: u64, unknown: bool) -> String {
    match (unknown, size) {
        (true, 0) => "size not known yet".into(),
        (true, n) => format!("size not known yet, its fields reach {n} bytes"),
        (false, n) => format!("{n} bytes"),
    }
}

/// `4 bytes`, `1 byte`.
fn bytes_words(n: u64) -> String {
    match n {
        1 => "1 byte".into(),
        n => format!("{n} bytes"),
    }
}

/// Why padding is proposed (ATL-59.21), from what the backend says of it: no code touches the
/// bytes through any instance, and they only round where they begin up to the next multiple, the
/// structure's end or where its next field begins.
pub fn padding_why(s: &ImageStructure, p: &FieldProposal, align: u64) -> String {
    let end = p.offset + p.size;
    let through = match s.instances.len() {
        1 => format!("through {}", s.instances[0].name),
        n => format!("through any of its {n} instances"),
    };
    let to = if end == s.size {
        format!("the structure's {} bytes", s.size)
    } else {
        format!("+{end:#x}, where the next field begins")
    };
    format!(
        "No code touches them {through}. They only round +{:#x} up to {to}, a multiple of {align}.",
        p.offset
    )
}

/// Where padding's measurement was made: `instances at 0x58040 and 0x58078`.
fn instances_said(s: &ImageStructure) -> String {
    let at: Vec<String> = s.instances.iter().map(|i| format!("{:#x}", i.at)).collect();
    match at.as_slice() {
        [one] => format!("the instance at {one}"),
        [rest @ .., last] => format!("instances at {} and {last}", rest.join(", ")),
        [] => "no instance".into(),
    }
}

/// The step list's label of a proposal: `4 untouched bytes at +0x34` for padding (docs/ui/
/// redesign.md 12.5), else its bytes.
pub fn proposal_label(p: &FieldProposal) -> String {
    match p.padding {
        Some(_) => untouched_at(p),
        None => format!("Bytes +{:#x} to +{:#x}", p.offset, p.offset + p.size),
    }
}

/// Bytes no field claims (docs/ui/redesign.md 12.5: "untouched bytes", never "gap"): `4 untouched
/// bytes at +0x34`.
pub fn untouched_at(p: &FieldProposal) -> String {
    let n = match p.size {
        1 => "1 untouched byte".to_string(),
        n => format!("{n} untouched bytes"),
    };
    format!("{n} at +{:#x}", p.offset)
}

/// The card's buttons for a proposal: padding is marked, or its bytes left untouched.
pub const MARK_PADDING: &str = "Mark as padding";
pub const LEAVE_GAP: &str = "Leave them untouched";

impl ModuleStateView {
    /// Whether a panel that edits is open in the floating panel.
    pub fn editing(&self) -> bool {
        self.panel.is_some()
            || self.global_panel.is_some()
            || self.rename.is_some()
            || self
                .answer
                .source
                .as_ref()
                .is_some_and(crate::components::SourceChoice::is_open)
    }

    /// Shows `item` next.
    pub fn open(&mut self, item: Item) {
        self.item = Some(item);
        self.jumped = None;
        self.answer = Answer::default();
        self.panel = None;
        self.global_panel = None;
        self.rename = None;
        self.removing = None;
        self.remove_refused = None;
        self.menu = None;
        self.moving = false;
        self.move_refused = None;
        self.refused = None;
    }

    pub fn item(&self) -> Option<&Item> {
        self.item.as_ref()
    }

    /// Drawn into the workspace's columns; the rect of a panel drawn in the floating panel.
    #[allow(clippy::too_many_arguments)]
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        t: &Tokens,
        atlas: &mut dyn Atlas,
        sel: &mut Selection,
        own: &mut Own,
        cols: &Columns,
        strip: &mut dyn FnMut(&mut Ui),
    ) -> Option<egui::Rect> {
        let Some(library) = super::layouts::library(atlas, sel) else {
            column(ui, cols.material, |ui| {
                crate::views::quiet(ui, "no library");
            });
            return None;
        };
        let rev = atlas.revision();
        let image = sel
            .function
            .clone()
            .filter(|f| f.library == library)
            .or_else(|| super::layouts::image_of(atlas, &library));
        // A structure asked by name (a type card's Edit structure, Name it's Edit the structure):
        // shown here, as decomp is told it as `<name>_t`.
        if let Some(want) = sel.image_structure.take() {
            self.open(Item::Structure(want));
        }
        if let Some(r) = sel.range.take() {
            self.open(Item::Range(r.0, r.1));
        }
        let structures = image.as_ref().map(|f| atlas.image_structures(rev, f));
        let ranges = atlas.module_state(rev, &library);
        if let (Some(Item::Structure(want)), Some(Ok(l))) = (&self.item, &structures) {
            let mut name = want.as_str();
            while !l.structures.iter().any(|s| s.name == name) {
                match name.strip_suffix("_t") {
                    Some(n) => name = n,
                    None => break,
                }
            }
            if name != want && l.structures.iter().any(|s| s.name == name) {
                self.item = Some(Item::Structure(name.to_string()));
            }
        }
        if self.item.is_none() {
            self.item = first_item(structures.as_ref().and_then(|s| s.as_ref().ok()), &ranges);
        }
        // The queue.
        let mut pick = None;
        if let Some(q) = cols.queue {
            column(ui, q, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("module-state-list")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        pick = queue(ui, t, structures.as_ref(), &ranges, self.item.as_ref());
                    });
            });
        }
        let mut panel_at = None;
        let list = structures.as_ref().and_then(|s| s.as_ref().ok());
        self.shown_global = None;
        match self.item.clone() {
            Some(Item::Structure(name)) => {
                if let Some(f) = &image {
                    panel_at =
                        self.structure(ui, t, atlas, sel, own, cols, strip, f, &name, &ranges);
                }
            }
            Some(Item::Global(at)) => {
                let g = list.and_then(|s| s.globals.iter().find(|g| g.at == at).cloned());
                match (g, &image) {
                    (Some(g), Some(f)) => {
                        self.shown_global = Some(g.clone());
                        match &g.structure {
                            Some(st) => {
                                panel_at = self
                                    .structure(ui, t, atlas, sel, own, cols, strip, f, st, &ranges)
                            }
                            None => self.scalar(ui, t, cols, &g),
                        }
                        if let (Some(a), Some(l)) = (self.asked.take(), list) {
                            self.global_act(atlas, l, &g, a);
                        }
                    }
                    _ => {
                        column(ui, cols.material, |ui| {
                            crate::views::quiet(ui, "no such global");
                        });
                    }
                }
            }
            Some(Item::Range(s, e)) => {
                let range = ranges
                    .as_ref()
                    .ok()
                    .and_then(|r| r.iter().find(|r| r.start == s && r.end == e).cloned());
                if let (Some(range), Some(f)) = (range, &image) {
                    self.range(ui, atlas, sel, cols, strip, f, &library, &range);
                }
            }
            None => {
                column(ui, cols.material, |ui| {
                    crate::views::quiet(ui, "Nothing of this image's data is named or measured.");
                });
            }
        }
        // A named global renamed or retyped, floating over the columns.
        if self.global_panel.is_some() {
            if let Some(l) = list {
                let out =
                    FloatingPanel::new(crate::words::FLOATING_EDIT, cols.panel).show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("module-state-global-panel")
                            .auto_shrink([false, false])
                            .show(ui, |ui| self.global_panel(ui, atlas, l));
                    });
                panel_at = Some(out.rect);
                if out.closed {
                    self.global_panel = None;
                }
            }
        }
        if let Some(k) = pick.and_then(|k| Item::of(&k)) {
            self.open(k);
        }
        panel_at
    }

    /// What a named global's buttons asked: its panel opened, or its name taken away in one edit,
    /// its bytes unnamed again (then the first item is shown).
    fn global_act(
        &mut self,
        atlas: &mut dyn Atlas,
        list: &ImageStructures,
        g: &atlas_api::NamedGlobal,
        act: GlobalAct,
    ) {
        match act {
            GlobalAct::Rename => {
                self.panel = None;
                self.rename = None;
                self.global_panel = Some(GlobalPanel {
                    at: g.at,
                    size: g.size,
                    structure: g.structure.clone(),
                    count: g.count,
                    name: g.name.clone(),
                    ty: g
                        .ty
                        .clone()
                        .or_else(|| g.structure.clone())
                        .unwrap_or_default(),
                    refusal: None,
                    pointer: Default::default(),
                });
            }
            GlobalAct::Unname => {
                let edit = Edit::GlobalVariable {
                    function: list.function.clone(),
                    at: g.at,
                    size: g.size,
                    name: String::new(),
                    ty: None,
                    source: list.reading(g.at),
                    structure: None,
                };
                match send(atlas, edit) {
                    Ok(()) => {
                        self.open(Item::Global(g.at));
                        self.item = None;
                    }
                    Err(r) => self.refused = Some(crate::words::refusal(&r)),
                }
            }
        }
    }

    /// The edit a global's panel makes: an instance renamed, or placed of another structure of
    /// the image where the type names one (no pointer); else a variable of its own, named and
    /// typed in one edit, its bytes its type's where the image can size it.
    fn global_edit(
        p: &GlobalPanel,
        list: &ImageStructures,
        sized: Option<u64>,
        made: Option<atlas_api::NewStructure>,
    ) -> Edit {
        let ty = p.ty.trim();
        let bare = ty.strip_prefix("struct ").unwrap_or(ty).trim();
        let source = list.reading(p.at);
        let name = p.name.trim().to_string();
        if made.is_none() && !bare.contains('*') && list.structures.iter().any(|s| s.name == bare) {
            return Edit::GlobalInstance {
                function: list.function.clone(),
                at: p.at,
                structure: bare.to_string(),
                name,
                count: if p.structure.as_deref() == Some(bare) {
                    p.count
                } else {
                    1
                },
                source,
            };
        }
        Edit::GlobalVariable {
            function: list.function.clone(),
            at: p.at,
            size: sized.unwrap_or(p.size),
            name,
            ty: Some(ty.to_string()).filter(|t| !t.is_empty()),
            source,
            structure: made,
        }
    }

    /// Rename or retype a named global, in the floating panel: its name and its type (a structure
    /// of the image, or any type, `struct T *` a pointer to a structure named or not defined yet),
    /// its bytes from the type where the image can say, the source the reading of the image at it.
    fn global_panel(&mut self, ui: &mut Ui, atlas: &mut dyn Atlas, list: &ImageStructures) {
        let Some(p) = &mut self.global_panel else {
            return;
        };
        let rev = atlas.revision();
        let typed = p.ty.trim().to_string();
        let sized = (!typed.is_empty())
            .then(|| {
                atlas.field_type_size(
                    rev,
                    &TypeSizeAt {
                        function: list.function.clone(),
                        spelling: typed.clone(),
                    },
                )
            })
            .and_then(|r| r.ok())
            .flatten();
        let refused_at = |field: &str| match &p.refusal {
            Some(Refusal::Refused {
                field: Some(f),
                why,
            }) if f == field => Some(crate::words::plain(why)),
            _ => None,
        };
        let general = match &p.refusal {
            Some(Refusal::Refused { field: Some(f), .. }) if f == "name" || f == "type" => None,
            Some(r) => Some(crate::words::refusal(r)),
            None => None,
        };
        let name_refusal = refused_at("name");
        let type_refusal = refused_at("type");
        let bytes = match (sized, &p.structure) {
            (Some(n), _) => format!("{n} bytes, from its type."),
            (None, _) => format!("{} bytes.", p.size),
        };
        let mut parts = vec![
            PanelPart::Field(
                PanelField::new("name", "name", &p.name)
                    .current(true)
                    .refusal(
                        name_refusal
                            .as_deref()
                            .map(|text| crate::atoms::Refusal { text, fixes: &[] }),
                    ),
            ),
            PanelPart::Field(
                PanelField::new("type", "type", &p.ty).refusal(
                    type_refusal
                        .as_deref()
                        .map(|text| crate::atoms::Refusal { text, fixes: &[] }),
                ),
            ),
            PanelPart::Text(&bytes),
            PanelPart::Text(
                "A structure of this image as the type makes it an instance of it; any other \
                 type, a pointer among them (struct T *), makes it a variable of its own.",
            ),
        ];
        let names: Vec<String> = list.structures.iter().map(|s| s.name.clone()).collect();
        let pointer_words = p.pointer.words(&p.ty, &names);
        // A pointer's 8 bytes: a structure it points to, picked or made.
        if p.size == 8 {
            parts.extend(p.pointer.parts(&pointer_words));
        }
        if let Some(r) = &p.pointer.refused {
            parts.push(PanelPart::Refused(r));
        }
        if let Some(g) = &general {
            parts.push(PanelPart::Refused(g));
        }
        let source = list.reading(p.at);
        let source_text = format!("code you read, {}", crate::words::source_said(&source));
        let title = format!("Rename or retype {:#x}", p.at);
        let about = match &p.structure {
            Some(s) => format!("{}, an instance of {s}.", p.name),
            None => format!("{}, one value of this image.", p.name),
        };
        let why_not = p.name.trim().is_empty().then_some("needs a name");
        let action = EditPanel::new(
            Id::new(("module-state-global", p.at)),
            &title,
            Destination::Reading,
        )
        .about(Some(&about))
        .parts(parts)
        .source(Some(SourceRow {
            kind: Some(SourceKind::You),
            text: &source_text,
            required: false,
            open: false,
        }))
        .apply("Apply", why_not)
        .show(ui);
        // The pointer's structure, picked or made with the variable, in one edit.
        let action = match action.as_ref().map(|a| p.pointer.act(a, &mut p.ty, &names)) {
            Some(Asked::Handled) => {
                p.refusal = None;
                return;
            }
            Some(Asked::Make(_)) if why_not.is_some() => {
                p.pointer.refused = Some("name the global first".into());
                return;
            }
            Some(Asked::Make(s)) => {
                let edit = Self::global_edit(p, list, Some(8), Some(s));
                match send(atlas, edit) {
                    Ok(()) => self.global_panel = None,
                    Err(r) => p.refusal = Some(r),
                }
                return;
            }
            _ => action,
        };
        match action {
            Some(PanelAction::Edited(k, text)) => {
                match k.as_str() {
                    "name" => p.name = text,
                    _ => p.ty = text,
                }
                p.refusal = None;
            }
            Some(PanelAction::Apply) if why_not.is_none() => {
                let edit = Self::global_edit(p, list, sized, None);
                match send(atlas, edit) {
                    Ok(()) => self.global_panel = None,
                    Err(r) => p.refusal = Some(r),
                }
            }
            Some(PanelAction::Cancel) => self.global_panel = None,
            _ => {}
        }
    }

    /// Rename the structure, in the floating panel: its new name, every instance with it; the
    /// source the reading of the image at its first instance.
    fn rename_panel(&mut self, ui: &mut Ui, atlas: &mut dyn Atlas, s: &ImageStructure) {
        let Some(p) = &mut self.rename else { return };
        if p.structure != s.at.name {
            self.rename = None;
            return;
        }
        let refusal = p.refusal.as_ref().map(|r| match r {
            Refusal::Refused { why, .. } => crate::words::plain(why),
            other => crate::words::refusal(other),
        });
        let parts = vec![
            PanelPart::Field(
                PanelField::new("name", "name", &p.name)
                    .current(true)
                    .refusal(
                        refusal
                            .as_deref()
                            .map(|text| crate::atoms::Refusal { text, fixes: &[] }),
                    ),
            ),
            PanelPart::Link {
                key: "kind",
                text: if s.union {
                    "Make a structure"
                } else {
                    "Make a union"
                },
            },
        ];
        let source = s.reading(0, s.size);
        let source_text = format!("code you read, {}", crate::words::source_said(&source));
        let title = format!("Rename {}", s.at.name);
        let about = format!(
            "A structure of this image, {} bytes. {}",
            s.size,
            capitalised(&instances_said(s))
        );
        let why_not = p.name.trim().is_empty().then_some("needs a name");
        let action = EditPanel::new(
            Id::new(("module-state-rename", &s.at.name)),
            &title,
            Destination::Reading,
        )
        .about(Some(&about))
        .parts(parts)
        .source(Some(SourceRow {
            kind: Some(SourceKind::You),
            text: &source_text,
            required: false,
            open: false,
        }))
        .apply("Apply", why_not)
        .show(ui);
        match action {
            Some(PanelAction::Link(k)) if k == "kind" => {
                let edit = Edit::Restructure {
                    function: s.at.function.clone(),
                    structure: s.at.name.clone(),
                    change: StructureChange::Kind { union: !s.union },
                };
                match send(atlas, edit) {
                    Ok(()) => self.rename = None,
                    Err(r) => p.refusal = Some(r),
                }
            }

            Some(PanelAction::Edited(_, text)) => {
                p.name = text;
                p.refusal = None;
            }
            Some(PanelAction::Apply) if why_not.is_none() => {
                let name = p.name.trim().to_string();
                let edit = Edit::Restructure {
                    function: s.at.function.clone(),
                    structure: s.at.name.clone(),
                    change: StructureChange::Rename {
                        name: name.clone(),
                        source,
                    },
                };
                match send(atlas, edit) {
                    Ok(()) => {
                        self.rename = None;
                        if matches!(self.item, Some(Item::Structure(_))) {
                            self.item = Some(Item::Structure(name));
                        }
                    }
                    Err(r) => p.refusal = Some(r),
                }
            }
            Some(PanelAction::Cancel) => self.rename = None,
            _ => {}
        }
    }

    /// A structure of the image (board `ModuleState`): its bytes and fields, its instances, the
    /// C that uses it, its proposals.
    #[allow(clippy::too_many_arguments)]
    fn structure(
        &mut self,
        ui: &mut Ui,
        t: &Tokens,
        atlas: &mut dyn Atlas,
        sel: &mut Selection,
        own: &mut Own,
        cols: &Columns,
        strip: &mut dyn FnMut(&mut Ui),
        image: &FunctionId,
        name: &str,
        ranges: &Result<Vec<Range>, Refusal>,
    ) -> Option<egui::Rect> {
        let rev = atlas.revision();
        let at = StructureAt {
            function: image.clone(),
            name: name.to_string(),
        };
        let s = match atlas.image_structure(rev, &at) {
            Ok(s) => s,
            Err(r) => {
                column(ui, cols.material, |ui| {
                    crate::views::unread(ui, &r);
                });
                return None;
            }
        };
        let open: Vec<&FieldProposal> = proposals(&s)
            .into_iter()
            .filter(|p| {
                !own.dismissed
                    .contains(&dismissed_key(&s.image, &s.at.name, p))
            })
            .collect();
        let all = proposals(&s);
        let shown = self
            .jumped
            .as_ref()
            .and_then(|k| {
                all.iter()
                    .find(|p| dismissed_key(&s.image, &s.at.name, p) == *k)
                    .copied()
            })
            .or_else(|| open.first().copied());
        let span = shown.map(|p| (p.offset, p.offset + p.size));
        let before = self
            .before
            .as_ref()
            .filter(|(r, b)| *r == rev && b.at == s.at)
            .map(|(_, b)| b.clone());
        let changed = changed_spans(&s, before.as_ref());
        let user = s.users.first().cloned();
        let trial = match (shown, &user) {
            (Some(p), Some(u)) => Some(atlas.try_edits(
                rev,
                &EditTrial {
                    of: TrialOf::Code {
                        function: u.clone(),
                    },
                    edits: vec![p.edit.clone()],
                },
            )),
            _ => None,
        };
        // The material.
        let mut menu_at = None;
        let mut clicked_row = None;
        let mut move_asked = false;
        let mut structure_asked = None;
        let mut global_asked = None;
        let global = self.shown_global.clone();
        column(ui, cols.material, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("module-state-material")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let tk = Tokens::of(ui.ctx());
                    ui.spacing_mut().item_spacing.y = tk.space.card_gap;
                    // Shown as one of its instances: the global first, with its own buttons.
                    if let Some(g) = &global {
                        let what = format!(
                            "{} bytes at {:#x} · an instance of {}",
                            g.size, g.at, s.at.name
                        );
                        global_asked = global_line(ui, &g.name, &what);
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = tk.space.gap;
                        ui.label(
                            RichText::new(&s.at.name)
                                .font(tk.bold_in(ui.ctx(), tk.text.body))
                                .color(tk.colour.bright),
                        );
                        ui.label(
                            RichText::new(format!(
                                "{} · a {} for reading only{}",
                                size_words(s.size, s.size_unknown),
                                if s.union { "union" } else { "structure" },
                                match s.pointed_by.first() {
                                    Some(g) => format!(" · reached through {}", g.name),
                                    None => String::new(),
                                }
                            ))
                            .font(tk.font(tk.text.body))
                            .color(tk.colour.muted),
                        );
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = tk.space.gap;
                        let button = |ui: &mut Ui, label: &str| {
                            ui.add(
                                crate::atoms::Button::new(
                                    label,
                                    crate::atoms::ButtonKind::Secondary,
                                )
                                .small(),
                            )
                            .clicked()
                        };
                        if button(ui, MOVE) {
                            move_asked = true;
                        }
                        if button(ui, RENAME_STRUCTURE) {
                            structure_asked = Some(StructureAct::Rename);
                        }
                        if button(ui, REMOVE_STRUCTURE) {
                            structure_asked = Some(StructureAct::Remove);
                        }
                        if button(ui, ADD_FIELD) {
                            structure_asked = Some(StructureAct::Add);
                        }
                    });
                    let hint = match (span.is_some(), !changed.is_empty()) {
                        (true, true) => Some(
                            "Outlined: the bytes the open proposal is about. Green: changed by \
                             your last edit.",
                        ),
                        (true, false) => Some("Outlined: the bytes the open proposal is about."),
                        (false, true) => Some("Green: changed by your last edit."),
                        (false, false) => {
                            Some("Nothing is open. The layout below is what decomp is told.")
                        }
                    };
                    if let Some(h) = hint {
                        ui.label(
                            RichText::new(h)
                                .font(tk.font(tk.text.small))
                                .color(tk.colour.teal),
                        );
                    }
                    let cells = structure_cells(&s, span, &changed);
                    let spans: Vec<model::Span> = s
                        .rows
                        .iter()
                        .map(|r| (r.offset, r.offset + r.size))
                        .collect();
                    match ByteMap::new(&cells)
                        .legend(crate::blocks::byte_map::HEX)
                        .show(ui)
                    {
                        Some(ByteAction::Menu(b)) => {
                            let row = spans
                                .iter()
                                .position(|(a, e)| *a <= b as u64 && (b as u64) < *e);
                            let pos = ui.ctx().pointer_interact_pos().unwrap_or_default();
                            menu_at = row.map(|r| (r, pos));
                        }
                        Some(ByteAction::Clicked(b)) => {
                            clicked_row = spans
                                .iter()
                                .position(|(a, e)| *a <= b as u64 && (b as u64) < *e);
                        }
                        None => {}
                    }
                    let rows = structure_rows(&s, span, &changed);
                    match FieldTable::new(&rows).show(ui) {
                        Some(TableAction::Menu(i, pos)) => menu_at = Some((i, pos)),
                        Some(TableAction::Clicked(i)) => clicked_row = Some(i),
                        None => {}
                    }
                    if let Some(r) = &self.refused {
                        crate::blocks::Refused::new(r)
                            .note(crate::words::NOTHING_CHANGED)
                            .show(ui);
                    }
                    for f in s.faults.iter().filter(|f| f.field.is_none()) {
                        crate::blocks::Refused::new(&crate::words::plain(&f.message)).show(ui);
                    }
                    ui.add(
                        egui::Label::new(
                            RichText::new(TABLE_NOTE)
                                .font(tk.font(tk.text.small))
                                .color(tk.colour.muted),
                        )
                        .wrap(),
                    );
                    instances(ui, &s);
                });
        });
        if let Some(m) = menu_at {
            self.menu = Some((m.0, m.1, false));
        }
        if move_asked {
            self.moving = true;
        }
        if global_asked.is_some() {
            self.asked = global_asked;
        }
        match structure_asked {
            Some(StructureAct::Rename) => {
                self.panel = None;
                self.global_panel = None;
                self.rename = Some(RenamePanel {
                    structure: s.at.name.clone(),
                    name: s.at.name.clone(),
                    refusal: None,
                });
            }
            Some(StructureAct::Remove) => {
                self.removing = Some(s.at.name.clone());
                self.remove_refused = None;
            }
            Some(StructureAct::Add) => {
                self.rename = None;
                self.global_panel = None;
                let offset = if s.union {
                    0
                } else {
                    s.rows.iter().map(|r| r.offset + r.size).max().unwrap_or(0)
                };
                self.panel = Some(FieldPanel {
                    old_name: None,
                    structure: s.at.name.clone(),
                    offset,
                    adding: Some(format!("{offset:#x}")),
                    size: String::new(),
                    name: String::new(),
                    ty: String::new(),
                    refusal: None,
                });
            }
            None => {}
        }
        if let Some(i) = clicked_row.and_then(|i| s.rows.get(i)) {
            self.rename = None;
            self.global_panel = None;
            self.panel = Some(field_panel(&s, i));
        }
        // The result: the C, the strip, the question of its removal, the proposal and every
        // proposal.
        let mut act = None;
        let mut list_pick = None;
        let mut remove = None;
        if let Some(r) = cols.result {
            column(ui, r, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("module-state-result")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 10.0;
                        let note = match (shown.is_some(), !changed.is_empty()) {
                            (true, _) => format!(
                                "{NO_HEADER} Highlighted: the lines the open proposal would change."
                            ),
                            (false, true) => {
                                format!("{NO_HEADER} Green: changed by your last edit.")
                            }
                            (false, false) => NO_HEADER.to_string(),
                        };
                        code_result(
                            ui,
                            atlas,
                            user.as_ref(),
                            &s.at.name,
                            &access_points(&s),
                            trial.as_ref().and_then(|t| t.as_ref().ok()),
                            &note,
                        );
                        strip(ui);
                        if self.removing.as_deref() == Some(s.at.name.as_str()) {
                            remove = remove_card(ui, &s, self.remove_refused.as_deref());
                        }
                        if self.moving && move_card(ui, &s.at.name, None, None, None).is_some() {
                            self.moving = false;
                        }
                        act = proposal_card(ui, &s, shown, trial.as_ref());
                        list_pick = proposal_list(ui, &s, &all, shown, own);
                    });
            });
        }
        if let Some(k) = list_pick {
            self.jumped = Some(k);
        }
        match remove {
            Some(true) => {
                let edit = Edit::Restructure {
                    function: s.at.function.clone(),
                    structure: s.at.name.clone(),
                    change: StructureChange::Delete {
                        instances: !s.instances.is_empty(),
                    },
                };
                match send(atlas, edit) {
                    Ok(()) => {
                        // Gone: the first item of the queue is shown.
                        self.open(Item::Structure(s.at.name.clone()));
                        self.item = None;
                        return None;
                    }
                    Err(r) => self.remove_refused = Some(crate::words::refusal(&r)),
                }
            }
            Some(false) => {
                self.removing = None;
                self.remove_refused = None;
            }
            None => {}
        }
        if let (Some(a), Some(p)) = (act, shown) {
            let key = dismissed_key(&s.image, &s.at.name, p);
            match a {
                StepCardAction::Accept => match send(atlas, p.edit.clone()) {
                    Ok(()) => {
                        self.before = Some((atlas.revision(), s.clone()));
                        self.refused = None;
                        self.jumped = None;
                    }
                    Err(r) => self.refused = Some(crate::words::refusal(&r)),
                },
                StepCardAction::Secondary => {
                    own.dismissed.insert(key);
                    self.jumped = None;
                }
                _ => {}
            }
        }
        // The panel, floating over the columns (owner, 2026-10-15); the evidence under it.
        let mut panel_at = None;
        if self.panel.is_some() {
            let out = FloatingPanel::new(crate::words::FLOATING_EDIT, cols.panel).show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("module-state-panel")
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.field_panel(ui, t, atlas, &s));
            });
            panel_at = Some(out.rect);
            if out.closed {
                self.panel = None;
            }
        }
        if self.rename.is_some() {
            let out = FloatingPanel::new(crate::words::FLOATING_EDIT, cols.panel).show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("module-state-rename")
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.rename_panel(ui, atlas, &s));
            });
            panel_at = Some(out.rect);
            if out.closed {
                self.rename = None;
            }
        }
        if let Some(e) = cols.evidence {
            {
                let items = shown.map(|p| proposal_evidence(&s, p)).unwrap_or_default();
                let about = match shown {
                    Some(p) if p.padding.is_some() => {
                        format!("for this proposal: the {}", untouched_at(p))
                    }
                    Some(p) => format!(
                        "for this proposal: bytes +{:#x} to +{:#x}",
                        p.offset,
                        p.offset + p.size
                    ),
                    None => "no proposal is open".into(),
                };
                column(ui, e, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("module-state-evidence")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            EvidenceColumn::new(&about, &items)
                                .note("Click an access to open the code that makes it.")
                                .empty("Nothing is proposed, so there is nothing to back.")
                                .show(ui);
                        });
                });
            }
        }
        if let Some((row, pos, drawn)) = self.menu {
            self.field_menu(ui, atlas, sel, &s, row, pos, drawn);
        }
        let _ = ranges;
        panel_at
    }

    /// A field's menu of a structure of the image, at the pointer.
    #[allow(clippy::too_many_arguments)]
    fn field_menu(
        &mut self,
        ui: &mut Ui,
        atlas: &mut dyn Atlas,
        sel: &mut Selection,
        s: &ImageStructure,
        row: usize,
        pos: egui::Pos2,
        drawn: bool,
    ) {
        let Some(r) = s.rows.get(row) else {
            self.menu = None;
            return;
        };
        let title = format!("bytes +{:#x} to +{:#x}", r.offset, r.offset + r.size);
        let about = match &r.name {
            Some(n) => format!(
                "{} bytes of {}: {}.",
                r.size,
                s.at.name,
                model::declaration(r.ty.as_deref().unwrap_or(""), n)
            ),
            None => format!("{} bytes of {} without a name.", r.size, s.at.name),
        };
        let next = s.rows.get(row + 1);
        let join_why = match (&r.name, next.map(|n| &n.name)) {
            (Some(_), Some(Some(_))) => None,
            _ => Some("only a field and a field after it can be joined"),
        };
        let places = r.accesses.len();
        let places_words = match places {
            1 => "1 place".to_string(),
            n => format!("{n} places"),
        };
        let shape = vec![
            MenuItem::new(SPLIT).disabled(if s.union {
                Some("union members overlap and cannot be split")
            } else {
                r.name
                    .is_none()
                    .then_some("its bytes are untouched: name them")
            }),
            MenuItem::new(JOIN).disabled(if s.union {
                Some("union members overlap and cannot be joined")
            } else {
                join_why
            }),
        ];
        let name = vec![
            MenuItem::new(RENAME).hint(Some("F2")),
            MenuItem::new(TAKE_AWAY).disabled(r.name.is_none().then_some("it has none")),
        ];
        let go = vec![MenuItem::new(super::structures::SHOW_CODE)
            .hint(Some(&places_words))
            .disabled((places == 0).then_some("no code touches it"))];
        let labels: Vec<Vec<String>> = [&shape, &name, &go]
            .iter()
            .map(|g| g.iter().map(|i| i.label.to_string()).collect())
            .collect();
        let groups = vec![
            MenuGroup {
                title: "Shape",
                items: shape,
            },
            MenuGroup {
                title: "Name",
                items: name,
            },
            MenuGroup {
                title: "Go",
                items: go,
            },
        ];
        let ctx = ui.ctx().clone();
        let area = egui::Area::new(Id::new("image-field-menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(&ctx, |ui| {
                MenuBlock::new(&title)
                    .aside(MenuAside::Badge(
                        Destination::Reading,
                        Destination::Reading.words(),
                    ))
                    .about(Some(&about))
                    .groups(groups)
                    .show(ui)
            });
        let rect = area.response.rect;
        self.menu = Some((row, pos, true));
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let outside = drawn
            && ctx.input(|i| {
                i.pointer.any_pressed()
                    && i.pointer.interact_pos().is_some_and(|p| !rect.contains(p))
            });
        let Some(ch) = area.inner else {
            if escape || outside {
                self.menu = None;
            }
            return;
        };
        self.menu = None;
        let Some(label) = labels.get(ch.group).and_then(|g| g.get(ch.item)).cloned() else {
            return;
        };
        let change = match label.as_str() {
            RENAME => {
                self.panel = Some(field_panel(s, r));
                return;
            }
            SPLIT => {
                let at = r.offset + r.size / 2;
                Some(StructureChange::Split {
                    offset: r.offset,
                    at,
                    name: format!("field_{at:#x}"),
                    source: s.reading(at, 1),
                })
            }
            JOIN => Some(StructureChange::Merge { offset: r.offset }),
            TAKE_AWAY => Some(if s.union {
                StructureChange::RemoveMember {
                    name: r.name.clone().unwrap_or_default(),
                }
            } else {
                StructureChange::Remove { offset: r.offset }
            }),
            _ => {
                if let (Some(u), Some(a)) = (s.users.first(), r.accesses.first()) {
                    open_code(atlas, sel, u, a.at);
                }
                return;
            }
        };
        if let Some(change) = change {
            self.restructure(atlas, s, change);
        }
    }

    fn restructure(&mut self, atlas: &mut dyn Atlas, s: &ImageStructure, change: StructureChange) {
        let edit = Edit::Restructure {
            function: s.at.function.clone(),
            structure: s.at.name.clone(),
            change,
        };
        match send(atlas, edit) {
            Ok(()) => {
                self.before = Some((atlas.revision(), s.clone()));
                self.refused = None;
            }
            Err(r) => self.refused = Some(crate::words::refusal(&r)),
        }
    }

    /// Rename or retype a field (board `ModuleState`: click a field), in the floating panel: its
    /// name, its type, its size from the type where the image can say it, a refusal beside the
    /// field it is about; the source the reading of the image at the field.
    fn field_panel(&mut self, ui: &mut Ui, t: &Tokens, atlas: &mut dyn Atlas, s: &ImageStructure) {
        let Some(p) = &mut self.panel else { return };
        if p.structure != s.at.name {
            self.panel = None;
            return;
        }
        // A field added: where, as typed (hex as the table shows it, or decimal).
        let typed_offset = p.adding.as_deref().map(|o| {
            let o = o.trim();
            match o.strip_prefix("+").unwrap_or(o).strip_prefix("0x") {
                Some(h) => u64::from_str_radix(h, 16).ok(),
                None => o.strip_prefix("+").unwrap_or(o).parse().ok(),
            }
        });
        if s.union {
            p.offset = 0;
        }
        if let Some(Some(o)) = typed_offset.filter(|_| !s.union) {
            p.offset = o;
        }
        let rev = atlas.revision();
        let typed = p.ty.trim().to_string();
        let sized = (!typed.is_empty())
            .then(|| {
                atlas.field_type_size(
                    rev,
                    &TypeSizeAt {
                        function: s.at.function.clone(),
                        spelling: typed.clone(),
                    },
                )
            })
            .and_then(|r| r.ok())
            .flatten();
        if let Some(n) = sized {
            p.size = n.to_string();
        }
        let refused_at = |field: &str| match &p.refusal {
            Some(Refusal::Refused {
                field: Some(f),
                why,
            }) if f == field => Some(why.clone()),
            _ => None,
        };
        let key = format!("+{:#x}", p.offset);
        let general = match &p.refusal {
            Some(Refusal::Refused { field: Some(f), .. })
                if ["name", "type", "size", key.as_str()].contains(&f.as_str()) =>
            {
                None
            }
            Some(r) => Some(crate::words::refusal(r)),
            None => None,
        };
        let name_refusal = refused_at("name").or_else(|| refused_at(&key));
        let type_refusal = refused_at("type");
        let size_refusal = refused_at("size");
        let size_note = if sized.is_some() {
            "bytes, from its type"
        } else {
            "bytes"
        };
        let mut parts = Vec::new();
        if let Some(o) = p.adding.as_ref().filter(|_| !s.union) {
            parts.push(PanelPart::Field(
                PanelField::new("offset", "offset", o)
                    .width(96.0)
                    .note("into the structure, as the code reads it"),
            ));
        }
        parts.extend([
            PanelPart::Field(
                PanelField::new("name", "name", &p.name)
                    .current(true)
                    .refusal(
                        name_refusal
                            .as_deref()
                            .map(|text| crate::atoms::Refusal { text, fixes: &[] }),
                    ),
            ),
            PanelPart::Field(
                PanelField::new("type", "type", &p.ty).refusal(
                    type_refusal
                        .as_deref()
                        .map(|text| crate::atoms::Refusal { text, fixes: &[] }),
                ),
            ),
            PanelPart::Field(
                PanelField::new("size", "size", &p.size)
                    .width(72.0)
                    .note(size_note)
                    .refusal(
                        size_refusal
                            .as_deref()
                            .map(|text| crate::atoms::Refusal { text, fixes: &[] }),
                    ),
            ),
        ]);
        if let Some(g) = &general {
            parts.push(PanelPart::Refused(g));
        }
        let size: Option<u64> = p.size.trim().parse().ok();
        let source = s.reading(p.offset, size.unwrap_or(1));
        let source_text = format!("code you read, {}", crate::words::source_said(&source));
        let title = match p.adding {
            Some(_) => format!("Add a field to {}", s.at.name),
            None => format!("Rename or retype +{:#x}", p.offset),
        };
        let about = format!("A field of {}, at +{:#x}.", s.at.name, p.offset);
        let why_not = if typed_offset == Some(None) {
            Some("needs its offset: 0x and hex digits")
        } else if p.name.trim().is_empty() {
            Some("needs a name")
        } else if size.is_none() {
            Some("needs its size in bytes")
        } else {
            None
        };
        let action = EditPanel::new(
            Id::new((
                "image-field",
                &s.at.name,
                if p.adding.is_some() {
                    u64::MAX
                } else {
                    p.offset
                },
            )),
            &title,
            Destination::Reading,
        )
        .about(Some(&about))
        .parts(parts)
        .source(Some(SourceRow {
            kind: Some(SourceKind::You),
            text: &source_text,
            required: false,
            open: false,
        }))
        .apply("Apply", why_not)
        .show(ui);
        let _ = t;
        match action {
            Some(PanelAction::Edited(k, text)) => {
                match k.as_str() {
                    "name" => p.name = text,
                    "type" => p.ty = text,
                    "offset" => p.adding = Some(text),
                    _ => p.size = text,
                }
                p.refusal = None;
            }
            Some(PanelAction::Apply) if why_not.is_none() => {
                let ty = Some(p.ty.trim().to_string()).filter(|t| !t.is_empty());
                let edit = Edit::Restructure {
                    function: s.at.function.clone(),
                    structure: s.at.name.clone(),
                    change: if s.union {
                        StructureChange::Member {
                            old_name: p.old_name.clone(),
                            name: p.name.trim().to_string(),
                            size: size.unwrap_or(1),
                            ty,
                            source,
                        }
                    } else {
                        StructureChange::Field {
                            offset: p.offset,
                            size: size.unwrap_or(1),
                            name: p.name.trim().to_string(),
                            ty,
                            source,
                        }
                    },
                };
                match send(atlas, edit) {
                    Ok(()) => {
                        self.before = Some((rev_after(atlas), s.clone()));
                        self.panel = None;
                    }
                    Err(r) => p.refusal = Some(r),
                }
            }
            Some(PanelAction::Cancel) => self.panel = None,
            _ => {}
        }
    }

    /// A global of one value: what it is (its own name, type and bytes).
    fn scalar(&mut self, ui: &mut Ui, t: &Tokens, cols: &Columns, g: &atlas_api::NamedGlobal) {
        let mut asked = None;
        let refused = self.refused.clone();
        column(ui, cols.material, |ui| {
            let tk = Tokens::of(ui.ctx());
            ui.spacing_mut().item_spacing.y = tk.space.card_gap;
            asked = global_line(
                ui,
                &g.name,
                &format!("{} bytes · one value of this image", g.size),
            );
            if let Some(r) = &refused {
                crate::blocks::Refused::new(r)
                    .note(crate::words::NOTHING_CHANGED)
                    .show(ui);
            }
            let rows = vec![crate::blocks::FieldRow {
                offset: format!("{:#x}", g.at),
                bytes: g.size.to_string(),
                decl: model::declaration(g.ty.as_deref().unwrap_or(""), &g.name),
                dim: false,
                note: "one value, no fields".into(),
                mark: RowMark::Plain,
            }];
            FieldTable::new(&rows).show(ui);
            let _ = t;
        });
        if asked.is_some() {
            self.asked = asked;
        }
    }

    /// A range of the image's data (board `Ranges`): its bytes and accesses, the C of a function
    /// that touches it, and the one question with three answers; where a function hands it out,
    /// that it belongs in a header first.
    #[allow(clippy::too_many_arguments)]
    fn range(
        &mut self,
        ui: &mut Ui,
        atlas: &mut dyn Atlas,
        sel: &mut Selection,
        cols: &Columns,
        strip: &mut dyn FnMut(&mut Ui),
        image: &FunctionId,
        library: &str,
        range: &Range,
    ) {
        let rev = atlas.revision();
        let detail = atlas.range_detail(rev, library, range.start, range.end);
        let d = match detail {
            Ok(d) => d,
            Err(r) => {
                column(ui, cols.material, |ui| {
                    crate::views::unread(ui, &r);
                });
                return;
            }
        };
        let size = range.end - range.start;
        // The material: the stretch, its bytes, its accesses.
        column(ui, cols.material, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("module-state-range")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let tk = Tokens::of(ui.ctx());
                    ui.spacing_mut().item_spacing.y = tk.space.card_gap;
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = tk.space.gap;
                        ui.label(
                            RichText::new(format!("{:#x} to {:#x}", range.start, range.end))
                                .font(tk.bold_in(ui.ctx(), tk.text.body))
                                .color(tk.colour.bright),
                        );
                        ui.add(crate::atoms::Badge::new(Destination::Reading));
                    });
                    ui.add(
                        egui::Label::new(
                            RichText::new(range_words(range, &d))
                                .font(tk.font(tk.text.body))
                                .color(tk.colour.soft),
                        )
                        .wrap(),
                    );
                    let cells = range_cells(&d, size);
                    ByteMap::new(&cells)
                        .legend(crate::blocks::byte_map::HEX)
                        .show(ui);
                    let rows = range_rows(&d);
                    FieldTable::new(&rows).show(ui);
                });
        });
        // The result: the C, the strip, the cards.
        if let Some(r) = cols.result {
            column(ui, r, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("module-state-range-result")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 10.0;
                        let points: Vec<u64> = d.accesses.iter().map(|a| a.at).collect();
                        code_result(
                            ui,
                            atlas,
                            d.users.first(),
                            &format!("{:#x}", range.start),
                            &points,
                            None,
                            "Named here, it is for reading only: no header line exists for it.",
                        );
                        strip(ui);
                        if let Some(f) = &d.hands_out {
                            let what = format!("{:#x} to {:#x}", range.start, range.end);
                            let refused = self.move_refused.clone();
                            match move_card(
                                ui,
                                &what,
                                Some(f),
                                d.returned.as_ref(),
                                refused.as_deref(),
                            ) {
                                Some(MoveAction::Move(layout)) => {
                                    self.move_refused =
                                        send(atlas, Edit::MoveToStructures { layout })
                                            .err()
                                            .map(|r| crate::words::refusal(&r));
                                }
                                Some(MoveAction::Open(layout)) => sel.edit_api_structure(&layout),
                                Some(MoveAction::NotNow) | None => {}
                            }
                        }
                        let steps = atlas.range_steps(rev, library, range.start, range.end).ok();
                        let all = atlas.module_state(rev, library).unwrap_or_default();
                        self.answer_card(ui, atlas, image, range, &d, steps.as_ref(), &all);
                    });
            });
        }
        // ATL-55.14: the answer's source panel, open, in the floating panel.
        let source_open = self
            .answer
            .source
            .as_ref()
            .is_some_and(crate::components::SourceChoice::is_open);
        if source_open {
            let ask = crate::components::Ask::default();
            let line = sel.line.clone();
            let out =
                FloatingPanel::new(crate::words::FLOATING_SOURCE, cols.panel).show(ui, |ui| {
                    if let Some(c) = &mut self.answer.source {
                        c.panel_ui(ui, &*atlas, &ask, None, line.as_ref());
                    }
                });
            if out.closed {
                if let Some(c) = &mut self.answer.source {
                    c.close();
                }
            }
        }
        // The evidence: its accesses, under any panel.
        if let Some(e) = cols.evidence {
            let items: Vec<EvidenceItem> = d
                .accesses
                .iter()
                .map(|a| EvidenceItem {
                    kind: Some(SourceKind::Measured),
                    text: format!(
                        "{} at +{:#x} by {}.",
                        capitalised(&access_words(a.width, &a.access)),
                        a.offset,
                        a.function
                    ),
                    place: model::place(&d.image, Some(a.at)),
                    jump: !d.users.is_empty(),
                    hover: None,
                })
                .collect();
            let mut clicked = None;
            column(ui, e, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("module-state-range-evidence")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        clicked = EvidenceColumn::new("for this stretch: its accesses", &items)
                            .note("Click an access to open the code that makes it.")
                            .show(ui);
                    });
            });
            if let (Some(k), Some(u)) = (clicked, d.users.first()) {
                if let Some(a) = d.accesses.get(k) {
                    open_code(atlas, sel, u, a.at);
                }
            }
        }
    }

    /// The one question a range asks, with its three answers (board `Ranges`), its source and
    /// Apply.
    #[allow(clippy::too_many_arguments)]
    fn answer_card(
        &mut self,
        ui: &mut Ui,
        atlas: &mut dyn Atlas,
        image: &FunctionId,
        range: &Range,
        d: &RangeDetail,
        steps: Option<&atlas_api::StepList>,
        all: &[Range],
    ) {
        let tk = Tokens::of(ui.ctx());
        let c = &tk.colour;
        let size = range.end - range.start;
        let a = &mut self.answer;
        // Where to cut by default: where the second access begins.
        let mut starts: Vec<u64> = d.accesses.iter().map(|x| x.offset).collect();
        starts.sort_unstable();
        starts.dedup();
        if a.cut.is_empty() {
            a.cut = starts
                .iter()
                .find(|o| **o > 0 && **o < size)
                .map_or(String::new(), |o| format!("+{o}"));
        }
        let first_width = d
            .accesses
            .iter()
            .filter(|x| x.offset == 0)
            .filter_map(|x| x.width)
            .max()
            .unwrap_or(size.min(8));
        let cut_words = format!(
            "Cut it at {}. Each half becomes a stretch of its own to name.",
            if a.cut.is_empty() {
                "an offset"
            } else {
                &a.cut
            }
        );
        let value_words = format!(
            "One number or pointer with no fields. Only the first {first_width} bytes; the rest \
             stays unnamed."
        );
        // What decomp makes of a structure over it, where the measurement warns of it.
        let warned = steps
            .and_then(|l| {
                l.steps
                    .iter()
                    .find(|x| x.kind == atlas_api::StepKind::Structure)
            })
            .filter(|x| x.why.starts_with('\u{26a0}'))
            .map(|x| crate::words::plain(x.why.trim_start_matches('\u{26a0}').trim()))
            .unwrap_or_default();
        let of = atlas_api::FormFor::Global {
            function: image.clone(),
            at: range.start,
            part: Part::Name,
        };
        let offered = steps.and_then(|l| l.sources.first().cloned());
        a.source
            .get_or_insert_with(|| {
                crate::components::SourceChoice::new(of.clone(), offered.clone())
            })
            .about(of, offered);
        if let Some(c) = &mut a.source {
            c.read(&*atlas);
        }
        // A range beside it, to lay one structure over both (ATL-8).
        let beside: Vec<&Range> = all
            .iter()
            .filter(|r| r.end == range.start || r.start == range.end)
            .collect();
        let cards = vec![
            ChoiceCard {
                title: ONE_STRUCTURE,
                text: &warned,
                code: None,
                fields: vec![
                    CardField {
                        key: "structure",
                        label: "structure",
                        value: &a.structure,
                    },
                    CardField {
                        key: "variable",
                        label: "variable",
                        value: &a.variable,
                    },
                ],
                disabled: None,
            },
            ChoiceCard {
                title: TWO_THINGS,
                text: &cut_words,
                code: None,
                fields: vec![
                    CardField {
                        key: "cut",
                        label: "cut at",
                        value: &a.cut,
                    },
                    CardField {
                        key: "first",
                        label: "first",
                        value: &a.first,
                    },
                    CardField {
                        key: "second",
                        label: "second",
                        value: &a.second,
                    },
                ],
                disabled: None,
            },
            ChoiceCard {
                title: ONE_VALUE,
                text: &value_words,
                code: None,
                fields: vec![CardField {
                    key: "value",
                    label: "name",
                    value: &a.value,
                }],
                disabled: None,
            },
        ];
        let mut apply = false;
        let mut picked = None;
        let mut merge: Option<Range> = None;
        egui::Frame::new()
            .fill(c.raised)
            .stroke(egui::Stroke::new(1.0, c.line))
            .corner_radius(f32::from(tk.radius.card))
            .inner_margin(egui::Margin::same(tk.space.card as i8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = tk.space.card_gap;
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{:#x} to {:#x}", range.start, range.end))
                            .font(tk.bold_in(ui.ctx(), tk.text.body))
                            .color(c.bright),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add(crate::atoms::Badge::new(Destination::Reading));
                    });
                });
                ui.label(
                    RichText::new(WHAT_IS_IT)
                        .font(tk.font(tk.text.small))
                        .color(c.muted),
                );
                picked = ChoiceCards::new(Id::new(("range-answer", range.start)), &cards, a.chosen)
                    .dashed(true)
                    .show(ui);
                let (kind, words, open) = a
                    .source
                    .as_ref()
                    .map(crate::components::source_words)
                    .unwrap_or((None, String::new(), false));
                let missing = a
                    .source
                    .as_ref()
                    .and_then(|s| s.source().err())
                    .map(|r| crate::words::refusal(&r));
                let mut change = false;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = tk.space.small;
                    ui.label(
                        RichText::new("Source")
                            .font(tk.font(tk.text.small))
                            .color(c.muted),
                    );
                    if let Some(k) = kind {
                        ui.add(crate::atoms::Tag::source(k));
                    }
                    ui.label(
                        RichText::new(words)
                            .font(tk.font(tk.text.small))
                            .color(c.soft),
                    );
                    let link = if open {
                        "keep this line"
                    } else if kind.is_none() {
                        "Add a source"
                    } else {
                        "change"
                    };
                    // Its own id: the words change as it is pressed, the link stays one.
                    let shown = ui.add(egui::Label::new(
                        RichText::new(link)
                            .font(tk.font(tk.text.small))
                            .color(c.teal)
                            .underline(),
                    ));
                    let r = ui.interact(
                        shown.rect,
                        Id::new(("range-source", range.start)),
                        egui::Sense::click(),
                    );
                    let label = format!("{link}: the source");
                    r.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label)
                    });
                    if r.clicked() {
                        change = true;
                    }
                });
                if change {
                    if let Some(sc) = &mut a.source {
                        sc.toggle();
                    }
                }
                if let Some(r) = &a.refusal {
                    crate::blocks::Refused::new(r)
                        .note(crate::words::NOTHING_CHANGED)
                        .show(ui);
                }
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            crate::atoms::Button::new("Apply", crate::atoms::ButtonKind::Primary)
                                .enabled(missing.is_none()),
                        )
                        .clicked()
                    {
                        apply = true;
                    }
                    if let Some(why) = &missing {
                        ui.label(why);
                    }
                    ui.add(crate::atoms::KeyHint::new("Enter"));
                    // One structure over this and the range beside it (ATL-8).
                    if a.chosen == 0 {
                        for r in &beside {
                            let words = format!(
                                "One structure over this and {:#x} to {:#x}",
                                r.start, r.end
                            );
                            if ui
                                .add(crate::atoms::Button::new(
                                    &words,
                                    crate::atoms::ButtonKind::Secondary,
                                ))
                                .clicked()
                            {
                                merge = Some((*r).clone());
                            }
                        }
                    }
                });
            });
        match picked {
            Some(ChoiceAction::Picked(k)) => {
                a.chosen = k;
                a.refusal = None;
            }
            Some(ChoiceAction::Edited(k, text)) => {
                match k.as_str() {
                    "structure" => a.structure = text,
                    "variable" => a.variable = text,
                    "cut" => a.cut = text,
                    "first" => a.first = text,
                    "second" => a.second = text,
                    _ => a.value = text,
                }
                a.refusal = None;
            }
            None => {}
        }
        if !apply && merge.is_none() {
            return;
        }
        let source = match a.source.as_ref().map(|c| c.source()) {
            Some(Ok((s, _))) => s,
            Some(Err(r)) => {
                a.refusal = Some(crate::words::refusal(&r));
                return;
            }
            None => Source::Reading {
                corpus: None,
                image: d.image.clone(),
                at: format!("{:#x}", range.start),
            },
        };
        let edits = match merge {
            Some(other) => {
                let name = a.structure.trim().to_string();
                if name.is_empty() {
                    a.refusal = Some("a name for the structure".into());
                    return;
                }
                let (lo, middle, hi) = if other.end == range.start {
                    (other.start, range.start, range.end)
                } else {
                    (range.start, range.end, other.end)
                };
                Ok(vec![Edit::MergeRanges {
                    function: image.clone(),
                    start: lo,
                    middle,
                    end: hi,
                    name,
                    source: source.clone(),
                }])
            }
            None => answer_edits(a, image, range, first_width, &source),
        };
        let edits = match edits {
            Ok(e) => e,
            Err(why) => {
                a.refusal = Some(why);
                return;
            }
        };
        if let Err(r) = send(atlas, Edit::together(edits)) {
            self.answer.refusal = Some(crate::words::refusal(&r));
            return;
        }
        self.answer = Answer::default();
    }
}

fn rev_after(atlas: &dyn Atlas) -> Revision {
    atlas.revision()
}

/// The edits an answer to a range's question makes, or why it makes none: one structure laid
/// over it and its variable; two stretches cut where typed, each named; one value over its first
/// bytes.
fn answer_edits(
    a: &Answer,
    image: &FunctionId,
    range: &Range,
    first_width: u64,
    source: &Source,
) -> Result<Vec<Edit>, String> {
    let size = range.end - range.start;
    let named = |s: &str, what: &str| {
        let s = s.trim();
        if s.is_empty() {
            Err(format!("a name for {what}"))
        } else {
            Ok(s.to_string())
        }
    };
    match a.chosen {
        0 => {
            let structure = named(&a.structure, "the structure")?;
            let variable = named(&a.variable, "the variable")?;
            Ok(vec![
                Edit::ImageStructure {
                    function: image.clone(),
                    name: structure.clone(),
                    size,
                    source: source.clone(),
                },
                Edit::GlobalInstance {
                    function: image.clone(),
                    at: range.start,
                    structure,
                    name: variable,
                    count: 1,
                    source: source.clone(),
                },
            ])
        }
        1 => {
            let cut: u64 = a
                .cut
                .trim()
                .trim_start_matches('+')
                .parse()
                .ok()
                .filter(|c| *c > 0 && *c < size)
                .ok_or_else(|| format!("an offset inside it: +1 to +{}", size - 1))?;
            Ok(vec![
                Edit::Global {
                    function: image.clone(),
                    at: range.start,
                    size: cut,
                    name: named(&a.first, "the first stretch")?,
                    source: source.clone(),
                },
                Edit::Global {
                    function: image.clone(),
                    at: range.start + cut,
                    size: size - cut,
                    name: named(&a.second, "the second stretch")?,
                    source: source.clone(),
                },
            ])
        }
        _ => Ok(vec![Edit::GlobalScalar {
            function: image.clone(),
            at: range.start,
            size: first_width,
            part: Part::Name,
            text: named(&a.value, "the value")?,
            source: source.clone(),
        }]),
    }
}

/// What the move card's person did (board `Ranges`).
#[derive(Clone, Debug, PartialEq, Eq)]
enum MoveAction {
    NotNow,
    /// Move it to Structures: the layout of what the function returns.
    Move(String),
    /// Open the structure it moved as, in Structures.
    Open(String),
}

/// Why the move card's button is off, where it is (decision-18): the measurement has no layout of
/// what the function returns, no structure of the image is laid where its pointer points, or the
/// function has no name yet.
pub fn move_blocked(function: &str, returned: Option<&atlas_api::Returned>) -> Option<String> {
    match returned {
        None => Some(
            "The tool cannot move it yet: this measurement has no layout of what the function \
             returns. Regenerate the measurements (Project) to measure one."
                .into(),
        ),
        Some(r) if r.structure.is_none() => Some(format!(
            "Lay one structure over it first (below): the function's pointer points at {:#x}, and \
             what is laid there is what moves.",
            r.address
        )),
        Some(r) if r.unnamed => Some(format!(
            "Name {function} first, in Functions: its return type is written beside its name."
        )),
        Some(_) => None,
    }
}

/// The card of memory a function hands out (board `Ranges`): it belongs in a header, and Move it
/// to Structures moves the structure laid where the function's pointer points (decision-18), or
/// says beside the button why it cannot yet. Once moved, the card says it is a structure in the
/// header, with Open in Structures.
fn move_card(
    ui: &mut Ui,
    what: &str,
    hands_out: Option<&str>,
    returned: Option<&atlas_api::Returned>,
    refused: Option<&str>,
) -> Option<MoveAction> {
    let tk = Tokens::of(ui.ctx());
    let c = &tk.colour;
    let mut act = None;
    if let Some((r, moved)) = returned.and_then(|r| r.moved.as_ref().map(|m| (r, m))) {
        egui::Frame::new()
            .fill(c.sunken)
            .corner_radius(f32::from(tk.radius.card))
            .inner_margin(egui::Margin::same(tk.space.card as i8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!("{what} now a structure in the header, {moved}"))
                            .font(tk.font(tk.text.body))
                            .color(c.bright),
                    );
                    if ui
                        .add(
                            crate::atoms::Button::new(
                                OPEN_IN_STRUCTURES,
                                crate::atoms::ButtonKind::Secondary,
                            )
                            .small(),
                        )
                        .clicked()
                    {
                        act = Some(MoveAction::Open(r.layout.clone()));
                    }
                });
            });
        return act;
    }
    let blocked = match hands_out {
        Some(f) => move_blocked(f, returned),
        None => Some(
            "The tool moves only what a function hands out: there is no layout of this one to \
             bind it to."
                .to_string(),
        ),
    };
    egui::Frame::new()
        .fill(c.amber_fill)
        .stroke(egui::Stroke::new(1.0, c.amber_line))
        .corner_radius(f32::from(tk.radius.card))
        .inner_margin(egui::Margin::same(tk.space.card as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = tk.space.card_gap;
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Belongs in a header")
                        .font(tk.font(tk.text.small))
                        .color(c.amber),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(what)
                            .font(tk.font(tk.text.small))
                            .color(c.muted),
                    );
                });
            });
            let (question, text) = match hands_out {
                Some(f) => (
                    "A function hands this memory out".to_string(),
                    format!(
                        "{f} returns a pointer into it. Whoever calls that function can read and \
                         write it, so it is part of what the library offers."
                    ),
                ),
                None => (
                    "Does a caller see this structure?".to_string(),
                    "No function the tool measured hands a pointer to it out. Move it only with a \
                     source of your own."
                        .to_string(),
                ),
            };
            ui.add(
                egui::Label::new(
                    RichText::new(question)
                        .font(tk.bold_in(ui.ctx(), tk.text.heading))
                        .color(c.bright),
                )
                .wrap(),
            );
            ui.add(
                egui::Label::new(RichText::new(text).font(tk.font(tk.text.body)).color(c.fg))
                    .wrap(),
            );
            if let (Some(f), Some(r)) = (hands_out, returned) {
                ui.horizontal_wrapped(|ui| {
                    ui.add(crate::atoms::Tag::source(SourceKind::Measured));
                    ui.label(
                        RichText::new(format!(
                            "the pointer {f} returns is computed from {:#x}",
                            r.address
                        ))
                        .font(tk.font(tk.text.small))
                        .color(c.muted),
                    );
                });
            }
            egui::Frame::new()
                .fill(c.sunken)
                .corner_radius(f32::from(tk.radius.frame))
                .inner_margin(egui::Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new("Moving it to Structures means")
                            .font(tk.font(tk.text.small))
                            .color(c.muted),
                    );
                    let returns = match hands_out {
                        Some(f) => format!("The return type of {f} points at it."),
                        None => "The names you gave for reading come along as proposals.".into(),
                    };
                    for l in [
                        "It gets a definition in the library's header.",
                        "Every field needs a source before it is ready.",
                        returns.as_str(),
                    ] {
                        ui.label(
                            RichText::new(l)
                                .font(tk.font(tk.text.small))
                                .color(c.bright),
                        );
                    }
                });
            ui.horizontal_wrapped(|ui| {
                let layout = returned.map(|r| r.layout.clone());
                if ui
                    .add(
                        crate::atoms::Button::new(MOVE_IT, crate::atoms::ButtonKind::Primary)
                            .enabled(blocked.is_none()),
                    )
                    .clicked()
                {
                    act = layout.map(MoveAction::Move);
                }
                if ui
                    .add(crate::atoms::Button::new(
                        NOT_NOW,
                        crate::atoms::ButtonKind::Secondary,
                    ))
                    .clicked()
                {
                    act = Some(MoveAction::NotNow);
                }
            });
            if let Some(r) = refused {
                crate::blocks::Refused::new(r)
                    .note(crate::words::NOTHING_CHANGED)
                    .show(ui);
            }
            if let Some(why) = &blocked {
                ui.add(
                    egui::Label::new(
                        RichText::new(why)
                            .font(tk.font(tk.text.small))
                            .color(c.muted),
                    )
                    .wrap(),
                );
            }
        });
    act
}

/// The proposal card (board `ModuleState`): optional, Accept and Dismiss equal; or that nothing
/// is open.
fn proposal_card(
    ui: &mut Ui,
    s: &ImageStructure,
    shown: Option<&FieldProposal>,
    trial: Option<&Result<atlas_api::Tried, Refusal>>,
) -> Option<StepCardAction> {
    let Some(p) = shown else {
        let mut card = Card::of(
            "Nothing open".into(),
            NOTHING_OPEN.into(),
            NOTHING_OPEN_WHY.into(),
        );
        card.tone = Tone::Done;
        draw(ui, &card, Id::new(("module-card", &s.at.name, "none")));
        return None;
    };
    let why = match p.padding {
        Some(align) => padding_why(s, p, align),
        None => crate::words::plain(&p.fact),
    };
    let mut card = Card::of("Proposal · optional".into(), proposal_question(p), why);
    card.proposal = CardProposal::One(proposal_value(p));
    let src = match &p.edit {
        Edit::Restructure {
            change: StructureChange::Field { source, .. },
            ..
        } => Some(source.clone()),
        _ => None,
    };
    card.source = src.map(|src| {
        // Padding's measurement, said by what it was measured over: the instances.
        let said = match p.padding {
            Some(_) => instances_said(s),
            None => crate::words::source_said(&src),
        };
        (
            Some(crate::components::source_kind_of(&src)),
            said,
            false,
            false,
        )
    });
    card.preview = match trial {
        Some(Ok(t)) => {
            let lines: Vec<(Mark, String)> = t
                .lines
                .iter()
                .filter_map(|l| match l.kind {
                    DiffKind::Removed => Some((Mark::Removed, l.text.trim_end().to_string())),
                    DiffKind::Added => Some((Mark::Added, l.text.trim_end().to_string())),
                    _ => None,
                })
                .take(6)
                .collect();
            let note = lines
                .is_empty()
                .then(|| "The C does not change.".to_string());
            Some(("After this change, the C reads".into(), lines, note))
        }
        _ => None,
    };
    if p.padding.is_some() {
        card.primary = Some((MARK_PADDING.into(), None));
        card.secondary = Some(LEAVE_GAP.into());
    } else {
        card.primary = Some((format!("Accept {}", proposal_value(p)), None));
        card.secondary = Some("Dismiss".into());
    }
    draw(ui, &card, Id::new(("module-card", &s.at.name, p.offset)))
}

/// What the tool noticed (board `ModuleState`): every proposal, open, the one shown, or dismissed;
/// the one clicked, by its key.
fn proposal_list(
    ui: &mut Ui,
    s: &ImageStructure,
    all: &[&FieldProposal],
    shown: Option<&FieldProposal>,
    own: &Own,
) -> Option<String> {
    let tk = Tokens::of(ui.ctx());
    if all.is_empty() {
        return None;
    }
    let rows: Vec<(String, String, RowState)> = all
        .iter()
        .map(|p| {
            let key = dismissed_key(&s.image, &s.at.name, p);
            let label = proposal_label(p);
            let (value, state) = if shown.is_some_and(|x| std::ptr::eq(x, *p)) {
                ("open".to_string(), RowState::Now)
            } else if own.dismissed.contains(&key) {
                let left = if p.padding.is_some() {
                    "left untouched"
                } else {
                    "dismissed"
                };
                (left.to_string(), RowState::Skipped)
            } else {
                ("next".to_string(), RowState::Todo)
            };
            (label, value, state)
        })
        .collect();
    let block: Vec<StepRow> = rows
        .iter()
        .map(|(label, value, state)| StepRow {
            label,
            value,
            state: *state,
            kind: None,
        })
        .collect();
    let picked = StepListBlock::new(&block)
        .title("What the tool noticed")
        .count(&format!(
            "{} open",
            rows.iter()
                .filter(|(_, _, st)| *st != RowState::Skipped)
                .count()
        ))
        .show(ui);
    ui.add(
        egui::Label::new(
            RichText::new(DISMISSED_NOTE)
                .font(tk.font(tk.text.small))
                .color(tk.colour.muted),
        )
        .wrap(),
    );
    picked.map(|i| dismissed_key(&s.image, &s.at.name, all[i]))
}

/// What bears on a proposal: each access to its bytes, and the fact it rests on.
fn proposal_evidence(s: &ImageStructure, p: &FieldProposal) -> Vec<EvidenceItem> {
    let span = (p.offset, p.offset + p.size);
    let mut out: Vec<EvidenceItem> = s
        .rows
        .iter()
        .flat_map(|r| &r.accesses)
        .filter(|a| a.offset < span.1 && a.offset + a.width.unwrap_or(1).max(1) > span.0)
        .map(|a| EvidenceItem {
            kind: Some(SourceKind::Measured),
            text: format!(
                "{} at +{:#x} by {}, through {}.",
                capitalised(&access_words(a.width, &a.access)),
                a.offset,
                a.function,
                a.instance
            ),
            place: model::place(&s.image, Some(a.at)),
            jump: false,
            hover: None,
        })
        .collect();
    out.push(EvidenceItem {
        kind: Some(SourceKind::Measured),
        text: crate::words::plain(&p.fact),
        place: String::new(),
        jump: false,
        hover: Some(crate::words::precise(&p.fact)),
    });
    // ATL-59.21: padding's instances, each where it begins after the one before.
    if p.padding.is_some() {
        let mut at: Vec<&atlas_api::Instance> = s.instances.iter().collect();
        at.sort_by_key(|i| i.at);
        for w in at.windows(2) {
            out.push(EvidenceItem {
                kind: Some(SourceKind::Measured),
                text: format!(
                    "{} starts at {:#x}, {} bytes after {}.",
                    w[1].name,
                    w[1].at,
                    w[1].at - w[0].at,
                    w[0].name
                ),
                place: String::new(),
                jump: false,
                hover: None,
            });
        }
    }
    out
}

/// An access in words: `a 4-byte read`, `its address taken`.
pub fn access_words(width: Option<u64>, access: &str) -> String {
    match (width, access) {
        (_, "address") => "its address taken".into(),
        (Some(w), kind) => format!("a {w}-byte {kind}"),
        (None, kind) => kind.to_string(),
    }
}

fn capitalised(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// A named global's line: its name, what it is, and its two buttons (rename or retype it, take its
/// name away); what was pressed.
fn global_line(ui: &mut Ui, name: &str, what: &str) -> Option<GlobalAct> {
    let tk = Tokens::of(ui.ctx());
    let mut asked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = tk.space.gap;
        ui.label(
            RichText::new(name)
                .font(tk.bold_in(ui.ctx(), tk.text.body))
                .color(tk.colour.bright),
        );
        ui.label(
            RichText::new(what)
                .font(tk.font(tk.text.body))
                .color(tk.colour.muted),
        );
    });
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = tk.space.gap;
        for (label, act) in [
            (RENAME_GLOBAL, GlobalAct::Rename),
            (UNNAME_GLOBAL, GlobalAct::Unname),
        ] {
            if ui
                .add(crate::atoms::Button::new(label, crate::atoms::ButtonKind::Secondary).small())
                .clicked()
            {
                asked = Some(act);
            }
        }
    });
    asked
}

/// The question Remove the structure… asks, in the result: what goes with it, said plainly (its
/// instances, by name and address, their bytes unnamed again), that Undo brings it back, and the
/// refusal of the last answer. `Some(true)` to remove it, `Some(false)` to keep it.
fn remove_card(ui: &mut Ui, s: &ImageStructure, refused: Option<&str>) -> Option<bool> {
    use crate::blocks::{AskButton, AskCard, AskLook};
    let n = s.instances.len();
    let title = format!("Remove {}?", s.at.name);
    let body = match n {
        0 => "No global is an instance of it. Its fields go with it.".to_string(),
        1 => "One global is an instance of it. Its name goes with the structure, and its \
              bytes are unnamed again:"
            .to_string(),
        n => format!(
            "{n} globals are instances of it. Their names go with the structure, and their bytes \
             are unnamed again:"
        ),
    };
    let lines: Vec<String> = s
        .instances
        .iter()
        .map(|i| format!("{} at {:#x}", i.name, i.at))
        .collect();
    let lines: Vec<crate::blocks::AskLine<'_>> = lines
        .iter()
        .map(|l| crate::blocks::AskLine {
            words: l,
            ink: crate::theme::Ink::Soft,
            mark: None,
        })
        .collect();
    let remove = match n {
        0 => REMOVE_IT.to_string(),
        1 => format!("{REMOVE_IT} and {}", s.instances[0].name),
        n => format!("{REMOVE_IT} and its {n} instances"),
    };
    let rows = [vec![
        AskButton {
            label: &remove,
            kind: crate::atoms::ButtonKind::Caution,
            hint: None,
        },
        AskButton {
            label: KEEP_IT,
            kind: crate::atoms::ButtonKind::Secondary,
            hint: None,
        },
    ]];
    let out = AskCard::new(AskLook::Plain, &title)
        .body(Some(&body))
        .lines(&lines)
        .after(Some("Undo brings it back until you save."))
        .rows(&rows)
        .show(ui);
    if let Some(r) = refused {
        crate::blocks::Refused::new(r)
            .note(crate::words::NOTHING_CHANGED)
            .show(ui);
    }
    match out.button {
        Some((0, 0)) => Some(true),
        Some((0, 1)) => Some(false),
        _ => None,
    }
}

/// The instances of a structure (board `ModuleState`): every global of it, at its address.
fn instances(ui: &mut Ui, s: &ImageStructure) {
    let tk = Tokens::of(ui.ctx());
    let c = &tk.colour;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = tk.space.gap;
        ui.label(
            RichText::new("Instances")
                .font(tk.bold_in(ui.ctx(), tk.text.body))
                .color(c.bright),
        );
        ui.label(
            RichText::new("globals of this structure; every one follows its fields")
                .font(tk.font(tk.text.small))
                .color(c.muted),
        );
    });
    if s.instances.is_empty() {
        let none = match s.pointed_by.first() {
            Some(g) => format!(
                "none: reached through the pointer {} at {:#x}; name its fields where the code \
                 reads them through it",
                g.name, g.at
            ),
            None => "none: a local's type, held to no access".to_string(),
        };
        ui.label(
            RichText::new(none)
                .font(tk.font(tk.text.small))
                .color(c.muted),
        );
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = tk.space.section;
        for i in &s.instances {
            let count = if i.count > 1 {
                format!(" · an array of {}", i.count)
            } else {
                String::new()
            };
            let mut job = egui::text::LayoutJob::default();
            job.append(
                &i.name,
                0.0,
                egui::TextFormat::simple(tk.font(tk.text.code), c.bright),
            );
            job.append(
                &format!(" at {:#x}{count}", i.at),
                0.0,
                egui::TextFormat::simple(tk.font(tk.text.small), c.muted),
            );
            ui.label(job);
        }
    });
}

/// The C of the function that uses it first (board `ModuleState`), the lines that touch it and a
/// few around them, those the open proposal changes marked; the note under it.
fn code_result(
    ui: &mut Ui,
    atlas: &dyn Atlas,
    user: Option<&FunctionId>,
    what: &str,
    points: &[u64],
    trial: Option<&atlas_api::Tried>,
    note: &str,
) {
    let tk = Tokens::of(ui.ctx());
    let Some(u) = user else {
        let lines = [(Mark::Folded, "No function of the image touches it.")];
        ResultPanel::new(
            "the C of this image, as you will read it",
            &lines,
            Status::Silent,
        )
        .show(ui);
        ui.add(
            egui::Label::new(
                RichText::new(note)
                    .font(tk.font(tk.text.small))
                    .color(tk.colour.fg),
            )
            .wrap(),
        );
        return;
    };
    let c = atlas.function_c(atlas.revision(), u);
    let (title, lines): (String, Vec<(Mark, String)>) = match &c {
        Ok(c) => {
            let text: Vec<String> = c
                .lines
                .iter()
                .map(|l| l.tokens.iter().map(|t| t.text.as_str()).collect())
                .collect();
            let marked = super::step_model::result_lines(
                &text,
                None,
                trial.map(|t| t.lines.as_slice()),
                None,
            );
            let hits: Vec<usize> = c
                .lines
                .iter()
                .enumerate()
                .filter(|(_, l)| l.addresses.iter().any(|a| points.contains(a)))
                .map(|(i, _)| i)
                .collect();
            let (lo, hi) = match (hits.first(), hits.last()) {
                (Some(a), Some(b)) => (a.saturating_sub(2), (b + 3).min(marked.len())),
                _ => (0, marked.len().min(14)),
            };
            let mut shown: Vec<(Mark, String)> = Vec::new();
            if lo > 0 {
                shown.push((Mark::Folded, format!("{lo} line(s) above folded")));
            }
            shown.extend(marked[lo..hi].iter().cloned());
            if hi < marked.len() {
                shown.push((
                    Mark::Folded,
                    format!("{} line(s) below folded", marked.len() - hi),
                ));
            }
            (
                format!("the C of {}, one of the functions that use {what}", c.name),
                shown,
            )
        }
        Err(r) => (
            "the C of this image, as you will read it".into(),
            vec![(Mark::Folded, crate::words::refusal(r))],
        ),
    };
    let drawn: Vec<(Mark, &str)> = lines.iter().map(|(m, s)| (*m, s.as_str())).collect();
    ResultPanel::new(&title, &drawn, Status::Silent).show(ui);
    ui.add(
        egui::Label::new(
            RichText::new(note)
                .font(tk.font(tk.text.small))
                .color(tk.colour.fg),
        )
        .wrap(),
    );
}

/// Where the code touches a structure: every access's instruction.
fn access_points(s: &ImageStructure) -> Vec<u64> {
    s.rows
        .iter()
        .flat_map(|r| &r.accesses)
        .map(|a| a.at)
        .collect()
}

/// The fields a structure's last edit changed: the rows not in it before.
fn changed_spans(s: &ImageStructure, before: Option<&ImageStructure>) -> Vec<model::Span> {
    let Some(b) = before else { return Vec::new() };
    let decl = |r: &FieldRow| (r.offset, r.size, r.name.clone(), r.ty.clone());
    let was: Vec<_> = b.rows.iter().map(decl).collect();
    s.rows
        .iter()
        .filter(|r| r.name.is_some() && !was.contains(&decl(r)))
        .map(|r| (r.offset, r.offset + r.size))
        .collect()
}

/// A structure's map: each byte's mark from its accesses (`R`, `W`, `·`).
fn structure_cells(
    s: &ImageStructure,
    step: Option<model::Span>,
    changed: &[model::Span],
) -> Vec<crate::blocks::ByteCell> {
    let accesses: Vec<atlas_api::LayoutAccess> = s
        .rows
        .iter()
        .flat_map(|r| &r.accesses)
        .map(|a| atlas_api::LayoutAccess {
            offset: a.offset,
            width: a.width.unwrap_or(1),
            access: a.access.clone(),
            at: Some(a.at),
            read: None,
        })
        .collect();
    let spans: Vec<model::Span> = s
        .rows
        .iter()
        .map(|r| (r.offset, r.offset + r.size))
        .collect();
    let symbol = |b: u64| {
        let mut ch = '·';
        for a in &accesses {
            if a.offset <= b && b < a.offset + a.width.max(1) {
                ch = match (a.access.as_str(), ch) {
                    ("read", '·') => 'R',
                    ("read", c) => c,
                    _ => 'W',
                };
            }
        }
        ch
    };
    model::cells(s.size, symbol, &spans, &accesses, step, changed, true)
}

/// A structure's table (board `ModuleState`): a field's declaration, `no name yet` for a gap the
/// code touches, `gap` for one it does not; what the code does there.
fn structure_rows(
    s: &ImageStructure,
    step: Option<model::Span>,
    changed: &[model::Span],
) -> Vec<crate::blocks::FieldRow> {
    s.rows
        .iter()
        .map(|r| {
            let span = (r.offset, r.offset + r.size);
            let accesses: Vec<atlas_api::LayoutAccess> = r
                .accesses
                .iter()
                .map(|a| atlas_api::LayoutAccess {
                    offset: a.offset,
                    width: a.width.unwrap_or(0),
                    access: a.access.clone(),
                    at: Some(a.at),
                    read: None,
                })
                .collect();
            let (decl, dim) = match &r.name {
                Some(n) => (model::declaration(r.ty.as_deref().unwrap_or(""), n), false),
                None if r.accesses.is_empty() => ("untouched bytes".into(), true),
                None => ("no name yet".into(), true),
            };
            let note = if r.accesses.iter().any(|a| a.access == "address") {
                let mut words = model::does(span, &accesses, &[], false);
                if words == "no code touches it" {
                    words = "its address is taken".into();
                }
                words
            } else {
                model::does(span, &accesses, &[], false)
            };
            crate::blocks::FieldRow {
                offset: model::hex_offset(r.offset),
                bytes: r.size.to_string(),
                decl,
                dim,
                note,
                mark: if changed.contains(&span) {
                    RowMark::New
                } else if step.is_some_and(|x| x.0 <= span.0 && span.1 <= x.1) {
                    RowMark::Now
                } else {
                    RowMark::Plain
                },
            }
        })
        .collect()
}

/// The panel of a field of a structure, as its row is now.
fn field_panel(s: &ImageStructure, r: &FieldRow) -> FieldPanel {
    FieldPanel {
        old_name: r.name.clone(),
        structure: s.at.name.clone(),
        offset: r.offset,
        adding: None,
        size: r.size.to_string(),
        name: r.name.clone().unwrap_or_default(),
        ty: r.ty.clone().unwrap_or_default(),
        refusal: None,
    }
}

/// A range's stretch in words (board `Ranges`).
fn range_words(range: &Range, d: &RangeDetail) -> String {
    let size = range.end - range.start;
    let places: std::collections::BTreeSet<u64> = d.accesses.iter().map(|a| a.at).collect();
    format!(
        "{size} bytes that {} function{} touch at {} place{}. The tool grouped them because the \
         accesses sit side by side.",
        d.users.len(),
        if d.users.len() == 1 { "" } else { "s" },
        places.len(),
        if places.len() == 1 { "" } else { "s" }
    )
}

/// A range's map: what touches each byte.
fn range_cells(d: &RangeDetail, size: u64) -> Vec<crate::blocks::ByteCell> {
    let accesses: Vec<atlas_api::LayoutAccess> = d
        .accesses
        .iter()
        .map(|a| atlas_api::LayoutAccess {
            offset: a.offset,
            width: a.width.unwrap_or(1),
            access: a.access.clone(),
            at: Some(a.at),
            read: None,
        })
        .collect();
    let mut starts: Vec<u64> = accesses.iter().map(|a| a.offset).collect();
    starts.sort_unstable();
    starts.dedup();
    if starts.first() != Some(&0) {
        starts.insert(0, 0);
    }
    let spans = model::spans(&starts, size);
    let symbol = |b: u64| {
        let mut ch = '·';
        for a in &accesses {
            if a.offset <= b && b < a.offset + a.width.max(1) {
                ch = match (a.access.as_str(), ch) {
                    ("read", '·') => 'R',
                    ("read", c) => c,
                    _ => 'W',
                };
            }
        }
        ch
    };
    model::cells(size, symbol, &spans, &accesses, None, &[], true)
}

/// A range's accesses as a table: each place an access begins, no name yet.
fn range_rows(d: &RangeDetail) -> Vec<crate::blocks::FieldRow> {
    let mut starts: Vec<u64> = d.accesses.iter().map(|a| a.offset).collect();
    starts.sort_unstable();
    starts.dedup();
    let size = d.end - d.start;
    let spans = model::spans(&starts, size);
    let accesses: Vec<atlas_api::LayoutAccess> = d
        .accesses
        .iter()
        .map(|a| atlas_api::LayoutAccess {
            offset: a.offset,
            width: a.width.unwrap_or(0),
            access: a.access.clone(),
            at: Some(a.at),
            read: None,
        })
        .collect();
    spans
        .iter()
        .map(|span| {
            let by: Vec<&str> = d
                .accesses
                .iter()
                .filter(|a| a.offset == span.0)
                .map(|a| a.function.as_str())
                .collect();
            let mut note = model::does(*span, &accesses, &[], false);
            if note == "no code touches it"
                && d.accesses
                    .iter()
                    .any(|a| a.offset == span.0 && a.access == "address")
            {
                note = "its address is taken".into();
            }
            if !by.is_empty() {
                note.push_str(&format!(", by {}", dedup(by).join(", ")));
            }
            crate::blocks::FieldRow {
                offset: model::hex_offset(span.0),
                bytes: (span.1 - span.0).to_string(),
                decl: "no name yet".into(),
                dim: true,
                note,
                mark: RowMark::Plain,
            }
        })
        .collect()
}

fn dedup(mut v: Vec<&str>) -> Vec<&str> {
    let mut seen = Vec::new();
    v.retain(|x| {
        let new = !seen.contains(x);
        seen.push(*x);
        new
    });
    v
}

/// The code of `f` at `at`: Functions shows it.
fn open_code(atlas: &dyn Atlas, sel: &mut Selection, f: &FunctionId, at: u64) {
    sel.function = Some(f.clone());
    sel.step = None;
    if let Ok(c) = atlas.function_c(atlas.revision(), f) {
        if let Some(line) = super::evidence::line_of(&c, at) {
            sel.scroll = Some(line);
            sel.token = Some(atlas_api::TokenAt {
                function: f.clone(),
                line,
                token: 0,
            });
        }
    }
    sel.show_code = true;
}

/// The first item shown: the first structure, else the first range.
fn first_item(s: Option<&ImageStructures>, ranges: &Result<Vec<Range>, Refusal>) -> Option<Item> {
    s.and_then(|s| s.structures.first())
        .map(|s| Item::Structure(s.name.clone()))
        .or_else(|| {
            ranges
                .as_ref()
                .ok()
                .and_then(|r| r.first())
                .map(|r| Item::Range(r.start, r.end))
        })
}

/// The queue (board `ModuleState`): no order and no ready; the image's structures, the globals a
/// person named, the ranges with no name, and those that belong in a header. The row clicked, by
/// its key.
fn queue(
    ui: &mut Ui,
    _t: &Tokens,
    structures: Option<&Result<ImageStructures, Refusal>>,
    ranges: &Result<Vec<Range>, Refusal>,
    item: Option<&Item>,
) -> Option<String> {
    let tk = Tokens::of(ui.ctx());
    ui.add(
        egui::Label::new(
            RichText::new(NOTE)
                .font(tk.font(tk.text.small))
                .color(tk.colour.muted),
        )
        .wrap(),
    );
    ui.add_space(4.0);
    if let Some(Err(r)) = structures {
        crate::views::unread(ui, r);
    }
    if let Err(r) = ranges {
        crate::views::unread(ui, r);
    }
    let list = structures.and_then(|s| s.as_ref().ok());
    let ranges = ranges.as_ref().map(Vec::as_slice).unwrap_or_default();
    let groups = groups(list, ranges, item);
    let empty = groups
        .iter()
        .all(|g| g.rows.is_empty())
        .then_some("Nothing of this image's data is named or measured.");
    match Queue::new("module-state", &groups).empty(empty).show(ui) {
        Some(QueueAction::Open(k)) => Some(k),
        _ => None,
    }
}

/// Module state's groups (board `ModuleState`): Structures, Named globals, Unnamed ranges, Belongs
/// in a header. A range a structure is laid over is its instance's, under Named globals.
pub fn groups(
    list: Option<&ImageStructures>,
    ranges: &[Range],
    item: Option<&Item>,
) -> Vec<QueueGroup> {
    let selected = |i: Item| item == Some(&i);
    let group =
        |key: &str, title: &str, note: &str, tone: RowTone, rows: Vec<QueueRow>| QueueGroup {
            key: key.into(),
            title: title.into(),
            count: rows.len(),
            note: note.into(),
            tone,
            rows,
            folded: false,
            apart: false,
        };
    let mut out = Vec::new();
    let structures: Vec<QueueRow> = list
        .map(|l| {
            l.structures
                .iter()
                .map(|s| QueueRow {
                    key: Item::Structure(s.name.clone()).key(),
                    title: s.name.clone(),
                    side: None,
                    note: format!(
                        "{} · {} · {} field{}",
                        size_words(s.size, s.size_unknown),
                        match (s.instances, s.pointed_by.as_slice()) {
                            (0, [_, ..]) =>
                                format!("0 instances, pointed to by {}", s.pointed_by.join(", ")),
                            (n, _) => format!("{n} instance{}", if n == 1 { "" } else { "s" }),
                        },
                        s.fields,
                        if s.fields == 1 { "" } else { "s" }
                    ),
                    tag: None,
                    selected: selected(Item::Structure(s.name.clone())),
                    hover: Some(l.path.clone()),
                    remark: None,
                })
                .collect()
        })
        .unwrap_or_default();
    out.push(group(
        "structures",
        "Structures",
        "",
        RowTone::Plain,
        structures,
    ));
    let globals: Vec<QueueRow> = list
        .map(|l| {
            l.globals
                .iter()
                .map(|g| QueueRow {
                    key: Item::Global(g.at).key(),
                    title: g.name.clone(),
                    side: None,
                    note: match (&g.structure, &g.ty) {
                        (Some(s), _) if g.count > 1 => {
                            format!("{:#x} · {} of {s}", g.at, g.count)
                        }
                        (Some(s), _) => format!("{:#x} · a {s}", g.at),
                        (None, Some(ty)) => format!("{:#x} · {ty} · {} bytes", g.at, g.size),
                        (None, None) => format!("{:#x} · one value · {} bytes", g.at, g.size),
                    },
                    tag: None,
                    selected: selected(Item::Global(g.at)),
                    hover: None,
                    remark: None,
                })
                .collect()
        })
        .unwrap_or_default();
    out.push(group(
        "globals",
        "Named globals",
        "",
        RowTone::Plain,
        globals,
    ));
    let row = |r: &Range| QueueRow {
        key: Item::Range(r.start, r.end).key(),
        title: format!("{:#x} to {:#x}", r.start, r.end),
        side: None,
        note: format!(
            "{} address{} · {} function{}",
            r.addresses,
            if r.addresses == 1 { "" } else { "es" },
            r.functions,
            if r.functions == 1 { "" } else { "s" }
        ),
        tag: None,
        selected: selected(Item::Range(r.start, r.end)),
        hover: None,
        remark: None,
    };
    let unnamed: Vec<QueueRow> = ranges
        .iter()
        .filter(|r| !r.api && r.structure.is_none())
        .map(row)
        .collect();
    out.push(group(
        "unnamed",
        "Unnamed ranges",
        UNNAMED_NOTE,
        RowTone::Plain,
        unnamed,
    ));
    let api: Vec<QueueRow> = ranges.iter().filter(|r| r.api).map(row).collect();
    out.push(group(
        "api",
        "Belongs in a header",
        HEADER_NOTE,
        RowTone::Header,
        api,
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proposal(offset: u64, size: u64, name: &str, ty: Option<&str>, fact: &str) -> FieldProposal {
        FieldProposal {
            offset,
            size,
            name: name.into(),
            ty: ty.map(str::to_string),
            fact: fact.into(),
            edit: Edit::Undo,
            padding: None,
        }
    }

    /// A dismissed proposal is keyed by what the measurement says of it: the same proposal stays
    /// dismissed, one a new measurement changed is another. The control: a proposal elsewhere is
    /// another key.
    #[test]
    fn a_dismissed_proposal_comes_back_only_when_the_measurement_changes_it() {
        let a = proposal(4, 4, "field_0x4", None, "1 4-byte read at +0x4");
        let same = proposal(4, 4, "field_0x4", None, "1 4-byte read at +0x4");
        let measured_again = proposal(4, 4, "field_0x4", None, "2 4-byte read at +0x4");
        let k = dismissed_key("libSceTiny.sprx", "TinyState", &a);
        assert_eq!(k, dismissed_key("libSceTiny.sprx", "TinyState", &same));
        assert_ne!(
            k,
            dismissed_key("libSceTiny.sprx", "TinyState", &measured_again)
        );
        let elsewhere = proposal(8, 4, "field_0x8", None, "1 4-byte read at +0x4");
        assert_ne!(k, dismissed_key("libSceTiny.sprx", "TinyState", &elsewhere));
    }

    /// A proposal is asked in the board's words: an array, one value, one field. The control: a
    /// proposal with no type is a field by its offset's name.
    #[test]
    fn a_proposal_is_asked_in_the_board_s_words() {
        let mib = proposal(0xc, 40, "mib", Some("int [10]"), "");
        assert_eq!(
            "Bytes +0xc to +0x34 look like an array",
            proposal_question(&mib)
        );
        assert_eq!("int mib[10]", proposal_value(&mib));
        let one = proposal(4, 4, "field_0x4", None, "");
        assert_eq!("Bytes +0x4 to +0x8 are one field", proposal_question(&one));
        assert_eq!("field_0x4", proposal_value(&one));
    }

    /// ATL-59.21: padding is asked as bytes never touched, said as padding, labelled as untouched
    /// bytes (ATL-55.13), and why says where its rounding ends: the structure's size, else the
    /// next field. The control: the same bytes without `padding` are asked as an array.
    #[test]
    fn padding_is_asked_as_bytes_never_touched() {
        let mut pad = proposal(0x34, 4, "pad_34", Some("uint8_t [4]"), "");
        pad.padding = Some(8);
        assert_eq!(
            "4 bytes at +0x34 are never touched",
            proposal_question(&pad)
        );
        assert_eq!("padding, uint8_t pad_34[4]", proposal_value(&pad));
        assert_eq!("4 untouched bytes at +0x34", proposal_label(&pad));
        let s = |size: u64, instances: usize| ImageStructure {
            reading_at: None,
            union: false,
            at: StructureAt {
                function: FunctionId::base("libkernel", "f"),
                name: "SysctlMibCache".into(),
            },
            size,
            path: String::new(),
            image: String::new(),
            rows: vec![],
            instances: (0..instances)
                .map(|i| atlas_api::Instance {
                    name: format!("g{i}"),
                    at: 0x58040 + 0x38 * i as u64,
                    count: 1,
                })
                .collect(),
            faults: vec![],
            users: vec![],
            size_unknown: false,
            pointed_by: Vec::new(),
        };
        assert_eq!(
            "No code touches them through any of its 2 instances. They only round +0x34 up to \
             the structure's 56 bytes, a multiple of 8.",
            padding_why(&s(56, 2), &pad, 8)
        );
        assert_eq!(
            "instances at 0x58040 and 0x58078",
            instances_said(&s(56, 2))
        );
        let stride = |p: &FieldProposal| {
            proposal_evidence(&s(56, 2), p)
                .iter()
                .any(|e| e.text == "g1 starts at 0x58078, 56 bytes after g0.")
        };
        assert!(stride(&pad));
        assert!(padding_why(&s(64, 1), &pad, 8).contains(
            "through g0. They only round +0x34 up to +0x38, where the next field begins"
        ));
        pad.padding = None;
        assert!(
            !stride(&pad),
            "control: no stride said of a field's proposal"
        );
        assert_eq!(
            "Bytes +0x34 to +0x38 look like an array",
            proposal_question(&pad)
        );
        assert_eq!("Bytes +0x34 to +0x38", proposal_label(&pad));
    }

    /// The groups are the board's, in its order, every one drawn; a range a structure is laid
    /// over is not an unnamed range. The control: one handed out belongs in a header.
    #[test]
    fn the_groups_are_the_board_s() {
        let r = |start: u64, structure: Option<&str>, api: bool| Range {
            start,
            end: start + 8,
            addresses: 2,
            functions: 1,
            structure: structure.map(str::to_string),
            api,
        };
        let ranges = [
            r(0x10, None, false),
            r(0x20, Some("S"), false),
            r(0x30, None, true),
        ];
        let g = groups(None, &ranges, None);
        let titles: Vec<&str> = g.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(
            vec![
                "Structures",
                "Named globals",
                "Unnamed ranges",
                "Belongs in a header"
            ],
            titles
        );
        assert_eq!(1, g[2].rows.len());
        assert_eq!("0x10 to 0x18", g[2].rows[0].title);
        assert_eq!(1, g[3].rows.len(), "control");
    }
}
