//! The one source of every edit that asks one (ATL-55.14): the line a subject offers, or the pick
//! the person made in the source panel (board `Source`), drawn by [`crate::blocks::source_panel`]
//! in the floating panel. One path for every caller: the step cards (Functions,
//! Structures, Constants), the code's edit panels (Local, Global, Split, a function's name), the
//! families, a range of the module's state, a FreeBSD page pointed at, and a line cited from the
//! code. The choices and the check are atlas-api's; nothing here computes a source.

use std::collections::{BTreeMap, BTreeSet};

use egui::Ui;

use atlas_api::{
    Atlas, CheckAsk, Checked, CorpusImage, FormFor, Level, Origin, Pick, PickRefused, Refusal,
    Revision, Source, SourceForm, SourceLine,
};

use crate::blocks::source_panel::{
    BackBox, Record, SourceAction, SourceField, SourceLevel, SourceOption, SourcePanel,
    SourceRowItem,
};
use crate::theme::SourceKind;
use crate::words::Opened;
use crate::LineAt;

/// What a pick is made of: the source already given that is reused, or a kind of source and the
/// answers to its questions; the other parts it backs; the check of it, as atlas-api answers.
#[derive(Clone)]
pub struct SourceFormState {
    pub of: FormFor,
    form: Option<(Revision, Result<SourceForm, Refusal>)>,
    /// The source reused, where one is.
    pub reuse: Option<usize>,
    /// The kind chosen, where no source is reused.
    pub kind: Option<usize>,
    /// The choice taken at each level, where not the one the level picks.
    pub picks: Vec<usize>,
    /// What is typed at a level, by the pick's field it sets.
    pub typed: BTreeMap<String, String>,
    /// The other parts it backs too.
    pub also: BTreeSet<String>,
    check: Option<(Revision, CheckAsk, Result<Checked, Refusal>)>,
    /// The kind chosen first, where the form offers it, instead of a source reused.
    prefer: Option<String>,
    /// The pick chosen first, where the form can make it (the line a subject offers).
    preset: Option<Pick>,
    /// ATL-84: the image the reading's line was taken from, where the form offers it not: a
    /// caller corpus's (a title's or Sony's application), or another library's (one nothing
    /// measures, read only): the reading names it, never the image the form offers first.
    pub cited: Option<CitedImage>,
}

/// The image a line cited is read in, as a reading writes it: its corpus where it lies in one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CitedImage {
    pub corpus: Option<String>,
    pub image: String,
}

impl CitedImage {
    /// The image `line` is read in: a caller corpus's, as its library's id names it, else the
    /// image the code shown says it is read from.
    pub fn of(line: &LineAt) -> Option<CitedImage> {
        match CorpusImage::of(&line.function.library) {
            Some(c) => Some(CitedImage {
                corpus: Some(c.corpus),
                image: c.image,
            }),
            None => line.image.clone().map(|image| CitedImage {
                corpus: None,
                image,
            }),
        }
    }
}

