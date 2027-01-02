//! Constants (docs/ui/redesign.md 4, boards `Constants` and `Family`, ATL-55.9; ATL-2.6, ATL-15):
//! the arguments whose callers pass plain numbers. The queue lists them, your move where a value
//! is still a number nobody chose to leave, ready where every value has a name or is left a
//! number; the families of names they draw from under them. The material is what callers pass,
//! each value with its call sites and its name; the result is the header fragment and every call
//! site as the C reads; the steps are the names, where they apply, each value with no name, ready.
//! A new family is the panel in the floating panel ([`super::family_panel`]); removing a family
//! asks a small confirmation. An argument's values row in the function view opens it here.

use std::collections::BTreeSet;

use egui::{Id, RichText, Ui};

use atlas_api::{
    ArgValues, ArgumentDetails, ArgumentRow, Atlas, BindTarget, Command, ConstantList, ConstantSet,
    Edit, FamilyProposal, FamilyYield, FormFor, FunctionId, Refusal, SetKind,
};

use super::family_panel::{self, FamilyPanel};
use super::function::{draw, Card, CardProposal};
use super::own::Own;
use crate::atoms::Mark;
use crate::blocks::shell::column;
use crate::blocks::step_card::Tone;
use crate::blocks::{
    Columns, EvidenceColumn, EvidenceItem, FieldRow, FieldTable, FloatingPanel, Queue, QueueAction,
    QueueGroup, QueueRow, QueueScope, ResultPanel, RowMark, RowState, RowTone, Status,
    StepCardAction, StepList as StepListBlock, StepRow, TableAction,
};
use crate::theme::{SourceKind, Tokens};
use crate::{LineAt, Selection};

/// The queue's search, its scope's question and its groups' titles (board `Constants`).
pub const SEARCH: &str = "Find an argument or a family";
pub const SCOPE: &str = "Show the arguments of";
pub const FAMILIES: &str = "Families of names";
/// The button that makes a family of names (section 3: a set of constants is a family of names).
pub const NEW_FAMILY: &str = "A new family…";
/// The function view's button that makes a family for one argument: it opens the argument here.
pub const FAMILY_FOR_IT: &str = "A family of names for it…";
/// The card's secondary on the names step (board `Constants`).
pub const MY_OWN: &str = "My own values…";
/// The material's note (board `Constants`).
pub const MEASURED_NOTE: &str =
    "The values and their call sites are measured. You choose the names and where they apply.";
pub const EVIDENCE_NOTE: &str =
    "Only what bears on this step. Click a call site to open the code around it.";
/// A family's confirmation.
pub const REMOVE: &str = "Remove the family…";
pub const REMOVE_IT: &str = "Remove it";

/// What Constants works on: an argument, or a family of names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    Argument((FunctionId, usize)),
    Family(String),
}

impl Item {
    fn key(&self) -> String {
        match self {
            Item::Argument((f, p)) => format!("arg:{}/{p}", crate::function_key::of(f, "/")),
            Item::Family(s) => format!("set:{s}"),
        }
    }
}

/// An argument's step (board `Constants`): its names, where they apply, a value with no name,
/// ready.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Names,
    AppliesTo,
    Value(i64, String),
    Ready,
}

/// One step: what it is, where it stands, what it holds, who says so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub kind: Kind,
    pub done: bool,
    pub skipped: bool,
    pub value: String,
    pub by: Option<SourceKind>,
}

impl Step {
    pub fn label(&self) -> String {
        match &self.kind {
            Kind::Names => "Names".into(),
            Kind::AppliesTo => "Applies to".into(),
            Kind::Value(_, w) => format!("Value {w}"),
            Kind::Ready => "Ready".into(),
        }
    }

    /// Its key, as the viewer's own state keeps it skipped.
    pub fn key(&self, argument: &(FunctionId, usize)) -> String {
        let k = match &self.kind {
            Kind::Names => "names".to_string(),
            Kind::AppliesTo => "applies".to_string(),
            Kind::Value(v, _) => format!("value:{v}"),
            Kind::Ready => "ready".to_string(),
        };
        format!(
            "constant:{}:{}:{k}",
            crate::function_key::of(&argument.0, ":"),
            argument.1
        )
    }
}

/// The type an argument's names may apply to everywhere, where its parameter has one.
pub fn type_target(d: &ArgumentDetails) -> Option<String> {
    d.make.targets.iter().find_map(|(t, _)| match t {
        BindTarget::Type { ty } => Some(ty.clone()),
        _ => None,
    })
}

/// What names apply to where they apply to this argument alone, as atlas-app offers it: its
/// parameter, or a libc function's parameter by its name.
pub fn own_target(d: &ArgumentDetails) -> BindTarget {
    d.make
        .targets
        .iter()
        .map(|(t, _)| t)
        .find(|t| !matches!(t, BindTarget::Type { .. }))
        .cloned()
        .unwrap_or_else(|| BindTarget::Param {
            function: d.row.argument.0.clone(),
            param: d.row.argument.1,
        })
}

/// The values a step asks a name of: the bound family's gaps, else what the family proposed
/// misses.
pub fn unnamed(d: &ArgumentDetails) -> Vec<(i64, String)> {
    let gap_words: Vec<String> = if d.row.set.is_some() {
        d.gaps.clone()
    } else {
        proposed_family(d)
            .map(|f| f.misses.clone())
            .unwrap_or_default()
    };
    d.passed
        .iter()
        .filter(|p| gap_words.contains(&p.words))
        .map(|p| (p.value, p.words.clone()))
        .collect()
}

/// The edit an argument's names step proposes: the family that exists applied to it, or the
/// FreeBSD family proposed made, its first #define as the source (a number's Read it as… sends
/// the same edit).
pub fn names_edit(d: &ArgumentDetails, yielded: Option<&FamilyYield>) -> Option<Edit> {
    let library = d.row.argument.0.library.clone();
    let param = own_target(d);
    if let Some(existing) = &d.make.existing {
        let source = d
            .sets
            .iter()
            .find(|s| s.set == *existing)
            .and_then(|s| s.source.clone())?;
        return Some(Edit::ConstantBind {
            library,
            set: existing.clone(),
            target: param,
            source,
        });
    }
    let from = d.make.from.clone()?;
    let source = yielded
        .and_then(|y| y.source.clone())
        .or_else(|| d.make.source.clone());
    Some(Edit::ConstantMake {
        library,
        set: d.make.name.clone(),
        kind: d.make.kind,
        base: d.make.base.clone(),
        from: Some(from),
        values: Vec::new(),
        bind: Some(param),
        source,
    })
}

/// The FreeBSD family an argument's names step proposes, where it proposes one.
pub fn proposed_family(d: &ArgumentDetails) -> Option<&FamilyProposal> {
    d.families
        .iter()
        .find(|f| Some(&f.family) == d.make.from.as_ref())
}

/// An argument's steps (board `Constants`), each with where it stands; a step the viewer skipped
/// (a value left a number, the names left to this argument) counts as settled.
pub fn steps(
    d: &ArgumentDetails,
    set: Option<&ConstantSet>,
    skipped: &BTreeSet<String>,
) -> Vec<Step> {
    let a = &d.row.argument;
    let bound = d.row.set.is_some();
    let mut out = vec![Step {
        kind: Kind::Names,
        done: bound,
        skipped: false,
        value: match (&d.row.set, set.and_then(|s| s.from.as_ref())) {
            (Some(_), Some(f)) => format!("{}* from {}", f.prefix, f.header),
            (Some(n), None) => format!("{n}, names of your own"),
            _ => String::new(),
        },
        by: set.map(|s| {
            if s.from.is_some() {
                SourceKind::Freebsd
            } else {
                SourceKind::You
            }
        }),
    }];
    let to_type = d.row.via.as_deref() == Some("type");
    let applies = Step {
        kind: Kind::AppliesTo,
        done: bound && (to_type || type_target(d).is_none()),
        skipped: false,
        value: if to_type {
            format!("the type {}", d.row.ty.clone().unwrap_or_default())
        } else {
            "this argument only".into()
        },
        by: Some(if to_type {
            SourceKind::Freebsd
        } else {
            SourceKind::You
        }),
    };
    let skip = bound && !applies.done && skipped.contains(&applies.key(a));
    out.push(Step {
        skipped: skip,
        ..applies
    });
    for (v, w) in unnamed(d) {
        let s = Step {
            kind: Kind::Value(v, w),
            done: false,
            skipped: false,
            value: "left as a number".into(),
            by: Some(SourceKind::You),
        };
        let skip = skipped.contains(&s.key(a));
        out.push(Step { skipped: skip, ..s });
    }
    let all = out.iter().all(|s| s.done || s.skipped);
    out.push(Step {
        kind: Kind::Ready,
        done: all,
        skipped: false,
        value: "nothing left".into(),
        by: Some(SourceKind::You),
    });
    out
}

/// The step shown: the one jumped to, else the first neither done nor skipped.
pub fn next(steps: &[Step], jumped: Option<usize>) -> Option<usize> {
    jumped
        .filter(|i| *i < steps.len())
        .or_else(|| steps.iter().position(|s| !s.done && !s.skipped))
}

