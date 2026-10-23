//! StepCard (boards `Main`, `StepVariants`, `NoMeasurement`, `Refused`, `Unnamed`; rules 2, 3, 4,
//! 5): exactly one next step. A plain question, the proposal or the box that says there is none
//! (or two sources to pick from), why, who says so, what the result gets after this answer before
//! it is accepted, an optional "or type your own", a refusal in place, the ways on where the tool
//! cannot finish the step, and one primary button bound to Enter with a secondary beside it. It
//! takes plain data and returns what the person did; it applies nothing.

use egui::{Id, RichText, Ui, WidgetInfo, WidgetType};

use super::super::atoms::{Button, ButtonKind, DiffLine, Field, FieldAction, KeyHint, Mark, Tag};
use crate::theme::{SourceKind, Tokens};

/// What a note the tool measured starts with: the card draws it as the measured kind's word.
pub const MEASURED: &str = "measured: ";

/// The accessible name of "or type your own"'s one field, where it has no label of its own.
pub const OWN: &str = "your own answer";

/// The label the card is found by: `next step: <question>`.
pub fn label(question: &str) -> String {
    format!("next step: {question}")
}

/// What is proposed.
#[derive(Clone, Copy, Debug)]
pub enum Proposal<'a> {
    /// No proposal: the box says so, and why.
    None(&'a str),
    /// One value.
    One(&'a str),
    /// Several, one picked: two sources that disagree, the recommended one first.
    Pick(&'a [Choice<'a>], usize),
}

/// One of several proposals: the value, who says it, and from where.
#[derive(Clone, Copy, Debug)]
pub struct Choice<'a> {
    pub value: &'a str,
    pub kind: SourceKind,
    pub text: &'a str,
    pub recommended: bool,
}

/// Who says so: the kind, as a word, and what it is; or that a source is required here and
/// there is none yet.
#[derive(Clone, Copy, Debug)]
pub struct Source<'a> {
    pub kind: Option<SourceKind>,
    pub text: &'a str,
    /// The answer reaches a header: a source is required.
    pub required: bool,
    /// The person may change it ("change").
    pub change: bool,
}

/// What the result gets after this answer (rule 2): its title and its lines, or a note where it
/// does not change.
#[derive(Clone, Copy, Debug)]
pub struct Preview<'a> {
    pub title: &'a str,
    pub lines: &'a [(Mark, &'a str)],
    /// A manual page's blocks taken away, put in or changed, as mandoc lays them out: drawn in
    /// the place of the lines.
    pub page: &'a [(Mark, &'a super::Prose)],
    pub note: Option<&'a str>,
}

/// One field of "or type your own": its label, its value, and its refusal in place.
#[derive(Clone, Copy, Debug)]
pub struct Input<'a> {
    pub label: &'a str,
    pub value: &'a str,
    pub refusal: Option<&'a str>,
}

/// An edit refused (board `Refused`): what was refused, why, what the person can rely on (the
/// typed value stays, the result is unchanged, nothing is saved) and the fixes as buttons.
#[derive(Clone, Copy, Debug)]
pub struct Refusal<'a> {
    pub title: &'a str,
    pub why: &'a str,
    pub said: &'a [&'a str],
    pub fixes: &'a [&'a str],
}

/// A way on where the tool cannot finish the step (board `NoMeasurement`, rule 4): its title,
/// who would settle it, what it does, and its button.
#[derive(Clone, Copy, Debug)]
pub struct Way<'a> {
    pub title: &'a str,
    pub kind: Option<SourceKind>,
    pub text: &'a str,
    pub button: &'a str,
    pub enabled: bool,
}

/// A button: its label, and why it cannot be pressed where it cannot.
#[derive(Clone, Copy, Debug)]
pub struct Primary<'a> {
    pub label: &'a str,
    pub why_not: Option<&'a str>,
}

