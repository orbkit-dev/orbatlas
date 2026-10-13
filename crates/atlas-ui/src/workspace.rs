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
            | Tab::Sites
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
    /// table: Project lists nothing; Header lists the declarations of its file and Review the
    /// changes of its pull request, ATL-55.10).
    pub fn queue(self) -> Option<(&'static str, &'static str)> {
        match self {
            Workspace::Functions => Some(("Functions", "function list")),
            Workspace::Structures => Some(("Structures", "structure list")),
            Workspace::Constants => Some(("Constants", "constants list")),
            Workspace::ModuleState => Some(("Module state", "module state list")),
            Workspace::Header => Some(("Header", "declarations")),
            Workspace::Review => Some(("Review", "changes")),
            Workspace::Project => None,
        }
    }

    /// Whether its queue is never folded (ATL-55.10, boards `Header` and `Review`: what the file
    /// or the pull request holds stays beside it).
    pub fn fixed_queue(self) -> bool {
        matches!(self, Workspace::Header | Workspace::Review)
    }

    /// Whether its material and its result are columns apart (ATL-55.10: every workspace's are).
    pub fn result(self) -> bool {
        true
    }

    /// Its result column's own width, where the board gives one (ATL-55.10): Project's setup,
    /// Header's declaration, Review's verdict; the others share what is left with the material.
    pub fn result_width(self, t: &crate::theme::Tokens) -> Option<f32> {
        match self {
            Workspace::Project => Some(t.space.side),
            Workspace::Header => Some(t.space.declaration),
            Workspace::Review => Some(t.space.verdict),
            _ => None,
        }
    }

    /// Whether it has an evidence column: the four workspaces a person works in (ATL-55.9).
    pub fn evidence(self) -> bool {
        matches!(
            self,
            Workspace::Functions
                | Workspace::Structures
                | Workspace::Constants
                | Workspace::ModuleState
        )
    }
}

/// What the material column of Functions shows (board `Main`): the code (the C, the assembly or
/// both side by side, the code view's own choice) or the manual page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Material {
    #[default]
    Code,
    Manual,
    /// ATL-84: every call site of the function, chosen in the head.
    Sites,
}

/// The material by the step shown (docs/ui/redesign.md 4, ATL-55.8): the manual page for a
/// documentation step, the code for the others; the person's choice for one step wins over it
/// while that step is shown.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MaterialChoice {
    /// The material chosen, and the step it was chosen for, by the caller's key of it; a step not
    /// known yet (`None`) is the one shown next.
    chosen: Option<(Option<String>, Material)>,
}

impl MaterialChoice {
    /// The material of a step of `kind` (`doc`, `name`), keyed `step`.
    pub fn of(&mut self, step: Option<String>, kind: Option<&str>) -> Material {
        if let Some((at, m)) = &mut self.chosen {
            if at.is_none() && step.is_some() {
                *at = step.clone();
            }
            if *at == step {
                return *m;
            }
            self.chosen = None;
        }
        match kind {
            Some(k) if crate::views::step_model::documentation(k) => Material::Manual,
            _ => Material::Code,
        }
    }

    /// The person chose `m` for the step keyed `step`.
    pub fn choose(&mut self, step: Option<String>, m: Material) {
        self.chosen = Some((step, m));
    }
}

/// What the evidence column shows where no panel edits in its place: the current step's evidence,
/// FreeBSD's page on demand (board `Errors`), or a page an evidence entry leads to, read in place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Aside {
    #[default]
    Evidence,
    Freebsd,
    Page,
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

    /// ATL-55.8: the manual page for a documentation step, the code for the others; a choice
    /// holds for the step it was made at, and one made before any step is known for the first
    /// shown. The control: another step is by its kind again.
    #[test]
    fn the_material_follows_the_step_and_a_choice_holds_for_its_step() {
        let mut m = MaterialChoice::default();
        let doc = Some("f:5".to_string());
        assert_eq!(Material::Manual, m.of(doc.clone(), Some("doc")));
        assert_eq!(Material::Code, m.of(Some("f:0".into()), Some("name")));
        m.choose(doc.clone(), Material::Code);
        assert_eq!(Material::Code, m.of(doc.clone(), Some("doc")));
        assert_eq!(Material::Code, m.of(Some("f:1".into()), Some("returns")));
        assert_eq!(Material::Manual, m.of(doc.clone(), Some("doc")), "control");
        m.choose(None, Material::Code);
        assert_eq!(Material::Code, m.of(doc.clone(), Some("doc")));
        assert_eq!(Material::Code, m.of(doc, Some("doc")));
        assert_eq!(Material::Manual, m.of(Some("g:5".into()), Some("errors")));
    }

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
