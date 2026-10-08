//! The function view (canvas Main's centre head and right column): the declaration with what
//! each part rests on and its sources as chips; every step that settles the function; the step
//! selected, its Fill in (its fields, each set with its source through the one source form, the
//! arity choice, FreeBSD's sections carried by paragraph) and its Evidence.

use std::collections::BTreeMap;

use egui::{RichText, Ui};

use atlas_api::{
    Atlas, CarryView, Command, Declaration, Edit, EvidenceBlock, FieldOf, FillField, FillIn,
    FormFor, FunctionId, InHeader, Refusal, SeeAlsoChoice, StepAt, StepState, Steps,
};

use crate::atoms::{Field, FieldAction, Refusal as FieldRefusal};
use crate::components::source_form::{source_chip, SourceFormState};
use crate::components::step_row;
use crate::theme::Theme;
use crate::{LineAt, Selection};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum StepTab {
    #[default]
    Fill,
    Evidence,
}

/// A field being filled in: its text as typed, its source form, the last command's refusal.
pub struct FieldEdit {
    pub at: StepAt,
    pub of: FieldOf,
    /// Which field of the step (an error's row).
    pub index: usize,
    pub text: Vec<String>,
    pub form: Option<SourceFormState>,
    pub refusal: Option<Refusal>,
}

#[derive(Default)]
pub struct FunctionView {
    pub tab: StepTab,
    pub editing: Option<FieldEdit>,
    /// The header's comment block shown under the declaration.
    pub header: bool,
    /// A carry's or a paragraph's refusal, beside it: by section title, or `<section>/<id>`.
    pub carry_refused: BTreeMap<String, String>,
    /// The function the view last drew: a new one starts again at its current step.
    shown: Option<FunctionId>,
    /// A page typed to add under SEE ALSO.
    pub see_also: String,
    /// A step's proposal taken (ATL-22): once the steps after the edit answer, the selection
    /// moves to the next open step after this one of this function.
    advance: Option<(FunctionId, usize)>,
}

impl FunctionView {
    /// The step shown: the one selected, else the current one, else the first.
    pub fn step_shown(steps: &Steps, sel: &Selection) -> Option<usize> {
        if steps.steps.is_empty() {
            return None;
        }
        let n = steps.steps.len();
        Some(match sel.step {
            Some(i) if i < n => i,
            _ => steps.current.filter(|c| *c < n).unwrap_or(0),
        })
    }

    /// The first open step after `after`, else the first open one; `None` (the current) where
    /// none is open.
    pub fn next_open(steps: &Steps, after: usize) -> Option<usize> {
        let open = |s: &atlas_api::Step| {
            matches!(
                s.state,
                StepState::Current | StepState::Todo | StepState::Unsourced
            )
        };
        let all = steps.steps.iter().enumerate();
        all.clone()
            .find(|(i, s)| *i > after && open(s))
            .or_else(|| all.clone().find(|(_, s)| open(s)))
            .map(|(i, _)| i)
    }

    /// A step's proposal taken (ATL-22): its one edit, its refusal kept under the list; taken, the
    /// selection moves on once the steps answer again.
    fn take(
        &mut self,
        atlas: &mut dyn Atlas,
        f: &FunctionId,
        step: usize,
        edit: Edit,
        status: &mut Option<String>,
    ) {
        self.send(atlas, "take", edit, status);
        if !self.carry_refused.contains_key("take") {
            self.editing = None;
            self.advance = Some((f.clone(), step));
        }
    }

    /// The declaration as text, its marks left out: what Copy copies.
    pub fn declaration_text(d: &Declaration) -> String {
        d.parts.iter().map(|p| p.text.as_str()).collect()
    }