/// What the person did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StepCardAction {
    /// The primary button, or Enter.
    Accept,
    Secondary,
    /// "change" beside the source.
    ChangeSource,
    /// Field `index` of "or type your own" now holds this text.
    Typed(usize, String),
    /// Proposal `index` of several picked.
    Pick(usize),
    /// Fix `index` of the refusal chosen.
    Fix(usize),
    /// Way on `index` chosen.
    Way(usize),
    /// ATL-66.7: the entry of the other platform at `index` of the sides taken.
    Take(usize),
    /// ATL-73: this platform's entry taken into the platform at `index` of the sides.
    Send(usize),
    /// ATL-73: the function a take waits on at `index`, of the side at `side` (`send`: of its take
    /// there), opened.
    OpenNeeded {
        side: usize,
        send: bool,
        index: usize,
    },
}

/// ATL-66.5 (decision-20): the function on another platform the project holds, as the card shows
/// it: the platform and its firmware, how it stands there in words, the ink that says whether it
/// differs, and each fact that differs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Side<'a> {
    pub platform: &'a str,
    pub words: &'a str,
    pub differs: bool,
    pub facts: &'a [String],
    /// ATL-100.7 (decision-31 point 7): its code there against its code here, in words.
    pub code: Option<&'a str>,
    /// ATL-66.7: what its entry there offers to take, where it offers any.
    pub take: Option<SideTake<'a>>,
    /// ATL-73: this platform's entry offered to take there, where it is.
    pub send: Option<SideTake<'a>>,
}

/// ATL-66.7 (decision-20): the entry of the function on another platform, taken in one step:
/// what it holds, the button that takes it (none once taken), whether taking it replaces this
/// platform's own, a note, and the refusal of a take in place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SideTake<'a> {
    pub holds: &'a str,
    pub button: Option<&'a str>,
    pub replaces: bool,
    pub note: Option<&'a str>,
    pub refusal: Option<&'a str>,
    /// ATL-73: it waits on functions not declared there yet: the button cannot be pressed.
    pub waits: bool,
    /// ATL-73: a button for each function it waits on that can be opened.
    pub opens: &'a [String],
}

/// ATL-73: what was pressed of a [`SideTake`]: its button, or the button opening the function at
/// that index of its `opens`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SideTaken {
    Take,
    Open(usize),
}

/// The card's tone: the next step, a step that cannot go on yet, or nothing left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Next,
    Blocked,
    Done,
}

#[derive(Clone, Debug)]
pub struct StepCard<'a> {
    kicker: &'a str,
    question: &'a str,
    proposal: Option<Proposal<'a>>,
    reason: &'a str,
    notes: &'a [&'a str],
    /// ATL-66.5: the function's side on each other platform the project holds.
    sides: &'a [Side<'a>],
    source: Option<Source<'a>>,
    source_button: &'a str,
    inputs: &'a [Input<'a>],
    input_title: &'a str,
    preview: Option<Preview<'a>>,
    refusal: Option<Refusal<'a>>,
    ways: &'a [Way<'a>],
    primary: Option<Primary<'a>>,
    hint: &'a str,
    secondary: Option<&'a str>,
    footnote: Option<&'a str>,
    /// Under several proposals: why the first is recommended (board `StepVariants`).
    pick_note: Option<&'a str>,
    /// Under the fields' title: what typing them says (board `NoMeasurement`'s own reading).
    input_note: Option<&'a str>,
    tone: Tone,
}

impl<'a> StepCard<'a> {
    /// A card headed `kicker` ("Next step 5 of 9") asking `question`, `reason` under it.
    pub fn new(kicker: &'a str, question: &'a str, reason: &'a str) -> StepCard<'a> {
        StepCard {
            kicker,
            question,
            proposal: None,
            reason,
            notes: &[],
            sides: &[],
            source: None,
            source_button: "change",
            inputs: &[],
            input_title: "or type your own",
            preview: None,
            refusal: None,
            ways: &[],
            primary: None,
            hint: "Enter",
            secondary: None,
            footnote: None,
            pick_note: None,
            input_note: None,
            tone: Tone::Next,
        }
    }

    pub fn proposal(mut self, p: Proposal<'a>) -> StepCard<'a> {
        self.proposal = Some(p);
        self
    }

    /// Lines of what is measured or known, under why ("measured: the code uses 4 bytes of it").
    pub fn notes(mut self, notes: &'a [&'a str]) -> StepCard<'a> {
        self.notes = notes;
        self
    }

