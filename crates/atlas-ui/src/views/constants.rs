//! ATL-2.6: the constants view (ps4-abi decision-41 of ps4-abi): the library's sets — bound to a type,
//! bound to a parameter, a field or a return, bound to nothing yet — and the arguments callers
//! pass constants to with no set; the set's values in the middle, each with its origin's chip and
//! what callers pass, the gaps, the C as it reads with the set and where it is used; its steps
//! with the step's Fill in and Evidence. And an argument's values row in the function view.

use egui::{RichText, Ui};

use atlas_api::{
    ArgValues, Atlas, BindTarget, ConstantList, ConstantRow, ConstantSet, Edit, Family,
    FamilyYield, FormFor, FunctionId, HeaderProposal, Refusal, SetKind, Source, SourceLine,
    StepKind,
};

use super::layouts::{library, send};
use super::step_panel::{self, StepPanel};
use crate::components::{chip, dialog, SourceChoice, Tone};
use crate::theme::Theme;
use crate::{LineAt, Selection};

fn badge_tone(badge: &str) -> Tone {
    match badge {
        "FreeBSD" | "FreeBSD + yours" => Tone::Teal,
        "yours" => Tone::Green,
        _ => Tone::Neutral,
    }
}

/// What is typed in the view, kept while the set shown is the same.
#[derive(Default)]
struct Draft {
    set: Option<String>,
    own: bool,
    tree: String,
    header: String,
    prefix: String,
    value: String,
    name: String,
    ty: String,
    function: usize,
    param: String,
    returns: bool,
    /// The source a value or a binding is written with: the line offered, or the one form.
    source: Option<SourceChoice>,
    /// The line selected in the code view, as the view was last drawn.
    line: Option<LineAt>,
    family: Option<Result<FamilyYield, String>>,
    headers: Option<Result<Vec<HeaderProposal>, String>>,
    refusal: Option<String>,
}

#[derive(Default)]
pub struct ConstantsView {
    steps: StepPanel,
    draft: Draft,
    /// The proposed argument selected, where one is rather than a set.
    proposed: Option<ConstantRow>,
    new_set: String,
    new_open: bool,
    removing: bool,
}

impl ConstantsView {
    /// Show `set`: from a link elsewhere (an argument's values row).
    pub fn open(&mut self, sel: &mut Selection, set: &str) {
        sel.set = Some(set.into());
        self.proposed = None;
        self.steps = StepPanel::default();
        self.draft = Draft::default();
    }

