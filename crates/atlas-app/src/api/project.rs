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

/// Functions counted by their groups' ids, every group in the progress's order (ATL-55.10), as
/// [`super::function::tally`] counts a library's rows.
fn tally_of(groups: impl Iterator<Item = atlas_generate::progress::Group>) -> atlas_api::Tally {
    use atlas_generate::progress::Group;
    let mut counts = [0usize; Group::ALL.len()];
    for g in groups {
        if let Some(i) = Group::ALL.iter().position(|x| *x == g) {
            counts[i] += 1;
        }
    }
    atlas_api::Tally {
        groups: Group::ALL
            .iter()
            .zip(counts)
            .map(|(g, n)| (super::function::group_id(*g).to_string(), n))
            .collect(),
        queued: Group::ALL
            .iter()
            .zip(counts)
            .filter(|(g, _)| g.queued())
            .map(|(_, n)| n)
            .sum(),
        permille: 0,
    }
}

/// The project's progress in atlas-api's types: each library computed, a refusal as a note, and
/// each of `sets` (its members, or why it does not resolve) counted over the libraries computed.
pub fn progress(
    summary: &crate::preview::Summary,
    sets: &[(String, crate::preview::SetMembers)],
) -> ProjectProgress {
    use crate::preview::Progress;
    let mut p = ProjectProgress {
        computing: summary.computing.clone(),
        ..ProjectProgress::default()
    };
    for (library, shown) in &summary.libraries {
        match shown {
            Progress::Shown {
                entries,
                mean_percent,
                groups,
            } => p.libraries.push(LibraryProgress {
                library: library.clone(),
                entries: *entries as u32,
                mean_percent: *mean_percent as f32,
                tally: tally_of(groups.values().copied()),
            }),
            Progress::Refused(why) => p.notes.push(format!(
                "{library}: the generator refuses its progress: {why}"
            )),
        }
    }
    for (set, members) in sets {
        let members = match members {
            Ok(m) => m,
            Err(why) => {
                p.sets.push(atlas_api::SetProgress {
                    set: set.clone(),
                    tally: atlas_api::Tally::default(),
                    libraries: 0,
                    refused: Some(why.clone()),
                });
                continue;
            }
        };
        let group = |(library, nid): &(String, String)| match summary.libraries.get(library) {
            Some(Progress::Shown { groups, .. }) => groups.get(nid).copied(),
            _ => None,
        };
        let libraries: std::collections::BTreeSet<&str> =
            members.iter().map(|(l, _)| l.as_str()).collect();
        p.sets.push(atlas_api::SetProgress {
            set: set.clone(),
            tally: tally_of(members.iter().filter_map(group)),
            libraries: libraries.len() as u32,
            refused: None,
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
