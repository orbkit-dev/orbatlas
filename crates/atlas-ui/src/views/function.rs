//! The function view (ATL-55.4, board `Main`'s result column): the result, exactly what the
//! generator writes of the function now, unsaved edits included (the header's lines, or the manual
//! page for a documentation step); the confirmation strip; the one next step as a card, with its
//! proposal, who says so and what the result gets before it is accepted; and every step, a click
//! jumping to it. What the card cannot hold yet stays under it as its material: FreeBSD's
//! paragraphs to pull, the pages under SEE ALSO and the values callers pass an argument. The
//! source of what is typed is the source panel's, in the floating panel (ATL-55.14).

use std::collections::BTreeMap;

use egui::{RichText, Ui};

use atlas_api::{
    Atlas, CarryView, Command, Declaration, Edit, EditPreview, FieldOf, FillField, FillIn, FormFor,
    FunctionId, FunctionResult, InHeader, Refusal, SeeAlsoChoice, Step, StepAt, StepState, Steps,
};

use super::step_model::{self as model, Skipped, StepKey};
use crate::atoms::Mark;
use crate::blocks::step_card::{
    Choice, Input, Preview, Primary, Proposal, Refusal as CardRefusal, Source, Tone, Way,
};
use crate::blocks::{ResultPanel, Status, StepCard, StepCardAction, StepList, StepRow};
use crate::components::{Ask, SourceChoice};
use crate::theme::{SourceKind, Tokens};
use crate::{LineAt, Selection};

/// What is typed into the card of one step: each input's text (an error's code and text are two),
/// and the one source every part of it is set with, its panel in the floating panel (ATL-55.14).
pub struct FieldEdit {
    pub at: StepAt,
    pub text: Vec<String>,
    pub form: Option<SourceChoice>,
    /// What the source panel asks about: the step, and what is typed for it.
    pub ask: Ask,
}

/// An edit of the card refused: of which step, why, and what was typed, which stays (board
/// `Refused`).
#[derive(Clone, Debug)]
pub struct CardRefused {
    pub at: StepKey,
    pub why: String,
    /// Refused on the manual page (ATL-55.8): drawn beside the section, not in the card.
    pub manual: bool,
}

/// What the result panel shows: what the step asks about (the header for the prototype, the
/// manual page for the documentation steps, docs/ui/redesign.md 11.4), or what the person chose.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shows {
    #[default]
    ByStep,
    Header,
    Manual,
}

#[derive(Default)]
pub struct FunctionView {
    reading: super::reading::ReadingView,
    pub editing: Option<FieldEdit>,
    /// What the result shows, where the person overrode the switch by step.
    pub shows: Shows,
    /// A carry's, a paragraph's or a page's refusal, beside it: by section title, `<section>/<id>`
    /// or `see_also`.
    pub carry_refused: BTreeMap<String, String>,
    /// The function the view last drew: a new one starts again at its next step.
    shown: Option<FunctionId>,
    /// A page typed to add under SEE ALSO.
    pub see_also: String,
    /// An edit made from the card: once the steps after it answer, the card moves to the next step.
    advance: Option<FunctionId>,
    /// ATL-66.7: a take refused, beside the side it was pressed on: the function, the platform
    /// taken from, and why.
    take_refused: Option<(FunctionId, String, bool, String)>,
    /// The steps skipped for now (the viewer's own, kept with the app's settings).
    pub skipped: Skipped,
    pub refused: Option<CardRefused>,
    /// The proposal picked of several, by the step it is of.
    pub picked: Option<(StepKey, usize)>,
    /// The result before the last edit made here, header and manual page as rendered: what is
    /// marked changed.
    before: Option<(FunctionId, Vec<String>, Vec<String>)>,
    /// ATL-55.8: what is ticked on the manual page of a section not carried yet.
    pub ticks: Option<super::manual_material::Ticks>,
    /// Whether the manual page is the material this frame: its sections hold what the card would
    /// otherwise hold under it (the pulls, the person's own text).
    pub manual_shown: bool,
    /// A page typed where no FreeBSD page matches (board `Errors`), who says it fits, and why it
    /// was refused.
    pub point_at: String,
    pub point_form: Option<SourceChoice>,
    pub point_refused: Option<String>,
    /// ATL-59.14: the tree FreeBSD's page is read in, for the function it was chosen for; the
    /// matched tree until another is chosen.
    pub freebsd_tree: Option<(atlas_api::FunctionId, String)>,
    /// The step whose section the manual page last scrolled to.
    pub manual_scrolled: Option<String>,
    /// What the manual page last read may be pulled for a step, by function and step kind: the
    /// card proposes it without asking the project itself (ATL-55.8).
    pub pulled: Option<(FunctionId, String, super::manual_material::Pulling)>,
    /// The function the steps last answered for, and its name, as the material's head says it.
    pub named: Option<(FunctionId, String)>,
    /// What the card drawn last offers (ATL-55.11): the palette lists its button and Skip.
    pub offered: crate::views::palette::Here,
    /// What the palette asked of the card: pressed as its own button is, the next frame.
    pub asked: Option<StepCardAction>,
    /// ATL-55.11, board `States`: the library's Measure asked from a function that cannot be
    /// shown, for the shell to start; the tool's own message shown under it.
    pub measure_asked: bool,
    pub own_message: bool,
    /// ATL-55.11, board `Firmware`: what another firmware compared says of the declaration, set
    /// by the shell each frame while one is compared.
    pub compared: Option<(String, crate::theme::Ink)>,
    /// ATL-55.11, board `Unnamed`: the name typed for the name step, and the NID it hashes to.
    pub name_hash: Option<(String, Result<String, Refusal>)>,
    /// ATL-85: a type of its own made from the return type step or an argument's: the family
    /// panel bound to it, in the floating panel, and the step it was opened from.
    pub own: Option<(StepKey, super::family_panel::FamilyPanel)>,
    /// The person's note being typed, at the foot of the steps (`Edit::Note`), and why it was refused.
    pub note: Option<String>,
    pub note_refused: Option<String>,
}

/// One part of a step the card sets: what it is, its inputs' labels and values, and its source.
struct Slot {
    of: FieldOf,
    labels: Vec<String>,
    value: Vec<String>,
    /// Where its inputs start among the card's.
    at: usize,
}

/// Everything the card of one step is drawn from, owned for the frame.
pub(crate) struct Card {
    pub(crate) kicker: String,
    pub(crate) question: String,
    pub(crate) proposal: CardProposal,
    pub(crate) reason: String,
    pub(crate) notes: Vec<String>,
    /// ATL-66.5: the function on each other platform: its label, words, whether it differs, each
    /// fact that differs, and (ATL-66.7) its entry there offered to take, with a take's refusal.
    pub(crate) sides: Vec<(crate::words::SideWords, Option<(bool, String)>)>,
    pub(crate) source: Option<(Option<SourceKind>, String, bool, bool)>,
    pub(crate) input_title: String,
    pub(crate) inputs: Vec<(String, String, Option<String>)>,
    pub(crate) preview: Option<CardPreview>,
    /// The after-preview of a manual page, block by block: drawn in the place of its lines.
    pub(crate) preview_page: Vec<model::PageRow>,
    pub(crate) refusal: Option<(String, String, Vec<String>)>,
    pub(crate) ways: Vec<(String, Option<SourceKind>, String, String, bool)>,
    pub(crate) primary: Option<(String, Option<String>)>,
    pub(crate) secondary: Option<String>,
    pub(crate) footnote: Option<String>,
    pub(crate) pick_note: Option<String>,
    pub(crate) input_note: Option<String>,
    pub(crate) tone: Tone,
}

impl Card {
    /// A card headed `kicker` asking `question`, `reason` under it, and nothing else yet.
    pub(crate) fn of(kicker: String, question: String, reason: String) -> Card {
        Card {
            kicker,
            question,
            proposal: CardProposal::No,
            reason,
            notes: Vec::new(),
            sides: Vec::new(),
            source: None,
            input_title: String::new(),
            inputs: Vec::new(),
            preview: None,
            preview_page: Vec::new(),
            refusal: None,
            ways: Vec::new(),
            primary: None,
            secondary: None,
            footnote: None,
            pick_note: None,
            input_note: None,
            tone: Tone::Next,
        }
    }
}

