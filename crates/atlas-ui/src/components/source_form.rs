//! SourceForm: the one source form (canvas SourceForm), used by every part that asks a source:
//! reuse a source already on the entry, or pick a kind and answer its questions; the other parts
//! it backs too; what it would cite, checked by the application, or the field refused beside it.
//! Its choices and its check are atlas-api's; nothing here computes a source.

use std::collections::{BTreeMap, BTreeSet};

use egui::{RichText, Ui};

use atlas_api::{
    Atlas, CheckAsk, Checked, FormFor, Level, Pick, PickRefused, Refusal, Revision, Source,
    SourceForm,
};

use super::pill::{chip, Tone};
use crate::theme::Theme;
use crate::LineAt;

/// The button that takes a reading's address from the code view's selection.
pub const TAKE_LINE: &str = "the line selected in the code view";

pub struct SourceFormState {
    pub of: FormFor,
    form: Option<(Revision, Result<SourceForm, Refusal>)>,
    /// The source reused, where one is.
    pub reuse: Option<usize>,
    /// The kind chosen, where no source is reused.
    pub kind: usize,
    /// The choice taken at each level, where not the one the level picks.
    pub picks: Vec<usize>,
    /// What is typed at a level, by the pick's field it sets.
    pub typed: BTreeMap<String, String>,
    /// The other parts it backs too.
    pub also: BTreeSet<String>,
    check: Option<(Revision, CheckAsk, Result<Checked, Refusal>)>,
    /// The kind chosen first, where the form offers it, instead of a source reused.
    prefer: Option<String>,
}

/// One level of the kind chosen, with the choice taken there.
struct Shown<'a> {
    level: &'a Level,
    depth: usize,
    choice: Option<usize>,
}

impl SourceFormState {
    pub fn new(of: FormFor) -> SourceFormState {
        SourceFormState {
            of,
            form: None,
            reuse: None,
            kind: 0,
            picks: Vec::new(),
            typed: BTreeMap::new(),
            also: BTreeSet::new(),
            check: None,
            prefer: None,
        }
    }

    /// The kind chosen when the form is first read (the kind of the source a line offered).
    pub fn prefer(&mut self, kind: &str) {
        self.prefer = Some(kind.to_string());
    }

    /// The form, read again when the revision changed; first read, the first source reused is
    /// chosen, as the form offers it.
    pub fn read(&mut self, atlas: &dyn Atlas) {
        let rev = atlas.revision();
        if matches!(&self.form, Some((r, a)) if *r == rev && !crate::cache::loading(a)) {
            return;
        }
        // A first read that answered Loading is not the first answer (ATL-19).
        let first = self
            .form
            .as_ref()
            .is_none_or(|(_, a)| crate::cache::loading(a));
        let (answer, at) = crate::cache::answered(rev, || atlas.source_form(rev, &self.of));
        if first {
            if let Ok(f) = &answer {
                self.reuse = (!f.reuse.is_empty()).then_some(0);
                let preferred = self
                    .prefer
                    .as_ref()
                    .and_then(|p| f.kinds.iter().position(|k| k.kind == *p));
                if let Some(k) = preferred {
                    self.reuse = None;
                    self.kind = k;
                }
            }
        }
        self.form = Some((at, answer));
    }

    /// Whether the form's answer is still Loading.
    pub fn loading(&self) -> bool {
        self.form
            .as_ref()
            .is_some_and(|(_, a)| crate::cache::loading(a))
    }

    pub fn form(&self) -> Option<&SourceForm> {
        match &self.form {
            Some((_, Ok(f))) => Some(f),
            _ => None,
        }
    }

