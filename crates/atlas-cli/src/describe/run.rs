// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Run coordination only. The queue, submission and commit gates own their decisions.
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use atlas_api::{Atlas, FunctionId, NextFunctionUnavailable, ReviewFunctionId, SubmitFunction};
use atlas_app::api::App;
use atlas_app::model_batch::{Batch, Config, Publisher, PullRequests};
use serde::Serialize;
use serde_json::Value;

use super::{escalation, Io, Transport};

const DEFAULT_MAX_REFUSALS: &str = "3";

struct Scope {
    libraries: Vec<String>,
    members: Option<BTreeSet<FunctionId>>,
}

impl Scope {
    fn read(source: &dyn Atlas, target: &str) -> Result<Self, String> {
        let project = source
            .project(source.revision())
            .map_err(|e| e.to_string())?;
        if project.libraries.iter().any(|l| l.library == target) {
            return Ok(Self {
                libraries: vec![target.into()],
                members: None,
            });
        }
        if !project.sets.iter().any(|s| s == target) {
            // A returned library can exist only on its recorded platform, outside the
            // viewer's library list. Let the queue validate that identity too.
            let libraries = vec![target.into()];
            source
                .next_function(source.revision(), &libraries)
                .map_err(|e| e.to_string())?;
            return Ok(Self {
                libraries,
                members: None,
            });
        }
        let list = source
            .function_list(
                source.revision(),
                &atlas_api::ListQuery {
                    set: Some(target.into()),
                    ..Default::default()
                },
            )
            .map_err(|e| e.to_string())?;
        if !list.unmeasured.is_empty() {
            return Err(format!(
                "set has unmeasured members: {}",
                list.unmeasured.join(", ")
            ));
        }
        let members: BTreeSet<_> = list
            .groups
            .into_iter()
            .flat_map(|g| g.rows)
            .map(|r| r.function)
            .collect();
        let libraries = members
            .iter()
            .map(|f| f.library.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        Ok(Self {
            libraries,
            members: Some(members),
        })
    }
}

#[derive(Default, Debug, Serialize)]
struct Report {
    model: String,
    accepted: Vec<Accepted>,
    refused: Vec<Refused>,
    escalated: Vec<Escalated>,
    skipped: Vec<NextFunctionUnavailable>,
    pull_requests: Vec<String>,
    error: Option<String>,
    worktree_refusal: Option<atlas_app::model_batch::WorktreeRefusal>,
}

#[derive(Debug, Serialize)]
struct Accepted {
    id: ReviewFunctionId,
    commit: String,
    model: String,
    usage: Value,
}

#[derive(Debug, Serialize)]
struct Refused {
    id: ReviewFunctionId,
    refusal: Failure,
    usage: Value,
}

#[derive(Debug, Serialize)]
struct Escalated {
    id: ReviewFunctionId,
    refusals: usize,
    last_refusal: atlas_api::SubmitRefusal,
    model: Option<String>,
    outcome: Option<escalation::Outcome>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "stage", content = "detail", rename_all = "snake_case")]
enum Failure {
    Answer(String),
    Submission(atlas_api::SubmitRefusal),
    Persistence(String),
}

struct Session {
    app: App,
    batch: Batch,
}

struct Services<'a> {
    transport: &'a dyn Transport,
    escalation: Option<escalation::Config>,
    open: &'a mut dyn FnMut(&ReviewFunctionId, usize, &str) -> Result<Session, String>,
    publisher: &'a mut dyn Publisher,
    prs: &'a mut dyn PullRequests,
}

