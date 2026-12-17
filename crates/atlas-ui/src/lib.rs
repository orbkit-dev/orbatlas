//! The egui front end: components, views and the shell's fixed columns (ATL-55.5). Talks to
//! atlas-api only.
#![forbid(unsafe_code)]

pub mod atoms;
pub mod blocks;
pub mod cache;
pub mod components;
mod function_key;
pub mod gallery;
pub mod keys;
pub mod overlays;
pub mod quit;
pub mod reopen;
pub mod shell;
pub mod theme;
pub mod views;
pub mod words;
pub mod workspace;

use egui::{Rect, RichText, Ui};

use atlas_api::{Atlas, Command, Edit, FunctionId, PageId, Projects, Refusal, TokenAt, Versions};

use keys::KeyMap;
use shell::{command_action, plain_key, Palette};
use theme::Tokens;
use views::code::CodeView;
use views::constants::{ConstantsView, ValuesRows};
use views::function::FunctionView;
use views::functions::FunctionsView;
use views::jobs::{Form, JobsView};
use views::manual::ManualView;
use views::project::{ProjectAction, ProjectView};
use views::structures::StructuresView;
use workspace::{Aside, Material, MaterialChoice, QueueState, Workspace};

/// The key the recent projects are saved under, per viewer, by eframe's storage.
pub const RECENT_KEY: &str = "atlas-recent";
/// How many recent projects are remembered.
pub const RECENT: usize = 8;

/// A project opened lately (board `ProjectDialogs`): its directory as it answered, and the
/// platform and the firmware its names are for, said under its name.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Recent {
    pub root: String,
    #[serde(default)]
    pub platform: String,
    #[serde(default)]
    pub firmware: Option<String>,
}

impl Recent {
    /// A project known by its directory alone (one saved before ATL-64 kept more).
    pub fn at(root: &str) -> Recent {
        Recent {
            root: root.to_string(),
            ..Recent::default()
        }
    }
}
/// The key the steps skipped for now are saved under (ATL-55.4): the viewer's own, beside the
/// app's settings, never in orbdata (docs/ui/redesign.md 11.8).
pub const SKIPPED_KEY: &str = "atlas-skipped";

/// The current subject: every view shows its side of it, and no view reaches into another.
#[derive(Clone, Debug, Default)]
pub struct Selection {
    pub function: Option<FunctionId>,
    pub token: Option<TokenAt>,
    /// An API structure, by its layout key (ATL-2.5).
    pub layout: Option<String>,
    /// A structure of the image's annotations/, by its name (ATL-42).
    pub image_structure: Option<String>,
    /// Which of the two the Structures view shows (ATL-42).
    pub structures: StructureKind,
    /// The Structures view asked to be shown, by a type card's Edit structure or by Name it.
    pub show_structures: bool,
    /// The steps asked to be shown, by an argument's Go to its step (ATL-55.4).
    pub show_steps: bool,
    /// A range of module state, `[start, end)`.
    pub range: Option<(u64, u64)>,
    /// The step of the function selected, where one is; else its next step is shown.
    pub step: Option<usize>,
    /// The step the step card shows now, of its function (ATL-55.4): what the evidence is of.
    pub shown_step: Option<(FunctionId, usize)>,
    /// What that step is (ATL-55.7): its kind, its position and its words, as the step card last
    /// showed it, so the code marks its places without asking the steps itself.
    pub shown_kind: Option<ShownStep>,
    /// A constant set, by its name (ATL-2.6).
    pub set: Option<String>,
    /// The line of the code view the selected token is on (ATL-2.9): what a source form's "the
    /// line selected in the code view" takes its address from.
    pub line: Option<LineAt>,
    /// A line cited for the current step (ATL-55.7): the step card's source form takes it.
    pub cite: Option<LineAt>,
    /// A line of the code asked to be scrolled into view (ATL-55.7: a fact of the evidence).
    pub scroll: Option<usize>,
    /// A function a fact of the evidence names, asked to be read in the code as a call followed
    /// is (ATL-55.7): the step stays.
    pub follow: Option<FunctionId>,
    /// A FreeBSD page an evidence entry was clicked to (ATL-55.12): shown in the evidence's place.
    pub page: Option<PageId>,
    /// The code of the function selected asked to be shown (ATL-55.9: an access of a structure
    /// opened from its evidence or its field's menu).
    pub show_code: bool,
}

/// The step the step card shows, as the code view marks its places (ATL-55.7).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShownStep {
    pub function: FunctionId,
    pub kind: String,
    pub position: Option<usize>,
    /// Its words: "argument 2".
    pub words: String,
}

/// The two kinds of structure the Structures view shows, never one (ATL-42): an API structure of
/// names/, measured, in the headers; a structure of the image's annotations/, a reading aid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StructureKind {
    #[default]
    Api,
    Image,
}

impl Selection {
    /// The Structures view asked to show the image's structure `name`.
    pub fn edit_image_structure(&mut self, name: &str) {
        self.image_structure = Some(name.to_string());
        self.structures = StructureKind::Image;
        self.show_structures = true;
    }

    /// The Structures view asked to show the API structure whose layout key is `key`.
    pub fn edit_api_structure(&mut self, key: &str) {
        self.layout = Some(key.to_string());
        self.structures = StructureKind::Api;
        self.show_structures = true;
    }
}

/// A line of the code view: the function, the reading it is a line of, the line, and its
/// address where it has one: the listing's line's, a line of the C its first instruction's
/// (ATL-55.7).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineAt {
    pub function: FunctionId,
    pub view: atlas_api::View,
    pub line: usize,
    pub address: Option<u64>,
    /// The image the code shown is read from, as atlas-api names it (`FunctionC::image`): what
    /// a reading of the line cites, whichever library the source is for. `None` for a caller
    /// corpus's code, whose library's id names its image, or where the code names none.
    pub image: Option<String>,
}

/// A view, drawn in a column of its workspace (ATL-55.5, [`workspace`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tab {
    Functions,
    Code,
    Steps,
    Evidence,
    Manual,
    /// ATL-84: every call site of the function, the material's fifth choice.
    Sites,
    /// The structures (ATL-42): the API structures and this image's, in two sections.
    Structures,
    ModuleState,
    Constants,
    Freebsd,
    Project,
    /// The library's headers as generated now (ATL-17).
    Header,
    /// The pull request under review (ATL-51).
    Review,
}

impl Tab {
    pub const ALL: [Tab; 13] = [
        Tab::Functions,
        Tab::Steps,
        Tab::Code,
        Tab::Evidence,
        Tab::Manual,
        Tab::Sites,
        Tab::Structures,
        Tab::ModuleState,
        Tab::Constants,
        Tab::Freebsd,
        Tab::Project,
        Tab::Header,
        Tab::Review,
    ];

    /// The id the cache knows the view by while it is drawn (ATL-38).
    pub fn id(self) -> egui::Id {
        egui::Id::new(("tab", self))
    }

    pub fn title(self) -> &'static str {
        match self {
            Tab::Functions => "Functions",
            Tab::Code => "C",
            Tab::Steps => "Steps",
            Tab::Evidence => "Evidence",
            Tab::Manual => "Manual",
            Tab::Sites => words::SITES_TAB,
            Tab::Structures => "Structures",
            Tab::ModuleState => "Module state",
            Tab::Constants => "Constants",
            Tab::Freebsd => "FreeBSD's page",
            Tab::Project => "Project",
            Tab::Header => "Header",
            Tab::Review => "Review",
        }
    }

    /// The View menu's command that shows it.
    pub fn command(self) -> &'static str {
        match self {
            Tab::Functions => "view.functions",
            Tab::Code => "view.code",
            Tab::Steps => "view.steps",
            Tab::Evidence => "view.evidence",
            Tab::Manual => "view.manual",
            Tab::Sites => "view.sites",
            Tab::Structures => "view.structures",
            Tab::ModuleState => "view.module_state",
            Tab::Constants => "view.constants",
            Tab::Freebsd => "view.freebsd",
            Tab::Project => "view.project",
            Tab::Header => "view.header-file",
            Tab::Review => "view.review",
        }
    }
}

/// The version a viewer looks at (board `Firmware`): the firmware and the comparison from the
/// context line's popover, the SDK level in Project. The viewer's, never the project's; the
/// platform is the session's (ATL-66.5, [`AtlasUi::select_platform`]).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct VersionPick {
    pub library: String,
    pub firmware: String,
    pub arm: Option<String>,
    pub compare: Option<String>,
}

impl VersionPick {
    /// The first of each, as the bar offers them.
    pub fn first(v: &Versions) -> VersionPick {
        VersionPick {
            library: v.library.clone(),
            firmware: v
                .firmwares
                .first()
                .map(|c| c.id.clone())
                .unwrap_or_default(),
            arm: None,
            compare: None,
        }
    }
}

/// What opens the browser's preview (ATL-17): the desktop's local server, given where to ask the
/// project and the function whose page to open. Its answer is said in the strip (ATL-55.11).
pub trait Previewer {
    fn open(
        &mut self,
        asker: Option<&cache::Asker>,
        function: Option<&FunctionId>,
    ) -> Result<String, String>;
}

pub struct AtlasUi {
    /// The project, reached through [`cache::Cached`] (ATL-13): every view asks it each frame.
    pub atlas: Box<dyn Atlas>,
    pub theme: Tokens,
    /// The workspace of the top bar shown (ATL-55.5).
    pub workspace: Workspace,
    /// What Functions' material column shows.
    pub material: Material,
    /// The material by the step shown, and the person's choice for one step (ATL-55.8).
    pub material_choice: MaterialChoice,
    /// What its evidence column shows.
    pub aside: Aside,
    /// Whether the queue is open or folded to its rail.
    pub queue: QueueState,
    /// Where each view was drawn last frame.
    drawn_at: Vec<(Tab, Rect)>,
    /// Where a panel that edits was drawn last frame: the floating panel's body.
    panel_at: Option<Rect>,
    /// What the top bar and the rail say, as read after the views last frame.
    shell_read: ShellRead,
    /// The context line's popover (board `Firmware`) open.
    pub versions_open: bool,
    /// A library opened from the queue's own picker: the queue stays open over its first function.
    reopen_queue: bool,
    /// A library opened from Project: Functions is shown once it has opened.
    show_opened: bool,
    pub sel: Selection,
    pub code: CodeView,
    pub functions: FunctionsView,
    pub function: FunctionView,
    pub structures: StructuresView,
    pub module_state: views::module_state::ModuleStateView,
    pub constants: ConstantsView,
    pub values: ValuesRows,
    pub freebsd: ManualView,
    /// ATL-84: the code view's Call sites, what it searches for.
    pub sites: views::sites::SitesView,
    pub project: ProjectView,
    /// The viewer's own marks (ATL-55.9): steps skipped, proposals dismissed.
    pub own: views::own::Own,
    /// The long jobs' forms and progress (ATL-12).
    pub jobs: JobsView,
    pub header: views::header::HeaderView,
    /// The pull request under review (ATL-51).
    pub review: views::review::ReviewView,
    /// A pull request the command line asked to review (`--review`): started on the first frame.
    pub review_given: Option<String>,
    /// What opens the browser's preview, where the window has one (ATL-17).
    pub previewer: Option<Box<dyn Previewer>>,
    /// Where another thread asks the project, where it is asked on a worker.
    asker: Option<cache::Asker>,
    /// What the cache is told of the frames and the views drawn (ATL-38).
    views: Option<cache::Views>,
    /// What opens and makes projects, where the launcher may (ATL-2.7).
    pub projects: Option<Box<dyn Projects>>,
    /// The projects opened last, the latest first: the viewer's, saved with the app's settings.
    pub recent: Vec<Recent>,
    pub status: Option<String>,
    pub keys: KeyMap,
    pub palette: Palette,
    /// Leaving the project, while it asks about unsaved edits (ATL-20).
    pub quit: quit::Quit,
    /// What the window's edited dot shows now, where it was set.
    dot: Option<bool>,
    pub version: Option<VersionPick>,
    /// Where the project is asked: on this thread, or on a worker that repaints this context.
    asking: Asking,
    /// No function was listed yet when the window opened: the first listed is selected once it is.
    pick_first: bool,
    /// A library asked to open (ATL-14), from the project view or the functions list: its first
    /// function is selected once its list has answered.
    pub opening: Option<String>,
    /// ATL-74: the function of a set's queue the library is opened at, in place of its first.
    opening_at: Option<FunctionId>,
    /// The opening notes, as the project last answered them, and whether the person put them away.
    notes: Vec<String>,
    /// What the notes offer (ATL-12): the digest note's Regenerate.
    note_actions: Vec<atlas_api::NoteAction>,
    pub notes_hidden: bool,
    /// Where the viewer left each project, by root, saved with the app's settings (ATL-41).
    pub places: reopen::Places,
    /// The platform chosen last in each project, by root (ATL-66.5): the viewer's.
    pub chosen: reopen::Chosen,
    /// How far the place saved for this project is restored.
    pub reopen: reopen::Reopen,
    /// The project's root, once it has answered: what its place is saved under.
    root: Option<String>,
    /// The function the window opened at by default, while the saved place is restored: one
    /// chosen in its stead ends the restoring.
    opened_at: Option<FunctionId>,
    /// The library the command line opened (`--library`): it wins over the place saved.
    pub library_given: Option<String>,
    /// Whether a frame was drawn yet ([`cache::LOG_VAR`] logs the first).
    drawn: bool,
    installed: bool,
    /// What the last edit did, drawn above the view it was made from with Undo (ATL-55.3).
    pub confirmation: Option<Confirmed>,
    /// A command of the shell (a menu's item, the palette, a key) refused: drawn where the
    /// confirmation is, never in the status bar (ATL-55.3).
    pub refused: Option<Confirmed>,
    /// What each edit Undo would take back did, in words, the last last; and what Redo would do.
    done: Vec<Done>,
    undone: Vec<Done>,
    /// The strip's Undo pressed this frame.
    undo_asked: bool,
    /// The strip's other button pressed this frame (what opening the project noticed: Project).
    lead_asked: bool,
    /// What the status said last, drawn as a neutral strip once when it changes (ATL-55.11: no
    /// status bar).
    said: Option<String>,
    /// ATL-55.11, board `Palette`: the shortcut sheet (the `?` key) shown.
    pub sheet: bool,
    /// ATL-55.11, board `Saving`: the unsaved edits' list open under the top bar's words, Discard
    /// all asking, and a save refused, said under Save where it was pressed.
    pub unsaved_open: bool,
    pub discard_open: bool,
    pub save_refused: Option<String>,
    /// ATL-62: a save answered, its report not read yet: the revision it made, and the edits'
    /// words before it, the last last.
    save_pending: Option<(atlas_api::Revision, Vec<Done>)>,
    /// ATL-62, board `Saving`: a save that refused a file, said under Save where it was pressed.
    pub saved_partly: Option<PartSaved>,
    /// The palette's content as last made, so a row chosen runs what was drawn.
    palette_content: views::palette::Content,
    /// ATL-55.11, board `Firmware`: another firmware read or compared, the viewer's own.
    pub firmware_view: views::firmware::FirmwareView,
    /// ATL-66.8: the platform the library is compared with, the viewer's own, and what the
    /// comparison holds of its own.
    pub platform_compare: Option<String>,
    pub platforms_view: views::platforms::PlatformsView,
}