/// The choice of a reading's first level that is `image`, where the form offers it (in no
/// corpus): a line of the form's own image is picked as the form offers it.
fn offered(form: &SourceForm, kind: usize, image: &CitedImage) -> Option<usize> {
    if image.corpus.is_some() {
        return None;
    }
    let level = form.kinds.get(kind)?.level.as_ref()?;
    level
        .choices
        .iter()
        .position(|c| c.set.get("image") == Some(&image.image) && !c.set.contains_key("corpus"))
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
            kind: None,
            picks: Vec::new(),
            typed: BTreeMap::new(),
            also: BTreeSet::new(),
            check: None,
            prefer: None,
            preset: None,
            cited: None,
        }
    }

    /// The kind chosen when the form is first read (the kind of the source a line offered).
    pub fn prefer(&mut self, kind: &str) {
        self.prefer = Some(kind.to_string());
        if let Some(k) = self
            .form()
            .and_then(|f| f.kinds.iter().position(|x| x.kind == kind))
        {
            self.reuse = None;
            self.kind = Some(k);
        }
    }

    /// The pick chosen when the form is first read, as far as the form can make it.
    pub fn preset(&mut self, pick: Pick) {
        self.preset = Some(pick);
    }

    /// The form, read again when the revision changed; first read, the first source reused is
    /// chosen, as the form offers it, or the kind preferred, or the pick preset.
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
                let complete = |k| {
                    let mut candidate = self.clone();
                    candidate.reuse = None;
                    candidate.kind = Some(k);
                    candidate.form = Some((at, Ok(f.clone())));
                    candidate.source().is_ok()
                };
                let preferred = self
                    .prefer
                    .as_ref()
                    .and_then(|p| f.kinds.iter().position(|k| k.kind == *p))
                    .filter(|&k| complete(k));
                if self.reuse.is_none() && preferred.is_none() && self.preset.is_none() {
                    self.kind = (0..f.kinds.len()).find(|&k| {
                        matches!(f.kinds[k].kind.as_str(), "freebsd" | "measurement") && complete(k)
                    });
                }
                if let Some(k) = preferred {
                    self.reuse = None;
                    self.kind = Some(k);
                }
                if let Some(p) = self.preset.clone() {
                    self.apply(f, &p);
                }
            }
        }
        self.form = Some((at, answer));
    }

    /// The form's choices set to make `pick`: the source reused that is it, else its kind and,
    /// level by level, the choice it agrees with and what it types. Whether the form has its kind.
    fn apply(&mut self, form: &SourceForm, pick: &Pick) -> bool {
        if let Some(i) = form.reuse.iter().position(|r| r.pick == *pick) {
            self.reuse = Some(i);
            return true;
        }
        let Some(k) = pick
            .get("kind")
            .and_then(|kind| form.kinds.iter().position(|x| x.kind == *kind))
        else {
            return false;
        };
        self.reuse = None;
        self.kind = Some(k);
        self.picks.clear();
        self.typed.clear();
        // ATL-84: a reading in a caller corpus, or of an image the form offers not, keeps its
        // corpus and its image.
        self.cited = match (form.kinds[k].kind.as_str(), pick.get("image")) {
            ("reading", Some(image)) => Some(CitedImage {
                corpus: pick.get("corpus").cloned(),
                image: image.clone(),
            })
            .filter(|c| offered(form, k, c).is_none()),
            _ => None,
        };
        let mut level = form.kinds[k].level.as_ref();
        while let Some(l) = level {
            let agrees = |c: &atlas_api::LevelChoice| {
                c.set
                    .iter()
                    .filter(|(key, v)| pick.get(*key) == Some(*v))
                    .count()
            };
            let j = (0..l.choices.len())
                .max_by_key(|&j| (agrees(&l.choices[j]), usize::from(j == l.picked)))
                .unwrap_or(l.picked);
            self.picks.push(j);
            if let Some(t) = &l.typed {
                let given = l.choices.get(j).and_then(|c| c.set.get(&t.key));
                if let Some(v) = pick.get(&t.key).filter(|v| Some(*v) != given) {
                    self.typed.insert(t.key.clone(), v.clone());
                }
            }
            level = l.choices.get(j).and_then(|c| c.next.as_deref());
        }
        true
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
        let Some(kind) = self.kind.and_then(|k| form.kinds.get(k)) else {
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
        let kind = form.kinds.get(self.kind?)?;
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
        // ATL-84: a line read in a caller corpus, or in a library the form offers no image of,
        // is cited in the image it is read in, never in the image the form offers first.
        if let Some(c) = self.cited.as_ref().filter(|_| kind.kind == "reading") {
            pick.remove("corpus");
            if let Some(corpus) = &c.corpus {
                pick.insert("corpus".into(), corpus.clone());
            }
            pick.insert("image".into(), c.image.clone());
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
            message: "Add a source first".into(),
        })?;
        let source = Source::from_pick(&pick).map_err(|r| {
            let label = self
                .form()
                .and_then(|f| self.kind.and_then(|k| f.kinds.get(k)))
                .map(|k| k.label.as_str())
                .unwrap_or("Source");
            let label = if pick.get("kind").is_some_and(|k| k == "freebsd") {
                format!(
                    "FreeBSD's {}",
                    pick.get("file").map(String::as_str).unwrap_or(label)
                )
            } else {
                label.to_string()
            };
            if pick.contains_key(&r.field) {
                return PickRefused {
                    field: r.field,
                    message: format!("{label}: {}", r.message),
                };
            }
            let action = self
                .levels(self.form().expect("a pick has a form"))
                .iter()
                .filter_map(|s| s.level.typed.as_ref())
                .find(|t| t.key == r.field)
                .map(|t| format!("type {}", t.label.to_lowercase()))
                .unwrap_or_else(|| format!("choose {}", r.field));
            PickRefused {
                field: r.field,
                message: format!("{label}: {action}"),
            }
        })?;
        Ok((source, self.also()))
    }

    /// The address a reading takes from the line selected in the code view (ATL-2.9): the
    /// reading chosen, the line's address typed, its image the one it is read in
    /// ([`CitedImage::of`]): the form's own where it offers it, else that image, a caller
    /// corpus's (ATL-84) or another library's; the form's first where the code names none. Why
    /// not, where the line has no address, none is selected, or the form takes no reading.
    pub fn take_line(&mut self, line: Option<&LineAt>) -> Result<(), String> {
        let (address, line) = match line {
            None => return Err("no line is selected in the code view".into()),
            Some(LineAt { address: None, .. }) => {
                return Err(crate::words::NO_INSTRUCTION.into());
            }
            Some(
                l @ LineAt {
                    address: Some(a), ..
                },
            ) => (*a, l),
        };
        let cited = CitedImage::of(line);
        let Some(k) = self
            .form()
            .and_then(|f| f.kinds.iter().position(|k| k.kind == "reading"))
        else {
            return Err(match CorpusImage::of(&line.function.library) {
                Some(c) => crate::words::no_corpus_reading(&c),
                None => "the form offers no reading".into(),
            });
        };
        let own = match (self.form(), &cited) {
            (Some(f), Some(c)) => offered(f, k, c),
            _ => None,
        };
        self.reuse = None;
        self.kind = Some(k);
        self.picks.clear();
        self.typed.clear();
        self.typed.insert("at".into(), format!("{address:#x}"));
        match own {
            Some(j) => {
                self.picks.push(j);
                self.cited = None;
            }
            None => self.cited = cited,
        }
        Ok(())
    }

    /// The source chosen in words and who says so, where one is picked.
    pub fn said(&self) -> Option<(SourceKind, String)> {
        let pick = self.pick()?;
        let kind = pick
            .get("kind")
            .map_or(SourceKind::Measured, |k| kind_of(k));
        Some((kind, crate::words::pick_words(&pick)))
    }

    /// The part the form is about, in words: `to's name`, `the doc`, `name`.
    fn part_words(&self, form: &SourceForm) -> String {
        match &self.of {
            FormFor::Part { .. } => form
                .title
                .rsplit_once(" of ")
                .map_or(form.title.clone(), |(p, _)| p.to_string()),
            other => other.part_words(),
        }
    }
}