    /// ATL-66.5: the function on the other platforms, under the notes.
    pub fn sides(mut self, sides: &'a [Side<'a>]) -> StepCard<'a> {
        self.sides = sides;
        self
    }

    pub fn source(mut self, s: Option<Source<'a>>) -> StepCard<'a> {
        self.source = s;
        self
    }

    /// The action beside the source: adding one, where none was found, or changing it.
    pub fn source_button(mut self, label: &'a str) -> StepCard<'a> {
        self.source_button = label;
        self
    }

    /// "or type your own", or the fields the answer is typed into where nothing is proposed.
    pub fn inputs(mut self, title: &'a str, inputs: &'a [Input<'a>]) -> StepCard<'a> {
        self.input_title = title;
        self.inputs = inputs;
        self
    }

    pub fn preview(mut self, p: Option<Preview<'a>>) -> StepCard<'a> {
        self.preview = p;
        self
    }

    pub fn refusal(mut self, r: Option<Refusal<'a>>) -> StepCard<'a> {
        self.refusal = r;
        self
    }

    pub fn ways(mut self, ways: &'a [Way<'a>]) -> StepCard<'a> {
        self.ways = ways;
        self
    }

    /// The one primary button, bound to Enter; `hint` says what it rests on beside the key.
    pub fn primary(mut self, p: Primary<'a>) -> StepCard<'a> {
        self.primary = Some(p);
        self
    }

    pub fn hint(mut self, hint: &'a str) -> StepCard<'a> {
        self.hint = hint;
        self
    }

    pub fn secondary(mut self, label: Option<&'a str>) -> StepCard<'a> {
        self.secondary = label;
        self
    }

    /// Why the first of several proposals is recommended, under them.
    pub fn pick_note(mut self, n: Option<&'a str>) -> StepCard<'a> {
        self.pick_note = n;
        self
    }

    /// What the fields typed say, under their title.
    pub fn input_note(mut self, n: Option<&'a str>) -> StepCard<'a> {
        self.input_note = n;
        self
    }

    pub fn footnote(mut self, f: Option<&'a str>) -> StepCard<'a> {
        self.footnote = f;
        self
    }

    pub fn tone(mut self, t: Tone) -> StepCard<'a> {
        self.tone = t;
        self
    }

    /// Drawn the width of `ui`, its typed text kept under `id`; what the person did. Enter
    /// accepts where no text field has focus and the primary can be pressed; Enter in a field of
    /// the card accepts too.
    pub fn show(mut self, ui: &mut Ui, id: Id) -> Option<StepCardAction> {
        // Each proposed choice carries its source. A typed edit still has its own refusal.
        if let (Some(p), Some(s)) = (
            &mut self.primary,
            self.source.filter(|s| {
                s.required
                    && s.kind.is_none()
                    && !matches!(self.proposal, Some(Proposal::Pick(_, _)))
            }),
        ) {
            p.why_not = p.why_not.or(Some(if s.text.is_empty() {
                "Add a source first"
            } else {
                s.text
            }));
        }
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let mut action = None;
        let (fill, line) = match self.tone {
            Tone::Next => (c.raised, c.teal_line),
            Tone::Blocked => (c.raised, c.amber_line),
            Tone::Done => (c.green_fill, c.green_line),
        };
        let enabled = self.primary.is_some_and(|p| p.why_not.is_none());
        let r = egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, line))
            .corner_radius(f32::from(t.radius.card))
            .inner_margin(egui::Margin::same(t.space.card as i8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = egui::vec2(t.space.gap, t.space.card_gap);
                let kicker_colour = match self.tone {
                    Tone::Next => c.teal,
                    Tone::Blocked => c.amber,
                    Tone::Done => c.green,
                };
                ui.label(
                    RichText::new(self.kicker)
                        .font(t.font(t.text.small))
                        .color(kicker_colour),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(self.question)
                            .font(t.bold_in(ui.ctx(), t.text.heading))
                            .color(c.bright),
                    )
                    .wrap(),
                );
                if let Some(p) = self.proposal {
                    if let Some(a) = proposal(ui, &t, p) {
                        action = Some(a);
                    }
                }
                if let Some(n) = self.pick_note {
                    ui.add(
                        egui::Label::new(RichText::new(n).font(t.font(t.text.small)).color(c.soft))
                            .wrap(),
                    );
                }
                if !self.reason.is_empty() {
                    ui.add(
                        egui::Label::new(
                            RichText::new(self.reason)
                                .font(t.font(t.text.body))
                                .color(c.soft),
                        )
                        .wrap(),
                    );
                }
                // A note the tool measured says so as its kind's word (board `StepVariants`).
                for n in self.notes {
                    match n.strip_prefix(MEASURED) {
                        Some(rest) => {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = t.space.small;
                                let kind = SourceKind::Measured;
                                ui.label(
                                    RichText::new(kind.words())
                                        .font(t.font(t.text.small))
                                        .color(t.tone(t.source(kind).tone)),
                                );
                                ui.label(
                                    RichText::new(rest)
                                        .font(t.font(t.text.small))
                                        .color(c.muted),
                                );
                            });
                        }
                        None => {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(*n).font(t.font(t.text.small)).color(c.muted),
                                )
                                .wrap(),
                            );
                        }
                    }
                }
                for (k, s) in self.sides.iter().enumerate() {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = t.space.small;
                        ui.label(
                            RichText::new(s.platform)
                                .font(t.bold_in(ui.ctx(), t.text.small))
                                .color(c.blue),
                        );
                        let ink = if s.differs { c.amber } else { c.muted };
                        ui.label(RichText::new(s.words).font(t.font(t.text.small)).color(ink));
                    });
                    for f in s.facts {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("  {f}"))
                                    .font(t.font(t.text.small))
                                    .color(c.amber),
                            )
                            .wrap(),
                        );
                    }
                    if let Some(code) = s.code {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("  {code}"))
                                    .font(t.font(t.text.small))
                                    .color(c.soft),
                            )
                            .wrap(),
                        );
                    }
                    for (send, tk) in [(false, &s.take), (true, &s.send)] {
                        let Some(tk) = tk else { continue };
                        match side_take(ui, &t, tk) {
                            Some(SideTaken::Take) if send => {
                                action = Some(StepCardAction::Send(k));
                            }
                            Some(SideTaken::Take) => action = Some(StepCardAction::Take(k)),
                            Some(SideTaken::Open(index)) => {
                                action = Some(StepCardAction::OpenNeeded {
                                    side: k,
                                    send,
                                    index,
                                });
                            }
                            None => {}
                        }
                    }
                }
                if let Some(s) = self.source {
                    if source(ui, &t, s, self.source_button) {
                        action = Some(StepCardAction::ChangeSource);
                    }
                }
                if !self.inputs.is_empty() {
                    ui.label(
                        RichText::new(self.input_title)
                            .font(t.font(t.text.small))
                            .color(c.muted),
                    );
                    if let Some(n) = self.input_note {
                        ui.add(
                            egui::Label::new(
                                RichText::new(n).font(t.font(t.text.small)).color(c.soft),
                            )
                            .wrap(),
                        );
                    }
                    for (k, input) in self.inputs.iter().enumerate() {
                        let refusal = input
                            .refusal
                            .map(|text| super::super::atoms::Refusal { text, fixes: &[] });
                        // A field with no label of its own takes the card's width.
                        let width = if input.label.is_empty() { 0.0 } else { 56.0 };
                        let out = Field::new(id.with(("input", k)), input.label, input.value)
                            .label_width(width)
                            .accessible(input.label.is_empty().then_some(OWN))
                            .refusal(refusal)
                            .show(ui);
                        match out.action {
                            Some(FieldAction::Edited(text)) => {
                                action = Some(StepCardAction::Typed(k, text));
                            }
                            Some(FieldAction::Submitted(text)) => {
                                action = Some(if enabled {
                                    StepCardAction::Accept
                                } else {
                                    StepCardAction::Typed(k, text)
                                });
                            }
                            _ => {}
                        }
                    }
                }
                if let Some(r) = self.refusal {
                    if let Some(k) = refused(ui, &t, r) {
                        action = Some(StepCardAction::Fix(k));
                    }
                }
                if let Some(p) = self.preview {
                    preview(ui, &t, p);
                }
                for (k, w) in self.ways.iter().enumerate() {
                    if way(ui, &t, w) {
                        action = Some(StepCardAction::Way(k));
                    }
                }
                if self.primary.is_some() || self.secondary.is_some() {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = t.space.gap;
                        if let Some(p) = self.primary {
                            let b = Button::new(p.label, ButtonKind::Primary).enabled(enabled);
                            if ui.add(b).clicked() {
                                action = Some(StepCardAction::Accept);
                            }
                            if !self.hint.is_empty() {
                                ui.add(KeyHint::new(self.hint));
                            }
                        }
                        if let Some(s) = self.secondary {
                            if ui.add(Button::new(s, ButtonKind::Secondary)).clicked() {
                                action = Some(StepCardAction::Secondary);
                            }
                        }
                    });
                    if let Some(why) = self.primary.and_then(|p| p.why_not) {
                        ui.label(RichText::new(why).font(t.font(t.text.small)).color(c.muted));
                    }
                }
                if let Some(f) = self.footnote {
                    ui.add(
                        egui::Label::new(RichText::new(f).font(t.font(t.text.small)).color(c.dim))
                            .wrap(),
                    );
                }
            })
            .response;
        let words = label(self.question);
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &words));
        // Enter accepts, where nothing else takes it: no text field has focus (5.3 rule 7).
        let typing = ui.ctx().memory(|m| m.focused().is_some());
        if enabled
            && action.is_none()
            && !typing
            && ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.is_none())
        {
            action = Some(StepCardAction::Accept);
        }
        action
    }
}

