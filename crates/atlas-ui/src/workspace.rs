//! The workspaces of the shell (docs/ui/redesign.md 4, ATL-55.5) and what each draws in its fixed
//! columns: which view is the queue, the material, the result and the evidence. They replace the
//! dockable tabs: the layout is fixed, so nothing of it is saved or reset.

use crate::Tab;

/// A workspace of the top bar, in the board's order: the five a person works in, then Header and
/// Review apart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Workspace {
    #[default]
    Functions,
    Structures,
    Constants,
    ModuleState,
    Project,
    Header,
    Review,
}

impl Workspace {
    pub const ALL: [Workspace; 7] = [
        Workspace::Functions,
        Workspace::Structures,
        Workspace::Constants,
        Workspace::ModuleState,
        Workspace::Project,
        Workspace::Header,
        Workspace::Review,
    ];

    /// The bar's words for each, in [`Workspace::ALL`]'s order.
    pub const TITLES: [&'static str; 7] = [
        "Functions",
        "Structures",
        "Constants",
        "Module state",
        "Project",
        "Header",
        "Review",
    ];

    /// The first drawn apart, after the bar's separator.
    pub const APART: usize = 5;

    pub fn index(self) -> usize {
        Workspace::ALL
            .iter()
            .position(|w| *w == self)
            .unwrap_or_default()
    }

    pub fn title(self) -> &'static str {
        Workspace::TITLES[self.index()]
    }

    /// The workspace a view is drawn in.
    pub fn of(tab: Tab) -> Workspace {
        match tab {
            Tab::Functions
            | Tab::Code
            | Tab::Steps
            | Tab::Evidence
            | Tab::Manual
            | Tab::Freebsd => Workspace::Functions,
            Tab::Structures => Workspace::Structures,
            Tab::ModuleState => Workspace::ModuleState,
            Tab::Constants => Workspace::Constants,
            Tab::Project => Workspace::Project,
            Tab::Header => Workspace::Header,
            Tab::Review => Workspace::Review,
        }
    }

    /// Its queue's heading and its name in the queue's buttons, where it has a queue (section 4's
    /// table: Project lists nothing; Header's and Review's lists stay their views' own until
    /// stage 8).
    pub fn queue(self) -> Option<(&'static str, &'static str)> {
        match self {
            Workspace::Functions => Some(("Functions", "function list")),
            Workspace::Structures => Some(("Structures", "structure list")),
            Workspace::Constants => Some(("Constants", "constants list")),
            Workspace::ModuleState => Some(("Module state", "module state list")),
            Workspace::Project | Workspace::Header | Workspace::Review => None,
        }
    }

    /// Whether its material and its result are columns apart; else one view spans both.
    pub fn result(self) -> bool {
        !matches!(
            self,
            Workspace::Project | Workspace::Header | Workspace::Review
        )
    }

    /// Whether it has an evidence column: Functions alone until stage 7 moves the others' evidence
    /// out of their steps.
    pub fn evidence(self) -> bool {
        self == Workspace::Functions
    }
}

/// What the material column of Functions shows (board `Main`): the code (the C or the assembly,
/// the code view's own choice) or the manual page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Material {
    #[default]
    Code,
    Manual,
}

/// What the evidence column shows where no panel edits in its place: the current step's evidence,
/// or FreeBSD's page on demand (board `Errors`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Aside {
    #[default]
    Evidence,
    Freebsd,
}

/// Whether the queue is open (docs/ui/redesign.md 4): folded to its rail while an item is worked
/// on, open while none is and once the item is ready; its button and Ctrl+L turn it, until the item
/// changes or becomes ready.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueueState {
    /// Turned by its button, its key or a view, and the item it was turned for; an item not known
    /// yet (`None`) is the one settled next.
    turned: Option<(bool, Option<Subject>)>,
    /// The item worked on, of its workspace, and whether it is ready.
    subject: Option<Subject>,
    ready: bool,
    /// Open now, as last settled.
    pub open: bool,
}

