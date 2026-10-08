//! ATL-51: the Review view. The pull request under review, as the Review job left it: the verdict
//! for the whole of it, each check with what it found, and what it changes library by library,
//! each part before and after with its sources. A change clicked opens below: its library's header
//! and its function's manual page and C as the lines that differ, each scrolled sideways where a
//! line is longer than the view. Copy summary puts the verdict and a note per change on the clipboard: nothing is sent
//! anywhere.

use egui::{RichText, Ui};

use atlas_api::{Atlas, DiffKind, DiffLine, Outcome, Refusal, Review, ReviewChange, Verdict};

use crate::theme::Theme;

/// What the view asks of the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReviewAction {
    /// File > Review pull request…'s form.
    Ask,
}

#[derive(Default)]
pub struct ReviewView {
    /// The change open, by its number in the review.
    pub open: Option<usize>,
    /// The review the change open is of, by its head: another review opens none.
    of: Option<String>,
}

/// The label a change's row is found by.
pub fn row_label(c: &ReviewChange) -> String {
    format!("{} {} ({})", c.kind.words(), c.subject, c.state.words())
}

/// What Copy summary says it did.
pub const COPIED: &str = "copied the review's summary";

/// How a check's outcome is drawn.
fn colour(t: &Theme, o: Outcome) -> egui::Color32 {
    match o {
        Outcome::Pass => t.green,
        Outcome::Fail => t.red,
        Outcome::CannotVerify => t.amber,
    }
}

fn short(commit: &str) -> &str {
    &commit[..commit.len().min(12)]
}

/// Lines of a difference under their title, coloured as a unified diff is read. A line is never
/// wrapped (a diff is read by its columns) nor drawn past the view: the lines scroll sideways.
fn diff_lines(ui: &mut Ui, t: &Theme, title: &str, lines: &[DiffLine]) {
    if lines.is_empty() {
        return;
    }
    ui.add_space(4.0);
    ui.label(RichText::new(title).color(t.fg).strong());
    egui::ScrollArea::horizontal()
        .id_salt(("review-diff", title))
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for l in lines {
                diff_line(ui, t, l);
            }
        });
}

fn diff_line(ui: &mut Ui, t: &Theme, l: &DiffLine) {
    let colour = match l.kind {
        DiffKind::Added => t.green,
        DiffKind::Removed => t.red,
        DiffKind::Skipped => t.dim,
        DiffKind::Same => t.soft,
    };
    ui.add(
        egui::Label::new(
            RichText::new(l.unified())
                .monospace()
                .size(t.small)
                .color(colour),
        )
        .extend(),
    );
}

