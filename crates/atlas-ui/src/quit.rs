//! ATL-20: leaving a project with unsaved edits asks first. Closing the window, ⌘Q, the palette's Quit
//! and opening another project each ask the project what is unsaved; with nothing, they go on at
//! once; with edits, the card of board `Saving` asks (ATL-55.11): Save and quit (or open), Quit (or
//! open) without saving, Stay; Save the default (Enter), Esc stays, "show them" lists the edits. Save saves, then goes on; a save refused keeps the dialog, with why.

use egui::{Id, Key, Modifiers};

use atlas_api::{Atlas, Command, Edit, Refusal, Unsaved};

use crate::atoms::ButtonKind;
use crate::blocks::{AskButton, AskCard, AskLine, AskLook};
use crate::theme::{Ink, Tokens};

/// What waits on the answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Leave {
    /// The window closed (its close button, ⌘Q, the palette's Quit).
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
    /// The edits listed (board `Saving`: "show them").
    pub shown: bool,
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
        self.shown = false;
    }

    /// What to go on with this frame, where it is settled: nothing unsaved, or the dialog
    /// answered Don't Save or Save (and the save applied). Asks the project while it is asked,
    /// and draws the dialog while it is up.
    pub fn ui(
        &mut self,
        ctx: &egui::Context,
        t: &Tokens,
        atlas: &mut dyn Atlas,
        status: &mut Option<String>,
        edits: &[String],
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
        match self.dialog(ctx, t, edits)? {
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
                    // ATL-62: a save writes every file whose check passes, and what it refused is
                    // still unsaved: what is unsaved is asked again, and it goes on only once
                    // nothing is.
                    Ok(applied) => {
                        let at = applied.revision;
                        let (left, of) = crate::cache::answered(at, || atlas.unsaved(at));
                        if of == at && left.as_ref().is_ok_and(Unsaved::is_empty) {
                            let leave = self.leave.take();
                            self.clear();
                            return leave;
                        }
                        self.unsaved = None;
                        self.error = Some(NOT_ALL_WRITTEN.into());
                        None
                    }
                    Err(r) => {
                        self.error = Some(crate::words::refusal(&r));
                        None
                    }
                }
            }
        }
    }

    /// The dialog (board `Saving`: quitting, or opening another project, with unsaved edits), and
    /// its answer where one was given this frame. Enter saves and goes on; Esc stays.
    fn dialog(&mut self, ctx: &egui::Context, _t: &Tokens, edits: &[String]) -> Option<Answer> {
        let unsaved = self.unsaved.clone()?;
        let open = matches!(self.leave, Some(Leave::Open { .. }));
        let (title, body) = match &unsaved {
            Ok(u) => (not_saved_words(u.edits()), Some(in_words(&u.libraries()))),
            Err(r) => (
                "What is unsaved was not read".to_string(),
                Some(format!(
                    "{} Your edits may be lost if you leave now.",
                    crate::words::refusal(r)
                )),
            ),
        };
        let (save, leave) = if open {
            (SAVE_AND_OPEN, OPEN_WITHOUT_SAVING)
        } else {
            (SAVE_AND_QUIT, QUIT_WITHOUT_SAVING)
        };
        let rows = [
            vec![AskButton {
                label: save,
                kind: ButtonKind::Primary,
                hint: Some("Enter"),
            }],
            vec![
                AskButton {
                    label: leave,
                    kind: ButtonKind::Secondary,
                    hint: None,
                },
                AskButton {
                    label: STAY,
                    kind: ButtonKind::Secondary,
                    hint: None,
                },
            ],
        ];
        let lines: Vec<AskLine<'_>> = if self.shown {
            edits
                .iter()
                .map(|w| AskLine {
                    words: w,
                    ink: Ink::Soft,
                    mark: None,
                })
                .collect()
        } else {
            Vec::new()
        };
        let error = self.error.clone();
        let link = (!self.shown && !edits.is_empty()).then_some(SHOW_THEM);
        let r = egui::Modal::new(Id::new("quit-unsaved"))
            .area(
                egui::Modal::default_area(Id::new("quit-unsaved").with("area"))
                    .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 90.0)),
            )
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                ui.set_width(380.0);
                let out = AskCard::new(AskLook::Plain, &title)
                    .body(body.as_deref())
                    .lines(&lines)
                    .link(link)
                    .rows(&rows)
                    .show(ui);
                if let Some(e) = &error {
                    crate::blocks::Refused::new(&format!("Not saved: {e}"))
                        .note(crate::words::NOTHING_CHANGED)
                        .show(ui);
                }
                let mut answer = match out.button {
                    Some((0, _)) => Some(Answer::Save),
                    Some((1, 0)) => Some(Answer::DontSave),
                    Some((1, _)) => Some(Answer::Cancel),
                    _ => None,
                };
                if out.link {
                    self.shown = true;
                }
                // Save is the default: Enter answers it, where no button has the focus.
                let focused = ui.ctx().memory(|m| m.focused().is_some());
                if answer.is_none()
                    && !focused
                    && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter))
                {
                    answer = Some(Answer::Save);
                }
                answer
            });
        let escape =
            r.is_top_modal && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        if r.backdrop_response.clicked() || escape {
            return Some(Answer::Cancel);
        }
        r.inner
    }
}

/// The dialog's words (board `Saving`).
/// A save that left edits unsaved (ATL-62): the dialog stays.
pub const NOT_ALL_WRITTEN: &str = "Not every file was written: the edits listed are still unsaved.";
pub const SAVE_AND_QUIT: &str = "Save and quit";
pub const QUIT_WITHOUT_SAVING: &str = "Quit without saving";
pub const SAVE_AND_OPEN: &str = "Save and open";
pub const OPEN_WITHOUT_SAVING: &str = "Open without saving";
pub const STAY: &str = "Stay";
pub const SHOW_THEM: &str = "show them";

/// `3 edits are not saved`.
pub fn not_saved_words(n: usize) -> String {
    if n == 1 {
        "1 edit is not saved".into()
    } else {
        format!("{n} edits are not saved")
    }
}

/// `In libkernel and libSceTiny.`
pub fn in_words(libraries: &[String]) -> String {
    match libraries {
        [] => "In this project.".into(),
        [one] => format!("In {one}."),
        [rest @ .., last] => format!("In {} and {last}.", rest.join(", ")),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_libraries_with_edits_are_said_in_one_sentence() {
        assert_eq!(in_words(&["libSceTiny".into()]), "In libSceTiny.");
        assert_eq!(
            in_words(&["libkernel".into(), "libSceTiny".into()]),
            "In libkernel and libSceTiny."
        );
        assert_eq!(not_saved_words(1), "1 edit is not saved");
        assert_eq!(not_saved_words(3), "3 edits are not saved");
        // Control: no library is said as the project.
        assert_eq!(in_words(&[]), "In this project.");
    }
}
