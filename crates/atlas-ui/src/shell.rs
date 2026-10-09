//! The shell: every command atlas-ui has, the menu bar that lists them, the command palette (⌘K)
//! that finds them, and the keys of the key map that reach them.

use egui::{Id, Key, RichText, Ui};

use atlas_api::Action;

use crate::keys::KeyMap;
use crate::theme::Theme;

/// The menu of the menu bar a command is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    File,
    Edit,
    View,
    Go,
    Token,
    /// ATL-12: what the store holds.
    Store,
    /// ATL-12: a library measured.
    Library,
}

impl Menu {
    pub const ALL: [Menu; 7] = [
        Menu::File,
        Menu::Edit,
        Menu::View,
        Menu::Go,
        Menu::Token,
        Menu::Store,
        Menu::Library,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Menu::File => "File",
            Menu::Edit => "Edit",
            Menu::View => "View",
            Menu::Go => "Go",
            Menu::Token => "Token",
            Menu::Store => "Store",
            Menu::Library => "Library",
        }
    }
}

/// A command: its id (what the key map names), its title and its menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommandDef {
    pub id: &'static str,
    pub title: &'static str,
    pub menu: Menu,
}

const fn def(id: &'static str, title: &'static str, menu: Menu) -> CommandDef {
    CommandDef { id, title, menu }
}

/// Every command atlas-ui has. The menu bar and the palette list exactly these.
pub const COMMANDS: &[CommandDef] = &[
    def("file.open-project", "Open a project…", Menu::File),
    def("file.new-project", "New project…", Menu::File),
    def("file.save", "Save", Menu::File),
    def("file.discard", "Discard unsaved edits", Menu::File),
    // ATL-51: a pull request of the data reviewed, apart from the working tree.
    def("file.review", "Review pull request…", Menu::File),
    def("file.quit", "Quit", Menu::File),
    def("edit.undo", "Undo", Menu::Edit),
    def("edit.redo", "Redo", Menu::Edit),
    def("edit.copy", "Copy", Menu::Edit),
    def("edit.find", "Find…", Menu::Edit),
    def("edit.select-all", "Select all", Menu::Edit),
    def("edit.copy-declaration", "Copy the declaration", Menu::Edit),
    def("view.palette", "Command palette…", Menu::View),
    def("view.functions", "Functions", Menu::View),
    def("view.steps", "Steps", Menu::View),
    def("view.code", "C", Menu::View),
    def("view.evidence", "Evidence", Menu::View),
    def("view.manual", "Manual", Menu::View),
    def("view.header-file", "Header", Menu::View),
    def("view.review", "Review", Menu::View),
    def("view.structures", "Structures", Menu::View),
    def("view.module_state", "Module state", Menu::View),
    def("code.c", "The C", Menu::View),
    def("code.listing", "The assembly", Menu::View),
    // ATL-24: what the compiler inserted, folded in the C unless this shows it.
    def("code.compiler", "Show compiler-inserted code", Menu::View),
    def("view.fill", "Fill in the step", Menu::View),
    def("view.step-evidence", "Evidence for the step", Menu::View),
    def("view.header", "The header block", Menu::View),
    def("view.constants", "Constants", Menu::View),
    def("view.freebsd", "FreeBSD's page", Menu::View),
    def("view.project", "Project", Menu::View),
    def("view.preview", "Preview in browser", Menu::View),
    // ATL-55.5: the queue opened, or folded to its rail.
    def("view.queue", "Show or hide the queue", Menu::View),
    def("go.left", "Previous token", Menu::Go),
    def("go.right", "Next token", Menu::Go),
    def("go.up", "Line above", Menu::Go),
    def("go.down", "Line below", Menu::Go),
    def("go.open", "Open the token's menu", Menu::Go),
    def("go.back", "Back", Menu::Go),
    def("go.next-step", "Next step", Menu::Go),
    def("go.previous-step", "Previous step", Menu::Go),
    def("token.customize", "Rename or retype…", Menu::Token),
    def("token.card", "Show the declaration", Menu::Token),
    def("token.follow", "Follow it", Menu::Token),
    def("token.uses", "Show every use", Menu::Token),
    def("token.value", "Name this value only", Menu::Token),
    // ATL-45: a local's split panel, and a split at the value selected.
    def("token.split", "Split…", Menu::Token),
    def("token.split-here", "Split here", Menu::Token),
    def("token.global", "Name the global…", Menu::Token),
    // ATL-39: the function shown, or the unexported function the token is, named and typed.
    def("token.name", "Rename…", Menu::Token),
    def("store.add-firmware", "Add firmware…", Menu::Store),
    def("store.add-title", "Add title…", Menu::Store),
    def("library.measure", "Measure…", Menu::Library),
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
    }
}

/// The token menu's action a command runs, for the Token menu's commands.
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

