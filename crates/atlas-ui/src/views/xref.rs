//! The code view's cross-references (ATL-59.10, ATL-59.12; boards `Menus`, `CodePanel`).
//!
//! - **Every function that touches a global**: the token menu's "Show every function that touches
//!   it" opens [`Touching`] in the evidence's place: each function whose code reads, writes or
//!   takes the address of the global, every access with what it does, from measured/'s scan, a
//!   click going to the access in that function's C; and what the scan cannot see.
//! - **Find over the whole library**: [`LibraryFind`] runs atlas-api's `Job::Find` in Find's own
//!   row with Cancel beside it (as stage 8's jobs run in their rows, through the same
//!   [`JobsView`]), and lists what it found under the bar, a click going to the match. Nothing is
//!   decompiled on this thread: the job reads the C on one of its own, reusing what was read.

use atlas_api::{Atlas, FindAsk, FunctionId, Job, LibraryFound, Refusal};
use egui::{RichText, Ui, WidgetInfo, WidgetType};

use super::jobs::{JobsView, Shown};
use crate::atoms::{Button, ButtonKind};
use crate::blocks::evidence::{EvidenceColumn, EvidenceItem};
use crate::blocks::job_row::{JobRow, RowLook};
use crate::theme::{SourceKind, Tokens};
use crate::words;

/// Where a click on a cross-reference goes: a function's C, at the instruction of an access, or
/// at a match of Find.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Jump {
    Access {
        function: FunctionId,
        at: u64,
    },
    Match {
        function: FunctionId,
        line: usize,
        token: usize,
    },
}

impl Jump {
    pub fn function(&self) -> &FunctionId {
        match self {
            Jump::Access { function, .. } | Jump::Match { function, .. } => function,
        }
    }
}

/// The label of the panel's Close.
pub const CLOSE_TOUCHING: &str = "Close the functions that touch it";

/// The panel of every function that touches a global: the library, the address the code names,
/// and the global as the code names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Touching {
    pub library: String,
    pub address: u64,
    pub name: String,
}

/// What the person did in the panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TouchingOut {
    Open,
    Close,
    Jump(Jump),
}

impl Touching {
    pub fn ui(&self, ui: &mut Ui, atlas: &dyn Atlas) -> TouchingOut {
        let t = Tokens::of(ui.ctx());
        let about = words::touching(&self.name);
        let answer = atlas.touches(atlas.revision(), &self.library, self.address);
        let mut out = TouchingOut::Open;
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = t.space.card_gap;
            match &answer {
                Err(Refusal::Loading) => {
                    EvidenceColumn::new(&about, &[]).empty("…").show(ui);
                }
                Err(r) => {
                    let why = words::refusal(r);
                    EvidenceColumn::new(&about, &[]).empty(&why).show(ui);
                }
                Ok(found) => {
                    let items: Vec<EvidenceItem> = found
                        .functions
                        .iter()
                        .map(|f| EvidenceItem {
                            kind: Some(SourceKind::Measured),
                            text: words::toucher(f),
                            place: words::toucher_place(f),
                            jump: !f.touches.is_empty(),
                            hover: None,
                        })
                        .collect();
                    let note = words::touches_note(found);
                    if let Some(k) = EvidenceColumn::new(&about, &items)
                        .empty(words::NO_TOUCH)
                        .note(&note)
                        .show(ui)
                    {
                        let f = &found.functions[k];
                        if let Some(first) = f.touches.first() {
                            out = TouchingOut::Jump(Jump::Access {
                                function: f.function.clone(),
                                at: first.at,
                            });
                        }
                    }
                }
            }
            let b = ui.add(
                Button::new("Close", ButtonKind::Secondary)
                    .small()
                    .named(CLOSE_TOUCHING),
            );
            if b.clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                out = TouchingOut::Close;
            }
        });
        out
    }
}

/// The label of the Cancel in Find's row.
pub const CANCEL_FIND: &str = "Cancel the search";

/// Find over the whole library: the search running or finished, its row and what it found.
#[derive(Default)]
pub struct LibraryFind {
    jobs: JobsView,
    /// What was last asked: what the row and the list are of.
    pub ask: Option<FindAsk>,
    /// Asked while another search was being cancelled: started once that one has ended.
    pending: Option<FindAsk>,
}

impl LibraryFind {
    /// Whether a search runs.
    pub fn running(&self) -> bool {
        self.jobs.running()
    }