    /// The dialog that removes the set shown, and its bindings.
    #[allow(clippy::too_many_arguments)]
    fn remove_dialog(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        atlas: &mut dyn Atlas,
        sel: &mut Selection,
        library: &str,
        set: Option<&Result<ConstantSet, Refusal>>,
        status: &mut Option<String>,
    ) {
        if let Some(Ok(s)) = set {
            let r = dialog(
                ui.ctx(),
                t,
                egui::Id::new("remove-set"),
                "Remove the set",
                &s.name,
                360.0,
                |ui| {
                    ui.label(format!("Remove {} and its bindings?", s.name));
                    ui.horizontal(|ui| {
                        let yes = ui.button("Remove").clicked();
                        let no = ui.button("Cancel").clicked();
                        (yes, no)
                    })
                    .inner
                },
            );
            let (yes, no) = r.inner;
            if yes {
                let e = Edit::ConstantRemove {
                    library: library.to_string(),
                    set: s.name.clone(),
                };
                match send(atlas, e) {
                    Ok(a) => {
                        *status = Some(a.message);
                        sel.set = None;
                    }
                    Err(r) => self.draft.refusal = Some(r.to_string()),
                }
            }
            if yes || no || r.should_close {
                self.removing = false;
            }
        } else {
            self.removing = false;
        }
    }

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
        let list = atlas.constants(rev, &library);
        if sel.set.is_none() && self.proposed.is_none() {
            sel.set = list.as_ref().ok().and_then(|l| {
                l.groups
                    .iter()
                    .filter(|g| g.id != "proposed")
                    .flat_map(|g| &g.rows)
                    .next()
                    .map(|r| r.name.clone())
            });
        }
        let set = sel
            .set
            .clone()
            .filter(|_| self.proposed.is_none())
            .map(|s| atlas.constant_set(rev, &library, &s));
        if self.draft.set != sel.set {
            self.draft = Draft {
                set: sel.set.clone(),
                ..Draft::default()
            };
            if let Some(Ok(s)) = &set {
                if let Some(f) = &s.from {
                    self.draft.tree.clone_from(&f.tree);
                    self.draft.header.clone_from(&f.header);
                    self.draft.prefix.clone_from(&f.prefix);
                } else {
                    self.draft.tree = "11".into();
                }
            }
        }
        let mut pick: Option<Result<String, ConstantRow>> = None;
        let mut make = false;
        super::layouts::columns(
            ui,
            "constants",
            |ui| {
                set_list(
                    ui,
                    t,
                    &library,
                    &list,
                    sel,
                    self.proposed.as_ref(),
                    (&mut self.new_open, &mut self.new_set),
                    &mut pick,
                    &mut make,
                )
            },
            |ui| match &set {
                None => match &self.proposed {
                    Some(_) => {
                        ui.label(RichText::new("no set: no steps").color(t.dim));
                    }
                    None => {
                        ui.label(RichText::new("select a set").color(t.dim));
                    }
                },
                Some(Err(r)) => {
                    ui.label(RichText::new(r.to_string()).color(t.red));
                }
                Some(Ok(s)) => {
                    if self.steps.list(ui, t, &s.steps) {
                        self.draft.refusal = None;
                    }
                    ui.separator();
                    if let Some(i) = self.steps.shown(&s.steps) {
                        let step = &s.steps.steps[i];
                        if self.steps.tabs(ui, t, step) {
                            self.draft.line = sel.line.clone();
                            let jump = fill(
                                ui,
                                t,
                                atlas,
                                s,
                                step.kind,
                                &mut self.draft,
                                status,
                                &mut self.removing,
                            );
                            if let Some(kind) = jump {
                                self.steps.picked =
                                    s.steps.steps.iter().position(|x| x.kind == kind);
                            }
                        } else {
                            evidence(ui, t, s, step.kind);
                        }
                    }
                }
            },
            |ui| match (&set, &self.proposed) {
                (_, Some(r)) => {
                    ui.label(RichText::new(&r.name).color(t.bright).strong());
                    ui.label(RichText::new(&r.sub).color(t.soft));
                    ui.label(
                        RichText::new(
                            "Make a set for it, then bind it here — or bind one from its \
                             argument's values row in the function view.",
                        )
                        .color(t.dim),
                    );
                }
                (Some(Ok(s)), None) => middle(ui, t, s),
                (Some(Err(r)), None) => {
                    ui.label(RichText::new(r.to_string()).color(t.red));
                }
                (None, None) => {
                    ui.label(
                        RichText::new("select a set, or an argument callers pass constants to")
                            .color(t.dim),
                    );
                }
            },
        );
        if self.removing {
            self.remove_dialog(ui, t, atlas, sel, &library, set.as_ref(), status);
        }
        if make {
            let name = self.new_set.trim().to_string();
            let e = Edit::ConstantNew {
                library: library.clone(),
                set: name.clone(),
                kind: SetKind::Enum,
            };
            match send(atlas, e) {
                Ok(a) => {
                    *status = Some(a.message);
                    self.new_open = false;
                    self.open(sel, &name);
                }
                Err(r) => *status = Some(r.to_string()),
            }
        }
        match pick {
            Some(Ok(name)) => self.open(sel, &name),
            Some(Err(row)) => {
                self.proposed = Some(row);
                self.steps = StepPanel::default();
            }
            None => {}
        }
    }
}