/// Values in a list, as a sentence says them: `0, 4, 12 and 19`.
fn list_words(v: &[String]) -> String {
    match v {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

/// What is left of an argument, as its queue row says it (board `Constants`).
pub fn left_words(r: &ArgumentRow) -> String {
    let joined = |v: &[String]| v.join(", ");
    match &r.set {
        None if r.values.is_empty() => format!("{} values passed, no names yet", r.passed),
        None => format!(
            "values {} {} no names",
            joined(&r.values),
            if r.values.len() == 1 { "has" } else { "have" }
        ),
        Some(s) if r.gaps.is_empty() => format!("names come from {s}"),
        Some(s) => format!(
            "names come from {s} · {} {} no name",
            joined(&r.gaps),
            if r.gaps.len() == 1 { "has" } else { "have" }
        ),
    }
}

/// Whether an argument's row is ready: a family names it and every value it is passed has a name
/// or is left a number by the viewer.
pub fn row_ready(r: &ArgumentRow, skipped: &BTreeSet<String>) -> bool {
    r.set.is_some()
        && r.gaps.iter().all(|g| {
            let value = family_panel::parse_value(g).unwrap_or_default();
            skipped.contains(&format!(
                "constant:{}:{}:value:{value}",
                crate::function_key::of(&r.argument.0, ":"),
                r.argument.1
            ))
        })
}

/// An argument's label: `clock_gettime · argument 1`.
pub fn label(row: &ArgumentRow) -> String {
    format!(
        "{} · {}",
        row.function,
        crate::words::argument(row.argument.1)
    )
}

/// A call site of the argument as the C reads it: `clock_gettime(4, …);`.
pub fn call_words(function: &str, position: usize, value: &str) -> String {
    let before = "…, ".repeat(position);
    format!("{function}({before}{value}, …);")
}

fn send(atlas: &mut dyn Atlas, edit: Edit) -> Result<(), Refusal> {
    let against = atlas.revision();
    atlas.command(Command { against, edit }).map(|_| ())
}

/// The source a family's own values are offered first.
fn set_source(atlas: &dyn Atlas, library: &str, set: &str) -> Option<atlas_api::SourceLine> {
    atlas
        .constant_set(atlas.revision(), library, set)
        .ok()
        .and_then(|s| s.steps.sources.first().cloned())
}

#[derive(Default)]
pub struct ConstantsView {
    item: Option<Item>,
    /// The step jumped to from the step list, for the item shown.
    jumped: Option<usize>,
    /// What is typed for the step shown: a value's name.
    typed: String,
    /// The source a value's name is written with, where "change" opened its form.
    source: Option<crate::components::SourceChoice>,
    /// The panel in the floating panel (board `Family`).
    pub panel: Option<FamilyPanel>,
    /// The panel that changes a family's type, in the floating panel (decision-24).
    pub base_panel: Option<super::base_panel::BasePanel>,
    /// The panel's Use it enabled before FreeBSD's family answered (only a control of the
    /// tests sets it).
    pub early: bool,
    /// The panel asked for an argument whose details have not answered yet: (own, value).
    opening: Option<((FunctionId, usize), bool, Option<i64>)>,
    removing: bool,
    search: String,
    refused: Option<String>,
    /// What the last edit made here changed: the values it named, at the revision it made.
    changed: Option<(atlas_api::Revision, Vec<String>)>,
}

impl ConstantsView {
    /// Whether a panel that edits is open in the floating panel.
    pub fn editing(&self) -> bool {
        self.panel.is_some()
            || self.base_panel.is_some()
            || self
                .source
                .as_ref()
                .is_some_and(crate::components::SourceChoice::is_open)
    }

    /// Shows the argument `argument` (ATL-55.7: a number's Open this argument in Constants).
    pub fn open_argument(&mut self, argument: (FunctionId, usize)) {
        self.open(Item::Argument(argument));
    }

    /// Shows the family `set` (an argument's values row's link).
    pub fn open_family(&mut self, set: &str) {
        self.open(Item::Family(set.to_string()));
    }

    /// Shows the argument with the panel that makes a family for it open: names of one's own
    /// where `own`, `value` the first (a number's Give this value a name of your own…).
    pub fn name_values(&mut self, argument: (FunctionId, usize), own: bool, value: Option<i64>) {
        self.open(Item::Argument(argument.clone()));
        self.opening = Some((argument, own, value));
    }

    /// Shows the argument at the step of `value`, where it has one (a number's Give this value a
    /// name of your own…, where a family names the argument already).
    pub fn name_value(
        &mut self,
        argument: (FunctionId, usize),
        value: i64,
        atlas: &dyn Atlas,
        own: &Own,
    ) {
        self.open(Item::Argument(argument.clone()));
        if let Ok(d) = atlas.constant_argument(atlas.revision(), &argument) {
            let st = steps(&d, None, &own.skipped);
            self.jumped = st
                .iter()
                .position(|s| matches!(s.kind, Kind::Value(v, _) if v == value));
        }
    }

    fn open(&mut self, item: Item) {
        if self.item.as_ref() != Some(&item) {
            self.jumped = None;
            self.typed.clear();
            self.source = None;
            self.refused = None;
            self.panel = None;
            self.base_panel = None;
            self.removing = false;
        }
        self.item = Some(item);
    }

    pub fn item(&self) -> Option<&Item> {
        self.item.as_ref()
    }

    /// The key the shell folds the queue by.
    pub fn subject(&self) -> Option<String> {
        self.item.as_ref().map(Item::key)
    }

    /// Whether the argument shown is ready (nothing left), where that is answered.
    pub fn ready(&self, atlas: &dyn Atlas, own: &Own) -> Option<bool> {
        match &self.item {
            Some(Item::Argument(a)) => {
                let d = atlas.constant_argument(atlas.revision(), a).ok()?;
                let set = d
                    .row
                    .set
                    .as_ref()
                    .and_then(|s| atlas.constant_set(atlas.revision(), &a.0.library, s).ok());
                let st = steps(&d, set.as_ref(), &own.skipped);
                Some(st.last().is_some_and(|s| s.done))
            }
            _ => None,
        }
    }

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
        let list = atlas.constants(rev, &library);
        if let Some(Item::Argument((f, _))) = &self.item {
            if f.library != library {
                self.item = None;
            }
        }
        if self.item.is_none() {
            if let Ok(l) = &list {
                self.item = first_item(l, &own.skipped);
            }
        }
        // The panel asked for an argument opens once its details have answered.
        if let Some((a, mine, value)) = self.opening.clone() {
            match atlas.constant_argument(rev, &a) {
                Err(Refusal::Loading) => {}
                Err(r) => {
                    self.refused = Some(crate::words::refusal(&r));
                    self.opening = None;
                }
                Ok(d) => {
                    self.panel = Some(FamilyPanel::for_argument(&d, mine, value));
                    self.opening = None;
                }
            }
        }
        // The queue.
        let mut pick = None;
        let mut new_family = false;
        if let Some(q) = cols.queue {
            let item = self.item.clone();
            let search = &mut self.search;
            column(ui, q, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("constants-list")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let (p, n) = queue(ui, t, &library, &list, item.as_ref(), search, own);
                        pick = p;
                        new_family = n;
                    });
            });
        }
        if new_family {
            self.panel = Some(FamilyPanel::new_in(&library));
        }
        let mut panel_at = None;
        match self.item.clone() {
            Some(Item::Argument(a)) => {
                self.argument(ui, atlas, sel, own, cols, strip, &a, &mut panel_at)
            }
            Some(Item::Family(name)) => self.family(ui, t, atlas, cols, strip, &library, &name),
            None => {
                column(ui, cols.material, |ui| {
                    crate::views::quiet(ui, "No argument of this library is passed plain numbers.");
                });
            }
        }
        // The panel, in the floating panel.
        if let Some(p) = &mut self.panel {
            p.early = self.early;
        }
        // Owner, 2026-10-15: every panel floats over the columns, one at a time.
        if self.panel.is_some() {
            let mut done = family_panel::Done::Open;
            let line: Option<LineAt> = sel.line.clone();
            let out =
                FloatingPanel::new(crate::words::FLOATING_FAMILY, cols.panel).show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("constants-panel")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if let Some(p) = &mut self.panel {
                                done = p.ui(ui, atlas, line.as_ref());
                            }
                        });
                });
            panel_at = Some(out.rect);
            if out.closed {
                done = family_panel::Done::Closed;
            }
            match done {
                family_panel::Done::Open => {}
                family_panel::Done::Closed => self.panel = None,
                family_panel::Done::Made(set) => {
                    let for_argument = self.panel.as_ref().and_then(|p| p.argument.clone());
                    self.panel = None;
                    self.jumped = None;
                    if for_argument.is_none() {
                        self.open(Item::Family(set));
                    }
                }
            }
        }
        // decision-24: a family's type changed, in the floating panel too.
        if let (None, true) = (&self.panel, self.base_panel.is_some()) {
            let mut done = super::base_panel::Done::Open;
            let line: Option<LineAt> = sel.line.clone();
            let out = FloatingPanel::new(crate::words::FLOATING_TYPE, cols.panel).show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("constants-base-panel")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if let Some(p) = &mut self.base_panel {
                            done = p.ui(ui, atlas, line.as_ref());
                        }
                    });
            });
            panel_at = Some(out.rect);
            if out.closed {
                done = super::base_panel::Done::Closed;
            }
            match done {
                super::base_panel::Done::Open => {}
                super::base_panel::Done::Closed | super::base_panel::Done::Changed => {
                    self.base_panel = None;
                }
            }
        }
        if let Some(i) = pick {
            self.open(i);
        }
        panel_at
    }

    /// An argument (board `Constants`): what callers pass, the header fragment and the call
    /// sites, its steps; their evidence.
    #[allow(clippy::too_many_arguments)]
    fn argument(
        &mut self,
        ui: &mut Ui,
        atlas: &mut dyn Atlas,
        sel: &mut Selection,
        own: &mut Own,
        cols: &Columns,
        strip: &mut dyn FnMut(&mut Ui),
        a: &(FunctionId, usize),
        panel_at: &mut Option<egui::Rect>,
    ) {
        let rev = atlas.revision();
        let d = match atlas.constant_argument(rev, a) {
            Ok(d) => d,
            Err(r) => {
                column(ui, cols.material, |ui| {
                    crate::views::unread(ui, &r);
                });
                return;
            }
        };
        let set = d
            .row
            .set
            .as_ref()
            .and_then(|s| atlas.constant_set(rev, &a.0.library, s).ok());
        let st = steps(&d, set.as_ref(), &own.skipped);
        let shown = next(&st, self.jumped);
        let step = shown.map(|i| st[i].clone());
        let family = proposed_family(&d).cloned();
        let yielded: Option<FamilyYield> = match &d.make.from {
            Some(f) if d.row.set.is_none() => {
                atlas.constant_family(rev, &a.0.library, f, Some(a)).ok()
            }
            _ => None,
        };
        let edits = self.edits(atlas, &d, set.as_ref(), step.as_ref(), yielded.as_ref());
        let changed = self
            .changed
            .as_ref()
            .filter(|(r, _)| *r == rev)
            .map(|(_, v)| v.clone())
            .unwrap_or_default();
        let outlined: Vec<String> = match step.as_ref().map(|s| &s.kind) {
            Some(Kind::Names) => d.passed.iter().map(|p| p.words.clone()).collect(),
            Some(Kind::Value(_, w)) => vec![w.clone()],
            _ => Vec::new(),
        };
        // The material: what callers pass.
        column(ui, cols.material, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("constants-material")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    material(
                        ui,
                        &d,
                        set.as_ref(),
                        &outlined,
                        &changed,
                        &st,
                        step.as_ref(),
                    );
                });
        });
        // The result, the strip, the step and every step.
        let mut act = None;
        let mut jump = None;
        if let Some(r) = cols.result {
            column(ui, r, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("constants-result")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 10.0;
                        result(
                            ui,
                            atlas,
                            &d,
                            set.as_ref(),
                            step.as_ref(),
                            yielded.as_ref(),
                            &changed,
                            &self.typed,
                        );
                        strip(ui);
                        let card = match &step {
                            Some(s) => self.card(
                                &d,
                                set.as_ref(),
                                &st,
                                s,
                                family.as_ref(),
                                yielded.as_ref(),
                                &edits,
                            ),
                            None => {
                                let mut c = Card::of(
                                    "Done".into(),
                                    format!("{} is ready", label(&d.row)),
                                    "Every value has a name, or you chose to leave it a number. \
                                     The list is open again on the left."
                                        .into(),
                                );
                                c.tone = Tone::Done;
                                c
                            }
                        };
                        if let Some(c) = &mut self.source {
                            c.read(&*atlas);
                            c.take_enter(ui.ctx());
                        }
                        act = draw(ui, &card, Id::new(("constants-card", a, shown)));
                        let rows = step_rows(&st, shown);
                        let block: Vec<StepRow> = rows
                            .iter()
                            .map(|(l, v, s, k)| StepRow {
                                label: l,
                                value: v,
                                state: *s,
                                kind: *k,
                            })
                            .collect();
                        jump = StepListBlock::new(&block).show(ui);
                        super::structures::kinds_legend(ui);
                    });
            });
        }
        if let Some(i) = jump {
            if let Some(s) = st.get(i) {
                own.skipped.remove(&s.key(a));
            }
            self.jumped = Some(i);
            self.typed.clear();
        }
        if let (Some(action), Some(s)) = (act, &step) {
            match action {
                StepCardAction::Accept => {
                    if let Some(Ok(edits)) = &edits {
                        if let Err(r) = send(atlas, Edit::together(edits.clone())) {
                            self.refused = Some(crate::words::refusal(&r));
                        } else {
                            self.changed = Some((atlas.revision(), outlined.clone()));
                            self.refused = None;
                            self.jumped = None;
                            self.typed.clear();
                            self.source = None;
                        }
                    }
                }
                StepCardAction::Secondary => match &s.kind {
                    Kind::Names => {
                        self.panel = Some(FamilyPanel::for_argument(&d, true, None));
                    }
                    _ => {
                        own.skipped.insert(s.key(a));
                        self.jumped = None;
                        self.typed.clear();
                    }
                },
                StepCardAction::Typed(_, text) => {
                    self.typed = text;
                    self.refused = None;
                }
                StepCardAction::ChangeSource => {
                    if let (Kind::Value(..), Some(set)) = (&s.kind, &d.row.set) {
                        let of = FormFor::ConstantValue {
                            library: a.0.library.clone(),
                            set: set.clone(),
                        };
                        let offered = set_source(atlas, &a.0.library, set);
                        self.panel = None;
                        self.source
                            .get_or_insert_with(|| {
                                crate::components::SourceChoice::new(of, offered)
                            })
                            .toggle();
                    }
                }
                _ => {}
            }
        }
        // ATL-55.14: the card's source panel, open, floating (owner, 2026-10-15), where no
        // family's panel is.
        let card_source = self.panel.is_none()
            && self.base_panel.is_none()
            && self
                .source
                .as_ref()
                .is_some_and(crate::components::SourceChoice::is_open);
        if card_source {
            let ask = crate::components::Ask {
                subject: step
                    .as_ref()
                    .map(|s| crate::words::step_subject(&s.label().to_lowercase())),
                said: Some(self.typed.trim().to_string()).filter(|t| !t.is_empty()),
            };
            let line = sel.line.clone();
            let out =
                FloatingPanel::new(crate::words::FLOATING_SOURCE, cols.panel).show(ui, |ui| {
                    if let Some(c) = &mut self.source {
                        c.panel_ui(ui, &*atlas, &ask, None, line.as_ref());
                    }
                });
            *panel_at = Some(out.rect);
            if out.closed {
                if let Some(c) = &mut self.source {
                    c.close();
                }
            }
        }
        // The evidence, under any panel.
        if let Some(e) = cols.evidence {
            let (about, items) = match &step {
                Some(s) => (
                    format!("for this step: {}", s.label().to_lowercase()),
                    evidence(&d, s, family.as_ref()),
                ),
                None => ("nothing is open".into(), Vec::new()),
            };
            let mut clicked = None;
            column(ui, e, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("constants-evidence")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        clicked = EvidenceColumn::new(&about, &items)
                            .note(EVIDENCE_NOTE)
                            .show(ui);
                    });
            });
            if clicked.is_some() {
                sel.function = Some(a.0.clone());
                sel.show_code = true;
            }
        }
    }

    /// The edits the step shown makes, or why it makes none.
    fn edits(
        &self,
        atlas: &dyn Atlas,
        d: &ArgumentDetails,
        set: Option<&ConstantSet>,
        step: Option<&Step>,
        yielded: Option<&FamilyYield>,
    ) -> Option<Result<Vec<Edit>, String>> {
        let a = &d.row.argument;
        let library = a.0.library.clone();
        let param = own_target(d);
        match &step?.kind {
            Kind::Names => names_edit(d, yielded).map(|e| Ok(vec![e])),
            Kind::AppliesTo => {
                let name = d.row.set.clone()?;
                let ty = type_target(d)?;
                // Where the names apply rests on what the argument's binding rests on.
                let source = set
                    .and_then(|s| s.bindings.iter().find(|b| b.target == param))
                    .and_then(|b| b.sources.first().cloned())
                    .or_else(|| {
                        d.sets
                            .iter()
                            .find(|s| s.set == name)
                            .and_then(|s| s.source.clone())
                    })?;
                Some(Ok(vec![
                    Edit::ConstantBind {
                        library: library.clone(),
                        set: name.clone(),
                        target: BindTarget::Type { ty },
                        source,
                    },
                    Edit::ConstantUnbind {
                        library,
                        set: name,
                        target: param,
                    },
                ]))
            }
            Kind::Value(v, _) => {
                let name = self.typed.trim().to_string();
                if name.is_empty() {
                    return None;
                }
                let Some(set) = d.row.set.clone() else {
                    return Some(Err(
                        "name the values first: a value's name is one of its family's".into(),
                    ));
                };
                let source = match &self.source {
                    Some(c) => match c.source() {
                        Ok((s, _)) => s,
                        Err(r) => return Some(Err(crate::words::refusal(&r))),
                    },
                    None => match set_source(atlas, &library, &set) {
                        Some(l) => l.pick,
                        None => return Some(Err("say how you know: no source is offered".into())),
                    },
                };
                Some(Ok(vec![Edit::ConstantValue {
                    library,
                    set,
                    value: *v,
                    name,
                    source,
                    name_source: None,
                    note: None,
                    was: None,
                }]))
            }
            Kind::Ready => None,
        }
    }

    /// The card of an argument's step (board `Constants`).
    #[allow(clippy::too_many_arguments)]
    fn card(
        &self,
        d: &ArgumentDetails,
        set: Option<&ConstantSet>,
        st: &[Step],
        s: &Step,
        family: Option<&FamilyProposal>,
        yielded: Option<&FamilyYield>,
        edits: &Option<Result<Vec<Edit>, String>>,
    ) -> Card {
        let i = st.iter().position(|x| x == s).unwrap_or(0);
        let kicker = format!("Next step {} of {}", i + 1, st.len());
        let library = &d.row.argument.0.library;
        let header_of = format!("After this step, {library}.h gets");
        let function = &d.row.function;
        let mut card = match &s.kind {
            Kind::Names => {
                let mut c = Card::of(
                    kicker,
                    "What are these values called?".into(),
                    String::new(),
                );
                match (&d.make.existing, family) {
                    (Some(existing), _) => {
                        let covers = d
                            .sets
                            .iter()
                            .find(|x| x.set == *existing)
                            .map_or(0, |x| x.covers);
                        c.proposal = CardProposal::One(format!("{existing}, a family that exists"));
                        c.reason = format!(
                            "{existing} names {covers} of the {} values callers pass.",
                            d.passed.len()
                        );
                        c.primary = Some((format!("Use {existing}"), None));
                    }
                    (None, Some(f)) => {
                        c.proposal = CardProposal::One(format!(
                            "{}* from FreeBSD's {}",
                            f.family.prefix, f.family.header
                        ));
                        let mut why = format!(
                            "{}, and this family names {} of the {} values callers pass: {}.",
                            capitalised(&crate::words::plain(&f.why)),
                            f.covers.len(),
                            d.passed.len(),
                            list_words(&f.covers)
                        );
                        if !f.misses.is_empty() {
                            why.push_str(&format!(
                                " {} {} not in it and {} a number for now.",
                                list_words(&f.misses),
                                if f.misses.len() == 1 { "is" } else { "are" },
                                if f.misses.len() == 1 { "stays" } else { "stay" }
                            ));
                        }
                        c.reason = why;
                        c.primary = Some((format!("Use {}*", f.family.prefix), None));
                    }
                    (None, None) => {
                        c.proposal = CardProposal::None(
                            "No FreeBSD header names these values, and no family that exists \
                             does."
                                .into(),
                        );
                        c.primary = None;
                    }
                }
                let src = yielded
                    .and_then(|y| y.source.clone())
                    .or_else(|| family.and_then(|f| f.source.clone()));
                c.source = src.map(|s| {
                    (
                        Some(crate::components::source_kind_of(&s)),
                        crate::words::source_said(&s),
                        false,
                        false,
                    )
                });
                // The call sites as they would read.
                if let Some(y) = yielded {
                    let first = d
                        .passed
                        .iter()
                        .find_map(|p| {
                            y.members
                                .iter()
                                .find(|(v, _, _)| *v == p.value && p.value != 0)
                                .map(|(_, n, _)| (p, n))
                        })
                        .or_else(|| {
                            d.passed.iter().find_map(|p| {
                                y.members
                                    .iter()
                                    .find(|(v, _, _)| *v == p.value)
                                    .map(|(_, n, _)| (p, n))
                            })
                        });
                    if let Some((p, n)) = first {
                        c.preview = Some((
                            "After this step, the call sites read".into(),
                            vec![
                                (
                                    Mark::Removed,
                                    call_words(function, d.row.argument.1, &p.words),
                                ),
                                (Mark::Added, call_words(function, d.row.argument.1, n)),
                            ],
                            None,
                        ));
                    }
                }
                c.secondary = Some(MY_OWN.into());
                c
            }
            Kind::AppliesTo => {
                let ty = type_target(d).unwrap_or_default();
                let mut c = Card::of(
                    kicker,
                    "Where do these names apply?".into(),
                    format!(
                        "Every parameter, field and return of the type {ty} picks up the names, \
                         in this library and the others. An argument that has names of its own \
                         keeps them."
                    ),
                );
                c.proposal = CardProposal::One(format!("Everywhere the type {ty} is used"));
                let src = set
                    .and_then(|s| s.bindings.first())
                    .and_then(|b| b.sources.first().cloned());
                c.source = src.map(|s| {
                    (
                        Some(crate::components::source_kind_of(&s)),
                        crate::words::source_said(&s),
                        false,
                        false,
                    )
                });
                c.preview = Some((
                    "After this step".into(),
                    Vec::new(),
                    Some(format!(
                        "No header change. Every {ty} in the C reads with names."
                    )),
                ));
                c.primary = Some((format!("Apply to {ty}"), None));
                c.secondary = Some("Only this argument".into());
                c
            }
            Kind::Value(v, w) => {
                let mut c = Card::of(
                    kicker,
                    format!("{w} has no name"),
                    "A name you type is recorded as your reading of the code and goes into the \
                     header as a #define. Leaving it a number is a valid answer."
                        .into(),
                );
                c.proposal = CardProposal::No;
                c.input_title = format!("your name for {w}");
                let refusal = match edits {
                    Some(Err(why)) => Some(why.clone()),
                    _ => None,
                };
                c.inputs = vec![(String::new(), self.typed.clone(), refusal)];
                let offered = d
                    .row
                    .set
                    .as_ref()
                    .and(set)
                    .and_then(|s| s.steps.sources.first());
                c.source = Some(match (&self.source, offered) {
                    (Some(sc), _) => {
                        let (k, t, _) = crate::components::source_words(sc);
                        (k, t, true, true)
                    }
                    (None, Some(o)) => (
                        Some(crate::components::source_kind_of(&o.pick)),
                        format!("code you read, {}", crate::words::plain(&o.label)),
                        true,
                        true,
                    ),
                    (None, None) => (None, String::new(), true, true),
                });
                let name = self.typed.trim();
                if !name.is_empty() {
                    c.preview = Some((
                        header_of.clone(),
                        vec![(Mark::Added, format!("#define {name} {v}"))],
                        None,
                    ));
                }
                c.primary = Some((
                    if name.is_empty() {
                        "Call it".into()
                    } else {
                        format!("Call it {name}")
                    },
                    (name.is_empty()).then(|| "type its name".to_string()),
                ));
                c.secondary = Some("Leave it a number".into());
                c
            }
            Kind::Ready => {
                let named = d.passed.iter().filter(|p| p.name.is_some()).count();
                let mut c = Card::of(
                    kicker,
                    "Is it ready?".into(),
                    "Nothing else is open: every value has a name, or you chose to leave it a \
                     number."
                        .into(),
                );
                c.proposal =
                    CardProposal::One(format!("{named} of {} values have names", d.passed.len()));
                c.primary = None;
                c
            }
        };
        if let Some(why) = &self.refused {
            card.refusal = Some((why.clone(), "Refused".into(), Vec::new()));
        }
        if matches!(edits, Some(Err(_))) && !matches!(s.kind, Kind::Value(..)) {
            if let Some(Err(why)) = edits {
                card.refusal = Some((why.clone(), "Refused".into(), Vec::new()));
            }
        }
        card
    }

    /// A family of names shown (board `Constants`: open one to see or add values): its values, the
    /// calls as they read with it, what its names apply to.
    #[allow(clippy::too_many_arguments)]
    fn family(
        &mut self,
        ui: &mut Ui,
        _t: &Tokens,
        atlas: &mut dyn Atlas,
        cols: &Columns,
        strip: &mut dyn FnMut(&mut Ui),
        library: &str,
        name: &str,
    ) {
        let rev = atlas.revision();
        let s = match atlas.constant_set(rev, library, name) {
            Ok(s) => s,
            Err(r) => {
                column(ui, cols.material, |ui| {
                    crate::views::unread(ui, &r);
                });
                return;
            }
        };
        let mut clicked = None;
        let editing = self.panel.as_ref().and_then(|p| match p.editing {
            Some(family_panel::Editing::Value(v)) => Some(v),
            _ => None,
        });
        column(ui, cols.material, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("constants-family")
                .auto_shrink([false, false])
                .show(ui, |ui| clicked = family_material(ui, &s, editing));
        });
        // A value of one's own clicked: the family panel, its row filled, changes it in place.
        // A value a FreeBSD header defines opens nothing (the table says so).
        if let Some(p) = clicked
            .and_then(|i| s.values.get(i))
            .and_then(|v| FamilyPanel::edit_value(&s, v))
        {
            self.base_panel = None;
            self.panel = Some(p);
        }
        let mut rename = false;
        let mut kind = None;
        let mut add = false;
        let mut remove = false;
        let mut confirmed = false;
        let mut unbind = None;
        let mut change_base = false;
        if let Some(r) = cols.result {
            let removing = self.removing;
            column(ui, r, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("constants-family-result")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let tk = Tokens::of(ui.ctx());
                        ui.spacing_mut().item_spacing.y = 10.0;
                        let lines: Vec<(Mark, &str)> = if s.preview.is_empty() {
                            vec![(Mark::Folded, "No call site passes it a number.")]
                        } else {
                            s.preview
                                .iter()
                                .map(|l| (Mark::Plain, l.as_str()))
                                .collect()
                        };
                        ResultPanel::new(
                            "every call site, as the C reads with it",
                            &lines,
                            Status::Silent,
                        )
                        .show(ui);
                        strip(ui);
                        egui::Frame::new()
                            .fill(tk.colour.raised)
                            .stroke(egui::Stroke::new(1.0, tk.colour.line))
                            .corner_radius(f32::from(tk.radius.card))
                            .inner_margin(egui::Margin::same(tk.space.card as i8))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.spacing_mut().item_spacing.y = tk.space.card_gap;
                                ui.label(
                                    RichText::new("Where its names apply")
                                        .font(tk.bold_in(ui.ctx(), tk.text.body))
                                        .color(tk.colour.bright),
                                );
                                // decision-24: a family is a type, so its names apply wherever
                                // a return, an argument or a field is typed as it, then where
                                // a binding applies them.
                                let typed: Vec<&atlas_api::UsedBy> =
                                    s.used_by.iter().filter(|u| u.via == "typed").collect();
                                if s.bindings.is_empty() && typed.is_empty() {
                                    ui.label(
                                        RichText::new(NOWHERE_YET)
                                            .font(tk.font(tk.text.small))
                                            .color(tk.colour.muted),
                                    );
                                }
                                for u in typed {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(
                                            RichText::new(typed_said(u))
                                                .font(tk.font(tk.text.body))
                                                .color(tk.colour.fg),
                                        );
                                        ui.label(
                                            RichText::new(TYPED_AS_IT)
                                                .font(tk.font(tk.text.small))
                                                .color(tk.colour.muted),
                                        );
                                    });
                                }
                                for b in &s.bindings {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(
                                            RichText::new(binding_said(b))
                                                .font(tk.font(tk.text.body))
                                                .color(tk.colour.fg),
                                        );
                                        if ui
                                            .add(
                                                crate::atoms::Button::new(
                                                    "No longer",
                                                    crate::atoms::ButtonKind::Secondary,
                                                )
                                                .small(),
                                            )
                                            .clicked()
                                        {
                                            unbind = Some(b.target.clone());
                                        }
                                    });
                                }
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new("how they mix")
                                            .font(tk.font(tk.text.small))
                                            .color(tk.colour.muted),
                                    );
                                    for (k, words) in [
                                        (SetKind::Enum, family_panel::ONE_AT_A_TIME),
                                        (SetKind::Flags, family_panel::FLAGS),
                                    ] {
                                        if crate::blocks::shell::choice(ui, words, s.kind == k)
                                            .clicked()
                                            && s.kind != k
                                        {
                                            kind = Some(k);
                                        }
                                    }
                                });
                                // decision-24: a family of one's own is a type of its base,
                                // changed in the panel; a name FreeBSD declares is FreeBSD's.
                                if !s.freebsd_type {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(
                                            RichText::new(family_panel::BASE)
                                                .font(tk.font(tk.text.small))
                                                .color(tk.colour.muted),
                                        );
                                        ui.label(
                                            RichText::new(s.base.as_deref().unwrap_or("none yet"))
                                                .font(tk.font(tk.text.body))
                                                .color(tk.colour.fg),
                                        );
                                        if ui
                                            .add(
                                                crate::atoms::Button::new(
                                                    super::base_panel::CHANGE,
                                                    crate::atoms::ButtonKind::Secondary,
                                                )
                                                .small(),
                                            )
                                            .clicked()
                                        {
                                            change_base = true;
                                        }
                                    });
                                } else {
                                    ui.label(
                                        RichText::new(FREEBSD_NAME)
                                            .font(tk.font(tk.text.small))
                                            .color(tk.colour.muted),
                                    );
                                }
                                ui.horizontal_wrapped(|ui| {
                                    // A family of one's own is renamed in its panel, every
                                    // place typed or bound as it following (decision-24).
                                    if !s.freebsd_type
                                        && ui
                                            .add(crate::atoms::Button::new(
                                                family_panel::RENAME_IT,
                                                crate::atoms::ButtonKind::Secondary,
                                            ))
                                            .clicked()
                                    {
                                        rename = true;
                                    }
                                    if ui
                                        .add(crate::atoms::Button::new(
                                            "Add a value of my own…",
                                            crate::atoms::ButtonKind::Secondary,
                                        ))
                                        .clicked()
                                    {
                                        add = true;
                                    }
                                    if ui
                                        .add(crate::atoms::Button::new(
                                            REMOVE,
                                            crate::atoms::ButtonKind::Secondary,
                                        ))
                                        .clicked()
                                    {
                                        remove = true;
                                    }
                                });
                                // A small confirmation, the one this screen asks (board `Saving`).
                                if removing {
                                    egui::Frame::new()
                                        .fill(tk.colour.red_fill)
                                        .stroke(egui::Stroke::new(1.0, tk.colour.red_line))
                                        .corner_radius(f32::from(tk.radius.frame))
                                        .inner_margin(egui::Margin::symmetric(10, 8))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(format!(
                                                    "Remove {} and every place its names apply to?",
                                                    s.name
                                                ))
                                                .font(tk.font(tk.text.body))
                                                .color(tk.colour.red_soft),
                                            );
                                            ui.horizontal(|ui| {
                                                if ui
                                                    .add(crate::atoms::Button::new(
                                                        REMOVE_IT,
                                                        crate::atoms::ButtonKind::Primary,
                                                    ))
                                                    .clicked()
                                                {
                                                    confirmed = true;
                                                }
                                                if ui
                                                    .add(crate::atoms::Button::new(
                                                        "Cancel",
                                                        crate::atoms::ButtonKind::Secondary,
                                                    ))
                                                    .clicked()
                                                {
                                                    remove = true;
                                                }
                                            });
                                        });
                                }
                                if let Some(r) = &self.refused {
                                    crate::blocks::Refused::new(r)
                                        .note(crate::words::NOTHING_CHANGED)
                                        .show(ui);
                                }
                            });
                    });
            });
        }
        if remove {
            self.removing = !self.removing;
        }
        let edit = if confirmed {
            Some(Edit::ConstantRemove {
                library: library.to_string(),
                set: s.name.clone(),
            })
        } else if let Some(k) = kind {
            Some(Edit::ConstantKind {
                library: library.to_string(),
                set: s.name.clone(),
                kind: k,
            })
        } else {
            unbind.map(|target| Edit::ConstantUnbind {
                library: library.to_string(),
                set: s.name.clone(),
                target,
            })
        };
        if let Some(e) = edit {
            match send(atlas, e) {
                Ok(()) => {
                    self.refused = None;
                    if confirmed {
                        self.removing = false;
                        self.item = None;
                    }
                }
                Err(r) => self.refused = Some(crate::words::refusal(&r)),
            }
        }
        if add {
            self.base_panel = None;
            let mut p = FamilyPanel::new_in(library);
            p.bind_to(&s);
            self.panel = Some(p);
        }
        if rename {
            self.base_panel = None;
            self.panel = FamilyPanel::rename(&s);
        }
        if change_base {
            self.panel = None;
            self.base_panel = Some(super::base_panel::BasePanel::of(&s));
        }
        if let Some(e) = cols.evidence {
            let items: Vec<EvidenceItem> = s
                .values
                .iter()
                .map(|v| EvidenceItem {
                    kind: Some(match v.origin.as_str() {
                        "freebsd" => SourceKind::Freebsd,
                        "model" => SourceKind::Model,
                        _ => SourceKind::You,
                    }),
                    text: format!("{} is {}.", v.words, v.name),
                    place: crate::words::plain(&v.from),
                    jump: false,
                    // ATL-85: the person's notes, the value's and the family's, on hover.
                    hover: notes_of(v.note.as_deref(), s.note.as_deref(), &s.name),
                })
                .collect();
            column(ui, e, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("constants-family-evidence")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        EvidenceColumn::new("for this family: its names", &items).show(ui);
                    });
            });
        }
    }
}