/// ATL-66.5: `f` on each other platform the project holds, as the card draws it, with the refusal
/// of a take from it (ATL-66.7) where one was refused; nothing while it is asked or where it is
/// refused.
fn sides_of(
    atlas: &dyn Atlas,
    f: &FunctionId,
    refused: Option<&(FunctionId, String, bool, String)>,
) -> Vec<(crate::words::SideWords, Option<(bool, String)>)> {
    let here = atlas.project(atlas.revision()).map(|p| p.platform).ok();
    atlas
        .other_sides(atlas.revision(), f)
        .map(|sides| {
            sides
                .iter()
                .map(|s| {
                    let why = refused
                        .filter(|(g, p, _, _)| g == f && *p == s.platform)
                        .map(|(_, _, send, why)| (*send, why.clone()));
                    (crate::words::other_side(s, here.as_deref()), why)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// ATL-73: the function a take of `f`'s side `side` (`send`: its take there) waits on at `index`
/// of those that can be opened, made the subject.
fn open_needed(
    atlas: &dyn Atlas,
    f: &FunctionId,
    side: usize,
    send: bool,
    index: usize,
    sel: &mut Selection,
) {
    let Some(s) = atlas
        .other_sides(atlas.revision(), f)
        .ok()
        .and_then(|s| s.into_iter().nth(side))
    else {
        return;
    };
    let needs = if send {
        s.send.map(|e| e.needs)
    } else {
        s.entry.map(|e| e.needs)
    };
    if let Some(g) = needs
        .unwrap_or_default()
        .into_iter()
        .filter_map(|n| n.function)
        .nth(index)
    {
        sel.function = Some(g);
        sel.step = None;
    }
}

/// What the card's after-preview shows: its title, its lines, a note.
pub(crate) type CardPreview = (String, Vec<(Mark, String)>, Option<String>);

pub(crate) enum CardProposal {
    No,
    None(String),
    One(String),
    Pick(Vec<(String, SourceKind, String, bool)>, usize),
}

/// What accepting the card does.
enum Accepted {
    Edits(Vec<Edit>),
    Go(usize),
    Nothing,
}

impl FunctionView {
    /// The step shown: the one jumped to, else the next (rule 3).
    pub fn step_shown(&self, steps: &Steps, sel: &Selection) -> Option<usize> {
        model::shown_step(steps, sel.step, &self.skipped)
    }

    /// The declaration as text, its marks left out: what Copy copies.
    pub fn declaration_text(d: &Declaration) -> String {
        d.parts.iter().map(|p| p.text.as_str()).collect()
    }

    /// The skipped steps as the viewer's settings keep them.
    pub fn skipped_text(&self) -> String {
        let all: Vec<&StepKey> = self.skipped.iter().collect();
        ron::to_string(&all).unwrap_or_default()
    }

    /// What [`FunctionView::skipped_text`] kept, read back.
    pub fn restore_skipped(&mut self, saved: &str) -> Result<(), String> {
        let all: Vec<StepKey> = ron::from_str(saved).map_err(|e| e.to_string())?;
        self.skipped = all.into_iter().collect();
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        t: &Tokens,
        atlas: &mut dyn Atlas,
        sel: &mut Selection,
        status: &mut Option<String>,
        values: &mut crate::views::constants::ValuesRows,
        strip: &mut dyn FnMut(&mut Ui),
    ) {
        let Some(f) = sel.function.clone() else {
            crate::views::quiet(ui, "choose a function");
            return;
        };
        if self.shown.as_ref() != Some(&f) {
            self.shown = Some(f.clone());
            self.editing = None;
            self.carry_refused.clear();
            self.advance = None;
            self.refused = None;
            self.picked = None;
            self.take_refused = None;
            self.before = None;
            self.ticks = None;
            self.point_at.clear();
            self.point_refused = None;
            self.point_form = None;
            self.reading = super::reading::ReadingView::default();
            self.note = None;
            self.note_refused = None;
        }
        let rev = atlas.revision();
        let line = sel.line.clone();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                let (steps, of) = crate::cache::answered(rev, || atlas.steps(rev, &f));
                let steps = match steps {
                    Ok(s) => {
                        self.named = Some((f.clone(), s.name.clone()));
                        s
                    }
                    Err(Refusal::Loading) => {
                        crate::views::quiet(ui, "Loading…");
                        return;
                    }
                    Err(r) => {
                        // The strip still says what was done, or noticed, above the state.
                        strip(ui);
                        if !f.function.starts_with("fn_") {
                            self.cannot_show(ui, &f, &r);
                        }
                        self.reading.show(ui, atlas, &f);
                        return;
                    }
                };
                // ATL-38: the steps from before the edit, while the new ones are asked, do not
                // move the card.
                if self.advance.take_if(|g| of == rev && *g == f).is_some() {
                    sel.step = None;
                }
                let shown = self.step_shown(&steps, sel);
                sel.shown_step = shown.map(|i| (f.clone(), i));
                sel.shown_kind = shown.map(|i| crate::ShownStep {
                    function: f.clone(),
                    kind: steps.steps[i].kind.clone(),
                    position: steps.steps[i].position,
                    words: crate::words::step(&steps.steps[i]),
                });
                let at = shown.map(|i| StepAt {
                    function: f.clone(),
                    step: i,
                });
                let fill = at.as_ref().map(|at| atlas.fill_in(rev, at));
                let fill = fill.and_then(Result::ok);
                if let (Some(at), Some(s), Some(fill)) =
                    (&at, shown.map(|i| &steps.steps[i]), &fill)
                {
                    if fill.take.is_none()
                        && choices_of(fill).is_empty()
                        && fill.form
                        && s.state != StepState::Done
                        && slots(s, fill).iter().any(|x| x.of.sourced())
                        && slots(s, fill)
                            .iter()
                            .all(|x| x.value.iter().all(|v| v.trim().is_empty()))
                        && !no_measurement(s, fill)
                    {
                        self.edit_of(at, s, fill);
                    }
                    self.typed_for(at, atlas);
                }
                // ATL-55.7: a line cited from the code for this step: the source panel open in
                // the evidence column (ATL-55.14), the line's address taken as code read.
                if let (Some(line), Some(at), Some(s), Some(fill)) =
                    (sel.cite.take(), &at, shown.map(|i| &steps.steps[i]), &fill)
                {
                    let key = StepKey::of(&f, s);
                    let e = self.edit_of(at, s, fill);
                    let mut again = None;
                    let why = match &mut e.form {
                        Some(c) => match c.cite(&*atlas, &line) {
                            Ok(true) => None,
                            // Taken once the form has answered.
                            Ok(false) => {
                                again = Some(line);
                                None
                            }
                            Err(why) => Some(why),
                        },
                        None => {
                            Some("This step takes no source: a measurement settles it.".to_string())
                        }
                    };
                    sel.cite = again;
                    if let Some(why) = why {
                        self.refused = Some(CardRefused {
                            at: key,
                            why,
                            manual: false,
                        });
                    }
                }
                // Board NoMeasurement: the count the code shows at least, offered to settle as the
                // person's own reading.
                if let (Some(at), Some(s), Some(fill)) =
                    (&at, shown.map(|i| &steps.steps[i]), &fill)
                {
                    if no_measurement(s, fill)
                        && !self.editing.as_ref().is_some_and(|e| e.at == *at)
                    {
                        // Where the code shows none and FreeBSD's list gives some, 0 is no offer.
                        let floor = fill
                            .arity
                            .as_ref()
                            .and_then(|a| a.values.first().filter(|n| **n > 0 || a.table.is_none()))
                            .map(u32::to_string);
                        let e = self.edit_of(at, s, fill);
                        if let (Some(t), Some(floor)) = (e.text.first_mut(), floor) {
                            if t.trim().is_empty() {
                                *t = floor;
                            }
                        }
                        if let Some(form) = &mut e.form {
                            form.read(atlas);
                        }
                    }
                }
                let step = shown.map(|i| &steps.steps[i]);
                // ATL-55.12: the step's evidence, whose facts the card's reason words too (what
                // the code does with an argument).
                let evidence = at
                    .as_ref()
                    .and_then(|at| atlas.step_evidence(rev, at).ok())
                    .unwrap_or_default();
                let candidate = match (step, &fill) {
                    (Some(s), Some(fill)) => self.candidate(&steps, s, fill),
                    _ => Ok(None),
                };
                // ATL-55.8: what is ticked on the manual page, taken by the card's button as one
                // edit, where nothing typed asks another.
                // What the manual page read of FreeBSD's page this frame (drawn before the
                // card, under its own view, so the steps ask nothing more of the project).
                let pull = match (step, &fill) {
                    (Some(s), Some(fill))
                        if self.manual_shown && matches!(s.kind.as_str(), "doc" | "errors") =>
                    {
                        self.pulled
                            .clone()
                            .filter(|(g, k, _)| *g == f && *k == s.kind)
                            .map(|(_, _, p)| p)
                            .filter(|p| !p.carried && fill.take.is_some())
                    }
                    _ => None,
                };
                // What is typed and refused (its source panel still open) stays the card's.
                let typed_one = candidate.is_err()
                    || matches!(&candidate, Ok(Some(e)) if fill
                        .as_ref()
                        .and_then(|x| x.take.as_ref())
                        .is_none_or(|t| e.first() != Some(&t.edit)));
                let candidate = match (&pull, typed_one, &fill) {
                    (Some(p), false, Some(fill)) => Ok(p
                        .edit(&f, fill.take.as_ref().map(|t| &t.edit))
                        .map(|e| vec![e])),
                    _ => candidate,
                };
                let preview = match &candidate {
                    Ok(Some(edits)) => {
                        Some(atlas.preview_edit(rev, &Edit::together(edits.clone())))
                    }
                    _ => None,
                };
                let result = atlas.result(rev, &f);
                let kind = step.map_or("", |s| s.kind.as_str());
                if let Some(fault) = self.result(ui, &result, kind, preview.as_ref()) {
                    // The step not done, opened from the result panel as from the save's card.
                    crate::overlays::open_fault(&*atlas, sel, &fault);
                    self.editing = None;
                    self.refused = None;
                }
                strip(ui);
                // ATL-55.11, board `Unnamed`: the name typed, hashed as it is typed.
                self.name_hash = match (step, &self.editing) {
                    (Some(s), Some(e)) if s.kind == "name" && Some(&e.at) == at.as_ref() => e
                        .text
                        .first()
                        .map(|t| t.trim().to_string())
                        .filter(|t| !t.is_empty())
                        .map(|t| {
                            let nid = atlas.nid_of(rev, &t);
                            (t, nid)
                        }),
                    _ => None,
                };
                let action = match (step, &fill) {
                    (Some(s), Some(fill)) => {
                        let mut card = self.card(
                            &steps,
                            shown.unwrap_or(0),
                            s,
                            fill,
                            &candidate,
                            preview.as_ref(),
                            result.as_ref().ok(),
                            &evidence,
                            pull.as_ref().filter(|_| !typed_one),
                        );
                        card.sides = sides_of(atlas, &f, self.take_refused.as_ref());
                        // ATL-55.11: what the palette offers of the card, and what it asked.
                        self.offered = crate::views::palette::Here {
                            function: Some(steps.name.clone()),
                            step: Some(crate::words::step(s)),
                            primary: card
                                .primary
                                .as_ref()
                                .map(|(l, why)| (l.clone(), why.is_none())),
                            skip: card.secondary.is_some(),
                        };
                        let asked = self.asked.take();
                        // ATL-55.14: what the source panel asks about, and Enter kept for it
                        // while it is open in the floating panel.
                        if let Some(e) = self.editing.as_mut().filter(|e| e.at == fill.at) {
                            let said: Vec<&str> = e
                                .text
                                .iter()
                                .map(|x| x.trim())
                                .filter(|x| !x.is_empty())
                                .collect();
                            e.ask = Ask {
                                subject: Some(crate::words::step_subject(&crate::words::step(s))),
                                // Prose is not repeated in the question.
                                said: (!said.is_empty() && !model::documentation(&s.kind))
                                    .then(|| said.join(" ")),
                            };
                            if let Some(c) = &mut e.form {
                                c.take_enter(ui.ctx());
                            }
                        }
                        draw(ui, &card, egui::Id::new(("step-card", &f, shown)))
                            .or(asked)
                            .map(|a| (a, card))
                    }
                    (Some(_), None) => {
                        crate::views::quiet(ui, "Loading…");
                        None
                    }
                    (None, _) => {
                        self.offered = crate::views::palette::Here {
                            function: Some(steps.name.clone()),
                            ..Default::default()
                        };
                        self.asked = None;
                        let mut card = self.done_card(&steps);
                        card.sides = sides_of(atlas, &f, self.take_refused.as_ref());
                        // ATL-66.7: a take is the card's one action once every step is done.
                        match draw(ui, &card, egui::Id::new(("step-card", &f, "done"))) {
                            Some(StepCardAction::Take(k)) => self.take(&f, k, false, atlas),
                            // ATL-73: this entry taken there, from the done card too.
                            Some(StepCardAction::Send(k)) => self.take(&f, k, true, atlas),
                            Some(StepCardAction::OpenNeeded { side, send, index }) => {
                                open_needed(atlas, &f, side, send, index, sel);
                            }
                            _ => {}
                        }
                        None
                    }
                };
                if let (Some((a, _)), Some(i), Some(fill)) = (action, shown, &fill) {
                    self.act(
                        a,
                        &steps,
                        i,
                        fill,
                        &candidate,
                        result.as_ref().ok(),
                        atlas,
                        sel,
                    );
                }
                if let Some(i) = self.list(ui, &steps, shown) {
                    let key = StepKey::of(&f, &steps.steps[i]);
                    self.skipped.remove(&key);
                    sel.step = Some(i);
                    self.editing = None;
                    self.refused = None;
                }
                self.reading.show(ui, atlas, &f);
                if let (Some(s), Some(fill)) = (step, &fill) {
                    self.material(ui, t, atlas, s, fill, status, values, line.as_ref());
                }
                // The person's note, at every step and on a ready function, last: what the
                // step works with stays where it was.
                self.note_ui(ui, t, atlas, &f);
            });
    }

    /// The result panel: the header's lines, or the manual page for a documentation step as the
    /// Manual view shows it (rendered, never its mdoc: docs/ui/redesign.md 11.4), what the last
    /// edit made here changed and what the step now asked will change marked, and the status
    /// line. Where its library is not written now only for a step not done, the fault whose
    /// step the link to it was clicked for.
    fn result(
        &mut self,
        ui: &mut Ui,
        result: &Result<FunctionResult, Refusal>,
        kind: &str,
        preview: Option<&Result<EditPreview, Refusal>>,
    ) -> Option<atlas_api::SaveFault> {
        let documentation = model::documentation(kind);
        let sections = model::sections_of(kind);
        let r = match result {
            Ok(r) => r,
            Err(r) => {
                crate::blocks::Refused::new(&crate::words::refusal(r)).show(ui);
                return None;
            }
        };
        let manual = match self.shows {
            Shows::ByStep => documentation,
            Shows::Header => false,
            Shows::Manual => true,
        };
        let before = self
            .before
            .as_ref()
            .filter(|(g, _, _)| *g == r.function)
            .map(|(_, h, m)| if manual { m.as_slice() } else { h.as_slice() });
        let will = match preview {
            Some(Ok(p)) => Some(if manual { &p.manual } else { &p.header }),
            _ => None,
        };
        let (title, lines) = if manual {
            let name = r
                .manual
                .iter()
                .find_map(|l| l.strip_prefix(".Nm "))
                .unwrap_or(&r.function.function);
            (
                format!("{name}(3), the manual page orbsdk gets"),
                r.page.clone(),
            )
        } else {
            (
                format!("{}, exactly what orbsdk gets", r.file),
                r.header.clone(),
            )
        };
        let focus = (manual && self.shows == Shows::ByStep).then_some(sections.as_slice());
        // A manual page block by block, as mandoc lays it out; the header line by line.
        let page = if manual {
            model::page_rows(&lines, before, will.map(Vec::as_slice), focus)
        } else {
            Vec::new()
        };
        let marked = if manual {
            Vec::new()
        } else {
            model::result_lines(&lines, before, will.map(Vec::as_slice), focus)
        };
        let page_rows: Vec<(Mark, &crate::blocks::Prose)> =
            page.iter().map(|(m, b)| (*m, b)).collect();
        let none = marked.is_empty() && page.is_empty();
        let none_why;
        let lines: Vec<(Mark, &str)> = if none {
            none_why = if manual {
                r.manual_none.clone().unwrap_or_default()
            } else {
                r.none.clone().unwrap_or_default()
            };
            vec![(Mark::Folded, "nothing is written for it")]
        } else {
            none_why = String::new();
            marked.iter().map(|(m, l)| (*m, l.as_str())).collect()
        };
        let left_out = r
            .in_header
            .as_ref()
            .and_then(|h| h.differs.as_ref())
            .map(|w| crate::words::plain(w));
        let none_plain = crate::words::plain(&none_why);
        // ATL-55.12b: why the header writes less, as boards Main and NoMeasurement word it, where
        // the backend says it as a fact; the header's own pages say the rest.
        let said = r.left_out.as_ref().map(crate::words::left_out);
        // ATL-78: where ready is refused for what the header leaves out, the line says so in the
        // ready card's words, from the one verdict both rest on.
        let refused = r.writes_less.as_ref().map(crate::words::writes_less);
        let status = match (&said, &left_out, &refused, none) {
            (Some(w), _, _, true) if !manual => Status::Said(w),
            (_, _, _, true) => Status::Nothing(&none_plain),
            (_, _, Some(w), false) => Status::Said(w),
            (Some(w), Some(_), None, false) if !manual => Status::Said(w),
            (_, Some(w), None, _) => Status::LeftOut(w),
            (_, None, None, _) => Status::Matches,
        };
        // ATL-56.1: what the library's check at this revision refuses; an edit about to be made
        // is checked when applied.
        let not_written = if manual {
            r.written.manual.as_deref()
        } else {
            r.written.header.as_deref()
        }
        .map(crate::words::plain);
        // Refused only for a step not done (a part not given yet): said as work left, with the
        // way to the step, never as a contradiction.
        let unfinished = not_written
            .as_ref()
            .and_then(|_| crate::words::unfinished(&r.written.faults))
            .cloned();
        let unfinished_words = unfinished.as_ref().map(|f| {
            let what = if manual {
                "Its manual page".to_string()
            } else {
                r.file.clone()
            };
            (
                crate::words::written_once_finished(f, &r.written.faults, &what),
                crate::words::go_to_part(f),
            )
        });
        let when_applied = matches!(preview, Some(Ok(p)) if p.after.written.when_applied);
        let shown = ResultPanel::new(&title, &lines, status)
            .page(&page_rows)
            .not_written(not_written.as_deref())
            .unfinished(
                unfinished_words
                    .as_ref()
                    .map(|(w, l)| (w.as_str(), l.as_str())),
            )
            .when_applied(when_applied)
            .compared(
                self.compared
                    .as_ref()
                    .filter(|_| !manual)
                    .map(|(w, i)| (w.as_str(), *i)),
            )
            .show_all(ui);
        unfinished.filter(|_| shown.step)
    }

    /// The edits a typed card makes, or the proposal's; why not, where what is typed makes none.
    fn candidate(
        &self,
        steps: &Steps,
        s: &Step,
        fill: &FillIn,
    ) -> Result<Option<Vec<Edit>>, String> {
        let typed = self.editing.as_ref().filter(|e| e.at == fill.at);
        let slots = slots(s, fill);
        if let Some(e) = typed {
            let now = |x: &Slot| -> Vec<String> {
                (0..x.labels.len())
                    .map(|k| e.text.get(x.at + k).map_or("", |t| t.trim()).to_string())
                    .collect()
            };
            let was = |x: &Slot| -> Vec<String> {
                (0..x.labels.len())
                    .map(|k| x.value.get(k).map_or("", |v| v.trim()).to_string())
                    .collect()
            };
            let filled = |x: &Slot| now(x).iter().any(|t| !t.is_empty());
            let mut changed: Vec<&Slot> = slots
                .iter()
                .filter(|x| filled(x) && now(x) != was(x))
                .collect();
            // What the field shows is what it sets: a value the entry holds, kept as it is in
            // a form the person took up (a source cited, the count offered), is set again with
            // the form's source, never taken for nothing typed.
            if changed.is_empty() {
                changed = slots.iter().filter(|x| filled(x)).collect();
            }
            if !changed.is_empty() {
                let source = e
                    .form
                    .as_ref()
                    .map(|f| f.source().map_err(|r| crate::words::refusal(&r)));
                let mut edits = Vec::new();
                for x in changed {
                    let text: Vec<String> = (0..x.labels.len())
                        .map(|k| e.text.get(x.at + k).cloned().unwrap_or_default())
                        .collect();
                    let edit = match (&x.of, &source) {
                        (FieldOf::FreebsdPage, _) => continue,
                        (of, _) if !of.sourced() => of.edit(&fill.at.function, &text, None, vec![]),
                        (of, Some(Ok((src, also)))) => {
                            of.edit(&fill.at.function, &text, Some(src.clone()), also.clone())
                        }
                        (_, Some(Err(why))) => return Err(format!("needs a source: {why}")),
                        (_, None) => return Err("needs a source".into()),
                    };
                    edits.push(edit.map_err(|why| crate::words::plain(&why))?);
                }
                // SEE ALSO's page takes no source: a reference between pages.
                if s.kind == "see_also" {
                    let page = e
                        .text
                        .first()
                        .map(|p| p.trim().to_string())
                        .unwrap_or_default();
                    return Ok(Some(vec![Edit::SeeAlso {
                        function: fill.at.function.clone(),
                        page,
                        listed: true,
                    }]));
                }
                return Ok(Some(edits));
            }
        }
        if s.kind == "see_also" {
            if let Some(e) = typed
                .and_then(|e| e.text.first())
                .filter(|p| !p.trim().is_empty())
            {
                return Ok(Some(vec![Edit::SeeAlso {
                    function: fill.at.function.clone(),
                    page: e.trim().to_string(),
                    listed: true,
                }]));
            }
        }
        // Several suggestions, one picked (else the one the entry holds): its own edit.
        let key = StepKey::of(&steps.function, s);
        if let Some(k) = self.pick_at(&key, fill) {
            if let Some(edit) = choices_of(fill).get(k).map(|c| c.3.clone()) {
                return Ok(Some(vec![edit]));
            }
        }
        Ok(fill
            .take
            .as_ref()
            .map(|p| vec![p.edit.clone()])
            .or_else(|| choices_of(fill).first().map(|c| vec![c.3.clone()])))
    }

    /// Which of several proposals that disagree the card picks: the one the person picked, else
    /// the one the entry holds (never the recommended other one as if nothing were chosen).
    fn pick_at(&self, key: &StepKey, fill: &FillIn) -> Option<usize> {
        self.picked
            .as_ref()
            .filter(|(g, _)| g == key)
            .map(|(_, k)| *k)
            .or_else(|| disagree(fill).then(|| held_choice(fill)).flatten())
    }

    /// What is typed into the step's card, kept while it is shown: its inputs' values the first
    /// time, its one source form.
    fn typed_for(&mut self, at: &StepAt, atlas: &dyn Atlas) {
        if !self.editing.as_ref().is_some_and(|e| e.at == *at) {
            self.editing = None;
        }
        if let Some(form) = self.editing.as_mut().and_then(|e| e.form.as_mut()) {
            form.read(atlas);
        }
    }

    /// ATL-85: whether the family panel of a type of its own is open, for the function shown.
    pub fn own_open(&self, sel: &Selection) -> bool {
        self.own
            .as_ref()
            .is_some_and(|(k, _)| sel.function.as_ref() == Some(&k.function))
    }

    /// ATL-85: the family panel of a type of its own, in the floating panel: the same panel
    /// Constants makes a family in. Made, the step is done and the card goes on to the next.
    pub fn own_panel(&mut self, ui: &mut Ui, atlas: &mut dyn Atlas, sel: &Selection) {
        let Some((key, panel)) = &mut self.own else {
            return;
        };
        let mut done = super::family_panel::Done::Open;
        egui::ScrollArea::vertical()
            .id_salt("own-type-panel")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                done = panel.ui(ui, atlas, sel.line.as_ref());
            });
        match done {
            super::family_panel::Done::Open => {}
            super::family_panel::Done::Closed => self.own = None,
            super::family_panel::Done::Made(_) => {
                self.advance = Some(key.function.clone());
                self.editing = None;
                self.refused = None;
                self.own = None;
            }
        }
    }

    /// Whether a source panel of this view is open: the step card's, or the page pointed at's.
    pub fn source_open(&self) -> bool {
        self.editing
            .as_ref()
            .and_then(|e| e.form.as_ref())
            .is_some_and(SourceChoice::is_open)
            || self.point_form.as_ref().is_some_and(SourceChoice::is_open)
    }

    /// The source panels closed, as their Cancel closes them: the floating window's ×.
    pub fn close_source(&mut self) {
        if let Some(c) = self.editing.as_mut().and_then(|e| e.form.as_mut()) {
            c.close();
        }
        if let Some(c) = &mut self.point_form {
            c.close();
        }
    }

    /// The source panel (board `Source`, ATL-55.14) in the floating window, where one is open:
    /// the step card's, else the page pointed at's; whether it was drawn.
    pub fn source_panel(&mut self, ui: &mut Ui, atlas: &dyn Atlas, sel: &Selection) -> bool {
        let line = sel.line.as_ref();
        let refused = self.refused.as_ref().map(|r| Refusal::Refused {
            field: None,
            why: r.why.clone(),
        });
        if let Some(e) = &mut self.editing {
            let ask = e.ask.clone();
            if let Some(c) = &mut e.form {
                if c.panel_ui(ui, atlas, &ask, refused.as_ref(), line).drawn() {
                    return true;
                }
            }
        }
        if let Some(c) = &mut self.point_form {
            let ask = Ask {
                subject: Some("the page".into()),
                said: Some(self.point_at.trim().to_string()).filter(|p| !p.is_empty()),
            };
            return c.panel_ui(ui, atlas, &ask, None, line).drawn();
        }
        false
    }

    /// The editing of `at`, made where it is not yet.
    pub(crate) fn edit_of(&mut self, at: &StepAt, s: &Step, fill: &FillIn) -> &mut FieldEdit {
        if !self.editing.as_ref().is_some_and(|e| e.at == *at) {
            let slots = slots(s, fill);
            let text = slots
                .iter()
                .flat_map(|x| {
                    (0..x.labels.len()).map(|k| x.value.get(k).cloned().unwrap_or_default())
                })
                .collect();
            let form = slots.iter().find(|x| x.of.sourced()).map(|x| {
                let mut c = SourceChoice::new(
                    FormFor::Part {
                        function: at.function.clone(),
                        part: x.of.part(),
                    },
                    None,
                );
                // The person's own count, where the tool cannot finish it (board NoMeasurement).
                if let (true, Some(form)) = (no_measurement(s, fill), c.form.as_mut()) {
                    form.prefer("reading");
                }
                c
            });
            self.editing = Some(FieldEdit {
                at: at.clone(),
                text,
                form,
                ask: Ask::default(),
            });
        }
        self.editing.as_mut().expect("made above")
    }

    #[allow(clippy::too_many_arguments)]
    fn card(
        &mut self,
        steps: &Steps,
        i: usize,
        s: &Step,
        fill: &FillIn,
        candidate: &Result<Option<Vec<Edit>>, String>,
        preview: Option<&Result<EditPreview, Refusal>>,
        result: Option<&FunctionResult>,
        evidence: &[atlas_api::EvidenceEntry],
        pull: Option<&super::manual_material::Pulling>,
    ) -> Card {
        let label = model::row_label(s);
        let n = steps.steps.len();
        let key = StepKey::of(&steps.function, s);
        let refused = self
            .refused
            .as_ref()
            .filter(|r| r.at == key && !r.manual)
            .cloned();
        let kicker = match &refused {
            Some(_) => format!(
                "Edit not applied · {} · {}",
                steps.name,
                label.to_lowercase()
            ),
            None => crate::words::step_kicker(
                i,
                n,
                model::next_step(steps, &self.skipped) == Some(i),
                s.state == StepState::Done,
            ),
        };
        let mut card = Card {
            kicker,
            question: model::question(s),
            proposal: CardProposal::No,
            reason: crate::words::reason(s, &steps.function.function, fill.take.as_ref(), evidence),
            notes: Vec::new(),
            sides: Vec::new(),
            source: None,
            input_title: "or type your own".into(),
            inputs: Vec::new(),
            preview: None,
            preview_page: Vec::new(),
            refusal: None,
            ways: Vec::new(),
            primary: None,
            secondary: Some("Skip for now".into()),
            footnote: None,
            pick_note: None,
            input_note: None,
            tone: if refused.is_some() {
                Tone::Blocked
            } else {
                Tone::Next
            },
        };
        // Ready: blocked by a part of the prototype skipped.
        if s.kind == "ready" {
            if let Some(b) = model::ready_blocked_by(steps, &self.skipped) {
                let blocker = model::row_label(&steps.steps[b]);
                card.question = "Not ready yet".into();
                card.reason = format!(
                    "{blocker} was skipped, so the header still leaves the whole argument list out."
                );
                card.tone = Tone::Blocked;
                card.preview = result.map(|r| {
                    (
                        format!("{} now says", r.file),
                        model::result_lines(&r.header, None, None, None),
                        None,
                    )
                });
                card.primary = Some((format!("Go to {}", blocker.to_lowercase()), None));
                card.secondary = Some("Leave it for later".into());
                card.footnote = Some(
                    "A skipped description, errors or see also does not block ready. A skipped \
                     part of the prototype does, because the header would say less than the \
                     function takes."
                        .into(),
                );
                return card;
            }
        }
        // Ready, refused while the header would write less than the entry says (ATL-61): what it
        // leaves out beside the step, with the step that settles it as the fix.
        if s.kind == "ready" {
            if let Some(w) = model::writes_less(steps) {
                card.question = "Not ready yet".into();
                card.reason = crate::words::writes_less(w);
                card.tone = Tone::Blocked;
                card.preview = Some((
                    format!(
                        "{} would write",
                        result.map_or("The header", |r| r.file.as_str())
                    ),
                    model::result_lines(std::slice::from_ref(&w.header), None, None, None),
                    None,
                ));
                // ATL-76: the count is 0 and nothing but the empty list is missing: one edit.
                card.primary = if w.takes_none {
                    Some((crate::words::DECLARE_VOID.into(), None))
                } else {
                    model::settles(steps, w).map(|b| {
                        let what = model::row_label(&steps.steps[b]).to_lowercase();
                        (format!("Go to {what}"), None)
                    })
                };
                card.secondary = Some("Leave it for later".into());
                card.footnote = Some(
                    "Ready says the header carries everything you entered. Until it does, ready \
                     is refused."
                        .into(),
                );
                return card;
            }
        }
        // Ready, a part of the prototype still to do: never a card with no way on (rule 4).
        if s.kind == "ready" && fill.take.is_none() && s.state != StepState::Done {
            if let Some(open) = steps
                .steps
                .iter()
                .position(|x| model::prototype(&x.kind) && model::open(x))
            {
                let what = model::row_label(&steps.steps[open]);
                card.question = "Not ready yet".into();
                card.reason = format!(
                    "{what} is still to do, so the header says less than the function takes."
                );
                card.tone = Tone::Blocked;
                card.primary = Some((format!("Go to {}", what.to_lowercase()), None));
                card.secondary = None;
                return card;
            }
        }
        if s.kind == "name" && s.state != StepState::Done && card.reason.is_empty() {
            card.reason = format!(
                "The console knows it only by a code, {}. A name is right when its hash equals that code.",
                steps.function.function
            );
        }
        // The proposal, and who says so.
        // An argument's proposals: each suggestion, and the name its flow proposes; several
        // that disagree are picked from, the first recommended (board StepVariants).
        let choices = choices_of(fill);
        match (&fill.take, disagree(fill)) {
            (_, true) => {
                // The one picked, else the one the entry holds, else the recommended first.
                let at = self.pick_at(&key, fill).unwrap_or(0);
                card.proposal = CardProposal::Pick(
                    choices
                        .iter()
                        .enumerate()
                        .map(|(k, (v, kind, from, _))| (v.clone(), *kind, from.clone(), k == 0))
                        .collect(),
                    at,
                );
                let mut said: Vec<(&str, Option<&str>)> = fill
                    .suggestions
                    .iter()
                    .map(|x| (x.name.as_str(), x.ty.as_deref()))
                    .collect();
                if let Some(f) = fill
                    .flow
                    .as_deref()
                    .filter(|n| !fill.suggestions.iter().any(|x| x.name == *n))
                {
                    said.push((f, None));
                }
                card.reason = crate::words::disagree(&said);
                // Board StepVariants: why the first, where its sources say.
                if let Some((first, rest)) = fill.suggestions.split_first() {
                    let others: Vec<&[atlas_api::By]> =
                        rest.iter().map(|x| x.by.as_slice()).collect();
                    card.pick_note = crate::words::why_first(&first.by, &others);
                }
                card.footnote = Some(
                    "The source you did not pick stays in the evidence, marked \"not chosen\", so \
                     the disagreement is on record."
                        .into(),
                );
            }
            (Some(p), false) => {
                let value = choices
                    .first()
                    .map_or_else(|| p.value.clone(), |c| c.0.clone());
                card.proposal = CardProposal::One(value);
                card.source = Some((
                    Some(model::kind_of(p.origin)),
                    if p.by.is_empty() {
                        crate::words::plain(&p.from.join("; "))
                    } else if s.kind == "name" {
                        crate::words::name_by(&p.by)
                    } else {
                        crate::words::by_list(&p.by)
                    },
                    false,
                    false,
                ));
            }
            (None, false) if !choices.is_empty() => {
                card.proposal = CardProposal::One(choices[0].0.clone());
                card.source = Some((Some(choices[0].1), choices[0].2.clone(), false, false));
            }
            (None, false) if fill.form => {
                card.proposal = CardProposal::None(crate::words::no_proposal(
                    &s.kind,
                    &steps.function.function,
                    fill.untakeable.as_deref(),
                    evidence,
                ));
            }
            _ => {}
        }
        if let Some(m) = fill.measure.as_ref().and_then(crate::words::measure) {
            card.notes.push(format!("measured: {m}"));
        }
        for l in &fill.locked {
            card.notes
                .push(format!("measured: {}", crate::words::plain(l)));
        }
        for l in &fill.notes {
            card.notes.push(match l.strip_prefix("← ") {
                Some(m) => format!("measured: {}", crate::words::plain(m)),
                None => crate::words::plain(l),
            });
        }
        // What is typed, and the source it is set with.
        let slots = slots(s, fill);
        let typed = self.editing.as_ref().filter(|e| e.at == fill.at);
        let preview_refusal = match preview {
            Some(Err(Refusal::Refused { why, .. })) => Some(crate::words::plain(why)),
            _ => None,
        };
        let refusal_text = refused
            .as_ref()
            .map(|r| r.why.clone())
            .or(preview_refusal.filter(|_| typed.is_some()));
        let mut first_input = true;
        // ATL-55.8: on the manual page, the person's own text is typed in its section.
        let on_page = self.manual_shown && model::documentation(&s.kind);
        for x in slots.iter().filter(|_| !on_page) {
            for (k, label) in x.labels.iter().enumerate() {
                let value = typed
                    .and_then(|e| e.text.get(x.at + k).cloned())
                    .unwrap_or_else(|| x.value.get(k).cloned().unwrap_or_default());
                let refusal = refusal_text.clone().filter(|_| first_input);
                first_input = false;
                card.inputs.push((label.clone(), value, refusal));
            }
        }
        if matches!(card.proposal, CardProposal::None(_)) {
            card.input_title = "type it".into();
        }
        if on_page {
            card.input_note = Some(
                "Type your own on the manual page to the left, in the section this step fills."
                    .into(),
            );
        }
        let sourced = slots.iter().any(|x| x.of.sourced());
        if typed.is_some() && sourced {
            let (kind, words) = match typed
                .and_then(|e| e.form.as_ref())
                .map(crate::components::source_words)
            {
                Some((k, w, _)) => (k, w),
                _ => (None, "pick how you know".to_string()),
            };
            card.source = Some((kind, words, true, true));
        } else if sourced && card.source.is_none() {
            // The pick the entry holds is said with the source it holds, never as one required.
            let holds = match &card.proposal {
                CardProposal::Pick(_, k) if held_choice(fill) == Some(*k) => held_source(fill),
                _ => None,
            };
            card.source = Some(match holds {
                Some(c) => (
                    Some(crate::components::source::kind_of(&c.kind)),
                    crate::words::plain(&c.label),
                    false,
                    true,
                ),
                None => (
                    None,
                    "a source is asked when you type your own".into(),
                    true,
                    true,
                ),
            });
        }
        // What the result gets.
        let file = result.map_or("the header", |r| r.file.as_str()).to_string();
        card.preview = match preview {
            Some(Ok(p)) => {
                let doc = model::documentation(&s.kind)
                    || !p.header.iter().any(|l| l.kind != atlas_api::DiffKind::Same);
                // A page block by block, as mandoc lays it out; the header line by line.
                let (lines, folded) = if doc {
                    let (rows, folded) = model::preview_page(&p.manual, 8);
                    card.preview_page = rows;
                    (Vec::new(), folded)
                } else {
                    model::preview_lines(&p.header, 8)
                };
                // The page would not be written at all: said, not every line of it removed.
                let gone = (doc && p.after.page.is_empty())
                    .then_some(p.after.manual_none.as_deref())
                    .flatten()
                    .filter(|_| {
                        p.manual
                            .iter()
                            .any(|l| l.kind == atlas_api::DiffKind::Removed)
                    });
                let title = if doc {
                    "After this step, the manual page gets".to_string()
                } else {
                    format!("After this step, {file} gets")
                };
                let note = (lines.is_empty() && card.preview_page.is_empty())
                    .then(|| "Nothing in the header or the manual page changes.".to_string());
                match gone {
                    Some(why) => {
                        card.preview_page.clear();
                        Some((
                            title,
                            Vec::new(),
                            Some(format!(
                                "{}: {}",
                                model::PAGE_GONE,
                                crate::words::plain(
                                    why.strip_prefix(&format!("{}: ", p.after.function.function))
                                        .unwrap_or(why),
                                ),
                            )),
                        ))
                    }
                    None => Some((title, lines, folded.or(note))),
                }
            }
            Some(Err(Refusal::Loading)) => Some((
                format!("After this step, {file} gets"),
                Vec::new(),
                Some("working out what it changes…".into()),
            )),
            Some(Err(Refusal::Refused { .. })) => None,
            Some(Err(r)) => Some((
                format!("After this step, {file} gets"),
                Vec::new(),
                Some(format!(
                    "{}: {}",
                    model::NOT_SHOWN,
                    crate::words::refusal(r)
                )),
            )),
            None => None,
        };
        // The primary, and why it cannot be pressed.
        let what = match s.kind.as_str() {
            "name" => "Set the name".to_string(),
            "returns" => "Set the return type".into(),
            "arity" => {
                let n = typed
                    .and_then(|e| e.text.first().cloned())
                    .unwrap_or_default();
                match n.trim() {
                    "1" => "Settle as 1 argument".into(),
                    "" => "Settle the count".into(),
                    n => format!("Settle as {n} arguments"),
                }
            }
            "param" => format!("Set {}", label.to_lowercase()),
            "doc" => "Set the description".into(),
            "errors" => "Set what it returns".into(),
            "see_also" => "Add the page".into(),
            _ => format!("Set {}", label.to_lowercase()),
        };
        let typing = typed.is_some()
            && match candidate {
                Ok(Some(e)) => fill
                    .take
                    .as_ref()
                    .is_none_or(|p| e.first() != Some(&p.edit)),
                Ok(None) => false,
                Err(_) => true,
            };
        let what_named = what.clone();
        // A proposal the entry holds already, with its sources, is not offered again: taken, it
        // changes nothing. Of several, the one held is so said whatever the backend offers to
        // take (the recommended other one); a single proposal only where it offers none.
        let held = held_choice(fill);
        let holds = |k: usize| (held == Some(k)).then(|| crate::words::HOLDS_PICK.to_string());
        card.primary = match (candidate, typing) {
            (Err(why), _) => Some((what, Some(why.clone()))),
            (Ok(Some(_)), true) => Some((what, None)),
            (Ok(Some(_)), false) => match (&card.proposal, s.kind.as_str()) {
                (_, "ready") => Some(("Mark ready".into(), None)),
                (CardProposal::Pick(c, k), _) => Some((format!("Accept {}", c[*k].0), holds(*k))),
                (CardProposal::One(v), _) if !choices.is_empty() && fill.take.is_none() => {
                    Some((format!("Accept {v}"), holds(0)))
                }
                (CardProposal::One(v), _) => Some((format!("Accept {v}"), None)),
                _ => Some((what, None)),
            },
            (Ok(None), _) if fill.form && !card.inputs.is_empty() => {
                // A field showing the entry's value holds it: nothing to type first.
                let shown = card.inputs.iter().any(|(_, v, _)| !v.trim().is_empty());
                let why = if shown {
                    crate::words::HOLDS_IT
                } else {
                    crate::words::TYPE_IT_FIRST
                };
                Some((what, Some(why.into())))
            }
            _ => None,
        };
        // The pick held is not taken again: what taking it would rewrite is not what this card does.
        if card
            .primary
            .as_ref()
            .is_some_and(|(_, why)| why.as_deref() == Some(crate::words::HOLDS_PICK))
        {
            if let Some(p) = card.preview.as_mut() {
                p.1.clear();
                p.2 = Some("Nothing in the header or the manual page changes.".into());
            }
            card.preview_page.clear();
        }
        // ATL-55.11, board `Unnamed`: a name typed for an export is checked on every letter: it
        // is right when its hash is the export's NID, and the hash is the proof.
        if s.kind == "name" {
            let nid = &steps.function.function;
            let typed_now = typed.and_then(|e| e.text.first()).map(|t| t.trim());
            match self.name_hash.as_ref() {
                Some((t, Ok(hash))) if Some(t.as_str()) == typed_now && hash != nid => {
                    if let Some(first) = card.inputs.first_mut() {
                        first.2 = Some(crate::words::NOT_THIS_ONE.into());
                    }
                    card.input_note = Some(crate::words::KEEP_TYPING.into());
                    // Nothing would change: a name that does not hash is refused.
                    card.preview = None;
                    card.primary = Some((what_named, Some(crate::words::NEEDS_A_MATCH.into())));
                }
                Some((t, Ok(hash))) if Some(t.as_str()) == typed_now && hash == nid => {
                    card.input_note = Some(crate::words::HASH_IS_PROOF.into());
                }
                _ => {}
            }
        }
        // A refusal in place, what holds said (board Refused).
        if let Some(r) = &refused {
            let mut fixes = Vec::new();
            if let Some(p) = &fill.take {
                fixes.push(format!("Use {}", p.value));
            }
            fixes.push("Clear what I typed".into());
            card.refusal = Some((r.why.clone(), "Edit not applied".into(), fixes));
            if fill.take.is_none() {
                card.primary = None;
            }
        }
        // ATL-55.8: what is ticked on the manual page, proposed in the board's words.
        if let Some(p) = pull {
            card.proposal = CardProposal::One(p.words());
            card.reason = p.reason();
            if candidate.is_ok() {
                let what = if p.by_entry { "errors" } else { "paragraphs" };
                card.primary = Some((format!("Accept the ticked {what}"), None));
            }
            if p.ticked.is_empty() {
                let what = if p.by_entry { "errors" } else { "paragraphs" };
                card.primary = Some((
                    format!("Accept the ticked {what}"),
                    Some("tick something first".into()),
                ));
            }
        }
        // decision-24: the library's families of names, each a type it may return, typed in for
        // the person by its way.
        for t in set_ways(s, fill) {
            let (title, text, button) = crate::words::set_type_way(t);
            card.ways
                .push((title, Some(SourceKind::You), text, button, true));
        }
        // ATL-85: a type of its own, made in the family panel bound to the step.
        if own_way(s, fill).is_some() {
            let (title, text, button) = crate::words::own_type_way(s.kind == "returns");
            card.ways
                .push((title, Some(SourceKind::You), text, button, true));
        }
        // decision-25: Sony's name of each error code it returns or lists, taken one by one.
        for p in error_ways(s, fill) {
            let (title, text, button, enabled) = crate::words::error_name_way(p);
            let kind = match &p.edit {
                Edit::ErrorName { source, .. } => {
                    Some(crate::components::source::source_kind_of(source))
                }
                _ => None,
            };
            card.ways.push((title, kind, text, button, enabled));
        }
        // A step the tool cannot finish says so and offers ways on (board NoMeasurement).
        if s.state == StepState::Waiting {
            card.tone = Tone::Blocked;
            card.ways.push((
                "Park it".into(),
                None,
                "The step stays as it is until the measurement arrives; the next step is shown."
                    .into(),
                "Park it".into(),
                true,
            ));
        } else if no_measurement(s, fill) {
            card.tone = Tone::Blocked;
            card.reason =
                crate::words::no_measurement(fill.arity.as_ref().and_then(|a| a.floor), s);
            card.proposal = CardProposal::No;
            card.input_title = "Settle it yourself".into();
            // Board NoMeasurement: the line read and the count typed, said as the reading.
            let at = typed
                .and_then(|e| e.form.as_ref())
                .and_then(|c| c.form.as_ref())
                .and_then(|f| f.pick())
                .filter(|p| p.get("kind").is_some_and(|k| k == "reading"))
                .and_then(|p| p.get("at").cloned());
            let count = typed
                .and_then(|e| e.text.first())
                .and_then(|n| n.trim().parse().ok());
            card.input_note = Some(crate::words::settle_yourself(at.as_deref(), count));
            card.ways.push((
                "Measure it on the console".into(),
                Some(SourceKind::Measured),
                "A console run can confirm the count later. It then replaces your reading, or \
                 says they disagree."
                    .into(),
                "Copy the run command".into(),
                false,
            ));
            card.ways.push((
                "Park it".into(),
                None,
                "The header keeps the empty list; the step stays to do, the next one is shown."
                    .into(),
                "Park it".into(),
                true,
            ));
            card.secondary = None;
        }
        // atl-107.82: beside the count, what only FreeBSD's list of system calls gives.
        if let Some(n) = fill.arity.as_ref().and_then(|a| a.table) {
            let said = crate::words::table_count(n.into());
            card.reason = format!("{} {said}", card.reason).trim_start().to_string();
        }
        card
    }

    /// The card once every step is done, or only skipped ones are left.
    fn done_card(&self, steps: &Steps) -> Card {
        let ready = steps
            .steps
            .iter()
            .any(|s| s.kind == "ready" && s.state == StepState::Done);
        let skipped: Vec<String> = steps
            .steps
            .iter()
            .filter(|s| self.skipped.contains(&StepKey::of(&steps.function, s)) && model::open(s))
            .map(model::row_label)
            .collect();
        let (question, reason) = if !skipped.is_empty() {
            (
                "Only what you skipped is left".to_string(),
                format!(
                    "Skipped: {}. Pick one in the steps below.",
                    skipped.join(", ")
                ),
            )
        } else if ready {
            (
                format!("{} is ready", steps.name),
                "The result above is what orbsdk gets.".to_string(),
            )
        } else {
            (
                "Nothing is left to do".to_string(),
                "The result above is what orbsdk gets.".to_string(),
            )
        };
        Card {
            kicker: "Done".into(),
            question,
            proposal: CardProposal::No,
            reason,
            notes: Vec::new(),
            sides: Vec::new(),
            source: None,
            input_title: String::new(),
            inputs: Vec::new(),
            preview: None,
            preview_page: Vec::new(),
            refusal: None,
            ways: Vec::new(),
            primary: None,
            secondary: None,
            footnote: None,
            pick_note: None,
            input_note: None,
            tone: Tone::Done,
        }
    }

    /// ATL-55.11, board `States`: a function whose steps the project cannot answer. What is
    /// missing, that the person's names are safe, the one way on (Measure the library again) and,
    /// behind a link, the tool's own message in full.
    fn cannot_show(&mut self, ui: &mut Ui, f: &FunctionId, r: &Refusal) {
        use crate::blocks::{CardLook, CardPart, InfoCard};
        use crate::theme::Ink;
        let missing = matches!(r, Refusal::NotFound { .. });
        let safe = crate::words::names_safe(&f.library);
        let message = crate::words::plain(&r.to_string());
        let mut card = InfoCard::new(CardLook::Warn)
            .title(crate::words::CANNOT_SHOW, false)
            .part(CardPart::Text(crate::words::cannot_show(missing), Ink::Fg))
            .part(CardPart::Small(&safe, Ink::Soft))
            .primary(
                crate::words::MEASURE_AGAIN,
                crate::atoms::ButtonKind::Primary,
                None,
            )
            .label(crate::words::CANNOT_SHOW);
        card = if self.own_message {
            card.after(crate::words::OWN_MESSAGE_HIDE, Some(&message))
        } else {
            card.after(crate::words::OWN_MESSAGE, None)
        };
        let out = card.show(ui);
        if out.primary {
            self.measure_asked = true;
        }
        if out.after {
            self.own_message = !self.own_message;
        }
    }

    /// What the person did to the card, applied: an edit made against the revision now (its
    /// refusal kept in the card, what was typed kept), a step skipped, a proposal picked.
    #[allow(clippy::too_many_arguments)]
    fn act(
        &mut self,
        a: StepCardAction,
        steps: &Steps,
        i: usize,
        fill: &FillIn,
        candidate: &Result<Option<Vec<Edit>>, String>,
        result: Option<&FunctionResult>,
        atlas: &mut dyn Atlas,
        sel: &mut Selection,
    ) {
        let s = &steps.steps[i];
        let key = StepKey::of(&steps.function, s);
        let accepted = |view: &Self| -> Accepted {
            if s.kind == "ready" {
                if let Some(b) = model::ready_blocked_by(steps, &view.skipped) {
                    return Accepted::Go(b);
                }
                // ATL-61: refused while the header would write less; the button goes to the
                // step that settles it, and never sends the mark.
                if let Some(w) = model::writes_less(steps) {
                    if w.takes_none {
                        return Accepted::Edits(vec![Edit::NoArguments {
                            function: steps.function.clone(),
                        }]);
                    }
                    return model::settles(steps, w).map_or(Accepted::Nothing, Accepted::Go);
                }
                let open = steps
                    .steps
                    .iter()
                    .position(|x| model::prototype(&x.kind) && model::open(x));
                if let (None, Some(b)) = (&fill.take, open) {
                    return Accepted::Go(b);
                }
            }
            match candidate {
                Ok(Some(edits)) => Accepted::Edits(edits.clone()),
                _ => Accepted::Nothing,
            }
        };
        let skip = |view: &mut Self, sel: &mut Selection| {
            view.skipped.insert(key.clone());
            view.editing = None;
            view.refused = None;
            sel.step = None;
        };
        match a {
            StepCardAction::Accept => match accepted(self) {
                Accepted::Edits(edits) => self.send(edits, &key, result, atlas),
                Accepted::Go(b) => {
                    self.skipped
                        .remove(&StepKey::of(&steps.function, &steps.steps[b]));
                    sel.step = Some(b);
                }
                Accepted::Nothing => {}
            },
            StepCardAction::Secondary => skip(self, sel),
            StepCardAction::Way(k) if k < set_ways(s, fill).len() => {
                // decision-24: the family's name typed as the return type, its source to give.
                let name = set_ways(s, fill)[k].name.clone();
                let e = self.edit_of(&fill.at, s, fill);
                if let Some(t) = e.text.first_mut() {
                    *t = name;
                }
                if self.refused.as_ref().is_some_and(|r| r.at == key) {
                    self.refused = None;
                }
            }
            StepCardAction::Way(k)
                if k == set_ways(s, fill).len() && own_way(s, fill).is_some() =>
            {
                if let Some(own) = own_way(s, fill) {
                    self.own = Some((
                        key.clone(),
                        super::family_panel::FamilyPanel::for_step(own, &steps.name),
                    ));
                }
            }
            // decision-25: a code's name in Sony's image, taken as proposed: one edit.
            StepCardAction::Way(k)
                if k >= error_ways_at(s, fill)
                    && k - error_ways_at(s, fill) < error_ways(s, fill).len() =>
            {
                let edit = error_ways(s, fill)[k - error_ways_at(s, fill)].edit.clone();
                self.send(vec![edit], &key, result, atlas);
            }
            StepCardAction::Way(_) => skip(self, sel),
            StepCardAction::ChangeSource => {
                let e = self.edit_of(&fill.at, s, fill);
                if let Some(c) = &mut e.form {
                    c.toggle();
                }
            }
            StepCardAction::Typed(k, text) => {
                let e = self.edit_of(&fill.at, s, fill);
                if let Some(t) = e.text.get_mut(k) {
                    *t = text;
                }
                if self.refused.as_ref().is_some_and(|r| r.at == key) {
                    self.refused = None;
                }
            }
            StepCardAction::Take(k) => self.take(&steps.function, k, false, atlas),
            StepCardAction::Send(k) => self.take(&steps.function, k, true, atlas),
            StepCardAction::OpenNeeded { side, send, index } => {
                open_needed(atlas, &steps.function, side, send, index, sel);
            }
            StepCardAction::Pick(k) => self.picked = Some((key, k)),
            StepCardAction::Fix(k) => {
                let takes = fill.take.is_some();
                if takes && k == 0 {
                    if let Some(p) = &fill.take {
                        self.editing = None;
                        self.refused = None;
                        self.send(vec![p.edit.clone()], &key, result, atlas);
                    }
                } else {
                    self.editing = None;
                    self.refused = None;
                }
            }
        }
    }

    /// ATL-66.7: the entry of the other platform at `k` of `f`'s sides taken, one command against
    /// the revision now; with `send` (ATL-73), this entry taken there. Refused, the refusal stays
    /// beside that side.
    fn take(&mut self, f: &FunctionId, k: usize, send: bool, atlas: &mut dyn Atlas) {
        let Some(side) = atlas
            .other_sides(atlas.revision(), f)
            .ok()
            .and_then(|s| s.into_iter().nth(k))
        else {
            return;
        };
        let against = atlas.revision();
        let edit = if send {
            Edit::TakeThere {
                function: f.clone(),
                to: side.platform.clone(),
            }
        } else {
            Edit::Take {
                function: f.clone(),
                from: side.platform.clone(),
            }
        };
        match atlas.command(Command { against, edit }) {
            Ok(_) => self.take_refused = None,
            Err(r) => {
                self.take_refused =
                    Some((f.clone(), side.platform, send, crate::words::refusal(&r)));
            }
        }
    }

    /// The card's answer as one command; a refusal keeps what was typed in the card.
    fn send(
        &mut self,
        edits: Vec<Edit>,
        key: &StepKey,
        result: Option<&FunctionResult>,
        atlas: &mut dyn Atlas,
    ) {
        if let Some(r) = result {
            self.before = Some((r.function.clone(), r.header.clone(), r.page.clone()));
        }
        let against = atlas.revision();
        if let Err(r) = atlas.command(Command {
            against,
            edit: Edit::together(edits),
        }) {
            self.refused = Some(CardRefused {
                at: key.clone(),
                why: crate::words::refusal(&r),
                manual: false,
            });
            return;
        }
        self.refused = None;
        self.editing = None;
        self.picked = None;
        self.advance = Some(key.function.clone());
    }

    /// What the card cannot hold yet, under it: FreeBSD's paragraphs for a documentation step, the
    /// pages under SEE ALSO, the values callers pass an argument. The source is the panel's, in
    /// the evidence column (ATL-55.14).
    #[allow(clippy::too_many_arguments)]
    fn material(
        &mut self,
        ui: &mut Ui,
        t: &Tokens,
        atlas: &mut dyn Atlas,
        s: &Step,
        fill: &FillIn,
        status: &mut Option<String>,
        values: &mut crate::views::constants::ValuesRows,
        line: Option<&LineAt>,
    ) {
        // ATL-55.8: on the manual page, SEE ALSO and FreeBSD's pulls are in their sections.
        if self.manual_shown {
            if let (true, Some(p)) = (s.kind == "param", s.position) {
                values.arg(ui, t, atlas, (&fill.at.function, p), status, line);
            }
            return;
        }
        if let Some(see) = &fill.see_also {
            self.see_also(ui, t, atlas, &fill.at.function, see, status);
        }
        if let (true, Some(p)) = (s.kind == "param", s.position) {
            values.arg(ui, t, atlas, (&fill.at.function, p), status, line);
        }
        if !fill.carry.is_empty() {
            match atlas.carry(atlas.revision(), &fill.at.function) {
                Ok(c) => self.carry(ui, t, atlas, &c, fill),
                Err(r) => {
                    crate::views::unread(ui, &r);
                }
            }
        }
    }

    /// Every step, its state, what it holds and who says so; the row clicked.
    fn list(&self, ui: &mut Ui, steps: &Steps, shown: Option<usize>) -> Option<usize> {
        let owned: Vec<(String, String, crate::blocks::RowState, Option<SourceKind>)> = steps
            .steps
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let skipped = self.skipped.contains(&StepKey::of(&steps.function, s));
                let state = model::row_state(s, skipped, shown == Some(i));
                (
                    model::row_label(s),
                    model::row_value(s, state),
                    state,
                    s.origin
                        .filter(|_| s.state == StepState::Done)
                        .map(model::kind_of),
                )
            })
            .collect();
        let rows: Vec<StepRow> = owned
            .iter()
            .map(|(label, value, state, kind)| StepRow {
                label,
                value,
                state: *state,
                kind: *kind,
            })
            .collect();
        StepList::new(&rows).show(ui)
    }

    /// The person's note on the function (`Edit::Note`), at the foot of the steps, at every step
    /// and on a ready function: the note as it is, Write or Edit opening a box of several lines,
    /// kept as one edit (one Undo, saved with the rest). It claims nothing, so it takes no source.
    fn note_ui(&mut self, ui: &mut Ui, t: &Tokens, atlas: &mut dyn Atlas, f: &FunctionId) {
        use crate::atoms::{Button, ButtonKind};
        use crate::words::notes as w;
        let c = &t.colour;
        let rev = atlas.revision();
        let now = atlas
            .notes(rev, Some(&f.library))
            .ok()
            .and_then(|all| all.into_iter().find(|n| n.function == *f))
            .map(|n| n.note);
        let small = |text: &str, colour| {
            RichText::new(text.to_string())
                .font(t.font(t.text.small))
                .color(colour)
        };
        let (mut open, mut cancel, mut keep) = (false, false, None);
        ui.label(small(w::HEADING, c.muted));
        match &mut self.note {
            Some(text) => {
                crate::blocks::TextArea::new(egui::Id::new(("function-note", f)), w::FIELD, 3)
                    .show(ui, text);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = t.space.gap;
                    if ui
                        .add(Button::new(w::KEEP, ButtonKind::Primary).small())
                        .clicked()
                    {
                        keep = Some(text.clone());
                    }
                    if ui
                        .add(Button::new(w::CANCEL, ButtonKind::Secondary).small())
                        .clicked()
                    {
                        cancel = true;
                    }
                });
                ui.label(small(w::UNDER, c.soft));
            }
            None => {
                match &now {
                    Some(n) => ui.label(RichText::new(n).font(t.font(t.text.body)).color(c.fg)),
                    None => ui.label(small(w::NONE, c.soft)),
                };
                let label = if now.is_some() { w::EDIT } else { w::WRITE };
                if ui
                    .add(Button::new(label, ButtonKind::Secondary).small())
                    .clicked()
                {
                    open = true;
                }
            }
        }
        if let Some(why) = &self.note_refused {
            refused(ui, why);
        }
        if open {
            self.note = Some(now.unwrap_or_default());
            self.note_refused = None;
        }
        if cancel {
            self.note = None;
            self.note_refused = None;
        }
        if let Some(text) = keep {
            let e = Edit::Note {
                function: f.clone(),
                text,
            };
            match run(atlas, e) {
                Ok(_) => {
                    self.note = None;
                    self.note_refused = None;
                }
                Err(r) => self.note_refused = Some(crate::words::refusal(&r)),
            }
        }
    }

    /// The pages under SEE ALSO, each removable, and those proposed beyond the card's, each
    /// added. A reference between pages, it takes no source. ATL-55.13: drawn with the atoms, the
    /// pages as the manual page names them.
    fn see_also(
        &mut self,
        ui: &mut Ui,
        t: &Tokens,
        atlas: &mut dyn Atlas,
        function: &FunctionId,
        s: &SeeAlsoChoice,
        _status: &mut Option<String>,
    ) {
        use crate::atoms::{Button, ButtonKind};
        let c = &t.colour;
        let small = |text: &str, colour| {
            RichText::new(text.to_string())
                .font(t.font(t.text.small))
                .color(colour)
        };
        let mut edit = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = t.space.gap;
            ui.label(small("SEE ALSO lists", c.muted));
            if s.listed.is_empty() {
                ui.label(small("no page yet", c.muted));
            }
            for page in &s.listed {
                ui.label(
                    RichText::new(page)
                        .font(t.font(t.text.code))
                        .color(c.bright),
                );
                let remove = format!("Remove {page}");
                if ui
                    .add(Button::new(&remove, ButtonKind::Secondary).small())
                    .clicked()
                {
                    edit = Some((page.clone(), false));
                }
            }
        });
        if s.proposed.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = t.space.gap;
                ui.label(small("also proposed", c.muted));
                for page in s.proposed.iter().skip(1) {
                    let add = format!("Add {page}");
                    if ui
                        .add(Button::new(&add, ButtonKind::Proposal).small())
                        .clicked()
                    {
                        edit = Some((page.clone(), true));
                    }
                }
            });
        }
        if let Some(why) = self.carry_refused.get("see_also") {
            refused(ui, why);
        }
        if let Some((page, listed)) = edit {
            let e = Edit::SeeAlso {
                function: function.clone(),
                page,
                listed,
            };
            match run(atlas, e) {
                Ok(_) => {
                    self.carry_refused.remove("see_also");
                }
                Err(r) => {
                    self.carry_refused
                        .insert("see_also".into(), crate::words::refusal(&r));
                }
            }
        }
    }

    /// FreeBSD's sections the step may pull, paragraph by paragraph: the material of the
    /// description and errors steps while the code is the material (the manual page is the
    /// material column's otherwise, stage 6). ATL-55.13: drawn with the atoms, each paragraph in
    /// a sunken box as the board's page text.
    fn carry(
        &mut self,
        ui: &mut Ui,
        t: &Tokens,
        atlas: &mut dyn Atlas,
        c: &CarryView,
        fill: &FillIn,
    ) {
        use crate::atoms::{Button, ButtonKind, Check};
        let k = &t.colour;
        let small = |text: &str, colour| {
            RichText::new(text.to_string())
                .font(t.font(t.text.small))
                .color(colour)
        };
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = t.space.gap;
            ui.label(
                RichText::new("FreeBSD's page")
                    .font(t.bold_in(ui.ctx(), t.text.body))
                    .color(k.bright),
            );
            ui.label(small(
                "a section pulled from it is marked FreeBSD's, under its licence",
                k.muted,
            ));
        });
        let matched = c
            .matched
            .as_deref()
            .map(crate::words::plain)
            .unwrap_or_else(|| "no page is matched".into());
        ui.add(egui::Label::new(small(&matched, k.soft)).wrap());
        if let Some(m) = &c.missing {
            ui.add(egui::Label::new(small(&crate::words::plain(m), k.red_soft)).wrap());
        }
        let mut edits = Vec::new();
        for s in c
            .sections
            .iter()
            .filter(|s| fill.carry.contains(&s.section))
        {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = t.space.gap;
                ui.label(
                    RichText::new(format!("pull {}", s.title))
                        .font(t.font(t.text.body))
                        .color(k.bright),
                );
                let (words, colour) = if s.carried {
                    ("pulled", k.green)
                } else {
                    ("not pulled", k.muted)
                };
                ui.label(small(words, colour));
                let label = if s.carried {
                    format!("Drop {}", s.title)
                } else {
                    format!("Pull {}", s.title)
                };
                let kind = if s.carried {
                    ButtonKind::Secondary
                } else {
                    ButtonKind::Proposal
                };
                if ui.add(Button::new(&label, kind).small()).clicked() {
                    edits.push((
                        s.title.clone(),
                        Edit::Carry {
                            function: c.function.clone(),
                            section: s.section,
                            carried: !s.carried,
                            chosen: None,
                        },
                    ));
                }
            });
            for r in &s.refused {
                ui.add(egui::Label::new(small(&crate::words::plain(r), k.red_soft)).wrap());
            }
            if let Some(r) = self.carry_refused.get(&s.title) {
                refused(ui, r);
            }
            for (n, p) in s.paragraphs.iter().enumerate() {
                let key = format!("{}/{}", s.title, p.id);
                let mut ticked = p.ticked;
                let label = if p.default {
                    format!("¶{} {} default", n + 1, s.title)
                } else {
                    format!("¶{} {} names {}", n + 1, s.title, p.lacking.join(", "))
                };
                if ui.add(Check::new(&mut ticked, &label)).changed() {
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
                if let Some(r) = &p.refused {
                    ui.add(egui::Label::new(small(&crate::words::plain(r), k.red_soft)).wrap());
                }
                if let Some(r) = self.carry_refused.get(&key) {
                    refused(ui, r);
                }
                egui::Frame::new()
                    .fill(k.sunken)
                    .corner_radius(f32::from(t.radius.frame))
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(
                            egui::Label::new(
                                RichText::new(p.rendered.join("\n"))
                                    .font(t.font(t.text.small))
                                    .color(if p.ticked { k.fg } else { k.muted }),
                            )
                            .wrap(),
                        );
                    });
            }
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

