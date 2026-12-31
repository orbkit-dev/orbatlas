//! Structures (docs/ui/redesign.md 4, boards `Structures` and `FieldMenu`, ATL-55.9): the API
//! structures, those an exported function takes or returns, which reach a header. The queue lists
//! them with what is left of each; the material is the structure's bytes as the code touches them
//! (the byte map) and its fields (the field table); the result is its definition as the header
//! writes it, then the confirmation of the last edit, the one next step and every step; the
//! evidence is what bears on that step. A field's menu (a right click on its row or its bytes)
//! shapes it, names it or shows its code; naming a field, splitting it somewhere else and the kind
//! of structure are panels in the floating panel. A structure of the image alone lives in Module
//! state. Every change is one of atlas-api's commands, one undo step each.

use egui::{Id, RichText, Ui};

use atlas_api::{
    Atlas, Command, DiffLine, Edit, EditTrial, FormFor, Layout, Part, Refusal, Revision, StepItem,
    StepKind, StepList, TrialOf,
};

use super::function::{draw, Card, CardProposal};
use super::own::Own;
use super::structure_model as model;
use crate::atoms::Mark;
use crate::blocks::shell::column;
use crate::blocks::token_menu::MenuItem;
use crate::blocks::{
    ByteAction, ByteMap, ChoiceAction, ChoiceCard, ChoiceCards, Columns, EditPanel, EvidenceColumn,
    FieldTable, FloatingPanel, MenuAside, MenuGroup, PanelAction, PanelField, PanelPart, Queue,
    QueueAction, QueueGroup, QueueRow, QueueScope, ResultPanel, RowTone, SourceRow, Status,
    StepCardAction, StepList as StepListBlock, TableAction, TokenMenu as MenuBlock,
};
use crate::components::{source_words, SourceChoice};
use crate::theme::{Destination, SourceKind, Tokens};
use crate::Selection;

/// The queue's scope question (board `Structures`).
pub const SCOPE: &str = "Show the structures of";
/// What the queue says under its groups (board `Structures`).
pub const FOOTER: &str = "Everything listed here goes into a header. Structures that only help \
                          you read this image live in Module state.";
/// The material's note under the table (board `Structures`).
pub const MEASURED_NOTE: &str =
    "Offsets and sizes are measured and cannot be typed over. You choose names and types.";
/// What the evidence says under its entries (board `Structures`).
pub const EVIDENCE_NOTE: &str =
    "Only what bears on this step. Click an access to open the code that makes it.";
/// The field menu's note (board `FieldMenu`).
pub const MENU_NOTE: &str = "Moving or resizing is not offered: offsets and sizes are measured.";
/// The field menu's items (board `FieldMenu`).
pub const SPLIT_ELSEWHERE: &str = "Split somewhere else…";
pub const JOIN: &str = "Join with the bytes before it";
pub const ADD_AFTER: &str = "Add a field after it";
pub const NAME_IT: &str = "Name and type it…";
pub const TAKE_AWAY: &str = "Take the name away";
pub const SHOW_CODE: &str = "Show the code that touches it";
/// The kinds of structure (board `FieldMenu`).
pub const KIND_TITLE: &str = "What kind of structure is it?";
/// A doubt to come back to, marked and taken back (ATL-8).
pub const UNSURE: &str = "Mark it unsure";
pub const NOT_UNSURE: &str = "Not unsure any more";
/// The button in the material's head that opens it.
pub const KIND_BUTTON: &str = "What kind is it?";

#[derive(Default)]
pub struct StructuresView {
    /// The step jumped to from the step list, by the structure's key.
    jumped: Option<(String, usize)>,
    /// What is typed in "or type your own", for the step keyed.
    typed: Option<(String, String)>,
    /// The card's source, where the person's own answer is typed.
    source: Option<SourceChoice>,
    /// The structure as it was before the last edit made here, and the revision that edit made:
    /// what the map, the table and the result mark green.
    before: Option<(Revision, Layout)>,
    /// The last edit made here refused: the step it was made from, and why.
    refused: Option<(String, String)>,
    /// A field's menu open: its row, at the pointer, and whether it was drawn yet.
    menu: Option<(usize, egui::Pos2, bool)>,
    /// A panel in the floating panel.
    panel: Option<Panel>,
    /// A candidate picked of several, for the structure's name step, by its rank.
    picked: Option<(String, u32)>,
    /// What a field's menu asked refused: drawn under the table, beside what asked it.
    menu_refused: Option<String>,
}

/// A panel that edits, drawn where the evidence was (docs/ui/redesign.md 4).
enum Panel {
    /// Name and type a field (board `FieldMenu`).
    Field {
        key: String,
        index: usize,
        span: model::Span,
        name: String,
        ty: String,
        source: Box<SourceChoice>,
        refusal: Option<Refusal>,
    },
    /// Split a field at an offset typed.
    Split {
        key: String,
        span: model::Span,
        at: String,
        refusal: Option<String>,
    },
    /// What kind of structure it is (board `FieldMenu`).
    Kind {
        key: String,
        refusal: Option<String>,
    },
}

/// The library shown: the selected function's, else the first function's.
fn library(atlas: &dyn Atlas, sel: &Selection) -> Option<String> {
    super::layouts::library(atlas, sel)
}

fn send(atlas: &mut dyn Atlas, edit: Edit) -> Result<(), Refusal> {
    let against = atlas.revision();
    atlas.command(Command { against, edit }).map(|_| ())
}

/// The key the first of the person's move is shown at, else the first.
fn first_key(l: &atlas_api::Layouts) -> Option<String> {
    l.rows
        .iter()
        .find(|r| r.group == "exhausted" && !r.contradiction)
        .or_else(|| l.rows.first())
        .map(|r| r.key.clone())
}