/// The backend's words of where a family applies, its arguments counted from 1 as the UI counts
/// them: `sceTinyTakesMode argument 0` is `sceTinyTakesMode argument 1`.
pub fn arguments_from_one(words: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let parts: Vec<&str> = words.split(' ').collect();
    let mut k = 0;
    while k < parts.len() {
        if parts[k] == "argument" {
            if let Some(n) = parts
                .get(k + 1)
                .and_then(|n| n.trim_end_matches(',').parse::<usize>().ok())
            {
                let comma = if parts[k + 1].ends_with(',') { "," } else { "" };
                out.push(format!("{}{comma}", crate::words::argument(n)));
                k += 2;
                continue;
            }
        }
        out.push(parts[k].to_string());
        k += 1;
    }
    out.join(" ")
}

fn capitalised(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// The step list's rows.
fn step_rows(
    st: &[Step],
    shown: Option<usize>,
) -> Vec<(String, String, RowState, Option<SourceKind>)> {
    st.iter()
        .enumerate()
        .map(|(i, s)| {
            let state = if Some(i) == shown {
                RowState::Now
            } else if s.done {
                RowState::Done
            } else if s.skipped {
                RowState::Skipped
            } else {
                RowState::Todo
            };
            let value = match state {
                RowState::Now => "now".into(),
                RowState::Done | RowState::Skipped => s.value.clone(),
                _ => "not yet".into(),
            };
            let by = matches!(state, RowState::Done | RowState::Skipped)
                .then_some(s.by)
                .flatten();
            (s.label(), value, state, by)
        })
        .collect()
}

/// What callers pass (board `Constants`): each value, its call sites, its name and where the name
/// comes from; how they mix, where the names apply, the rest of the family.
fn material(
    ui: &mut Ui,
    d: &ArgumentDetails,
    set: Option<&ConstantSet>,
    outlined: &[String],
    changed: &[String],
    st: &[Step],
    step: Option<&Step>,
) {
    let tk = Tokens::of(ui.ctx());
    let c = &tk.colour;
    ui.spacing_mut().item_spacing.y = tk.space.card_gap;
    let r = &d.row;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = tk.space.gap;
        ui.label(
            RichText::new("What callers pass")
                .font(tk.bold_in(ui.ctx(), tk.text.body))
                .color(c.bright),
        );
        let param = [r.ty.as_deref(), r.param.as_deref()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ");
        let mut what = label(r);
        if !param.is_empty() {
            what.push_str(&format!(" · {param}"));
        }
        ui.label(
            RichText::new(what)
                .font(tk.font(tk.text.body))
                .color(c.muted),
        );
    });
    let hint = match (step.map(|s| &s.kind), changed.is_empty()) {
        (Some(Kind::Names), _) => Some("Outlined: the values this step names."),
        (Some(Kind::Value(..)), _) => Some("Outlined: the value this step is about."),
        (_, false) => Some("Green: named by your last edit."),
        _ => None,
    };
    if let Some(h) = hint {
        ui.label(RichText::new(h).font(tk.font(tk.text.small)).color(c.teal));
    }
    let skipped_values: Vec<String> = st
        .iter()
        .filter(|s| s.skipped)
        .filter_map(|s| match &s.kind {
            Kind::Value(_, w) => Some(w.clone()),
            _ => None,
        })
        .collect();
    let rows: Vec<FieldRow> = d
        .passed
        .iter()
        .map(|p| {
            let named = set.and_then(|s| s.values.iter().find(|v| v.value == p.value));
            let (name, dim) = match &p.name {
                Some(n) => (n.clone(), false),
                None => ("no name".into(), true),
            };
            let from = match (named, p.name.is_some()) {
                (Some(v), true) => crate::words::plain(&v.from),
                _ if skipped_values.contains(&p.words) => "left as a number, by your choice".into(),
                _ if set.is_some() => "not in the family".into(),
                _ => String::new(),
            };
            FieldRow {
                offset: p.words.clone(),
                bytes: p.sites.to_string(),
                decl: name,
                dim,
                note: from,
                mark: if changed.contains(&p.words) {
                    RowMark::New
                } else if outlined.contains(&p.words) {
                    RowMark::Now
                } else {
                    RowMark::Plain
                },
            }
        })
        .collect();
    FieldTable::new(&rows)
        .heads(["value", "call sites", "name", "where the name comes from"])
        .show(ui);
    let kind = set.map_or(d.make.kind, |s| s.kind);
    let facts = [
        (
            "how they mix",
            match kind {
                SetKind::Enum => "one value at a time, never combined".to_string(),
                SetKind::Flags => "flags that combine".to_string(),
            },
            set.is_none(),
        ),
        (
            "names apply to",
            match (&r.set, r.via.as_deref()) {
                (None, _) => "nothing yet".to_string(),
                (Some(_), Some("type")) => {
                    format!("the type {}, everywhere", r.ty.clone().unwrap_or_default())
                }
                (Some(_), _) => "this argument only".to_string(),
            },
            false,
        ),
        (
            "rest of family",
            match set {
                None => "no family chosen yet".to_string(),
                Some(s) => {
                    let rest = s.values.iter().filter(|v| v.sites == 0).count();
                    let prefix = s
                        .from
                        .as_ref()
                        .map(|f| format!("{}* ", f.prefix))
                        .unwrap_or_default();
                    format!("{rest} more {prefix}names that no caller here passes")
                }
            },
            false,
        ),
    ];
    for (head, value, measured) in facts {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = tk.space.gap;
            let (rect, _) = ui.allocate_exact_size(egui::vec2(96.0, 16.0), egui::Sense::hover());
            ui.painter().text(
                rect.left_center(),
                egui::Align2::LEFT_CENTER,
                head,
                tk.font(tk.text.small),
                c.muted,
            );
            ui.label(
                RichText::new(value)
                    .font(tk.font(tk.text.small))
                    .color(c.fg),
            );
            if measured {
                ui.add(crate::atoms::Tag::source(SourceKind::Measured).bare());
            }
        });
    }
    ui.add(
        egui::Label::new(
            RichText::new(MEASURED_NOTE)
                .font(tk.font(tk.text.small))
                .color(c.muted),
        )
        .wrap(),
    );
}