/// What a save that refused a file did (ATL-62, board `Saving`): its report, and each edit it took
/// up in the window's own words, the last first, with whether it was written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartSaved {
    pub report: atlas_api::SaveReport,
    pub edits: Vec<(String, bool)>,
}

/// An edit done, as the unsaved list says it (board `Saving`): what it did, its library, when.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Done {
    pub words: String,
    pub library: Option<String>,
    pub at: std::time::Instant,
}

/// What the shell says, read after the views (ATL-55.5): the rail's words, the context line and
/// how many edits are unsaved.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ShellRead {
    rail: String,
    context: String,
    unsaved: usize,
}

/// The confirmation strip's content (ATL-55.3): the view it is drawn above, what it says, and
/// whether it offers Undo; a refusal of the shell's is drawn in the same place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confirmed {
    pub tab: Tab,
    pub text: String,
    pub undo: bool,
    /// An edit taken back, done again, saved or dropped: said, not celebrated.
    pub neutral: bool,
    /// Words of a button in Undo's place, where the strip leads somewhere (ATL-55.11).
    pub lead: Option<&'static str>,
}

/// Where [`AtlasUi`] asks its project (ATL-13).
#[derive(Clone)]
enum Asking {
    Inline,
    Background(Option<egui::Context>, std::time::Duration),
}

impl AtlasUi {
    /// The window over `atlas`, every query asked on this thread and kept per revision.
    pub fn new(atlas: Box<dyn Atlas>) -> AtlasUi {
        AtlasUi::asking(atlas, Asking::Inline)
    }

    /// The window over `atlas`, asked on a worker thread: a query that has not answered within
    /// `budget` shows Loading, and `wake` is repainted when it has (ATL-13).
    pub fn in_background(
        atlas: Box<dyn Atlas>,
        wake: Option<egui::Context>,
        budget: std::time::Duration,
    ) -> AtlasUi {
        AtlasUi::asking(atlas, Asking::Background(wake, budget))
    }

    fn asking(atlas: Box<dyn Atlas>, asking: Asking) -> AtlasUi {
        let cached = match &asking {
            Asking::Inline => cache::Cached::inline(atlas),
            Asking::Background(wake, budget) => {
                cache::Cached::background(atlas, wake.clone(), *budget)
            }
        };
        let asker = cached.asker();
        let views = Some(cached.views());
        let atlas: Box<dyn Atlas> = Box::new(cached);
        let function = atlas.functions().first().map(|(f, _)| f.clone());
        AtlasUi {
            pick_first: function.is_none(),
            opening: None,
            opening_at: None,
            asking,
            notes: Vec::new(),
            note_actions: Vec::new(),
            notes_hidden: false,
            places: reopen::Places::default(),
            chosen: reopen::Chosen::default(),
            reopen: reopen::Reopen::default(),
            root: None,
            opened_at: function.clone(),
            library_given: None,
            drawn: false,
            atlas,
            theme: Tokens::default(),
            workspace: Workspace::default(),
            material: Material::default(),
            material_choice: MaterialChoice::default(),
            aside: Aside::default(),
            queue: QueueState::default(),
            drawn_at: Vec::new(),
            panel_at: None,
            shell_read: ShellRead::default(),
            versions_open: false,
            reopen_queue: false,
            show_opened: false,
            sel: Selection {
                function,
                ..Selection::default()
            },
            code: CodeView::default(),
            functions: FunctionsView::default(),
            function: FunctionView::default(),
            structures: StructuresView::default(),
            module_state: views::module_state::ModuleStateView::default(),
            constants: ConstantsView::default(),
            values: ValuesRows::default(),
            freebsd: ManualView::of(
                views::manual::PageKind::Freebsd,
                PageId {
                    name: "unlink".into(),
                    section: "2".into(),
                },
            ),
            sites: views::sites::SitesView::default(),
            project: ProjectView::default(),
            own: views::own::Own::default(),
            jobs: JobsView::default(),
            header: views::header::HeaderView::default(),
            review: views::review::ReviewView::default(),
            review_given: None,
            previewer: None,
            asker,
            views,
            projects: None,
            recent: Vec::new(),
            status: None,
            keys: KeyMap::default(),
            palette: Palette::default(),
            quit: quit::Quit::default(),
            dot: None,
            version: None,
            installed: false,
            confirmation: None,
            refused: None,
            done: Vec::new(),
            undone: Vec::new(),
            undo_asked: false,
            lead_asked: false,
            said: None,
            sheet: false,
            unsaved_open: false,
            discard_open: false,
            save_refused: None,
            save_pending: None,
            saved_partly: None,
            palette_content: views::palette::Content::default(),
            firmware_view: views::firmware::FirmwareView::default(),
            platform_compare: None,
            platforms_view: views::platforms::PlatformsView::default(),
        }
    }

    /// Whether `tab` is drawn now: its workspace is shown, and its column with it (ATL-55.5).
    pub fn shown(&self, tab: Tab) -> bool {
        if Workspace::of(tab) != self.workspace {
            return false;
        }
        // A panel that edits floats over the columns (owner, 2026-10-15): the evidence stays.
        let evidence = !self.queue.open;
        match tab {
            Tab::Functions => self.queue.open,
            Tab::Code => self.material == Material::Code,
            Tab::Manual => self.material == Material::Manual,
            Tab::Evidence => evidence && self.aside == Aside::Evidence,
            Tab::Freebsd => evidence && matches!(self.aside, Aside::Freebsd | Aside::Page),
            _ => true,
        }
    }

    /// Where the strip goes for an edit of no view (a menu's item, a key, the palette): above the
    /// steps where they are drawn (the step card's place), else the first view drawn of those
    /// the person works in.
    fn strip_tab(&self) -> Tab {
        [Tab::Steps, Tab::Code, Tab::Functions]
            .into_iter()
            .chain(Tab::ALL)
            .find(|t| self.shown(*t))
            .unwrap_or(Tab::Steps)
    }

    /// The commands answered since the last frame, read into the confirmation strip (ATL-55.3):
    /// an edit applied says what it did, above the view it was made from, with Undo; Undo says
    /// what it took back there, Redo what it did again; a refusal of the shell's is drawn there
    /// too, one of a view's beside its control by the view.
    fn read_edits(&mut self) {
        let Some(views) = &self.views else { return };
        for e in views.edits() {
            let from = e
                .view
                .and_then(|id| Tab::ALL.into_iter().find(|t| t.id() == id));
            let kept = self.confirmation.as_ref().map(|c| c.tab);
            let tab = match e.edit {
                Edit::Undo | Edit::Redo => from.or(kept),
                _ => from,
            }
            .filter(|t| self.shown(*t))
            .unwrap_or_else(|| self.strip_tab());
            let applied = match &e.answer {
                Ok(a) => a,
                Err(r) => {
                    // ATL-55.11, board `Saving`: a save refused is said under Save, where it was
                    // pressed.
                    if matches!(e.edit, Edit::Save { .. }) && from.is_none() {
                        self.save_refused = Some(words::refusal(r));
                    } else if from.is_none() {
                        self.refused = Some(Confirmed {
                            tab,
                            text: format!("{} {}", words::refusal(r), words::NOTHING_CHANGED),
                            undo: false,
                            neutral: false,
                            lead: None,
                        });
                    }
                    continue;
                }
            };
            self.refused = None;
            // ATL-62: what a save refused stays said until the next change.
            self.saved_partly = None;
            let said = words::applied(&e.edit, &applied.message);
            let (text, undo, neutral) = match e.edit {
                Edit::Undo => match self.done.pop() {
                    Some(w) => {
                        let text = format!("Undone: {}", w.words);
                        self.undone.push(w);
                        (text, false, true)
                    }
                    None => (said, false, true),
                },
                Edit::Redo => match self.undone.pop() {
                    Some(w) => {
                        let text = format!("Done again: {}", w.words);
                        self.done.push(Done {
                            at: std::time::Instant::now(),
                            ..w
                        });
                        (text, true, false)
                    }
                    None => (said, true, false),
                },
                // ATL-62: a save writes every file whose check passes; what it refused is read
                // from its report once it is answered (`overlays::saved_now`), the edits of a
                // file refused kept in the list in their order.
                Edit::Save { .. } => {
                    self.save_pending = Some((applied.revision, std::mem::take(&mut self.done)));
                    self.undone.clear();
                    self.save_refused = None;
                    (said, false, true)
                }
                Edit::Discard => {
                    self.done.clear();
                    self.undone.clear();
                    self.save_refused = None;
                    (said, false, true)
                }
                _ => {
                    self.done.push(Done {
                        words: said.clone(),
                        library: self.library(),
                        at: std::time::Instant::now(),
                    });
                    self.undone.clear();
                    (said, true, false)
                }
            };
            self.confirmation = Some(Confirmed {
                tab,
                text,
                undo,
                neutral,
                lead: None,
            });
        }
    }

    /// What the cache is told of the frames and the views drawn, where it is asked on a worker or
    /// in line (ATL-38).
    pub fn views(&self) -> Option<&cache::Views> {
        self.views.as_ref()
    }

    /// ATL-71: whether the library open can be compared with `platform`: the project holds it and
    /// the session is on another.
    fn comparable(&self, platform: &str) -> bool {
        self.library().is_some()
            && self.atlas.project(self.atlas.revision()).is_ok_and(|p| {
                p.platform != platform && p.platforms.iter().any(|h| h.platform == platform)
            })
    }

    /// Whether the command `id` can run now.
    pub fn enabled(&self, id: &str) -> bool {
        let token = self.sel.token.is_some();
        match id {
            "go.open" => token,
            "edit.undo" | "edit.redo" => self.atlas.history(self.atlas.revision()).is_ok_and(|h| {
                if id == "edit.undo" {
                    !h.undo.is_empty()
                } else {
                    !h.redo.is_empty()
                }
            }),
            "edit.copy" => self.code.range.is_some(),
            // ATL-55.11: the step card's own buttons, where the card offers them.
            "step.accept" => {
                self.workspace == Workspace::Functions
                    && self
                        .function
                        .offered
                        .primary
                        .as_ref()
                        .is_some_and(|(_, on)| *on)
            }
            "step.skip" => self.workspace == Workspace::Functions && self.function.offered.skip,
            "view.unsaved" | "file.discard" => self.shell_read.unsaved > 0,
            "view.both" | "view.manual" | "view.sites" | "view.freebsd" => {
                self.sel.function.is_some()
            }
            "go.next-function" => self.library().is_some(),
            "view.firmware" | "view.shortcuts" => true,
            "view.compare-ps5" | "view.compare-ps4" => {
                self.comparable(&id["view.compare-".len()..])
            }
            "view.preview" => self.previewer.is_some(),
            "view.queue" => self.workspace.queue().is_some() && !self.workspace.fixed_queue(),
            "edit.select-all" | "code.c" | "code.listing" => self.sel.function.is_some(),
            "go.back" => !self.code.back.is_empty(),
            // ATL-39: the token's function, else the unexported function shown.
            // ATL-55.7: F2 names what the token is (a local, a global, an argument's step, an
            // unexported function), else the unexported function shown.
            "token.name" => {
                let offers = self.code.offers(self.atlas.as_ref(), &self.sel);
                [
                    atlas_api::Action::Name,
                    atlas_api::Action::Customize,
                    atlas_api::Action::Global,
                ]
                .iter()
                .any(|a| offers.contains(a))
                    || self
                        .code
                        .displayed(&self.sel)
                        .is_some_and(|f| views::annotate::unexported(&f).is_some())
            }
            "edit.find" | "edit.find-library" | "go.left" | "go.right" | "go.up" | "go.down" => {
                self.sel.function.is_some()
            }
            "edit.copy-declaration" | "view.header" => self
                .sel
                .function
                .as_ref()
                .is_some_and(|f| self.atlas.declaration(self.atlas.revision(), f).is_ok()),
            "view.fill" | "view.step-evidence" | "go.next-step" | "go.previous-step" => {
                self.sel.function.as_ref().is_some_and(|f| {
                    self.atlas
                        .steps(self.atlas.revision(), f)
                        .is_ok_and(|s| !s.steps.is_empty())
                })
            }
            id => match command_action(id) {
                Some(action) => self
                    .code
                    .offers(self.atlas.as_ref(), &self.sel)
                    .contains(&action),
                None => shell::command(id).is_some(),
            },
        }
    }

    /// Whether the toggle `id` is on: the compiler's folded code shown (ATL-24).
    pub fn checked(&self, id: &str) -> bool {
        id == "code.compiler" && self.code.compiler
    }

