//! The session's history of edits (ATL-2.8): each edit since the last save, with the state before
//! and after it, taken back one by one (Undo) and done again (Redo). A save empties it: what is
//! written is not undone. Every answer is the revision after it.

use atlas_api::{Refusal, Revision};

struct Entry<S> {
    before: S,
    after: S,
    message: String,
}

/// The edits of a session over a state `S` (the session's names and annotations).
pub struct History<S> {
    done: Vec<Entry<S>>,
    undone: Vec<Entry<S>>,
    saved: bool,
    revision: Revision,
}

impl<S: Clone> History<S> {
    pub fn new(revision: Revision) -> History<S> {
        History {
            done: Vec::new(),
            undone: Vec::new(),
            saved: false,
            revision,
        }
    }

    pub fn revision(&self) -> Revision {
        self.revision
    }

    fn bump(&mut self) -> Revision {
        self.revision = Revision(self.revision.0 + 1);
        self.revision
    }

    fn at(&self, against: Revision) -> Result<(), Refusal> {
        if against == self.revision {
            Ok(())
        } else {
            Err(Refusal::Stale { now: self.revision })
        }
    }

    /// An edit made: the state before and after it. What was undone can no longer be redone.
    pub fn edited(&mut self, before: S, after: S, message: String) -> Revision {
        self.done.push(Entry {
            before,
            after,
            message,
        });
        self.undone.clear();
        self.saved = false;
        self.bump()
    }

    /// The last edit taken back: the state to go back to and what was undone.
    pub fn undo(&mut self, against: Revision) -> Result<(S, String, Revision), Refusal> {
        self.at(against)?;
        if let Some(r) = self.summary().undo_refused() {
            return Err(r);
        }
        let Some(e) = self.done.pop() else {
            return Err(Refusal::Refused {
                field: None,
                why: "nothing to undo".into(),
            });
        };
        let answer = (e.before.clone(), format!("undone: {}", e.message));
        self.undone.push(e);
        let rev = self.bump();
        Ok((answer.0, answer.1, rev))
    }

    /// The last edit undone done again.
    pub fn redo(&mut self, against: Revision) -> Result<(S, String, Revision), Refusal> {
        self.at(against)?;
        let Some(e) = self.undone.pop() else {
            return Err(Refusal::Refused {
                field: None,
                why: "nothing to redo".into(),
            });
        };
        let answer = (e.after.clone(), format!("redone: {}", e.message));
        self.done.push(e);
        let rev = self.bump();
        Ok((answer.0, answer.1, rev))
    }

    /// A save: every file written, nothing of it to undo.
    pub fn saved(&mut self) -> Revision {
        self.done.clear();
        self.undone.clear();
        self.saved = true;
        self.bump()
    }

    /// A discard: every unsaved edit dropped, and its history with it.
    pub fn discarded(&mut self) -> Revision {
        self.done.clear();
        self.undone.clear();
        self.bump()
    }

    /// The project changed under the session without an edit of it (a job finished, ATL-12): a
    /// new revision, the edits since the last save kept.
    pub fn changed(&mut self) -> Revision {
        self.bump()
    }

    pub fn summary(&self) -> atlas_api::History {
        atlas_api::History {
            undo: self.done.iter().rev().map(|e| e.message.clone()).collect(),
            redo: self
                .undone
                .iter()
                .rev()
                .map(|e| e.message.clone())
                .collect(),
            saved: self.saved,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_edits() -> History<&'static str> {
        let mut h = History::new(Revision(1));
        h.edited("a", "b", "b named".into());
        h.edited("b", "c", "c named".into());
        h
    }

    #[test]
    fn edits_are_undone_one_by_one_and_redone() {
        let mut h = two_edits();
        assert_eq!(h.revision(), Revision(3));
        let (state, message, rev) = h.undo(Revision(3)).expect("undone");
        assert_eq!(
            (state, message.as_str(), rev),
            ("b", "undone: c named", Revision(4))
        );
        let (state, _, _) = h.undo(Revision(4)).expect("undone");
        assert_eq!(state, "a");
        let (state, message, rev) = h.redo(Revision(5)).expect("redone");
        assert_eq!(
            (state, message.as_str(), rev),
            ("b", "redone: b named", Revision(6))
        );
        // Control: with nothing left to redo past the edits undone, a redo is refused and the
        // revision stays.
        h.redo(Revision(6)).expect("redone");
        assert!(h.redo(Revision(7)).is_err());
        assert_eq!(h.revision(), Revision(7));
    }

    #[test]
    fn an_undo_of_another_revision_is_stale() {
        let mut h = two_edits();
        assert_eq!(
            h.undo(Revision(2)).err(),
            Some(Refusal::Stale { now: Revision(3) })
        );
        // Control: at the revision now it is undone.
        assert!(h.undo(Revision(3)).is_ok());
    }

    #[test]
    fn an_undo_after_a_save_is_refused_saying_the_file_is_written() {
        let mut h = two_edits();
        let rev = h.saved();
        let why = match h.undo(rev) {
            Err(Refusal::Refused { why, .. }) => why,
            other => panic!("{:?}", other.map(|(_, m, _)| m)),
        };
        assert!(why.contains("the file is written"), "{why}");
        // Control: with nothing edited and nothing saved, the refusal says there is nothing.
        let mut fresh: History<&str> = History::new(Revision(1));
        let why = match fresh.undo(Revision(1)) {
            Err(Refusal::Refused { why, .. }) => why,
            _ => panic!("undone"),
        };
        assert_eq!(why, "nothing to undo");
    }

    #[test]
    fn a_new_edit_drops_what_was_undone() {
        let mut h = two_edits();
        h.undo(Revision(3)).expect("undone");
        h.edited("b", "d", "d named".into());
        assert!(h.summary().redo.is_empty());
        // Control: before the new edit, the undone one could be redone.
        let mut g = two_edits();
        g.undo(Revision(3)).expect("undone");
        assert_eq!(g.summary().redo, vec!["c named".to_string()]);
    }
}
