//! ATL-2.7: the launcher, as the project view: open or create a project (a data directory), the
//! recent ones, the store it reads and the firmware it reads it at, and what there is to open in
//! it: its libraries and its sets.

use egui::{RichText, Ui};

use atlas_api::{Atlas, Configure, ProjectChange, ProjectProgress, Refusal};

use crate::theme::Theme;
use crate::views::step_panel;

/// What the project view asks of the shell: a project opened or made, a library opened (its first
/// function shown), or a set applied as the functions list's filter (ATL-14).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProjectAction {
    Open(String),
    Create(String),
    Library(String),
    Set(String),
    /// A library of the store with no measured/ file, measured (ATL-12).
    Measure(String),
}

#[derive(Default)]
pub struct ProjectView {
    pub open_dir: String,
    pub new_dir: String,
    pub store_dir: String,
    /// A refusal and the field it is about: `directory`, `store`, `firmware`.
    pub refusal: Option<(Option<String>, String)>,
    /// The field a menu command asked for: focused once.
    pub focus: Option<&'static str>,
    /// The progress last answered (ATL-31): shown dimmed while the next is computed.
    last_progress: Option<ProjectProgress>,
    /// A library that did not open, and why: under the table its Open is in (ATL-55.3).
    pub library_refused: Option<(String, String)>,
}

impl ProjectView {
    pub fn refused(&mut self, r: Refusal) {
        self.refusal = Some(match r {
            Refusal::Refused { field, why } => (field, why),
            other => (None, crate::words::refusal(&other)),
        });
    }

    fn refusal_of(&self, ui: &mut Ui, t: &Theme, field: &str) {
        if let Some((f, why)) = &self.refusal {
            if f.as_deref() == Some(field) || (f.is_none() && field == "directory") {
                let _ = t;
                crate::blocks::Refused::new(&crate::words::plain(why))
                    .precise(&crate::words::precise(why))
                    .show(ui);
            }
        }
    }

    fn dir_field(&mut self, ui: &mut Ui, label: &'static str, which: bool) -> egui::Response {
        let text = if which {
            &mut self.open_dir
        } else {
            &mut self.new_dir
        };
        let r = step_panel::field(ui, label, text, "a data directory");
        if self.focus == Some(label) {
            r.request_focus();
            self.focus = None;
        }
        r
    }