/// Who says so, by a pick's kind: a reading is the person's own, FreeBSD's is FreeBSD's, the rest
/// is measured (docs/ui/redesign.md 2, rule 8).
pub fn kind_of(kind: &str) -> SourceKind {
    match Origin::of_kind(kind) {
        Origin::Person => SourceKind::You,
        Origin::Model => SourceKind::Model,
        Origin::Freebsd => SourceKind::Freebsd,
        Origin::Measured => SourceKind::Measured,
    }
}

/// The source panel open: what is picked in it, until Use this source keeps it or Cancel drops
/// it; how it was opened; whether the names/ line is shown; the address taken from the code.
#[derive(Clone)]
struct Draft {
    state: SourceFormState,
    opened: Opened,
    line_shown: bool,
    taken: Option<u64>,
}

/// What the panel did this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelShown {
    /// Not open: the caller draws its own.
    Closed,
    /// Drawn, in the caller's place.
    Open,
    /// The pick kept: the caller's own comes back.
    Used,
    Cancelled,
}

impl PanelShown {
    /// Whether the panel took the caller's place this frame.
    pub fn drawn(self) -> bool {
        self != PanelShown::Closed
    }
}

/// What the panel asks about: the subject (`argument 2`), where the caller words it better than
/// the form's title, and the value said for it (`const char *to`).
#[derive(Clone, Debug, Default)]
pub struct Ask {
    pub subject: Option<String>,
    pub said: Option<String>,
}

/// The source an edit is written with: the line the subject offers first, or the pick the
/// person kept from the source panel; and the panel, while it is open. Where no line is offered
/// the pick is the form's own first (the source reused), until the person picks another.
pub struct SourceChoice {
    pub of: FormFor,
    pub offered: Option<SourceLine>,
    /// The pick that writes the source, where the person kept one or no line is offered.
    pub form: Option<SourceFormState>,
    panel: Option<Box<Draft>>,
    /// Enter, taken for the panel before a card drawn earlier in the frame saw it.
    enter: bool,
}

impl SourceChoice {
    pub fn new(of: FormFor, offered: Option<SourceLine>) -> SourceChoice {
        let form = offered.is_none().then(|| SourceFormState::new(of.clone()));
        SourceChoice {
            of,
            offered,
            form,
            panel: None,
            enter: false,
        }
    }

    /// The same choice for another subject: kept where it is the same, else started again.
    pub fn about(&mut self, of: FormFor, offered: Option<SourceLine>) {
        if self.of != of || self.offered != offered {
            *self = SourceChoice::new(of, offered);
        }
    }

    /// Whether the pick's form is still Loading: the source is not known yet.
    pub fn loading(&self) -> bool {
        self.form.as_ref().is_some_and(SourceFormState::loading)
    }

    /// The pick's form read, where there is one.
    pub fn read(&mut self, atlas: &dyn Atlas) {
        if let Some(f) = &mut self.form {
            f.read(atlas);
        }
        if let Some(d) = &mut self.panel {
            d.state.read(atlas);
        }
    }