fn drive(
    source: &dyn Atlas,
    scope: &Scope,
    limit: Option<usize>,
    max_refusals: std::num::NonZeroUsize,
    services: &mut Services<'_>,
    report: &mut Report,
    io: &mut Io<'_>,
) -> Result<(), String> {
    let mut attempted = Vec::new();
    let mut sessions = BTreeMap::<(String, String, String, String), Session>::new();
    let mut serial = 0;
    let mut count = 0;
    let mut accepted_this_run = BTreeSet::new();
    loop {
        if scope.libraries.is_empty() {
            break;
        }
        let next = source
            .next_function_after(source.revision(), &scope.libraries, &attempted)
            .map_err(|e| e.to_string())?;
        for unavailable in next.not_answerable {
            if scope
                .members
                .as_ref()
                .is_none_or(|members| members.contains(&unavailable.id.function))
                && !report.skipped.iter().any(|f| f.id == unavailable.id)
            {
                report.skipped.push(unavailable);
            }
        }
        if next.functions.is_empty() || limit.is_some_and(|n| count >= n) {
            break;
        }
        'functions: for item in next.functions {
            if limit.is_some_and(|n| count >= n) {
                break;
            }
            let id = item.id;
            if attempted.contains(&id) {
                return Err("next_function repeated an attempted identity".into());
            }
            attempted.push(id.clone());
            if scope
                .members
                .as_ref()
                .is_some_and(|members| !members.contains(&id.function))
            {
                continue;
            }
            count += 1;
            let library = &id.function.library;
            let session_key = (
                library.clone(),
                id.platform.clone(),
                id.firmware.clone(),
                report.model.clone(),
            );
            if sessions.get(&session_key).is_none_or(|s| s.batch.ended()) {
                serial += 1;
                let session = (services.open)(&id, serial, &report.model)?;
                sessions.insert(session_key.clone(), session);
            }
            let session = sessions.get_mut(&session_key).expect("session opened");
            if let Err(refusal) = atlas_app::model_batch::prepare_worktree(session.batch.worktree())
            {
                let why = refusal.to_string();
                report.worktree_refusal = Some(refusal);
                return Err(why);
            }
            // Never silently read a returned function in the viewer's different image.
            if session
                .app
                .submitted_function(&id.function)
                .map_err(|e| e.to_string())?
                != id
            {
                report.skipped.push(NextFunctionUnavailable {
                    id,
                    returned: item.returned,
                    reason: "the model worktree cannot open this recorded platform and firmware"
                        .into(),
                });
                continue;
            }
            let conversation =
                function_context(&session.app, &id, &report.model, &accepted_this_run)
                    .map(|context| super::Conversation::new(context, &report.model));
            let mut conversation = match conversation {
                Ok(conversation) => conversation,
                Err(why) => {
                    report.refused.push(Refused {
                        id,
                        refusal: Failure::Answer(why),
                        usage: Value::Null,
                    });
                    continue;
                }
            };
            let mut refusals = 0;
            let usage = loop {
                let mut usage = Value::Null;
                let proposal = match conversation.proposal(services.transport, io, &mut usage) {
                    Ok(proposal) => proposal,
                    Err(why) => {
                        report.refused.push(Refused {
                            id,
                            refusal: Failure::Answer(why),
                            usage,
                        });
                        continue 'functions;
                    }
                };
                match session.app.submit_function(SubmitFunction {
                    against: session.app.revision(),
                    function: id.function.clone(),
                    model: report.model.clone(),
                    batch: proposal.batch,
                }) {
                    Err(refusal) => {
                        refusals += 1;
                        report.refused.push(Refused {
                            id: id.clone(),
                            refusal: Failure::Submission(refusal.clone()),
                            usage,
                        });
                        if refusals >= max_refusals.get() {
                            report.escalated.push(Escalated {
                                id: id.clone(),
                                refusals,
                                last_refusal: refusal,
                                model: services.escalation.as_ref().map(|c| c.model.clone()),
                                outcome: None,
                            });
                            break None;
                        }
                        conversation.refused(&refusal);
                    }
                    Ok(_) => break Some(usage),
                }
            };
            let (session, model, usage) = if let Some(usage) = usage {
                (session, report.model.clone(), usage)
            } else {
                let Some(config) = &services.escalation else {
                    continue;
                };
                let key = (
                    library.clone(),
                    id.platform.clone(),
                    id.firmware.clone(),
                    config.model.clone(),
                );
                if sessions.get(&key).is_none_or(|s| s.batch.ended()) {
                    serial += 1;
                    let session = (services.open)(&id, serial, &config.model)?;
                    sessions.insert(key.clone(), session);
                }
                let session = sessions.get_mut(&key).expect("escalation session opened");
                if let Err(refusal) =
                    atlas_app::model_batch::prepare_worktree(session.batch.worktree())
                {
                    let why = refusal.to_string();
                    report.worktree_refusal = Some(refusal);
                    return Err(why);
                }
                if session
                    .app
                    .submitted_function(&id.function)
                    .map_err(|e| e.to_string())?
                    != id
                {
                    return Err("escalation worktree cannot open this recorded image".into());
                }
                let context =
                    function_context(&session.app, &id, &config.model, &accepted_this_run)?;
                let outcome =
                    escalation::run(&mut session.app, &context, config, services.transport, io);
                let accepted = outcome.accepted;
                let usage = serde_json::json!(outcome.usage);
                report
                    .escalated
                    .last_mut()
                    .expect("escalation recorded")
                    .outcome = Some(outcome);
                if !accepted {
                    continue;
                }
                (session, config.model.clone(), usage)
            };
            // Batch can retain a successful commit even when publication fails. Capture
            // that outcome too, then stop; never submit the same answer a second time.
            let library_end = limit.is_some_and(|n| count >= n)
                || source
                    .next_function_after(
                        source.revision(),
                        std::slice::from_ref(library),
                        &attempted,
                    )
                    .map_err(|e| e.to_string())?
                    .functions
                    .is_empty();
            let before = session.batch.function_count();
            let committed = session.batch.accepted(
                &mut session.app,
                &id.function,
                library_end,
                services.publisher,
                services.prs,
            );
            match committed {
                Ok(commit) => {
                    accepted_this_run.insert((model.clone(), id.clone()));
                    report.accepted.push(Accepted {
                        id,
                        commit: commit.commit,
                        model,
                        usage,
                    });
                }
                Err(why) => {
                    if session.batch.function_count() > before {
                        let head = atlas_app::commands::project::head(session.batch.worktree())?;
                        report.accepted.push(Accepted {
                            id,
                            commit: head,
                            model,
                            usage,
                        });
                    } else {
                        report.refused.push(Refused {
                            id,
                            refusal: Failure::Persistence(why.clone()),
                            usage,
                        });
                    }
                    return Err(why);
                }
            }
            if let Some(url) = session.batch.pull_request() {
                report.pull_requests.push(url.into());
            }
        }
    }
    for session in sessions.values_mut() {
        if let Some(url) = session.batch.finish(services.publisher, services.prs)? {
            if !report.pull_requests.contains(&url) {
                report.pull_requests.push(url);
            }
        }
    }
    Ok(())
}