/// The library's sets, by group, each with its badge; a set picked (`Ok`) or a proposed one
/// (`Err`) into `pick`; a new set asked for, named in the form `new_open` shows, into `make`.
#[allow(clippy::too_many_arguments)]
fn set_list(
    ui: &mut Ui,
    t: &Theme,
    library: &str,
    list: &Result<ConstantList, Refusal>,
    sel: &Selection,
    proposed: Option<&ConstantRow>,
    (new_open, new_set): (&mut bool, &mut String),
    pick: &mut Option<Result<String, ConstantRow>>,
    make: &mut bool,
) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(library).color(t.bright).strong());
        ui.label(RichText::new("· constant sets").size(t.small).color(t.dim));
    });
    ui.label(
        RichText::new("a set names the values of a type or a parameter")
            .size(t.small)
            .color(t.faint),
    );
    match list {
        Err(r) => {
            ui.label(RichText::new(r.to_string()).color(t.red));
        }
        Ok(l) => {
            for g in &l.groups {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(g.label.to_uppercase()).color(t.muted));
                    ui.label(
                        RichText::new(g.rows.len().to_string())
                            .size(t.small)
                            .color(t.dim),
                    );
                });
                if g.rows.is_empty() {
                    ui.label(RichText::new("none").size(t.small).color(t.dim));
                }
                for r in &g.rows {
                    let on = if g.id == "proposed" {
                        proposed.is_some_and(|p| p.name == r.name)
                    } else {
                        proposed.is_none() && sel.set.as_deref() == Some(r.name.as_str())
                    };
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .selectable_label(on, &r.name)
                            .on_hover_text(&r.sub)
                            .clicked()
                        {
                            *pick = Some(if g.id == "proposed" {
                                Err(r.clone())
                            } else {
                                Ok(r.name.clone())
                            });
                        }
                        chip(ui, t, &r.badge, badge_tone(&r.badge), None);
                    });
                    ui.add(
                        egui::Label::new(RichText::new(&r.sub).size(t.small).color(t.dim)).wrap(),
                    );
                }
            }
        }
    }
    ui.add_space(6.0);
    if ui.button("A new set…").clicked() {
        *new_open = !*new_open;
    }
    if *new_open {
        step_panel::field(ui, "the set's name", new_set, "a C identifier");
        if ui.button("Make the set").clicked() {
            *make = true;
        }
    }
}

/// The set's values, its gaps, the C as it reads with it, and where it is used.
fn middle(ui: &mut Ui, t: &Theme, s: &ConstantSet) {
    let kind = match s.kind {
        SetKind::Enum => "enum",
        SetKind::Flags => "flags",
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(&s.name).color(t.bright).strong());
        ui.label(
            RichText::new(format!("{kind} · {} values", s.values.len()))
                .size(t.small)
                .color(t.dim),
        );
        let source = if s.source.is_empty() {
            "no values yet"
        } else {
            &s.source
        };
        chip(ui, t, source, Tone::Neutral, Some(source));
    });
    let bound = if s.bindings.is_empty() {
        "bound to nothing yet".to_string()
    } else {
        format!(
            "bound: {}",
            s.used_by
                .iter()
                .map(|u| u.label.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    ui.label(RichText::new(bound).size(t.small).color(t.dim));
    if let Some(u) = &s.unread {
        ui.label(RichText::new(format!("its FreeBSD family was not read: {u}")).color(t.red));
    }
    egui::Grid::new("set-values")
        .num_columns(4)
        .spacing([12.0, 4.0])
        .striped(false)
        .show(ui, |ui| {
            for h in ["value", "name", "from", "passed by callers"] {
                ui.label(RichText::new(h).size(t.small).color(t.muted));
            }
            ui.end_row();
            for v in &s.values {
                ui.label(RichText::new(&v.words).monospace().color(t.purple));
                ui.label(RichText::new(&v.name).monospace().color(t.fg));
                let tone = if v.origin == "freebsd" {
                    Tone::Teal
                } else {
                    Tone::Green
                };
                chip(ui, t, &v.from, tone, Some(&v.from));
                let passed = if v.sites > 0 {
                    format!("{} site(s): {}", v.sites, v.passed_to.join(", "))
                } else {
                    "—".into()
                };
                ui.label(RichText::new(passed).size(t.small).color(t.dim));
                ui.end_row();
            }
            for g in &s.gaps {
                ui.label(RichText::new(&g.words).monospace().color(t.purple));
                ui.label(RichText::new("no name").color(t.red));
                ui.label(
                    RichText::new("a gap: it stays a number in the C until you name it")
                        .size(t.small)
                        .color(t.dim),
                );
                ui.label(
                    RichText::new(format!("{} site(s): {}", g.sites, g.passed_to.join(", ")))
                        .size(t.small)
                        .color(t.dim),
                );
                ui.end_row();
            }
        });
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("what Ghidra's C shows").color(t.bright));
        ui.label(
            RichText::new("each call, with the set")
                .size(t.small)
                .color(t.dim),
        );
    });
    if s.preview.is_empty() {
        ui.label(RichText::new("no call site passes it a constant").color(t.dim));
    }
    for line in &s.preview {
        ui.label(RichText::new(line).monospace().color(t.soft));
    }
    ui.add_space(8.0);
    ui.label(RichText::new("used by").color(t.bright));
    if s.used_by.is_empty() {
        ui.label(RichText::new("nothing yet: bind it").color(t.dim));
    }
    for u in &s.used_by {
        let via = if u.via == "type" {
            "through its type"
        } else {
            "its own"
        };
        ui.label(RichText::new(format!("{} ({via})", u.label)).color(t.fg));
    }
}

