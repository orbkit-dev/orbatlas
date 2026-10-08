//! ATL-15: the dialog that makes a set and binds it, or binds one that exists. Filled with what can
//! be known of the argument it is opened for (the name from the parameter's type, the best FreeBSD
//! family, the binding to the type where the parameter has one): the person confirms or changes it.
//! Opened from an argument's row and details, from A new set…, and from the function view's values
//! row; one edit, `ConstantMake`, or `ConstantBind` for a set that exists.

use egui::{RichText, Ui};

use atlas_api::{
    ArgumentDetails, Atlas, BindTarget, Edit, Family, FamilyProposal, FamilyYield, FormFor,
    FunctionId, NamedValue, PassedValue, Refusal, SetKind, SetProposal, Source,
};

use super::layouts::send;
use super::step_panel;
use crate::components::{chip, dialog, SourceChoice, Tone};
use crate::theme::Theme;
use crate::LineAt;

/// The dialog's state: closed, or what it is filled with and what the person has changed.
#[derive(Default)]
pub struct MakeSet {
    open: bool,
    library: String,
    argument: Option<(FunctionId, usize)>,
    /// `clock_gettime arg 0`, where it is for an argument.
    about: String,
    passed: Vec<PassedValue>,
    sets: Vec<SetProposal>,
    families: Vec<FamilyProposal>,
    targets: Vec<(BindTarget, String)>,
    /// The set that exists picked to bind, rather than a new one.
    existing: Option<String>,
    name: String,
    kind: Option<SetKind>,
    own: bool,
    tree: String,
    header: String,
    prefix: String,
    /// A name typed for each value passed, in the order of `passed`.
    names: Vec<String>,
    /// The target picked, an index of `targets`; `None` binds nothing.
    target: Option<usize>,
    source: Option<SourceChoice>,
    /// The last refusal: the field it is about, and why.
    refusal: Option<(Option<String>, String)>,
    /// Make enabled while what the edit carries is Loading, and the family's source dropped when
    /// it is: a test turns it on as its control (ATL-21).
    pub early: bool,
}

/// What Make waits for while the family or the source is Loading.
pub const READING: &str = "reading the family…";

/// What the dialog did when it closed with an edit.
pub struct Made {
    pub set: String,
    pub bound: bool,
}

impl MakeSet {
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opened for an argument, filled from its details; `family`, where given, the one asked for
    /// in place of the proposed; `existing`, a set that exists to bind instead.
    pub fn open_for(
        &mut self,
        d: &ArgumentDetails,
        family: Option<&Family>,
        existing: Option<&str>,
    ) {
        let (function, position) = &d.row.argument;
        let from = family.or(d.make.from.as_ref());
        *self = MakeSet {
            open: true,
            library: function.library.clone(),
            argument: Some(d.row.argument.clone()),
            about: format!(
                "for {} {}",
                d.row.function,
                crate::words::argument(*position)
            ),
            passed: d.passed.clone(),
            sets: d.sets.clone(),
            families: d.families.clone(),
            targets: d.make.targets.clone(),
            existing: existing
                .map(str::to_string)
                .or_else(|| family.is_none().then(|| d.make.existing.clone()).flatten()),
            name: d.make.name.clone(),
            kind: Some(d.make.kind),
            own: from.is_none(),
            tree: from.map_or_else(|| "11".into(), |f| f.tree.clone()),
            header: from.map(|f| f.header.clone()).unwrap_or_default(),
            prefix: from.map(|f| f.prefix.clone()).unwrap_or_default(),
            names: vec![String::new(); d.passed.len()],
            target: d
                .make
                .target
                .as_ref()
                .and_then(|t| d.make.targets.iter().position(|(x, _)| x == t)),
            source: None,
            refusal: None,
            early: self.early,
        };
    }