    /// The command `id` run, as its menu item, its palette row and its key run it.
    pub fn run(&mut self, id: &str, ctx: &egui::Context) {
        if !self.enabled(id) {
            return;
        }
        // What it did, or why not, is read from the cache's log into the confirmation strip.
        let edit = |ui: &mut AtlasUi, edit: Edit| {
            let against = ui.atlas.revision();
            let _ = ui.atlas.command(Command { against, edit });
        };
        match id {
            "file.save" => edit(self, Edit::Save { confirmed: vec![] }),
            // ATL-55.11, board `Saving`: discarding every edit is the one place that asks twice.
            "file.discard" => {
                self.unsaved_open = true;
                self.discard_open = true;
            }
            "view.unsaved" => {
                self.unsaved_open = !self.unsaved_open;
                self.discard_open = false;
            }
            "step.accept" => {
                self.function.asked = Some(blocks::StepCardAction::Accept);
                self.show_tab(Tab::Steps);
            }
            "step.skip" => {
                self.function.asked = Some(blocks::StepCardAction::Secondary);
                self.show_tab(Tab::Steps);
            }
            "view.both" => {
                self.code.view = atlas_api::View::C;
                self.code.both = true;
                self.show_tab(Tab::Code);
            }
            "view.shortcuts" => self.sheet = true,
            "view.firmware" => self.versions_open = true,
            "view.compare-ps5" | "view.compare-ps4" => {
                self.platform_compare = Some(id["view.compare-".len()..].to_string());
                self.platforms_view = views::platforms::PlatformsView::default();
                self.show_tab(Tab::Functions);
            }
            "go.next-function" => self.next_function(),
            "edit.undo" => edit(self, Edit::Undo),
            "edit.redo" => edit(self, Edit::Redo),
            "edit.copy" => {
                if let Some(text) = self.code.selected_text() {
                    self.code.put(ctx, text.clone());
                    self.status = Some(format!("copied {} characters", text.chars().count()));
                }
            }
            "edit.select-all" => {
                self.show_tab(Tab::Code);
                self.code.select_all();
            }
            "code.c" | "code.listing" => {
                self.code.both = false;
                self.code.view = if id == "code.c" {
                    atlas_api::View::C
                } else {
                    atlas_api::View::Listing
                };
                self.show_tab(Tab::Code);
            }
            "code.compiler" => {
                self.code.compiler = !self.code.compiler;
                self.show_tab(Tab::Code);
            }
            "go.back" => {
                self.code.go_back(&mut self.sel);
                self.show_tab(Tab::Code);
            }
            "edit.find" => {
                self.show_tab(Tab::Code);
                self.code.open_find();
            }
            // ATL-59.12: Find over the whole library.
            "edit.find-library" => {
                self.show_tab(Tab::Code);
                self.code.open_find();
                self.code.find_library = true;
            }
            "view.palette" => self.palette.show(),
            "go.notes" => self.palette.show_notes(),
            "file.quit" => self.quit.ask(quit::Leave::Quit),
            // ATL-55.10: a job's form is a panel of the screen it belongs to, its progress that
            // screen's row: Review's pull request, Project's dump and title, a library's Measure.
            "file.review" => {
                self.jobs.ask(Form::review());
                self.review.asking = true;
                self.show_tab(Tab::Review);
            }
            // ATL-72: the working tree reviewed against HEAD, in Review's queue.
            "file.review-mine" => {
                self.review.asking = false;
                self.review.edited.clear();
                self.jobs.close();
                self.jobs.start(
                    self.atlas.as_mut(),
                    atlas_api::Job::ReviewChanges,
                    &mut self.status,
                );
                self.show_tab(Tab::Review);
            }
            "store.add-firmware" | "store.add-title" => {
                let (form, panel) = if id == "store.add-firmware" {
                    (Form::add_firmware(), views::project::Panel::Dump)
                } else {
                    (Form::add_title(), views::project::Panel::Title)
                };
                self.jobs.ask(form);
                self.project.open(panel, Some("first"));
                self.show_tab(Tab::Project);
            }
            "library.measure" => {
                let library = self
                    .sel
                    .function
                    .as_ref()
                    .map(|f| f.library.clone())
                    .unwrap_or_default();
                let job = atlas_api::Job::Measure {
                    library,
                    firmware: None,
                    platform: None,
                };
                self.jobs.start(self.atlas.as_mut(), job, &mut self.status);
                self.show_tab(Tab::Project);
            }
            "file.open-project" | "file.new-project" => {
                let focus = if id == "file.open-project" {
                    "project directory"
                } else {
                    "new project directory"
                };
                self.project
                    .open(views::project::Panel::Projects, Some(focus));
                self.show_tab(Tab::Project);
            }
            "edit.copy-declaration" => {
                let d = self
                    .sel
                    .function
                    .as_ref()
                    .and_then(|f| self.atlas.declaration(self.atlas.revision(), f).ok());
                if let Some(d) = d {
                    let text = FunctionView::declaration_text(&d);
                    ctx.copy_text(text.clone());
                    self.status = Some(format!("copied the declaration {text:?}"));
                }
            }
            // ATL-55.4: the result shows the header, or the manual page, whatever the step.
            "view.header" => {
                self.function.shows = match self.function.shows {
                    views::function::Shows::Header => views::function::Shows::ByStep,
                    _ => views::function::Shows::Header,
                };
                self.show_tab(Tab::Steps);
            }
            // ATL-55.4: the step is its card, its evidence the Evidence view's.
            "view.fill" => self.show_tab(Tab::Steps),
            "view.step-evidence" => self.show_tab(Tab::Evidence),
            "go.next-step" | "go.previous-step" => {
                let steps = self
                    .sel
                    .function
                    .as_ref()
                    .and_then(|f| self.atlas.steps(self.atlas.revision(), f).ok());
                if let Some(steps) = steps {
                    let at = self.function.step_shown(&steps, &self.sel).unwrap_or(0);
                    let next = if id == "go.next-step" {
                        (at + 1).min(steps.steps.len().saturating_sub(1))
                    } else {
                        at.saturating_sub(1)
                    };
                    self.sel.step = Some(next);
                    self.function.editing = None;
                }
            }
            // ATL-55.5: the queue opened, or folded to its rail.
            "view.queue" => self.queue.toggle(),
            "view.preview" => {
                let function = self.sel.function.clone();
                if let Some(p) = self.previewer.as_mut() {
                    match p.open(self.asker.as_ref(), function.as_ref()) {
                        Ok(said) => self.status = Some(said),
                        // ATL-55.3: a command of the menu refused is said where the confirmation
                        // strip is, never in the status bar.
                        Err(why) => {
                            self.refused = Some(Confirmed {
                                tab: self.strip_tab(),
                                text: format!("The preview did not open: {}", words::plain(&why)),
                                undo: false,
                                neutral: false,
                                lead: None,
                            })
                        }
                    }
                }
            }
            "go.left" => self.code.step(&mut self.sel, -1, 0),
            "go.right" => self.code.step(&mut self.sel, 1, 0),
            "go.up" => self.code.step(&mut self.sel, 0, -1),
            "go.down" => self.code.step(&mut self.sel, 0, 1),
            "go.open" => self
                .code
                .open_menu_at_selection(self.atlas.as_ref(), &self.sel),
            "token.name" => {
                self.show_tab(Tab::Code);
                self.code
                    .rename(self.atlas.as_mut(), &mut self.sel, ctx, &mut self.status);
            }
            id => {
                if let Some(tab) = Tab::ALL.into_iter().find(|t| t.command() == id) {
                    self.show_tab(tab);
                } else if let Some(action) = command_action(id) {
                    self.code.run_action(
                        action,
                        self.atlas.as_mut(),
                        &mut self.sel,
                        ctx,
                        &mut self.status,
                    );
                }
            }
        }
    }

