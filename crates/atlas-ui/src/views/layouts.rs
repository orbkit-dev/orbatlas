//! ATL-2.5: the layouts view (API structures: measured argument and return layouts, named in
//! names/, reaching the headers) and the module state view (a module's global data ranges, named
//! in annotations/, this image only, never a header). Each is a list, the subject in the middle,
//! and its steps with the step's Fill in and Evidence. Everything shown is atlas-api's; every
//! change is one of its commands, its refusal shown under the form.

use egui::{RichText, Ui};

use atlas_api::{
    Applied, Atlas, Command, Edit, FormFor, FunctionId, Layout, Part, Range, Refusal, Source,
    SourceLine, StepItem, StepKind, StepList,
};

use super::step_panel::{self, StepPanel};
use crate::components::{badge, chip, SourceChoice, Tone};
use crate::theme::Theme;
use crate::{LineAt, Selection};

/// One edit made against the revision now.
pub fn send(atlas: &mut dyn Atlas, edit: Edit) -> Result<Applied, Refusal> {
    let against = atlas.revision();
    atlas.command(Command { against, edit })
}

/// The library the views show: the selected function's, else the first function's.
pub fn library(atlas: &dyn Atlas, sel: &Selection) -> Option<String> {
    sel.function
        .as_ref()
        .map(|f| f.library.clone())
        .or_else(|| atlas.functions().first().map(|(f, _)| f.library.clone()))
}

/// The function an edit of the library's module state selects its image by: any export of it.
fn image_of(atlas: &dyn Atlas, library: &str) -> Option<FunctionId> {
    atlas
        .functions()
        .into_iter()
        .map(|(f, _)| f)
        .find(|f| f.library == library)
}

fn hex(n: u64) -> String {
    format!("{n:#x}")
}

/// What is typed in the step shown, kept while it is shown.
#[derive(Default)]
struct Draft {
    /// The step it was typed for.
    at: Option<(String, usize)>,
    name: String,
    ty: String,
    offset: String,
    rest: String,
    scalar: String,
    /// The source the step's edits are written with: the line offered, or the one source form.
    source: Option<SourceChoice>,
    refusal: Option<String>,
}

impl Draft {
    /// Empty again when the step shown is another.
    fn of(&mut self, subject: &str, step: usize, name: &str, ty: &str) {
        if self.at.as_ref() != Some(&(subject.to_string(), step)) {
            *self = Draft {
                at: Some((subject.to_string(), step)),
                name: name.into(),
                ty: ty.into(),
                ..Draft::default()
            };
        }
    }
}

impl Draft {
    /// The source asked for `of`, the step's first offered line shown first; drawn.
    fn ask_source(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        atlas: &dyn Atlas,
        of: FormFor,
        offered: Option<SourceLine>,
        line: Option<&LineAt>,
    ) {
        let c = self
            .source
            .get_or_insert_with(|| SourceChoice::new(of.clone(), offered.clone()));
        c.about(of, offered);
        c.ui(ui, t, atlas, None, line);
    }

    /// The source picked, or why not, kept as the draft's refusal.
    fn picked(&mut self) -> Option<Source> {
        let answer = match &self.source {
            Some(c) => c.source().map(|(s, _)| s),
            None => Err(Refusal::Refused {
                field: Some("source".into()),
                why: "no source is picked".into(),
            }),
        };
        match answer {
            Ok(s) => Some(s),
            Err(r) => {
                self.refusal = Some(r.to_string());
                None
            }
        }
    }
}

fn refusal_line(ui: &mut Ui, t: &Theme, d: &Draft) {
    if let Some(r) = &d.refusal {
        ui.add(egui::Label::new(RichText::new(r).color(t.red)).wrap());
    }
}

/// The edits sent in order until one is refused: the status's message, or the refusal kept in
/// the draft.
fn run(
    atlas: &mut dyn Atlas,
    edits: Vec<Edit>,
    d: &mut Draft,
    status: &mut Option<String>,
) -> bool {
    let mut said = Vec::new();
    for e in edits {
        match send(atlas, e) {
            Ok(a) => said.push(a.message),
            Err(r) => {
                d.refusal = Some(r.to_string());
                return false;
            }
        }
    }
    d.refusal = None;
    *status = Some(said.join(" · "));
    true
}

fn list_head(ui: &mut Ui, t: &Theme, title: &str, words: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(title).color(t.bright).strong());
        ui.label(RichText::new(words).size(t.small).color(t.dim));
    });
}

fn no_form(ui: &mut Ui, t: &Theme) {
    ui.label(
        RichText::new("A measurement settles this step; nothing typed here does.").color(t.dim),
    );
}