    fn levels<'a>(&self, form: &'a SourceForm) -> Vec<Shown<'a>> {
        let mut out = Vec::new();
        let Some(kind) = form.kinds.get(self.kind) else {
            return out;
        };
        let mut level = kind.level.as_ref();
        let mut depth = 0;
        while let Some(l) = level {
            let i = self.picks.get(depth).copied().unwrap_or(l.picked);
            let choice = l.choices.get(i).map(|_| i);
            out.push(Shown {
                level: l,
                depth,
                choice,
            });
            level = choice.and_then(|i| l.choices[i].next.as_deref());
            depth += 1;
        }
        out
    }

    /// The pick as it stands: the source reused, or the kind's and each choice's fields, and what
    /// is typed.
    pub fn pick(&self) -> Option<Pick> {
        let form = self.form()?;
        if let Some(r) = self.reuse.and_then(|i| form.reuse.get(i)) {
            return Some(r.pick.clone());
        }
        let kind = form.kinds.get(self.kind)?;
        let mut pick = Pick::new();
        pick.insert("kind".into(), kind.kind.clone());
        for s in self.levels(form) {
            if let Some(c) = s.choice {
                pick.extend(s.level.choices[c].set.clone());
            }
            if let Some(t) = &s.level.typed {
                if let Some(v) = self.typed.get(&t.key).filter(|v| !v.is_empty()) {
                    pick.insert(t.key.clone(), v.clone());
                }
            }
        }
        Some(pick)
    }

    /// The kind of the pick.
    fn pick_kind(&self) -> Option<String> {
        self.pick()?.get("kind").cloned()
    }

    /// The other parts it backs, those the pick's kind may back.
    pub fn also(&self) -> Vec<String> {
        let (Some(form), Some(kind)) = (self.form(), self.pick_kind()) else {
            return Vec::new();
        };
        form.backs
            .iter()
            .filter(|b| b.kinds.contains(&kind) && self.also.contains(&b.id))
            .map(|b| b.id.clone())
            .collect()
    }

    pub fn ask(&self) -> Option<CheckAsk> {
        Some(CheckAsk {
            of: self.of.clone(),
            pick: self.pick()?,
            also: self.also(),
        })
    }

    /// The check of the pick as it stands, asked again when the pick or the revision changed.
    pub fn checked(&mut self, atlas: &dyn Atlas) -> Option<&Result<Checked, Refusal>> {
        let ask = self.ask()?;
        let rev = atlas.revision();
        let fresh = matches!(&self.check, Some((r, a, c)) if *r == rev && *a == ask && !crate::cache::loading(c));
        if !fresh {
            let (answer, at) = crate::cache::answered(rev, || atlas.check_source(rev, &ask));
            self.check = Some((at, ask, answer));
        }
        self.check.as_ref().map(|(_, _, c)| c)
    }

    /// The source the pick writes and the parts it backs too, or the field it lacks.
    pub fn source(&self) -> Result<(Source, Vec<String>), PickRefused> {
        let pick = self.pick().ok_or_else(|| PickRefused {
            field: "kind".into(),
            message: "no source is picked".into(),
        })?;
        Ok((Source::from_pick(&pick)?, self.also()))
    }

    /// The address a reading takes from the line selected in the code view (ATL-2.9): the
    /// reading chosen, its image the one the form offers first, the line's address typed. Why
    /// not, where the line has no address or none is selected.
    pub fn take_line(&mut self, line: Option<&LineAt>) -> Result<(), String> {
        let address = match line {
            None => return Err("no line is selected in the code view".into()),
            Some(LineAt { address: None, .. }) => {
                return Err(
                    "this line of the C prints no instruction: select one that does, or its line in the listing".into(),
                )
            }
            Some(LineAt {
                address: Some(a), ..
            }) => *a,
        };
        let Some(k) = self
            .form()
            .and_then(|f| f.kinds.iter().position(|k| k.kind == "reading"))
        else {
            return Err("the form offers no reading".into());
        };
        self.reuse = None;
        self.kind = k;
        self.picks.clear();
        self.typed.clear();
        self.typed.insert("at".into(), format!("{address:#x}"));
        Ok(())
    }

    /// The form drawn; `refusal` is a command's, put beside the field it is about; `line` the
    /// line selected in the code view, which a reading's address may be taken from.
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        atlas: &dyn Atlas,
        refusal: Option<&Refusal>,
        line: Option<&LineAt>,
    ) {
        self.read(atlas);
        let form = match &self.form {
            Some((_, Ok(f))) => f.clone(),
            Some((_, Err(r))) => {
                ui.label(RichText::new(crate::words::refusal(r)).color(t.red));
                return;
            }
            None => return,
        };
        let checked = self.checked(atlas).cloned();
        let check_refused = match &checked {
            Some(Ok(c)) => c.refused.clone(),
            _ => None,
        };
        // A refusal beside the field it is about: the last command's, else the check's.
        let command_refused = refusal.map(|r| match r {
            Refusal::Refused { field, why } => (field.clone().unwrap_or_default(), why.clone()),
            other => (String::new(), crate::words::refusal(other)),
        });
        let beside = |ui: &mut Ui, fields: &[&str]| {
            let check = check_refused
                .as_ref()
                .filter(|r| fields.contains(&r.field.as_str()))
                .map(|r| r.message.clone());
            if let Some(why) = check {
                ui.label(
                    RichText::new(format!("× {}", crate::words::plain(&why)))
                        .size(t.small)
                        .color(t.red),
                );
            }
        };
        egui::Frame::new()
            .stroke(egui::Stroke::new(1.0, t.line))
            .corner_radius(t.radius)
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("How do you know?").color(t.bright).strong());
                    ui.label(RichText::new("required").size(t.small).color(t.amber));
                });
                ui.label(
                    RichText::new(crate::words::plain(&form.title))
                        .size(t.small)
                        .color(t.soft),
                );
                if !form.reuse.is_empty() {
                    let already = match &self.of {
                        FormFor::Part { .. } => "reuse a source already on this function",
                        _ => "reuse a source already given",
                    };
                    ui.label(RichText::new(already).size(t.small).color(t.dim));
                    ui.horizontal_wrapped(|ui| {
                        for (i, r) in form.reuse.iter().enumerate() {
                            let on = self.reuse == Some(i);
                            let text = crate::words::plain(&format!(
                                "{} ({})",
                                r.cited.label,
                                r.backs.join(", ")
                            ));
                            let b = ui
                                .selectable_label(on, RichText::new(text).size(t.small))
                                .on_hover_text(crate::words::plain(&r.cited.text));
                            if b.clicked() {
                                self.reuse = if on { None } else { Some(i) };
                            }
                        }
                    });
                }
                ui.label(
                    RichText::new(match (form.reuse.is_empty(), form.kinds.is_empty()) {
                        (_, true) => "no other kind of source is offered for this",
                        (true, false) => "what did you read it from?",
                        (false, false) => "or a new one: what did you read it from?",
                    })
                    .size(t.small)
                    .color(t.dim),
                );
                ui.horizontal_wrapped(|ui| {
                    for (i, k) in form.kinds.iter().enumerate() {
                        let on = self.reuse.is_none() && self.kind == i;
                        let b = ui
                            .selectable_label(
                                on,
                                RichText::new(crate::words::plain(&k.label)).color(t.bright),
                            )
                            .on_hover_text(crate::words::plain(&k.says));
                        if b.clicked() {
                            self.reuse = None;
                            self.kind = i;
                            self.picks.clear();
                            self.typed.clear();
                        }
                    }
                });
                if let Some(k) = form.kinds.get(self.kind).filter(|_| self.reuse.is_none()) {
                    ui.label(
                        RichText::new(crate::words::plain(&k.says))
                            .size(t.small)
                            .color(t.dim),
                    );
                }
                beside(ui, &["kind"]);
                if self.reuse.is_none() {
                    self.draw_levels(ui, t, &form, &beside, line);
                }
                if let Some(Ok(Checked { quote: Some(q), .. })) = &checked {
                    quote(ui, t, q);
                }
                self.draw_backs(ui, t, &form);
                beside(ui, &["also"]);
                match &checked {
                    Some(Ok(c)) => match (&c.refused, &c.cited) {
                        (Some(r), _) => {
                            ui.label(
                                RichText::new(format!("× {}", crate::words::plain(&r.message)))
                                    .size(t.small)
                                    .color(t.red),
                            );
                        }
                        (None, Some(cited)) => {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "✓ cites {}",
                                        crate::words::plain(&cited.label)
                                    ))
                                    .size(t.small)
                                    .color(t.green),
                                );
                                ui.label(
                                    RichText::new(crate::words::plain(&cited.text))
                                        .size(t.small)
                                        .color(t.soft),
                                );
                            });
                            if let Some(line) = &c.line {
                                ui.label(
                                    RichText::new(format!("the line it writes: {line}"))
                                        .size(t.tiny)
                                        .color(t.dim),
                                );
                            }
                        }
                        (None, None) => {}
                    },
                    // Nothing recorded checks this pick: said, not refused.
                    Some(Err(Refusal::NotFound { why })) => {
                        ui.label(
                            RichText::new(format!("not checked: {}", crate::words::plain(why)))
                                .size(t.small)
                                .color(t.dim),
                        );
                    }
                    Some(Err(r)) => {
                        ui.label(
                            RichText::new(crate::words::refusal(r))
                                .size(t.small)
                                .color(t.red),
                        );
                    }
                    None => {}
                }
                if let Some((field, why)) = &command_refused {
                    // A source's field refused by the command sits here, under what it cites.
                    if field == "source" || field.is_empty() {
                        crate::blocks::Refused::new(&crate::words::plain(why))
                            .precise(&crate::words::precise(why))
                            .note(crate::words::NOTHING_CHANGED)
                            .show(ui);
                    }
                }
            });
    }

    fn draw_levels(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        form: &SourceForm,
        beside: &dyn Fn(&mut Ui, &[&str]),
        line: Option<&LineAt>,
    ) {
        let reading = form
            .kinds
            .get(self.kind)
            .is_some_and(|k| k.kind == "reading");
        let mut take = false;
        let shown: Vec<(Level, usize, Option<usize>)> = self
            .levels(form)
            .into_iter()
            .map(|s| (s.level.clone(), s.depth, s.choice))
            .collect();
        for (level, depth, choice) in shown {
            ui.horizontal_top(|ui| {
                ui.add_sized(
                    [70.0, 18.0],
                    egui::Label::new(
                        RichText::new(crate::words::plain(&level.label))
                            .size(t.small)
                            .color(t.muted),
                    ),
                );
                ui.vertical(|ui| {
                    if let Some(none) = &level.none {
                        ui.add(
                            egui::Label::new(
                                RichText::new(crate::words::plain(none))
                                    .size(t.small)
                                    .color(t.dim),
                            )
                            .wrap(),
                        );
                    }
                    let typed_now = level
                        .typed
                        .as_ref()
                        .and_then(|ty| self.typed.get(&ty.key))
                        .is_some_and(|v| !v.is_empty());
                    ui.horizontal_wrapped(|ui| {
                        for (j, c) in level.choices.iter().enumerate() {
                            let on = choice == Some(j) && !typed_now;
                            let mut b = ui.selectable_label(on, RichText::new(&c.label));
                            if let Some(d) = &c.detail {
                                b = b.on_hover_text(crate::words::plain(d));
                            }
                            if b.clicked() {
                                self.picks.truncate(depth);
                                while self.picks.len() < depth {
                                    self.picks.push(0);
                                }
                                self.picks.push(j);
                                if let Some(ty) = &level.typed {
                                    self.typed.remove(&ty.key);
                                }
                            }
                        }
                    });
                    if let Some(ty) = &level.typed {
                        let fallback = choice
                            .and_then(|c| level.choices[c].set.get(&ty.key).cloned())
                            .unwrap_or_default();
                        let value = self.typed.entry(ty.key.clone()).or_default();
                        let mut text = if value.is_empty() {
                            fallback.clone()
                        } else {
                            value.clone()
                        };
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&ty.label).size(t.small).color(t.dim));
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut text)
                                    .desired_width(140.0)
                                    .id_salt(("source-typed", depth, &ty.key)),
                            );
                            let label = ty.label.clone();
                            r.widget_info(|| {
                                egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, &label)
                            });
                            if r.changed() {
                                *value = if text == fallback {
                                    String::new()
                                } else {
                                    text
                                };
                            }
                        });
                        if reading && ty.key == "at" {
                            let why = match line {
                                None => Some("no line is selected in the code view"),
                                Some(LineAt { address: None, .. }) => Some(
                                    "this line of the C prints no instruction: select one that does, or its line in the listing",
                                ),
                                Some(_) => None,
                            };
                            ui.horizontal_wrapped(|ui| {
                                let b = ui.add_enabled(why.is_none(), egui::Button::new(TAKE_LINE));
                                if b.clicked() {
                                    take = true;
                                }
                                if let Some(why) = why {
                                    ui.label(RichText::new(why).size(t.small).color(t.dim));
                                }
                            });
                        }
                    }
                    if let Some(d) = choice
                        .and_then(|c| level.choices[c].detail.as_ref())
                        .filter(|_| !typed_now)
                        .filter(|_| choice.is_some_and(|c| level.choices[c].next.is_none()))
                    {
                        quote(ui, t, d);
                    }
                    let mut keys: Vec<String> = level
                        .choices
                        .iter()
                        .flat_map(|c| c.set.keys().cloned())
                        .collect();
                    if let Some(ty) = &level.typed {
                        keys.push(ty.key.clone());
                    }
                    let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
                    beside(ui, &keys);
                });
            });
        }
        if take {
            let _ = self.take_line(line);
        }
    }

    fn draw_backs(&mut self, ui: &mut Ui, t: &Theme, form: &SourceForm) {
        let kind = self.pick_kind().unwrap_or_default();
        let backs: Vec<_> = form
            .backs
            .iter()
            .filter(|b| b.kinds.contains(&kind))
            .cloned()
            .collect();
        ui.label(RichText::new("it also backs").size(t.small).color(t.dim));
        ui.horizontal_wrapped(|ui| {
            let part = self.of.part_words();
            let mut itself = true;
            ui.add_enabled(false, egui::Checkbox::new(&mut itself, part));
            for b in backs {
                let mut on = self.also.contains(&b.id);
                if ui.checkbox(&mut on, &b.label).changed() {
                    if on {
                        self.also.insert(b.id.clone());
                    } else {
                        self.also.remove(&b.id);
                    }
                }
            }
        });
    }
}