    /// The commands whose keys were pressed this frame. A key typed as text reaches a command
    /// only where no field takes text and no popup or dialog is open; while one is, it is theirs.
    fn pressed(&mut self, ctx: &egui::Context) -> Vec<&'static str> {
        let typing = ctx.egui_wants_keyboard_input();
        let modal = self.palette.open
            || self.sheet
            || self.discard_open
            || self.code.customize_open()
            || self.quit.open();
        let popup = modal || self.code.popup_open() || self.unsaved_open || self.versions_open;
        let mut run = Vec::new();
        // ATL-55.11, board `Palette`: `?` shows the shortcut sheet, where it is typed into nothing.
        if !typing && !popup {
            let asked = ctx.input_mut(|i| {
                let n = i.events.len();
                i.events.retain(
                    |e| !matches!(e, egui::Event::Text(t) if t.as_str() == shell::SHEET_KEY),
                );
                i.events.len() != n
            });
            if asked {
                run.push("view.shortcuts");
            }
        }
        for (id, s) in self.keys.binds().to_vec() {
            let Some(c) = shell::command(&id) else {
                continue;
            };
            let plain = plain_key(s.logical_key) && s.modifiers.is_none();
            // ATL-55.13: a navigation key with a modifier (Alt+← for Back, 12.8) is a field's
            // while one takes text (a word to the left), and a bare arrow is not reached with
            // Alt held.
            let moves = plain_key(s.logical_key) && !s.modifiers.is_none();
            let alt = ctx.input(|i| i.modifiers.alt);
            if (plain && (typing || popup || alt))
                || (moves && typing)
                || (!plain && modal)
                || !self.enabled(c.id)
            {
                continue;
            }
            // ⌘A in a field selects the field's text, and ⌘Z undoes what was typed there.
            if ["edit.select-all", "edit.undo", "edit.redo"].contains(&c.id) && typing {
                continue;
            }
            // A selection of a page's text is copied by its labels, not as the token.
            let copied = c.id == "edit.copy"
                && !typing
                && !text_selected(ctx)
                && ctx.input_mut(|i| {
                    let n = i.events.len();
                    i.events.retain(|e| !matches!(e, egui::Event::Copy));
                    i.events.len() != n
                });
            if copied || ctx.input_mut(|i| i.consume_shortcut(&s)) {
                run.push(c.id);
            }
        }
        run
    }

    /// ATL-55.11, board `Palette`: the next function of the person's move in the queue's scope,
    /// after the one worked on, in the queue's order; its first step shown.
    fn next_function(&mut self) {
        let Some(library) = self.library() else {
            return;
        };
        let query = atlas_api::ListQuery {
            search: String::new(),
            ..self.functions.query(&library)
        };
        let Ok(list) = self.atlas.function_list(self.atlas.revision(), &query) else {
            return;
        };
        let groups = views::functions::groups(&list, self.sel.function.as_ref());
        let Some(moves) = groups.iter().find(|g| g.key == "exhausted") else {
            return;
        };
        let at = moves.rows.iter().position(|r| r.selected);
        let next = match at {
            Some(i) => moves.rows.get(i + 1).or(moves.rows.first()),
            None => moves.rows.first(),
        };
        let Some(next) = next.filter(|r| !r.selected) else {
            return;
        };
        let function = list
            .groups
            .iter()
            .flat_map(|g| &g.rows)
            .find(|r| crate::function_key::of(&r.function, "/") == next.key)
            .map(|r| r.function.clone());
        match function {
            Some(f) if f.library == library => {
                self.sel = Selection {
                    function: Some(f),
                    ..Selection::default()
                };
                self.show_tab(Tab::Steps);
            }
            // ATL-77: in another library of the set, by the open path a row of the set's queue
            // takes; its steps shown once it opened.
            Some(f) => {
                self.open_at(f);
                self.show_opened = true;
            }
            None => {}
        }
    }

    /// ATL-74, ATL-77: function `f` of another library opened: that library made current at it
    /// by [`Self::open_library`], the one path a row of a set's queue and the palette's next
    /// function take.
    fn open_at(&mut self, f: FunctionId) {
        self.opening = Some(f.library.clone());
        self.opening_at = Some(f);
    }

    /// The library looked at: the function selected's, else the project's first.
    fn library(&self) -> Option<String> {
        if let Some(f) = &self.sel.function {
            return Some(f.library.clone());
        }
        self.atlas
            .project(self.atlas.revision())
            .ok()
            .and_then(|p| p.libraries.first().map(|l| l.library.clone()))
    }

    /// The versions of the library looked at, and the viewer's pick of them, first of each until
    /// one is picked.
    fn versions(&mut self) -> Option<Result<(Versions, &mut VersionPick), Refusal>> {
        let library = self.library()?;
        let versions = match self.atlas.versions(self.atlas.revision(), &library) {
            Ok(v) => v,
            Err(r) => return Some(Err(r)),
        };
        if self
            .version
            .as_ref()
            .is_none_or(|p| p.library != versions.library)
        {
            self.version = Some(VersionPick::first(&versions));
        }
        let pick = self.version.as_mut()?;
        Some(Ok((versions, pick)))
    }

    /// ATL-55.11, board `Firmware`: what the viewer looks at: the project's firmware, another read,
    /// or another compared.
    pub fn looking(&mut self) -> views::firmware::Looking {
        let (versions, firmware, compare) = match self.versions() {
            Some(Ok((v, pick))) => (v, pick.firmware.clone(), pick.compare.clone()),
            _ => return views::firmware::Looking::Own,
        };
        let own = views::firmware::own(self.atlas.as_ref(), &versions);
        views::firmware::looking(own.as_deref(), &firmware, compare.as_deref())
    }

    /// The top bar's context line (board `Main`): the set the list is narrowed to, the library and
    /// what is looked at, `libSceTiny · PS4 11.00`.
    fn context_line(&mut self) -> String {
        // ATL-55.10, board Review: the pull request and the libraries it changes.
        if self.workspace == Workspace::Review {
            if let Ok(r) = self.atlas.review(self.atlas.revision()) {
                let mut libraries: Vec<&str> = Vec::new();
                for c in &r.changes {
                    if !libraries.contains(&c.library.as_str()) {
                        libraries.push(&c.library);
                    }
                }
                return if libraries.is_empty() {
                    r.pr.clone()
                } else {
                    format!("{} · {}", r.pr, libraries.join(", "))
                };
            }
        }
        let set = self.functions.set.clone();
        // ATL-66.5: the platform the session is on, and its firmware, said even where nothing of
        // it is measured yet, so the line still opens the platforms.
        let on = self.atlas.project(self.atlas.revision()).ok().map(|p| {
            (
                words::platform_words(&p.platform),
                p.firmware.unwrap_or_default(),
                p.platforms.len() > 1,
            )
        });
        let Some(library) = self.library() else {
            return match on {
                Some((platform, firmware, true)) => format!("{platform} {firmware}"),
                _ => String::new(),
            };
        };
        let scope = match set {
            Some(s) => format!("set {s} › {library}"),
            None => library,
        };
        let looked = match self.versions() {
            Some(Ok((v, pick))) => {
                let platform = on.as_ref().map_or_else(
                    || {
                        v.platforms
                            .first()
                            .map_or_else(String::new, |c| c.text.clone())
                    },
                    |(p, _, _)| p.clone(),
                );
                // ATL-55.11, board `Firmware`: another firmware read says so.
                let mut out = if Some(&pick.firmware) == v.firmwares.first().map(|c| &c.id) {
                    format!("{platform} {}", pick.firmware)
                } else {
                    format!("{platform} {}", words::for_reading(&pick.firmware))
                };
                if let Some(c) = &pick.compare {
                    out.push_str(&format!(" · compared with {c}"));
                }
                // ATL-66.8: the library compared with another platform.
                if let Some(p) = &self.platform_compare {
                    out.push_str(&format!(" · {}", words::beside_platform(p)));
                }
                out
            }
            _ => String::new(),
        };
        if looked.is_empty() {
            scope
        } else {
            format!("{scope} · {looked}")
        }
    }

    /// What the context line opens (board `Firmware`): the firmware looked at and the one it is
    /// compared with, the viewer's; the platform and the SDK level are in Project. Closed by Esc or
    /// a press elsewhere.
    fn versions_popover(&mut self, ctx: &egui::Context, t: &Tokens, under: Rect) {
        if !self.versions_open {
            return;
        }
        let mut open_project = false;
        // ATL-55.11, board `Firmware`: the project's firmware, another for reading, or compared.
        let own = match self.versions() {
            Some(Ok((v, _))) => views::firmware::own(self.atlas.as_ref(), &v),
            _ => None,
        };
        // ATL-66.5: the platforms the project holds, each with its firmware, and the one the
        // session is on.
        let held: Option<(Vec<String>, Vec<String>, usize)> =
            match self.atlas.project(self.atlas.revision()) {
                Ok(p) if p.platforms.len() > 1 => {
                    let ids: Vec<String> = p.platforms.iter().map(|h| h.platform.clone()).collect();
                    let labels = p
                        .platforms
                        .iter()
                        .map(|h| words::held_platform(&h.platform, h.firmware.as_deref()))
                        .collect();
                    let on = ids.iter().position(|i| *i == p.platform).unwrap_or(0);
                    Some((ids, labels, on))
                }
                _ => None,
            };
        let mut platform_picked: Option<String> = None;
        let r = egui::Area::new(egui::Id::new("versions-popover"))
            .order(egui::Order::Foreground)
            .fixed_pos(under.left_bottom() + egui::vec2(0.0, 6.0))
            .show(ctx, |ui| {
                ui.set_width(overlays::PICK_WIDTH);
                if let Some((ids, labels, on)) = &held {
                    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
                    // ATL-66.8: what to compare the library with, nothing or another platform.
                    let compared = self
                        .platform_compare
                        .as_ref()
                        .and_then(|c| ids.iter().position(|i| i == c));
                    match blocks::PlatformPick::new(&labels, *on, words::PLATFORM)
                        .compare(words::COMPARE_WITH, words::SIDE_BY_SIDE, compared)
                        .show(ui)
                    {
                        Some(blocks::PlatformPicked::Platform(k)) => {
                            platform_picked = ids.get(k).cloned();
                        }
                        Some(blocks::PlatformPicked::Compare(k)) => {
                            self.platform_compare = k.and_then(|k| ids.get(k).cloned());
                            self.platforms_view = views::platforms::PlatformsView::default();
                        }
                        None => {}
                    }
                    ui.add_space(t.space.small);
                }
                let (versions, pick) = match self.versions() {
                    Some(Ok(v)) => v,
                    Some(Err(r)) => {
                        views::unread(ui, &r);
                        return;
                    }
                    None => return,
                };
                let ids: Vec<&str> = versions.firmwares.iter().map(|c| c.id.as_str()).collect();
                let at = |id: &str| ids.iter().position(|f| *f == id);
                let own_at = own.as_deref().and_then(at).unwrap_or(0);
                let looked = at(&pick.firmware).unwrap_or(own_at);
                let compare = pick.compare.as_deref().and_then(at);
                let words = [
                    words::FIRMWARE,
                    words::COMPARE_WITH,
                    words::OWN_FIRMWARE,
                    words::OTHER_FIRMWARE,
                    words::MARKS_DIFFERS,
                    words::PLATFORM_IN_PROJECT,
                ];
                match blocks::FirmwarePick::new(&ids, own_at, looked, compare, words).show(ui) {
                    Some(blocks::PickAction::Firmware(i)) => {
                        pick.firmware = ids[i].to_string();
                        // Another firmware read compares nothing: it is looked at itself.
                        pick.compare = None;
                    }
                    Some(blocks::PickAction::Compare(i)) => {
                        pick.compare = i.map(|i| ids[i].to_string());
                    }
                    Some(blocks::PickAction::Project) => open_project = true,
                    None => {}
                }
                if pick.compare.as_deref() == Some(pick.firmware.as_str()) {
                    pick.compare = None;
                }
            });
        let escape = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let elsewhere = r.response.clicked_elsewhere()
            && !ctx
                .pointer_interact_pos()
                .is_some_and(|p| under.contains(p));
        if open_project {
            self.show_tab(Tab::Project);
        }
        let switched = platform_picked.is_some();
        if let Some(p) = platform_picked {
            self.select_platform(&p);
        }
        if escape || elsewhere || open_project || switched {
            self.versions_open = false;
        }
    }

    /// What the shell shows next frame, read after the views asked theirs: whether the queue is
    /// open, the rail's words, the context line, the unsaved edits. A change repaints.
    fn read_shell(&mut self, ctx: &egui::Context) {
        let (subject, ready) = self.subject();
        let open = self.queue.open;
        self.queue.settle(self.workspace, subject, ready);
        let read = ShellRead {
            rail: self.rail_text(),
            context: self.context_line(),
            unsaved: self
                .atlas
                .unsaved(self.atlas.revision())
                .map(|u| u.edits())
                .unwrap_or(self.shell_read.unsaved),
        };
        if read != self.shell_read || open != self.queue.open {
            self.shell_read = read;
            ctx.request_repaint();
        }
    }

    /// The item the workspace works on, by a key of its own, and whether it is ready (`None` while
    /// that is not answered yet): what folds the queue and opens it again (ATL-55.5). Structures,
    /// Constants and Module state choose their first item themselves and have no queue of their own
    /// yet (stage 7): their list is the queue, open until the person folds it.
    fn subject(&self) -> (Option<String>, Option<bool>) {
        let rev = self.atlas.revision();
        match self.workspace {
            Workspace::Functions => match &self.sel.function {
                None => (None, Some(false)),
                Some(f) => (
                    Some(crate::function_key::of(f, "/")),
                    self.atlas.steps(rev, f).ok().map(|s| s.group == "ready"),
                ),
            },
            // ATL-55.9: an API structure, ready once judged so.
            Workspace::Structures => match (&self.sel.layout, self.library()) {
                (Some(k), Some(lib)) => (
                    Some(k.clone()),
                    self.atlas
                        .layouts(rev, &lib)
                        .ok()
                        .map(|l| l.rows.iter().any(|r| r.key == *k && r.group == "ready")),
                ),
                _ => (None, Some(false)),
            },
            // ATL-55.9: Constants' argument, ready once nothing is left of it.
            Workspace::Constants => (
                self.constants.subject(),
                self.constants.ready(self.atlas.as_ref(), &self.own),
            ),
            // ATL-55.9: Module state's item, which has no ready.
            Workspace::ModuleState => (self.module_state.item().map(|i| i.key()), None),
            _ => (None, Some(false)),
        }
    }

    /// What the queue's rail says while it is folded: the scope listed and how many are the
    /// person's move (board `Main`), or the workspace's name.
    fn rail_text(&self) -> String {
        // ATL-55.9: Structures' rail counts the person's move among the library's structures.
        if self.workspace == Workspace::Structures {
            let Some(library) = self.library() else {
                return self.workspace.title().to_string();
            };
            let moves = self
                .atlas
                .layouts(self.atlas.revision(), &library)
                .ok()
                .map(|l| {
                    l.rows
                        .iter()
                        .filter(|r| r.group == "exhausted" && !r.contradiction)
                        .count()
                });
            return match moves {
                Some(n) => format!("{library} · {n} {}", words::group("exhausted")),
                None => library,
            };
        }
        if self.workspace == Workspace::Constants {
            let Some(library) = self.library() else {
                return self.workspace.title().to_string();
            };
            let moves = self
                .atlas
                .constants(self.atlas.revision(), &library)
                .ok()
                .map(|l| {
                    l.arguments
                        .iter()
                        .filter(|r| !views::constants::row_ready(r, &self.own.skipped))
                        .count()
                });
            return match moves {
                Some(n) => format!("{library} · {n} {}", words::group("exhausted")),
                None => library,
            };
        }
        if self.workspace == Workspace::ModuleState {
            return match self.library() {
                Some(l) => format!("{l} · module state"),
                None => self.workspace.title().to_string(),
            };
        }
        if self.workspace != Workspace::Functions {
            return self.workspace.title().to_string();
        }
        let Some(library) = self.library() else {
            return self.workspace.title().to_string();
        };
        let scope = match &self.functions.set {
            Some(s) => format!("set {s}"),
            None => library.clone(),
        };
        // The scope's own list, searched for nothing: the rail counts the person's move in it.
        let query = atlas_api::ListQuery {
            search: String::new(),
            ..self.functions.query(&library)
        };
        let moves = self
            .atlas
            .function_list(self.atlas.revision(), &query)
            .ok()
            .map(|l| {
                l.groups
                    .iter()
                    .filter(|g| g.group == "exhausted")
                    .map(|g| g.rows.len())
                    .sum::<usize>()
            });
        match moves {
            Some(n) => format!("{scope} · {n} {}", words::group("exhausted")),
            None => scope,
        }
    }

    /// Where `tab` was drawn last frame, if it was.
    pub fn tab_rect(&self, tab: Tab) -> Option<egui::Rect> {
        self.drawn_at
            .iter()
            .find(|(t, _)| *t == tab)
            .map(|(_, r)| *r)
    }

    /// Where a panel that edits (Rename or retype, Name it, Split…) was drawn last frame, if one
    /// was: the floating panel's body (owner, 2026-10-15).
    pub fn panel_rect(&self) -> Option<egui::Rect> {
        self.panel_at
    }

    /// Show `tab`: its workspace, and its column (ATL-55.5). The function list opens the queue;
    /// the evidence, or FreeBSD's page, folds it, since the two never show together.
    /// The step the card shows, as the material's choice keys it (ATL-55.8).
    fn step_key(&self) -> Option<String> {
        step_key_of(&self.sel)
    }

    /// The material of the step shown: the manual page for a documentation step, the code for the
    /// others, unless the person chose for this step (docs/ui/redesign.md 4, ATL-55.8).
    fn settle_material(&mut self) {
        let key = self.step_key();
        let kind = self
            .sel
            .shown_kind
            .as_ref()
            .filter(|k| self.sel.function.as_ref() == Some(&k.function))
            .map(|k| k.kind.clone());
        self.material = self.material_choice.of(key, kind.as_deref());
    }

    pub fn show_tab(&mut self, tab: Tab) {
        self.workspace = Workspace::of(tab);
        match tab {
            Tab::Functions => self.queue.turn(true),
            Tab::Code => {
                self.material = Material::Code;
                let key = self.step_key();
                self.material_choice.choose(key, Material::Code);
            }
            Tab::Manual => {
                self.material = Material::Manual;
                let key = self.step_key();
                self.material_choice.choose(key, Material::Manual);
            }
            Tab::Sites => {
                self.material = Material::Sites;
                let key = self.step_key();
                self.material_choice.choose(key, Material::Sites);
            }
            Tab::Evidence | Tab::Freebsd => {
                self.aside = if tab == Tab::Evidence {
                    Aside::Evidence
                } else {
                    Aside::Freebsd
                };
                self.queue.turn(false);
            }
            _ => {}
        }
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        if self.review.revalidate(self.workspace == Workspace::Review) {
            if let Some(views) = &self.views {
                views.refresh_pull_requests();
            }
        }
        if !self.installed {
            theme::install(ui.ctx(), &self.theme);
            self.installed = true;
        }
        let t = self.theme.clone();
        let ctx = ui.ctx().clone();
        if let Some(v) = &self.views {
            v.frame();
        }
        if !self.drawn {
            self.drawn = true;
            if std::env::var_os(cache::LOG_VAR).is_some() {
                eprintln!("frame: the first drawn at {}", cache::epoch_ms());
            }
        }
        if self.pick_first && self.sel.function.is_none() {
            if let Some((f, _)) = self.atlas.functions().into_iter().next() {
                self.sel.function = Some(f.clone());
                self.pick_first = false;
                self.opened_at = Some(f);
            }
        }
        self.reopen();
        self.open_library();
        // ATL-20: the window's close button (and anything else that closes it) asks first, until
        // the question is settled.
        if ctx.input(|i| i.viewport().close_requested()) && !self.quit.closing {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.quit.ask(quit::Leave::Quit);
        }
        let mut run = self.pressed(&ctx);
        // ATL-55.11: no menu bar, no notes bar and no status bar. Every command is in the
        // palette (Save in the top bar too); what a command said is a neutral strip where the
        // confirmation is; what opening the project noticed is a strip that leads to Project.
        self.say_status();
        // ATL-55.10: a job's progress is read every frame and shown in its row; no window.
        self.jobs.poll(&ctx, self.atlas.as_mut());
        // ATL-51: `orbatlas --review <pr>` starts its review once the window is up.
        if let Some(pr) = self.review_given.take() {
            let job = atlas_api::Job::Review { pr };
            self.jobs.start(self.atlas.as_mut(), job, &mut self.status);
        }
        // ATL-55.5: the shell, its top bar and the workspace's fixed columns. What the bar says
        // and whether the queue is open are read after the views (`read_shell`), so the views ask
        // first, the edited view's queries before every other (ATL-38).
        let ws = self.workspace;
        // ATL-55.11, board `Firmware`: another firmware read takes Functions' columns; one
        // compared marks the queue, the code and the result.
        let looking = if ws == Workspace::Functions {
            self.looking()
        } else {
            views::firmware::Looking::Own
        };
        let reading = matches!(looking, views::firmware::Looking::Reading { .. });
        // ATL-66.8: a library compared with another platform takes Functions' columns as
        // another firmware read does.
        let comparing: Option<(String, String)> = (ws == Workspace::Functions && !reading)
            .then(|| self.platform_compare.clone())
            .flatten()
            .map(|o| (o, self.library().unwrap_or_default()));
        if (reading || comparing.is_some()) && self.queue.open {
            self.queue.turn(false);
        }
        match &looking {
            views::firmware::Looking::Comparing { other, .. } => {
                self.function.compared = self
                    .sel
                    .function
                    .as_ref()
                    .and_then(|f| views::firmware::result_words(self.atlas.as_ref(), f, other));
                self.functions.marks = self
                    .library()
                    .map(|l| views::firmware::marks(self.atlas.as_ref(), &l, other))
                    .unwrap_or_default();
            }
            _ => {
                self.function.compared = None;
                self.functions.marks.clear();
            }
        }
        let mut firmware_ask = None;
        let mut platforms_ask = None;
        self.settle_material();
        self.function.manual_shown = self.material == Material::Manual;
        // ATL-55.8: the C and the assembly side by side take the evidence's width too.
        // A panel that edits floats over every view (owner, 2026-10-15): Both widens under it, and
        // the queue stays as it is.
        let wide = ws == Workspace::Functions && self.material == Material::Code && self.code.both;
        let ShellRead {
            rail,
            context,
            unsaved,
        } = self.shell_read.clone();
        let palette = self.keys.words(&ctx, "view.palette");
        let queue = ws.queue().map(|(title, name)| blocks::QueueColumn {
            title,
            name,
            rail: &rail,
            open: self.queue.open,
            fixed: ws.fixed_queue(),
        });
        let tokens = theme::Tokens::of(&ctx);
        // ATL-55.10, board Review: a review reads and runs nothing.
        // ATL-72: the working tree's review commits when asked to, and sends nothing.
        let mine = ws == Workspace::Review
            && matches!(self.atlas.review(self.atlas.revision()), Ok(r) if r.mine.is_some());
        let badge = match ws {
            Workspace::ModuleState => Some(views::module_state::BADGE),
            Workspace::Review if mine => Some(words::MINE_BADGE),
            Workspace::Review => Some(words::READ_ONLY_REVIEW),
            _ => None,
        };
        let shell = blocks::Shell::new(&Workspace::TITLES, ws.index())
            .apart(Workspace::APART)
            .context(&context)
            .unsaved(unsaved)
            .palette(palette.as_deref())
            .queue(queue)
            .result(ws.result())
            .result_width(ws.result_width(&tokens))
            .save(ws != Workspace::Review)
            // ATL-55.9, board ModuleState: what its names are, beside what is looked at.
            .badge(badge)
            .evidence(ws.evidence() && !reading && comparing.is_none())
            .wide(wide)
            .show(ui);
        let cols = shell.columns;
        // Project's platform and SDK: asked only where Project is drawn.
        let looked = (ws == Workspace::Project)
            .then(|| self.library())
            .flatten()
            .and_then(|l| self.atlas.versions(self.atlas.revision(), &l).ok());
        let mut action = None;
        let preview = self.previewer.is_some();
        // A dialog asking over the screen has its keys (Enter is its answer).
        let keys_free = !(self.palette.open || self.quit.open() || self.code.customize_open());
        let mut drawn = Vec::new();
        self.panel_at = None;
        // ATL-55.11: what opening the project noticed, where no edit is said: a strip that leads
        // to Project, whose cards say it with what sets it right (board `Project`).
        let note = (ws != Workspace::Project && !self.notes_hidden)
            .then(|| self.notes.first())
            .flatten()
            .map(|n| Confirmed {
                tab: self.strip_tab(),
                text: format!("{} {}", words::NOTICED, words::plain(n)),
                undo: false,
                neutral: true,
                lead: Some(words::OPEN_PROJECT),
            });
        let mut viewer = Viewer {
            atlas: self.atlas.as_mut(),
            theme: &t,
            sel: &mut self.sel,
            code: &mut self.code,
            functions: &mut self.functions,
            function: &mut self.function,
            structures: &mut self.structures,
            module_state: &mut self.module_state,
            constants: &mut self.constants,
            values: &mut self.values,
            freebsd: &mut self.freebsd,
            sites: &mut self.sites,
            project: &mut self.project,
            own: &mut self.own,
            header: &mut self.header,
            review: &mut self.review,
            jobs: &mut self.jobs,
            preview,
            keys_free,
            confirmation: self.confirmation.as_ref().or(note.as_ref()),
            refused: self.refused.as_ref(),
            undo_asked: &mut self.undo_asked,
            lead_asked: &mut self.lead_asked,
            recent: &self.recent,
            action: &mut action,
            status: &mut self.status,
            keys: &self.keys,
            views: self.views.as_ref(),
            cols,
            material: &mut self.material,
            material_choice: &mut self.material_choice,
            aside: &mut self.aside,
            looked: looked.as_ref(),
            version: &mut self.version,
            panel_at: &mut self.panel_at,
            firmware: &mut self.firmware_view,
            looking: &looking,
            firmware_ask: &mut firmware_ask,
            platforms: &mut self.platforms_view,
            comparing: comparing.as_ref().map(|(o, l)| (o.as_str(), l.as_str())),
            platforms_ask: &mut platforms_ask,
        };
        viewer.workspace(ui, ws, &mut drawn);
        self.drawn_at = drawn;
        if let Some(views::platforms::PlatformsAsk::Stop) = platforms_ask {
            self.platform_compare = None;
            ctx.request_repaint();
        }
        // ATL-55.11, board `Firmware`: back to the project's firmware, or no longer compared.
        if let Some(ask) = firmware_ask {
            let own = match &looking {
                views::firmware::Looking::Reading { own, .. }
                | views::firmware::Looking::Comparing { own, .. } => Some(own.clone()),
                views::firmware::Looking::Own => None,
            };
            if let Some(pick) = self.version.as_mut() {
                match ask {
                    views::firmware::FirmwareAsk::Back => {
                        if let Some(own) = own {
                            pick.firmware = own;
                        }
                    }
                    views::firmware::FirmwareAsk::Stop => pick.compare = None,
                }
            }
            ctx.request_repaint();
        }
        match shell.action {
            Some(blocks::ShellAction::Workspace(i)) => {
                self.workspace = Workspace::ALL[i];
                ctx.request_repaint();
            }
            Some(blocks::ShellAction::Save) => run.push("file.save"),
            Some(blocks::ShellAction::ToggleQueue) => run.push("view.queue"),
            Some(blocks::ShellAction::Context) => self.versions_open = !self.versions_open,
            Some(blocks::ShellAction::Palette) => run.push("view.palette"),
            Some(blocks::ShellAction::Unsaved) => run.push("view.unsaved"),
            None => {}
        }
        if ws != self.workspace {
            self.versions_open = false;
        }
        self.read_notes(&ctx);
        match action {
            Some(ProjectAction::Open(root)) => {
                self.quit.ask(quit::Leave::Open { root, create: None })
            }
            Some(ProjectAction::Create(new)) => self.quit.ask(quit::Leave::Open {
                root: new.root.clone(),
                create: Some(new),
            }),
            Some(ProjectAction::Library(library)) => {
                self.opening = Some(library);
                // ATL-55.5: Functions is shown once it opened; a refusal stays beside the Open.
                self.show_opened = true;
            }
            Some(ProjectAction::Set(set)) => {
                self.functions.set = Some(set);
                self.show_tab(Tab::Functions);
            }
            // ATL-55.10: where the viewer left off, the function's steps.
            Some(ProjectAction::Continue) => self.show_tab(Tab::Steps),
            Some(ProjectAction::Header) => self.show_tab(Tab::Header),
            Some(ProjectAction::Review) => {
                self.review.asking = true;
                self.jobs.ask(Form::review());
                self.show_tab(Tab::Review);
            }
            Some(ProjectAction::ReviewMine) => run.push("file.review-mine"),
            Some(ProjectAction::Preview) => run.push("view.preview"),
            Some(ProjectAction::Platform(p)) => self.select_platform(&p),
            Some(ProjectAction::Join { platform, firmware }) => self.join(&platform, &firmware),
            None => {}
        }
        if std::mem::take(&mut self.functions.to_project) {
            self.show_tab(Tab::Project);
        }
        if let Some(library) = self.functions.open.take() {
            self.opening = Some(library);
            // ATL-55.5: the queue's own scope changed, not the item worked on: it stays open.
            self.reopen_queue = self.queue.open;
        }
        // ATL-74: a row of a set's queue in another library: that library opened at it, the
        // queue folded for it as for any row.
        if let Some(f) = self.functions.open_at.take() {
            self.open_at(f);
        }
        // ATL-42: Edit structure on a type card, or Name it: the Structures view, at it; a
        // structure of the image alone is Module state's (ATL-55.9).
        if std::mem::take(&mut self.sel.show_structures) {
            self.show_tab(match self.sel.structures {
                StructureKind::Api => Tab::Structures,
                StructureKind::Image => Tab::ModuleState,
            });
        }
        // ATL-55.9: an access of a structure opened: the code that makes it.
        if std::mem::take(&mut self.sel.show_code) {
            self.show_tab(Tab::Code);
            self.workspace = Workspace::Functions;
        }
        // ATL-55.4: an argument's Go to its step, the step shown.
        if std::mem::take(&mut self.sel.show_steps) {
            self.show_tab(Tab::Steps);
        }
        // ATL-55.12: an evidence entry's page, FreeBSD's, in the evidence's place.
        if let Some(page) = self.sel.page.take() {
            self.freebsd.asked(page, self.sel.function.clone());
            self.show_tab(Tab::Freebsd);
            self.aside = Aside::Page;
        }
        // Asked now, so an answer kept shows this frame; one still loading repaints the window
        // when it arrives.
        self.reopen();
        self.open_library();
        if let Some(set) = self.values.open.take() {
            self.constants.open_family(&set);
            self.show_tab(Tab::Constants);
        }
        // ATL-55.9: an argument's A family of names for it…: Constants, its panel open.
        if let Some(argument) = self.values.family_for.take() {
            self.constants.name_values(argument, false, None);
            self.show_tab(Tab::Constants);
        }
        // ATL-55.7: a number's Open this argument in Constants.
        if let Some(argument) = self.code.open_constant.take() {
            self.sel.set = None;
            self.constants.open_argument(argument);
            self.show_tab(Tab::Constants);
        }
        // ATL-55.9: a number's Give this value a name of your own…: at its step where a family
        // names the argument already, else the panel for it, the value its first row.
        if let Some((argument, value, bound)) = self.code.name_value.take() {
            self.sel.set = None;
            if bound {
                self.constants
                    .name_value(argument, value, self.atlas.as_ref(), &self.own);
            } else {
                self.constants.name_values(argument, true, Some(value));
            }
            self.show_tab(Tab::Constants);
        }
        // ATL-55.9: a global's Open it in Module state, Show every function that touches it.
        if let Some(item) = self.code.open_state.take() {
            self.module_state.open(item);
            self.show_tab(Tab::ModuleState);
        }
        self.versions_popover(&ctx, &t, cols.context);
        self.read_shell(&ctx);
        // ATL-55.11: what is drawn over the columns: the palette, the shortcut sheet, the unsaved
        // edits' list and a save refused.
        run.extend(self.palette_ui(&ctx));
        self.sheet_ui(&ctx);
        run.extend(self.unsaved_ui(&ctx, cols));
        if std::mem::take(&mut self.undo_asked) {
            run.push("edit.undo");
        }
        if std::mem::take(&mut self.lead_asked) {
            self.show_tab(Tab::Project);
        }
        // ATL-55.11, board `States`: a function that cannot be shown, its library measured again.
        if std::mem::take(&mut self.function.measure_asked) {
            run.push("library.measure");
        }
        for id in run {
            self.run(id, &ctx);
        }
        // ATL-51: a review finished is shown.
        if std::mem::take(&mut self.jobs.reviewed) {
            // Progress belongs to the job row. Neither an earlier cancellation nor the
            // start message describes the completed review now being opened.
            self.status = None;
            self.say_status();
            if self.refused.as_ref().is_some_and(|r| r.tab == Tab::Review) {
                self.refused = None;
            }
            if self
                .confirmation
                .as_ref()
                .is_some_and(|c| c.tab == Tab::Review && !c.undo)
            {
                self.confirmation = None;
            }
            self.show_tab(Tab::Review);
            ctx.request_repaint();
        }
        self.read_edits();
        if let Some(v) = &self.views {
            v.drawn();
        }
        // Board `Saving`: what each edit did and where, the last first, for "show them".
        let edits: Vec<String> = if self.quit.open() {
            self.edits_said()
                .into_iter()
                .map(|(w, under)| match under.split(" · ").next() {
                    Some(l) if under.contains(" · ") => format!("{w} · {l}"),
                    _ => w,
                })
                .collect()
        } else {
            Vec::new()
        };
        match self
            .quit
            .ui(&ctx, &t, self.atlas.as_mut(), &mut self.status, &edits)
        {
            Some(quit::Leave::Quit) => {
                self.quit.closing = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Some(quit::Leave::Open { root, create }) => self.open_project(&root, create.as_ref()),
            None => {}
        }
    }
}