impl StructuresView {
    /// Whether a panel that edits is open in the floating panel.
    pub fn editing(&self) -> bool {
        self.panel.is_some() || self.source.as_ref().is_some_and(SourceChoice::is_open)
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
        let Some(library) = library(atlas, sel) else {
            column(ui, cols.material, |ui| {
                crate::views::quiet(ui, "no library");
            });
            return None;
        };
        let rev = atlas.revision();
        let layouts = atlas.layouts(rev, &library);
        // A structure asked by its name (a type card's Edit structure): its layout key.
        if let (Some(want), Ok(l)) = (sel.layout.clone(), &layouts) {
            if !l.rows.iter().any(|r| r.key == want) {
                if let Some(r) = l.rows.iter().find(|r| r.name.as_deref() == Some(&want)) {
                    sel.layout = Some(r.key.clone());
                }
            }
        }
        if sel.layout.is_none() {
            sel.layout = layouts.as_ref().ok().and_then(first_key);
        }
        let key = sel.layout.clone();
        let layout = key.as_ref().map(|k| atlas.layout(rev, k));
        let steps = key.as_ref().map(|k| atlas.layout_steps(rev, k));
        let layout = layout.and_then(Result::ok);
        let steps = steps.and_then(Result::ok);
        let shown = match (&key, &steps) {
            (Some(k), Some(list)) => self
                .jumped
                .as_ref()
                .filter(|(j, i)| j == k && *i < list.steps.len())
                .map(|(_, i)| *i)
                .or_else(|| model::next_step(list, k, &own.skipped)),
            _ => None,
        };
        let step = shown.and_then(|i| steps.as_ref().map(|l| &l.steps[i]));
        // What the last edit made here changed, while it is the last.
        let before = self
            .before
            .as_ref()
            .filter(|(r, l)| *r == rev && Some(&l.key) == key.as_ref())
            .map(|(_, l)| l.clone());
        let before = before.as_ref();
        let changed: Vec<model::Span> = match (&layout, before) {
            (Some(l), Some(b)) => {
                let was = model::layout_spans(b);
                let decls = |x: &Layout| -> Vec<(u64, String, String)> {
                    x.fields
                        .iter()
                        .map(|f| (f.offset, f.name.clone(), f.ty.clone()))
                        .collect()
                };
                let (old, new) = (decls(b), decls(l));
                model::layout_spans(l)
                    .into_iter()
                    .zip(new)
                    .filter(|(span, d)| !was.contains(span) || !old.contains(d))
                    .map(|(span, _)| span)
                    .collect()
            }
            _ => Vec::new(),
        };
        let span = step.and_then(model::step_span);

        // The queue.
        let mut pick = None;
        if let Some(q) = cols.queue {
            column(ui, q, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("structures-list-scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        pick = queue(ui, t, &layouts, key.as_deref());
                    });
            });
        }

        // The material: the bytes and the fields.
        let mut menu_asked = None;
        let mut kind_asked = false;
        column(ui, cols.material, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("structures-material")
                .auto_shrink([false, false])
                .show(ui, |ui| match &layout {
                    None => {
                        crate::views::quiet(ui, "select a structure");
                    }
                    Some(l) => {
                        let (m, k) = material(ui, l, span, &changed, before.is_some());
                        menu_asked = m;
                        kind_asked = k;
                        if let Some(r) = &self.menu_refused {
                            crate::blocks::Refused::new(r)
                                .note(crate::words::NOTHING_CHANGED)
                                .show(ui);
                        }
                    }
                });
        });
        if let Some(m) = menu_asked {
            self.menu = Some((m.0, m.1, false));
        }
        if let (true, Some(k)) = (kind_asked, &key) {
            self.panel = Some(Panel::Kind {
                key: k.clone(),
                refusal: None,
            });
        }

        // The result, the confirmation, the next step and every step.
        if let Some(r) = cols.result {
            column(ui, r, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("structures-result")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 10.0;
                        match (&layout, &steps, &key) {
                            (Some(l), Some(list), Some(k)) => {
                                self.result(ui, atlas, own, l, list, k, shown, before, strip);
                            }
                            _ => {
                                crate::views::quiet(ui, "select a structure");
                            }
                        }
                    });
            });
        }

        // A panel, floating over the columns (owner, 2026-10-15); the evidence under it.
        let mut panel_at = None;
        // ATL-55.14: the step card's source panel, open.
        let card_source = step.is_some_and(|s| {
            (matches!(s.kind, StepKind::Structure | StepKind::Field) || takes_size(s))
                && self.source.as_ref().is_some_and(SourceChoice::is_open)
        });
        if card_source {
            let ask = crate::components::Ask {
                subject: step
                    .map(|s| crate::words::step_subject(&model::step_label(s).to_lowercase())),
                said: self
                    .typed
                    .as_ref()
                    .map(|(_, t)| t.trim().to_string())
                    .filter(|t| !t.is_empty()),
            };
            let line = sel.line.clone();
            let out =
                FloatingPanel::new(crate::words::FLOATING_SOURCE, cols.panel).show(ui, |ui| {
                    if let Some(c) = &mut self.source {
                        c.panel_ui(ui, &*atlas, &ask, None, line.as_ref());
                    }
                });
            panel_at = Some(out.rect);
            if out.closed {
                if let Some(c) = &mut self.source {
                    c.close();
                }
            }
        } else if self.panel.is_some() {
            let out = FloatingPanel::new(crate::words::FLOATING_EDIT, cols.panel).show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("structures-panel")
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.panel(ui, atlas, sel, layout.as_ref()));
            });
            panel_at = Some(out.rect);
            if out.closed {
                self.panel = None;
            }
        }
        if let Some(e) = cols.evidence {
            if let (Some(l), Some(s)) = (&layout, step) {
                let items = model::evidence(l, s);
                let about = format!("for this step: {}", model::step_label(s).to_lowercase());
                let mut clicked = None;
                column(ui, e, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("structures-evidence")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            clicked = EvidenceColumn::new(&about, &items)
                                .note(EVIDENCE_NOTE)
                                .show(ui);
                        });
                });
                if let Some(k) = clicked {
                    let span = model::step_span(s).unwrap_or((0, 0));
                    let at = l
                        .accesses
                        .iter()
                        .filter(|a| a.offset < span.1 && a.offset + a.width > span.0)
                        .nth(k)
                        .and_then(|a| a.at);
                    open_code(atlas, sel, l, at);
                }
            }
        }

        if let (Some((row, pos, drawn)), Some(l)) = (self.menu, &layout) {
            self.field_menu(ui, l, steps.as_ref(), row, pos, drawn, sel, atlas);
        }
        if let Some(k) = pick {
            sel.layout = Some(k);
            self.jumped = None;
            self.typed = None;
            self.source = None;
            self.refused = None;
            self.panel = None;
            self.menu = None;
        }
        panel_at
    }

    /// The result column under the confirmation strip's place: the definition, what uses it, the
    /// strip, the step card and the step list.
    #[allow(clippy::too_many_arguments)]
    fn result(
        &mut self,
        ui: &mut Ui,
        atlas: &mut dyn Atlas,
        own: &mut Own,
        l: &Layout,
        list: &StepList,
        key: &str,
        shown: Option<usize>,
        before: Option<&Layout>,
        strip: &mut dyn FnMut(&mut Ui),
    ) {
        let rev = atlas.revision();
        let step = shown.map(|i| &list.steps[i]);
        let step_key = step.map(|s| model::step_key(key, s));
        let typed = self
            .typed
            .as_ref()
            .filter(|(k, _)| Some(k) == step_key.as_ref())
            .map(|(_, v)| v.clone())
            .filter(|v| !v.trim().is_empty());
        let picked = self
            .picked
            .as_ref()
            .filter(|(k, _)| k == key)
            .map(|(_, r)| *r)
            .or_else(|| l.candidates.first().map(|c| c.rank));
        let edits = match (step, &typed) {
            (Some(s), Some(v)) => own_edits(l, s, v, self.source.as_ref(), list),
            // A structure already named that may be its type, bound by its rank (ATL-6).
            (Some(s), None) if s.kind == StepKind::Structure && !l.candidates.is_empty() => picked
                .map(|rank| {
                    Ok(vec![Edit::BindStructure {
                        layout: key.into(),
                        rank,
                    }])
                }),
            // Ready judged already: taken back.
            (Some(s), None) if s.kind == StepKind::Ready && l.ready => {
                Some(Ok(vec![Edit::StructureReady {
                    layout: key.into(),
                    ready: false,
                }]))
            }
            (Some(s), None) => s.proposal.as_ref().map(|p| Ok(p.edits.clone())),
            _ => None,
        };
        let trial = match &edits {
            Some(Ok(e)) if !e.is_empty() => Some(atlas.try_edits(
                rev,
                &EditTrial {
                    of: TrialOf::Layout { key: key.into() },
                    edits: e.clone(),
                },
            )),
            _ => None,
        };
        let tried = trial.as_ref().and_then(|t| t.as_ref().ok());
        // The definition, as the header writes it.
        let lines = model::result_lines(
            &l.block,
            before.map(|b| b.block.as_slice()),
            tried.map(|t| t.lines.as_slice()),
        );
        // A structure with no name has no definition yet: what the header says of it, in words.
        let lines: Vec<(Mark, String)> = lines
            .into_iter()
            .map(|(m, s)| match l.name {
                Some(_) => (m, s.replace('\t', "    ")),
                None => (m, crate::words::plain(&s)),
            })
            .collect();
        let drawn: Vec<(Mark, &str)> = lines.iter().map(|(m, s)| (*m, s.as_str())).collect();
        let file = format!(
            "{}.h, exactly what orbsdk gets",
            key.split(':').next().unwrap_or_default()
        );
        let status = if l.name.is_none() {
            Status::Nothing("no name yet: the header declares a structure once it is named")
        } else {
            Status::Silent
        };
        ResultPanel::new(&file, &drawn, status).show(ui);
        if let Some(of) = &l.of {
            let tk = Tokens::of(ui.ctx());
            let used = match of.argument {
                Some(a) => format!(
                    "Used as {} of {}. Its prototype picks up every change made here.",
                    crate::words::argument(a),
                    of.name
                ),
                None => format!(
                    "Returned by {}. Its prototype picks up every change made here.",
                    of.name
                ),
            };
            ui.add(
                egui::Label::new(
                    RichText::new(used)
                        .font(tk.font(tk.text.small))
                        .color(tk.colour.fg),
                )
                .wrap(),
            );
        }
        strip(ui);
        // The one next step.
        let action = match step {
            Some(s) => {
                let card = self.card(
                    l,
                    list,
                    s,
                    shown.unwrap_or(0),
                    &typed,
                    &edits,
                    &trial,
                    picked,
                );
                if let Some(c) = &mut self.source {
                    c.read(&*atlas);
                    c.take_enter(ui.ctx());
                }
                draw(ui, &card, Id::new(("structure-card", key, shown)))
            }
            None => {
                let name = l.name.clone().unwrap_or_else(|| "It".into());
                let mut card = Card::of(
                    "Done".into(),
                    if l.ready {
                        format!("{name} is ready")
                    } else {
                        "Nothing is left to do".into()
                    },
                    "The definition above is what orbsdk gets. The structure list is open again \
                     on the left: pick the next one."
                        .into(),
                );
                card.tone = crate::blocks::step_card::Tone::Done;
                draw(ui, &card, Id::new(("structure-card", key, "done")));
                None
            }
        };
        if let (Some(a), Some(s)) = (action, step) {
            let k = model::step_key(key, s);
            match a {
                StepCardAction::Accept => {
                    if let Some(Ok(edits)) = &edits {
                        self.before = None;
                        if let Err(r) = send(atlas, Edit::together(edits.clone())) {
                            self.refused = Some((k.clone(), crate::words::refusal(&r)));
                        } else {
                            self.before = Some((atlas.revision(), l.clone()));
                            self.refused = None;
                            self.typed = None;
                            self.source = None;
                            self.jumped = None;
                        }
                    }
                }
                StepCardAction::Secondary => {
                    if s.kind != StepKind::Ready {
                        own.skipped.insert(k);
                    }
                    self.jumped = None;
                    self.typed = None;
                }
                StepCardAction::Typed(_, text) => {
                    self.typed = Some((k, text));
                    self.refused = None;
                }
                StepCardAction::Pick(k) => {
                    if let Some(c) = l.candidates.get(k) {
                        self.picked = Some((key.to_string(), c.rank));
                    }
                }
                StepCardAction::ChangeSource => {
                    let of = form_of(l, s, key);
                    let c = self.source.get_or_insert_with(|| {
                        SourceChoice::new(of, list.sources.first().cloned())
                    });
                    c.toggle();
                }
                _ => {}
            }
        }
        // Every step.
        let rows = model::rows(list, key, shown, &own.skipped, &l.accesses);
        let block = model::step_rows(&rows);
        if let Some(i) = StepListBlock::new(&block).show(ui) {
            own.skipped.remove(&model::step_key(key, &list.steps[i]));
            self.jumped = Some((key.to_string(), i));
            self.typed = None;
            self.refused = None;
        }
        kinds_legend(ui);
    }

    /// The card of a structure's step (board `Structures`).
    #[allow(clippy::too_many_arguments)]
    fn card(
        &self,
        l: &Layout,
        list: &StepList,
        s: &StepItem,
        i: usize,
        typed: &Option<String>,
        edits: &Option<Result<Vec<Edit>, String>>,
        trial: &Option<Result<atlas_api::Tried, Refusal>>,
        picked: Option<u32>,
    ) -> Card {
        let kicker = format!("Next step {} of {}", i + 1, list.steps.len());
        let mut card = Card::of(kicker, model::question(s), model::reason(l, s));
        let p = s.proposal.as_ref();
        let file = format!(
            "After this step, {}.h gets",
            l.key.split(':').next().unwrap_or("")
        );
        let candidates = s.kind == StepKind::Structure && !l.candidates.is_empty();
        card.proposal = match (s.kind, p) {
            // The structures already named that may be its type, the first recommended.
            (StepKind::Structure, _) if candidates => CardProposal::Pick(
                l.candidates
                    .iter()
                    .map(|c| {
                        (
                            c.structure.clone(),
                            SourceKind::Measured,
                            crate::words::plain(&c.evidence.join(" · ")),
                            c.rank == 1,
                        )
                    })
                    .collect(),
                l.candidates
                    .iter()
                    .position(|c| Some(c.rank) == picked)
                    .unwrap_or(0),
            ),
            (StepKind::Filler, Some(p)) => CardProposal::One(model::split_words(&p.value)),
            (StepKind::Ready, _) => CardProposal::One(if l.ready {
                "It is marked ready".into()
            } else {
                "Every byte belongs to a field".into()
            }),
            (_, Some(p)) => CardProposal::One(p.value.clone()),
            (StepKind::Size | StepKind::Same, None) => CardProposal::No,
            (_, None) => CardProposal::None("Nothing in the code proposes one yet.".into()),
        };
        // Who says so.
        card.source = match (s.kind, typed, p) {
            (_, Some(_), _) => {
                let (kind, text) = match &self.source {
                    Some(c) => {
                        let (k, t, _) = source_words(c);
                        (k, t)
                    }
                    None => list
                        .sources
                        .first()
                        .map(|o| {
                            (
                                Some(crate::components::source_kind_of(&o.pick)),
                                format!("code you read, {}", crate::words::plain(&o.label)),
                            )
                        })
                        .unwrap_or((None, String::new())),
                };
                Some((kind, text, true, true))
            }
            (StepKind::Ready, _, _) => Some((
                Some(SourceKind::You),
                "Ready is your judgement. It moves the structure out of your queue.".into(),
                false,
                false,
            )),
            (StepKind::Filler, _, Some(_)) => Some((
                Some(SourceKind::Measured),
                format!("accesses in {}", l.image),
                false,
                false,
            )),
            (_, _, Some(p)) => Some((
                Some(super::step_model::kind_of(p.origin)),
                match &p.source {
                    Some(src) => crate::words::source_said(src),
                    None => crate::words::plain(&p.what),
                },
                true,
                true,
            )),
            _ => None,
        };
        // The after-preview.
        card.preview = match trial {
            Some(Ok(t)) => {
                let lines = model::trial_lines(&t.lines);
                let note = lines
                    .is_empty()
                    .then(|| "The header text does not change.".to_string());
                Some((file, lines, note))
            }
            Some(Err(r)) => Some((file, Vec::new(), Some(crate::words::refusal(r)))),
            None if s.kind == StepKind::Ready => Some((
                "After this step".into(),
                Vec::new(),
                Some("The header text does not change.".into()),
            )),
            None => None,
        };
        // The answer typed.
        if matches!(s.kind, StepKind::Structure | StepKind::Field) || takes_size(s) {
            card.input_title = "or type your own".into();
            let refusal = match edits {
                Some(Err(why)) => Some(why.clone()),
                _ => None,
            };
            card.inputs = vec![(String::new(), typed.clone().unwrap_or_default(), refusal)];
        }
        let can = matches!(edits, Some(Ok(e)) if !e.is_empty());
        let chosen = l
            .candidates
            .iter()
            .find(|c| Some(c.rank) == picked)
            .map(|c| c.structure.clone());
        let label = match (s.kind, typed, p) {
            (_, Some(v), _) => format!("Use {}", v.trim()),
            (StepKind::Structure, None, _) if candidates => {
                format!("Use {} for this argument", chosen.unwrap_or_default())
            }
            (StepKind::Ready, _, _) if l.ready => "Not ready after all".into(),
            (StepKind::Filler, _, Some(p)) => format!("Split at {}", p.value),
            (StepKind::Ready, _, _) => "Mark ready".into(),
            (_, _, Some(p)) => format!("Accept {}", p.value),
            _ => "Accept".into(),
        };
        if matches!(s.kind, StepKind::Size | StepKind::Same) && p.is_none() && !takes_size(s) {
            card.primary = None;
            card.tone = crate::blocks::step_card::Tone::Blocked;
            card.footnote =
                Some("A measurement settles this step: nothing typed here does.".into());
        } else {
            card.primary = Some((
                label,
                (!can).then(|| {
                    if s.kind == StepKind::Ready {
                        "the steps above come first".to_string()
                    } else {
                        "type an answer, or accept a proposal".to_string()
                    }
                }),
            ));
        }
        card.secondary = Some(
            match s.kind {
                StepKind::Filler => "Keep one block",
                StepKind::Ready => "Not yet",
                _ => "Skip for now",
            }
            .into(),
        );
        if let Some((k, why)) = &self.refused {
            if *k == model::step_key(&l.key, s) {
                card.refusal = Some((why.clone(), "Refused".into(), Vec::new()));
            }
        }
        card
    }

    /// A field's menu (board `FieldMenu`), at the pointer: Shape, Name, Go.
    #[allow(clippy::too_many_arguments)]
    fn field_menu(
        &mut self,
        ui: &mut Ui,
        l: &Layout,
        list: Option<&StepList>,
        row: usize,
        pos: egui::Pos2,
        drawn: bool,
        sel: &mut Selection,
        atlas: &mut dyn Atlas,
    ) {
        let spans = model::layout_spans(l);
        let mut fields = l.fields.clone();
        fields.sort_by_key(|f| f.offset);
        let (Some(f), Some(span)) = (fields.get(row), spans.get(row).copied()) else {
            self.menu = None;
            return;
        };
        let size = span.1 - span.0;
        let title = format!("bytes +{} to +{}", span.0, span.1);
        let structure = l.name.clone().unwrap_or_else(|| "the structure".into());
        let about = if f.filler {
            format!("{size} bytes of {structure} without a name.")
        } else {
            format!(
                "{size} bytes of {structure}: {}.",
                model::declaration(&f.ty, &f.name)
            )
        };
        // Shape: the split proposed, elsewhere, joined with the bytes before it.
        let proposal = list.and_then(|list| {
            list.steps
                .iter()
                .find(|s| s.offset == Some(span.0) && s.kind == StepKind::Filler)
                .and_then(|s| s.proposal.clone())
        });
        let split_label = proposal
            .as_ref()
            .map(|p| format!("Split at {}", p.value))
            .unwrap_or_default();
        let split_detail = proposal
            .as_ref()
            .map(|p| crate::words::plain(&p.what))
            .unwrap_or_default();
        let prev = row.checked_sub(1).and_then(|k| fields.get(k));
        let join_why = match prev {
            Some(p) if p.filler && f.filler => None,
            _ => Some("only two unnamed neighbours can be joined"),
        };
        let places = l
            .accesses
            .iter()
            .filter(|a| a.offset < span.1 && a.offset + a.width > span.0)
            .count();
        let places_words = match places {
            1 => "1 place".to_string(),
            n => format!("{n} places"),
        };
        let last = row + 1 == fields.len();
        let add_why = l
            .name
            .is_none()
            .then_some("name the structure first: a field is its");
        let mut shape = Vec::new();
        if proposal.is_some() {
            shape.push(
                MenuItem::new(&split_label)
                    .detail(&split_detail)
                    .proposal(true),
            );
        }
        shape.push(MenuItem::new(SPLIT_ELSEWHERE));
        shape.push(MenuItem::new(JOIN).disabled(join_why));
        if last {
            shape.push(
                MenuItem::new(ADD_AFTER)
                    .detail(if add_why.is_some() {
                        ""
                    } else {
                        "its offset backed by the measurement"
                    })
                    .disabled(add_why),
            );
        }
        // A doubt about the whole structure to come back to (ATL-8), the person's, kept for the
        // header: in the field's menu, not on the surface (ATL-55.13, docs/ui/redesign.md 12.4).
        let unsure = if l.unsure { NOT_UNSURE } else { UNSURE };
        let unsure_about = format!("all of {structure}, a doubt to come back to");
        let name = vec![
            MenuItem::new(NAME_IT).hint(Some("F2")),
            MenuItem::new(TAKE_AWAY).disabled(f.filler.then_some("it has none")),
            MenuItem::new(unsure).detail(&unsure_about),
        ];
        let go = vec![MenuItem::new(SHOW_CODE)
            .hint(Some(&places_words))
            .disabled((places == 0).then_some("no code touches it"))];
        // What each item is, in the order drawn, by its group and place.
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
        let area = egui::Area::new(Id::new("field-menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(&ctx, |ui| {
                MenuBlock::new(&title)
                    .aside(MenuAside::Badge(
                        Destination::Header,
                        Destination::Header.words(),
                    ))
                    .about(Some(&about))
                    .note(Some(MENU_NOTE))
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
        let index = f.index;
        let edit = match label.as_str() {
            SPLIT_ELSEWHERE => {
                self.panel = Some(Panel::Split {
                    key: l.key.clone(),
                    span,
                    at: String::new(),
                    refusal: None,
                });
                return;
            }
            JOIN => prev.map(|p| Edit::Merge {
                layout: l.key.clone(),
                index: p.index,
            }),
            ADD_AFTER => Some(Edit::AddField {
                layout: l.key.clone(),
            }),
            NAME_IT => {
                let of = FormFor::Field {
                    layout: l.key.clone(),
                    index,
                    part: Part::Name,
                };
                let offered = list.and_then(|x| x.sources.first().cloned());
                self.panel = Some(Panel::Field {
                    key: l.key.clone(),
                    index,
                    span,
                    name: if f.filler {
                        String::new()
                    } else {
                        f.name.clone()
                    },
                    ty: if f.filler {
                        String::new()
                    } else {
                        f.ty.clone()
                    },
                    source: Box::new(SourceChoice::new(of, offered)),
                    refusal: None,
                });
                return;
            }
            TAKE_AWAY => Some(Edit::RemoveField {
                layout: l.key.clone(),
                index,
            }),
            UNSURE | NOT_UNSURE => Some(Edit::StructureUnsure {
                layout: l.key.clone(),
                unsure: !l.unsure,
            }),
            SHOW_CODE => {
                let at = l
                    .accesses
                    .iter()
                    .find(|a| a.offset < span.1 && a.offset + a.width > span.0)
                    .and_then(|a| a.at);
                open_code(atlas, sel, l, at);
                return;
            }
            // The split proposed.
            _ => {
                if let Some(p) = &proposal {
                    self.before = None;
                    for e in p.edits.clone() {
                        if let Err(r) = send(atlas, e) {
                            self.menu_refused = Some(crate::words::refusal(&r));
                            return;
                        }
                    }
                    self.menu_refused = None;
                    self.before = Some((atlas.revision(), l.clone()));
                }
                return;
            }
        };
        if let Some(e) = edit {
            match send(atlas, e) {
                Ok(()) => {
                    self.menu_refused = None;
                    self.before = Some((atlas.revision(), l.clone()));
                }
                Err(r) => self.menu_refused = Some(crate::words::refusal(&r)),
            }
        }
    }

    /// The panel in the floating panel.
    fn panel(
        &mut self,
        ui: &mut Ui,
        atlas: &mut dyn Atlas,
        sel: &Selection,
        layout: Option<&Layout>,
    ) {
        let Some(panel) = &mut self.panel else { return };
        let mut close = false;
        let mut applied = false;
        match panel {
            Panel::Field {
                key,
                index,
                span,
                name,
                ty,
                source,
                refusal,
            } => {
                // ATL-55.14: the source panel in the panel's place while it is open.
                let ask = crate::components::Ask {
                    subject: None,
                    said: Some(name.trim().to_string()).filter(|n| !n.is_empty()),
                };
                if source
                    .panel_ui(ui, &*atlas, &ask, refusal.as_ref(), sel.line.as_ref())
                    .drawn()
                {
                    return;
                }
                let size = span.1 - span.0;
                let title = format!("Name bytes +{} to +{}", span.0, span.1);
                let structure = layout
                    .and_then(|l| l.name.clone())
                    .unwrap_or_else(|| "the structure".into());
                let about = format!("{size} bytes of {structure}, read as one value.");
                // The type's size, held to the field's bytes (board `FieldMenu`): a type that
                // does not fill them is refused beside it, with the fixes.
                let typed_size = layout
                    .and_then(|l| l.of.as_ref())
                    .filter(|_| !ty.trim().is_empty())
                    .and_then(|of| {
                        atlas
                            .field_type_size(
                                atlas.revision(),
                                &atlas_api::TypeSizeAt {
                                    function: of.function.clone(),
                                    spelling: ty.trim().to_string(),
                                },
                            )
                            .ok()
                            .flatten()
                    });
                let fits = typed_size.is_none_or(|n| n == size);
                let wide = width_type(size);
                let ty_refusal = (!fits).then(|| {
                    format!(
                        "{} is {} bytes. The field is {size} bytes here.",
                        ty.trim(),
                        typed_size.unwrap_or(0)
                    )
                });
                let use_wide = wide.map(|w| format!("Use {w}"));
                let split_first = typed_size
                    .filter(|n| *n < size)
                    .map(|n| format!("Split at +{} first", span.0 + n));
                let fixes: Vec<&str> = [use_wide.as_deref(), split_first.as_deref()]
                    .into_iter()
                    .flatten()
                    .collect();
                let name_refusal = match refusal {
                    Some(Refusal::Refused {
                        field: Some(f),
                        why,
                    }) if f == "name" => Some(why.clone()),
                    _ => None,
                };
                let general = match refusal {
                    Some(Refusal::Refused { field: Some(f), .. }) if f == "name" => None,
                    Some(r) => Some(crate::words::refusal(r)),
                    None => None,
                };
                let mut parts = vec![
                    PanelPart::Field(
                        PanelField::new("name", "name", name).current(true).refusal(
                            name_refusal
                                .as_deref()
                                .map(|text| crate::atoms::Refusal { text, fixes: &[] }),
                        ),
                    ),
                    PanelPart::Field(PanelField::new("type", "type", ty).refusal(
                        ty_refusal.as_deref().map(|text| crate::atoms::Refusal {
                            text,
                            fixes: &fixes,
                        }),
                    )),
                ];
                if let Some(g) = &general {
                    parts.push(PanelPart::Refused(g));
                }
                let (kind, text, open) = source_words(source);
                let source_row = SourceRow {
                    kind,
                    text: &text,
                    required: true,
                    open,
                };
                let why_not = if name.trim().is_empty() {
                    Some("needs a name")
                } else if !fits {
                    Some("needs a type that fits, and a source")
                } else {
                    None
                };
                let id = Id::new(("field-panel", &*key, *index));
                let mut chosen_source = None;
                let action = EditPanel::new(id, &title, Destination::Header)
                    .about(Some(&about))
                    .parts(parts)
                    .source(Some(source_row))
                    .apply("Apply", why_not)
                    .show(ui);
                match action {
                    Some(PanelAction::Edited(k, text)) => {
                        if k == "name" {
                            *name = text;
                        } else {
                            *ty = text;
                        }
                        *refusal = None;
                    }
                    Some(PanelAction::Fix(_, k)) => match fixes.get(k) {
                        Some(f) if f.starts_with("Use ") => {
                            *ty = f.trim_start_matches("Use ").to_string()
                        }
                        Some(_) => {
                            if let Some(n) = typed_size {
                                let _ = send(
                                    atlas,
                                    Edit::Split {
                                        layout: key.clone(),
                                        at: span.0 + n,
                                    },
                                );
                                close = true;
                            }
                        }
                        None => {}
                    },
                    Some(PanelAction::ChangeSource) => source.toggle(),
                    Some(PanelAction::Apply) if why_not.is_none() => {
                        chosen_source = Some(source.source().map(|(s, _)| s));
                    }
                    Some(PanelAction::Cancel) => close = true,
                    _ => {}
                }
                if let Some(src) = chosen_source {
                    match src {
                        Err(r) => *refusal = Some(r),
                        Ok(src) => {
                            let mut edits = vec![Edit::Field {
                                layout: key.clone(),
                                index: *index,
                                part: Part::Name,
                                text: name.trim().to_string(),
                                source: src.clone(),
                            }];
                            if !ty.trim().is_empty() {
                                edits.push(Edit::Field {
                                    layout: key.clone(),
                                    index: *index,
                                    part: Part::Type,
                                    text: ty.trim().to_string(),
                                    source: src,
                                });
                            }
                            *refusal = None;
                            if let Err(r) = send(atlas, Edit::together(edits)) {
                                *refusal = Some(r);
                            }
                            applied = refusal.is_none();
                        }
                    }
                }
            }
            Panel::Split {
                key,
                span,
                at,
                refusal,
            } => {
                let title = format!("Split bytes +{} to +{}", span.0, span.1);
                let about = "A field begins at the offset you type; the bytes before it keep \
                             their name.";
                let parsed = at
                    .trim()
                    .trim_start_matches('+')
                    .parse::<u64>()
                    .ok()
                    .filter(|a| span.0 < *a && *a < span.1);
                let why = format!("an offset inside: +{} to +{}", span.0 + 1, span.1 - 1);
                let parts = vec![PanelPart::Field(
                    PanelField::new("at", "at", at)
                        .current(true)
                        .note("an offset in bytes")
                        .refusal(
                            refusal
                                .as_deref()
                                .map(|text| crate::atoms::Refusal { text, fixes: &[] }),
                        ),
                )];
                let why_not = parsed.is_none().then_some(why.as_str());
                let action =
                    EditPanel::new(Id::new(("split-panel", &*key)), &title, Destination::Header)
                        .about(Some(about))
                        .parts(parts)
                        .apply("Split", why_not)
                        .show(ui);
                match action {
                    Some(PanelAction::Edited(_, text)) => {
                        *at = text;
                        *refusal = None;
                    }
                    Some(PanelAction::Apply) => {
                        if let Some(a) = parsed {
                            match send(
                                atlas,
                                Edit::Split {
                                    layout: key.clone(),
                                    at: a,
                                },
                            ) {
                                Ok(()) => applied = true,
                                Err(r) => *refusal = Some(crate::words::refusal(&r)),
                            }
                        }
                    }
                    Some(PanelAction::Cancel) => close = true,
                    _ => {}
                }
            }
            Panel::Kind { key, refusal } => {
                let Some(l) = layout.filter(|l| l.key == *key) else {
                    self.panel = None;
                    return;
                };
                let name = l.name.clone().unwrap_or_else(|| "It".into());
                let named = l.fields.len();
                let laid = format!(
                    "struct {name} {{ … {named} field{} … }};",
                    if named == 1 { "" } else { "s" }
                );
                let opaque = format!("typedef struct {name} {name};");
                // FreeBSD's structure as its header has it, each member at its offset.
                let freebsd = l.freebsd.as_ref().map(|f| {
                    let mut out = format!("{} ({})", f.structure, crate::words::plain(&f.at));
                    for m in &f.fields {
                        out.push_str(&format!("\n  +{:<4} {} {}", m.offset, m.ty, m.name));
                    }
                    out
                });
                let cards = vec![
                    ChoiceCard {
                        title: "Laid out field by field",
                        text: "Callers read and write its fields.",
                        code: Some(&laid),
                        fields: Vec::new(),
                        disabled: None,
                    },
                    ChoiceCard {
                        title: "Opaque",
                        text: "Callers only pass a pointer around and never look inside. The \
                               fields you named stay in the tool as reading aids.",
                        code: Some(&opaque),
                        fields: Vec::new(),
                        disabled: None,
                    },
                    ChoiceCard {
                        title: "The same as a FreeBSD structure…",
                        text: "Its layout is taken from FreeBSD's header and checked against \
                               every measured access before it is accepted.",
                        code: freebsd.as_deref(),
                        fields: Vec::new(),
                        disabled: freebsd
                            .is_none()
                            .then_some("No FreeBSD structure agrees with every measured access."),
                    },
                ];
                let chosen = if l.opaque { 1 } else { 0 };
                let legend = format!("{name} is…");
                let tk = Tokens::of(ui.ctx());
                ui.label(
                    RichText::new(KIND_TITLE)
                        .font(tk.bold_in(ui.ctx(), tk.text.body))
                        .color(tk.colour.bright),
                );
                let picked = ChoiceCards::new(Id::new(("kind", &*key)), &cards, chosen)
                    .legend(Some(&legend))
                    .show(ui);
                if let Some(r) = refusal.as_deref() {
                    crate::blocks::Refused::new(r)
                        .note(crate::words::NOTHING_CHANGED)
                        .show(ui);
                }
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "A FreeBSD layout that disagrees with a measured access is refused \
                             here, with the field that does not fit.",
                        )
                        .font(tk.font(tk.text.small))
                        .color(tk.colour.muted),
                    )
                    .wrap(),
                );
                // ATL-55.13 (docs/ui/redesign.md 12.4): the doubt is marked from a field's menu.
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add(crate::atoms::Button::new(
                            "Back to the evidence",
                            crate::atoms::ButtonKind::Secondary,
                        ))
                        .clicked()
                    {
                        close = true;
                    }
                });
                let edit = match picked {
                    Some(ChoiceAction::Picked(0)) => Some(Edit::Opaque {
                        layout: key.clone(),
                        opaque: false,
                    }),
                    Some(ChoiceAction::Picked(1)) => Some(Edit::Opaque {
                        layout: key.clone(),
                        opaque: true,
                    }),
                    Some(ChoiceAction::Picked(2)) => Some(Edit::TakeFreebsd {
                        layout: key.clone(),
                    }),
                    _ => None,
                };
                if let Some(e) = edit {
                    match send(atlas, e) {
                        Ok(()) => *refusal = None,
                        Err(r) => *refusal = Some(crate::words::refusal(&r)),
                    }
                }
            }
        }
        if close || applied {
            self.panel = None;
        }
    }
}