/// Whether a line of a header is a comment alone, which the result leaves out as the function's
/// own block does.
fn comment_line(l: &str) -> bool {
    let l = l.trim_start();
    l.starts_with("/*") || l.starts_with('*')
}

/// The result (board `Constants`): the function's declaration and, after it as the header has
/// them (decision-19), the set's lines of the header: its FreeBSD family's `#include` and the
/// person's names as `#define`s; then every call site as the C reads, those the step names marked.
#[allow(clippy::too_many_arguments)]
fn result(
    ui: &mut Ui,
    atlas: &dyn Atlas,
    d: &ArgumentDetails,
    set: Option<&ConstantSet>,
    step: Option<&Step>,
    yielded: Option<&FamilyYield>,
    changed: &[String],
    typed: &str,
) {
    let tk = Tokens::of(ui.ctx());
    let c = &tk.colour;
    let a = &d.row.argument;
    let mut lines: Vec<(Mark, String)> = Vec::new();
    // decision-24: the set's typedef first, before the prototypes, as the header has it.
    let typedef = |l: &&String| l.starts_with("typedef ");
    if let Some(s) = set {
        for l in s.header.iter().filter(typedef) {
            lines.push((Mark::Plain, l.clone()));
        }
    }
    // The function's declaration as its header writes it; one libc declares, as libc does.
    let header: Vec<String> = atlas
        .result(atlas.revision(), &a.0)
        .map(|r| {
            r.header
                .iter()
                .filter(|l| !comment_line(l))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    if header.is_empty() {
        match atlas.declaration(atlas.revision(), &a.0) {
            Ok(decl) => lines.push((
                Mark::Plain,
                super::function::FunctionView::declaration_text(&decl),
            )),
            Err(_) => lines.push((Mark::Folded, format!("{}: its declaration", d.row.function))),
        }
    } else {
        lines.extend(super::step_model::result_lines(&header, None, None, None));
    }
    // The set's lines as the generator writes them, a value just named marked.
    if let Some(s) = set {
        for l in s.header.iter().filter(|l| !comment_line(l) && !typedef(l)) {
            let just = s.values.iter().any(|v| {
                v.origin != "freebsd"
                    && changed.contains(&v.words)
                    && l.starts_with(&format!("#define {} ", v.name))
            });
            let mark = if just { Mark::Changed } else { Mark::Plain };
            lines.push((mark, l.clone()));
        }
    }
    if let (Some(Kind::Value(v, _)), false) = (step.map(|s| &s.kind), typed.trim().is_empty()) {
        lines.push((Mark::WillChange, format!("#define {} {v}", typed.trim())));
    }
    let file = format!("{}.h, exactly what orbsdk gets", a.0.library);
    let drawn: Vec<(Mark, &str)> = lines.iter().map(|(m, s)| (*m, s.as_str())).collect();
    ResultPanel::new(&file, &drawn, Status::Silent).show(ui);
    let own = set.is_some_and(|s| s.values.iter().any(|v| v.origin != "freebsd"));
    let note = match (set.and_then(|s| s.include.as_ref()), own) {
        (Some(h), true) => format!(
            "The #define is yours. FreeBSD's names come with {h}, which the header includes; \
             they are not repeated."
        ),
        (Some(h), false) => format!(
            "FreeBSD's names come with {h}, which the header includes. Only a name of your own \
             becomes a #define."
        ),
        (None, _) => match yielded.and_then(|y| y.include.as_ref()) {
            Some(h) if set.is_none() => format!(
                "FreeBSD's names come with {h}, which the header includes once the family is \
                 taken. Only a name of your own becomes a #define."
            ),
            _ => "Only a name of your own becomes a #define.".to_string(),
        },
    };
    ui.add(egui::Label::new(RichText::new(note).font(tk.font(tk.text.small)).color(c.fg)).wrap());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = tk.space.gap;
        ui.label(
            RichText::new("and in the code")
                .font(tk.bold_in(ui.ctx(), tk.text.body))
                .color(c.bright),
        );
        ui.label(
            RichText::new("every call site, as the C reads")
                .font(tk.font(tk.text.small))
                .color(c.muted),
        );
    });
    let names_now = matches!(step.map(|s| &s.kind), Some(Kind::Names));
    let mut sites: Vec<(Mark, String)> = Vec::new();
    for p in &d.passed {
        let shown = p.name.clone().unwrap_or_else(|| p.words.clone());
        let will = (names_now
            && yielded.is_some_and(|y| y.members.iter().any(|(v, _, _)| *v == p.value)))
            || matches!(step.map(|s| &s.kind), Some(Kind::Value(v, _)) if *v == p.value);
        let mark = if will {
            Mark::WillChange
        } else if changed.contains(&p.words) {
            Mark::Changed
        } else {
            Mark::Plain
        };
        let n = if p.sites == 1 {
            "1 call site".to_string()
        } else {
            format!("{} call sites", p.sites)
        };
        sites.push((
            mark,
            format!("{:<40} {n}", call_words(&d.row.function, a.1, &shown)),
        ));
    }
    let drawn: Vec<(Mark, &str)> = sites.iter().map(|(m, s)| (*m, s.as_str())).collect();
    ResultPanel::new("every call site, as the C reads", &drawn, Status::Silent).show(ui);
}