impl AtlasUi {
    /// The library asked to open made current (ATL-14): its first function selected, once its
    /// list has answered, or the function of a set's queue it was opened from (ATL-74). Opening one is no edit and bumps no revision: every query names the
    /// library it is about, so the cache keeps each library's answers apart and none is stale.
    fn open_library(&mut self) {
        let Some(library) = self.opening.clone() else {
            return;
        };
        let at = self.opening_at.clone().filter(|f| f.library == library);
        let first = match at {
            Some(f) => Ok(f),
            None => views::functions::first_of(self.atlas.as_ref(), &library),
        };
        match first {
            Err(Refusal::Loading) => {
                self.status = Some(format!("opening {library}…"));
            }
            Ok(f) => {
                self.opening = None;
                self.opening_at = None;
                self.functions.refused = None;
                self.project.library_refused = None;
                self.sel = Selection {
                    function: Some(f),
                    ..Selection::default()
                };
                if std::mem::take(&mut self.reopen_queue) {
                    self.queue.turn(true);
                }
                if std::mem::take(&mut self.show_opened) {
                    self.show_tab(Tab::Steps);
                }
                self.status = Some(format!("{library} opened"));
            }
            Err(r) => {
                self.opening = None;
                self.opening_at = None;
                self.reopen_queue = false;
                self.show_opened = false;
                // ATL-55.3: beside the library picker and the project's Open, which asked it.
                let why = format!("{library} did not open: {}", words::refusal(&r));
                self.functions.refused = Some(why.clone());
                self.project.library_refused = Some((library, why));
            }
        }
    }