/// The type of an integer `size` bytes wide, as a fix offers it.
fn width_type(size: u64) -> Option<&'static str> {
    Some(match size {
        1 => "uint8_t",
        2 => "uint16_t",
        4 => "uint32_t",
        8 => "uint64_t",
        _ => return None,
    })
}

/// The form a step's source is asked of.
fn form_of(l: &Layout, s: &StepItem, key: &str) -> FormFor {
    match (s.kind, l.fields.iter().find(|f| Some(f.offset) == s.offset)) {
        (StepKind::Field, Some(f)) => FormFor::Field {
            layout: key.into(),
            index: f.index,
            part: Part::Name,
        },
        _ => FormFor::Structure { layout: key.into() },
    }
}

/// The edits an answer typed into a step's card makes, or why it makes none: a structure's name,
/// a field's `type name`, with the card's source.
fn own_edits(
    l: &Layout,
    s: &StepItem,
    typed: &str,
    source: Option<&SourceChoice>,
    list: &StepList,
) -> Option<Result<Vec<Edit>, String>> {
    let src = match source {
        Some(c) => c
            .source()
            .map(|(s, _)| s)
            .map_err(|r| crate::words::refusal(&r)),
        None => list
            .sources
            .first()
            .map(|o| o.pick.clone())
            .ok_or_else(|| "say how you know: no source is offered".to_string()),
    };
    let src = match src {
        Ok(s) => s,
        Err(why) => return Some(Err(why)),
    };
    let typed = typed.trim();
    match s.kind {
        StepKind::Size => Some(match typed_bytes(typed) {
            Some(size) => Ok(vec![Edit::StructureSize {
                layout: l.key.clone(),
                size,
                source: src,
            }]),
            None => Err("a number of bytes: 16 or 0x10".into()),
        }),
        StepKind::Structure => Some(Ok(vec![Edit::Structure {
            layout: l.key.clone(),
            name: typed.to_string(),
            source: src,
        }])),
        StepKind::Field => {
            let f = l.fields.iter().find(|f| Some(f.offset) == s.offset)?;
            let (ty, name) = match typed.rsplit_once(' ') {
                Some((ty, name)) => (Some(ty.trim().to_string()), name.trim().to_string()),
                None => (None, typed.to_string()),
            };
            let mut out = vec![Edit::Field {
                layout: l.key.clone(),
                index: f.index,
                part: Part::Name,
                text: name,
                source: src.clone(),
            }];
            if let Some(ty) = ty.filter(|t| *t != f.ty) {
                out.push(Edit::Field {
                    layout: l.key.clone(),
                    index: f.index,
                    part: Part::Type,
                    text: ty,
                    source: src,
                });
            }
            Some(Ok(out))
        }
        _ => None,
    }
}

