//! ATL-2.7: the project of a recording and what opens one. A store is pointed at only where the
//! recording holds it, and a firmware picked only where that store has it; a project is opened
//! only where one is recorded at that directory, and a new one is empty.

use atlas_api::{Atlas, Choice, Project, ProjectChange, Projects, Refusal, Revision};

use crate::{Fake, Recording};

impl Fake {
    pub(crate) fn apply_configure(&mut self, change: &ProjectChange) -> Result<String, Refusal> {
        let r = &mut self.recording;
        let project = r.project.as_mut().ok_or_else(|| Refusal::NotFound {
            why: "no project was recorded".into(),
        })?;
        match change {
            ProjectChange::Store { path } => {
                let store = r
                    .stores
                    .iter()
                    .find(|s| s.root == *path)
                    .cloned()
                    .ok_or_else(|| Refusal::Refused {
                        field: Some("store".into()),
                        why: format!("no store was recorded at {path}"),
                    })?;
                project.firmwares = store
                    .firmwares()
                    .into_iter()
                    .filter(|(p, _)| *p == project.platform)
                    .map(|(_, f)| Choice {
                        id: f.clone(),
                        text: f,
                    })
                    .collect();
                if !project
                    .firmwares
                    .iter()
                    .any(|f| Some(&f.id) == project.firmware.as_ref())
                {
                    project.firmware = project.firmwares.first().map(|f| f.id.clone());
                }
                let n = project.firmwares.len();
                project.store = Some(store);
                Ok(format!("the store at {path}: {n} firmware(s)"))
            }
            ProjectChange::Firmware { platform, firmware } => {
                if *platform != project.platform
                    || !project.firmwares.iter().any(|f| f.id == *firmware)
                {
                    return Err(Refusal::Refused {
                        field: Some("firmware".into()),
                        why: format!("the store holds no {platform} {firmware}"),
                    });
                }
                project.firmware = Some(firmware.clone());
                Ok(format!("reading {platform} {firmware}"))
            }
        }
    }
}

/// Projects from recordings, each opened by its project's directory.
#[derive(Default)]
pub struct FakeProjects {
    pub projects: Vec<Recording>,
}

impl FakeProjects {
    pub fn new(projects: Vec<Recording>) -> FakeProjects {
        FakeProjects { projects }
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

    fn create(&mut self, root: &str) -> Result<Box<dyn Atlas>, Refusal> {
        if root.trim().is_empty() {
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
        let r = Recording {
            recorded_from: format!("a new project at {root}"),
            revision: Some(Revision(1)),
            project: Some(Project {
                root: root.into(),
                store: None,
                platform: "ps4".into(),
                firmware: None,
                firmwares: vec![],
                libraries: vec![],
                sets: vec![],
                notes: vec![],
                actions: vec![],
                unmeasured: vec![],
            }),
            progress: Some(atlas_api::ProjectProgress::default()),
            ..Recording::default()
        };
        self.projects.push(r.clone());
        Ok(Box::new(Fake::new(r)))
    }
}