    /// The source the edit writes and the parts it backs too: the pick where there is one, else
    /// the line; a pick lacking a field refused on the command's `source`.
    pub fn source(&self) -> Result<(Source, Vec<String>), Refusal> {
        // A pick still open in the panel is not the edit's until it is kept.
        if self.panel.is_some() {
            return Err(Refusal::Refused {
                field: Some("source".into()),
                why: crate::words::PANEL_OPEN.into(),
            });
        }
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

    pub fn is_open(&self) -> bool {
        self.panel.is_some()
    }

    /// The panel closed as Cancel closes it, the pick kept as it was.
    pub fn close(&mut self) {
        self.panel = None;
    }

    /// The pick in the open panel, not kept yet.
    pub fn panel_pick(&self) -> Option<Pick> {
        self.panel.as_ref().and_then(|d| d.state.pick())
    }

    /// The panel opened on what is picked now: the pick kept, else the line offered.
    pub fn open(&mut self, opened: Opened) {
        let state = match (&self.form, &self.offered) {
            (Some(f), _) => f.clone(),
            (None, Some(o)) => {
                let mut f = SourceFormState::new(self.of.clone());
                f.prefer(source_kind(&o.pick));
                f.preset(o.pick.pick());
                f
            }
            (None, None) => SourceFormState::new(self.of.clone()),
        };
        self.panel = Some(Box::new(Draft {
            state,
            opened,
            line_shown: false,
            taken: None,
        }));
    }

    /// "change": the panel opened, or closed as Cancel closes it.
    pub fn toggle(&mut self) {
        if self.panel.is_some() {
            self.panel = None;
        } else {
            let how = if self.offered.is_none() && self.form.is_none() {
                Opened::Required
            } else {
                Opened::Change
            };
            self.open(how);
        }
    }

    /// The panel opened on a line cited from the code, its address taken as code read; why not.
    pub fn cite(&mut self, atlas: &dyn Atlas, line: &LineAt) -> Result<bool, String> {
        if self.panel.is_none() {
            self.open(Opened::Cite);
        }
        let d = self.panel.as_mut().expect("opened above");
        d.opened = Opened::Cite;
        d.state.prefer("reading");
        d.state.read(atlas);
        if d.state.loading() {
            return Ok(false);
        }
        d.state.take_line(Some(line))?;
        d.taken = line.address;
        Ok(true)
    }

    /// Enter taken for the panel while it is open, before a card drawn earlier in the frame
    /// (Functions', Structures', Constants') takes it as its own button.
    pub fn take_enter(&mut self, ctx: &egui::Context) {
        if self.panel.is_none() || ctx.memory(|m| m.focused().is_some()) {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
            self.enter = true;
        }
    }

    /// The source panel (board `Source`) in the caller's place, while it is open: Use this source
    /// keeps the pick, Cancel drops it. `refusal` is the last command's, said in it.
    pub fn panel_ui(
        &mut self,
        ui: &mut Ui,
        atlas: &dyn Atlas,
        ask: &Ask,
        refusal: Option<&Refusal>,
        line: Option<&LineAt>,
    ) -> PanelShown {
        // The pick kept is read whether or not the panel is open: the source line says it.
        if let Some(f) = &mut self.form {
            f.read(atlas);
        }
        let Some(mut draft) = self.panel.take() else {
            return PanelShown::Closed;
        };
        let enter = std::mem::take(&mut self.enter);
        draft.state.read(atlas);
        let form = match draft.state.form.as_ref().map(|(_, a)| a) {
            Some(Ok(f)) => f.clone(),
            // No form to pick from: the panel says why, and Cancel is its way out.
            Some(Err(r)) => {
                let why = crate::words::refusal(r);
                let subject = ask
                    .subject
                    .clone()
                    .unwrap_or_else(|| crate::words::plain(&self.of.words()));
                let question = crate::words::source_question(&subject, ask.said.as_deref());
                let action =
                    SourcePanel::new(egui::Id::new(("source-panel", &self.of)), &question, &[])
                        .kicker(crate::words::opened_with(draft.opened))
                        .record(Record {
                            refused: Some(&why),
                            ..Record::default()
                        })
                        .why_not(Some(crate::words::PICK_FIRST))
                        .show(ui);
                if action == Some(SourceAction::Cancel) {
                    return PanelShown::Cancelled;
                }
                self.panel = Some(draft);
                return PanelShown::Open;
            }
            None => {
                self.panel = Some(draft);
                return PanelShown::Open;
            }
        };
        // The line selected in the code, followed while it is what the reading reads.
        let reading = form.kinds.iter().position(|k| k.kind == "reading");
        if let (Some(r), Some(a)) = (reading, line.and_then(|l| l.address)) {
            let s = &draft.state;
            let follows = s.reuse.is_none()
                && s.kind == Some(r)
                && draft.taken != Some(a)
                && s.typed.get("at").is_none_or(|v| {
                    v.is_empty() || draft.taken.is_some_and(|t| *v == format!("{t:#x}"))
                });
            if follows && draft.state.take_line(line).is_ok() {
                draft.taken = Some(a);
            }
        }
        let checked = draft.state.checked(atlas).cloned();
        let view = View::of(&draft.state, &form, &checked, line, atlas);
        let options: Vec<SourceOption> = view.options.iter().map(OptionView::block).collect();
        let backs: Vec<BackBox> = view
            .backs
            .iter()
            .map(|(label, on, fixed)| BackBox {
                label,
                on: *on,
                fixed: *fixed,
            })
            .collect();
        let subject = ask
            .subject
            .clone()
            .unwrap_or_else(|| crate::words::plain(&form.title));
        let question = crate::words::source_question(&subject, ask.said.as_deref());
        let about = crate::words::source_about(&self.of, !form.reuse.is_empty());
        let refused = refusal.map(crate::words::refusal);
        let incomplete = draft.state.source().err().map(|r| r.message);
        let why_not = match (draft.state.source(), &checked) {
            (Err(_), _) => incomplete.as_deref(),
            (
                Ok(_),
                Some(Ok(Checked {
                    refused: Some(_), ..
                })),
            ) => Some(crate::words::FIX_FIRST),
            _ => None,
        };
        let record = Record {
            text: view.recorded.as_deref(),
            refused: view.refused.as_deref(),
            unchecked: view.unchecked.as_deref(),
            line: view.line.as_deref(),
            line_shown: draft.line_shown,
            quote: view.quote.as_deref(),
        };
        let id = egui::Id::new(("source-panel", &self.of));
        let action = SourcePanel::new(id, &question, &options)
            .kicker(crate::words::opened_with(draft.opened))
            .about(Some(about))
            .backs(&backs)
            .record(record)
            .why_not(why_not)
            .refused(refused.as_deref())
            .show(ui);
        let action = match action {
            None if enter && why_not.is_none() => Some(SourceAction::Use),
            a => a,
        };
        match action {
            Some(SourceAction::Use) if why_not.is_none() => {
                self.form = Some(draft.state);
                return PanelShown::Used;
            }
            Some(SourceAction::Cancel) => return PanelShown::Cancelled,
            Some(a) => view.act(&mut draft, &form, a, line),
            None => {}
        }
        self.panel = Some(draft);
        PanelShown::Open
    }
}

/// One card of the panel as drawn, owned: the block borrows it.
struct OptionView {
    title: String,
    kind: Option<SourceKind>,
    says: Option<String>,
    line: Option<String>,
    chosen: bool,
    levels: Vec<LevelView>,
}

#[derive(Default)]
struct LevelView {
    label: Option<String>,
    rows: Vec<(String, Option<String>, bool, Option<String>)>,
    field: Option<(String, String, String)>,
    none: Option<String>,
    refusal: Option<String>,
    quote: Option<String>,
    /// What its rows are: the sources already given (their indices), or the kind's level of this
    /// depth.
    of: LevelOf,
}

#[derive(Default)]
enum LevelOf {
    #[default]
    Kind,
    Reused(Vec<usize>),
    Depth(usize),
    /// ATL-84: the kind's level of this depth, its first row the caller corpus's image a line
    /// was taken from.
    Cited(usize),
}

impl OptionView {
    fn block(&self) -> SourceOption<'_> {
        SourceOption {
            title: &self.title,
            kind: self.kind,
            says: self.says.as_deref(),
            line: self.line.as_deref(),
            chosen: self.chosen,
            levels: self
                .levels
                .iter()
                .map(|l| SourceLevel {
                    label: l.label.as_deref(),
                    rows: l
                        .rows
                        .iter()
                        .map(|(text, note, on, hover)| SourceRowItem {
                            text,
                            note: note.as_deref(),
                            on: *on,
                            hover: hover.as_deref(),
                        })
                        .collect(),
                    field: l.field.as_ref().map(|(key, label, value)| SourceField {
                        key,
                        label,
                        value,
                    }),
                    none: l.none.as_deref(),
                    refusal: l.refusal.as_deref(),
                    quote: l.quote.as_deref(),
                })
                .collect(),
        }
    }
}