/// Reuse the value-only callee projection and its unreviewed-run marker in both
/// conversation modes. A different model's branch is a separate context.
fn function_context(
    app: &App,
    id: &ReviewFunctionId,
    model: &str,
    accepted: &BTreeSet<(String, ReviewFunctionId)>,
) -> Result<super::Context, String> {
    let mut context = super::context(app, &id.function)?;
    for callee in &mut context.accepted_callees {
        let function: FunctionId = serde_json::from_value(callee["function"].clone())
            .expect("context callee has a function identity");
        if accepted.contains(&(
            model.into(),
            ReviewFunctionId {
                platform: id.platform.clone(),
                firmware: id.firmware.clone(),
                function,
            },
        )) {
            callee["review"] = serde_json::json!({
                "origin":"model", "model":model, "from_this_run":true, "reviewed":false
            });
        }
    }
    Ok(context)
}

pub(super) fn project(
    p: &crate::args::Parsed,
    model: &str,
    transport: &dyn Transport,
    io: &mut Io<'_>,
) -> Result<(), String> {
    let locator = atlas_app::commands::Locator::from_process();
    let settings = atlas_app::settings::Settings::located().map_err(|e| e.to_string())?;
    project_with(p, model, transport, io, &locator, settings)
}

fn project_with(
    p: &crate::args::Parsed,
    model: &str,
    transport: &dyn Transport,
    io: &mut Io<'_>,
    locator: &atlas_app::commands::Locator,
    settings: atlas_app::settings::Settings,
) -> Result<(), String> {
    let mut report = Report {
        model: model.into(),
        ..Default::default()
    };
    let result = (|| {
        let worktrees = Path::new(p.value("--worktree").expect("arguments validated"));
        // Enumerate the entire previous run before opening any new batch. An existing first
        // branch can refuse creation; it must not prevent recovery of a later batch's journal.
        let entries = match std::fs::read_dir(worktrees) {
            Ok(entries) => Some(entries),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("{}: {e}", worktrees.display())),
        };
        let mut existing = Vec::new();
        for entry in entries.into_iter().flatten() {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.join(".git").exists() {
                existing.push(path);
            }
        }
        existing.sort();
        for path in existing {
            if let Err(refusal) = atlas_app::model_batch::prepare_worktree(&path) {
                let why = refusal.to_string();
                report.worktree_refusal = Some(refusal);
                return Err(why);
            }
        }
        let root = Path::new(p.value("--project").unwrap_or("."));
        let source =
            atlas_app::commands::project::open_read_only(root, locator, Ok(settings.clone()))?;
        for finding in source.findings {
            io.err(&finding);
        }
        let scope = Scope::read(&source.app, &p.positional[0])?;
        let branch = p.value("--branch").expect("arguments validated");
        let base = p.value("--base").unwrap_or("main");
        let email = p.value("--author-email").expect("arguments validated");
        let functions_per_batch = p
            .value("--functions-per-batch")
            .unwrap_or("50")
            .parse()
            .expect("arguments validated");
        let mut open = |id: &ReviewFunctionId, serial: usize, batch_model: &str| {
            let library = &id.function.library;
            let destination = worktrees.join(serial.to_string());
            let batch = Batch::create(
                root,
                &destination,
                Config {
                    model: batch_model.into(),
                    author_email: email.into(),
                    branch: format!("{branch}/{serial}"),
                    base: base.into(),
                    library: library.clone(),
                    functions_per_batch,
                },
            )?;
            // Read-only opening disables persistent caches, not the ordinary edit gate. All writes
            // below are explicit submission/save/commit operations in this new data worktree.
            let app = atlas_app::commands::project::open_description(
                batch.worktree(),
                id,
                locator,
                Ok(settings.clone()),
            )?
            .app;
            Ok(Session { app, batch })
        };
        let mut publisher = atlas_app::model_batch::GitPublisher {
            remote: p.value("--remote").expect("arguments validated").into(),
        };
        let mut prs = atlas_app::model_batch::GhPullRequests;
        drive(
            &source.app,
            &scope,
            p.value("--limit")
                .map(|n| n.parse().expect("arguments validated")),
            p.value("--max-refusals")
                .unwrap_or(DEFAULT_MAX_REFUSALS)
                .parse()
                .expect("arguments validated"),
            &mut Services {
                transport,
                escalation: p.value("--escalate-with").map(|model| escalation::Config {
                    model: model.into(),
                    max_tool_calls: p
                        .value("--max-tool-calls")
                        .unwrap_or(escalation::DEFAULT_MAX_TOOL_CALLS)
                        .parse()
                        .expect("arguments validated"),
                    max_refusals: p
                        .value("--escalation-max-refusals")
                        .unwrap_or(DEFAULT_MAX_REFUSALS)
                        .parse()
                        .expect("arguments validated"),
                    writable: true,
                }),
                open: &mut open,
                publisher: &mut publisher,
                prs: &mut prs,
            },
            &mut report,
            io,
        )
    })();
    report.error = result.as_ref().err().cloned();
    serde_json::to_writer_pretty(&mut *io.out, &report)
        .map_err(|_| "could not write run report")?;
    std::io::Write::write_all(io.out, b"\n").map_err(|_| "could not write run report")?;
    result
}

#[cfg(test)]
mod tests;
