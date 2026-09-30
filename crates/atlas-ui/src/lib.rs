//! The egui front end: components, views and the dockable layout. Talks to atlas-api only.
#![forbid(unsafe_code)]

pub mod components;
pub mod theme;
pub mod views;

use egui::{RichText, Ui, WidgetText};
use egui_dock::{DockArea, DockState, NodeIndex, TabViewer};
use serde::{Deserialize, Serialize};

use atlas_api::{Atlas, FunctionId, PageId, TokenAt};

use theme::Theme;
use views::code::CodeView;
use views::manual::ManualView;

/// The key the layout is saved under, per viewer, by eframe's storage.
pub const LAYOUT_KEY: &str = "atlas-layout";

/// The current subject: every view shows its side of it, and no view reaches into another.
#[derive(Clone, Debug, Default)]
pub struct Selection {
    pub function: Option<FunctionId>,
    pub token: Option<TokenAt>,
}

/// A view, as a dockable tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Tab {
    Functions,
    Code,
    Steps,
    Manual,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Functions, Tab::Code, Tab::Steps, Tab::Manual];

    pub fn title(self) -> &'static str {
        match self {
            Tab::Functions => "Functions",
            Tab::Code => "C",
            Tab::Steps => "Steps",
            Tab::Manual => "Manual",
        }
    }
}

/// The default layout: a suggestion, not a constraint.
pub fn default_layout() -> DockState<Tab> {
    let mut dock = DockState::new(vec![Tab::Code]);
    let tree = dock.main_surface_mut();
    let [code, _left] = tree.split_left(NodeIndex::root(), 0.2, vec![Tab::Functions, Tab::Steps]);
    tree.split_right(code, 0.58, vec![Tab::Manual]);
    dock
}

pub struct AtlasUi {
    pub atlas: Box<dyn Atlas>,
    pub theme: Theme,
    pub dock: DockState<Tab>,
    pub sel: Selection,
    pub code: CodeView,
    pub manual: ManualView,
    pub status: Option<String>,
    installed: bool,
}

impl AtlasUi {
    pub fn new(atlas: Box<dyn Atlas>) -> AtlasUi {
        let function = atlas.functions().first().map(|(f, _)| f.clone());
        AtlasUi {
            atlas,
            theme: Theme::default(),
            dock: default_layout(),
            sel: Selection {
                function,
                token: None,
            },
            code: CodeView::default(),
            manual: ManualView::new(PageId {
                name: "unlink".into(),
                section: "2".into(),
            }),
            status: None,
            installed: false,
        }
    }

    /// The layout as saved: RON, as eframe keeps its own state (a dock's rects hold infinities,
    /// which JSON cannot).
    pub fn layout(&self) -> String {
        ron::to_string(&self.dock).unwrap_or_default()
    }

    /// A saved layout restored; one that does not read leaves the layout as it is.
    pub fn restore_layout(&mut self, saved: &str) -> Result<(), String> {
        self.dock = ron::from_str(saved).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Show `tab`, where it is, or beside the C.
    pub fn show_tab(&mut self, tab: Tab) {
        if let Some(found) = self.dock.find_tab(&tab) {
            let _ = self.dock.set_active_tab(found);
        } else {
            self.dock.push_to_focused_leaf(tab);
        }
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        if !self.installed {
            self.theme.install(ui.ctx());
            self.installed = true;
        }
        let t = self.theme.clone();
        egui::Panel::top("menu-bar")
            .frame(
                egui::Frame::new()
                    .fill(t.panel)
                    .inner_margin(egui::Margin::symmetric(8, 4)),
            )
            .show(ui, |ui| {
                egui::MenuBar::new().ui(ui, |ui| {
                    ui.label(RichText::new("orbatlas").color(t.green));
                    ui.menu_button("View", |ui| {
                        for tab in Tab::ALL {
                            if ui.button(tab.title()).clicked() {
                                self.show_tab(tab);
                            }
                        }
                        ui.separator();
                        if ui.button("Reset the layout").clicked() {
                            self.dock = default_layout();
                        }
                    });
                });
            });
        egui::Panel::bottom("status")
            .frame(
                egui::Frame::new()
                    .fill(t.panel)
                    .inner_margin(egui::Margin::symmetric(8, 3)),
            )
            .show(ui, |ui| {
                let text = self
                    .status
                    .as_deref()
                    .unwrap_or("over atlas-fake: recorded answers");
                ui.label(RichText::new(text).size(t.small).color(t.dim));
            });
        let mut viewer = Viewer {
            atlas: self.atlas.as_mut(),
            theme: &t,
            sel: &mut self.sel,
            code: &mut self.code,
            manual: &mut self.manual,
            status: &mut self.status,
        };
        let mut style = egui_dock::Style::from_egui(ui.style());
        style.tab_bar.bg_fill = t.panel;
        style.tab_bar.hline_color = t.line;
        style.main_surface_border_stroke = egui::Stroke::new(1.0, t.line);
        style.separator.color_idle = t.line;
        style.separator.color_hovered = t.teal;
        DockArea::new(&mut self.dock)
            .style(style)
            .show_close_buttons(false)
            .show_leaf_collapse_buttons(false)
            .show_leaf_close_all_buttons(false)
            .show_inside(ui, &mut viewer);
    }
}

struct Viewer<'a> {
    atlas: &'a mut dyn Atlas,
    theme: &'a Theme,
    sel: &'a mut Selection,
    code: &'a mut CodeView,
    manual: &'a mut ManualView,
    status: &'a mut Option<String>,
}

impl TabViewer for Viewer<'_> {
    type Tab = Tab;

    fn id(&mut self, tab: &mut Tab) -> egui::Id {
        egui::Id::new(("tab", *tab))
    }

    fn title(&mut self, tab: &mut Tab) -> WidgetText {
        tab.title().into()
    }

    fn scroll_bars(&self, _tab: &Tab) -> [bool; 2] {
        [false, false]
    }

    fn ui(&mut self, ui: &mut Ui, tab: &mut Tab) {
        let t = self.theme;
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(t.pad, 8))
            .show(ui, |ui| match tab {
                Tab::Functions => views::lists::functions(ui, t, self.atlas, self.sel),
                Tab::Code => self.code.ui(ui, t, self.atlas, self.sel, self.status),
                Tab::Steps => views::lists::steps(ui, t, self.atlas, self.sel),
                Tab::Manual => self.manual.ui(ui, t, self.atlas),
            });
    }
}

impl eframe::App for AtlasUi {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        AtlasUi::ui(self, ui);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string(LAYOUT_KEY, self.layout());
    }
}

/// The desktop window over `atlas`, its layout restored from the last run.
pub fn run(atlas: Box<dyn Atlas>) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1440.0, 900.0])
            .with_title("orbatlas"),
        ..Default::default()
    };
    eframe::run_native(
        "orbatlas",
        options,
        Box::new(|cc| {
            let mut app = AtlasUi::new(atlas);
            if let Some(saved) = cc.storage.and_then(|s| s.get_string(LAYOUT_KEY)) {
                let _ = app.restore_layout(&saved);
            }
            Ok(Box::new(app))
        }),
    )
}