    /// Opened for no argument: a set named by the person, its values from a header or theirs.
    pub fn open_new(&mut self, library: &str) {
        *self = MakeSet {
            open: true,
            library: library.to_string(),
            about: format!("in {library}"),
            kind: Some(SetKind::Enum),
            tree: "11".into(),
            early: self.early,
            ..MakeSet::default()
        };
    }

    fn family(&self) -> Family {
        Family {
            tree: self.tree.trim().into(),
            header: self.header.trim().into(),
            prefix: self.prefix.trim().into(),
        }
    }

    /// Whether anything the edit would carry is still Loading: the family's yield, which holds
    /// its source, or the source form of the person's own values.
    fn reading(&self, atlas: &dyn Atlas) -> bool {
        if self.own {
            return self.source.as_ref().is_some_and(SourceChoice::loading);
        }
        let family = self.family();
        if family.header.is_empty() || family.prefix.is_empty() {
            return false;
        }
        let y = atlas.constant_family(
            atlas.revision(),
            &self.library,
            &family,
            self.argument.as_ref(),
        );
        crate::cache::loading(&y)
    }

    /// The refusal about `field`, drawn under it.
    fn refused_at(&self, ui: &mut Ui, _t: &Theme, field: &str) {
        if let Some((Some(f), why)) = &self.refusal {
            if f == field {
                crate::blocks::Refused::new(&crate::words::plain(why))
                    .precise(&crate::words::precise(why))
                    .note(crate::words::NOTHING_CHANGED)
                    .show(ui);
            }
        }
    }

    /// The dialog, where it is open; what it made or bound when it closes with an edit.
    pub fn ui(
        &mut self,
        ctx: &egui::Context,
        t: &Theme,
        atlas: &mut dyn Atlas,
        status: &mut Option<String>,
        line: Option<&LineAt>,
    ) -> Option<Made> {
        if !self.open {
            return None;
        }
        let title = if self.existing.is_some() {
            "Apply a family of names"
        } else {
            "A new family of names"
        };
        let about = self.about.clone();
        let r = dialog(
            ctx,
            t,
            egui::Id::new("make-set"),
            title,
            &about,
            560.0,
            |ui| self.body(ui, t, &*atlas, line),
        );
        let close = r.should_close || r.inner == Some(Act::Cancel);
        let made = match r.inner {
            Some(Act::Make { bind }) => self.make(atlas, bind, status),
            Some(Act::Bind) => self.bind(atlas, status),
            _ => None,
        };
        if close || made.is_some() {
            self.open = false;
        }
        made
    }