    pub fn ui(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        atlas: &mut dyn Atlas,
        recent: &[String],
        status: &mut Option<String>,
    ) -> Option<ProjectAction> {
        let mut action = None;
        let project = atlas.project(atlas.revision());
        // ATL-31: the progress is its own query, computed apart; until the one of this revision
        // is done, the one before it is shown dimmed and said to be computing.
        let (progress, settled) = match atlas.progress(atlas.revision()) {
            Ok(p) => {
                let settled = p.computing.is_empty();
                self.last_progress = Some(p.clone());
                (Some(p), settled)
            }
            Err(Refusal::Loading) => (
                self.last_progress.clone().map(|mut p| {
                    p.computing = p.libraries.iter().map(|l| l.library.clone()).collect();
                    p
                }),
                false,
            ),
            Err(r) => (
                Some(ProjectProgress {
                    notes: vec![format!(
                        "no progress is shown: {}",
                        crate::words::refusal(&r)
                    )],
                    ..ProjectProgress::default()
                }),
                true,
            ),
        };
        if !settled {
            ui.ctx().request_repaint_after(crate::cache::PROGRESS_AGAIN);
        }
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.label(
                    RichText::new("What there is to open")
                        .color(t.bright)
                        .strong(),
                );
                match &project {
                    Ok(p) => {
                        ui.label(RichText::new(format!("project {}", p.root)).color(t.fg));
                    }
                    Err(r) => {
                        ui.label(RichText::new(crate::words::refusal(r)).color(t.dim));
                    }
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    self.dir_field(ui, "project directory", true);
                    if ui.button("Open").clicked() {
                        action = Some(ProjectAction::Open(self.open_dir.trim().into()));
                    }
                });
                ui.horizontal(|ui| {
                    self.dir_field(ui, "new project directory", false);
                    if ui.button("Create").clicked() {
                        action = Some(ProjectAction::Create(self.new_dir.trim().into()));
                    }
                });
                self.refusal_of(ui, t, "directory");
                if !recent.is_empty() {
                    ui.label(
                        RichText::new("recent projects")
                            .size(t.small)
                            .color(t.muted),
                    );
                    for root in recent {
                        if ui.button(format!("Open {root}")).clicked() {
                            action = Some(ProjectAction::Open(root.clone()));
                        }
                    }
                }
                let Ok(p) = project else { return };
                ui.separator();
                ui.label(RichText::new("Store").color(t.bright));
                match &p.store {
                    Some(s) => {
                        ui.label(RichText::new(&s.root).color(t.fg));
                        for g in &s.groups {
                            ui.label(
                                RichText::new(format!(
                                    "{} · {} file(s) · {} bytes",
                                    g.group, g.files, g.bytes
                                ))
                                .size(t.small)
                                .color(t.soft),
                            );
                        }
                    }
                    None => {
                        ui.label(RichText::new("no store: point it at one").color(t.amber));
                    }
                }
                ui.horizontal(|ui| {
                    let r = step_panel::field(
                        ui,
                        "store directory",
                        &mut self.store_dir,
                        "~/ps4-abi-store",
                    );
                    if self.focus == Some("store directory") {
                        r.request_focus();
                        self.focus = None;
                    }
                    if ui.button("Point at the store").clicked() {
                        let change = ProjectChange::Store {
                            path: self.store_dir.trim().into(),
                        };
                        self.configure(atlas, change, status);
                    }
                });
                self.refusal_of(ui, t, "store");
                let mut picked = p.firmware.clone();
                ui.horizontal(|ui| {
                    let text = picked.clone().unwrap_or_else(|| "none".into());
                    egui::ComboBox::from_label("project firmware")
                        .selected_text(text)
                        .show_ui(ui, |ui| {
                            for f in &p.firmwares {
                                ui.selectable_value(&mut picked, Some(f.id.clone()), &f.text);
                            }
                        });
                    ui.label(RichText::new(&p.platform).size(t.small).color(t.dim));
                });
                if picked != p.firmware {
                    if let Some(firmware) = picked {
                        let change = ProjectChange::Firmware {
                            platform: p.platform.clone(),
                            firmware,
                        };
                        self.configure(atlas, change, status);
                    }
                }
                self.refusal_of(ui, t, "firmware");
                ui.separator();
                ui.label(RichText::new("Libraries").color(t.bright));
                egui::Grid::new("project-libraries")
                    .num_columns(4)
                    .spacing([14.0, 4.0])
                    .show(ui, |ui| {
                        for h in ["LIBRARY", "NAMES", "MEASURED", "OPEN"] {
                            ui.label(RichText::new(h).size(t.small).color(t.muted));
                        }
                        ui.end_row();
                        // Every library listed has a measured/ file: each opens, named or not
                        // (its names file is made on the first save).
                        for l in &p.libraries {
                            let colour = if l.named { t.fg } else { t.muted };
                            ui.label(RichText::new(&l.library).color(colour));
                            if l.named {
                                ui.label(format!("names/{}.yaml", l.library));
                            } else {
                                ui.label(RichText::new("no names file yet").color(t.amber));
                            }
                            progress_cell(ui, t, progress.as_ref(), &l.library, settled);
                            if ui.button(format!("Open {}", l.library)).clicked() {
                                action = Some(ProjectAction::Library(l.library.clone()));
                            }
                            ui.end_row();
                        }
                        // ATL-12: a library the store's images export with no measured/ file yet:
                        // it is measured before it opens.
                        for library in &p.unmeasured {
                            ui.label(RichText::new(library).color(t.muted));
                            ui.label(RichText::new("in the store").size(t.small).color(t.dim));
                            ui.label(RichText::new("not measured").color(t.amber));
                            if ui.button(format!("Measure {library}")).clicked() {
                                action = Some(ProjectAction::Measure(library.clone()));
                            }
                            ui.end_row();
                        }
                    });
                if let Some((_, why)) = &self.library_refused {
                    crate::blocks::Refused::new(why).show(ui);
                }
                for note in progress.iter().flat_map(|p| &p.notes) {
                    ui.add(
                        egui::Label::new(
                            RichText::new(crate::words::plain(note))
                                .size(t.small)
                                .color(t.amber),
                        )
                        .wrap(),
                    );
                }
                if !p.sets.is_empty() {
                    ui.separator();
                    ui.label(RichText::new("Sets").color(t.bright));
                    ui.label(
                        RichText::new("a set picked here narrows the functions list to it")
                            .size(t.small)
                            .color(t.muted),
                    );
                    ui.horizontal_wrapped(|ui| {
                        for s in &p.sets {
                            if ui
                                .button(RichText::new(s).color(t.fg))
                                .on_hover_text("list only its functions")
                                .clicked()
                            {
                                action = Some(ProjectAction::Set(s.clone()));
                            }
                        }
                    });
                }
            });
        action
    }

    fn configure(
        &mut self,
        atlas: &mut dyn Atlas,
        change: ProjectChange,
        status: &mut Option<String>,
    ) {
        let against = atlas.revision();
        match atlas.configure(Configure { against, change }) {
            Ok(a) => {
                *status = Some(a.message);
                self.refusal = None;
            }
            Err(r) => self.refused(r),
        }
    }
}

/// A library's progress in the project's rows: its entries and mean, dimmed and said to be
/// computing while the progress of this revision is not computed yet (ATL-31).
fn progress_cell(
    ui: &mut Ui,
    t: &Theme,
    progress: Option<&ProjectProgress>,
    library: &str,
    settled: bool,
) {
    let shown = progress.and_then(|p| p.libraries.iter().find(|l| l.library == library));
    let computing = !settled && progress.is_none_or(|p| p.computing.iter().any(|l| l == library));
    let text = match (shown, computing) {
        (Some(l), false) => format!("{} entries · mean {:.1}%", l.entries, l.mean_percent),
        (Some(l), true) => format!(
            "{} entries · mean {:.1}% · computing…",
            l.entries, l.mean_percent
        ),
        (None, true) => "computing…".to_string(),
        (None, false) => "—".to_string(),
    };
    let colour = if computing { t.muted } else { t.dim };
    ui.label(RichText::new(text).size(t.small).color(colour));
}
