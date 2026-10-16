//! The shell's commands (ATL-55.11, board `Palette`): every command atlas-ui has, the group the
//! palette (⌘K) finds it under, and the keys of the key map that reach them. There is no menu bar:
//! Save is in the top bar, a name's commands are its menu in the code (right click, F2), a
//! project's are in Project, and every command is found in the palette, its key beside it.

use egui::Key;

use atlas_api::Action;

/// What a command is about, as the palette groups what it finds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// The step shown: its proposal, skipping it, moving between steps.
    Here,
    /// Undo, Redo, Save and the edits not saved yet.
    Edits,
    /// What a column shows.
    Show,
    /// Another workspace, function or place.
    Go,
    /// The code and the name selected in it.
    Code,
    /// The project, the store and a library's measurements (board `Palette`: "Both are in
    /// Project").
    Project,
}

impl Group {
    pub const ALL: [Group; 6] = [
        Group::Here,
        Group::Edits,
        Group::Show,
        Group::Go,
        Group::Code,
        Group::Project,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Group::Here => "This step",
            Group::Edits => "Edits",
            Group::Show => "Show",
            Group::Go => "Go to",
            Group::Code => "In the code",
            Group::Project => "Project",
        }
    }
}

/// A command: its id (what the key map names), its title and its group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommandDef {
    pub id: &'static str,
    pub title: &'static str,
    pub group: Group,
}

const fn def(id: &'static str, title: &'static str, group: Group) -> CommandDef {
    CommandDef { id, title, group }
}

/// Every command atlas-ui has. The palette finds exactly these; the key map binds only these.
pub const COMMANDS: &[CommandDef] = &[
    // ATL-55.11: the step card's own two buttons, found in the palette (board `Palette`: Here).
    def("step.accept", "Accept the proposal", Group::Here),
    def("step.skip", "Skip this step", Group::Here),
    def("go.next-step", "Next step", Group::Here),
    def("go.previous-step", "Previous step", Group::Here),
    def("edit.undo", "Undo the last edit", Group::Edits),
    def("edit.redo", "Redo", Group::Edits),
    def("file.save", "Save", Group::Edits),
    // ATL-55.11, board `Saving`: the edits not saved yet, each with what it did.
    def("view.unsaved", "The unsaved edits", Group::Edits),
    def("file.discard", "Discard all unsaved edits…", Group::Edits),
    def("view.both", "The assembly next to the C", Group::Show),
    def("view.manual", "The manual page", Group::Show),
    // ATL-84: every call site of the function, the material's Call sites.
    def(
        "view.sites",
        "Every call site of this function",
        Group::Show,
    ),
    def(
        "view.freebsd",
        "FreeBSD's page for this function",
        Group::Show,
    ),
    // ATL-24: what the compiler inserted, folded in the C unless this shows it.
    def("code.compiler", "The compiler's folded code", Group::Show),
    // ATL-55.5: the queue opened, or folded to its rail.
    def("view.queue", "The list on the left", Group::Show),
    def("code.c", "The C", Group::Show),
    def("code.listing", "The assembly", Group::Show),
    def("view.code", "The code", Group::Show),
    def("view.steps", "The step and the result", Group::Show),
    def("view.fill", "Fill in the step", Group::Show),
    def("view.evidence", "The evidence for the step", Group::Show),
    def("view.step-evidence", "Evidence for the step", Group::Show),
    def("view.header", "The header in the result", Group::Show),
    // ATL-55.11, board `Firmware`: another firmware, for reading only, or compared.
    def("view.firmware", "Another firmware…", Group::Show),
    // ATL-71: the library on PS4 beside PS5, as the context line's Compare with opens it.
    def("view.compare-ps5", "Compare with PS5", Group::Show),
    def("view.compare-ps4", "Compare with PS4", Group::Show),
    def("view.shortcuts", "Keyboard shortcuts", Group::Show),
    def("view.palette", "Find or do anything…", Group::Show),
    // ATL-55.11, board `Palette`: the next function of the person's move.
    def(
        "go.next-function",
        "The next function in your queue",
        Group::Go,
    ),
    // Every function with a person's note, ready ones included, each opening it.
    def("go.notes", "Functions with a note", Group::Go),
    def("view.functions", "Functions", Group::Go),
    def("view.structures", "Structures", Group::Go),
    def("view.constants", "Constants", Group::Go),
    def("view.module_state", "Module state", Group::Go),
    def("view.project", "Project", Group::Go),
    def("view.header-file", "The whole header", Group::Go),
    // ATL-51: a pull request of the data reviewed, apart from the working tree.
    def("file.review", "Review a pull request…", Group::Go),
    // ATL-72: the working tree against HEAD, and a commit made from it.
    def("file.review-mine", "Review what I changed", Group::Go),
    def("view.review", "Review", Group::Go),
    def("go.back", "Back to where you came from", Group::Go),
    // ATL-39: the function shown, or the unexported function the token is, named and typed.
    def("token.name", "Name…", Group::Code),
    def("token.customize", "Rename or retype…", Group::Code),
    def("token.global", "Name the global…", Group::Code),
    def("token.value", "Name only the value used here…", Group::Code),
    // ATL-45: a local's split panel, and a split at the value selected.
    def("token.split", "Split…", Group::Code),
    def("token.split-here", "Split here", Group::Code),
    def("token.card", "Show the declaration", Group::Code),
    def("token.follow", "Follow it", Group::Code),
    def("token.uses", "Show every use", Group::Code),
    def("go.open", "The menu of the name selected", Group::Code),
    def("go.left", "The name before", Group::Code),
    def("go.right", "The name after", Group::Code),
    def("go.up", "The line above", Group::Code),
    def("go.down", "The line below", Group::Code),
    def("edit.find", "Find in the code…", Group::Code),
    def(
        "edit.find-library",
        "Find in the whole library…",
        Group::Code,
    ),
    def("edit.copy", "Copy", Group::Code),
    def("edit.select-all", "Select everything", Group::Code),
    def("edit.copy-declaration", "Copy the declaration", Group::Code),
    def("file.open-project", "Open a project…", Group::Project),
    def("file.new-project", "Start a new project…", Group::Project),
    def(
        "store.add-firmware",
        "Add a firmware dump to the store…",
        Group::Project,
    ),
    def(
        "store.add-title",
        "Add a title to the store…",
        Group::Project,
    ),
    def("library.measure", "Measure this library", Group::Project),
    def("view.preview", "Preview in browser", Group::Project),
    def("file.quit", "Quit", Group::Project),
];