/// Whether the step is one the tool cannot finish (board `NoMeasurement`, rule 4): the argument
/// count, a measurement of it still open that nothing can still make, or the float or stack count
/// its callers bound only from above (ATL-78 follow-up: a person's count settles it), and no page
/// proposing it.
/// The families of names the return type step offers as types (decision-24): the library's, on a
/// return type step the tool can go on with; none on any other.
fn set_ways<'f>(s: &Step, fill: &'f FillIn) -> &'f [atlas_api::SetType] {
    if s.kind == "returns" && s.state != StepState::Waiting && fill.form {
        &fill.types
    } else {
        &[]
    }
}

/// ATL-85: what a type of its own made from the step is filled with, on the return type step and
/// an argument's the tool can go on with; none on any other.
fn own_way<'f>(s: &Step, fill: &'f FillIn) -> Option<&'f atlas_api::OwnType> {
    (matches!(s.kind.as_str(), "returns" | "param") && s.state != StepState::Waiting && fill.form)
        .then_some(fill.own.as_ref())
        .flatten()
}

/// decision-25: the names Sony's image gives the error codes the function returns or lists, on
/// the errors step and the return type step; none on any other.
fn error_ways<'f>(s: &Step, fill: &'f FillIn) -> &'f [atlas_api::ErrorNameProposal] {
    if matches!(s.kind.as_str(), "returns" | "errors") {
        &fill.error_names
    } else {
        &[]
    }
}