impl SideTake<'_> {
    /// ATL-66.8: drawn on its own, where a library is compared on two platforms, as the step
    /// card draws it beside its side; what was pressed.
    pub fn show(&self, ui: &mut Ui) -> Option<SideTaken> {
        let t = Tokens::of(ui.ctx());
        side_take(ui, &t, self)
    }
}

/// ATL-66.7: a side's entry offered to take: what it holds and the button on one line, the note
/// under them, a refusal in place; whether the button was pressed. Taking a proposal is the
/// proposal's button; one that replaces this platform's own parts is the caution's.
fn side_take(ui: &mut Ui, t: &Tokens, tk: &SideTake<'_>) -> Option<SideTaken> {
    let c = &t.colour;
    let mut pressed = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = t.space.small;
        ui.label(
            RichText::new(format!("  {}", tk.holds))
                .font(t.font(t.text.small))
                .color(c.soft),
        );
        if let Some(b) = tk.button {
            let kind = if tk.replaces {
                ButtonKind::Caution
            } else {
                ButtonKind::Proposal
            };
            if ui
                .add(Button::new(b, kind).small().enabled(!tk.waits))
                .clicked()
                && !tk.waits
            {
                pressed = Some(SideTaken::Take);
            }
        }
    });
    if let Some(n) = tk.note {
        ui.add(
            egui::Label::new(
                RichText::new(format!("  {n}"))
                    .font(t.font(t.text.small))
                    .color(c.muted),
            )
            .wrap(),
        );
    }
    if !tk.opens.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = t.space.small;
            for (i, o) in tk.opens.iter().enumerate() {
                if ui
                    .add(Button::new(o, ButtonKind::Proposal).small())
                    .clicked()
                {
                    pressed = Some(SideTaken::Open(i));
                }
            }
        });
    }
    if let Some(r) = tk.refusal {
        super::Refused::new(r).note("Nothing was taken.").show(ui);
    }
    pressed
}