fn evidence(ui: &mut Ui, t: &Theme, s: &ConstantSet, kind: StepKind) {
    match kind {
        StepKind::Values | StepKind::Gaps => {
            for v in &s.values {
                ui.label(
                    RichText::new(format!("{} {} — {}", v.words, v.name, v.from))
                        .size(t.small)
                        .color(t.fg),
                );
            }
            for g in &s.gaps {
                ui.label(
                    RichText::new(format!(
                        "{}: passed by {}, no name",
                        g.words,
                        g.passed_to.join(", ")
                    ))
                    .size(t.small)
                    .color(t.red),
                );
            }
        }
        StepKind::Bind => {
            for u in &s.used_by {
                ui.label(
                    RichText::new(format!("{} ({})", u.label, u.via))
                        .size(t.small)
                        .color(t.fg),
                );
            }
        }
        _ => {
            ui.label(
                RichText::new("Only what bears on this step.")
                    .size(t.small)
                    .color(t.faint),
            );
        }
    }
}

impl Draft {
    /// The source asked for `of`, the set's first offered line shown first; drawn.
    fn ask_source(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        atlas: &dyn Atlas,
        of: FormFor,
        offered: Option<SourceLine>,
    ) {
        let c = self
            .source
            .get_or_insert_with(|| SourceChoice::new(of.clone(), offered.clone()));
        c.about(of, offered);
        c.ui(ui, t, atlas, None, self.line.as_ref());
    }

    /// The source picked, or why not, kept as the draft's refusal.
    fn picked(&mut self) -> Option<Source> {
        match self.source.as_ref().map(|c| c.source()) {
            Some(Ok((s, _))) => Some(s),
            Some(Err(r)) => {
                self.refusal = Some(r.to_string());
                None
            }
            None => {
                self.refusal = Some("source: no source is picked".into());
                None
            }
        }
    }
}

fn run(atlas: &mut dyn Atlas, e: Edit, d: &mut Draft, status: &mut Option<String>) -> bool {
    match send(atlas, e) {
        Ok(a) => {
            *status = Some(a.message);
            d.refusal = None;
            true
        }
        Err(r) => {
            d.refusal = Some(r.to_string());
            false
        }
    }
}