/// The list on the left, the subject in the middle and its steps: on the right where the tab is
/// wide, else under the subject.
pub(crate) fn columns(
    ui: &mut Ui,
    id: &str,
    left: impl FnOnce(&mut Ui),
    right: impl FnOnce(&mut Ui),
    middle: impl FnOnce(&mut Ui),
) {
    egui::Panel::left(format!("{id}-list"))
        .resizable(true)
        .default_size(230.0)
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt(format!("{id}-list-scroll"))
                .auto_shrink([false, false])
                .show(ui, left);
        });
    let steps = |ui: &mut Ui| {
        egui::ScrollArea::vertical()
            .id_salt(format!("{id}-steps-scroll"))
            .auto_shrink([false, false])
            .show(ui, right);
    };
    if ui.available_width() >= 900.0 {
        egui::Panel::right(format!("{id}-steps"))
            .resizable(true)
            .default_size(380.0)
            .show(ui, steps);
    } else {
        let h = ui.available_height() * 0.6;
        egui::Panel::bottom(format!("{id}-steps-below"))
            .resizable(true)
            .default_size(h)
            .show(ui, steps);
    }
    egui::ScrollArea::both()
        .id_salt(format!("{id}-middle"))
        .auto_shrink([false, false])
        .show(ui, middle);
}

// ---------------------------------------------------------------- API structures

#[derive(Default)]
pub struct LayoutsView {
    steps: StepPanel,
    draft: Draft,
    /// The last edit of the structure's shape refused, and why.
    shape_refused: Option<String>,
}