/// Where [`error_ways`] begin among the card's ways: after the families and a type of its own.
fn error_ways_at(s: &Step, fill: &FillIn) -> usize {
    set_ways(s, fill).len() + usize::from(own_way(s, fill).is_some())
}

fn no_measurement(s: &Step, fill: &FillIn) -> bool {
    s.kind == "arity"
        && s.state != StepState::Waiting
        && s.state != StepState::Done
        && s.open.iter().any(|o| {
            !o.person
                || matches!(
                    o.element,
                    atlas_api::Element::MostFloat | atlas_api::Element::MostStack
                )
        })
        && fill.take.is_none()
}

/// The parts a step's card sets, from its form: a name, a type, a count, a text; an error's code
/// and text are one part of two inputs. Those the card does not set (the FreeBSD page matched, an
/// error already listed) are left to the material under it.
/// The parts a step's card sets, each with where its inputs start and how many it has (ATL-55.8:
/// the manual page types into them too).
pub(crate) fn slots_of(s: &Step, fill: &FillIn) -> Vec<(FieldOf, usize, usize)> {
    slots(s, fill)
        .into_iter()
        .map(|x| (x.of, x.at, x.labels.len()))
        .collect()
}

fn slots(s: &Step, fill: &FillIn) -> Vec<Slot> {
    let mut out = Vec::new();
    let mut at = 0;
    let mut push = |of: FieldOf, labels: Vec<String>, value: Vec<String>| {
        let n = labels.len();
        out.push(Slot {
            of,
            labels,
            value,
            at,
        });
        at += n;
    };
    if s.kind == "see_also" {
        push(
            FieldOf::FreebsdPage,
            vec!["page".into()],
            vec![String::new()],
        );
        return out;
    }
    for f in &fill.fields {
        match &f.of {
            FieldOf::Error if f.value.is_empty() => push(
                FieldOf::Error,
                vec!["error".into(), "when".into()],
                vec![String::new(), String::new()],
            ),
            FieldOf::Error | FieldOf::FreebsdPage => {}
            of => push(of.clone(), vec![field_label(f)], f.value.clone()),
        }
    }
    out
}

