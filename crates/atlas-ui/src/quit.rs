//! ATL-20: leaving a project with unsaved edits asks first. Closing the window, ⌘Q, File > Quit
//! and opening another project each ask the project what is unsaved; with nothing, they go on at
//! once; with edits, the platform's dialog asks: Don't Save / Cancel / Save, Save the default
//! (Enter), Esc cancels. Save saves, then goes on; a save refused keeps the dialog, with why.

use egui::{Id, Key, Modifiers, RichText};

use atlas_api::{Atlas, Command, Edit, Refusal, Unsaved};

use crate::components::dialog::dialog;
use crate::theme::Theme;

/// What waits on the answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Leave {
    /// The window closed (its close button, ⌘Q, File > Quit).
    Quit,
    /// Another project opened, or made.
    Open {
        root: String,
        create: Option<atlas_api::NewProject>,
    },
}

/// What the dialog was answered with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Save,
    DontSave,
    Cancel,
}

/// The question, while one is asked.
#[derive(Default)]
pub struct Quit {
    /// What goes on once it is answered.
    pub leave: Option<Leave>,
    /// What the project answered is unsaved: none while it is asked; the dialog shows while it is
    /// some. A refusal to say is asked about as edits are.
    unsaved: Option<Result<Unsaved, Refusal>>,
    /// Why the save was refused, shown in the dialog.
    pub error: Option<String>,
    /// The window may close now: a close request is no longer cancelled.
    pub closing: bool,
}

impl Quit {
    /// `leave` asked for; one asked already is kept (a second close while the dialog is up).
    pub fn ask(&mut self, leave: Leave) {
        if self.leave.is_none() {
            self.leave = Some(leave);
            self.unsaved = None;
            self.error = None;
        }
    }

    /// Whether the dialog is up.
    pub fn open(&self) -> bool {
        self.unsaved.is_some()
    }

    fn clear(&mut self) {
        self.leave = None;
        self.unsaved = None;
        self.error = None;
    }

    /// What to go on with this frame, where it is settled: nothing unsaved, or the dialog
    /// answered Don't Save or Save (and the save applied). Asks the project while it is asked,
    /// and draws the dialog while it is up.
    pub fn ui(
        &mut self,
        ctx: &egui::Context,
        t: &Theme,
        atlas: &mut dyn Atlas,
        status: &mut Option<String>,
    ) -> Option<Leave> {
        self.leave.as_ref()?;
        if self.unsaved.is_none() {
            // ATL-38: only what is unsaved now settles it, never the answer from before an edit.
            let at = atlas.revision();
            let (answer, of) = crate::cache::answered(at, || atlas.unsaved(at));
            let answer = if of == at {
                answer
            } else {
                Err(Refusal::Loading)
            };
            match answer {
                Err(Refusal::Loading) => {
                    *status = Some("reading what is unsaved…".into());
                    ctx.request_repaint();
                    return None;
                }
                Ok(u) if u.is_empty() => {
                    let leave = self.leave.take();
                    self.clear();
                    return leave;
                }
                answer => self.unsaved = Some(answer),
            }
        }
        let project = atlas
            .project(atlas.revision())
            .ok()
            .map(|p| name_of(&p.root))
            .unwrap_or_else(|| "this project".into());
        match self.dialog(ctx, t, &project)? {
            Answer::Cancel => {
                self.clear();
                None
            }
            Answer::DontSave => {
                let leave = self.leave.take();
                self.clear();
                leave
            }
            Answer::Save => {
                let against = atlas.revision();
                let saved = atlas.command(Command {
                    against,
                    edit: Edit::Save { confirmed: vec![] },
                });
                match saved {
                    Ok(_) => {
                        let leave = self.leave.take();
                        self.clear();
                        leave
                    }
                    Err(r) => {
                        self.error = Some(crate::words::refusal(&r));
                        None
                    }
                }
            }
        }
    }

    /// The dialog, and its answer where one was given this frame.
    fn dialog(&mut self, ctx: &egui::Context, t: &Theme, project: &str) -> Option<Answer> {
        let unsaved = self.unsaved.clone()?;
        let question = format!("Do you want to save the changes you made to {project}?");
        let error = self.error.clone();
        let r = dialog(
            ctx,
            t,
            Id::new("quit-unsaved"),
            &question,
            "",
            460.0,
            |ui| {
                match &unsaved {
                    Ok(u) => {
                        let libraries = u.by_library();
                        ui.label(RichText::new(edits_words(u)).color(t.fg));
                        for (library, n) in libraries {
                            ui.label(
                                RichText::new(format!("{library} · {n} edit(s)"))
                                    .size(t.small)
                                    .color(t.soft),
                            );
                        }
                    }
                    Err(r) => {
                        ui.label(
                            RichText::new(format!(
                                "what is unsaved was not read: {}",
                                crate::words::refusal(r)
                            ))
                            .size(t.small)
                            .color(t.amber),
                        );
                    }
                }
                ui.label(
                    RichText::new("Your changes will be lost if you don't save them.")
                        .size(t.small)
                        .color(t.dim),
                );
                if let Some(e) = &error {
                    crate::blocks::Refused::new(&format!("Not saved: {e}"))
                        .note(crate::words::NOTHING_CHANGED)
                        .show(ui);
                }
                let mut answer = None;
                ui.horizontal(|ui| {
                    if ui.button("Don't Save").clicked() {
                        answer = Some(Answer::DontSave);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let save = egui::Button::new(RichText::new("Save").color(t.bg).strong())
                            .fill(t.green);
                        if ui.add(save).clicked() {
                            answer = Some(Answer::Save);
                        }
                        if ui.button("Cancel").clicked() {
                            answer = Some(Answer::Cancel);
                        }
                    });
                });
                // Save is the default: Enter answers it, where no button has the focus.
                let focused = ui.ctx().memory(|m| m.focused().is_some());
                if answer.is_none()
                    && !focused
                    && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter))
                {
                    answer = Some(Answer::Save);
                }
                answer
            },
        );
        if r.should_close {
            return Some(Answer::Cancel);
        }
        r.inner
    }
}

/// `3 unsaved edits in 2 libraries`.
pub fn edits_words(u: &Unsaved) -> String {
    let n = u.edits();
    let l = u.libraries().len();
    format!(
        "{n} unsaved edit{} in {l} librar{}.",
        if n == 1 { "" } else { "s" },
        if l == 1 { "y" } else { "ies" }
    )
}

/// The project's name: the last component of its directory.
fn name_of(root: &str) -> String {
    let trimmed = root.trim_end_matches('/');
    trimmed
        .rsplit('/')
        .next()
        .filter(|n| !n.is_empty())
        .unwrap_or(trimmed)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_is_named_by_its_directory() {
        assert_eq!(name_of("/home/u/orbdata/"), "orbdata");
        assert_eq!(name_of("tiny"), "tiny");
        // Control: a root of no component is said as it is.
        assert_eq!(name_of(""), "");
    }
}