/// What bears on an argument's step (board `Constants`).
fn evidence(d: &ArgumentDetails, s: &Step, family: Option<&FamilyProposal>) -> Vec<EvidenceItem> {
    let measured = Some(SourceKind::Measured);
    let freebsd = Some(SourceKind::Freebsd);
    match &s.kind {
        Kind::Names => {
            let mut out = vec![EvidenceItem {
                kind: measured,
                text: format!(
                    "Callers pass {}.",
                    list_words(
                        &d.passed
                            .iter()
                            .map(|p| format!(
                                "{} at {} site{}",
                                p.words,
                                p.sites,
                                if p.sites == 1 { "" } else { "s" }
                            ))
                            .collect::<Vec<_>>()
                    )
                ),
                place: "every call site in the store".into(),
                ..EvidenceItem::default()
            }];
            for f in d.families.iter().filter(|f| f.none.is_none()) {
                out.push(EvidenceItem {
                    kind: freebsd,
                    text: format!(
                        "{}* in {}: {} #defines{}.",
                        f.family.prefix,
                        f.family.header,
                        f.defines,
                        if f.covers.is_empty() {
                            ", covers none of the values".to_string()
                        } else {
                            format!(", covers {}", list_words(&f.covers))
                        }
                    ),
                    place: f
                        .source
                        .as_ref()
                        .map(crate::words::source_said)
                        .unwrap_or_else(|| format!("FreeBSD {}", f.family.tree)),
                    ..EvidenceItem::default()
                });
            }
            if let Some(f) = family {
                out.push(EvidenceItem {
                    kind: freebsd,
                    text: format!(
                        "The family is offered because of {}.",
                        crate::words::plain(&f.why)
                    ),
                    ..EvidenceItem::default()
                });
            }
            out
        }
        Kind::AppliesTo => vec![EvidenceItem {
            kind: measured,
            text: format!(
                "{} is declared {}.",
                label(&d.row),
                [d.row.ty.as_deref(), d.row.param.as_deref()]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
            ..EvidenceItem::default()
        }],
        Kind::Value(v, w) => {
            let sites = d
                .passed
                .iter()
                .find(|p| p.value == *v)
                .map_or(0, |p| p.sites);
            let mut out = vec![EvidenceItem {
                kind: measured,
                text: format!(
                    "{} call site{} {w}.",
                    if sites == 1 {
                        "One".to_string()
                    } else {
                        sites.to_string()
                    },
                    if sites == 1 { " passes" } else { "s pass" }
                ),
                place: "open it from the table".into(),
                ..EvidenceItem::default()
            }];
            if let Some(f) = family {
                out.push(EvidenceItem {
                    kind: freebsd,
                    text: format!("No {}* is {w}.", f.family.prefix),
                    place: format!("FreeBSD {}, {}", f.family.tree, f.family.header),
                    ..EvidenceItem::default()
                });
            }
            out
        }
        Kind::Ready => vec![EvidenceItem {
            kind: Some(SourceKind::You),
            text: "Nothing is left: every value has a name, or is left a number by your choice."
                .into(),
            ..EvidenceItem::default()
        }],
    }
}

/// What the family's table says under it: a value of one's own is changed by clicking its row; a
/// value a FreeBSD header defines is that header's.
pub const EDIT_A_VALUE: &str =
    "Click a value of your own (or Enter on it) to change its value, its name, your note or its \
     source.";
pub const FREEBSD_VALUES: &str =
    "The values from FreeBSD's header are that header's, and are not changed here.";

/// Where a family's names apply, where nothing applies them yet; what a place typed as it says.
pub const NOWHERE_YET: &str = "nothing yet: a return or an argument typed as it (a function's \
                               step), or an argument's names step, applies it";
pub const TYPED_AS_IT: &str = "typed as it";
/// A family whose name a pinned FreeBSD header declares: its name is that header's.
pub const FREEBSD_NAME: &str = "its name is the type a FreeBSD header declares: not renamed here";

/// What a place typed as a family is said as: `what sceX returns`, `sceX, argument 1`.
fn typed_said(u: &atlas_api::UsedBy) -> String {
    match (&u.argument, u.label.rsplit_once(" · arg ")) {
        (Some((_, k)), Some((f, _))) => format!("{f}, {}", crate::words::argument(*k)),
        _ => crate::words::plain(&u.label),
    }
}

/// Every place a family's names apply to, in words (decision-24: a family is a type): each place
/// typed as it (what a function returns, an argument's or a field's type), then each binding.
pub fn applies_to(s: &ConstantSet) -> Vec<String> {
    s.used_by
        .iter()
        .filter(|u| u.via == "typed")
        .map(typed_said)
        .chain(s.bindings.iter().map(binding_said))
        .collect()
}

/// What a binding of a family is said as: an argument's with its function (its label is `sceX arg 0`),
/// the argument counted from 1.
fn binding_said(b: &atlas_api::Binding) -> String {
    match &b.target {
        BindTarget::Param { param, .. } => {
            b.label.strip_suffix(&format!(" arg {param}")).map_or_else(
                || crate::words::target_said(&b.target, &b.label),
                |f| format!("{f}, {}", crate::words::argument(*param)),
            )
        }
        _ => crate::words::target_said(&b.target, &b.label),
    }
}

/// A family's values (open one to see or add values): each with its name and where it comes
/// from, each value no name covers; the value whose row was clicked (or its menu asked), by its
/// index among the values.
fn family_material(ui: &mut Ui, s: &ConstantSet, editing: Option<i64>) -> Option<usize> {
    let tk = Tokens::of(ui.ctx());
    let c = &tk.colour;
    ui.spacing_mut().item_spacing.y = tk.space.card_gap;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = tk.space.gap;
        ui.label(
            RichText::new(&s.name)
                .font(tk.bold_in(ui.ctx(), tk.text.body))
                .color(c.bright),
        );
        ui.label(
            RichText::new(format!(
                "{} names · {}",
                s.values.len(),
                crate::words::plain(if s.source.is_empty() {
                    "no values yet"
                } else {
                    &s.source
                })
            ))
            .font(tk.font(tk.text.body))
            .color(c.muted),
        );
    });
    if let Some(u) = &s.unread {
        crate::blocks::Refused::new(&format!(
            "Its FreeBSD family was not read: {}",
            crate::words::plain(u)
        ))
        .show(ui);
    }
    let mut rows: Vec<FieldRow> = s
        .values
        .iter()
        .map(|v| FieldRow {
            offset: v.words.clone(),
            bytes: v.sites.to_string(),
            decl: v.name.clone(),
            dim: false,
            note: crate::words::plain(&v.from),
            // The value the panel changes, outlined.
            mark: if Some(v.value) == editing {
                RowMark::Now
            } else {
                RowMark::Plain
            },
        })
        .collect();
    rows.extend(s.gaps.iter().map(|g| FieldRow {
        offset: g.words.clone(),
        bytes: g.sites.to_string(),
        decl: "no name".into(),
        dim: true,
        note: "stays a number in the C until you name it".into(),
        mark: RowMark::Plain,
    }));
    let clicked = match FieldTable::new(&rows)
        .heads(["value", "call sites", "name", "where the name comes from"])
        .show(ui)
    {
        Some(TableAction::Clicked(i)) | Some(TableAction::Menu(i, _)) => {
            (i < s.values.len()).then_some(i)
        }
        None => None,
    };
    let yours = s.values.iter().any(|v| v.origin != "freebsd");
    let freebsd = s.values.iter().any(|v| v.origin == "freebsd");
    for (shown, words) in [(yours, EDIT_A_VALUE), (freebsd, FREEBSD_VALUES)] {
        if shown {
            ui.add(
                egui::Label::new(
                    RichText::new(words)
                        .font(tk.font(tk.text.small))
                        .color(c.muted),
                )
                .wrap(),
            );
        }
    }
    clicked
}