type Subject = (Workspace, Option<String>);

impl QueueState {
    /// Settled for the item `subject` of `workspace`, ready or not (`None` while its answer is
    /// loading: as it was). Whether it is open.
    pub fn settle(
        &mut self,
        workspace: Workspace,
        subject: Option<String>,
        ready: Option<bool>,
    ) -> bool {
        let now = (workspace, subject);
        let same = self.subject.as_ref() == Some(&now);
        let ready_now = if same {
            ready.unwrap_or(self.ready)
        } else {
            ready.unwrap_or(false)
        };
        let became_ready = same && ready_now && !self.ready;
        if let Some((open, of)) = self.turned.take() {
            // Turned while nothing was chosen, it holds for the item chosen first (the window
            // picks one once the list answers); turned for an item, for that item alone.
            let of = match of {
                Some((w, None)) if w == now.0 => now.clone(),
                Some(of) => of,
                None => now.clone(),
            };
            if of == now && !became_ready {
                self.turned = Some((open, Some(of)));
            }
        }
        self.subject = Some(now.clone());
        self.ready = ready_now;
        let default = now.1.is_none() || ready_now;
        self.open = self.turned.as_ref().map_or(default, |(open, _)| *open);
        self.open
    }

    /// Its button or Ctrl+L: open if folded, folded if open.
    pub fn toggle(&mut self) {
        let open = !self.open;
        self.turn(open);
    }

    /// Opened, or folded, for the item worked on now, as its button or a view asked.
    pub fn turn(&mut self, open: bool) {
        self.open = open;
        self.turned = Some((open, None));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_queue_folds_while_an_item_is_worked_on_and_opens_once_it_is_ready() {
        let mut q = QueueState::default();
        assert!(q.settle(Workspace::Functions, None, None), "nothing chosen");
        assert!(!q.settle(Workspace::Functions, Some("f".into()), Some(false)));
        q.toggle();
        assert!(q.settle(Workspace::Functions, Some("f".into()), Some(false)));
        q.toggle();
        assert!(!q.settle(Workspace::Functions, Some("f".into()), None));
        // Ready opens it, though it was folded by hand.
        assert!(q.settle(Workspace::Functions, Some("f".into()), Some(true)));
        // Control: folded by hand while ready, it stays folded; another item starts again.
        q.toggle();
        assert!(!q.settle(Workspace::Functions, Some("f".into()), Some(true)));
        assert!(!q.settle(Workspace::Functions, Some("g".into()), Some(false)));
        assert!(q.settle(Workspace::Functions, Some("h".into()), Some(true)));
        // Turned before the item is known (a view asked it, another workspace shown): for the item
        // settled next.
        q.turn(true);
        assert!(q.settle(Workspace::Structures, Some("s".into()), Some(false)));
        assert!(q.settle(Workspace::Structures, Some("s".into()), None));
        assert!(!q.settle(Workspace::Structures, Some("t".into()), Some(false)));
        // Opened while nothing is chosen: still open once the first item is chosen for it.
        let mut q = QueueState::default();
        q.turn(true);
        assert!(q.settle(Workspace::Functions, None, None));
        assert!(q.settle(Workspace::Functions, Some("f".into()), Some(false)));
        // Control: folded for f, another item chosen starts again.
        q.toggle();
        assert!(!q.settle(Workspace::Functions, Some("f".into()), Some(false)));
        let mut q = QueueState::default();
        assert!(!q.settle(Workspace::Functions, Some("f".into()), Some(false)));
    }

    #[test]
    fn every_view_has_its_workspace() {
        for tab in Tab::ALL {
            let w = Workspace::of(tab);
            assert_eq!(Workspace::ALL[w.index()], w);
        }
        assert_eq!(Workspace::of(Tab::Freebsd), Workspace::Functions);
        // Control: a view of another workspace is not Functions'.
        assert_ne!(Workspace::of(Tab::Header), Workspace::Functions);
    }
}