    /// The opening notes as the project answers them, asked after the views so that the summary
    /// the project reads is asked after what they show; a change is drawn on the next frame.
    fn read_notes(&mut self, ctx: &egui::Context) {
        let (notes, actions) = match self.atlas.project(self.atlas.revision()) {
            Ok(p) => (p.notes, p.actions),
            Err(_) => return,
        };
        if notes != self.notes || actions != self.note_actions {
            self.notes = notes;
            self.note_actions = actions;
            ctx.request_repaint();
        }
    }
}

/// Whether text of labels (a page's) is selected.
fn text_selected(ctx: &egui::Context) -> bool {
    ctx.plugin::<egui::text_selection::LabelSelectionState>()
        .lock()
        .has_selection()
}

impl AtlasUi {
    /// The project at `root` opened, or a new one made there: the views start again over it, the
    /// keys and the recent projects are kept, Project is shown. A refusal is shown in the launcher.
    pub fn open_project(&mut self, root: &str, create: Option<&atlas_api::NewProject>) {
        let Some(projects) = self.projects.as_mut() else {
            // ATL-55.3: in the launcher, beside what asked it.
            self.project.refused(Refusal::Refused {
                field: None,
                why: "this window has one project: it opens no other".into(),
            });
            self.show_tab(Tab::Project);
            return;
        };
        let answer = match create {
            Some(new) => projects.create(new),
            None => projects.open(root),
        };
        let atlas = match answer {
            Ok(a) => a,
            Err(r) => {
                self.project.refused(r);
                self.show_tab(Tab::Project);
                return;
            }
        };
        // ATL-64: remembered as the project answers it (its directory, platform and firmware), so a
        // directory typed relative opens again from anywhere.
        let opened = match atlas.project(atlas.revision()) {
            Ok(p) => Recent {
                root: p.root,
                platform: p.platform,
                firmware: p.firmware,
            },
            Err(_) => Recent::at(root),
        };
        self.remember();
        let mut next = AtlasUi::asking(atlas, self.asking.clone());
        next.places = std::mem::take(&mut self.places);
        next.chosen = std::mem::take(&mut self.chosen);
        next.keys = self.keys.clone();
        next.theme = self.theme.clone();
        next.installed = self.installed;
        next.projects = self.projects.take();
        next.previewer = self.previewer.take();
        next.recent = std::mem::take(&mut self.recent);
        next.recent
            .retain(|r| r.root != opened.root && r.root != root);
        next.recent.insert(0, opened);
        next.recent.truncate(RECENT);
        next.status = Some(format!(
            "{} {root}",
            if create.is_some() {
                "made the project"
            } else {
                "opened"
            }
        ));
        *self = next;
        self.show_tab(Tab::Project);
    }

    /// ATL-66.5 (decision-20): the session put on `platform`, a platform the project holds, so
    /// every view asks again and answers for it; what was selected on the other platform is let
    /// go, and the platform kept as the viewer's choice for the project. A refusal (an edit not
    /// saved, a platform the project does not hold) is said where the confirmation is.
    pub fn select_platform(&mut self, platform: &str) {
        let against = self.atlas.revision();
        let asked = atlas_api::Select {
            against,
            selection: atlas_api::Selection {
                platform: platform.to_string(),
            },
        };
        match self.atlas.select(asked) {
            Ok(_) => {
                self.version = None;
                self.sel = Selection::default();
                self.opened_at = None;
                self.pick_first = true;
                self.functions.on = None;
                self.refused = None;
                // ATL-66.8: a comparison is of the platform the session was on.
                self.platform_compare = None;
                self.platforms_view = views::platforms::PlatformsView::default();
                self.status = Some(words::on_platform(platform));
                if let Some(root) = &self.root {
                    self.chosen.put(root, platform);
                }
            }
            Err(r) => {
                let tab = self.strip_tab();
                self.refused = Some(Confirmed {
                    tab,
                    text: format!("{} {}", words::refusal(&r), words::NOTHING_CHANGED),
                    undo: false,
                    neutral: false,
                    lead: None,
                });
            }
        }
    }

    /// ATL-66.5: `platform` joins the project at `firmware`, which its names are for there from
    /// then on (docs/ui/redesign.md 11.7); said, or refused, where the confirmation is.
    pub fn join(&mut self, platform: &str, firmware: &str) {
        let against = self.atlas.revision();
        let change = atlas_api::ProjectChange::Firmware {
            platform: platform.to_string(),
            firmware: firmware.to_string(),
        };
        match self
            .atlas
            .configure(atlas_api::Configure { against, change })
        {
            Ok(_) => {
                self.refused = None;
                self.status = Some(words::joined(platform, firmware));
            }
            Err(r) => {
                let tab = self.strip_tab();
                self.refused = Some(Confirmed {
                    tab,
                    text: format!("{} {}", words::refusal(&r), words::NOTHING_CHANGED),
                    undo: false,
                    neutral: false,
                    lead: None,
                });
            }
        }
    }

    /// The recent projects as saved: RON, as eframe keeps its own state.
    pub fn recent_text(&self) -> String {
        ron::to_string(&self.recent).unwrap_or_default()
    }

    /// Saved recent projects restored, a list of directories alone (as saved before ATL-64)
    /// among them; a text that does not read leaves them as they are.
    pub fn restore_recent(&mut self, saved: &str) -> Result<(), String> {
        let mut recent: Vec<Recent> = match ron::from_str(saved) {
            Ok(r) => r,
            Err(e) => ron::from_str::<Vec<String>>(saved)
                .map(|roots| roots.iter().map(|r| Recent::at(r)).collect())
                .map_err(|_| e.to_string())?,
        };
        recent.truncate(RECENT);
        self.recent = recent;
        Ok(())
    }
}

/// The step the card shows of `sel`'s function, as the material's choice keys it (ATL-55.8).
fn step_key_of(sel: &Selection) -> Option<String> {
    sel.shown_step
        .as_ref()
        .filter(|(f, _)| sel.function.as_ref() == Some(f))
        .map(|(f, i)| format!("{}:{i}", crate::function_key::of(f, ":")))
}

/// One choice of the material's head: its words, whether it is shown, and what it picks.
type MaterialPick<'a> = (&'a str, bool, (Material, Option<(atlas_api::View, bool)>));

/// The material head's choices (board `Assembly`): the C, the assembly, both side by side, the
/// manual page.
pub const MATERIAL_BOTH: &str = "Both";

struct Viewer<'a> {
    atlas: &'a mut dyn Atlas,
    theme: &'a Tokens,
    sel: &'a mut Selection,
    code: &'a mut CodeView,
    functions: &'a mut FunctionsView,
    function: &'a mut FunctionView,
    structures: &'a mut StructuresView,
    module_state: &'a mut views::module_state::ModuleStateView,
    constants: &'a mut ConstantsView,
    values: &'a mut ValuesRows,
    freebsd: &'a mut ManualView,
    sites: &'a mut views::sites::SitesView,
    project: &'a mut ProjectView,
    own: &'a mut views::own::Own,
    header: &'a mut views::header::HeaderView,
    review: &'a mut views::review::ReviewView,
    jobs: &'a mut JobsView,
    /// Whether Preview in browser can open (ATL-17), in Project.
    preview: bool,
    /// Whether the keys are the screen's: no dialog asks over it.
    keys_free: bool,
    confirmation: Option<&'a Confirmed>,
    refused: Option<&'a Confirmed>,
    undo_asked: &'a mut bool,
    lead_asked: &'a mut bool,
    recent: &'a [Recent],
    action: &'a mut Option<ProjectAction>,
    status: &'a mut Option<String>,
    keys: &'a KeyMap,
    views: Option<&'a cache::Views>,
    /// Where the shell laid the workspace's columns out this frame.
    cols: blocks::Columns,
    material: &'a mut Material,
    material_choice: &'a mut MaterialChoice,
    aside: &'a mut Aside,
    /// The versions of the library looked at, and the viewer's pick: Project's platform and SDK.
    looked: Option<&'a Versions>,
    version: &'a mut Option<VersionPick>,
    panel_at: &'a mut Option<Rect>,
    firmware: &'a mut views::firmware::FirmwareView,
    looking: &'a views::firmware::Looking,
    firmware_ask: &'a mut Option<views::firmware::FirmwareAsk>,
    /// ATL-66.8: the library compared with another platform, the viewer's own.
    platforms: &'a mut views::platforms::PlatformsView,
    comparing: Option<(&'a str, &'a str)>,
    platforms_ask: &'a mut Option<views::platforms::PlatformsAsk>,
}

/// What a view shown an answer from before the last edit says, while the new one is asked (ATL-38).
pub const UPDATING: &str = "updating…";

/// The heading of the context line's popover (board `Firmware`).
pub const VERSIONS_TITLE: &str = "What you are looking at";

/// FreeBSD's page in the evidence column: its way back to the step's evidence.
pub const BACK_TO_EVIDENCE: &str = "Back to the evidence";