/// The first item shown: the first argument still the person's move, else the first.
fn first_item(l: &ConstantList, skipped: &BTreeSet<String>) -> Option<Item> {
    l.arguments
        .iter()
        .find(|r| !row_ready(r, skipped))
        .or_else(|| l.arguments.first())
        .map(|r| Item::Argument(r.argument.clone()))
        .or_else(|| {
            l.groups
                .iter()
                .flat_map(|g| &g.rows)
                .next()
                .map(|r| Item::Family(r.name.clone()))
        })
}

/// The queue (board `Constants`): your move, ready, the families of names, A new family under
/// them. The item clicked, and whether a new family was asked for.
fn queue(
    ui: &mut Ui,
    _t: &Tokens,
    library: &str,
    list: &Result<ConstantList, Refusal>,
    item: Option<&Item>,
    search: &mut String,
    own: &Own,
) -> (Option<Item>, bool) {
    let l = match list {
        Err(r) => {
            crate::views::unread(ui, r);
            return (None, false);
        }
        Ok(l) => l,
    };
    let groups = groups(l, item, search, &own.skipped);
    let scope = QueueScope {
        label: SCOPE.into(),
        choices: vec![super::functions::library_choice(library)],
        chosen: 0,
        menus: vec![Vec::new()],
        menu_first: vec![false],
        note: "Arguments and fields whose callers pass plain numbers.".into(),
        note_hover: None,
    };
    let typed = search.clone();
    let mut pick = None;
    match Queue::new("constants", &groups)
        .scope(Some(&scope))
        .search(SEARCH, &typed)
        .show(ui)
    {
        Some(QueueAction::Open(k)) => {
            if let Some(name) = k.strip_prefix("set:") {
                pick = Some(Item::Family(name.to_string()));
            } else if let Some(r) = l
                .arguments
                .iter()
                .find(|r| Item::Argument(r.argument.clone()).key() == k)
            {
                pick = Some(Item::Argument(r.argument.clone()));
            }
        }
        Some(QueueAction::Search(text)) => *search = text,
        _ => {}
    }
    let new = ui
        .add(crate::atoms::Button::new(NEW_FAMILY, crate::atoms::ButtonKind::Secondary).small())
        .clicked();
    (pick, new)
}

