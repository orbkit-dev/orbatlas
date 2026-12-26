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

use super::{escalation, Io, Pass, Transport};

struct Scope {
    libraries: Vec<String>,
    members: Option<BTreeSet<FunctionId>>,
    selection: Option<atlas_api::NextFunctionSelection>,
}

impl Scope {
    fn read(source: &dyn Atlas, target: &str) -> Result<Self, String> {
        Self::read_for(source, target, Pass::Doc)
    }

    fn read_first(source: &dyn Atlas, target: &str) -> Result<Self, String> {
        Self::read_for(source, target, Pass::First)
    }

    fn read_for(source: &dyn Atlas, target: &str, pass: Pass) -> Result<Self, String> {
        let project = source
            .project(source.revision())
            .map_err(|e| e.to_string())?;
        if project.libraries.iter().any(|l| l.library == target) {
            return Ok(Self {
                libraries: vec![target.into()],
                members: None,
                selection: None,
            });
        }
        let set = target.strip_prefix("sets/").unwrap_or(target);
        let set = set.strip_suffix(".list").unwrap_or(set);
        if !project.sets.iter().any(|s| s == set) {
            // A returned library can exist only on its recorded platform, outside the
            // viewer's library list. Let the queue validate that identity too.
            let libraries = vec![target.into()];
            source
                .next_function(source.revision(), &libraries)
                .map_err(|e| e.to_string())?;
            return Ok(Self {
                libraries,
                members: None,
                selection: None,
            });
        }
        if pass == Pass::First {
            // The targeted queue owns selected-firmware availability. Listing the whole
            // set here would fail before it can report an unavailable target library.
            return Ok(Self {
                libraries: project.libraries.into_iter().map(|l| l.library).collect(),
                members: None,
                selection: Some(atlas_api::NextFunctionSelection::Set(set.into())),
            });
        }
        let list = source
            .function_list(
                source.revision(),
                &atlas_api::ListQuery {
                    set: Some(set.into()),
                    ..Default::default()
                },
            )
            .map_err(|e| e.to_string())?;
        let members: BTreeSet<_> = list
            .groups
            .into_iter()
            .flat_map(|g| g.rows)
            .map(|r| r.function)
            .collect();
        let libraries = members
            .iter()
            .map(|function| function.library.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        Ok(Self {
            libraries,
            members: Some(members),
            selection: Some(atlas_api::NextFunctionSelection::Set(set.into())),
        })
    }

    fn queue(
        &self,
        source: &dyn Atlas,
        attempted: &[ReviewFunctionId],
    ) -> Result<atlas_api::NextFunction, atlas_api::Refusal> {
        let fallback = atlas_api::NextFunctionSelection::Libraries(self.libraries.clone());
        source.next_function_selected(
            source.revision(),
            self.selection.as_ref().unwrap_or(&fallback),
            attempted,
        )
    }
}

#[derive(Default, Debug, Serialize)]
struct Report {
    model: String,
    accepted: Vec<Accepted>,
    refused: Vec<Refused>,
    escalated: Vec<Escalated>,
    skipped: Vec<NextFunctionUnavailable>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    unavailable_images: Vec<atlas_api::UnavailableImage>,
    /// Pull requests with returned functions that could not be read.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    unread_pull_requests: Vec<atlas_api::UnreadPullRequest>,
    functions: Vec<FunctionRun>,
    pull_requests: Vec<String>,
    error: Option<String>,
    worktree_refusal: Option<atlas_app::model_batch::WorktreeRefusal>,
}

impl Report {
    fn retain_unavailable_images(&mut self, images: Vec<atlas_api::UnavailableImage>) {
        self.unavailable_images.extend(images);
        self.unavailable_images.sort();
        self.unavailable_images.dedup();
    }