/// Whether the step takes the size typed: the code hands on a number with the pointer, and
/// whoever reads it as the length says so (atl-107.95).
fn takes_size(s: &StepItem) -> bool {
    s.kind == StepKind::Size && s.form && model::open(s)
}

/// A number of bytes as typed: `16` or `0x10`.
fn typed_bytes(typed: &str) -> Option<u64> {
    let bytes = match typed.strip_prefix("0x") {
        Some(hex) => u64::from_str_radix(hex, 16),
        None => typed.parse(),
    };
    bytes.ok().filter(|b| *b > 0)
}

/// The code of the function the structure is the argument of, at `at`: Functions shows it.
fn open_code(atlas: &dyn Atlas, sel: &mut Selection, l: &Layout, at: Option<u64>) {
    let Some(of) = &l.of else { return };
    sel.function = Some(of.function.clone());
    sel.step = None;
    if let (Some(at), Ok(c)) = (at, atlas.function_c(atlas.revision(), &of.function)) {
        if let Some(line) = super::evidence::line_of(&c, at) {
            sel.scroll = Some(line);
            sel.token = Some(atlas_api::TokenAt {
                function: of.function.clone(),
                line,
                token: 0,
            });
        }
    }
    sel.show_code = true;
}

/// The material (board `Structures`): its head, the hint of what is outlined, the byte map, the
/// field table and the note under it. A field's menu asked, at the pointer; and whether the kind
/// of structure was asked.
fn material(
    ui: &mut Ui,
    l: &Layout,
    span: Option<model::Span>,
    changed: &[model::Span],
    edited: bool,
) -> (Option<(usize, egui::Pos2)>, bool) {
    let tk = Tokens::of(ui.ctx());
    let c = &tk.colour;
    let mut menu = None;
    let mut kind = false;
    ui.spacing_mut().item_spacing.y = tk.space.card_gap;
    let size = model::layout_size(l);
    let name = l.name.clone().unwrap_or_else(|| {
        crate::words::layout_key(&l.key).unwrap_or_else(|| "this structure".into())
    });
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = tk.space.gap;
        ui.label(
            RichText::new("Layout")
                .font(tk.bold_in(ui.ctx(), tk.text.body))
                .color(c.bright),
        );
        ui.label(
            RichText::new(format!(
                "the {size} {} of {name}, as the code touches them",
                if size == 1 { "byte" } else { "bytes" }
            ))
            .font(tk.font(tk.text.body))
            .color(c.muted),
        );
    });
    if ui
        .add(crate::atoms::Button::new(KIND_BUTTON, crate::atoms::ButtonKind::Secondary).small())
        .clicked()
    {
        kind = true;
    }
    let hint = match (span.is_some(), edited && !changed.is_empty()) {
        (true, true) => {
            Some("Outlined: the bytes this step names. Green: changed by your last edit.")
        }
        (true, false) => Some("Outlined: the bytes this step names."),
        (false, true) => Some("Green: changed by your last edit."),
        (false, false) => None,
    };
    if let Some(h) = hint {
        ui.label(RichText::new(h).font(tk.font(tk.text.small)).color(c.teal));
    }
    let cells = model::layout_cells(l, span, changed);
    let spans = model::layout_spans(l);
    match ByteMap::new(&cells).show(ui) {
        Some(ByteAction::Menu(b)) => {
            let row = spans
                .iter()
                .position(|(s, e)| *s <= b as u64 && (b as u64) < *e);
            let pos = ui.ctx().pointer_interact_pos().unwrap_or_default();
            menu = row.map(|r| (r, pos));
        }
        Some(ByteAction::Clicked(_)) | None => {}
    }
    let rows = model::layout_rows(l, span, changed);
    if let Some(TableAction::Menu(i, pos)) = FieldTable::new(&rows).show(ui) {
        menu = Some((i, pos));
    }
    ui.add(
        egui::Label::new(
            RichText::new(MEASURED_NOTE)
                .font(tk.font(tk.text.small))
                .color(c.muted),
        )
        .wrap(),
    );
    (menu, kind)
}