/// The menu bar: every command under its menu, with its key, a toggle drawn selected while
/// `checked` says it is on. The command clicked, if one was.
pub fn menu_bar(
    ui: &mut Ui,
    t: &Theme,
    keys: &KeyMap,
    enabled: &dyn Fn(&str) -> bool,
    checked: &dyn Fn(&str) -> bool,
) -> Option<&'static str> {
    let mut run = None;
    egui::MenuBar::new().ui(ui, |ui| {
        // ATL-55.5: the name is the top bar's, under the menus until stage 9 removes them.
        let _ = t;
        for menu in Menu::ALL {
            ui.menu_button(menu.title(), |ui| {
                for c in COMMANDS.iter().filter(|c| c.menu == menu) {
                    if ["view.queue", "view.functions", "file.quit"].contains(&c.id) {
                        ui.separator();
                    }
                    let mut b = egui::Button::new(c.title).selected(checked(c.id));
                    if let Some(k) = keys.words(ui.ctx(), c.id) {
                        b = b.shortcut_text(k);
                    }
                    if ui.add_enabled(enabled(c.id), b).clicked() {
                        run = Some(c.id);
                        ui.close();
                    }
                }
            });
        }
    });
    run
}

/// The command palette: a field that finds a command by its title, and the commands it finds,
/// each with its key where it has one.
#[derive(Default)]
pub struct Palette {
    pub open: bool,
    pub query: String,
    /// The row Enter runs; the arrows move it.
    pub row: usize,
    focus: bool,
}

impl Palette {
    pub fn show(&mut self) {
        self.open = true;
        self.query.clear();
        self.row = 0;
        self.focus = true;
    }

    /// The commands the query finds, in the order of [`COMMANDS`].
    pub fn found(&self) -> Vec<&'static CommandDef> {
        let q = self.query.trim().to_lowercase();
        COMMANDS
            .iter()
            .filter(|c| {
                q.is_empty()
                    || c.title.to_lowercase().contains(&q)
                    || c.menu.title().to_lowercase().contains(&q)
            })
            .collect()
    }

    /// Drawn while open; the command chosen, if one was.
    pub fn ui(
        &mut self,
        ctx: &egui::Context,
        t: &Theme,
        keys: &KeyMap,
        enabled: &dyn Fn(&str) -> bool,
    ) -> Option<&'static str> {
        if !self.open {
            return None;
        }
        let found = self.found();
        self.row = self.row.min(found.len().saturating_sub(1));
        let (down, up, enter) = ctx.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, Key::ArrowDown),
                i.consume_key(egui::Modifiers::NONE, Key::ArrowUp),
                i.consume_key(egui::Modifiers::NONE, Key::Enter),
            )
        });
        if down && self.row + 1 < found.len() {
            self.row += 1;
        }
        if up {
            self.row = self.row.saturating_sub(1);
        }
        let mut run = None;
        if enter {
            run = found.get(self.row).filter(|c| enabled(c.id)).map(|c| c.id);
        }
        let modal = egui::Modal::new(Id::new("command-palette"))
            .frame(t.popup_frame().inner_margin(egui::Margin::same(10)))
            .show(ctx, |ui| {
                ui.set_width(460.0);
                ui.label(RichText::new("Command palette").color(t.bright).strong());
                let field = ui.add(
                    egui::TextEdit::singleline(&mut self.query)
                        .desired_width(f32::INFINITY)
                        .hint_text("a command")
                        .id_salt("palette-query"),
                );
                field.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "command")
                });
                if self.focus {
                    field.request_focus();
                    self.focus = false;
                }
                if field.changed() {
                    self.row = 0;
                }
                ui.add_space(4.0);
                for (i, c) in found.iter().enumerate() {
                    let on = enabled(c.id);
                    let mut b = egui::Button::new(c.title)
                        .selected(i == self.row)
                        .min_size(egui::vec2(ui.available_width(), 22.0));
                    if let Some(k) = keys.words(ctx, c.id) {
                        b = b.shortcut_text(k);
                    }
                    if ui.add_enabled(on, b).clicked() {
                        run = Some(c.id);
                    }
                }
                if found.is_empty() {
                    ui.label(RichText::new("no command").color(t.dim));
                }
            });
        if modal.should_close() || run.is_some() {
            self.open = false;
        }
        run
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_has_one_id_and_every_token_action_a_command() {
        for (i, c) in COMMANDS.iter().enumerate() {
            assert!(
                !COMMANDS[..i].iter().any(|d| d.id == c.id),
                "{} twice",
                c.id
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
    fn the_palette_finds_by_title() {
        let mut p = Palette {
            query: "hide the queue".into(),
            ..Palette::default()
        };
        let found: Vec<&str> = p.found().iter().map(|c| c.id).collect();
        assert_eq!(found, vec!["view.queue"]);
        // Control: an empty query finds every command.
        p.query.clear();
        assert_eq!(p.found().len(), COMMANDS.len());
    }
}