/// Constants' groups (board `Constants`): Your move, Ready, Families of names.
pub fn groups(
    l: &ConstantList,
    item: Option<&Item>,
    search: &str,
    skipped: &BTreeSet<String>,
) -> Vec<QueueGroup> {
    let needle = search.trim().to_lowercase();
    let found = |words: &[Option<&String>]| {
        needle.is_empty()
            || words
                .iter()
                .flatten()
                .any(|w| w.to_lowercase().contains(&needle))
    };
    let rows: Vec<&ArgumentRow> = l
        .arguments
        .iter()
        .filter(|r| {
            found(&[
                Some(&r.function),
                r.param.as_ref(),
                r.ty.as_ref(),
                r.set.as_ref(),
                r.proposal.as_ref(),
            ])
        })
        .collect();
    let row = |r: &&ArgumentRow| {
        let i = Item::Argument(r.argument.clone());
        QueueRow {
            key: i.key(),
            title: label(r),
            side: None,
            note: left_words(r),
            tag: None,
            selected: item == Some(&i),
            hover: None,
            remark: None,
        }
    };
    let moves: Vec<QueueRow> = rows
        .iter()
        .filter(|r| !row_ready(r, skipped))
        .map(row)
        .collect();
    let ready: Vec<QueueRow> = rows
        .iter()
        .filter(|r| row_ready(r, skipped))
        .map(row)
        .collect();
    let families: Vec<QueueRow> = l
        .groups
        .iter()
        .flat_map(|g| g.rows.iter())
        .filter(|r| needle.is_empty() || r.name.to_lowercase().contains(&needle))
        .map(|r| {
            let i = Item::Family(r.name.clone());
            QueueRow {
                key: i.key(),
                title: r.name.clone(),
                side: None,
                note: format!(
                    "{} names · {} · {}",
                    r.values,
                    crate::words::plain(&r.badge).replace(" + ", " and "),
                    arguments_from_one(&crate::words::plain(&r.sub))
                ),
                tag: None,
                selected: item == Some(&i),
                hover: None,
                remark: None,
            }
        })
        .collect();
    let group =
        |title: &str, note: &str, tone: RowTone, rows: Vec<QueueRow>, apart: bool| QueueGroup {
            key: title.to_lowercase(),
            title: title.into(),
            count: rows.len(),
            note: note.into(),
            tone,
            rows,
            folded: false,
            apart,
        };
    vec![
        group(
            "Your move",
            "Numbers in the code that could read as names.",
            RowTone::Move,
            moves,
            false,
        ),
        group(
            "Ready",
            "Every value has a name, or you chose to leave it a number.",
            RowTone::Ready,
            ready,
            true,
        ),
        group(
            FAMILIES,
            "What the arguments above draw their names from. Open one to see or add values.",
            RowTone::Plain,
            families,
            false,
        ),
    ]
}