    fn body(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        atlas: &dyn Atlas,
        line: Option<&LineAt>,
    ) -> Option<Act> {
        if !self.passed.is_empty() {
            let words: Vec<&str> = self.passed.iter().map(|p| p.words.as_str()).collect();
            ui.label(
                RichText::new(format!("callers pass {}", words.join(", ")))
                    .size(t.small)
                    .color(t.dim),
            );
        }
        let covering: Vec<SetProposal> =
            self.sets.iter().filter(|s| s.covers > 0).cloned().collect();
        if !covering.is_empty() {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .selectable_label(self.existing.is_none(), "Make a new family")
                    .clicked()
                {
                    self.existing = None;
                    self.refusal = None;
                }
                for s in &covering {
                    let label = format!(
                        "Apply {} — names {} of {}",
                        s.set,
                        s.covers,
                        self.passed.len()
                    );
                    if ui
                        .selectable_label(self.existing.as_deref() == Some(s.set.as_str()), label)
                        .clicked()
                    {
                        self.existing = Some(s.set.clone());
                        self.refusal = None;
                    }
                }
            });
        }
        if self.existing.is_some() {
            return self.bind_body(ui, t);
        }
        step_panel::field(
            ui,
            "the family's name",
            &mut self.name,
            "a C identifier: clockid_t",
        );
        self.refused_at(ui, t, "name");
        ui.horizontal(|ui| {
            ui.label(RichText::new("kind").color(t.soft));
            for (k, label) in [(SetKind::Enum, "enum"), (SetKind::Flags, "flags")] {
                if ui.selectable_label(self.kind == Some(k), label).clicked() {
                    self.kind = Some(k);
                }
            }
        });
        ui.label(RichText::new("Where do the values come from?").color(t.soft));
        ui.horizontal(|ui| {
            if ui.selectable_label(!self.own, "A FreeBSD header").clicked() {
                self.own = false;
            }
            if ui.selectable_label(self.own, "My own values").clicked() {
                self.own = true;
            }
        });
        if self.own {
            self.own_body(ui, t, atlas, line);
        } else {
            self.freebsd_body(ui, t, atlas);
        }
        if !self.targets.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("its names apply to").color(t.soft));
                for (i, (target, w)) in self.targets.iter().enumerate() {
                    let words = crate::words::target_said(target, w);
                    if ui.selectable_label(self.target == Some(i), words).clicked() {
                        self.target = Some(i);
                    }
                }
                if ui
                    .selectable_label(self.target.is_none(), "nothing yet")
                    .clicked()
                {
                    self.target = None;
                }
            });
            self.refused_at(ui, t, "bind");
        }
        if let Some((None, why)) = &self.refusal {
            crate::blocks::Refused::new(&crate::words::plain(why))
                .note(crate::words::NOTHING_CHANGED)
                .show(ui);
        }
        let bind = self
            .target
            .and_then(|i| self.targets.get(i))
            .map(|(t, w)| crate::words::target_said(t, w));
        let reading = !self.early && self.reading(atlas);
        if reading {
            ui.label(RichText::new(READING).color(t.dim));
        }
        ui.horizontal_wrapped(|ui| {
            let mut act = None;
            if let Some(words) = &bind {
                let make = egui::Button::new(format!("Make, its names applying to {words}"));
                if ui.add_enabled(!reading, make).clicked() {
                    act = Some(Act::Make { bind: true });
                }
            }
            if ui
                .add_enabled(!reading, egui::Button::new("Make"))
                .clicked()
            {
                act = Some(Act::Make { bind: false });
            }
            if ui.button("Cancel").clicked() {
                act = Some(Act::Cancel);
            }
            act
        })
        .inner
    }

    /// A FreeBSD header's family: the proposals, the fields they fill, and what it names of what
    /// callers pass, a gap marked.
    fn freebsd_body(&mut self, ui: &mut Ui, t: &Theme, atlas: &dyn Atlas) {
        let mut take = None;
        for f in self.families.iter().filter(|f| f.none.is_none()) {
            let label = format!(
                "{} — {}* · names {} of {}",
                f.family.header,
                f.family.prefix,
                f.covers.len(),
                self.passed.len()
            );
            if ui
                .selectable_label(self.family() == f.family, label)
                .on_hover_text(crate::words::plain(&f.why))
                .clicked()
            {
                take = Some(f.family.clone());
            }
        }
        if let Some(f) = take {
            self.tree = f.tree;
            self.header = f.header;
            self.prefix = f.prefix;
        }
        step_panel::field(ui, "the family's tree", &mut self.tree, "11 or 9");
        step_panel::field(
            ui,
            "the family's header",
            &mut self.header,
            "sys/sys/time.h",
        );
        step_panel::field(ui, "the family's prefix", &mut self.prefix, "CLOCK_");
        self.refused_at(ui, t, "prefix");
        let family = self.family();
        if family.header.is_empty() || family.prefix.is_empty() {
            return;
        }
        let rev = atlas.revision();
        match atlas.constant_family(rev, &self.library, &family, self.argument.as_ref()) {
            Err(Refusal::Loading) => {
                ui.label(RichText::new("Loading…").color(t.dim));
            }
            Err(r) => {
                ui.label(RichText::new(crate::words::refusal(&r)).color(t.red));
            }
            Ok(y) => self.preview(ui, t, &y),
        }
    }

    /// Value to name, as the set would name what callers pass; each value no name covers a gap.
    fn preview(&self, ui: &mut Ui, t: &Theme, y: &FamilyYield) {
        if let Some(none) = &y.none {
            ui.label(RichText::new(crate::words::plain(none)).color(t.red));
            return;
        }
        ui.label(
            RichText::new(format!(
                "{} #defines of {} {}*",
                y.members.len(),
                y.family.header,
                y.family.prefix
            ))
            .size(t.small)
            .color(t.dim),
        );
        if !self.passed.is_empty() {
            // Many values scroll here, so the dialog's buttons stay on the page.
            egui::ScrollArea::vertical()
                .id_salt("make-set-preview-scroll")
                .max_height(220.0)
                .show(ui, |ui| {
                    egui::Grid::new("make-set-preview")
                        .num_columns(2)
                        .spacing([12.0, 2.0])
                        .show(ui, |ui| {
                            for p in &self.passed {
                                ui.label(RichText::new(&p.words).monospace().color(t.purple));
                                match y.members.iter().find(|(v, _, _)| *v == p.value) {
                                    Some((_, name, _)) => {
                                        ui.label(RichText::new(name).monospace().color(t.fg));
                                    }
                                    None => {
                                        ui.label(
                                            RichText::new(format!("{} has no name", p.words))
                                                .color(t.red),
                                        );
                                    }
                                }
                                ui.end_row();
                            }
                        });
                });
        }
        match &y.source {
            Some(s) => {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("where its names apply cites")
                            .size(t.small)
                            .color(t.dim),
                    );
                    chip(
                        ui,
                        t,
                        &crate::words::plain(&s.words()),
                        Tone::Teal,
                        Some("the family's first #define"),
                    );
                });
            }
            None => {
                ui.label(RichText::new("the family names no value: nothing to cite").color(t.dim));
            }
        }
    }

    /// The person's own values: a name for each value passed, and the source they rest on.
    fn own_body(&mut self, ui: &mut Ui, t: &Theme, atlas: &dyn Atlas, line: Option<&LineAt>) {
        if self.passed.is_empty() {
            ui.label(
                RichText::new("no values yet: name them in the family's values step")
                    .size(t.small)
                    .color(t.dim),
            );
        }
        for (i, p) in self.passed.iter().enumerate() {
            if let Some(n) = self.names.get_mut(i) {
                step_panel::field(
                    ui,
                    &format!("name of {}", p.words),
                    n,
                    "left empty: it has no name",
                );
            }
        }
        self.refused_at(ui, t, "values");
        if self.passed.is_empty() && self.target.is_none() {
            return;
        }
        let of = FormFor::Binding {
            library: self.library.clone(),
            set: self.name.trim().to_string(),
        };
        let c = self
            .source
            .get_or_insert_with(|| SourceChoice::new(of.clone(), None));
        c.about(of, None);
        c.ui(ui, t, atlas, None, line);
        self.refused_at(ui, t, "source");
    }

    /// An existing family applied: what its names apply to.
    fn bind_body(&mut self, ui: &mut Ui, t: &Theme) -> Option<Act> {
        let set = self.existing.clone().unwrap_or_default();
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("its names apply to").color(t.soft));
            for (i, (target, w)) in self.targets.iter().enumerate() {
                let words = crate::words::target_said(target, w);
                if ui.selectable_label(self.target == Some(i), words).clicked() {
                    self.target = Some(i);
                }
            }
        });
        if let Some(s) = self
            .sets
            .iter()
            .find(|s| s.set == set)
            .and_then(|s| s.source.as_ref())
        {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("where its names apply cites")
                        .size(t.small)
                        .color(t.dim),
                );
                chip(ui, t, &crate::words::plain(&s.words()), Tone::Green, None);
            });
        }
        if let Some((_, why)) = &self.refusal {
            crate::blocks::Refused::new(&crate::words::plain(why))
                .note(crate::words::NOTHING_CHANGED)
                .show(ui);
        }
        let words = self
            .target
            .and_then(|i| self.targets.get(i))
            .map(|(t, w)| crate::words::target_said(t, w));
        ui.horizontal_wrapped(|ui| {
            let mut act = None;
            if let Some(w) = words {
                if ui.button(format!("Apply {set} to {w}")).clicked() {
                    act = Some(Act::Bind);
                }
            }
            if ui.button("Cancel").clicked() {
                act = Some(Act::Cancel);
            }
            act
        })
        .inner
    }

    fn refuse(&mut self, r: Refusal) {
        self.refusal = Some(match r {
            Refusal::Refused { field, why } => (field, why),
            other => (None, crate::words::refusal(&other)),
        });
    }

    /// The set made, bound where `bind`, in one edit.
    fn make(
        &mut self,
        atlas: &mut dyn Atlas,
        bind: bool,
        _status: &mut Option<String>,
    ) -> Option<Made> {
        let target = bind
            .then(|| {
                self.target
                    .and_then(|i| self.targets.get(i))
                    .map(|(t, _)| t.clone())
            })
            .flatten();
        let (from, values, source) = if self.own {
            let values: Vec<NamedValue> = self
                .passed
                .iter()
                .zip(&self.names)
                .filter(|(_, n)| !n.trim().is_empty())
                .map(|(p, n)| NamedValue {
                    value: p.value,
                    name: n.trim().to_string(),
                })
                .collect();
            let source = if values.is_empty() && target.is_none() {
                None
            } else {
                match self.source.as_ref().map(|c| c.source()) {
                    Some(Ok((s, _))) => Some(s),
                    Some(Err(r)) => {
                        self.refuse(r);
                        return None;
                    }
                    None => {
                        self.refusal = Some((Some("source".into()), "no source is picked".into()));
                        return None;
                    }
                }
            };
            (None, values, source)
        } else {
            let family = self.family();
            let rev = atlas.revision();
            let y = atlas.constant_family(rev, &self.library, &family, self.argument.as_ref());
            let source: Option<Source> = match y {
                Ok(y) => y.source,
                // The control's old way: an answer not in yet is taken as no source.
                Err(_) if self.early => None,
                // Never sent without the family's source: Make waits for it.
                Err(Refusal::Loading) => {
                    self.refusal = Some((None, READING.into()));
                    return None;
                }
                Err(r) => {
                    self.refuse(r);
                    return None;
                }
            };
            (Some(family), Vec::new(), source)
        };
        let set = self.name.trim().to_string();
        let e = Edit::ConstantMake {
            library: self.library.clone(),
            set: set.clone(),
            kind: self.kind.unwrap_or(SetKind::Enum),
            from,
            values,
            bind: target.clone(),
            source,
        };
        match send(atlas, e) {
            Ok(_) => Some(Made {
                set,
                bound: target.is_some(),
            }),
            Err(r) => {
                self.refuse(r);
                None
            }
        }
    }

    /// The set that exists bound to the target picked, citing the source its binding is offered.
    fn bind(&mut self, atlas: &mut dyn Atlas, _status: &mut Option<String>) -> Option<Made> {
        let set = self.existing.clone()?;
        let target = self
            .target
            .and_then(|i| self.targets.get(i))
            .map(|(t, _)| t.clone())?;
        let Some(source) = self
            .sets
            .iter()
            .find(|s| s.set == set)
            .and_then(|s| s.source.clone())
        else {
            self.refusal = Some((
                Some("source".into()),
                format!(
                    "no source is offered for where {set}'s names apply: say it in the family's own step"
                ),
            ));
            return None;
        };
        let e = Edit::ConstantBind {
            library: self.library.clone(),
            set: set.clone(),
            target,
            source,
        };
        match send(atlas, e) {
            Ok(_) => Some(Made { set, bound: true }),
            Err(r) => {
                self.refuse(r);
                None
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Act {
    Make { bind: bool },
    Bind,
    Cancel,
}