/// The step's Fill in; the step to show next, where one is asked for.
#[allow(clippy::too_many_arguments)]
fn fill(
    ui: &mut Ui,
    t: &Theme,
    atlas: &mut dyn Atlas,
    s: &ConstantSet,
    kind: StepKind,
    d: &mut Draft,
    status: &mut Option<String>,
    removing: &mut bool,
) -> Option<StepKind> {
    let (library, set) = (s.library.clone(), s.name.clone());
    let mut jump = None;
    match kind {
        StepKind::SetName => {
            ui.label(
                RichText::new(
                    "the set's name is the decomp enum's; a type's binding names it after the type",
                )
                .color(t.soft),
            );
            if ui.button("Remove the set…").clicked() {
                *removing = true;
            }
        }
        StepKind::SetKind => {
            ui.label(RichText::new("one value at a time, or values OR'd together").color(t.soft));
            ui.horizontal(|ui| {
                for (k, label) in [(SetKind::Enum, "enum"), (SetKind::Flags, "flags")] {
                    if ui.selectable_label(s.kind == k, label).clicked() && s.kind != k {
                        let e = Edit::ConstantKind {
                            library: library.clone(),
                            set: set.clone(),
                            kind: k,
                        };
                        run(atlas, e, d, status);
                    }
                }
            });
        }
        StepKind::Values => values_form(ui, t, atlas, s, d, status),
        StepKind::Bind => bind_form(ui, t, atlas, s, d, status),
        StepKind::Gaps => {
            ui.label(
                RichText::new("a value no name covers stays a number in the C until you name it")
                    .color(t.soft),
            );
            for g in &s.gaps {
                ui.label(
                    RichText::new(format!(
                        "○ {} — passed by {}",
                        g.words,
                        g.passed_to.join(", ")
                    ))
                    .color(t.fg),
                );
            }
            if !s.gaps.is_empty() && ui.button("Name them among the values").clicked() {
                d.own = true;
                d.value = s.gaps[0].words.clone();
                jump = Some(StepKind::Values);
            }
        }
        _ => {
            ui.label(RichText::new("When the rest is done.").color(t.dim));
        }
    }
    if let Some(r) = &d.refusal {
        ui.add(egui::Label::new(RichText::new(r).color(t.red)).wrap());
    }
    jump
}

/// The argument a family is held to: the first the set is bound to.
fn held_to(s: &ConstantSet) -> Option<(FunctionId, usize)> {
    s.used_by.iter().find_map(|u| u.argument.clone())
}