    pub fn ui(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        atlas: &mut dyn Atlas,
        sel: &mut Selection,
        status: &mut Option<String>,
        values: &mut crate::views::constants::ValuesRows,
    ) {
        let Some(f) = sel.function.clone() else {
            ui.label(RichText::new("choose a function").color(t.dim));
            return;
        };
        if self.shown.as_ref() != Some(&f) {
            self.shown = Some(f.clone());
            self.editing = None;
            self.carry_refused.clear();
            self.advance = None;
        }
        let rev = atlas.revision();
        let line = sel.line.clone();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                match atlas.declaration(rev, &f) {
                    Ok(d) => self.declaration(ui, t, &d, status),
                    Err(r) => {
                        ui.label(RichText::new(crate::words::refusal(&r)).color(t.red));
                    }
                }
                ui.separator();
                let (steps, of) = crate::cache::answered(rev, || atlas.steps(rev, &f));
                let steps = match steps {
                    Ok(s) => s,
                    Err(r) => {
                        ui.label(RichText::new(crate::words::refusal(&r)).color(t.red));
                        return;
                    }
                };
                // ATL-38: the steps from before the edit, while the new ones are asked, do not move
                // the selection.
                let after_edit = of == rev;
                if let Some((_, after)) = self.advance.take_if(|(g, _)| after_edit && *g == f) {
                    sel.step = Self::next_open(&steps, after);
                }
                let shown = Self::step_shown(&steps, sel);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&steps.name).color(t.bright).strong());
                    if !steps.group.is_empty() {
                        crate::components::badge(ui, t, &crate::words::group(&steps.group))
                            .on_hover_text(crate::words::group_detail(&steps.group).unwrap_or(""));
                    }
                    ui.label(
                        RichText::new(format!("{} of {} steps", steps.done, steps.total))
                            .size(t.small)
                            .color(t.dim),
                    );
                    ui.label(RichText::new(format!("{}%", steps.percent)).color(t.green));
                });
                ui.spacing_mut().item_spacing.y = 2.0;
                let mut took = None;
                for (i, step) in steps.steps.iter().enumerate() {
                    let (r, take) = step_row(ui, t, step, shown == Some(i));
                    if r.clicked() {
                        sel.step = Some(i);
                        self.editing = None;
                    }
                    if let (true, Some(p)) = (take, &step.take) {
                        took = Some((i, p.edit.clone()));
                    }
                }
                ui.spacing_mut().item_spacing.y = 6.0;
                if let Some((i, edit)) = took {
                    self.take(atlas, &f, i, edit, status);
                }
                if let Some(why) = self.carry_refused.get("take") {
                    refused(ui, why);
                }
                let Some(i) = shown else {
                    ui.label(RichText::new("no steps").color(t.dim));
                    return;
                };
                let step = &steps.steps[i];
                ui.separator();
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(self.tab == StepTab::Fill, "Fill in")
                        .clicked()
                    {
                        self.tab = StepTab::Fill;
                    }
                    if ui
                        .selectable_label(self.tab == StepTab::Evidence, "Evidence for it")
                        .clicked()
                    {
                        self.tab = StepTab::Evidence;
                    }
                    ui.label(
                        RichText::new(format!("step: {}", crate::words::step(step))).color(t.dim),
                    );
                });
                let at = StepAt {
                    function: f.clone(),
                    step: i,
                };
                match self.tab {
                    StepTab::Evidence => match atlas.step_evidence(rev, &at) {
                        Ok(blocks) => evidence_blocks(ui, t, &blocks),
                        Err(r) => {
                            ui.label(RichText::new(crate::words::refusal(&r)).color(t.red));
                        }
                    },
                    StepTab::Fill => {
                        let colour = if step.state == StepState::Waiting {
                            t.amber
                        } else {
                            t.soft
                        };
                        ui.add(
                            egui::Label::new(
                                RichText::new(crate::words::plain(&step.why)).color(colour),
                            )
                            .wrap(),
                        )
                        .on_hover_text(crate::words::precise(&step.why));
                        for o in &step.open {
                            let m = if o.person { "✎" } else { "○" };
                            let line = format!("{m} {} — {}", o.what, o.methods);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(crate::words::plain(&line))
                                        .size(t.small)
                                        .color(t.muted),
                                )
                                .wrap(),
                            )
                            .on_hover_text(crate::words::precise(&line));
                        }
                        for n in &step.notes {
                            ui.label(
                                RichText::new(format!(
                                    "– {}: not applicable",
                                    crate::words::plain(n)
                                ))
                                .size(t.small)
                                .color(t.faint),
                            );
                        }
                        // An argument's values: the set bound to it, or those to bind.
                        if let (true, Some(p)) = (step.kind == "param", step.position) {
                            values.arg(ui, t, atlas, (&f, p), status, line.as_ref());
                        }
                        match atlas.fill_in(rev, &at) {
                            Ok(fill) => self.fill_in(ui, t, atlas, &fill, status, line.as_ref()),
                            Err(r) => {
                                ui.label(RichText::new(crate::words::refusal(&r)).color(t.red));
                            }
                        }
                    }
                }
            });
    }

    fn declaration(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        d: &Declaration,
        status: &mut Option<String>,
    ) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("declaration").color(t.muted));
            for (m, w, c) in [
                ("◐", "measured", t.amber),
                ("●", "sourced", t.green),
                ("×", "unsourced", t.red),
                ("○", "unknown", t.muted),
            ] {
                ui.label(RichText::new(format!("{m} {w}")).size(t.small).color(c));
            }
            if ui.button("Copy").clicked() {
                let text = Self::declaration_text(d);
                ui.ctx().copy_text(text.clone());
                *status = Some(format!("copied the declaration {text:?}"));
            }
            if ui.selectable_label(self.header, "Header").clicked() {
                self.header = !self.header;
            }
        });
        match &d.none {
            Some(why) => {
                ui.add(
                    egui::Label::new(RichText::new(crate::words::plain(why)).color(t.amber)).wrap(),
                );
            }
            None => {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for p in &d.parts {
                        if let Some(m) = &p.mark {
                            let c = match m.word.as_str() {
                                "sourced" => t.green,
                                "measured" => t.amber,
                                "unsourced" => t.red,
                                _ => t.muted,
                            };
                            ui.label(RichText::new(&m.mark).size(t.tiny).color(c))
                                .on_hover_text(&m.word);
                        }
                        ui.label(RichText::new(&p.text).font(t.mono(14.0)).color(t.bright));
                    }
                });
            }
        }
        if let Some(h) = &d.in_header {
            in_header(ui, t, h);
        }
        ui.add(
            egui::Label::new(
                RichText::new(crate::words::plain(&d.status.join(" · ")))
                    .size(t.small)
                    .color(t.dim),
            )
            .wrap(),
        );
        if !d.sources.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("sources").size(t.small).color(t.dim));
                for c in &d.sources {
                    source_chip(ui, t, c);
                }
            });
        }
        if self.header {
            egui::Frame::new()
                .fill(t.bg)
                .inner_margin(egui::Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(
                        egui::Label::new(
                            RichText::new(d.header.join("\n"))
                                .font(t.mono(t.small))
                                .color(t.soft),
                        )
                        .wrap(),
                    );
                });
        }
    }

    fn fill_in(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        atlas: &mut dyn Atlas,
        fill: &FillIn,
        status: &mut Option<String>,
        line: Option<&LineAt>,
    ) {
        if !fill.form {
            ui.label(
                RichText::new(
                    "A measurement settles this step; nothing typed here does. What would settle it is above.",
                )
                .color(t.dim),
            );
            return;
        }
        for l in &fill.locked {
            ui.label(
                RichText::new(format!("◐ measured, locked: {}", crate::words::plain(l)))
                    .size(t.small)
                    .color(t.amber),
            )
            .on_hover_text("measured: nobody edits it");
        }
        for n in &fill.notes {
            ui.add(
                egui::Label::new(
                    RichText::new(crate::words::plain(n))
                        .size(t.small)
                        .color(t.muted),
                )
                .wrap(),
            );
        }
        if !fill.suggestions.is_empty() || fill.flow.is_some() {
            self.suggestions(ui, t, atlas, fill, status);
        }
        // The name step's proposal (ATL-22): taken here as from its row; its field opens with it.
        let name = fill.fields.iter().position(|x| x.of == FieldOf::Name);
        if let (Some(p), Some(_)) = (&fill.take, name) {
            ui.horizontal_wrapped(|ui| {
                let words = format!("Take {}", p.value);
                let from = crate::words::plain(&p.from.join("; "));
                if ui.button(&words).on_hover_text(&from).clicked() {
                    let f = fill.at.function.clone();
                    self.take(atlas, &f, fill.at.step, p.edit.clone(), status);
                }
                ui.label(RichText::new(from).size(t.small).color(t.dim));
            });
        }
        if let Some(a) = &fill.arity {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("measured").size(t.small).color(t.dim));
                ui.label(RichText::new(crate::words::plain(&a.bounds)).color(t.soft))
                    .on_hover_text(&a.bounds);
                match (a.exact, &a.open) {
                    (Some(n), _) => {
                        ui.label(
                            RichText::new(format!("· the measurement fixes {n}")).color(t.green),
                        );
                    }
                    (None, Some(open)) => {
                        ui.label(
                            RichText::new(format!("· open: {}", crate::words::plain(open)))
                                .color(t.dim),
                        );
                    }
                    _ => {}
                }
            });
            ui.label(
                RichText::new(format!(
                    "How many integer arguments does it take? Only {} is possible: a count outside what the code shows is refused.",
                    a.values
                        .iter()
                        .map(u32::to_string)
                        .collect::<Vec<_>>()
                        .join(", ")
                ))
                .size(t.small)
                .color(t.muted),
            );
            let editing_arity = self
                .editing
                .as_ref()
                .filter(|e| e.of == FieldOf::Arity)
                .and_then(|e| e.text.first().cloned());
            ui.horizontal_wrapped(|ui| {
                for (k, v) in a.values.iter().enumerate() {
                    let mut label = v.to_string();
                    if let Some(says) = a.says.get(k).filter(|s| !s.is_empty()) {
                        label = format!("{label} {}", crate::words::plain(says));
                    }
                    if a.chosen == Some(*v) {
                        label = format!("{label} · chosen");
                    }
                    let on = editing_arity.as_deref() == Some(&v.to_string())
                        || (editing_arity.is_none() && a.chosen == Some(*v));
                    if ui.selectable_label(on, label).clicked() {
                        let index = fill
                            .fields
                            .iter()
                            .position(|x| x.of == FieldOf::Arity)
                            .unwrap_or(0);
                        self.open(fill, index, vec![v.to_string()]);
                    }
                }
            });
        }
        if let Some(s) = &fill.see_also {
            self.see_also(ui, t, atlas, &fill.at.function, s, status);
        }
        if let Some(ready) = fill.ready {
            self.ready(ui, t, atlas, &fill.at.function, ready, status);
        }
        for (index, field) in fill.fields.iter().enumerate() {
            self.field_row(ui, t, fill, index, field);
            let open = self
                .editing
                .as_ref()
                .is_some_and(|e| e.at == fill.at && e.index == index);
            if open {
                self.edit(ui, t, atlas, status, line);
            }
        }
        if !fill.carry.is_empty() {
            match atlas.carry(atlas.revision(), &fill.at.function) {
                Ok(c) => self.carry(ui, t, atlas, &c, fill, status),
                Err(r) => {
                    ui.label(RichText::new(crate::words::refusal(&r)).color(t.red));
                }
            }
        }
    }

    fn open(&mut self, fill: &FillIn, index: usize, text: Vec<String>) {
        let Some(field) = fill.fields.get(index) else {
            return;
        };
        let form = field.of.sourced().then(|| {
            SourceFormState::new(FormFor::Part {
                function: fill.at.function.clone(),
                part: field.of.part(),
            })
        });
        self.editing = Some(FieldEdit {
            at: fill.at.clone(),
            of: field.of.clone(),
            index,
            text,
            form,
            refusal: None,
        });
    }

    fn field_row(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        fill: &FillIn,
        index: usize,
        field: &FillField,
    ) {
        ui.horizontal_wrapped(|ui| {
            ui.add_sized(
                [90.0, 18.0],
                egui::Label::new(RichText::new(crate::words::plain(&field.label)).color(t.muted)),
            );
            if field.value.is_empty() {
                ui.label(RichText::new("—").color(t.faint));
            } else {
                let text = field.value.join(" — ");
                ui.label(RichText::new(text).font(t.mono(t.text)).color(t.bright));
            }
            match (&field.source, field.unsourced) {
                (Some(c), _) => {
                    source_chip(ui, t, c);
                }
                (None, true) => {
                    ui.label(
                        RichText::new("× no source: say how you know")
                            .size(t.small)
                            .color(t.red),
                    );
                }
                _ => {}
            }
            let editing = self
                .editing
                .as_ref()
                .is_some_and(|e| e.at == fill.at && e.index == index);
            if !editing {
                let label = format!("change {}", crate::words::plain(&field.label));
                let r = ui.add(egui::Button::new(RichText::new("change").size(t.small)));
                r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
                if r.clicked() {
                    // An empty name opens with the step's proposal (ATL-22).
                    let text = match (&field.of, &fill.take) {
                        (FieldOf::Name, Some(p)) if field.value.is_empty() => vec![p.value.clone()],
                        _ => field.value.clone(),
                    };
                    self.open(fill, index, text);
                }
            }
        });
    }

    /// One edit that takes no source, its refusal kept beside what it is about (`key`); applied,
    /// the confirmation strip says what it did.
    fn send(&mut self, atlas: &mut dyn Atlas, key: &str, edit: Edit, _status: &mut Option<String>) {
        let against = atlas.revision();
        match atlas.command(Command { against, edit }) {
            Ok(_) => {
                self.carry_refused.remove(key);
            }
            Err(r) => {
                self.carry_refused
                    .insert(key.into(), crate::words::refusal(&r));
            }
        }
    }

    /// A parameter's suggestions (ATL-6), best first, each taken whole by its rank with every
    /// origin's source, and the name its argument's flow proposes, taken with the chain.
    fn suggestions(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        atlas: &mut dyn Atlas,
        fill: &FillIn,
        status: &mut Option<String>,
    ) {
        let Some(index) = fill.fields.iter().find_map(|x| match x.of {
            FieldOf::Param { index, .. } => Some(index),
            _ => None,
        }) else {
            return;
        };
        let function = &fill.at.function;
        let mut edit = None;
        ui.label(RichText::new("suggested, best first").color(t.muted));
        for s in &fill.suggestions {
            ui.horizontal_wrapped(|ui| {
                let words = match &s.ty {
                    Some(ty) => format!("Take {} · {ty}", s.name),
                    None => format!("Take {}", s.name),
                };
                if ui
                    .button(words)
                    .on_hover_text(crate::words::plain(&s.from.join("\n")))
                    .clicked()
                {
                    edit = Some(Edit::TakeSuggestion {
                        function: function.clone(),
                        index,
                        rank: s.rank,
                    });
                }
                if s.conflict {
                    // The other names, so the warning says what it is about.
                    let others: Vec<&str> = fill
                        .suggestions
                        .iter()
                        .filter(|o| o.name != s.name)
                        .map(|o| o.name.as_str())
                        .collect();
                    let words = match others.is_empty() {
                        true => "another names it otherwise".to_string(),
                        false => format!("another names it otherwise: {}", others.join(", ")),
                    };
                    ui.label(RichText::new(words).color(t.amber));
                }
            });
        }
        if let Some(name) = &fill.flow {
            if ui.button(format!("Take the flow's {name}")).clicked() {
                edit = Some(Edit::AcceptFlow {
                    function: function.clone(),
                    index,
                });
            }
        }
        if let Some(why) = self.carry_refused.get("suggestion") {
            refused(ui, why);
        }
        if let Some(e) = edit {
            self.send(atlas, "suggestion", e, status);
        }
    }

    /// The see also step (ATL-2.9): the pages listed, each removable; those proposed and one
    /// typed, each added. A reference between pages, it takes no source.
    fn see_also(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        atlas: &mut dyn Atlas,
        function: &FunctionId,
        s: &SeeAlsoChoice,
        status: &mut Option<String>,
    ) {
        let mut edit = None;
        ui.label(RichText::new("SEE ALSO lists").color(t.muted));
        if s.listed.is_empty() {
            ui.label(RichText::new("no page yet").size(t.small).color(t.faint));
        }
        for page in &s.listed {
            ui.horizontal(|ui| {
                ui.label(RichText::new(page).font(t.mono(t.text)).color(t.bright));
                if ui.button(format!("Remove {page}")).clicked() {
                    edit = Some((page.clone(), false));
                }
            });
        }
        if !s.proposed.is_empty() {
            ui.label(
                RichText::new(
                    "proposed: the functions it shares a structure, a family of names or a caller with",
                )
                .size(t.small)
                .color(t.dim),
            );
            ui.horizontal_wrapped(|ui| {
                for page in &s.proposed {
                    if ui.button(format!("Add {page}")).clicked() {
                        edit = Some((page.clone(), true));
                    }
                }
            });
        }
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.see_also)
                    .hint_text("name(section)")
                    .desired_width(200.0)
                    .id_salt("see-also-page"),
            );
            r.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "a page to add")
            });
            if ui.button("Add the page").clicked() && !self.see_also.trim().is_empty() {
                edit = Some((self.see_also.trim().to_string(), true));
            }
        });
        if let Some(why) = self.carry_refused.get("see_also") {
            refused(ui, why);
        }
        if let Some((page, listed)) = edit {
            let e = Edit::SeeAlso {
                function: function.clone(),
                page,
                listed,
            };
            self.send(atlas, "see_also", e, status);
            if !self.carry_refused.contains_key("see_also") {
                self.see_also.clear();
            }
        }
    }

    /// The ready step: a person's judgement, for the header, no source.
    fn ready(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        atlas: &mut dyn Atlas,
        function: &FunctionId,
        ready: bool,
        status: &mut Option<String>,
    ) {
        let mut on = ready;
        if ui
            .checkbox(&mut on, "ready: the entry says what it can")
            .changed()
        {
            let e = Edit::Ready {
                function: function.clone(),
                ready: on,
            };
            self.send(atlas, "ready", e, status);
        }
        ui.label(
            RichText::new("your judgement, saved with a save")
                .size(t.small)
                .color(t.dim),
        );
        if let Some(why) = self.carry_refused.get("ready") {
            refused(ui, why);
        }
    }

    /// The field being filled in: its text, its source form, and Set.
    fn edit(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        atlas: &mut dyn Atlas,
        _status: &mut Option<String>,
        line: Option<&LineAt>,
    ) {
        let Some(e) = &mut self.editing else { return };
        let mut close = false;
        let mut set = false;
        egui::Frame::new()
            .fill(t.raised)
            .corner_radius(t.radius)
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let ask = e
                    .form
                    .as_ref()
                    .and_then(|f| f.form())
                    .and_then(|f| f.text.clone());
                let labels: Vec<String> = match (&ask, e.of.pair()) {
                    (Some(a), true) => match &a.pair {
                        Some((x, y)) => vec![x.clone(), y.clone()],
                        None => vec!["error code".into(), "when it is returned".into()],
                    },
                    (Some(a), false) => vec![a.label.clone()],
                    (None, true) => vec!["error code".into(), "when it is returned".into()],
                    (None, false) => vec![e.of.part()],
                };
                if let Some(a) = &ask {
                    ui.label(RichText::new(&a.label).color(t.bright));
                }
                while e.text.len() < labels.len() {
                    e.text.push(String::new());
                }
                // ATL-55.3: a refusal of the text is the field's own, under it (the Field atom);
                // one of the source is the source form's.
                let field_refused = match &e.refusal {
                    Some(Refusal::Refused {
                        field: Some(fd),
                        why,
                    }) if fd != "source" => Some(format!(
                        "{} {}",
                        crate::words::plain(why),
                        crate::words::NOTHING_CHANGED
                    )),
                    _ => None,
                };
                if e.of != FieldOf::Arity {
                    for (k, label) in labels.iter().enumerate() {
                        let id = egui::Id::new(("fill-text", &e.at, k));
                        let refusal = field_refused
                            .as_deref()
                            .filter(|_| k == 0)
                            .map(|text| FieldRefusal { text, fixes: &[] });
                        let out = Field::new(id, label, &e.text[k])
                            .label_width(150.0)
                            .refusal(refusal)
                            .show(ui);
                        if let Some(FieldAction::Edited(text) | FieldAction::Submitted(text)) =
                            out.action
                        {
                            e.text[k] = text;
                            e.refusal = None;
                        }
                    }
                } else if let Some(why) = &field_refused {
                    crate::blocks::Refused::new(why).show(ui);
                }
                if let Some(form) = &mut e.form {
                    form.ui(ui, t, atlas, e.refusal.as_ref(), line);
                } else if let Some(r) = &e.refusal {
                    if !matches!(r, Refusal::Refused { field: Some(_), .. }) {
                        refused(ui, &crate::words::refusal(r));
                    }
                }
                ui.horizontal(|ui| {
                    let title = e
                        .form
                        .as_ref()
                        .and_then(|f| f.form())
                        .map(|f| f.title.clone())
                        .unwrap_or_else(|| e.of.part());
                    let label = match e.of {
                        FieldOf::Arity => format!(
                            "Set the argument count to {}",
                            e.text.first().cloned().unwrap_or_default()
                        ),
                        _ => format!("Set {}", crate::words::plain(&title)),
                    };
                    let b =
                        egui::Button::new(RichText::new(&label).color(t.bg).strong()).fill(t.green);
                    if ui.add(b).clicked() {
                        set = true;
                    }
                    if ui.button("Cancel").clicked() {
                        close = true;
                    }
                    if e.form
                        .as_ref()
                        .and_then(|f| f.form())
                        .is_some_and(|f| f.text.is_some())
                    {
                        ui.label(
                            RichText::new(
                                "text and source are one edit: nothing reaches the header without both",
                            )
                            .size(t.small)
                            .color(t.dim),
                        );
                    }
                });
            });
        if set {
            let edit = match &e.form {
                Some(form) => form
                    .source()
                    .map_err(|r| Refusal::Refused {
                        field: Some("source".into()),
                        why: r.message,
                    })
                    .and_then(|(source, also)| {
                        e.of.edit(&e.at.function, &e.text, Some(source), also)
                            .map_err(|why| Refusal::Refused {
                                field: Some("text".into()),
                                why,
                            })
                    }),
                None => {
                    e.of.edit(&e.at.function, &e.text, None, vec![])
                        .map_err(|why| Refusal::Refused {
                            field: Some("text".into()),
                            why,
                        })
                }
            };
            match edit {
                Err(r) => e.refusal = Some(r),
                Ok(edit) => match run(atlas, edit) {
                    Ok(_) => close = true,
                    Err(r) => e.refusal = Some(r),
                },
            }
        }
        if close {
            self.editing = None;
        }
    }

    fn carry(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        atlas: &mut dyn Atlas,
        c: &CarryView,
        fill: &FillIn,
        _status: &mut Option<String>,
    ) {
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("FreeBSD's page").color(t.bright));
            ui.label(
                RichText::new("a section pulled from it is marked FreeBSD's, under its licence")
                    .size(t.small)
                    .color(t.dim),
            );
        });
        ui.add(
            egui::Label::new(
                RichText::new(
                    c.matched
                        .as_deref()
                        .map(crate::words::plain)
                        .unwrap_or_else(|| "no page is matched".into()),
                )
                .size(t.small)
                .color(t.soft),
            )
            .wrap(),
        );
        if let Some(m) = &c.missing {
            ui.label(
                RichText::new(crate::words::plain(m))
                    .size(t.small)
                    .color(t.red),
            );
        }
        let mut edits = Vec::new();
        for s in c
            .sections
            .iter()
            .filter(|s| fill.carry.contains(&s.section))
        {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("pull {}", s.title)).color(t.bright));
                let (words, colour) = if s.carried {
                    ("pulled ✓", t.green)
                } else {
                    ("not pulled", t.muted)
                };
                ui.label(RichText::new(words).size(t.small).color(colour));
                let label = if s.carried {
                    format!("Drop {}", s.title)
                } else {
                    format!("Pull {}", s.title)
                };
                if ui.button(&label).clicked() {
                    edits.push((
                        s.title.clone(),
                        Edit::Carry {
                            function: c.function.clone(),
                            section: s.section,
                            carried: !s.carried,
                        },
                    ));
                }
            });
            for r in &s.refused {
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("× {}", crate::words::plain(r)))
                            .size(t.small)
                            .color(t.red),
                    )
                    .wrap(),
                );
            }
            if let Some(r) = self.carry_refused.get(&s.title) {
                refused(ui, r);
            }
            for (k, p) in s.paragraphs.iter().enumerate() {
                let key = format!("{}/{}", s.title, p.id);
                ui.horizontal_top(|ui| {
                    let mut ticked = p.ticked;
                    let label = if p.default {
                        format!("¶{} {} default", k + 1, s.title)
                    } else {
                        format!("¶{} {} names {}", k + 1, s.title, p.lacking.join(", "))
                    };
                    if ui.checkbox(&mut ticked, &label).changed() {
                        edits.push((
                            key.clone(),
                            Edit::Paragraph {
                                function: c.function.clone(),
                                section: s.section,
                                paragraph: p.id.clone(),
                                ticked,
                            },
                        ));
                    }
                });
                if let Some(r) = &p.refused {
                    ui.label(
                        RichText::new(format!("× {}", crate::words::plain(r)))
                            .size(t.small)
                            .color(t.red),
                    );
                }
                if let Some(r) = self.carry_refused.get(&key) {
                    refused(ui, r);
                }
                egui::Frame::new()
                    .fill(t.bg)
                    .inner_margin(egui::Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(
                            egui::Label::new(
                                RichText::new(p.rendered.join("\n"))
                                    .font(t.mono(t.small))
                                    .color(if p.ticked { t.soft } else { t.dim }),
                            )
                            .wrap(),
                        );
                    });
            }
            ui.label(
                RichText::new("as the Sony page will show it")
                    .size(t.tiny)
                    .color(t.dim),
            );
            egui::Frame::new()
                .stroke(egui::Stroke::new(1.0, t.line))
                .inner_margin(egui::Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(
                        egui::Label::new(
                            RichText::new(s.preview.join("\n"))
                                .font(t.mono(t.small))
                                .color(t.soft),
                        )
                        .wrap(),
                    );
                });
        }
        for (key, edit) in edits {
            match run(atlas, edit) {
                Ok(_) => {
                    self.carry_refused.remove(&key);
                }
                Err(r) => {
                    self.carry_refused.insert(key, crate::words::refusal(&r));
                }
            }
        }
    }
}

