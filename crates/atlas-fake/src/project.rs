//! ATL-2.7: the project of a recording and what opens one. A store is pointed at only where the
//! recording holds it, and a firmware picked only where that store has it and the project has none
//! yet (docs/ui/redesign.md 11.7: the firmware is fixed when the project is made); a project is
//! opened only where one is recorded at that directory, and a new one is empty, reading the store
//! and the firmware it was made with.

use atlas_api::{
    Atlas, Choice, NewProject, Project, ProjectChange, Projects, Refusal, Revision, Store,
};

use crate::{Fake, Recording};

/// The store recorded at `path`, or the refusal naming the field `store`.
pub(crate) fn store_of(stores: &[Store], path: &str) -> Result<Store, Refusal> {
    stores
        .iter()
        .find(|s| s.root == path)
        .cloned()
        .ok_or_else(|| Refusal::Refused {
            field: Some("store".into()),
            why: format!("no store was recorded at {path}"),
        })
}

/// The firmwares of `platform` `store` holds, as a project offers them.
fn firmwares(store: &Store, platform: &str) -> Vec<Choice> {
    store
        .firmwares()
        .into_iter()
        .filter(|(p, _)| p == platform)
        .map(|(_, f)| Choice {
            id: f.clone(),
            text: f,
        })
        .collect()
}

impl Fake {
    pub(crate) fn apply_configure(&mut self, change: &ProjectChange) -> Result<String, Refusal> {
        let r = &mut self.recording;
        let project = r.project.as_mut().ok_or_else(|| Refusal::NotFound {
            why: "no project was recorded".into(),
        })?;
        match change {
            ProjectChange::Store { path } => {
                let store = store_of(&r.stores, path)?;
                project.firmwares = firmwares(&store, &project.platform);
                if project.firmware.is_none() {
                    project.firmware = project.firmwares.first().map(|f| f.id.clone());
                }
                let n = project.firmwares.len();
                project.store = Some(store);
                Ok(format!("the store at {path}: {n} firmware(s)"))
            }
            ProjectChange::Firmware { platform, firmware } => {
                // docs/ui/redesign.md 11.7: fixed on a platform once it joins the project.
                let held = project
                    .platforms
                    .iter()
                    .position(|h| h.platform == *platform);
                let fixed = match held {
                    Some(i) => project.platforms[i].firmware.clone(),
                    None if *platform == project.platform => project.firmware.clone(),
                    None => None,
                };
                if let Some(fixed) = fixed.filter(|f| f != firmware) {
                    return Err(Refusal::Refused {
                        field: Some("firmware".into()),
                        why: atlas_api::firmware_fixed(platform, &fixed),
                    });
                }
                let holds = project.store.as_ref().is_some_and(|s| {
                    s.firmwares()
                        .contains(&(platform.clone(), firmware.clone()))
                });
                if !holds {
                    return Err(Refusal::Refused {
                        field: Some("firmware".into()),
                        why: format!("the store holds no {platform} {firmware}"),
                    });
                }
                if *platform == project.platform {
                    project.firmware = Some(firmware.clone());
                }
                // ATL-66.5: a platform not held joins the project with it.
                match held {
                    Some(i) => {
                        project.platforms[i].firmware = Some(firmware.clone());
                        Ok(format!("reading {platform} {firmware}"))
                    }
                    None => {
                        project.platforms.push(atlas_api::HeldPlatform {
                            platform: platform.clone(),
                            firmware: Some(firmware.clone()),
                        });
                        Ok(format!("{platform} {firmware} joins the project"))
                    }
                }
            }
        }
    }
}

/// Projects from recordings, each opened by its project's directory.
#[derive(Default)]
pub struct FakeProjects {
    pub projects: Vec<Recording>,
    /// The stores a new project may read, as a recording's stores are.
    pub stores: Vec<Store>,
}

impl FakeProjects {
    pub fn new(projects: Vec<Recording>) -> FakeProjects {
        let mut stores: Vec<Store> = Vec::new();
        for s in projects.iter().flat_map(|r| r.stores.clone()) {
            if !stores.iter().any(|x| x.root == s.root) {
                stores.push(s);
            }
        }
        FakeProjects { projects, stores }
    }

    fn at(&self, root: &str) -> Option<&Recording> {
        self.projects
            .iter()
            .find(|r| r.project.as_ref().is_some_and(|p| p.root == root))
    }
}

impl Projects for FakeProjects {
    fn open(&mut self, root: &str) -> Result<Box<dyn Atlas>, Refusal> {
        match self.at(root) {
            Some(r) => Ok(Box::new(Fake::new(r.clone()))),
            None => Err(Refusal::Refused {
                field: Some("directory".into()),
                why: format!("{root} is no project (none was recorded there)"),
            }),
        }
    }

    fn create(&mut self, new: &NewProject) -> Result<Box<dyn Atlas>, Refusal> {
        let root = new.root.trim();
        if root.is_empty() {
            return Err(Refusal::Refused {
                field: Some("directory".into()),
                why: "a directory for the project".into(),
            });
        }
        if self.at(root).is_some() {
            return Err(Refusal::Refused {
                field: Some("directory".into()),
                why: format!("{root} is a project already: open it"),
            });
        }
        let platform = if new.platform.is_empty() {
            "ps4".to_string()
        } else {
            new.platform.clone()
        };
        let store = match new.store.as_deref().map(str::trim) {
            Some(path) if !path.is_empty() => Some(store_of(&self.stores, path)?),
            _ => None,
        };
        let offered = store
            .as_ref()
            .map(|s| firmwares(s, &platform))
            .unwrap_or_default();
        let firmware = match &new.firmware {
            Some(f) if offered.iter().any(|c| c.id == *f) => Some(f.clone()),
            Some(f) => {
                return Err(Refusal::Refused {
                    field: Some("firmware".into()),
                    why: format!("the store holds no {platform} {f}"),
                })
            }
            None => offered.first().map(|c| c.id.clone()),
        };
        let r = Recording {
            recorded_from: format!("a new project at {root}"),
            revision: Some(Revision(1)),
            project: Some(Project {
                root: root.into(),
                store,
                platform: platform.clone(),
                firmware: firmware.clone(),
                firmwares: offered,
                libraries: vec![],
                sets: vec![],
                notes: vec![],
                actions: vec![],
                unmeasured: vec![],
                platforms: vec![atlas_api::HeldPlatform {
                    platform: platform.clone(),
                    firmware: firmware.clone(),
                }],
            }),
            progress: Some(atlas_api::ProjectProgress::default()),
            stores: self.stores.clone(),
            ..Recording::default()
        };
        self.projects.push(r.clone());
        Ok(Box::new(Fake::new(r)))
    }
}