impl Viewer<'_> {
    /// The workspace's views, each in its column (ATL-55.5, docs/ui/redesign.md 4's table).
    fn workspace(&mut self, ui: &mut Ui, ws: Workspace, drawn: &mut Vec<(Tab, Rect)>) {
        let cols = self.cols;
        match ws {
            // ATL-55.11, board `Firmware`: another firmware read, in Functions' columns.
            Workspace::Functions
                if matches!(self.looking, views::firmware::Looking::Reading { .. }) =>
            {
                let views::firmware::Looking::Reading { own, other } = self.looking else {
                    return;
                };
                let library = self
                    .sel
                    .function
                    .as_ref()
                    .map(|f| f.library.clone())
                    .unwrap_or_default();
                *self.firmware_ask = self.firmware.reading(
                    ui,
                    self.atlas,
                    &library,
                    own,
                    other,
                    cols.material,
                    cols.result,
                    self.sel.function.as_ref(),
                );
            }
            // ATL-66.8: the library compared with another platform, in Functions' columns.
            Workspace::Functions if self.comparing.is_some() => {
                let (other, library) = self.comparing.unwrap_or_default();
                *self.platforms_ask = self.platforms.show(
                    ui,
                    self.atlas,
                    library,
                    other,
                    cols.material,
                    cols.result,
                    self.sel.function.as_ref(),
                );
            }
            Workspace::Functions => {
                if let Some(q) = cols.queue {
                    self.pane(ui, Tab::Functions, q, drawn);
                }
                self.material(ui, cols.material, drawn);
                if let Some(r) = cols.result {
                    self.pane(ui, Tab::Steps, r, drawn);
                }
                if let Some(e) = cols.evidence {
                    self.evidence(ui, e, drawn);
                }
                self.floating(ui);
            }
            Workspace::Structures => self.spanning(ui, Tab::Structures, drawn),
            Workspace::Constants => self.spanning(ui, Tab::Constants, drawn),
            Workspace::ModuleState => self.spanning(ui, Tab::ModuleState, drawn),
            // ATL-55.10: each draws its own columns, as Structures does.
            Workspace::Project => self.spanning(ui, Tab::Project, drawn),
            Workspace::Header => self.spanning(ui, Tab::Header, drawn),
            Workspace::Review => self.spanning(ui, Tab::Review, drawn),
        }
    }

    /// Functions' material (board `Main`): the C, the assembly or the manual page, chosen in its
    /// head.
    fn material(&mut self, ui: &mut Ui, rect: Rect, drawn: &mut Vec<(Tab, Rect)>) {
        let t = self.theme;
        // ATL-55.8: the manual page says whose it is, as it will be generated (board `Main`).
        // As the steps last named it: asked here, the steps' own query would wait behind the
        // others (ATL-38's order is by the view that asks).
        let what_manual = self
            .function
            .named
            .as_ref()
            .filter(|(f, _)| self.sel.function.as_ref() == Some(f))
            .map(|(_, n)| n.clone())
            .map(|n| format!("{n}(3), {MATERIAL_MANUAL_WHAT}"))
            .unwrap_or_else(|| MATERIAL_MANUAL_WHAT.to_string());
        let head = blocks::shell::column(ui, rect, |ui| {
            let tk = theme::Tokens::of(ui.ctx());
            let mut picked: Option<(Material, Option<(atlas_api::View, bool)>)> = None;
            let (title, what) = match self.material {
                Material::Code => (MATERIAL_CODE, MATERIAL_CODE_WHAT.to_string()),
                Material::Manual => (MATERIAL_MANUAL, what_manual.clone()),
                Material::Sites => (words::SITES_TAB, words::SITES_WHAT.to_string()),
            };
            let code = *self.material == Material::Code;
            let manual = *self.material == Material::Manual;
            let sites = *self.material == Material::Sites;
            let both = self.code.both;
            let view = self.code.view;
            // The choices: the C, the assembly, both side by side, the manual page, the call
            // sites (ATL-84); in that order as read, laid out from the right where the layout runs
            // that way.
            let mut choices = |ui: &mut Ui| {
                ui.spacing_mut().item_spacing.x = tk.space.small;
                let all: [MaterialPick<'_>; 5] = [
                    (
                        MATERIAL_C,
                        code && !both && view == atlas_api::View::C,
                        (Material::Code, Some((atlas_api::View::C, false))),
                    ),
                    (
                        views::code::ASSEMBLY,
                        code && !both && view == atlas_api::View::Listing,
                        (Material::Code, Some((atlas_api::View::Listing, false))),
                    ),
                    (
                        MATERIAL_BOTH,
                        code && both,
                        (Material::Code, Some((atlas_api::View::C, true))),
                    ),
                    (MATERIAL_MANUAL, manual, (Material::Manual, None)),
                    (words::SITES_TAB, sites, (Material::Sites, None)),
                ];
                let order: Vec<usize> = if ui.layout().main_dir() == egui::Direction::RightToLeft {
                    (0..all.len()).rev().collect()
                } else {
                    (0..all.len()).collect()
                };
                for k in order {
                    let (label, on, pick) = all[k];
                    if blocks::shell::choice(ui, label, on).clicked() {
                        picked = Some(pick);
                    }
                }
            };
            let title_row = |ui: &mut Ui| {
                ui.spacing_mut().item_spacing.x = tk.space.gap;
                ui.label(
                    RichText::new(title)
                        .font(tk.bold_in(ui.ctx(), tk.text.body))
                        .color(tk.colour.bright),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(&what)
                            .font(tk.font(tk.text.body))
                            .color(tk.colour.muted),
                    )
                    .truncate(),
                );
            };
            // The code's head is one row, what it is giving way to the choices; the manual page's
            // says whose page it is in full, the choices on a row of their own under it (board
            // `Main`).
            let r = if *self.material != Material::Manual {
                ui.horizontal(|ui| {
                    let right = ui
                        .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            choices(ui);
                            ui.min_rect()
                        })
                        .inner;
                    let mut left = ui.max_rect();
                    left.max.x = (right.left() - tk.space.gap).max(left.min.x);
                    ui.scope_builder(
                        egui::UiBuilder::new()
                            .max_rect(left)
                            .layout(egui::Layout::left_to_right(egui::Align::Center)),
                        title_row,
                    );
                })
                .response
                .rect
            } else {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = tk.space.small;
                    ui.horizontal(title_row);
                    ui.horizontal(&mut choices);
                })
                .response
                .rect
            };
            if let Some((m, c)) = picked {
                *self.material = m;
                self.material_choice.choose(step_key_of(self.sel), m);
                if let Some((v, b)) = c {
                    self.code.view = v;
                    self.code.both = b;
                }
            }
            r
        });
        let mut rest = rect;
        rest.min.y = head.bottom() + t.space.card_gap.max(8.0);
        // ATL-55.11, board `Firmware`: another firmware compared: where the code differs, over it.
        if let (views::firmware::Looking::Comparing { own, other }, Material::Code, Some(f)) =
            (self.looking, *self.material, self.sel.function.clone())
        {
            let mut ask = None;
            let used = blocks::shell::column(ui, rest, |ui| {
                let top = ui.cursor().top();
                ask = self.firmware.code(ui, self.atlas, &f, own, other, true);
                ui.cursor().top() - top
            });
            if ask.is_some() {
                *self.firmware_ask = ask;
            }
            rest.min.y += used + 8.0;
        }
        let tab = match self.material {
            Material::Code => Tab::Code,
            Material::Manual => Tab::Manual,
            Material::Sites => Tab::Sites,
        };
        self.pane(ui, tab, rest, drawn);
    }

    /// The panel that edits, where one is open (owner, 2026-10-15): in the floating window over
    /// every view, so the code, the assembly, Both and Call sites stay usable under it. One at a
    /// time: the token menu's, else a type of its own, else the step card's source.
    fn floating(&mut self, ui: &mut Ui) {
        self.code
            .reader_windows(ui, self.atlas, self.sel, self.cols.panel);
        let t = self.theme;
        let at = self.cols.panel;
        if self.code.editing() {
            let out = blocks::FloatingPanel::new(words::FLOATING_EDIT, at).show(ui, |ui| {
                self.code.panel(ui, t, self.atlas, self.sel);
            });
            *self.panel_at = Some(out.rect);
            if out.closed {
                self.code.close_panels();
            }
            return;
        }
        // ATL-85: a type of its own made from the step, in the family panel Constants makes a
        // family in.
        if self.function.own_open(self.sel) {
            let out = blocks::FloatingPanel::new(words::FLOATING_FAMILY, at).show(ui, |ui| {
                self.function.own_panel(ui, self.atlas, self.sel);
            });
            *self.panel_at = Some(out.rect);
            if out.closed {
                self.function.own = None;
            }
            return;
        }
        // ATL-55.14, board `Source`: the step card's source panel, or the page pointed at's.
        if self.function.source_open() {
            let out = blocks::FloatingPanel::new(words::FLOATING_SOURCE, at).show(ui, |ui| {
                self.function.source_panel(ui, &*self.atlas, self.sel);
            });
            *self.panel_at = Some(out.rect);
            if out.closed {
                self.function.close_source();
            }
        }
    }

    /// The evidence column: FreeBSD's page asked for, else the current step's evidence.
    fn evidence(&mut self, ui: &mut Ui, rect: Rect, drawn: &mut Vec<(Tab, Rect)>) {
        let t = self.theme;
        match self.aside {
            Aside::Evidence => self.pane(ui, Tab::Evidence, rect, drawn),
            // ATL-55.8: FreeBSD's page on demand (board `Errors`), the step's sections pulled
            // from it; or, where none matches, the two ways on.
            Aside::Freebsd => {
                drawn.push((Tab::Freebsd, rect));
                let mut manual = false;
                blocks::shell::column(ui, rect, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("freebsd-panel")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            self.function.freebsd_panel(
                                ui,
                                t,
                                self.atlas,
                                self.sel,
                                self.aside,
                                &mut manual,
                            );
                        });
                });
                if manual {
                    *self.material = Material::Manual;
                    self.material_choice
                        .choose(step_key_of(self.sel), Material::Manual);
                }
            }
            // A page an evidence entry leads to, read in place, its links followed in the view.
            Aside::Page => {
                let head = blocks::shell::column(ui, rect, |ui| {
                    // ATL-55.11: the head in the boards' type, its way back a button of theirs;
                    // ATL-55.13: the button under the title where the column has no room for both.
                    let tk = theme::Tokens::of(ui.ctx());
                    let font = tk.bold_in(ui.ctx(), tk.text.body);
                    let title = RichText::new(Tab::Freebsd.title())
                        .font(font.clone())
                        .color(tk.colour.bright);
                    let back =
                        atoms::Button::new(BACK_TO_EVIDENCE, atoms::ButtonKind::Secondary).small();
                    let need = ui.ctx().fonts_mut(|f| {
                        f.layout_no_wrap(Tab::Freebsd.title().into(), font, tk.colour.bright)
                            .size()
                            .x
                    }) + tk.space.gap
                        + back.size(ui).x;
                    let pressed = if need <= ui.available_width() {
                        ui.horizontal(|ui| {
                            ui.label(title);
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.add(back).clicked()
                            })
                            .inner
                        })
                    } else {
                        ui.vertical(|ui| {
                            ui.label(title);
                            ui.add(back).clicked()
                        })
                    };
                    if pressed.inner {
                        *self.aside = Aside::Evidence;
                    }
                    pressed.response.rect
                });
                let mut rest = rect;
                rest.min.y = head.bottom() + 8.0;
                self.pane(ui, Tab::Freebsd, rest, drawn);
            }
        }
    }

    /// A view drawn in `rect`, its column, under the confirmation strip where the last edit was
    /// made from it.
    fn pane(&mut self, ui: &mut Ui, tab: Tab, rect: Rect, drawn: &mut Vec<(Tab, Rect)>) {
        drawn.push((tab, rect));
        let id = tab.id();
        if let Some(v) = self.views {
            v.begin(id);
        }
        blocks::shell::column(ui, rect, |ui| {
            ui.push_id(id, |ui| {
                self.strip(ui, tab);
                self.draw(ui, tab);
            });
        });
        self.updating(ui, id, rect);
    }

    /// A view whose own list, subject and steps are the queue, the material and the result
    /// (Structures, Constants, Module state): its strip above its steps.
    fn spanning(&mut self, ui: &mut Ui, tab: Tab, drawn: &mut Vec<(Tab, Rect)>) {
        let mut cols = self.cols;
        let all = [cols.queue, Some(cols.material), cols.result]
            .into_iter()
            .flatten()
            .reduce(|a, b| a.union(b))
            .unwrap_or(cols.material);
        drawn.push((tab, all));
        let id = tab.id();
        if let Some(v) = self.views {
            v.begin(id);
        }
        let target = cols.result.unwrap_or(cols.material);
        let strip = blocks::shell::column(ui, target, |ui| {
            let top = ui.cursor().top();
            self.strip(ui, tab);
            ui.cursor().top() - top
        });
        if strip > 0.0 {
            let mut r = target;
            r.min.y += strip;
            if cols.result.is_some() {
                cols.result = Some(r);
            } else {
                cols.material = r;
            }
        }
        ui.push_id(id, |ui| {
            self.cols = cols;
            self.draw(ui, tab);
            self.cols = cols;
        });
        self.updating(ui, id, all);
    }

    /// ATL-38: a view shown an answer from before the last edit, while the new one is asked, says
    /// so in its corner.
    fn updating(&self, ui: &mut Ui, id: egui::Id, rect: Rect) {
        if self.views.and_then(|v| v.end(id)).is_some() {
            // In its corner, inside the column: what the view is drawn in holds it.
            let corner = rect.right_top() + egui::vec2(-86.0, 0.0);
            ui.put(
                egui::Rect::from_min_size(corner, egui::vec2(86.0, 16.0)),
                egui::Label::new({
                    let tk = theme::Tokens::of(ui.ctx());
                    RichText::new(UPDATING)
                        .font(tk.font(tk.text.small))
                        .color(tk.colour.muted)
                }),
            );
        }
    }

    /// The confirmation strip, above the view the last edit was made from (ATL-55.3), and a
    /// refusal of the shell's in its place.
    fn strip(&mut self, ui: &mut Ui, tab: Tab) {
        let refused = self.refused.filter(|r| r.tab == tab);
        let confirmed = self.confirmation.filter(|c| c.tab == tab);
        // ATL-55.4: the steps' strip is drawn between their result and their card, as
        // Structures' is (ATL-55.9).
        if matches!(
            tab,
            Tab::Steps | Tab::Structures | Tab::ModuleState | Tab::Constants
        ) || (refused.is_none() && confirmed.is_none())
        {
            return;
        }
        egui::Frame::new()
            .inner_margin(egui::Margin {
                left: 0,
                right: 0,
                top: 0,
                bottom: 8,
            })
            .show(ui, |ui| {
                strip_of(ui, refused, confirmed, self.undo_asked, self.lead_asked)
            });
    }

    fn draw(&mut self, ui: &mut Ui, tab: Tab) {
        let t = self.theme;
        let cols = self.cols;
        match tab {
            Tab::Functions => self.functions.ui(ui, t, self.atlas, self.sel),
            Tab::Code => self
                .code
                .ui(ui, t, self.atlas, self.sel, self.status, self.keys),
            Tab::Steps => {
                // ATL-55.4: the strip between the result and the step card (board Main).
                let refused = self.refused.filter(|r| r.tab == Tab::Steps);
                let confirmed = self.confirmation.filter(|c| c.tab == Tab::Steps);
                let undo_asked = &mut *self.undo_asked;
                let lead_asked = &mut *self.lead_asked;
                let mut strip = |ui: &mut Ui| {
                    strip_of(ui, refused, confirmed, undo_asked, lead_asked);
                };
                self.function.ui(
                    ui,
                    t,
                    self.atlas,
                    self.sel,
                    self.status,
                    self.values,
                    &mut strip,
                )
            }
            Tab::Evidence => views::evidence::evidence(ui, t, self.atlas, self.sel),
            // ATL-55.8: the function's manual page as the material, section by section.
            Tab::Manual => self.function.manual_material(ui, t, self.atlas, self.sel),
            // ATL-84: every call site of the function worked on; a site clicked opens its
            // caller's code at the call, as a call followed is.
            Tab::Sites => {
                let worked = self.sel.function.clone();
                if let Some((caller, at)) = self.sites.ui(ui, self.atlas, worked.as_ref()) {
                    *self.material = Material::Code;
                    self.material_choice
                        .choose(step_key_of(self.sel), Material::Code);
                    self.code.open_at(caller, at, self.sel);
                }
            }
            Tab::Freebsd => self.freebsd.ui(ui, t, self.atlas, self.sel),
            // ATL-55.10: Header and Review in their three columns, Project in its two.
            Tab::Header => self
                .header
                .ui(ui, self.atlas, self.sel, &cols, self.keys_free),
            Tab::Review => self
                .review
                .ui(ui, self.atlas, self.jobs, &cols, self.status),
            Tab::Project => {
                let input = views::project::ProjectIn {
                    cols,
                    recent: self.recent,
                    function: self.sel.function.as_ref(),
                    set: self.functions.set.as_deref(),
                    versions: self.looked,
                    version: self.version,
                    preview: self.preview,
                    keys: self.keys_free,
                };
                *self.action = self
                    .project
                    .ui(ui, self.atlas, self.jobs, input, self.status);
            }
            Tab::Structures => {
                // ATL-55.9: the strip between the result and the step card (board Structures).
                let refused = self.refused.filter(|r| r.tab == tab);
                let confirmed = self.confirmation.filter(|c| c.tab == tab);
                let undo_asked = &mut *self.undo_asked;
                let lead_asked = &mut *self.lead_asked;
                let mut strip = |ui: &mut Ui| {
                    strip_of(ui, refused, confirmed, undo_asked, lead_asked);
                };
                let panel = self
                    .structures
                    .ui(ui, t, self.atlas, self.sel, self.own, &cols, &mut strip);
                if panel.is_some() {
                    *self.panel_at = panel;
                }
            }
            Tab::ModuleState => {
                // ATL-55.9: the strip between the C and the proposal (board ModuleState).
                let refused = self.refused.filter(|r| r.tab == tab);
                let confirmed = self.confirmation.filter(|c| c.tab == tab);
                let undo_asked = &mut *self.undo_asked;
                let lead_asked = &mut *self.lead_asked;
                let mut strip = |ui: &mut Ui| {
                    strip_of(ui, refused, confirmed, undo_asked, lead_asked);
                };
                let panel = self
                    .module_state
                    .ui(ui, t, self.atlas, self.sel, self.own, &cols, &mut strip);
                if panel.is_some() {
                    *self.panel_at = panel;
                }
            }
            Tab::Constants => {
                // ATL-55.9: the strip between the result and the step card (board Constants).
                let refused = self.refused.filter(|r| r.tab == tab);
                let confirmed = self.confirmation.filter(|c| c.tab == tab);
                let undo_asked = &mut *self.undo_asked;
                let lead_asked = &mut *self.lead_asked;
                let mut strip = |ui: &mut Ui| {
                    strip_of(ui, refused, confirmed, undo_asked, lead_asked);
                };
                let panel = self
                    .constants
                    .ui(ui, t, self.atlas, self.sel, self.own, &cols, &mut strip);
                if panel.is_some() {
                    *self.panel_at = panel;
                }
            }
        }
    }
}