/// The proposal: a value in a box, the box that says there is none, or the choices to pick from.
fn proposal(ui: &mut Ui, t: &Tokens, p: Proposal<'_>) -> Option<StepCardAction> {
    let c = &t.colour;
    let boxed = |ui: &mut Ui, stroke: egui::Color32, add: &mut dyn FnMut(&mut Ui)| {
        egui::Frame::new()
            .fill(c.sunken)
            .stroke(egui::Stroke::new(1.0, stroke))
            .corner_radius(f32::from(t.radius.frame))
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                add(ui)
            });
    };
    let mut picked = None;
    match p {
        Proposal::One(value) => boxed(ui, c.teal_line, &mut |ui| {
            let r = ui.add(
                egui::Label::new(
                    RichText::new(value)
                        .font(t.font(t.text.code))
                        .color(c.bright),
                )
                .wrap(),
            );
            let words = format!("proposed: {value}");
            r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &words));
        }),
        Proposal::None(why) => boxed(ui, c.line, &mut |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(format!("No proposal. {why}"))
                        .font(t.font(t.text.body))
                        .color(c.muted),
                )
                .wrap(),
            );
        }),
        Proposal::Pick(choices, at) => {
            ui.label(
                RichText::new("Pick one")
                    .font(t.font(t.text.small))
                    .color(c.muted),
            );
            for (k, ch) in choices.iter().enumerate() {
                let on = k == at;
                let stroke = if on { c.teal_line } else { c.line };
                let r = egui::Frame::new()
                    .fill(if on { c.teal_fill } else { c.sunken })
                    .stroke(egui::Stroke::new(1.0, stroke))
                    .corner_radius(f32::from(t.radius.frame))
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = t.space.tight;
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(if on { "◉" } else { "○" })
                                    .font(t.font(t.text.body))
                                    .color(if on { c.teal } else { c.muted }),
                            );
                            ui.label(
                                RichText::new(ch.value)
                                    .font(t.font(t.text.code))
                                    .color(c.bright),
                            );
                            if ch.recommended {
                                ui.add(Tag::new("recommended", crate::theme::Tone::Teal));
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.add(Tag::source(ch.kind));
                            ui.add(
                                egui::Label::new(
                                    RichText::new(ch.text)
                                        .font(t.font(t.text.small))
                                        .color(c.soft),
                                )
                                .wrap(),
                            );
                        });
                    })
                    .response;
                let r = ui.interact(r.rect, ui.id().with(("pick", k)), egui::Sense::click());
                let words = format!("pick {}", ch.value);
                r.widget_info(|| WidgetInfo::labeled(WidgetType::RadioButton, on, &words));
                if r.clicked() {
                    picked = Some(StepCardAction::Pick(k));
                }
            }
        }
    }
    picked
}

