// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Decisions belong to a function's last changing commit, never to its position in a list.
//! Keep them beside the project's fetched reviews, outside the orbdata checkout.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use atlas_api::{
    MarkReview, ReviewFunction, ReviewFunctionId, ReviewMark, ReviewMarkAt, UnreadPullRequest,
};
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

/// Held from reading the store to writing it: a review's job keeps its functions while the
/// person marks one (atl-107.65).
static WRITING: Mutex<()> = Mutex::new(());

fn writing() -> MutexGuard<'static, ()> {
    WRITING.lock().unwrap_or_else(|e| e.into_inner())
}

/// `functions` as they are kept: open items still being read then are not known.
fn known(mut functions: Vec<ReviewFunction>) -> Vec<ReviewFunction> {
    for f in &mut functions {
        f.open_items_pending = false;
    }
    functions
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
    let _writing = writing();
    let mut store = read(path)?;
    store.current.retain(|(p, _)| p != pr);
    store.current.push((pr.to_string(), known(functions)));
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
    let _writing = writing();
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
    store.current.push((request.pr.clone(), known(functions)));
    write(path, &store)
}

/// A returned pull request, function, and the comment the queue shows.
pub type Returned = (String, ReviewFunctionId, String);

/// The functions returned, and the pull requests that could not be read again, for which the
/// functions are those known when it was last reviewed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReturnedWork {
    pub functions: Vec<Returned>,
    pub unread: Vec<UnreadPullRequest>,
}

/// The describe queue's one path to returned functions and their latest comments.
/// Its project is the same App the review opened, with the same configured review session store.
/// A pull request that cannot be read stops no other: its returns are told as last known, and why.
pub fn returned(project: &crate::api::App) -> Result<ReturnedWork, String> {
    let ask = project
        .review_ask(super::Of::Pull(String::new()))
        .map_err(|e| e.to_string())?;
    let root = &ask.place.root;
    let store_path = path(&ask.cache, root);
    let store = read(&store_path)?;
    let mut out = ReturnedWork::default();
    for (pr, remembered) in &store.current {
        let mut known = remembered.clone();
        apply(&store, pr, &mut known);
        if !known
            .iter()
            .any(|f| matches!(f.mark, ReviewMark::Returned { .. }))
        {
            continue;
        }
        let now = super::git::fetch(
            root,
            pr,
            &ask.cache,
            &mut |n| super::merges_into(&ask.service, root, n, &|| false),
            &mut |_| {},
            &super::git::Turn::first(&|| Ok(())),
        )
        .and_then(|sides| {
            super::pulls::functions(
                root,
                &ask.cache,
                Some(&ask.inputs.modules),
                &project.pulls_read,
                pr,
                &sides,
                &|| Ok(()),
            )
        });
        let functions = match now {
            Ok(mut functions) => {
                apply(&store, pr, &mut functions);
                functions
            }
            Err(_) if super::git::retired(root, pr).unwrap_or(false) => continue,
            Err(why) => {
                out.unread.push(UnreadPullRequest {
                    pr: pr.clone(),
                    reason: why,
                });
                known
            }
        };
        for function in functions {
            if let ReviewMark::Returned { comment } = function.mark {
                out.functions.push((pr.clone(), function.id, comment));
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
            open_items_pending: false,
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