/// A line the pick cites, quoted as the source has it.
fn quote(ui: &mut Ui, t: &Theme, text: &str) {
    egui::Frame::new()
        .fill(t.bg)
        .corner_radius(t.radius_small)
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(
                egui::Label::new(RichText::new(text).font(t.mono(t.small)).color(t.soft)).wrap(),
            );
        });
}

/// A source that backs a field, as its chip: its label, its whole text on hover.
pub fn source_chip(ui: &mut Ui, t: &Theme, cited: &atlas_api::Cited) -> egui::Response {
    chip(ui, t, &cited.label, Tone::Green, Some(&cited.text))
}

/// The source an edit is written with (canvas LineMenu): the line the subject offers first, as
/// one line, and "change" opening the one source form for the subject in its place. Where no
/// line is offered the form is open from the start.
pub struct SourceChoice {
    pub of: FormFor,
    pub offered: Option<atlas_api::SourceLine>,
    pub form: Option<SourceFormState>,
}

impl SourceChoice {
    pub fn new(of: FormFor, offered: Option<atlas_api::SourceLine>) -> SourceChoice {
        let form = offered.is_none().then(|| SourceFormState::new(of.clone()));
        SourceChoice { of, offered, form }
    }

    /// The same choice for another subject: kept where it is the same, else started again.
    pub fn about(&mut self, of: FormFor, offered: Option<atlas_api::SourceLine>) {
        if self.of != of || self.offered != offered {
            *self = SourceChoice::new(of, offered);
        }
    }

