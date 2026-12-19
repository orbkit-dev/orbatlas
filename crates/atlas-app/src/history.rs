//! The session's history of edits (ATL-2.8): each edit since the last save, with the state before
//! and after it, taken back one by one (Undo) and done again (Redo). A save empties it: what is
//! written is not undone. Every answer is the revision after it.

use atlas_api::{Refusal, Revision};

struct Entry<S> {
    before: S,
    after: S,
    message: String,
    was_saved: bool,
    previous_save: Option<atlas_api::SaveReport>,
}

/// The edits of a session over a state `S` (the session's names and annotations).
pub struct History<S> {
    done: Vec<Entry<S>>,
    undone: Vec<Entry<S>>,
    saved: bool,
    revision: Revision,
    /// What the last save did, until the next change (ATL-62).
    last_save: Option<atlas_api::SaveReport>,
}

impl<S: Clone> History<S> {
    pub fn new(revision: Revision) -> History<S> {
        History {
            done: Vec::new(),
            undone: Vec::new(),
            saved: false,
            revision,
            last_save: None,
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
            was_saved: self.saved,
            previous_save: self.last_save.clone(),
        });
        self.undone.clear();
        self.saved = false;
        self.last_save = None;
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
        self.last_save = None;
        let answer = (e.before.clone(), format!("undone: {}", e.message));
        self.undone.push(e);
        let rev = self.bump();
        Ok((answer.0, answer.1, rev))
    }

    /// Undo one refused submission and drop its redo entry. Earlier history is retained.
    pub fn rollback(&mut self, against: Revision) -> Result<S, Refusal> {
        let (before, _, _) = self.undo(against)?;
        if let Some(entry) = self.undone.pop() {
            self.saved = entry.was_saved;
            self.last_save = entry.previous_save;
        }
        Ok(before)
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
        self.last_save = None;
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
        self.last_save = None;
        self.bump()
    }

    /// A save that wrote some files and refused others (ATL-62): the edits `keep` says changed a
    /// file it refused stay, in their order, each laid over by `rebase` (a file written is, for
    /// Undo, what is on disk now); the others are written and gone, nothing of them to undo.
    /// Nothing is left to redo. `report` is what the save did.
    pub fn saved_but(
        &mut self,
        keep: impl Fn(&S, &S) -> bool,
        mut rebase: impl FnMut(&mut S),
        report: atlas_api::SaveReport,
    ) -> Revision {
        self.done.retain(|e| keep(&e.before, &e.after));
        for e in &mut self.done {
            rebase(&mut e.before);
            rebase(&mut e.after);
        }
        self.undone.clear();
        self.saved = true;
        self.last_save = Some(report);
        self.bump()
    }

    /// A preflight refusal records its report without rebasing or marking edits saved.
    pub fn refused_save(&mut self, report: atlas_api::SaveReport) {
        self.last_save = Some(report);
    }

    /// Each edit since the last save, the last first: its state before and after, and what it
    /// did.
    pub fn entries(&self) -> impl Iterator<Item = (&S, &S, &str)> {
        self.done
            .iter()
            .rev()
            .map(|e| (&e.before, &e.after, e.message.as_str()))
    }

    /// A discard: every unsaved edit dropped, and its history with it.
    pub fn discarded(&mut self) -> Revision {
        self.done.clear();
        self.undone.clear();
        self.last_save = None;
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
            last_save: self.last_save.clone(),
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
    fn rollback_forgets_only_the_last_edit_with_ordinary_undo_control() {
        let mut history = two_edits();
        assert_eq!(history.rollback(history.revision()).unwrap(), "b");
        assert!(history.summary().redo.is_empty());
        assert!(history.redo(history.revision()).is_err());
        assert_eq!(history.undo(history.revision()).unwrap().0, "a");
        assert_eq!(history.redo(history.revision()).unwrap().0, "b");
        let mut partial = two_edits();
        partial.saved_but(|_, _| true, |_| {}, atlas_api::SaveReport::default());
        let before = partial.summary();
        partial.edited("c", "d", "submission".into());
        partial.refused_save(atlas_api::SaveReport::default());
        assert_eq!(partial.rollback(partial.revision()).unwrap(), "c");
        assert_eq!(
            partial.summary(),
            before,
            "the earlier save report and status survive"
        );
        // Control: ordinary Undo retains the last edit so it can be redone.
        let mut ordinary = two_edits();
        ordinary.undo(ordinary.revision()).unwrap();
        assert_eq!(ordinary.redo(ordinary.revision()).unwrap().0, "c");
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

    /// ATL-62: a save that refused one file keeps the edits that changed it, in their order, laid
    /// over by what was written, and drops the others; Undo then takes back the kept one, never
    /// one written. The control: a save that wrote everything keeps nothing to undo.
    #[test]
    fn a_partial_save_keeps_the_edits_of_the_file_it_refused() {
        let mut h: History<String> = History::new(Revision(1));
        h.edited("x1 y1".into(), "x2 y1".into(), "x changed".into());
        h.edited("x2 y1".into(), "x2 y2".into(), "y changed".into());
        // x was refused; y was written, so what Undo puts back of y is y2.
        let keep = |b: &String, a: &String| b[..2] != a[..2];
        let report = atlas_api::SaveReport::default();
        h.saved_but(keep, |s| *s = format!("{} y2", &s[..2]), report.clone());
        let summary = h.summary();
        assert_eq!(vec!["x changed".to_string()], summary.undo);
        assert_eq!(Some(report), summary.last_save);
        let (state, message, _) = h.undo(h.revision()).expect("undone");
        assert_eq!(
            ("x1 y2", "undone: x changed"),
            (state.as_str(), message.as_str())
        );
        assert_eq!(None, h.summary().last_save, "the report outlives a change");
        // Control: everything written, nothing is left to undo.
        let mut all: History<String> = History::new(Revision(1));
        all.edited("x1".into(), "x2".into(), "x changed".into());
        all.saved_but(|_, _| false, |_| {}, atlas_api::SaveReport::default());
        assert!(all.summary().undo.is_empty());
        assert!(all.undo(all.revision()).is_err());
    }
}