/// A field's label in the card: short, as the boards label their inputs.
fn field_label(f: &FillField) -> String {
    match &f.of {
        FieldOf::Name => "name".into(),
        FieldOf::Returns => "type".into(),
        FieldOf::Param { part, .. } => match part {
            atlas_api::Part::Name => "name".into(),
            atlas_api::Part::Type => "type".into(),
        },
        FieldOf::Doc { .. } => "text".into(),
        FieldOf::ReturnsDoc => "returns".into(),
        FieldOf::Arity => "count".into(),
        _ => crate::words::plain(&f.label),
    }
}

/// An argument's proposals, best first: each suggestion with its type, and the name its flow
/// proposes where none of them is it; each with who proposes it, where from, and the one edit
/// that takes it.
fn choices_of(fill: &FillIn) -> Vec<(String, SourceKind, String, Edit)> {
    let Some(index) = fill.fields.iter().find_map(|x| match x.of {
        FieldOf::Param { index, .. } => Some(index),
        _ => None,
    }) else {
        return Vec::new();
    };
    let f = &fill.at.function;
    let mut out: Vec<(String, SourceKind, String, Edit)> = fill
        .suggestions
        .iter()
        .map(|x| {
            let value = match &x.ty {
                Some(ty) => atlas_api::declared(ty, &x.name),
                None => x.name.clone(),
            };
            (
                value,
                model::kind_of(x.origin),
                if x.by.is_empty() {
                    crate::words::plain(&x.from.join("; "))
                } else {
                    crate::words::by_list(&x.by)
                },
                Edit::TakeSuggestion {
                    function: f.clone(),
                    index,
                    rank: x.rank,
                },
            )
        })
        .collect();
    if let Some(name) = fill
        .flow
        .as_ref()
        .filter(|n| !fill.suggestions.iter().any(|x| x.name == **n))
    {
        out.push((
            name.clone(),
            SourceKind::Measured,
            "where the argument goes, written out as its source".into(),
            Edit::AcceptFlow {
                function: f.clone(),
                index,
            },
        ));
    }
    out
}