    /// Whether the form is open and its answer still Loading: the source is not known yet.
    pub fn loading(&self) -> bool {
        self.form.as_ref().is_some_and(SourceFormState::loading)
    }

    /// The source the edit writes and the parts it backs too: the form's pick where it is open,
    /// else the line; a pick lacking a field refused on the command's `source`.
    pub fn source(&self) -> Result<(Source, Vec<String>), Refusal> {
        match (&self.form, &self.offered) {
            (Some(f), _) => f.source().map_err(|r| Refusal::Refused {
                field: Some("source".into()),
                why: r.message,
            }),
            (None, Some(l)) => Ok((l.pick.clone(), Vec::new())),
            (None, None) => Err(Refusal::Refused {
                field: Some("source".into()),
                why: "no source is picked".into(),
            }),
        }
    }

    /// The source form opened under the line, or closed back to it ("change", "keep this line").
    pub fn toggle(&mut self) {
        match (&self.form, &self.offered) {
            (Some(_), Some(_)) => self.form = None,
            (None, Some(offered)) => {
                let mut f = SourceFormState::new(self.of.clone());
                f.prefer(source_kind(&offered.pick));
                self.form = Some(f);
            }
            (_, None) => {
                self.form
                    .get_or_insert_with(|| SourceFormState::new(self.of.clone()));
            }
        }
    }