fn values_form(
    ui: &mut Ui,
    t: &Theme,
    atlas: &mut dyn Atlas,
    s: &ConstantSet,
    d: &mut Draft,
    status: &mut Option<String>,
) {
    let (library, set) = (s.library.clone(), s.name.clone());
    ui.label(RichText::new("Where do the values come from?").color(t.soft));
    ui.horizontal(|ui| {
        if ui.selectable_label(!d.own, "A FreeBSD header").clicked() {
            d.own = false;
        }
        if ui.selectable_label(d.own, "My own values").clicked() {
            d.own = true;
        }
    });
    let rev = atlas.revision();
    if !d.own {
        step_panel::field(ui, "tree", &mut d.tree, "11 or 9");
        step_panel::field(ui, "header", &mut d.header, "sys/sys/time.h");
        step_panel::field(ui, "prefix", &mut d.prefix, "CLOCK_");
        let at = held_to(s);
        // A query still loading (ATL-13) is asked again each frame until it answers.
        let still = Refusal::Loading.to_string();
        let headers_loading = matches!(&d.headers, Some(Err(w)) if *w == still);
        let family_loading = matches!(&d.family, Some(Err(w)) if *w == still);
        ui.horizontal_wrapped(|ui| {
            if let Some(at) = &at {
                if ui.button("Propose headers").clicked() || headers_loading {
                    d.headers = Some(
                        atlas
                            .constant_headers(rev, &library, d.tree.trim(), at)
                            .map_err(|r| r.to_string()),
                    );
                }
            }
            if ui.button("What it yields").clicked() || family_loading {
                let family = Family {
                    tree: d.tree.trim().into(),
                    header: d.header.trim().into(),
                    prefix: d.prefix.trim().into(),
                };
                d.family = Some(
                    atlas
                        .constant_family(rev, &library, &family, at.as_ref())
                        .map_err(|r| r.to_string()),
                );
            }
        });
        let mut take = None;
        match &d.headers {
            Some(Ok(hs)) if hs.is_empty() => {
                ui.label(
                    RichText::new("no header defines a family named for the parameter")
                        .color(t.dim),
                );
            }
            Some(Ok(hs)) => {
                for h in hs {
                    let label = format!("{} — {}* ({})", h.header, h.prefix, h.defines);
                    if ui.button(label).clicked() {
                        take = Some(h.clone());
                    }
                }
            }
            Some(Err(r)) => {
                ui.label(RichText::new(r).color(t.red));
            }
            None => {}
        }
        if let Some(h) = take {
            d.header = h.header;
            d.prefix = h.prefix;
        }
        match &d.family {
            Some(Ok(y)) => match &y.none {
                Some(none) => {
                    ui.label(RichText::new(none).color(t.red));
                }
                None => {
                    let (first, last) = (y.members.first(), y.members.last());
                    if let (Some(f), Some(l)) = (first, last) {
                        let mut words = format!(
                            "{} #defines at {}:{}–{} · {} {} … {} {}",
                            y.members.len(),
                            y.family.header,
                            f.2,
                            l.2,
                            f.1,
                            f.0,
                            l.1,
                            l.0
                        );
                        if !y.covers.is_empty() {
                            words.push_str(&format!(" · they cover {}", y.covers.join(", ")));
                        }
                        if !y.misses.is_empty() {
                            words.push_str(&format!(" · not {}", y.misses.join(", ")));
                        }
                        ui.add(
                            egui::Label::new(RichText::new(words).size(t.small).color(t.fg)).wrap(),
                        );
                    }
                }
            },
            Some(Err(r)) => {
                ui.label(RichText::new(r).color(t.red));
            }
            None => {}
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("Set the values").clicked() {
                let e = Edit::ConstantFrom {
                    library: library.clone(),
                    set: set.clone(),
                    from: Some(Family {
                        tree: d.tree.trim().into(),
                        header: d.header.trim().into(),
                        prefix: d.prefix.trim().into(),
                    }),
                };
                run(atlas, e, d, status);
            }
            if s.from.is_some() && ui.button("Take the family away").clicked() {
                let e = Edit::ConstantFrom {
                    library: library.clone(),
                    set: set.clone(),
                    from: None,
                };
                run(atlas, e, d, status);
            }
        });
        ui.label(
            RichText::new("cites the pinned tree's header, never typed")
                .size(t.small)
                .color(t.faint),
        );
    } else {
        let own: Vec<_> = s.values.iter().filter(|v| v.origin == "yours").collect();
        if own.is_empty() {
            ui.label(RichText::new("no values of your own yet").color(t.dim));
        }
        for v in own {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("{} {}", v.words, v.name)).monospace());
                ui.label(RichText::new(&v.from).size(t.small).color(t.dim));
                if ui.button(format!("Remove {}", v.words)).clicked() {
                    let e = Edit::ConstantRemoveValue {
                        library: library.clone(),
                        set: set.clone(),
                        value: v.value,
                    };
                    run(atlas, e, d, status);
                }
            });
        }
        step_panel::field(ui, "value", &mut d.value, "16 or 0x10");
        step_panel::field(ui, "value's name", &mut d.name, "SCE_CLOCK_…");
        let of = FormFor::ConstantValue {
            library: library.clone(),
            set: set.clone(),
        };
        d.ask_source(ui, t, &*atlas, of, s.steps.sources.first().cloned());
        if ui.button("Add the value").clicked() {
            match parse_value(&d.value) {
                None => d.refusal = Some("value: a number, 16 or 0x10".into()),
                Some(value) => {
                    if let Some(source) = d.picked() {
                        let e = Edit::ConstantValue {
                            library: library.clone(),
                            set: set.clone(),
                            value,
                            name: d.name.trim().into(),
                            source,
                        };
                        run(atlas, e, d, status);
                    }
                }
            }
        }
    }
}