    /// `ask` searched for: the search running for another asked to stop first, this one started
    /// once it has ended. One that asks what was found already at this revision starts nothing.
    pub fn start(&mut self, atlas: &mut dyn Atlas, ask: FindAsk) {
        if ask.text.trim().is_empty() {
            return;
        }
        if self.jobs.running() {
            if self.ask.as_ref() == Some(&ask) {
                return;
            }
            self.jobs.cancel();
            self.pending = Some(ask.clone());
            self.ask = Some(ask);
            return;
        }
        if self.ask.as_ref() == Some(&ask) && self.found(atlas).is_some() {
            return;
        }
        self.ask = Some(ask.clone());
        let mut status = None;
        self.jobs.start(
            atlas,
            Job::Find {
                library: ask.library,
                text: ask.text,
            },
            &mut status,
        );
    }

    /// The search asked to stop.
    pub fn cancel(&mut self) {
        self.pending = None;
        self.jobs.cancel();
    }

    /// Read every frame: the search's progress, and once it ended, it finished; a search asked
    /// meanwhile started.
    pub fn poll(&mut self, ctx: &egui::Context, atlas: &mut dyn Atlas) {
        self.jobs.poll(ctx, atlas);
        if !self.jobs.running() {
            if let Some(ask) = self.pending.take() {
                self.ask = None;
                self.start(atlas, ask);
            }
        }
    }

    /// What the last search found, where it finished at this revision.
    pub fn found(&self, atlas: &dyn Atlas) -> Option<LibraryFound> {
        let ask = self.ask.as_ref()?;
        let done = matches!(
            self.jobs.of(|j| matches!(j, Job::Find { .. })),
            Some(Shown::Done(_))
        );
        if !done {
            return None;
        }
        atlas.library_find(atlas.revision(), ask).ok()
    }

    /// Its row, under Find's bar, and what it found: the match clicked.
    pub fn ui(&mut self, ui: &mut Ui, atlas: &dyn Atlas, room: f32) -> Option<Jump> {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let ask = self.ask.clone()?;
        let title = words::finding(&ask.text, &ask.library);
        if let Some(why) = self.jobs.refused_of(|j| matches!(j, Job::Find { .. })) {
            JobRow::new(why, RowLook::Failed).label(&title).show(ui);
            return None;
        }
        match self.jobs.of(|j| matches!(j, Job::Find { .. })) {
            Some(Shown::Running { done, total, .. }) => {
                let under = words::finding_progress(done, total);
                if JobRow::new("", RowLook::Running)
                    .title(&title)
                    .under(Some(&under))
                    .button(words::CANCEL, ButtonKind::Secondary, Some(CANCEL_FIND))
                    .label(&title)
                    .show(ui)
                    .button
                {
                    self.cancel();
                }
                return None;
            }
            Some(Shown::Failed(why)) => {
                JobRow::new(&why, RowLook::Failed).label(&title).show(ui);
                return None;
            }
            Some(Shown::Done(_)) => {}
            None => return None,
        }
        let found = self.found(atlas)?;
        let mut jump = None;
        ui.label(
            RichText::new(words::found(&found))
                .font(t.font(t.text.small))
                .color(c.soft),
        );
        if found.functions.is_empty() {
            return None;
        }
        egui::Frame::new()
            .fill(c.sunken)
            .stroke(egui::Stroke::new(1.0, c.line))
            .corner_radius(t.radius.frame)
            .inner_margin(egui::Margin::symmetric(10, 6))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("library-found")
                    .max_height(room)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = t.space.tight;
                        for f in &found.functions {
                            ui.label(
                                RichText::new(&f.name)
                                    .font(t.bold_in(ui.ctx(), t.text.small))
                                    .color(c.bright),
                            );
                            for l in &f.lines {
                                let row = ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = t.space.small;
                                    ui.label(
                                        RichText::new(words::found_line(l.line))
                                            .font(t.font(t.text.small))
                                            .color(c.muted),
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&l.text)
                                                .font(t.font(t.text.small))
                                                .color(c.teal),
                                        )
                                        .truncate()
                                        .sense(egui::Sense::click()),
                                    )
                                });
                                let r = row.inner;
                                let label =
                                    format!("found: {} {}", f.name, words::found_line(l.line));
                                r.widget_info(|| {
                                    WidgetInfo::labeled(WidgetType::Button, true, &label)
                                });
                                if r.clicked() {
                                    jump = Some(Jump::Match {
                                        function: f.function.clone(),
                                        line: l.line,
                                        token: l.tokens.first().copied().unwrap_or(0),
                                    });
                                }
                            }
                        }
                    });
            });
        jump
    }
}