/// Who says so, and "change"; whether "change" was pressed.
fn source(ui: &mut Ui, t: &Tokens, s: Source<'_>, button: &str) -> bool {
    let c = &t.colour;
    let mut change = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = t.space.small;
        ui.label(
            RichText::new(if s.kind.is_none() && s.required {
                "How do you know?"
            } else {
                "Source"
            })
            .font(t.font(t.text.small))
            .color(c.muted),
        );
        match s.kind {
            Some(k) => {
                ui.add(Tag::source(k));
            }
            None if s.required => {
                ui.add(Tag::new("required here", crate::theme::Tone::Red));
            }
            None => {}
        }
        ui.add(
            egui::Label::new(
                RichText::new(s.text)
                    .font(t.font(t.text.small))
                    .color(c.soft),
            )
            .wrap(),
        );
        if s.change
            && ui
                .add(Button::new(button, ButtonKind::Secondary).small())
                .clicked()
        {
            change = true;
        }
    });
    change
}

/// What the result gets after this step, as lines of a difference.
fn preview(ui: &mut Ui, t: &Tokens, p: Preview<'_>) {
    let c = &t.colour;
    ui.label(
        RichText::new(p.title)
            .font(t.font(t.text.small))
            .color(c.muted),
    );
    egui::Frame::new()
        .fill(c.sunken)
        .stroke(egui::Stroke::new(1.0, c.line))
        .corner_radius(f32::from(t.radius.frame))
        .inner_margin(egui::Margin::symmetric(0, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // A page's blocks wrap to the card's width.
            if !p.page.is_empty() {
                super::prose::marked(ui, t, p.page, t.text.code);
                if let Some(n) = p.note {
                    ui.add(DiffLine::new(Mark::Folded, n));
                }
                return;
            }
            // A long line scrolls in its place rather than widen the card.
            egui::ScrollArea::horizontal()
                .id_salt(("step-card-preview", p.title))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (mark, text) in p.lines {
                        ui.add(DiffLine::new(*mark, text));
                    }
                    if let Some(n) = p.note {
                        ui.add(DiffLine::new(Mark::Folded, n));
                    }
                });
        });
}