/// The queue (board `Structures`): the API structures in the queue's groups, each with what is
/// left of it. The structure clicked, by its key.
fn queue(
    ui: &mut Ui,
    _t: &Tokens,
    layouts: &Result<atlas_api::Layouts, Refusal>,
    selected: Option<&str>,
) -> Option<String> {
    let l = match layouts {
        Err(r) => {
            crate::views::unread(ui, r);
            return None;
        }
        Ok(l) => l,
    };
    let groups = api_groups(l, selected);
    let scope = QueueScope {
        label: SCOPE.into(),
        choices: vec![super::functions::library_choice(&l.library)],
        chosen: 0,
        menus: vec![Vec::new()],
        menu_first: vec![false],
        note: format!(
            "Every structure an exported function of {} takes or returns.",
            l.library
        ),
        note_hover: Some(crate::words::plain(&l.progress)),
    };
    let action = Queue::new("structures", &groups)
        .scope(Some(&scope))
        .show(ui);
    let tk = Tokens::of(ui.ctx());
    ui.add(
        egui::Label::new(
            RichText::new(FOOTER)
                .font(tk.font(tk.text.small))
                .color(tk.colour.muted),
        )
        .wrap(),
    );
    match action {
        Some(QueueAction::Open(k)) => k.strip_prefix("api:").map(str::to_string),
        _ => None,
    }
}