impl LayoutsView {
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        atlas: &mut dyn Atlas,
        sel: &mut Selection,
        status: &mut Option<String>,
    ) {
        let Some(library) = library(atlas, sel) else {
            ui.label(RichText::new("no library").color(t.dim));
            return;
        };
        let rev = atlas.revision();
        let layouts = atlas.layouts(rev, &library);
        if sel.layout.is_none() {
            sel.layout = layouts
                .as_ref()
                .ok()
                .and_then(|l| l.rows.first())
                .map(|r| r.key.clone());
        }
        let key = sel.layout.clone();
        let layout = key.as_ref().map(|k| atlas.layout(rev, k));
        let steps = key.as_ref().map(|k| atlas.layout_steps(rev, k));
        let mut chosen = None;
        let mut shaped = None;
        let shape_refused = self.shape_refused.clone();
        columns(
            ui,
            "layouts",
            |ui| {
                list_head(
                    ui,
                    t,
                    "API STRUCTURES",
                    "arguments and returns · names/ → headers",
                );
                match &layouts {
                    Err(r) => {
                        ui.label(RichText::new(r.to_string()).color(t.red));
                    }
                    Ok(l) => {
                        ui.label(RichText::new(&l.progress).size(t.small).color(t.dim));
                        if l.rows.is_empty() {
                            ui.label(RichText::new("no measured structures").color(t.dim));
                        }
                        for row in &l.rows {
                            let on = key.as_deref() == Some(row.key.as_str());
                            let text = row.name.clone().unwrap_or_else(|| row.key.clone());
                            let pct = row.percent.map_or("—".into(), |p| format!("{p:.0}%"));
                            ui.horizontal(|ui| {
                                let colour = if row.name.is_some() { t.fg } else { t.muted };
                                let r = ui
                                    .selectable_label(on, RichText::new(&text).color(colour))
                                    .on_hover_text(&row.key);
                                if r.clicked() {
                                    chosen = Some(row.key.clone());
                                }
                                ui.label(RichText::new(pct).size(t.small).color(t.dim));
                                if row.contradiction {
                                    badge(ui, t, "contradicts");
                                }
                            });
                        }
                    }
                }
            },
            |ui| match &steps {
                None => {
                    ui.label(RichText::new("select a structure").color(t.dim));
                }
                Some(Err(r)) => {
                    ui.label(RichText::new(r.to_string()).color(t.red));
                }
                Some(Ok(list)) => {
                    if self.steps.list(ui, t, list) {
                        self.draft = Draft::default();
                    }
                    ui.separator();
                    if let Some(i) = self.steps.shown(list) {
                        let step = &list.steps[i];
                        // The draft is seeded from the layout: not while it is Loading (ATL-19).
                        let waiting = layout.as_ref().is_some_and(crate::cache::loading);
                        if waiting {
                            ui.label(RichText::new(Refusal::Loading.to_string()).color(t.dim));
                        } else if self.steps.tabs(ui, t, step) {
                            let layout = layout.as_ref().and_then(|l| l.as_ref().ok());
                            if let Some(k) = &key {
                                let line = sel.line.clone();
                                self.fill(
                                    ui,
                                    t,
                                    atlas,
                                    (k, i),
                                    step,
                                    list,
                                    layout,
                                    status,
                                    line.as_ref(),
                                );
                            }
                        } else {
                            step_panel::evidence(ui, t, step);
                        }
                    }
                }
            },
            |ui| match &layout {
                None => {
                    ui.label(RichText::new("select a structure").color(t.dim));
                }
                Some(Err(r)) => {
                    ui.label(RichText::new(r.to_string()).color(t.red));
                }
                Some(Ok(l)) => {
                    middle(ui, t, l);
                    shaped = shape(ui, t, l, shape_refused.as_deref());
                }
            },
        );
        if let Some(e) = shaped {
            match send(atlas, e) {
                Ok(a) => {
                    self.shape_refused = None;
                    *status = Some(a.message);
                }
                Err(r) => self.shape_refused = Some(r.to_string()),
            }
        }
        if let Some(k) = chosen {
            sel.layout = Some(k);
            self.steps = StepPanel::default();
            self.draft = Draft::default();
            self.shape_refused = None;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn fill(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        atlas: &mut dyn Atlas,
        (key, i): (&str, usize),
        step: &StepItem,
        list: &StepList,
        layout: Option<&Layout>,
        status: &mut Option<String>,
        line: Option<&LineAt>,
    ) {
        step_panel::why(ui, t, step);
        if !step.form {
            no_form(ui, t);
            return;
        }
        let field = layout.and_then(|l| {
            l.fields
                .iter()
                .find(|f| Some(f.offset) == step.offset)
                .cloned()
        });
        let (name, ty) = match (step.kind, &field) {
            (StepKind::Structure, _) => (
                layout.and_then(|l| l.name.clone()).unwrap_or_default(),
                String::new(),
            ),
            (StepKind::Field, Some(f)) => (f.name.clone(), f.ty.clone()),
            _ => (String::new(), String::new()),
        };
        self.draft.of(key, i, &name, &ty);
        let d = &mut self.draft;
        let rev = atlas.revision();
        match step.kind {
            StepKind::Structure => {
                step_panel::field(
                    ui,
                    "structure's name",
                    &mut d.name,
                    "a name for the structure",
                );
                let of = FormFor::Structure { layout: key.into() };
                d.ask_source(ui, t, &*atlas, of, list.sources.first().cloned(), line);
                if ui.button("Name the structure").clicked() {
                    if let Some(s) = d.picked() {
                        let e = Edit::Structure {
                            layout: key.into(),
                            name: d.name.trim().into(),
                            source: s,
                        };
                        run(atlas, vec![e], d, status);
                    }
                }
                refusal_line(ui, t, d);
                proposals_of(ui, t, atlas, rev, key, None, d, status);
            }
            StepKind::Field => {
                let Some(f) = field.clone() else {
                    ui.label(RichText::new("no field of the layout at this offset").color(t.dim));
                    return;
                };
                step_panel::field(ui, "field's name", &mut d.name, "the field's name");
                step_panel::field(ui, "field's type", &mut d.ty, "its type");
                let of = FormFor::Field {
                    layout: key.into(),
                    index: f.index,
                    part: Part::Name,
                };
                d.ask_source(ui, t, &*atlas, of, list.sources.first().cloned(), line);
                if ui.button("Name the field").clicked() {
                    if let Some(s) = d.picked() {
                        let mut edits = vec![Edit::Field {
                            layout: key.into(),
                            index: f.index,
                            part: Part::Name,
                            text: d.name.trim().into(),
                            source: s.clone(),
                        }];
                        if d.ty.trim() != f.ty {
                            edits.push(Edit::Field {
                                layout: key.into(),
                                index: f.index,
                                part: Part::Type,
                                text: d.ty.trim().into(),
                                source: s,
                            });
                        }
                        run(atlas, edits, d, status);
                    }
                }
                refusal_line(ui, t, d);
                proposals_of(ui, t, atlas, rev, key, Some(f.index), d, status);
            }
            StepKind::Filler => {
                let points = split_points(&step.why);
                if points.is_empty() {
                    ui.label(
                        RichText::new("no access begins or ends inside: nothing to split yet")
                            .color(t.dim),
                    );
                }
                ui.horizontal_wrapped(|ui| {
                    for p in points {
                        if ui.button(format!("Split at +{p}")).clicked() {
                            let e = Edit::Split {
                                layout: key.into(),
                                at: p,
                            };
                            run(atlas, vec![e], d, status);
                        }
                    }
                    if let Some(f) = &field {
                        if ui
                            .button("Merge into filler")
                            .on_hover_text("with the field after it")
                            .clicked()
                        {
                            let e = Edit::Merge {
                                layout: key.into(),
                                index: f.index,
                            };
                            run(atlas, vec![e], d, status);
                        }
                    }
                });
            }
            StepKind::Same => {
                ui.label(
                    RichText::new(
                        "The layouts one object reaches with it (decision-22): its Evidence lists them.",
                    )
                    .color(t.dim),
                );
            }
            StepKind::Ready => match layout {
                Some(l) => judged(ui, t, atlas, l, d, status),
                None => {
                    ui.label(RichText::new("the layout is not read").color(t.dim));
                }
            },
            _ => {
                ui.label(
                    RichText::new("A judgement in names/, when the rest is done.").color(t.dim),
                );
            }
        }
        if matches!(step.kind, StepKind::Field | StepKind::Filler) {
            if let Some(f) = &field {
                if ui
                    .button("Remove the field")
                    .on_hover_text(format!("{} at +{}, from the structure", f.name, f.offset))
                    .clicked()
                {
                    let e = Edit::RemoveField {
                        layout: key.into(),
                        index: f.index,
                    };
                    run(atlas, vec![e], &mut self.draft, status);
                }
            }
        }
        if !matches!(step.kind, StepKind::Structure | StepKind::Field) {
            refusal_line(ui, t, &self.draft);
        }
        ui.horizontal_wrapped(|ui| {
            if !step.cited.is_empty() {
                ui.label(RichText::new("sources").size(t.small).color(t.dim));
            }
            step_panel::chips(ui, t, &step.cited);
        });
    }
}

/// Where an access begins or ends inside a filler, as its step says (`+16`).
fn split_points(why: &str) -> Vec<u64> {
    why.split(|c: char| c.is_whitespace() || c == ',' || c == ':')
        .filter_map(|w| w.strip_prefix('+')?.parse().ok())
        .collect()
}

/// What is proposed for the structure's name or a field's, each taken with its own source.
#[allow(clippy::too_many_arguments)]
fn proposals_of(
    ui: &mut Ui,
    t: &Theme,
    atlas: &mut dyn Atlas,
    rev: atlas_api::Revision,
    key: &str,
    field: Option<usize>,
    d: &mut Draft,
    status: &mut Option<String>,
) {
    let index = field;
    let Ok(p) = atlas.layout_proposals(rev, key, field) else {
        return;
    };
    if p.names.is_empty() && p.types.is_empty() {
        return;
    }
    ui.label(RichText::new("proposed").size(t.small).color(t.dim));
    let mut take = None;
    for n in &p.names {
        ui.horizontal_wrapped(|ui| {
            if ui.button(format!("Take the name {}", n.name)).clicked() {
                take = Some(match index {
                    Some(index) => Edit::Field {
                        layout: key.into(),
                        index,
                        part: Part::Name,
                        text: n.name.clone(),
                        source: n.source.clone(),
                    },
                    None => Edit::Structure {
                        layout: key.into(),
                        name: n.name.clone(),
                        source: n.source.clone(),
                    },
                });
            }
            ui.label(RichText::new(&n.what).size(t.small).color(t.dim));
        });
    }
    if let Some(index) = index {
        for ty in &p.types {
            ui.horizontal_wrapped(|ui| {
                if ui.button(format!("Take the type {}", ty.ty)).clicked() {
                    take = Some(Edit::Field {
                        layout: key.into(),
                        index,
                        part: Part::Type,
                        text: ty.ty.clone(),
                        source: atlas_api::Source::Measurement {
                            fact: ty.why.clone(),
                        },
                    });
                }
                ui.label(RichText::new(&ty.why).size(t.small).color(t.dim));
            });
        }
    }
    if let Some(e) = take {
        run(atlas, vec![e], d, status);
    }
}

/// The ready step of an API structure: a person's judgement and a person's doubt, in names/, no
/// source (ATL-8).
fn judged(
    ui: &mut Ui,
    t: &Theme,
    atlas: &mut dyn Atlas,
    l: &Layout,
    d: &mut Draft,
    status: &mut Option<String>,
) {
    let (mut ready, mut unsure) = (l.ready, l.unsure);
    let mut edit = None;
    if ui
        .checkbox(&mut ready, "ready: the structure says what it can")
        .changed()
    {
        edit = Some(Edit::StructureReady {
            layout: l.key.clone(),
            ready,
        });
    }
    if ui
        .checkbox(&mut unsure, "unsure: a doubt to come back to")
        .changed()
    {
        edit = Some(Edit::StructureUnsure {
            layout: l.key.clone(),
            unsure,
        });
    }
    ui.label(
        RichText::new("judgements in names/, saved with a save")
            .size(t.small)
            .color(t.dim),
    );
    if let Some(e) = edit {
        run(atlas, vec![e], d, status);
    }
}

/// What shapes the structure bound to a layout (ATL-6): a field added, opaque or laid out again,
/// and the named structures that may be its type, each bound by its rank; the edit asked, and the
/// last refusal under it.
fn shape(ui: &mut Ui, t: &Theme, l: &Layout, refused: Option<&str>) -> Option<Edit> {
    let mut edit = None;
    ui.add_space(8.0);
    list_head(
        ui,
        t,
        "shape",
        "a field added · opaque · FreeBSD's layout · bound to a named structure",
    );
    ui.horizontal_wrapped(|ui| {
        if ui.button("Add a field").clicked() {
            edit = Some(Edit::AddField {
                layout: l.key.clone(),
            });
        }
        let (label, opaque) = if l.opaque {
            ("Lay out its fields", false)
        } else {
            ("Mark opaque", true)
        };
        if ui.button(label).clicked() {
            edit = Some(Edit::Opaque {
                layout: l.key.clone(),
                opaque,
            });
        }
    });
    if let Some(p) = &l.freebsd {
        ui.label(
            RichText::new(format!("FreeBSD proposes {} ({})", p.structure, p.at))
                .size(t.small)
                .color(t.soft),
        );
        for f in &p.fields {
            ui.label(
                RichText::new(format!("  +{:<4} {} {}", f.offset, f.ty, f.name))
                    .monospace()
                    .size(t.small)
                    .color(t.dim),
            );
        }
        if ui
            .button(format!("Take FreeBSD's {}", p.structure))
            .on_hover_text("its fields written over the structure, each with its freebsd source")
            .clicked()
        {
            edit = Some(Edit::TakeFreebsd {
                layout: l.key.clone(),
            });
        }
    }
    for c in &l.candidates {
        ui.horizontal_wrapped(|ui| {
            if ui.button(format!("Bind to {}", c.structure)).clicked() {
                edit = Some(Edit::BindStructure {
                    layout: l.key.clone(),
                    rank: c.rank,
                });
            }
            ui.label(
                RichText::new(c.evidence.join(" · "))
                    .size(t.small)
                    .color(t.dim),
            );
            for x in &c.contradictions {
                chip(ui, t, x, Tone::Red, None);
            }
        });
    }
    if let Some(why) = refused {
        ui.add(egui::Label::new(RichText::new(format!("× {why}")).color(t.red)).wrap());
    }
    edit
}

fn middle(ui: &mut Ui, t: &Theme, l: &Layout) {
    list_head(ui, t, "definition", "◐ measured · ● sourced · × unsourced");
    let block = l.block.join("\n");
    ui.add(egui::Label::new(RichText::new(block).monospace().size(t.small).color(t.soft)).extend());
    ui.add_space(8.0);
    list_head(
        ui,
        t,
        "bytes",
        "W written · 0 zero · R read · │ a field begins",
    );
    for row in &l.grid {
        let mut line = format!("+{:04x} ", row.base);
        for c in &row.cells {
            line.push(if c.boundary { '│' } else { ' ' });
            line.push_str(&c.symbol);
        }
        ui.add(egui::Label::new(RichText::new(line).monospace().color(t.fg)).extend());
    }
    ui.add_space(8.0);
    list_head(ui, t, "fields", "FIELD · NAME : TYPE · FROM");
    egui::Grid::new("layout-fields")
        .num_columns(3)
        .spacing([12.0, 4.0])
        .show(ui, |ui| {
            for f in &l.fields {
                ui.label(RichText::new(format!("+{}", f.offset)).color(t.dim));
                ui.horizontal(|ui| {
                    let colour = if f.filler { t.muted } else { t.fg };
                    ui.label(RichText::new(&f.name).color(colour));
                    ui.label(RichText::new(":").color(t.dim));
                    ui.label(RichText::new(&f.ty).color(t.type_blue));
                });
                ui.horizontal(|ui| {
                    step_panel::chips(ui, t, &f.cited);
                    for fault in &f.faults {
                        chip(ui, t, fault, Tone::Red, None);
                    }
                });
                ui.end_row();
            }
        });
}

// ---------------------------------------------------------------- module state

#[derive(Default)]
pub struct RangesView {
    steps: StepPanel,
    draft: Draft,
}

impl RangesView {
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        atlas: &mut dyn Atlas,
        sel: &mut Selection,
        status: &mut Option<String>,
    ) {
        let Some(library) = library(atlas, sel) else {
            ui.label(RichText::new("no library").color(t.dim));
            return;
        };
        let rev = atlas.revision();
        let ranges = atlas.module_state(rev, &library);
        if sel.range.is_none() {
            sel.range = ranges
                .as_ref()
                .ok()
                .and_then(|r| r.first())
                .map(|r| (r.start, r.end));
        }
        let at = sel.range;
        let steps = at.map(|(s, e)| atlas.range_steps(rev, &library, s, e));
        let all = ranges.clone().unwrap_or_default();
        let mut chosen = None;
        columns(
            ui,
            "ranges",
            |ui| {
                list_head(ui, t, "MODULE STATE", "internal · not in headers");
                chip(ui, t, "annotations/ · this image only", Tone::Neutral, None);
                match &ranges {
                    Err(r) => {
                        ui.label(RichText::new(r.to_string()).color(t.red));
                    }
                    Ok(list) if list.is_empty() => {
                        ui.label(RichText::new("no candidate ranges (ABI-152)").color(t.dim));
                    }
                    Ok(list) => {
                        for r in list {
                            let on = at == Some((r.start, r.end));
                            let text = r
                                .structure
                                .clone()
                                .unwrap_or_else(|| format!("{} .. {}", hex(r.start), hex(r.end)));
                            ui.horizontal_wrapped(|ui| {
                                if ui
                                    .selectable_label(on, text)
                                    .on_hover_text(format!(
                                        "{} address(es), {} function(s)",
                                        r.addresses, r.functions
                                    ))
                                    .clicked()
                                {
                                    chosen = Some((r.start, r.end));
                                }
                                if r.api {
                                    chip(
                                        ui,
                                        t,
                                        "API",
                                        Tone::Amber,
                                        Some("handed out: a function returns a pointer into it — API too"),
                                    );
                                } else {
                                    chip(ui, t, "internal", Tone::Neutral, None);
                                }
                                ui.label(
                                    RichText::new(format!("{} addr · {} fn", r.addresses, r.functions))
                                        .size(t.small)
                                        .color(t.dim),
                                );
                            });
                        }
                        ui.add(
                            egui::Label::new(
                                RichText::new(
                                    "⚠ a range a function hands out through its arguments is API too: \
                                     its step binds it to the names/ structure, so one memory has one name",
                                )
                                .size(t.small)
                                .color(t.faint),
                            )
                            .wrap(),
                        );
                    }
                }
            },
            |ui| match &steps {
                None => {
                    ui.label(RichText::new("select a range").color(t.dim));
                }
                Some(Err(r)) => {
                    ui.label(RichText::new(r.to_string()).color(t.red));
                }
                Some(Ok(list)) => {
                    if self.steps.list(ui, t, list) {
                        self.draft = Draft::default();
                    }
                    ui.separator();
                    if let (Some(i), Some((start, end))) = (self.steps.shown(list), at) {
                        let step = &list.steps[i];
                        // The draft is seeded from the ranges: not while they are Loading (ATL-19).
                        if crate::cache::loading(&ranges) {
                            ui.label(RichText::new(Refusal::Loading.to_string()).color(t.dim));
                        } else if self.steps.tabs(ui, t, step) {
                            let range = all.iter().find(|r| r.start == start && r.end == end);
                            let line = sel.line.clone();
                            self.fill(
                                ui,
                                t,
                                atlas,
                                &library,
                                (start, end),
                                range,
                                &all,
                                i,
                                list,
                                status,
                                line.as_ref(),
                            );
                        } else {
                            step_panel::evidence(ui, t, step);
                        }
                    }
                }
            },
            |ui| match &steps {
                Some(Ok(list)) => accesses(ui, t, list),
                Some(Err(r)) => {
                    ui.label(RichText::new(r.to_string()).color(t.red));
                }
                None => {
                    ui.label(RichText::new("select a range").color(t.dim));
                }
            },
        );
        if let Some(r) = chosen {
            sel.range = Some(r);
            self.steps = StepPanel::default();
            self.draft = Draft::default();
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn fill(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        atlas: &mut dyn Atlas,
        library: &str,
        (start, end): (u64, u64),
        range: Option<&Range>,
        all: &[Range],
        i: usize,
        list: &StepList,
        status: &mut Option<String>,
        line: Option<&LineAt>,
    ) {
        let step = &list.steps[i];
        step_panel::why(ui, t, step);
        if !step.form {
            no_form(ui, t);
            return;
        }
        let laid = range.and_then(|r| r.structure.clone());
        self.draft.of(
            &format!("{start:#x}"),
            i,
            laid.as_deref().unwrap_or_default(),
            "",
        );
        let Some(image) = image_of(atlas, library) else {
            ui.label(RichText::new("no export of this library to select its image").color(t.red));
            return;
        };
        let d = &mut self.draft;
        let of = match step.kind {
            StepKind::Field => Some(FormFor::GlobalField {
                function: image.clone(),
                at: start,
                offset: step.offset.unwrap_or(0),
                part: Part::Name,
            }),
            StepKind::Bind | StepKind::Structure => Some(FormFor::Global {
                function: image.clone(),
                at: start,
                part: Part::Name,
            }),
            _ => None,
        };
        if let Some(of) = of {
            d.ask_source(ui, t, &*atlas, of, list.sources.first().cloned(), line);
        }
        let scalar = scalar_width(list, end - start);
        match step.kind {
            StepKind::Bind | StepKind::Structure => {
                let g = Global {
                    image: &image,
                    start,
                    end,
                };
                range_form(ui, t, atlas, d, &g, laid.as_deref(), all, scalar, status);
            }
            StepKind::Field => {
                let g = Global {
                    image: &image,
                    start,
                    end,
                };
                field_form(ui, atlas, d, &g, step, status);
            }
            _ => {
                ui.label(RichText::new("When every field is named.").color(t.dim));
            }
        }
        refusal_line(ui, t, &self.draft);
    }
}

/// A global range of the image: `image`, its first export's function, `[start, end)`.
#[derive(Clone, Copy)]
struct Global<'a> {
    image: &'a FunctionId,
    start: u64,
    end: u64,
}

/// A range's form: name it, split it, merge it with a range beside it in `all`, or name its first
/// `scalar` bytes as one value. `laid` is the structure laid over it.
#[allow(clippy::too_many_arguments)]
fn range_form(
    ui: &mut Ui,
    t: &Theme,
    atlas: &mut dyn Atlas,
    d: &mut Draft,
    g: &Global,
    laid: Option<&str>,
    all: &[Range],
    scalar: u64,
    status: &mut Option<String>,
) {
    let Global { image, start, end } = *g;
    step_panel::field(ui, "range's name", &mut d.name, "a name for the range");
    if ui.button("Name the range").clicked() {
        if let Some(s) = d.picked() {
            let e = Edit::Global {
                function: image.clone(),
                at: start,
                size: end - start,
                name: d.name.trim().into(),
                source: s.clone(),
            };
            run(atlas, vec![e], d, status);
        }
    }
    ui.label(
        RichText::new("or reshape the candidate range (it stays measured, untouched):")
            .size(t.small)
            .color(t.faint),
    );
    ui.horizontal(|ui| {
        step_panel::field(ui, "split at", &mut d.offset, "+N");
    });
    step_panel::field(ui, "the rest", &mut d.rest, "a name for the bytes after it");
    if ui.button("Split the range").clicked() {
        match split(start, end, laid, &d.offset, &d.rest) {
            Err(why) => d.refusal = Some(why),
            Ok((at, name, kept)) => {
                if let Some(s) = d.picked() {
                    let edits = vec![
                        Edit::Global {
                            function: image.clone(),
                            at: start,
                            size: at,
                            name: kept,
                            source: s.clone(),
                        },
                        Edit::Global {
                            function: image.clone(),
                            at: start + at,
                            size: end - start - at,
                            name,
                            source: s.clone(),
                        },
                    ];
                    run(atlas, edits, d, status);
                }
            }
        }
    }
    let before = all.iter().find(|r| r.end == start);
    let after = all.iter().find(|r| r.start == end);
    for other in [before, after].into_iter().flatten() {
        let label = format!("Merge with {} .. {}", hex(other.start), hex(other.end));
        if ui
            .button(label)
            .on_hover_text("one structure over both, under the name above")
            .clicked()
        {
            if let Some(s) = d.picked() {
                let (lo, middle, hi) = if other.end == start {
                    (other.start, start, end)
                } else {
                    (start, end, other.end)
                };
                let e = Edit::MergeRanges {
                    function: image.clone(),
                    start: lo,
                    middle,
                    end: hi,
                    name: d.name.trim().into(),
                    source: s.clone(),
                };
                run(atlas, vec![e], d, status);
            }
        }
    }
    step_panel::field(ui, "scalar's name", &mut d.scalar, "one value, no fields");
    ui.label(
        RichText::new(format!("the first {scalar} byte(s): one value, no fields"))
            .size(t.small)
            .color(t.dim),
    );
    if ui.button("Name the scalar").clicked() {
        if let Some(s) = d.picked() {
            let e = Edit::GlobalScalar {
                function: image.clone(),
                at: start,
                size: scalar,
                part: Part::Name,
                text: d.scalar.trim().into(),
                source: s.clone(),
            };
            run(atlas, vec![e], d, status);
        }
    }
}

/// A field's form: name it and type it, or name it as a scalar alone.
fn field_form(
    ui: &mut Ui,
    atlas: &mut dyn Atlas,
    d: &mut Draft,
    g: &Global,
    step: &StepItem,
    status: &mut Option<String>,
) {
    let Global { image, start, .. } = *g;
    let offset = step.offset.unwrap_or(0);
    let size = step.size.unwrap_or(1).max(1);
    step_panel::field(ui, "field's name", &mut d.name, &step.text);
    step_panel::field(ui, "field's type", &mut d.ty, "once named");
    if ui.button("Name the field").clicked() {
        if let Some(s) = d.picked() {
            let mut edits = vec![Edit::GlobalField {
                function: image.clone(),
                at: start,
                offset,
                size,
                part: Part::Name,
                text: d.name.trim().into(),
                source: s.clone(),
            }];
            if !d.ty.trim().is_empty() {
                edits.push(Edit::GlobalField {
                    function: image.clone(),
                    at: start,
                    offset,
                    size,
                    part: Part::Type,
                    text: d.ty.trim().into(),
                    source: s.clone(),
                });
            }
            run(atlas, edits, d, status);
        }
    }
    if ui
        .button("Name it as a scalar")
        .on_hover_text(format!(
            "{} alone, {size} byte(s): one value",
            hex(start + offset)
        ))
        .clicked()
    {
        if let Some(s) = d.picked() {
            let e = Edit::GlobalScalar {
                function: image.clone(),
                at: start + offset,
                size,
                part: Part::Name,
                text: d.name.trim().into(),
                source: s.clone(),
            };
            run(atlas, vec![e], d, status);
        }
    }
}
/// The width of the one value a scalar over the range's first bytes is: the first access's, else
/// up to the next access, else the range.
fn scalar_width(list: &StepList, size: u64) -> u64 {
    let fields: Vec<&StepItem> = list
        .steps
        .iter()
        .filter(|s| s.kind == StepKind::Field)
        .collect();
    match fields.iter().find(|s| s.offset == Some(0)) {
        Some(f) if f.size.unwrap_or(0) > 0 => f.size.unwrap_or(1),
        _ => fields
            .iter()
            .filter_map(|s| s.offset)
            .filter(|o| *o > 0)
            .min()
            .unwrap_or(size),
    }
}

/// A split typed as an offset and a name for the rest: the structure over the range keeps the
/// bytes before it under its name. What cannot be sent is refused here, before anything is.
fn split(
    start: u64,
    end: u64,
    kept: Option<&str>,
    offset: &str,
    rest: &str,
) -> Result<(u64, String, String), String> {
    let kept = kept.ok_or("name the structure over the range first: a split divides it")?;
    let o = offset.trim().trim_start_matches('+');
    let at = match o.strip_prefix("0x") {
        Some(h) => u64::from_str_radix(h, 16).ok(),
        None => o.parse().ok(),
    };
    let at = at
        .filter(|a| *a > 0 && start + a < end)
        .ok_or_else(|| format!("an offset inside the range: +1 to +{}", end - start - 1))?;
    if rest.trim().is_empty() {
        return Err("a name for the bytes after the split".into());
    }
    Ok((at, rest.trim().into(), kept.into()))
}

/// The accesses of the range by address, as its field steps hold them.
fn accesses(ui: &mut Ui, t: &Theme, list: &StepList) {
    list_head(
        ui,
        t,
        "accesses",
        "measured, from the instruction stream (ABI-152)",
    );
    let fields: Vec<&StepItem> = list
        .steps
        .iter()
        .filter(|s| s.kind == StepKind::Field)
        .collect();
    if fields.is_empty() {
        ui.label(RichText::new("no measured access").color(t.dim));
    }
    egui::Grid::new("range-accesses")
        .num_columns(3)
        .spacing([12.0, 4.0])
        .show(ui, |ui| {
            for s in fields {
                ui.label(RichText::new(&s.label).monospace().color(t.fg));
                ui.label(
                    RichText::new(s.size.map_or("—".into(), |n| format!("{n} B"))).color(t.dim),
                );
                ui.label(RichText::new(&s.why).size(t.small).color(t.soft));
                ui.end_row();
            }
        });
    ui.add_space(6.0);
    ui.label(
        RichText::new("named in annotations/ · this image only, never a header")
            .size(t.small)
            .color(t.faint),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_filler_s_split_points_are_read_from_its_step() {
        assert_eq!(
            split_points("an access begins or ends at +16: split there"),
            vec![16]
        );
        // Control: a why with no offset offers none.
        assert_eq!(
            split_points("no access begins or ends inside"),
            Vec::<u64>::new()
        );
    }

    #[test]
    fn a_split_is_refused_before_it_is_sent_where_it_cannot_be() {
        assert_eq!(
            split(0x10, 0x18, Some("S"), "+4", "Rest"),
            Ok((4, "Rest".into(), "S".into()))
        );
        assert!(split(0x10, 0x18, None, "+4", "Rest").is_err());
        assert!(split(0x10, 0x18, Some("S"), "+8", "Rest").is_err());
        // Control: no name for the rest.
        assert!(split(0x10, 0x18, Some("S"), "+4", " ").is_err());
    }
}