impl ReviewView {
    /// The view; what it asks of the window, where it asks.
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        atlas: &dyn Atlas,
        status: &mut Option<String>,
    ) -> Option<ReviewAction> {
        let r = match atlas.review(atlas.revision()) {
            Ok(r) => r,
            Err(Refusal::Loading) => {
                ui.label(RichText::new("Loading…").color(t.dim));
                return None;
            }
            Err(r) => {
                ui.add(
                    egui::Label::new(RichText::new(crate::words::refusal(&r)).color(t.dim)).wrap(),
                );
                ui.add_space(6.0);
                return ui
                    .button("Review pull request…")
                    .clicked()
                    .then_some(ReviewAction::Ask);
            }
        };
        if self.of.as_deref() != Some(r.head.as_str()) {
            self.of = Some(r.head.clone());
            self.open = None;
        }
        let mut asked = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                asked = self.head(ui, t, &r, status);
                ui.add_space(6.0);
                self.checks(ui, t, &r);
                ui.add_space(6.0);
                self.changes(ui, t, &r);
                if let Some(id) = self.open {
                    ui.separator();
                    self.detail(ui, t, atlas, &r, id);
                }
            });
        asked
    }

    fn head(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        r: &Review,
        status: &mut Option<String>,
    ) -> Option<ReviewAction> {
        let mut asked = None;
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!(
                    "pull request {}: base {} (the merge base), head {}",
                    r.pr,
                    short(&r.base),
                    short(&r.head)
                ))
                .color(t.bright),
            );
            if ui.button("Copy summary").clicked() {
                ui.ctx().copy_text(r.summary.clone());
                *status = Some(COPIED.into());
            }
            if ui.button("Review another…").clicked() {
                asked = Some(ReviewAction::Ask);
            }
        });
        let (words, c) = match &r.verdict {
            Verdict::Accept => ("accept: every check passes".to_string(), t.green),
            v @ Verdict::Reject { .. } => (crate::words::plain(&v.words()), t.red),
        };
        ui.add(egui::Label::new(RichText::new(words).strong().color(c)).wrap());
        ui.label(
            RichText::new(
                "read and checked here; nothing of the pull request was run, nothing is sent",
            )
            .size(t.small)
            .color(t.dim),
        );
        asked
    }

    fn checks(&mut self, ui: &mut Ui, t: &Theme, r: &Review) {
        egui::CollapsingHeader::new(
            RichText::new(format!("Checks ({})", r.checks.len()))
                .color(t.bright)
                .strong(),
        )
        .default_open(true)
        .show(ui, |ui| {
            for c in &r.checks {
                let head = RichText::new(format!(
                    "[{}] {}: {}",
                    c.outcome.words(),
                    c.check,
                    crate::words::plain(&c.said)
                ))
                .color(colour(t, c.outcome));
                if c.lines.is_empty() {
                    ui.add(egui::Label::new(head).wrap());
                    continue;
                }
                egui::CollapsingHeader::new(head)
                    .id_salt(("review-check", &r.head, &c.check))
                    .default_open(c.outcome != Outcome::Pass)
                    .show(ui, |ui| {
                        for l in &c.lines {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(crate::words::plain(l))
                                        .size(t.small)
                                        .monospace()
                                        .color(t.soft),
                                )
                                .wrap(),
                            );
                        }
                    });
            }
        });
    }

    fn changes(&mut self, ui: &mut Ui, t: &Theme, r: &Review) {
        egui::CollapsingHeader::new(
            RichText::new(format!("Changes ({})", r.changes.len()))
                .color(t.bright)
                .strong(),
        )
        .default_open(true)
        .show(ui, |ui| {
            if r.changes.is_empty() {
                ui.label(
                    RichText::new(
                        "nothing that goes to the header, nothing for reading only and no set changes",
                    )
                    .color(t.dim),
                );
            }
            let mut libraries: Vec<&str> = Vec::new();
            for c in &r.changes {
                if !libraries.contains(&c.library.as_str()) {
                    libraries.push(&c.library);
                }
            }
            for lib in libraries {
                egui::CollapsingHeader::new(RichText::new(lib).color(t.fg))
                    .id_salt(("review-library", &r.head, lib))
                    .default_open(true)
                    .show(ui, |ui| {
                        for c in r.changes.iter().filter(|c| c.library == lib) {
                            self.change(ui, t, c);
                        }
                    });
            }
        });
    }

    fn change(&mut self, ui: &mut Ui, t: &Theme, c: &ReviewChange) {
        let open = self.open == Some(c.id);
        if ui.selectable_label(open, row_label(c)).clicked() {
            self.open = if open { None } else { Some(c.id) };
        }
        let side = |s: &Option<String>| s.clone().unwrap_or_else(|| "(none)".into());
        ui.indent(("review-change", c.id), |ui| {
            for f in &c.fields {
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "{}: {} → {}",
                            f.field,
                            side(&f.before),
                            side(&f.after)
                        ))
                        .size(t.small)
                        .color(t.soft),
                    )
                    .wrap(),
                );
            }
            if open {
                for s in &c.sources {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("source: {}", crate::words::plain(s)))
                                .size(t.small)
                                .color(t.dim),
                        )
                        .wrap(),
                    );
                }
            }
        });
    }

    fn detail(&mut self, ui: &mut Ui, t: &Theme, atlas: &dyn Atlas, r: &Review, id: usize) {
        let Some(c) = r.changes.get(id) else {
            return;
        };
        ui.label(
            RichText::new(format!("{} — {}", row_label(c), c.file))
                .color(t.bright)
                .strong(),
        );
        let d = match atlas.review_detail(atlas.revision(), id) {
            Ok(d) => d,
            Err(r) => {
                ui.label(RichText::new(crate::words::refusal(&r)).color(t.dim));
                return;
            }
        };
        for n in &d.notes {
            ui.add(
                egui::Label::new(
                    RichText::new(crate::words::plain(n))
                        .size(t.small)
                        .color(t.dim),
                )
                .wrap(),
            );
        }
        diff_lines(ui, t, "Header", &d.header);
        diff_lines(ui, t, "Manual", &d.manual);
        diff_lines(ui, t, "C", &d.c);
    }
}