    fn retain_unread_pull_requests(&mut self, pulls: Vec<atlas_api::UnreadPullRequest>) {
        self.unread_pull_requests.extend(pulls);
        self.unread_pull_requests.sort();
        self.unread_pull_requests.dedup();
    }
}

#[derive(Debug, Serialize)]
struct FunctionRun {
    id: ReviewFunctionId,
    rungs: Vec<Rung>,
    failed: bool,
}

#[derive(Debug, Serialize)]
struct Rung {
    model: String,
    mode: &'static str,
    escalation: Option<Reason>,
    failure: Option<String>,
    usage: Vec<Value>,
    tool_outcome: Option<Value>,
}

impl FunctionRun {
    fn committed_run(&self, model: &str) -> atlas_api::ModelRun {
        use atlas_api::{ModelEscalation, ModelEscalationReason, SubmitRefusal};
        atlas_api::ModelRun {
            model: model.into(),
            escalations: self
                .rungs
                .iter()
                .filter_map(|rung| {
                    let reason = match rung.escalation.as_ref()? {
                        Reason::LowConfidence {
                            confidence,
                            threshold,
                        } => ModelEscalationReason::LowConfidence {
                            confidence: confidence.to_string(),
                            threshold: threshold.to_string(),
                        },
                        Reason::Refusals {
                            count,
                            last_refusal,
                        } => {
                            // Only the gate's short GUI item labels, never its free-text
                            // explanation, model-provided keys or quoted Source.
                            let items = match last_refusal {
                                SubmitRefusal::Request { .. } => vec!["submission request".into()],
                                SubmitRefusal::Items { items } => items
                                    .iter()
                                    .map(|issue| {
                                        atlas_api::words::plain(&issue.label)
                                            .chars()
                                            .filter(|c| !c.is_control())
                                            .take(120)
                                            .collect()
                                    })
                                    .collect(),
                            };
                            ModelEscalationReason::Refusals {
                                count: *count,
                                items,
                            }
                        }
                    };
                    Some(ModelEscalation {
                        model: rung.model.clone(),
                        reason,
                    })
                })
                .collect(),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(tag = "reason", rename_all = "snake_case")]
enum Reason {
    LowConfidence {
        confidence: f64,
        threshold: f64,
    },
    Refusals {
        count: usize,
        last_refusal: atlas_api::SubmitRefusal,
    },
}

#[derive(Debug, Serialize)]
struct Accepted {
    id: ReviewFunctionId,
    commit: String,
    model: String,
    usage: Value,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    excluded_files: Vec<std::path::PathBuf>,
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
    pass: Pass,
    transport: &'a dyn Transport,
    escalation_models: Vec<String>,
    confidence_threshold: f64,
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
    let documentation = if services.pass == Pass::Doc {
        documentation_queue(source, scope, report)?
    } else {
        Vec::new()
    };
    loop {
        if scope.libraries.is_empty() && scope.selection.is_none() {
            break;
        }
        let next = if services.pass == Pass::Doc {
            atlas_api::NextFunction {
                functions: documentation
                    .iter()
                    .filter(|f| !attempted.contains(&f.id))
                    .cloned()
                    .collect(),
                ..Default::default()
            }
        } else {
            scope.queue(source, &attempted).map_err(|e| e.to_string())?
        };
        report.retain_unavailable_images(next.unavailable_images);
        report.retain_unread_pull_requests(next.unread_pull_requests);
        for unavailable in next.not_answerable {
            if (scope.selection.is_some()
                || scope
                    .members
                    .as_ref()
                    .is_none_or(|members| members.contains(&unavailable.id.function)))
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
            if scope.selection.is_none()
                && scope
                    .members
                    .as_ref()
                    .is_some_and(|members| !members.contains(&id.function))
            {
                continue;
            }
            if services.pass == Pass::Doc {
                if let Err(reason) = no_stale_reasons(source, &id.function) {
                    report.skipped.push(NextFunctionUnavailable {
                        id,
                        returned: item.returned,
                        reason,
                    });
                    continue;
                }
            }
            count += 1;
            let library = &id.function.library;
            report.functions.push(FunctionRun {
                id: id.clone(),
                rungs: vec![],
                failed: true,
            });
            let run_index = report.functions.len() - 1;
            let models: Vec<_> = std::iter::once(report.model.clone())
                .chain(services.escalation_models.clone())
                .map(|model| (model, false))
                .chain(
                    services
                        .escalation
                        .as_ref()
                        .map(|c| (c.model.clone(), true)),
                )
                .collect();
            'rungs: for (rung_index, (model, tool)) in models.iter().enumerate() {
                report.functions[run_index].rungs.push(Rung {
                    model: model.clone(),
                    mode: if *tool { "tools" } else { "typed" },
                    escalation: None,
                    failure: None,
                    usage: vec![],
                    tool_outcome: None,
                });
                let session_key = (
                    library.clone(),
                    id.platform.clone(),
                    id.firmware.clone(),
                    model.clone(),
                );
                if sessions.get(&session_key).is_none_or(|s| s.batch.ended()) {
                    serial += 1;
                    let session = (services.open)(&id, serial, model)?;
                    sessions.insert(session_key.clone(), session);
                }
                let session = sessions.get_mut(&session_key).expect("session opened");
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
                    report.skipped.push(NextFunctionUnavailable {
                        id: id.clone(),
                        returned: item.returned,
                        reason:
                            "the model worktree cannot open this recorded platform and firmware"
                                .into(),
                    });
                    report.functions[run_index].rungs[rung_index].failure =
                        Some("recorded image unavailable".into());
                    continue 'functions;
                }
                let mut context =
                    match function_context(&session.app, &id, model, &accepted_this_run) {
                        Ok(context) => context,
                        Err(why) => {
                            report.functions[run_index].rungs[rung_index].failure =
                                Some(why.clone());
                            report.refused.push(Refused {
                                id: id.clone(),
                                refusal: Failure::Answer(why),
                                usage: Value::Null,
                            });
                            continue 'functions;
                        }
                    };
                if services.pass == Pass::Doc {
                    context.documentation_items = Some(super::doc::items(
                        &source
                            .steps(source.revision(), &id.function)
                            .map_err(|e| e.to_string())?
                            .steps,
                    )?);
                }
                let usage = if *tool {
                    let config = services.escalation.as_ref().expect("tool rung configured");
                    let outcome = escalation::run_pass(
                        &mut session.app,
                        &context,
                        config,
                        services.transport,
                        io,
                        services.pass,
                    );
                    let accepted = outcome.accepted;
                    let usage = serde_json::json!(outcome.usage);
                    let rung = &mut report.functions[run_index].rungs[rung_index];
                    rung.usage = outcome.usage.clone();
                    rung.failure = outcome.failure.clone();
                    rung.tool_outcome = Some(serde_json::json!(outcome));
                    if let Some(escalated) = report.escalated.iter_mut().rev().find(|e| e.id == id)
                    {
                        escalated.outcome = Some(outcome);
                    }
                    if !accepted {
                        continue 'functions;
                    }
                    usage
                } else {
                    let mut conversation =
                        super::Conversation::for_pass(context, model, services.pass);
                    let mut refusals = 0;
                    loop {
                        let mut usage = Value::Null;
                        let proposal = conversation.answer(services.transport, io, &mut usage);
                        report.functions[run_index].rungs[rung_index]
                            .usage
                            .push(usage.clone());
                        let proposal = match proposal {
                            Ok(proposal) => proposal,
                            Err(why) => {
                                report.functions[run_index].rungs[rung_index].failure =
                                    Some(why.clone());
                                report.refused.push(Refused {
                                    id: id.clone(),
                                    refusal: Failure::Answer(why),
                                    usage,
                                });
                                continue 'functions;
                            }
                        };
                        let confidence = proposal.confidence();
                        if confidence < services.confidence_threshold {
                            report.functions[run_index].rungs[rung_index].escalation =
                                Some(Reason::LowConfidence {
                                    confidence,
                                    threshold: services.confidence_threshold,
                                });
                            continue 'rungs;
                        }
                        let proposal = match conversation.convert(&session.app, proposal) {
                            Ok(proposal) => proposal,
                            Err(why) => {
                                report.functions[run_index].rungs[rung_index].failure =
                                    Some(why.clone());
                                report.refused.push(Refused {
                                    id: id.clone(),
                                    refusal: Failure::Answer(why),
                                    usage,
                                });
                                continue 'functions;
                            }
                        };
                        match session.app.submit_function(SubmitFunction {
                            against: session.app.revision(),
                            function: id.function.clone(),
                            model: model.clone(),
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
                                    report.functions[run_index].rungs[rung_index].escalation =
                                        Some(Reason::Refusals {
                                            count: refusals,
                                            last_refusal: refusal.clone(),
                                        });
                                    report.escalated.push(Escalated {
                                        id: id.clone(),
                                        refusals,
                                        last_refusal: refusal,
                                        model: models
                                            .get(rung_index + 1)
                                            .map(|(model, _)| model.clone()),
                                        outcome: None,
                                    });
                                    continue 'rungs;
                                }
                                conversation.refused(&refusal);
                            }
                            Ok(_) => break usage,
                        }
                    }
                };
                // Batch can retain a successful commit even when publication fails. Capture
                // that outcome too, then stop; never submit the same answer a second time.
                let library_end = limit.is_some_and(|n| count >= n)
                    || if services.pass == Pass::Doc {
                        !documentation.iter().any(|f| {
                            &f.id.function.library == library && !attempted.contains(&f.id)
                        })
                    } else {
                        (if scope.selection.is_some() {
                            scope.queue(source, &attempted)
                        } else {
                            source.next_function_after(
                                source.revision(),
                                std::slice::from_ref(library),
                                &attempted,
                            )
                        })
                        .map_err(|e| e.to_string())?
                        .functions
                        .is_empty()
                    };
                let before = session.batch.function_count();
                let run = report.functions[run_index].committed_run(model);
                let committed = session.batch.accepted_with_run(
                    &mut session.app,
                    &id.function,
                    library_end,
                    Some(&run),
                    services.publisher,
                    services.prs,
                );
                match committed {
                    Ok(commit) => {
                        report.functions[run_index].failed = false;
                        accepted_this_run.insert((model.clone(), id.clone()));
                        report.accepted.push(Accepted {
                            id,
                            commit: commit.commit,
                            model: model.clone(),
                            usage,
                            excluded_files: session.batch.excluded_files().to_vec(),
                        });
                    }
                    Err(why) => {
                        if session.batch.function_count() > before {
                            report.functions[run_index].failed = false;
                            let head =
                                atlas_app::commands::project::head(session.batch.worktree())?;
                            report.accepted.push(Accepted {
                                id,
                                commit: head,
                                model: model.clone(),
                                usage,
                                excluded_files: session.batch.excluded_files().to_vec(),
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
                break 'rungs;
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

/// The ordinary queue skips complete readings, which can still have deferred public
/// documentation. Read every public row of the committed reference for this pass.
fn documentation_queue(
    source: &dyn Atlas,
    scope: &Scope,
    report: &mut Report,
) -> Result<Vec<atlas_api::NextFunctionItem>, String> {
    documentation_queue_for(source, scope, report, |function| {
        source
            .steps(source.revision(), function)
            .map_err(|e| e.to_string())
            .and_then(|steps| super::doc::items(&steps.steps))
            .map(|_| ())
    })
}

/// The documentation pass may not touch a variable's or a local's reason, so with a stale one the gate would
/// refuse every answer. This reads the function's C: asked only of a function the run reaches.
fn no_stale_reasons(source: &dyn Atlas, function: &FunctionId) -> Result<(), String> {
    let reading = source
        .reading(source.revision(), function)
        .map_err(|e| e.to_string())?;
    let stale: Vec<_> = reading
        .items
        .iter()
        .filter_map(|i| Some(format!("{} ({})", i.key, i.stale.as_ref()?.status.words())))
        .collect();
    if stale.is_empty() {
        return Ok(());
    }
    Err(format!(
        "stale reading reasons in the accepted reference, which the documentation pass may not change: {}",
        stale.join(", ")
    ))
}

/// Separate documentation eligibility from enumeration and binary availability. Both must hold.
fn documentation_queue_for(
    source: &dyn Atlas,
    scope: &Scope,
    report: &mut Report,
    mut eligible: impl FnMut(&FunctionId) -> Result<(), String>,
) -> Result<Vec<atlas_api::NextFunctionItem>, String> {
    let mut queue = Vec::new();
    if scope.selection.is_some() {
        // Discovery reports unavailable members and reached images without enumerating
        // unrelated libraries. Public rows below still include complete readings.
        let discovered = scope.queue(source, &[]).map_err(|e| e.to_string())?;
        report.retain_unavailable_images(discovered.unavailable_images);
        report.retain_unread_pull_requests(discovered.unread_pull_requests);
        report.skipped.extend(discovered.not_answerable);
    }
    let project = source
        .project(source.revision())
        .map_err(|e| e.to_string())?;
    let firmware = project
        .firmware
        .ok_or("the accepted reference has no selected firmware")?;
    for library in &scope.libraries {
        let list = source
            .function_list(source.revision(), &atlas_api::ListQuery::of(library))
            .map_err(|e| e.to_string())?;
        report.retain_unavailable_images(list.unavailable_images);
        for row in list.groups.into_iter().flat_map(|g| g.rows) {
            if scope
                .members
                .as_ref()
                .is_some_and(|members| !members.contains(&row.function))
            {
                continue;
            }
            let id = ReviewFunctionId {
                platform: project.platform.clone(),
                firmware: firmware.clone(),
                function: row.function.clone(),
            };
            let availability = eligible(&row.function).and_then(|()| {
                source
                    .listing(source.revision(), &row.function)
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            });
            match availability {
                Ok(_) => queue.push(atlas_api::NextFunctionItem {
                    callers: atlas_api::CallerSummary::from_sites(
                        source.call_sites(source.revision(), &id.function),
                    ),
                    id,
                    returned: vec![],
                }),
                Err(reason) => {
                    if !report.skipped.iter().any(|f| f.id == id) {
                        report.skipped.push(NextFunctionUnavailable {
                            id,
                            returned: vec![],
                            reason,
                        });
                    }
                }
            }
        }
    }
    queue.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(queue)
}

/// Archive only committed files. No worktree or branch is changed to read the base.
struct Reference {
    path: std::path::PathBuf,
    commit: String,
}

impl Reference {
    fn read(root: &Path, base: &str) -> Result<Self, String> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        let commit = atlas_app::commands::project::branch_head(root, base)?;
        let path = loop {
            let path = std::env::temp_dir().join(format!(
                "atlas-describe-reference-{}-{}",
                std::process::id(),
                SERIAL.fetch_add(1, Ordering::Relaxed)
            ));
            match std::fs::create_dir(&path) {
                Ok(()) => break path,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.to_string()),
            }
        };
        let reference = Self { path, commit };
        atlas_app::commands::project::checkout(root, &reference.commit, &reference.path)?;
        Ok(reference)
    }
}

impl Drop for Reference {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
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

pub(super) fn project_with(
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
        let ladder = super::config::Ladder::read(p)?;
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
        let pass = Pass::read(p)?;
        let base = p.value("--base").unwrap_or("main");
        let reference = if pass == Pass::Doc {
            Some(Reference::read(root, base)?)
        } else {
            None
        };
        let source = crate::open_project(
            p,
            reference.as_ref().map_or(root, |r| r.path.as_path()),
            locator,
            Ok(settings.clone()),
        )?;
        for finding in source.findings {
            io.err(&finding);
        }
        let scope = if pass == Pass::First {
            Scope::read_first(&source.app, &p.positional[0])?
        } else {
            Scope::read(&source.app, &p.positional[0])?
        };
        let branch = p.value("--branch").expect("arguments validated");
        let email = p.value("--author-email").expect("arguments validated");
        let functions_per_batch = p
            .value("--functions-per-batch")
            .unwrap_or("50")
            .parse()
            .expect("arguments validated");
        let mut open = |id: &ReviewFunctionId, serial: usize, batch_model: &str| {
            let library = &id.function.library;
            let destination = worktrees.join(serial.to_string());
            let batch = Batch::create_at(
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
                reference.as_ref().map(|r| r.commit.as_str()),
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
            ladder.max_refusals,
            &mut Services {
                pass,
                transport,
                escalation_models: ladder.escalation_models,
                confidence_threshold: ladder.confidence_threshold,
                escalation: ladder.tool,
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