/// The panel as drawn: its cards (one per kind of source, by the form's kind index), the parts
/// it backs, what will be recorded; and what a typed field falls back to.
struct View {
    options: Vec<OptionView>,
    /// The form's kind index of each card.
    kinds: Vec<usize>,
    backs: Vec<(String, bool, bool)>,
    back_ids: Vec<String>,
    recorded: Option<String>,
    refused: Option<String>,
    unchecked: Option<String>,
    line: Option<String>,
    quote: Option<String>,
    fallbacks: BTreeMap<String, String>,
}

impl View {
    fn of(
        s: &SourceFormState,
        form: &SourceForm,
        checked: &Option<Result<Checked, Refusal>>,
        line: Option<&LineAt>,
        atlas: &dyn Atlas,
    ) -> View {
        let check_refused = s.source().err().or_else(|| match checked {
            Some(Ok(c)) => c.refused.clone(),
            _ => None,
        });
        let refused_of = |keys: &[String]| {
            check_refused
                .as_ref()
                .filter(|r| keys.contains(&r.field))
                .map(|r| crate::words::plain(&r.message))
        };
        let reused_kind = |i: usize| form.reuse[i].pick.get("kind").cloned().unwrap_or_default();
        let chosen_kind = match s.reuse {
            Some(i) if i < form.reuse.len() => {
                form.kinds.iter().position(|k| k.kind == reused_kind(i))
            }
            _ => s.kind,
        };
        let mut fallbacks = BTreeMap::new();
        let mut options = Vec::new();
        let mut kinds = Vec::new();
        for (k, kind) in form.kinds.iter().enumerate() {
            let reused: Vec<usize> = (0..form.reuse.len())
                .filter(|&i| reused_kind(i) == kind.kind)
                .collect();
            let chosen = chosen_kind == Some(k);
            let mut levels = Vec::new();
            if chosen {
                if !reused.is_empty() {
                    let mut rows: Vec<_> = reused
                        .iter()
                        .map(|&i| {
                            let r = &form.reuse[i];
                            (
                                crate::words::plain(&r.cited.label),
                                crate::words::backs_now(&r.backs),
                                s.reuse == Some(i),
                                Some(crate::words::plain(&r.cited.text)),
                            )
                        })
                        .collect();
                    rows.push((
                        crate::words::another_of(&kind.kind).to_string(),
                        None,
                        s.reuse.is_none(),
                        Some(crate::words::plain(&kind.says)),
                    ));
                    levels.push(LevelView {
                        rows,
                        of: LevelOf::Reused(reused.clone()),
                        ..LevelView::default()
                    });
                }
                if s.reuse.is_none() {
                    for sh in s.levels(form) {
                        let level = sh.level;
                        let typed_now = level
                            .typed
                            .as_ref()
                            .and_then(|ty| s.typed.get(&ty.key))
                            .is_some_and(|v| !v.is_empty());
                        // ATL-84: a line taken from a caller corpus's code, or another library's,
                        // is read in its image, said first and chosen; the form's own images stay
                        // offered.
                        let cited = s
                            .cited
                            .as_ref()
                            .filter(|_| kind.kind == "reading" && sh.depth == 0);
                        let mut rows: Vec<_> = level
                            .choices
                            .iter()
                            .enumerate()
                            .map(|(j, c)| {
                                (
                                    crate::words::plain(&c.label),
                                    None,
                                    cited.is_none() && sh.choice == Some(j) && !typed_now,
                                    c.detail.as_ref().map(|d| crate::words::plain(d)),
                                )
                            })
                            .collect();
                        if let Some(c) = cited {
                            let row = crate::words::cited_row(c.corpus.as_deref(), &c.image);
                            rows.insert(0, (row, None, true, None));
                        }
                        let field = level.typed.as_ref().map(|ty| {
                            let fallback = sh
                                .choice
                                .and_then(|c| level.choices[c].set.get(&ty.key).cloned())
                                .unwrap_or_default();
                            fallbacks.insert(ty.key.clone(), fallback.clone());
                            let value = s
                                .typed
                                .get(&ty.key)
                                .filter(|v| !v.is_empty())
                                .cloned()
                                .unwrap_or(fallback);
                            (ty.key.clone(), crate::words::plain(&ty.label), value)
                        });
                        let quote = sh
                            .choice
                            .filter(|_| !typed_now)
                            .filter(|&c| level.choices[c].next.is_none())
                            .and_then(|c| level.choices[c].detail.clone());
                        let mut keys: Vec<String> = level
                            .choices
                            .iter()
                            .flat_map(|c| c.set.keys().cloned())
                            .collect();
                        if let Some(ty) = &level.typed {
                            keys.push(ty.key.clone());
                        }
                        if sh.depth == 0 {
                            keys.push("kind".into());
                        }
                        if cited.is_some() {
                            keys.push("corpus".into());
                        }
                        levels.push(LevelView {
                            // A question that is only a value typed is labelled by its field.
                            label: (!(level.choices.is_empty() && level.typed.is_some()))
                                .then(|| crate::words::plain(&level.label)),
                            rows,
                            field,
                            none: level.none.as_ref().map(|n| crate::words::plain(n)),
                            refusal: refused_of(&keys),
                            quote,
                            of: if cited.is_some() {
                                LevelOf::Cited(sh.depth)
                            } else {
                                LevelOf::Depth(sh.depth)
                            },
                        });
                    }
                }
            }
            // The reading's card shows the line selected in the code, chosen or not.
            let shown_line = (kind.kind == "reading").then(|| line_words(line, atlas));
            options.push(OptionView {
                title: crate::words::source_option(&kind.kind, !reused.is_empty(), &kind.label),
                kind: Some(kind_of(&kind.kind)),
                says: Some(crate::words::plain(&kind.says)),
                line: shown_line,
                chosen,
                levels,
            });
            kinds.push(k);
        }
        // It backs: the part itself, then the parts the pick's kind may back.
        let pick_kind = s.pick_kind().unwrap_or_default();
        let mut backs = vec![(crate::words::plain(&s.part_words(form)), true, true)];
        let mut back_ids = vec![String::new()];
        for b in form.backs.iter().filter(|b| b.kinds.contains(&pick_kind)) {
            backs.push((crate::words::plain(&b.label), s.also.contains(&b.id), false));
            back_ids.push(b.id.clone());
        }
        let parts: Vec<String> = backs
            .iter()
            .filter(|(_, on, _)| *on)
            .map(|(l, _, _)| l.clone())
            .collect();
        let (mut recorded, mut refused, mut unchecked, mut shown, mut quote) =
            (None, None, None, None, None);
        match checked {
            Some(Ok(c)) => {
                refused = s
                    .source()
                    .err()
                    .map(|r| r.message)
                    .or_else(|| c.refused.as_ref().map(|r| crate::words::plain(&r.message)));
                // What it backs as the check says it (`doc and returns: freebsd …`).
                recorded = c
                    .cited
                    .as_ref()
                    .map(|cited| match cited.text.split_once(": ") {
                        Some((backs, _)) => {
                            crate::words::recorded(&cited.label, &[backs.to_string()])
                        }
                        None => crate::words::recorded(&cited.label, &parts),
                    });
                shown = c.line.clone();
                quote = c.quote.clone();
            }
            // Nothing recorded checks this pick: said, not refused.
            Some(Err(Refusal::NotFound { why })) => {
                recorded = s
                    .pick()
                    .map(|p| crate::words::recorded(&crate::words::pick_words(&p), &parts));
                unchecked = Some(format!("not checked: {}", crate::words::plain(why)));
            }
            Some(Err(Refusal::Loading)) => {}
            Some(Err(r)) => refused = Some(crate::words::refusal(r)),
            None => {}
        }
        View {
            options,
            kinds,
            backs,
            back_ids,
            recorded,
            refused,
            unchecked,
            line: shown,
            quote,
            fallbacks,
        }
    }