    pub fn ui(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        atlas: &dyn Atlas,
        refusal: Option<&Refusal>,
        line: Option<&LineAt>,
    ) {
        if let Some(offered) = self.offered.clone() {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("source").color(t.muted));
                ui.label(RichText::new(crate::words::plain(&offered.label)).color(t.soft));
                let open = self.form.is_some();
                let link = if open { "keep this line" } else { "change" };
                let r = ui.link(link);
                let label = format!("{link}: the source");
                r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
                if r.clicked() {
                    self.form = if open {
                        None
                    } else {
                        let mut f = SourceFormState::new(self.of.clone());
                        f.prefer(source_kind(&offered.pick));
                        Some(f)
                    };
                }
            });
        }
        if let Some(f) = &mut self.form {
            f.ui(ui, t, atlas, refusal, line);
        }
    }
}

/// The source line of an edit panel (ATL-55.7): who says so, what it says, and whether the form
/// is open under it; no kind where none is offered and one is required.
pub fn source_words(c: &SourceChoice) -> (Option<crate::theme::SourceKind>, String, bool) {
    match &c.offered {
        Some(o) => {
            let kind = source_kind_of(&o.pick);
            let label = crate::words::plain(&o.label);
            let text = match o.pick {
                Source::Reading { .. } if !label.starts_with("code") => {
                    format!("code you read, {label}")
                }
                _ => label,
            };
            (Some(kind), text, c.form.is_some())
        }
        None => (None, String::new(), true),
    }
}

/// Who says so, of a source: a reading is the person's own, FreeBSD's is FreeBSD's, the rest is
/// measured (docs/ui/redesign.md 2, rule 8).
pub fn source_kind_of(s: &Source) -> crate::theme::SourceKind {
    use crate::theme::SourceKind;
    match s {
        Source::Reading { .. } => SourceKind::You,
        Source::Freebsd { .. } => SourceKind::Freebsd,
        _ => SourceKind::Measured,
    }
}

/// A source's kind as a form names it.
pub fn source_kind(s: &Source) -> &'static str {
    match s {
        Source::Reading { .. } => "reading",
        Source::Freebsd { .. } => "freebsd",
        Source::ConsoleRun { .. } => "console-run",
        Source::SonyString { .. } => "sony-string",
        Source::CallSite { .. } => "call-site",
        Source::ArgumentFlow { .. } => "argument-flow",
        Source::Measurement { .. } => "measurement",
    }
}