/// Functions' material head (board `Main`): the C, beside the assembly and the manual page.
pub const MATERIAL_C: &str = "C";
pub const MATERIAL_MANUAL: &str = "Manual page";
/// The material's title while it is the code, and what the code is (board `Main`).
pub const MATERIAL_CODE: &str = "Code";
pub const MATERIAL_CODE_WHAT: &str = "a reading aid, never the output";
/// What the manual page is, while it is the material.
pub const MATERIAL_MANUAL_WHAT: &str = "as it will be generated";

/// The confirmation strip of the steps (ATL-55.3, ATL-55.4), or a refusal of the shell's in its
/// place, where either is the steps'.
fn strip_of(
    ui: &mut Ui,
    refused: Option<&Confirmed>,
    confirmed: Option<&Confirmed>,
    undo_asked: &mut bool,
    lead_asked: &mut bool,
) {
    if let Some(r) = refused {
        blocks::Refused::new(&r.text).show(ui);
    } else if let Some(c) = confirmed {
        let tone = if c.neutral {
            blocks::ConfirmationTone::Neutral
        } else {
            blocks::ConfirmationTone::Good
        };
        if blocks::Confirmation::new(&c.text, tone)
            .undo(c.undo)
            .button(c.lead)
            .show(ui)
        {
            if c.lead.is_some() && !c.undo {
                *lead_asked = true;
            } else {
                *undo_asked = true;
            }
        }
    }
}

impl eframe::App for AtlasUi {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        AtlasUi::ui(self, ui);
        self.edited_dot(frame);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.save_to(storage);
    }
}

impl AtlasUi {
    /// What the viewer keeps saved: the recent projects, the steps skipped and where each project
    /// was left (ATL-41), in eframe's storage, never in the project.
    pub fn save_to(&mut self, storage: &mut dyn eframe::Storage) {
        self.remember();
        storage.set_string(RECENT_KEY, self.recent_text());
        storage.set_string(reopen::PLACES_KEY, self.places.text());
        storage.set_string(reopen::PLATFORM_KEY, self.chosen.text());
        storage.set_string(SKIPPED_KEY, self.function.skipped_text());
        storage.set_string(views::own::OWN_KEY, self.own.text());
    }

    /// What [`AtlasUi::save_to`] kept, read back; a text that does not read is left as it is.
    pub fn restore_from(&mut self, storage: &dyn eframe::Storage) {
        if let Some(saved) = storage.get_string(RECENT_KEY) {
            let _ = self.restore_recent(&saved);
        }
        if let Some(saved) = storage.get_string(SKIPPED_KEY) {
            let _ = self.function.restore_skipped(&saved);
        }
        if let Some(saved) = storage.get_string(views::own::OWN_KEY) {
            if let Ok(own) = views::own::Own::read(&saved) {
                self.own = own;
            }
        }
        if let Some(saved) = storage.get_string(reopen::PLACES_KEY) {
            if let Ok(places) = reopen::Places::read(&saved) {
                self.places = places;
            }
        }
        if let Some(saved) = storage.get_string(reopen::PLATFORM_KEY) {
            if let Ok(chosen) = reopen::Chosen::read(&saved) {
                self.chosen = chosen;
            }
        }
    }

    /// Where the viewer is now, as it is saved.
    pub fn left(&self) -> Option<reopen::Left> {
        let function = self.sel.function.clone()?;
        let skip = self.code.back.len().saturating_sub(reopen::BACK);
        Some(reopen::Left {
            function,
            view: self.code.view,
            list: self.functions.view,
            set: self.functions.set.clone(),
            back: self.code.back[skip..]
                .iter()
                .map(|p| reopen::Back {
                    function: p.function.clone(),
                    view: p.view,
                    line: p.line,
                })
                .collect(),
            step: self.sel.step,
        })
    }

    /// The place now kept as this project's, once the one saved for it is settled: until then
    /// what is shown is the default, and the saved place stands.
    fn remember(&mut self) {
        if !matches!(self.reopen, reopen::Reopen::Done) {
            return;
        }
        if let (Some(root), Some(left)) = (self.root.clone(), self.left()) {
            self.places.put(&root, left);
        }
    }

    /// The place saved for this project restored (ATL-41), through the selection as opening a
    /// library sets it (ATL-14): once the project's root and its library's list have answered,
    /// asked again while either is Loading. A function is there when its library lists it among
    /// its exports or its unexported functions (ATL-39), whatever the set; one no longer there
    /// opens its library at its first function. A library the project no longer lists, a library
    /// the command line named otherwise, a library opened or a function chosen first leave the
    /// default as it is, and say nothing.
    fn reopen(&mut self) {
        let rev = self.atlas.revision();
        if !matches!(self.reopen, reopen::Reopen::Done)
            && (self.opening.is_some() || self.sel.function != self.opened_at)
        {
            self.reopen = reopen::Reopen::Done;
        }
        match &self.reopen {
            reopen::Reopen::Done => {}
            reopen::Reopen::Waiting => {
                let p = match self.atlas.project(rev) {
                    Err(Refusal::Loading) => return,
                    Err(_) => {
                        self.reopen = reopen::Reopen::Done;
                        return;
                    }
                    Ok(p) => p,
                };
                let root = p.root.clone();
                // ATL-66.5: the platform the viewer chose last in this project, first; the place
                // is restored on it once the project answers on it.
                if let Some(chosen) = self.chosen.get(&root).map(str::to_string) {
                    let held = p.platforms.iter().any(|h| h.platform == chosen);
                    if held && chosen != p.platform {
                        self.select_platform(&chosen);
                        // The place restores the function; with none, the first is shown.
                        self.pick_first = self.places.get(&root).is_none();
                        return;
                    }
                }
                self.reopen = match self.places.get(&root) {
                    Some(left)
                        if self
                            .library_given
                            .as_ref()
                            .is_none_or(|l| *l == left.function.library) =>
                    {
                        reopen::Reopen::Restoring(left.clone())
                    }
                    _ => reopen::Reopen::Done,
                };
                self.root = Some(root);
                if matches!(self.reopen, reopen::Reopen::Restoring(_)) {
                    self.reopen();
                }
            }
            reopen::Reopen::Restoring(left) => {
                let left = left.clone();
                let library = &left.function.library;
                let list = match self
                    .atlas
                    .function_list(rev, &atlas_api::ListQuery::of(library))
                {
                    Err(Refusal::Loading) => return,
                    list => list,
                };
                // A library the project no longer lists: the default.
                let Ok(list) = list else {
                    self.reopen = reopen::Reopen::Done;
                    return;
                };
                let rows = |l: &atlas_api::FunctionList, f: &FunctionId| {
                    l.groups
                        .iter()
                        .flat_map(|g| &g.rows)
                        .any(|r| r.function == *f)
                };
                // An unexported function (ATL-39) is not among the exports: it is found where the
                // Internal view finds it, asked only when a place is not an export. The set is
                // the list's narrowing, never whether a place is there.
                let places =
                    std::iter::once(&left.function).chain(left.back.iter().map(|b| &b.function));
                let internal = if !places
                    .into_iter()
                    .any(|f| f.library == list.library && !rows(&list, f))
                {
                    None
                } else {
                    let query = atlas_api::ListQuery {
                        view: atlas_api::ListView::Internal,
                        ..atlas_api::ListQuery::of(library)
                    };
                    match self.atlas.function_list(rev, &query) {
                        Err(Refusal::Loading) => return,
                        internal => internal.ok(),
                    }
                };
                self.reopen = reopen::Reopen::Done;
                let listed = |f: &FunctionId| {
                    f.library != list.library
                        || rows(&list, f)
                        || internal.as_ref().is_some_and(|l| rows(l, f))
                };
                // A function no longer there: its library, at its first function, as opening it
                // shows it.
                let (function, view, step) = if listed(&left.function) {
                    (left.function.clone(), left.view, left.step)
                } else {
                    let Some(first) = list.groups.iter().flat_map(|g| &g.rows).next() else {
                        return;
                    };
                    (first.function.clone(), atlas_api::View::default(), None)
                };
                self.sel = Selection {
                    function: Some(function),
                    step,
                    ..Selection::default()
                };
                self.code.view = view;
                self.code.back = left
                    .back
                    .iter()
                    .filter(|b| listed(&b.function))
                    .map(|b| views::code::Place {
                        function: b.function.clone(),
                        view: b.view,
                        line: b.line,
                    })
                    .collect();
                if let Some(f) = &self.sel.function {
                    self.code.restored(f);
                }
                self.functions.view = left.list;
                self.functions.set = left.set.filter(|s| list.sets.contains(s));
            }
        }
    }
}

impl AtlasUi {
    /// Whether anything is unsaved, as the project last answered (ATL-20); `None` while it has
    /// not answered yet.
    pub fn edited(&self) -> Option<bool> {
        match self.atlas.unsaved(self.atlas.revision()) {
            Ok(u) => Some(!u.is_empty()),
            Err(_) => None,
        }
    }

    /// The macOS window's edited dot (in its close button) shows unsaved edits (ATL-20).
    #[cfg(target_os = "macos")]
    fn edited_dot(&mut self, frame: &eframe::Frame) {
        use winit::platform::macos::WindowExtMacOS;
        let Some(edited) = self.edited() else { return };
        if self.dot == Some(edited) {
            return;
        }
        if let Some(w) = frame.winit_window() {
            w.set_document_edited(edited);
            self.dot = Some(edited);
        }
    }

    #[cfg(not(target_os = "macos"))]
    fn edited_dot(&mut self, _frame: &eframe::Frame) {}
}

/// OrbKit's logo, 512 pixels square (assets/README.md, `cargo xtask icon`, ATL-50).
const ICON_PNG: &[u8] = include_bytes!("../../../assets/orbkit-512.png");

/// The window's and the Dock's icon: [`ICON_PNG`] decoded.
pub fn icon() -> Result<egui::IconData, String> {
    eframe::icon_data::from_png_bytes(ICON_PNG).map_err(|e| format!("the icon: {e}"))
}

/// The desktop window over `atlas`, its layout restored from the last run.
pub fn run(atlas: Box<dyn Atlas>) -> eframe::Result {
    run_with(atlas, None, None, None, None)
}

/// The window over `atlas` as the desktop starts it (ATL-64), made by `window` (on this thread, or
/// asked on a worker): `projects` opens and makes the others, and with no project open it starts
/// at Project, which says so and offers to open or start one (board `States`).
pub fn start(
    atlas: Box<dyn Atlas>,
    projects: Option<Box<dyn Projects>>,
    window: impl FnOnce(Box<dyn Atlas>) -> AtlasUi,
) -> AtlasUi {
    // Asked before the cache holds it, so the answer is the project's, never Loading.
    let open = atlas.project(atlas.revision()).is_ok();
    let mut app = window(atlas);
    app.projects = projects;
    if !open {
        app.show_tab(Tab::Project);
    }
    app
}

/// As [`run`], with what opens and makes other projects (ATL-64), what opens the browser's
/// preview (ATL-17), the library the command line
/// opened, which wins over the place the viewer left the project at (ATL-41), and the pull request
/// it asked to review (ATL-51).
pub fn run_with(
    atlas: Box<dyn Atlas>,
    projects: Option<Box<dyn Projects>>,
    previewer: Option<Box<dyn Previewer>>,
    library: Option<String>,
    review: Option<String>,
) -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1440.0, 900.0])
        .with_title("orbatlas")
        .with_app_id("orbatlas");
    // ATL-50: a logo that does not decode leaves eframe's default; the window still opens.
    match icon() {
        Ok(icon) => viewport = viewport.with_icon(icon),
        Err(e) => eprintln!("orbatlas: {e}"),
    }
    let options = eframe::NativeOptions {
        viewport,
        // ATL-20: without winit's default menu, whose Quit ends the process unasked, ⌘Q reaches
        // the key map's File > Quit, which asks about unsaved edits first.
        #[cfg(target_os = "macos")]
        event_loop_builder: Some(Box::new(|b| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            b.with_default_menu(false);
        })),
        ..Default::default()
    };
    eframe::run_native(
        "orbatlas",
        options,
        Box::new(move |cc| {
            let ctx = cc.egui_ctx.clone();
            let mut app = start(atlas, projects, |a| {
                AtlasUi::in_background(a, Some(ctx), cache::BUDGET)
            });
            app.previewer = previewer;
            match KeyMap::of_viewer() {
                Ok(keys) => app.keys = keys,
                Err(e) => app.status = Some(format!("the key map was not read: {e}")),
            }
            app.library_given = library;
            app.review_given = review;
            if let Some(storage) = cc.storage {
                app.restore_from(storage);
            }
            Ok(Box::new(app))
        }),
    )
}