    /// What the person did, done to the pick in the panel.
    fn act(&self, d: &mut Draft, form: &SourceForm, a: SourceAction, line: Option<&LineAt>) {
        let s = &mut d.state;
        match a {
            SourceAction::Chose(o) => {
                let Some(&k) = self.kinds.get(o) else { return };
                let kind = &form.kinds[k].kind;
                let first = form
                    .reuse
                    .iter()
                    .position(|r| r.pick.get("kind") == Some(kind));
                s.reuse = first;
                s.kind = Some(k);
                s.picks.clear();
                s.typed.clear();
                s.cited = None;
                // The line selected in the code, where one is, over a reading already given.
                let selected = line.and_then(|l| l.address).is_some();
                if kind == "reading" && (first.is_none() || selected) && s.take_line(line).is_ok() {
                    d.taken = line.and_then(|l| l.address);
                }
            }
            SourceAction::Row(o, g, j) => {
                let Some(level) = self.options.get(o).and_then(|x| x.levels.get(g)) else {
                    return;
                };
                match &level.of {
                    LevelOf::Reused(idx) => match idx.get(j) {
                        Some(&i) => {
                            s.reuse = Some(i);
                            s.cited = None;
                        }
                        None => {
                            s.reuse = None;
                            s.kind = Some(self.kinds[o]);
                            if form.kinds[self.kinds[o]].kind == "reading"
                                && s.take_line(line).is_ok()
                            {
                                d.taken = line.and_then(|l| l.address);
                            }
                        }
                    },
                    // ATL-84: the corpus's image is chosen already; another image is the form's.
                    LevelOf::Cited(_) if j == 0 => {}
                    LevelOf::Depth(depth) | LevelOf::Cited(depth) => {
                        let (depth, j) = match level.of {
                            LevelOf::Cited(_) => {
                                s.cited = None;
                                (*depth, j - 1)
                            }
                            _ => (*depth, j),
                        };
                        s.picks.truncate(depth);
                        while s.picks.len() < depth {
                            s.picks.push(0);
                        }
                        s.picks.push(j);
                        if let Some((key, _, _)) = &level.field {
                            s.typed.remove(key);
                        }
                    }
                    LevelOf::Kind => {}
                }
            }
            SourceAction::Edited(key, text) => {
                let fallback = self.fallbacks.get(&key).cloned().unwrap_or_default();
                let value = if text == fallback {
                    String::new()
                } else {
                    text
                };
                if key == "at" {
                    // An address typed by hand: the line selected is no longer followed.
                    d.taken = None;
                }
                s.typed.insert(key, value);
            }
            SourceAction::Back(i, on) => {
                if let Some(id) = self.back_ids.get(i).filter(|id| !id.is_empty()) {
                    if on {
                        s.also.insert(id.clone());
                    } else {
                        s.also.remove(id);
                    }
                }
            }
            SourceAction::ShowLine => d.line_shown = !d.line_shown,
            SourceAction::Use | SourceAction::Cancel => {}
        }
    }
}