/// The source the argument's entry holds its name by.
fn held_source(fill: &FillIn) -> Option<&atlas_api::Cited> {
    fill.fields
        .iter()
        .find(|x| {
            matches!(
                x.of,
                FieldOf::Param {
                    part: atlas_api::Part::Name,
                    ..
                }
            )
        })
        .filter(|x| !x.unsourced)
        .and_then(|x| x.source.as_ref())
}

/// Whether an argument's proposals disagree, and are picked from (board StepVariants).
fn disagree(fill: &FillIn) -> bool {
    choices_of(fill).len() > 1
        && (fill.suggestions.iter().any(|x| x.conflict) || fill.flow.is_some())
}

/// Which of [`choices_of`] the argument's entry holds already, sourced: its name, and its type
/// where the choice gives one. Taken again it changes nothing, and a step still waiting on a
/// measurement (the size of what the argument points to) is shown again after it was taken.
fn held_choice(fill: &FillIn) -> Option<usize> {
    let part = |p: atlas_api::Part| {
        fill.fields
            .iter()
            .find(|x| matches!(x.of, FieldOf::Param { part, .. } if part == p))
            .filter(|x| x.source.is_some() && !x.unsourced)
            .and_then(|x| x.value.first())
            .map(|v| v.trim())
    };
    let name = part(atlas_api::Part::Name)?;
    let ty = part(atlas_api::Part::Type);
    let flow = fill
        .flow
        .as_deref()
        .filter(|n| !fill.suggestions.iter().any(|x| x.name == *n));
    fill.suggestions
        .iter()
        .map(|x| x.name == name && x.ty.as_deref().is_none_or(|t| Some(t.trim()) == ty))
        .chain(flow.map(|n| n == name))
        .position(|held| held)
}