/// A refused edit's words beside the control that made it, saying nothing changed.
fn refused(ui: &mut Ui, why: &str) {
    crate::blocks::Refused::new(why)
        .note(crate::words::NOTHING_CHANGED)
        .show(ui);
}

/// One edit, made against the revision now.
fn run(atlas: &mut dyn Atlas, edit: Edit) -> Result<String, Refusal> {
    let against = atlas.revision();
    atlas.command(Command { against, edit }).map(|a| a.message)
}

/// What bears on a step, block by block: its title, what it is, and its lines, each line's
/// detail on hover.
pub fn evidence_blocks(ui: &mut Ui, t: &Theme, blocks: &[EvidenceBlock]) {
    if blocks.is_empty() {
        ui.label(RichText::new("nothing bears on this step").color(t.dim));
    }
    for b in blocks {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(crate::words::plain(&b.title))
                    .color(t.bright)
                    .strong(),
            );
            if !b.about.is_empty() {
                ui.label(
                    RichText::new(crate::words::plain(&b.about))
                        .size(t.small)
                        .color(t.dim),
                );
            }
        });
        for l in &b.lines {
            let r = ui
                .horizontal_wrapped(|ui| {
                    if !l.label.is_empty() {
                        ui.label(
                            RichText::new(crate::words::plain(&l.label))
                                .size(t.small)
                                .color(t.teal),
                        );
                    }
                    ui.add(
                        egui::Label::new(
                            RichText::new(crate::words::plain(&l.text))
                                .size(t.small)
                                .color(t.soft),
                        )
                        .wrap(),
                    );
                })
                .response;
            if !l.detail.is_empty() {
                r.on_hover_text(crate::words::precise(&l.detail));
            }
        }
        ui.add_space(4.0);
    }
    ui.label(
        RichText::new("Only what bears on this step: the rest opens with the step it bears on.")
            .size(t.tiny)
            .color(t.faint),
    );
}

/// The words of the line under the declaration that says what the header carries (ATL-54):
/// `= header: …` where it is the declaration above, `≠ header: …` where it is not, C's spelling
/// and C++'s where they differ.
pub fn in_header_text(h: &InHeader) -> String {
    let mark = if h.differs.is_some() { '≠' } else { '=' };
    match &h.cxx {
        Some(cxx) => format!("{mark} header: {} in C, {cxx} in C++", h.c),
        None => format!("{mark} header: {}", h.c),
    }
}

/// The declaration the header carries, under the one marked part by part (ATL-54): by the
/// generator's own code, marked and with why where it differs from the names entry's as written.
fn in_header(ui: &mut Ui, t: &Theme, h: &InHeader) {
    let colour = if h.differs.is_some() { t.amber } else { t.dim };
    ui.add(
        egui::Label::new(
            RichText::new(in_header_text(h))
                .font(t.mono(t.small))
                .color(colour),
        )
        .wrap(),
    )
    .on_hover_text("as atlas-cli generate writes it now");
    if let Some(why) = &h.differs {
        ui.add(
            egui::Label::new(
                RichText::new(crate::words::plain(why))
                    .size(t.small)
                    .color(t.amber),
            )
            .wrap(),
        );
    }
}