/// The line selected in the code, as the reading's card shows it: its address and its text, or
/// why there is none to take.
fn line_words(line: Option<&LineAt>, atlas: &dyn Atlas) -> String {
    let Some(l) = line else {
        return crate::words::NO_LINE.into();
    };
    let rev = atlas.revision();
    let text = match l.view {
        atlas_api::View::Listing => atlas.listing(rev, &l.function).ok().and_then(|x| {
            x.lines.get(l.line).map(|x| {
                x.line
                    .tokens
                    .iter()
                    .map(|t| t.text.as_str())
                    .collect::<String>()
            })
        }),
        _ => atlas.function_c(rev, &l.function).ok().and_then(|c| {
            c.lines
                .get(l.line)
                .map(|x| x.tokens.iter().map(|t| t.text.as_str()).collect::<String>())
        }),
    };
    crate::words::selected_line(l.address, text.as_deref())
}

/// The source line of an edit panel or a card (ATL-55.7): who says so, what it says, and whether
/// the panel is open; no kind where nothing is picked and none is offered.
pub fn source_words(c: &SourceChoice) -> (Option<SourceKind>, String, bool) {
    let open = c.is_open();
    if let Some(f) = &c.form {
        if f.form().is_some() {
            if f.pick().is_none() {
                return (None, crate::words::NOTHING_FOUND.into(), open);
            }
            if let Err(r) = f.source() {
                return (None, r.message, open);
            }
        }
    }
    if let Some((kind, words)) = c.form.as_ref().and_then(SourceFormState::said) {
        return (Some(kind), words, open);
    }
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
            (Some(kind), text, open)
        }
        None => (None, String::new(), open),
    }
}