/// The API structures in the queue's groups (board `Structures`): conflicts where there are any,
/// your move, later, ready; each row with what is left of it (ATL-55.9).
pub fn api_groups(l: &atlas_api::Layouts, selected: Option<&str>) -> Vec<QueueGroup> {
    let notes = [
        ("Conflicts", "A name of yours disagrees with a measurement."),
        ("Your move", "Only a decision of yours is missing."),
        (
            "Later",
            "No access measured yet, so there is nothing to lay out.",
        ),
        ("Ready", "In the header, signed off by you."),
    ];
    crate::words::QUEUE_GROUPS
        .iter()
        .filter_map(|(title, ids, _)| {
            let note = notes.iter().find(|(n, _)| n == title)?.1;
            let rows: Vec<QueueRow> = l
                .rows
                .iter()
                .filter(|r| {
                    if *title == "Conflicts" {
                        r.contradiction
                    } else {
                        !r.contradiction && ids.contains(&r.group.as_str())
                    }
                })
                .map(|r| QueueRow {
                    key: format!("api:{}", r.key),
                    title: r.name.clone().unwrap_or_else(|| {
                        crate::words::layout_row(&r.key).unwrap_or_else(|| r.key.clone())
                    }),
                    side: None,
                    note: if r.contradiction {
                        "conflicts with what is measured".into()
                    } else if r.group == "ready" {
                        "ready".into()
                    } else {
                        crate::words::structure_left(&r.left)
                    },
                    tag: r.name.is_none().then(|| "no name yet".to_string()),
                    selected: selected == Some(r.key.as_str()),
                    hover: Some(r.key.clone()),
                    remark: None,
                })
                .collect();
            let (tone, folded, always) = match *title {
                "Conflicts" => (RowTone::Conflict, false, false),
                "Your move" => (RowTone::Move, false, true),
                "Ready" => (RowTone::Ready, true, true),
                _ => (RowTone::Plain, true, true),
            };
            if rows.is_empty() && !always {
                return None;
            }
            let apart = folded;
            let folded = folded && !rows.iter().any(|r| r.selected);
            Some(QueueGroup {
                key: ids.join("+"),
                title: title.to_string(),
                count: rows.len(),
                note: note.into(),
                tone,
                rows,
                folded,
                apart,
            })
        })
        .collect()
}

