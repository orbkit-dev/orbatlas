// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Decisions belong to a function's last changing commit, never to its position in a list.
//! Keep them beside the project's fetched reviews, outside the orbdata checkout.

use std::path::{Path, PathBuf};

use atlas_api::{MarkReview, ReviewFunction, ReviewFunctionId, ReviewMark, ReviewMarkAt};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
struct Store {
    records: Vec<Record>,
    current: Vec<(String, Vec<ReviewFunction>)>,
}

#[derive(Serialize, Deserialize)]
struct Record {
    pr: String,
    function: ReviewFunctionId,
    decision: ReviewMarkAt,
}

pub(crate) fn path(cache: &Path, root: &Path) -> PathBuf {
    let key = atlas_shared::sha256(root.to_string_lossy().as_bytes());
    cache.join(&key[..16]).join("session.json")
}

fn read(path: &Path) -> Result<Store, String> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| format!("review session: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Store::default()),
        Err(e) => Err(format!("review session: {e}")),
    }
}

fn write(path: &Path, store: &Store) -> Result<(), String> {
    let parent = path.parent().ok_or("review session has no directory")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    let bytes = serde_json::to_vec(store).map_err(|e| e.to_string())?;
    std::fs::write(&temporary, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(temporary, path).map_err(|e| e.to_string())
}

fn apply(store: &Store, pr: &str, functions: &mut [ReviewFunction]) {
    for function in functions {
        function.mark = ReviewMark::Unread;
        function.history.clear();
        for record in &store.records {
            if record.pr == pr && record.function == function.id {
                function.history.push(record.decision.clone());
                if record.decision.head == function.head {
                    function.mark = record.decision.mark.clone();
                }
            }
        }
    }
}

pub(crate) fn get(
    path: &Path,
    pr: &str,
    mut functions: Vec<ReviewFunction>,
) -> Result<Vec<ReviewFunction>, String> {
    apply(&read(path)?, pr, &mut functions);
    Ok(functions)
}

pub(crate) fn remember(
    path: &Path,
    pr: &str,
    functions: Vec<ReviewFunction>,
) -> Result<(), String> {
    let mut store = read(path)?;
    store.current.retain(|(p, _)| p != pr);
    store.current.push((pr.to_string(), functions));
    write(path, &store)
}

pub(crate) fn set(
    path: &Path,
    request: &MarkReview,
    functions: Vec<ReviewFunction>,
) -> Result<(), String> {
    if matches!(&request.mark, ReviewMark::Returned { comment } if comment.trim().is_empty()) {
        return Err("returning a function needs a comment".into());
    }
    if !functions
        .iter()
        .any(|f| f.id == request.function && f.head == request.head)
    {
        return Err("the function or its head changed: review it again".into());
    }
    let mut store = read(path)?;
    store.records.push(Record {
        pr: request.pr.clone(),
        function: request.function.clone(),
        decision: ReviewMarkAt {
            head: request.head.clone(),
            mark: request.mark.clone(),
        },
    });
    store.current.retain(|(pr, _)| pr != &request.pr);
    store.current.push((request.pr.clone(), functions));
    write(path, &store)
}

/// A returned pull request, function, and the comment the queue shows.
pub type Returned = (String, ReviewFunctionId, String);

/// The describe queue's one path to returned functions and their latest comments.
/// Its project is the same App the review opened, with the same configured review session store.
pub fn returned(project: &crate::api::App) -> Result<Vec<Returned>, String> {
    let ask = project
        .review_ask(super::Of::Pull(String::new()))
        .map_err(|e| e.to_string())?;
    let store_path = path(&ask.cache, &ask.place.root);
    let store = read(&store_path)?;
    let mut out = Vec::new();
    for (pr, remembered) in &store.current {
        let mut candidates = remembered.clone();
        apply(&store, pr, &mut candidates);
        if !candidates
            .iter()
            .any(|f| matches!(f.mark, ReviewMark::Returned { .. }))
        {
            continue;
        }
        let sides = match super::git::fetch(&ask.place.root, pr, &ask.cache, &mut |_| {}) {
            Ok(sides) => sides,
            Err(_) if super::git::retired(&ask.place.root, pr)? => continue,
            Err(why) => return Err(why),
        };
        let changes = super::entries::changes(
            &sides.base_dir,
            &sides.head_dir,
            &sides.files,
            Some(&ask.inputs.modules),
        );
        let mut functions = super::functions(
            &ask.place.root,
            &ask.cache,
            &sides,
            &changes,
            Some(&ask.inputs.modules),
        )?;
        apply(&store, pr, &mut functions);
        for function in functions {
            if let ReviewMark::Returned { comment } = function.mark {
                out.push((pr.clone(), function.id, comment));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
fn returned_at(path: &Path) -> Result<Vec<Returned>, String> {
    let store = read(path)?;
    let mut out = Vec::new();
    for (pr, mut functions) in store.current.clone() {
        apply(&store, &pr, &mut functions);
        for function in functions {
            if let ReviewMark::Returned { comment } = function.mark {
                out.push((pr.clone(), function.id, comment));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn functions(head: &str) -> Vec<ReviewFunction> {
        vec![ReviewFunction {
            name: "syntheticNid".into(),
            id: ReviewFunctionId {
                platform: "ps4".into(),
                firmware: "1.00".into(),
                function: atlas_api::FunctionId::base("libSynthetic", "syntheticNid"),
            },
            head: head.into(),
            changes: vec![0],
            mark: ReviewMark::Unread,
            history: vec![],
            model_run: None,
            summary: Default::default(),
            open_items: None,
            model_run_unreadable: false,
        }]
    }

    #[test]
    fn decisions_survive_reopening_and_changed_heads_keep_only_the_history() {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let path = dir.join("session.json");
        let _ = std::fs::remove_dir_all(&dir);
        let f = functions("first");
        let mut request = MarkReview {
            against: atlas_api::Revision(1),
            pr: "7".into(),
            function: f[0].id.clone(),
            head: "first".into(),
            mark: ReviewMark::Ok,
        };
        assert_eq!(
            get(&path, "7", f.clone()).unwrap()[0].mark,
            ReviewMark::Unread
        );
        set(&path, &request, f.clone()).unwrap();
        assert_eq!(get(&path, "7", f.clone()).unwrap()[0].mark, ReviewMark::Ok);
        request.mark = ReviewMark::Returned {
            comment: "Explain the pointer".into(),
        };
        set(&path, &request, f.clone()).unwrap();
        assert_eq!(
            returned_at(&path).unwrap(),
            vec![("7".into(), f[0].id.clone(), "Explain the pointer".into())]
        );
        // Controls: neither another PR nor a new function head inherits approval or a return.
        assert_eq!(
            get(&path, "8", f.clone()).unwrap()[0].mark,
            ReviewMark::Unread
        );
        let changed = get(&path, "7", functions("correction")).unwrap();
        assert_eq!(changed[0].mark, ReviewMark::Unread);
        assert!(changed[0].history.iter().any(|d| d.mark == request.mark));
        assert!(set(&path, &request, functions("correction")).is_err());
        request.mark = ReviewMark::Returned {
            comment: " \n ".into(),
        };
        assert!(set(&path, &request, f.clone())
            .unwrap_err()
            .contains("comment"));
        // Removing the stored decision takes away the queue entry too.
        std::fs::remove_file(&path).unwrap();
        assert!(returned_at(&path).unwrap().is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
