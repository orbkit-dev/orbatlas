//! The launcher (ATL-2.7) in atlas-api's types: the project, its store and its libraries; and the
//! manual pages as the pinned mandoc renders them.

use std::path::Path;

use atlas_external::program::Program;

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
/// firmware its headers declare (none where it measures nothing yet), and the store. Its progress
/// is [`progress`] (ATL-31).
pub fn project(
    root: &str,
    choices: &crate::launch::Choices,
    platform: &str,
    declared: Option<String>,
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
        firmware: declared,
        firmwares,
        libraries,
        sets: choices.sets.clone(),
        store,
        notes: Vec::new(),
        actions: Vec::new(),
        unmeasured: Vec::new(),
        platforms: Vec::new(),
    }
}

/// The project's progress in atlas-api's types (ATL-78): each library of `rows` counted as its
/// queue counts it, from the session's marks ([`super::function::tally_of_marks`]), one
/// whose marks cannot be built as a note; `computing` those whose marks are not built for their
/// revision yet; and each of `sets` counted as its list counts it (ATL-77: the tally of the
/// queue's groups), or why it does not resolve.
pub fn progress(
    rows: &super::Rows,
    computing: Vec<String>,
    sets: &[(String, Result<atlas_api::FunctionList, String>)],
) -> ProjectProgress {
    let mut p = ProjectProgress {
        computing,
        ..ProjectProgress::default()
    };
    for (library, marks) in rows {
        match marks {
            Ok(m) => p.libraries.push(LibraryProgress {
                library: library.clone(),
                entries: m.progress.queued() as u32,
                mean_percent: m.progress.mean_percent() as f32,
                tally: super::function::tally_of_marks(m),
            }),
            Err(why) => p
                .notes
                .push(format!("{library}: its progress is not counted: {why}")),
        }
    }
    for (set, listed) in sets {
        p.sets.push(match listed {
            Ok(l) => atlas_api::SetProgress {
                set: set.clone(),
                tally: l.tally.clone(),
                libraries: l.libraries.len() as u32,
                refused: None,
            },
            Err(why) => atlas_api::SetProgress {
                set: set.clone(),
                tally: atlas_api::Tally::default(),
                libraries: 0,
                refused: Some(why.clone()),
            },
        });
    }
    p
}

/// An mdoc page as the pinned mandoc renders it to Markdown. mandoc's Markdown draws `.Xr` as
/// plain text, so each `.Xr name section` is given to it as `.Lk man:name.section name(section)`,
/// which it renders as a link the manual view follows. A page whose `.Os` names no system (FreeBSD's
/// own) is footed `FreeBSD`, not the system the app runs on (`-I os=FreeBSD`).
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
        .args(["-T", "markdown", "-I", "os=FreeBSD"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .started()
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