/// The kinds of source, as a line under the steps (board `Structures`).
pub fn kinds_legend(ui: &mut Ui) {
    let tk = Tokens::of(ui.ctx());
    let c = &tk.colour;
    let mut job = egui::text::LayoutJob::default();
    let font = tk.font(tk.text.small);
    let parts = [
        (SourceKind::Measured, "the tool read it from the code"),
        (SourceKind::Freebsd, "taken from its headers"),
        (SourceKind::You, "your own reading"),
        (SourceKind::Model, "a model's reading"),
    ];
    for (k, (kind, words)) in parts.iter().enumerate() {
        if k > 0 {
            job.append(" · ", 0.0, egui::TextFormat::simple(font.clone(), c.muted));
        }
        job.append(
            kind.words(),
            0.0,
            egui::TextFormat::simple(font.clone(), tk.tone(tk.source(*kind).tone)),
        );
        job.append(
            &format!(" {words}"),
            0.0,
            egui::TextFormat::simple(font.clone(), c.soft),
        );
    }
    job.wrap.max_width = ui.available_width();
    ui.add(egui::Label::new(job).wrap());
}

/// The words a trial's lines say, for a test: what is taken away and put in.
pub fn trial_words(lines: &[DiffLine]) -> Vec<String> {
    model::trial_lines(lines)
        .into_iter()
        .map(|(_, s)| s)
        .collect()
}