fn parse_value(text: &str) -> Option<i64> {
    let t = text.trim();
    match t.strip_prefix("0x") {
        Some(h) => i64::from_str_radix(h, 16).ok(),
        None => t.parse().ok(),
    }
}

fn bind_form(
    ui: &mut Ui,
    t: &Theme,
    atlas: &mut dyn Atlas,
    s: &ConstantSet,
    d: &mut Draft,
    status: &mut Option<String>,
) {
    let (library, set) = (s.library.clone(), s.name.clone());
    ui.add(
        egui::Label::new(
            RichText::new(
                "What does the set name? A type: every parameter and field of it, everywhere. \
                 One parameter, field or return: for a plain int. A parameter's own set wins \
                 over its type's.",
            )
            .color(t.soft),
        )
        .wrap(),
    );
    for b in &s.bindings {
        if ui.button(format!("Unbind {}", b.label)).clicked() {
            let e = Edit::ConstantUnbind {
                library: library.clone(),
                set: set.clone(),
                target: b.target.clone(),
            };
            run(atlas, e, d, status);
        }
        ui.horizontal_wrapped(|ui| {
            for src in &b.sources {
                let tone = match src {
                    atlas_api::Source::Freebsd { .. } => Tone::Teal,
                    _ => Tone::Green,
                };
                chip(ui, t, &src.words(), tone, Some(&src.words()));
            }
        });
    }
    let functions: Vec<(FunctionId, String)> = atlas
        .functions()
        .into_iter()
        .filter(|(f, _)| f.library == library)
        .collect();
    step_panel::field(ui, "type", &mut d.ty, "a type: clockid_t");
    ui.label(RichText::new("or a function's").size(t.small).color(t.dim));
    if !functions.is_empty() {
        d.function = d.function.min(functions.len() - 1);
        egui::ComboBox::new("bind-function", "function")
            .selected_text(&functions[d.function].1)
            .show_ui(ui, |ui| {
                for (i, (_, name)) in functions.iter().enumerate() {
                    ui.selectable_value(&mut d.function, i, name);
                }
            });
    }
    ui.horizontal(|ui| {
        step_panel::field(ui, "argument", &mut d.param, "0");
        ui.checkbox(&mut d.returns, "its return");
    });
    let of = FormFor::Binding {
        library: library.clone(),
        set: set.clone(),
    };
    d.ask_source(ui, t, &*atlas, of, s.steps.sources.first().cloned());
    if ui.button("Bind").clicked() {
        let target = if !d.ty.trim().is_empty() {
            Some(BindTarget::Type {
                ty: d.ty.trim().into(),
            })
        } else if let Some((f, _)) = functions.get(d.function) {
            if d.returns {
                Some(BindTarget::Returns {
                    function: f.clone(),
                })
            } else {
                d.param.trim().parse().ok().map(|param| BindTarget::Param {
                    function: f.clone(),
                    param,
                })
            }
        } else {
            None
        };
        match target {
            None => d.refusal = Some("a type, or a function's argument or return".into()),
            Some(target) => {
                if let Some(source) = d.picked() {
                    let e = Edit::ConstantBind {
                        library,
                        set,
                        target,
                        source,
                    };
                    run(atlas, e, d, status);
                }
            }
        }
    }
}

// ---------------------------------------------------------------- the function view's row

/// An argument's values rows, under the function's steps: the set bound to it, through its type
/// or its own, with a link to it; or what callers pass and the sets proposed, those covering most
/// first, each bound from here.
#[derive(Default)]
pub struct ValuesRows {
    /// The set to bind to an argument, `(position, set)`, while its source is picked.
    binding: Option<(usize, String)>,
    source: Option<SourceChoice>,
    refusal: Option<String>,
    /// A set a link asked to open, taken by the shell.
    pub open: Option<String>,
}