/// Who says so, of a source (rule 8).
pub fn source_kind_of(s: &Source) -> SourceKind {
    kind_of(source_kind(s))
}

/// A source's kind as a form names it.
pub fn source_kind(s: &Source) -> &'static str {
    match s {
        Source::Reading { .. } => "reading",
        Source::ModelReading { .. } => "model-reading",
        Source::Freebsd { .. } => "freebsd",
        Source::ConsoleRun { .. } => "console-run",
        Source::SonyString { .. } => "sony-string",
        Source::CallSite { .. } => "call-site",
        Source::ArgumentFlow { .. } => "argument-flow",
        Source::Measurement { .. } => "measurement",
        Source::SonyName { .. } => "sony-name",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_api::{FunctionId, SourceKind as Kind};

    /// A form of a part that takes only a console run, as atlas-api answers it.
    fn runs_only() -> SourceFormState {
        let of = FormFor::Part {
            function: FunctionId {
                library: "libSceTiny".into(),
                function: "fn".into(),
            },
            part: "doc".into(),
        };
        let mut s = SourceFormState::new(of.clone());
        s.form = Some((
            Revision(0),
            Ok(SourceForm {
                of,
                title: "the doc of fn".into(),
                text: None,
                reuse: Vec::new(),
                kinds: vec![Kind {
                    kind: "console-run".into(),
                    label: "A console run".into(),
                    says: "what the console printed".into(),
                    level: None,
                }],
                backs: Vec::new(),
            }),
        ));
        s
    }

    fn line(library: &str) -> LineAt {
        LineAt {
            function: FunctionId {
                library: library.into(),
                function: "fn_40".into(),
            },
            view: atlas_api::View::Listing,
            line: 0,
            address: Some(0x40),
            image: None,
        }
    }

    /// ATL-84: where the form takes no reading, a line of a title's code cited says that it
    /// cannot be cited for it, naming the title. The control: a line of a library's code is said
    /// as before, naming none.
    #[test]
    fn a_form_without_a_reading_says_why_a_titles_line_is_not_cited() {
        let mut s = runs_only();
        let why = s
            .take_line(Some(&line("corpus:cusa-99999/eboot.bin")))
            .expect_err("no reading");
        assert!(why.contains("eboot.bin of CUSA99999"), "{why}");
        assert_eq!(None, s.cited);
        let why = runs_only()
            .take_line(Some(&line("libSceTiny")))
            .expect_err("no reading");
        assert_eq!("the form offers no reading", why);
    }
}
