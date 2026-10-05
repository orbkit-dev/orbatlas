//! The launcher (ATL-2.7) in atlas-api's types: the project, its store and its libraries; and the
//! manual pages as the pinned mandoc renders them.

use std::path::Path;

use atlas_api::{
    Choice, LibraryProgress, Project, ProjectLibrary, ProjectProgress, Store, StoreGroup,
};

/// The store at `root`, by its groups, or why it cannot be read.
pub fn store(root: Option<&Path>) -> Result<Store, String> {
    let root = root.ok_or("no store is configured: `store init <dir>` makes one (decision-32)")?;
    let groups = atlas_project::store::Store::open(root)
        .and_then(|s| s.groups())
        .map_err(|e| e.to_string())?;
    Ok(Store {
        root: root.display().to_string(),
        groups: groups
            .iter()
            .map(|g| StoreGroup {
                group: g.group.clone(),
                files: g.files as u64,
                bytes: g.bytes,
            })
            .collect(),
    })
}

/// The project at `root` as the launcher shows it: what there is to open, `platform` and the
/// firmware its headers declare, and the store. Its progress is [`progress`] (ATL-31).
pub fn project(
    root: &str,
    choices: &crate::launch::Choices,
    platform: &str,
    declared: &str,
    store: Option<Store>,
) -> Project {
    let libraries = choices
        .libraries
        .iter()
        .map(|l| ProjectLibrary {
            library: l.library.clone(),
            named: l.named,
        })
        .collect();
    let firmwares = store
        .as_ref()
        .map(Store::firmwares)
        .unwrap_or_default()
        .into_iter()
        .filter(|(p, _)| p == platform)
        .map(|(_, f)| Choice {
            id: f.clone(),
            text: f,
        })
        .collect();
    Project {
        root: root.into(),
        platform: platform.into(),
        firmware: Some(declared.into()),
        firmwares,
        libraries,
        sets: choices.sets.clone(),
        store,
        notes: Vec::new(),
        actions: Vec::new(),
        unmeasured: Vec::new(),
    }
}

/// The project's progress in atlas-api's types: each library computed, a refusal as a note.
pub fn progress(summary: &crate::preview::Summary) -> ProjectProgress {
    let mut p = ProjectProgress {
        computing: summary.computing.clone(),
        ..ProjectProgress::default()
    };
    for (library, shown) in &summary.libraries {
        match shown {
            crate::preview::Progress::Shown {
                entries,
                mean_percent,
            } => p.libraries.push(LibraryProgress {
                library: library.clone(),
                entries: *entries as u32,
                mean_percent: *mean_percent as f32,
            }),
            crate::preview::Progress::Refused(why) => p.notes.push(format!(
                "{library}: the generator refuses its progress: {why}"
            )),
        }
    }
    p
}

/// An mdoc page as the pinned mandoc renders it to Markdown. mandoc's Markdown draws `.Xr` as
/// plain text, so each `.Xr name section` is given to it as `.Lk man:name.section name(section)`,
/// which it renders as a link the manual view follows.
pub fn markdown_of(mandoc: &Path, mdoc: &str) -> Result<String, String> {
    use std::io::Write;
    let linked: String = mdoc
        .lines()
        .map(|l| match l.strip_prefix(".Xr ") {
            Some(rest) => {
                let mut w = rest.split_whitespace();
                match (w.next(), w.next()) {
                    (Some(name), Some(section)) => {
                        let tail: Vec<&str> = w.collect();
                        format!(
                            ".Lk man:{name}.{section} {name}({section}) {}\n",
                            tail.join(" ")
                        )
                    }
                    _ => format!("{l}\n"),
                }
            }
            None => format!("{l}\n"),
        })
        .collect();
    let mut child = std::process::Command::new(mandoc)
        .args(["-T", "markdown"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("{}: {e} (cargo xtask bootstrap)", mandoc.display()))?;
    child
        .stdin
        .take()
        .ok_or("mandoc's stdin")?
        .write_all(linked.as_bytes())
        .map_err(|e| e.to_string())?;
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("mandoc failed".into());
    }
    String::from_utf8(out.stdout).map_err(|e| e.to_string())
}