impl ValuesRows {
    /// The values row of argument `position` of `function`, where it has one: drawn in that
    /// argument's step of the function view (ATL-2.6 AC2).
    pub fn arg(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        atlas: &mut dyn Atlas,
        (function, position): (&FunctionId, usize),
        status: &mut Option<String>,
        line: Option<&LineAt>,
    ) {
        let rev = atlas.revision();
        let Ok(values) = atlas.arg_values(rev, function) else {
            return;
        };
        for v in values.iter().filter(|v| v.position == position) {
            self.row(ui, t, atlas, v, status, line);
        }
    }

    fn row(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        atlas: &mut dyn Atlas,
        v: &ArgValues,
        status: &mut Option<String>,
        line: Option<&LineAt>,
    ) {
        let passed = if v.passed.is_empty() {
            String::new()
        } else {
            format!(" · callers pass {}", v.passed.join(", "))
        };
        ui.label(RichText::new(format!("arg {} values", v.position)).color(t.muted));
        if let Some(set) = &v.set {
            let via = if v.via.as_deref() == Some("type") {
                "through its type"
            } else {
                "its own"
            };
            ui.label(
                RichText::new(format!("{set} · {via} · {} names{passed}", v.names)).color(t.fg),
            );
            if !v.gaps.is_empty() {
                ui.label(
                    RichText::new(format!(
                        "not named: {} — each stays a number in the C",
                        v.gaps.join(", ")
                    ))
                    .color(t.red),
                );
            }
            if ui.button(format!("Open the set {set}")).clicked() {
                self.open = Some(set.clone());
            }
            return;
        }
        ui.label(RichText::new(format!("none{passed}")).color(t.fg));
        if v.proposals.is_empty() {
            ui.label(
                RichText::new("no set yet: make one in the Constants view")
                    .size(t.small)
                    .color(t.faint),
            );
            return;
        }
        ui.label(
            RichText::new("bind a set… (those covering what callers pass first)")
                .size(t.small)
                .color(t.dim),
        );
        for (set, covers) in &v.proposals {
            let label = format!("Bind {set} — covers {covers} of {}", v.passed.len());
            if ui.button(label).clicked() {
                self.binding = Some((v.position, set.clone()));
                self.refusal = None;
            }
        }
        let Some((position, set)) = self.binding.clone().filter(|(p, _)| *p == v.position) else {
            return;
        };
        let rev = atlas.revision();
        let library = v.function.library.clone();
        let offered = atlas
            .constant_set(rev, &library, &set)
            .ok()
            .and_then(|s| s.steps.sources.first().cloned());
        let of = FormFor::Binding {
            library: library.clone(),
            set: set.clone(),
        };
        let c = self
            .source
            .get_or_insert_with(|| SourceChoice::new(of.clone(), offered.clone()));
        c.about(of, offered);
        c.ui(ui, t, &*atlas, None, line);
        if ui.button(format!("Bind {set} to arg {position}")).clicked() {
            let picked = self.source.as_ref().map(|c| c.source());
            if let Some(Err(r)) = &picked {
                self.refusal = Some(r.to_string());
            }
            if let Some(Ok((src, _))) = picked {
                let e = Edit::ConstantBind {
                    library,
                    set,
                    target: BindTarget::Param {
                        function: v.function.clone(),
                        param: position,
                    },
                    source: src,
                };
                match send(atlas, e) {
                    Ok(a) => {
                        *status = Some(a.message);
                        self.binding = None;
                    }
                    Err(r) => self.refusal = Some(r.to_string()),
                }
            }
        }
        if let Some(r) = &self.refusal {
            ui.label(RichText::new(r).color(t.red));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_read_in_decimal_or_hex() {
        assert_eq!(parse_value("16"), Some(16));
        assert_eq!(parse_value(" 0x10 "), Some(16));
        // Control: a word is no value.
        assert_eq!(parse_value("sixteen"), None);
    }
}