// ---------------------------------------------------------------- the function view's row

/// An argument's values rows, under the function's steps: the family bound to it, through its
/// type or its own, with a link to it; or what callers pass, with the button that opens the
/// argument in Constants, the panel that makes a family for it open (ATL-55.9: no dialog).
#[derive(Default)]
pub struct ValuesRows {
    /// A family a link asked to open, taken by the shell.
    pub open: Option<String>,
    /// An argument whose family is asked for, taken by the shell: Constants opens at it.
    pub family_for: Option<(FunctionId, usize)>,
}

impl ValuesRows {
    /// The values row of argument `position` of `function`, where it has one: drawn in that
    /// argument's step of the function view (ATL-2.6 AC2).
    pub fn arg(
        &mut self,
        ui: &mut Ui,
        t: &Tokens,
        atlas: &mut dyn Atlas,
        (function, position): (&FunctionId, usize),
        _status: &mut Option<String>,
        _line: Option<&LineAt>,
    ) {
        let rev = atlas.revision();
        let Ok(values) = atlas.arg_values(rev, function) else {
            return;
        };
        for v in values.iter().filter(|v| v.position == position) {
            self.row(ui, t, v);
        }
    }

    /// ATL-55.13: one card (boards `Main`, `Constants`): what names the argument's values, or
    /// that nothing does, and the one thing to do about it.
    fn row(&mut self, ui: &mut Ui, _t: &Tokens, v: &ArgValues) {
        use crate::atoms::ButtonKind;
        use crate::blocks::{CardLook, CardPart, InfoCard};
        use crate::theme::Ink;
        let passed = if v.passed.is_empty() {
            String::new()
        } else {
            format!(" · callers pass {}", v.passed.join(", "))
        };
        let head = format!("{} values", crate::words::argument(v.position));
        if let Some(set) = &v.set {
            let via = if v.via.as_deref() == Some("type") {
                "through its type"
            } else {
                "its own"
            };
            let named = format!("{set} · {via} · {} names{passed}", v.names);
            let gaps = format!(
                "not named: {} — each stays a number in the C",
                v.gaps.join(", ")
            );
            let open = format!("Open the family {set}");
            let mut card = InfoCard::new(CardLook::Plain)
                .head(&head, Ink::Muted)
                .part(CardPart::Text(&named, Ink::Fg));
            if !v.gaps.is_empty() {
                card = card.part(CardPart::Small(&gaps, Ink::RedSoft));
            }
            if card
                .primary(&open, ButtonKind::Secondary, None)
                .show(ui)
                .primary
            {
                self.open = Some(set.clone());
            }
            return;
        }
        let none = format!("none{passed}");
        let out = InfoCard::new(CardLook::Plain)
            .head(&head, Ink::Muted)
            .part(CardPart::Text(&none, Ink::Fg))
            .primary(FAMILY_FOR_IT, ButtonKind::Secondary, None)
            .show(ui);
        if out.primary {
            self.family_for = Some((v.function.clone(), v.position));
        }
    }
}

/// ATL-85: what an entry of a family's evidence says on hover of the person's notes: the value's,
/// and the family's, each marked as theirs, never as a source.
pub fn notes_of(value: Option<&str>, family: Option<&str>, set: &str) -> Option<String> {
    let mut out = Vec::new();
    if let Some(n) = value {
        out.push(crate::words::person_note(n));
    }
    if let Some(n) = family {
        out.push(format!("on {set}, {}", crate::words::person_note(n)));
    }
    (!out.is_empty()).then(|| out.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_api::{MakeProposal, PassedValue};

    #[test]
    fn skipped_constant_values_stay_in_their_image_with_base_control() {
        let base = argument(Some("clockid"), Some("own"), &["19"]);
        let mut alternate = base.clone();
        let f = &base.row.argument.0;
        alternate.row.argument.0 = FunctionId::in_image(&f.library, &f.function, "alternate.sprx");
        let step = Step {
            kind: Kind::Value(19, "19".into()),
            done: false,
            skipped: false,
            value: String::new(),
            by: None,
        };
        let skipped = BTreeSet::from([step.key(&alternate.row.argument)]);
        assert!(row_ready(&alternate.row, &skipped));
        assert!(!row_ready(&base.row, &skipped));
        assert_ne!(
            Item::Argument(base.row.argument.clone()).key(),
            Item::Argument(alternate.row.argument.clone()).key()
        );
        let control = BTreeSet::from([step.key(&base.row.argument)]);
        assert!(row_ready(&base.row, &control));
        assert!(!row_ready(&alternate.row, &control));
    }

    fn argument(set: Option<&str>, via: Option<&str>, gaps: &[&str]) -> ArgumentDetails {
        let f = FunctionId::base("libSceTiny", "lLMT9vJAck0");
        let passed = |v: i64, n: Option<&str>| PassedValue {
            value: v,
            words: v.to_string(),
            sites: 1,
            name: n.map(str::to_string),
            by_base: Vec::new(),
        };
        ArgumentDetails {
            row: ArgumentRow {
                argument: (f.clone(), 0),
                function: "clock_gettime".into(),
                param: Some("clock_id".into()),
                ty: Some("clockid_t".into()),
                passed: 2,
                set: set.map(str::to_string),
                via: via.map(str::to_string),
                proposal: None,
                values: vec!["4".into(), "19".into()],
                gaps: gaps.iter().map(|g| g.to_string()).collect(),
            },
            passed: vec![passed(4, set.map(|_| "CLOCK_MONOTONIC")), passed(19, None)],
            gaps: gaps.iter().map(|g| g.to_string()).collect(),
            sets: vec![],
            families: vec![FamilyProposal {
                family: atlas_api::Family {
                    tree: "11".into(),
                    header: "sys/sys/time.h".into(),
                    prefix: "CLOCK_".into(),
                },
                why: "the parameter's type clockid_t".into(),
                defines: 14,
                covers: vec!["4".into()],
                misses: vec!["19".into()],
                source: None,
                none: None,
            }],
            make: MakeProposal {
                existing: None,
                name: "clockid_t".into(),
                kind: SetKind::Enum,
                base: None,
                from: Some(atlas_api::Family {
                    tree: "11".into(),
                    header: "sys/sys/time.h".into(),
                    prefix: "CLOCK_".into(),
                }),
                source: None,
                target: None,
                targets: vec![(
                    BindTarget::Type {
                        ty: "clockid_t".into(),
                    },
                    "the type clockid_t".into(),
                )],
            },
        }
    }

    /// The board's four steps: names, where they apply, each value the family does not name, ready;
    /// with no family yet, only the names are open. The control: a value left a number by the
    /// viewer is settled, and ready follows.
    #[test]
    fn an_argument_s_steps_are_the_board_s() {
        let d = argument(None, None, &[]);
        let st = steps(&d, None, &BTreeSet::new());
        let labels: Vec<String> = st.iter().map(Step::label).collect();
        assert_eq!(vec!["Names", "Applies to", "Value 19", "Ready"], labels);
        assert_eq!(Some(0), next(&st, None));
        let bound = argument(Some("clockid_t"), Some("own"), &["19"]);
        let st = steps(&bound, None, &BTreeSet::new());
        assert_eq!(
            Some(1),
            next(&st, None),
            "where they apply, after the names"
        );
        let mut skipped = BTreeSet::new();
        skipped.insert(st[1].key(&bound.row.argument));
        skipped.insert(st[2].key(&bound.row.argument));
        let st = steps(&bound, None, &skipped);
        assert!(st.last().is_some_and(|s| s.done), "control: ready");
        assert_eq!(None, next(&st, None));
    }

    /// What is left of an argument, in the queue's words (board `Constants`). The control: one
    /// every value of which is named says where its names come from alone.
    #[test]
    fn what_is_left_of_an_argument_is_worded() {
        let d = argument(None, None, &[]);
        assert_eq!("values 4, 19 have no names", left_words(&d.row));
        let b = argument(Some("clockid"), Some("own"), &["99"]);
        assert_eq!(
            "names come from clockid · 99 has no name",
            left_words(&b.row)
        );
        let all = argument(Some("clockid"), Some("own"), &[]);
        assert_eq!("names come from clockid", left_words(&all.row));
        assert!(row_ready(&all.row, &BTreeSet::new()));
        assert!(!row_ready(&b.row, &BTreeSet::new()), "control");
    }

    /// The backend's argument is counted from 1 as the UI counts. The control: other words stay.
    #[test]
    fn a_family_s_arguments_are_counted_from_one() {
        assert_eq!(
            "sceTinyTakesMode argument 1",
            arguments_from_one("sceTinyTakesMode argument 0")
        );
        assert_eq!(
            "the type clockid_t",
            arguments_from_one("the type clockid_t")
        );
    }

    /// A call site reads with the value at its argument's place. The control: the first argument
    /// has nothing before it.
    #[test]
    fn a_call_site_reads_with_the_value_at_its_place() {
        assert_eq!("clock_gettime(4, …);", call_words("clock_gettime", 0, "4"));
        assert_eq!("f(…, 7, …);", call_words("f", 1, "7"));
    }

    /// ATL-85: a value's note and its family's are said as the person's on hover, never as a
    /// source. The control: no note says nothing.
    #[test]
    fn notes_are_said_as_the_person_s() {
        let n = notes_of(Some("set once done"), Some("the status"), "SceTinyStatus")
            .expect("the notes");
        assert!(n.contains("your note, not a source: set once done"), "{n}");
        assert!(n.contains("on SceTinyStatus, your note"), "{n}");
        assert_eq!(notes_of(None, None, "SceTinyStatus"), None);
    }
}