pub fn command(id: &str) -> Option<&'static CommandDef> {
    COMMANDS.iter().find(|c| c.id == id)
}

/// The command a token menu's action is, so the menu shows that command's key.
pub fn action_command(action: Action) -> &'static str {
    match action {
        Action::Customize => "token.customize",
        Action::Card => "token.card",
        Action::Follow => "token.follow",
        Action::Uses => "token.uses",
        Action::Value => "token.value",
        Action::Copy => "edit.copy",
        Action::Name => "token.name",
        Action::Global => "token.global",
        // ATL-29: a name proposed, taken from the menu; no command of its own.
        Action::Take => "token.take",
        Action::Split => "token.split",
        Action::SplitHere => "token.split-here",
        // Owner, 2026-10-16: a field of what a pointer points to; no command of its own.
        Action::FieldOf => "token.field-of",
    }
}

/// The token menu's action a command runs, for the commands of a name in the code.
pub fn command_action(id: &str) -> Option<Action> {
    Some(match id {
        "token.customize" => Action::Customize,
        "token.card" => Action::Card,
        "token.follow" => Action::Follow,
        "token.uses" => Action::Uses,
        "token.value" => Action::Value,
        "token.global" => Action::Global,
        "token.name" => Action::Name,
        "token.split" => Action::Split,
        "token.split-here" => Action::SplitHere,
        _ => return None,
    })
}

/// A key that is typed as well as pressed: it reaches a command only when no field takes text
/// and no popup is open.
pub fn plain_key(key: Key) -> bool {
    matches!(
        key,
        Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown | Key::Enter
    )
}

/// The shortcut sheet's key (board `Palette`: "The ? key"): typed, so it reaches the sheet only
/// where no field takes text and nothing asks over the screen. It is no key of the key map, which
/// refuses a key typed as text.
pub const SHEET_KEY: &str = "?";

/// The palette's state (board `Palette`): open or not, what is typed, the row Enter runs.
#[derive(Default)]
pub struct Palette {
    pub open: bool,
    pub query: String,
    /// The row Enter runs, among every row the palette shows; the arrows move it.
    pub row: usize,
    pub focus: bool,
    /// Whether it lists the functions with a note (`go.notes`) in place of what it finds.
    pub notes: bool,
}

impl Palette {
    pub fn show(&mut self) {
        self.open = true;
        self.query.clear();
        self.row = 0;
        self.focus = true;
        self.notes = false;
    }

    /// Opened on the functions with a note, the query narrowing them.
    pub fn show_notes(&mut self) {
        self.show();
        self.notes = true;
    }

    /// The commands the query finds by their title or their group's, in the order of
    /// [`COMMANDS`]; none for an empty query (the palette then shows what is useful here).
    pub fn found(&self) -> Vec<&'static CommandDef> {
        found(&self.query)
    }
}

/// The commands `query` finds by their title or their group's, ignoring case.
pub fn found(query: &str) -> Vec<&'static CommandDef> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    COMMANDS
        .iter()
        .filter(|c| {
            c.title.to_lowercase().contains(&q) || c.group.title().to_lowercase().contains(&q)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_has_one_id_and_title_and_every_token_action_a_command() {
        for (i, c) in COMMANDS.iter().enumerate() {
            assert!(
                !COMMANDS[..i].iter().any(|d| d.id == c.id),
                "{} twice",
                c.id
            );
            assert!(
                !COMMANDS[..i].iter().any(|d| d.title == c.title),
                "the title {:?} twice",
                c.title
            );
        }
        for id in ["token.customize", "token.card", "token.follow"] {
            let action = command_action(id).expect("a token command");
            assert_eq!(action_command(action), id);
        }
        // Control: a command that is no token action has none.
        assert_eq!(command_action("file.save"), None);
    }

    #[test]
    fn the_palette_finds_by_title_and_group() {
        let mut p = Palette {
            query: "list on the left".into(),
            ..Palette::default()
        };
        let found: Vec<&str> = p.found().iter().map(|c| c.id).collect();
        assert_eq!(found, vec!["view.queue"]);
        p.query = "project".into();
        assert!(p.found().iter().any(|c| c.id == "store.add-firmware"));
        // Control: an empty query finds no command (the palette shows what is useful here).
        p.query.clear();
        assert!(p.found().is_empty());
    }
}