/// A refusal in the card: what was refused, why, what holds, and its fixes; the fix chosen.
fn refused(ui: &mut Ui, t: &Tokens, r: Refusal<'_>) -> Option<usize> {
    let c = &t.colour;
    let mut fix = None;
    let shown = egui::Frame::new()
        .fill(c.red_fill)
        .stroke(egui::Stroke::new(1.0, c.red_line))
        .corner_radius(f32::from(t.radius.frame))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = t.space.small;
            ui.label(
                RichText::new(r.title)
                    .font(t.font(t.text.small))
                    .color(c.red),
            );
            ui.add(
                egui::Label::new(
                    RichText::new(r.why)
                        .font(t.font(t.text.body))
                        .color(c.red_soft),
                )
                .wrap(),
            );
            for s in r.said {
                ui.label(RichText::new(*s).font(t.font(t.text.small)).color(c.muted));
            }
            if !r.fixes.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for (k, f) in r.fixes.iter().enumerate() {
                        let kind = if k == 0 {
                            ButtonKind::Proposal
                        } else {
                            ButtonKind::Secondary
                        };
                        if ui.add(Button::new(f, kind).small()).clicked() {
                            fix = Some(k);
                        }
                    }
                });
            }
        })
        .response;
    let words = super::refused::label(r.why);
    shown.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &words));
    fix
}

/// A way on: its title, who would settle it, what it does, and its button; whether pressed.
fn way(ui: &mut Ui, t: &Tokens, w: &Way<'_>) -> bool {
    let c = &t.colour;
    let mut pressed = false;
    egui::Frame::new()
        .fill(c.sunken)
        .stroke(egui::Stroke::new(1.0, c.line))
        .corner_radius(f32::from(t.radius.frame))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = t.space.small;
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(w.title)
                        .font(t.bold_in(ui.ctx(), t.text.body))
                        .color(c.bright),
                );
                if let Some(k) = w.kind {
                    ui.add(Tag::source(k));
                }
            });
            ui.add(
                egui::Label::new(
                    RichText::new(w.text)
                        .font(t.font(t.text.small))
                        .color(c.soft),
                )
                .wrap(),
            );
            if ui
                .add(
                    Button::new(w.button, ButtonKind::Secondary)
                        .small()
                        .enabled(w.enabled),
                )
                .clicked()
            {
                pressed = true;
            }
        });
    pressed
}