/// The card drawn from what it is made of; what the person did.
pub(crate) fn draw(ui: &mut Ui, c: &Card, id: egui::Id) -> Option<StepCardAction> {
    let choices: Vec<Choice> = match &c.proposal {
        CardProposal::Pick(list, _) => list
            .iter()
            .map(|(value, kind, text, recommended)| Choice {
                value,
                kind: *kind,
                text,
                recommended: *recommended,
            })
            .collect(),
        _ => Vec::new(),
    };
    let proposal = match &c.proposal {
        CardProposal::No => None,
        CardProposal::None(why) => Some(Proposal::None(why)),
        CardProposal::One(v) => Some(Proposal::One(v)),
        CardProposal::Pick(_, at) => Some(Proposal::Pick(&choices, *at)),
    };
    let notes: Vec<&str> = c.notes.iter().map(String::as_str).collect();
    let inputs: Vec<Input> = c
        .inputs
        .iter()
        .map(|(label, value, refusal)| Input {
            label,
            value,
            refusal: refusal.as_deref(),
        })
        .collect();
    let lines: Vec<(Mark, &str)> = c
        .preview
        .as_ref()
        .map(|(_, l, _)| l.iter().map(|(m, t)| (*m, t.as_str())).collect())
        .unwrap_or_default();
    let page: Vec<(Mark, &crate::blocks::Prose)> =
        c.preview_page.iter().map(|(m, b)| (*m, b)).collect();
    let said = [
        "What you typed stays in the field.",
        "The result is unchanged.",
        "Nothing was saved.",
    ];
    let fixes: Vec<&str> = c
        .refusal
        .as_ref()
        .map(|(_, _, f)| f.iter().map(String::as_str).collect())
        .unwrap_or_default();
    let ways: Vec<Way> = c
        .ways
        .iter()
        .map(|(title, kind, text, button, enabled)| Way {
            title,
            kind: *kind,
            text,
            button,
            enabled: *enabled,
        })
        .collect();
    let sides: Vec<crate::blocks::Side> = c
        .sides
        .iter()
        .map(|(s, refused)| crate::blocks::Side {
            platform: &s.label,
            words: &s.words,
            differs: s.differs,
            facts: &s.facts,
            code: s.code.as_deref(),
            take: s.take.as_ref().map(|t| crate::blocks::SideTake {
                holds: &t.holds,
                button: t.button.as_deref(),
                replaces: t.replaces,
                note: t.note.as_deref(),
                refusal: refused
                    .as_ref()
                    .filter(|(send, _)| !send)
                    .map(|(_, w)| w.as_str()),
                waits: t.waits,
                opens: &t.opens,
            }),
            send: s.send.as_ref().map(|t| crate::blocks::SideTake {
                holds: &t.holds,
                button: t.button.as_deref(),
                replaces: false,
                note: t.note.as_deref(),
                refusal: refused
                    .as_ref()
                    .filter(|(send, _)| *send)
                    .map(|(_, w)| w.as_str()),
                waits: t.waits,
                opens: &t.opens,
            }),
        })
        .collect();
    let mut card = StepCard::new(&c.kicker, &c.question, &c.reason)
        .notes(&notes)
        .sides(&sides)
        .source(
            c.source
                .as_ref()
                .map(|(kind, text, required, change)| Source {
                    kind: *kind,
                    text,
                    required: *required,
                    change: *change,
                }),
        )
        .source_button(
            if c.source
                .as_ref()
                .is_some_and(|(kind, _, required, _)| kind.is_none() && *required)
            {
                "Add a source"
            } else {
                "change"
            },
        )
        .inputs(&c.input_title, &inputs)
        .preview(c.preview.as_ref().map(|(title, _, note)| Preview {
            title,
            lines: &lines,
            page: &page,
            note: note.as_deref(),
        }))
        .refusal(c.refusal.as_ref().map(|(why, title, _)| CardRefusal {
            title,
            why,
            said: &said,
            fixes: &fixes,
        }))
        .ways(&ways)
        .secondary(c.secondary.as_deref())
        .footnote(c.footnote.as_deref())
        .pick_note(c.pick_note.as_deref())
        .input_note(c.input_note.as_deref())
        .tone(c.tone);
    if let Some(p) = proposal {
        card = card.proposal(p);
    }
    if let Some((label, why)) = &c.primary {
        card = card.primary(Primary {
            label,
            why_not: why.as_deref(),
        });
    }
    card.show(ui, id)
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

/// The words of the line that says what the header carries (ATL-54): `= header: …` where it is
/// the declaration the names entry writes, `≠ header: …` where it is not, C's spelling and C++'s
/// where they differ.
pub fn in_header_text(h: &InHeader) -> String {
    let mark = if h.differs.is_some() { '≠' } else { '=' };
    match &h.cxx {
        Some(cxx) => format!("{mark} header: {} in C, {cxx} in C++", h.c),
        None => format!("{mark} header: {}", h.c),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_fake::Fake;

    /// Reused names keep their source badge on both cards. Controls: Sony's name is
    /// measured, and a person's reading says "you".
    #[test]
    fn error_name_cards_badge_the_proposals_source() {
        let atlas = Fake::tiny();
        let (at, fill) = atlas
            .recording()
            .function_views
            .fill_ins
            .iter()
            .find_map(|(at, fill)| {
                fill.as_ref()
                    .ok()
                    .filter(|f| !f.error_names.is_empty())
                    .map(|f| (at, f))
            })
            .expect("an error-name proposal");
        let steps = atlas.steps(atlas.revision(), &at.function).unwrap();
        let sony = match &fill.error_names[0].edit {
            Edit::ErrorName { source, .. } => source.clone(),
            _ => panic!("an error-name edit"),
        };
        for (source, badge, words) in [
            (
                atlas_api::Source::ModelReading {
                    model: "example/model".into(),
                    image: "synthetic.sprx".into(),
                    at: "0x10".into(),
                    insn: "mov eax, 1".into(),
                },
                SourceKind::Model,
                "model",
            ),
            (
                atlas_api::Source::Reading {
                    corpus: None,
                    image: "synthetic.sprx".into(),
                    at: "0x10".into(),
                },
                SourceKind::You,
                "you",
            ),
            (sony, SourceKind::Measured, "measured"),
        ] {
            let mut fill = fill.clone();
            fill.error_names.truncate(1);
            let Edit::ErrorName {
                source: proposal_source,
                ..
            } = &mut fill.error_names[0].edit
            else {
                panic!("an error-name edit");
            };
            *proposal_source = source;
            let title = crate::words::error_name_way(&fill.error_names[0]).0;
            for kind in ["returns", "errors"] {
                let (i, step) = steps
                    .steps
                    .iter()
                    .enumerate()
                    .find(|(_, s)| s.kind == kind)
                    .expect("both steps exist");
                let card = FunctionView::default().card(
                    &steps,
                    i,
                    step,
                    &fill,
                    &Ok(None),
                    None,
                    None,
                    &[],
                    None,
                );
                let way = card
                    .ways
                    .iter()
                    .find(|w| w.0 == title)
                    .expect("the proposal's card");
                assert_eq!(way.1, Some(badge), "{kind}: {}", way.2);
                assert_eq!(way.1.unwrap().words(), words);
            }
        }
    }

    /// ATL-59.9: the StepCard sends its whole answer once. Control: removing the second
    /// recorded answer leaves the first field unchanged and keeps the refusal in this card.
    #[test]
    fn the_card_sends_its_answer_as_one_command() {
        let mut atlas = Fake::tiny();
        let edits = atlas
            .recording()
            .commands
            .iter()
            .find_map(|(e, r)| match e {
                Edit::Batch { edits } if r.is_ok() => Some(edits.clone()),
                _ => None,
            })
            .expect("a recorded answer with two fields");
        let key = StepKey {
            function: edits[0].function().expect("a parameter").clone(),
            kind: "param".into(),
            position: Some(0),
        };
        let before = atlas
            .declaration(atlas.revision(), &key.function)
            .expect("before");
        let rev = atlas.revision();
        let mut card = FunctionView::default();
        card.send(edits.clone(), &key, None, &mut atlas);
        assert!(card.refused.is_none());
        assert_eq!(rev.0 + 1, atlas.revision().0);
        assert_eq!(
            1,
            atlas.history(atlas.revision()).expect("history").undo.len()
        );
        run(&mut atlas, Edit::Undo).expect("undo the answer");
        assert_eq!(
            before,
            atlas
                .declaration(atlas.revision(), &key.function)
                .expect("both undone")
        );

        let mut recording = Fake::tiny().recording().clone();
        recording.commands.retain(|(e, _)| *e != edits[1]);
        let mut refused = Fake::new(recording);
        let rev = refused.revision();
        card.send(edits, &key, None, &mut refused);
        assert!(card.refused.as_ref().is_some_and(|r| r.at == key));
        assert_eq!(rev, refused.revision());
        assert_eq!(
            before,
            refused
                .declaration(rev, &key.function)
                .expect("neither applied")
        );
    }
}
