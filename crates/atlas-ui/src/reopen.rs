//! ATL-41: where the viewer left each project, kept with the app's settings in eframe's storage
//! and keyed by the project's root: the function shown, C or listing, the list's view and set, the
//! way back and the step. Per viewer: nothing of it is written into the project.

use serde::{Deserialize, Serialize};

use atlas_api::{FunctionId, ListView, View};

/// The key the places are saved under, beside the recent projects.
pub const PLACES_KEY: &str = "atlas-places";
/// How many projects' places are remembered, as many as the recent projects.
pub const PLACES: usize = crate::RECENT;
/// How many entries of the way back are kept.
pub const BACK: usize = 8;

/// Where the viewer left a project.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Left {
    /// The function shown; its library is the library open.
    pub function: FunctionId,
    #[serde(default)]
    pub view: View,
    #[serde(default)]
    pub list: ListView,
    #[serde(default)]
    pub set: Option<String>,
    /// Back's places, the oldest first.
    #[serde(default)]
    pub back: Vec<Back>,
    #[serde(default)]
    pub step: Option<usize>,
}

/// A place Back returns to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Back {
    pub function: FunctionId,
    #[serde(default)]
    pub view: View,
    #[serde(default)]
    pub line: Option<usize>,
}

/// The places of the projects, by root, the latest left first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Places(pub Vec<(String, Left)>);

impl Places {
    pub fn get(&self, root: &str) -> Option<&Left> {
        self.0.iter().find(|(r, _)| r == root).map(|(_, l)| l)
    }

    /// `left` kept as the place of `root`, first.
    pub fn put(&mut self, root: &str, left: Left) {
        self.0.retain(|(r, _)| r != root);
        self.0.insert(0, (root.to_string(), left));
        self.0.truncate(PLACES);
    }

    /// As saved: RON, as eframe keeps its own state.
    pub fn text(&self) -> String {
        ron::to_string(self).unwrap_or_default()
    }

    pub fn read(saved: &str) -> Result<Places, String> {
        let mut p: Places = ron::from_str(saved).map_err(|e| e.to_string())?;
        p.0.truncate(PLACES);
        Ok(p)
    }
}

/// The key the platform chosen last in each project is saved under (ATL-66.5, decision-20: the
/// viewer's own state, docs/ui/redesign.md 11.8).
pub const PLATFORM_KEY: &str = "atlas-platform";

/// The platform chosen last in each project, by root, the latest first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chosen(pub Vec<(String, String)>);

impl Chosen {
    pub fn get(&self, root: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(r, _)| r == root)
            .map(|(_, p)| p.as_str())
    }

    /// `platform` kept as the one chosen in `root`, first.
    pub fn put(&mut self, root: &str, platform: &str) {
        self.0.retain(|(r, _)| r != root);
        self.0.insert(0, (root.to_string(), platform.to_string()));
        self.0.truncate(PLACES);
    }

    pub fn text(&self) -> String {
        ron::to_string(self).unwrap_or_default()
    }

    pub fn read(saved: &str) -> Result<Chosen, String> {
        let mut c: Chosen = ron::from_str(saved).map_err(|e| e.to_string())?;
        c.0.truncate(PLACES);
        Ok(c)
    }
}

/// How far the window is in putting the viewer back where they left the project.
#[derive(Clone, Debug, Default)]
pub enum Reopen {
    /// The project's root has not answered yet. Until the place is restored, a function chosen
    /// or a library opened ends it: the viewer's choice wins.
    #[default]
    Waiting,
    /// The place saved for it, applied once its library's list answers.
    Restoring(Left),
    /// Restored, or nothing to restore: what the viewer does now is the place.
    Done,
}
