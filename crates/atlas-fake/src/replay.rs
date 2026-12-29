//! A recording's questions, and the recording an [`Atlas`] answers them with (ATL-5.10b): what
//! `cargo xtask record` asks atlas-app over tiny.c, and what atlas-app's test holds the committed
//! recording to. Every query is asked of one Atlas at its revision; every command of a fresh one,
//! with its recorded prerequisite sequence applied first where it has one.

use atlas_api::{
    Atlas, CallAt, CheckAsk, Command, Edit, FormFor, FunctionId, Job, ListQuery, LocalId, PageId,
    StartJob, StepAt, TokenAt, TrialAsk, View,
};
use serde_json::Value;

use crate::{FamilyAsked, HeadersAsked, JobRecord, Recording};

/// Every question a recording answers, without the answers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Questions {
    pub recorded_from: String,
    pub c: Vec<FunctionId>,
    pub cards: Vec<CallAt>,
    pub menus: Vec<TokenAt>,
    pub forms: Vec<LocalId>,
    pub steps: Vec<FunctionId>,
    pub readings: Vec<FunctionId>,
    pub next_functions: Vec<Vec<String>>,
    pub next_function_runs: Vec<crate::NextFunctionRun>,
    pub selected_function_runs: Vec<crate::SelectedFunctionRun>,
    pub pages: Vec<PageId>,
    pub versions: Vec<String>,
    pub commands: Vec<Edit>,
    pub submissions: Vec<atlas_api::SubmitFunction>,
    /// atl-108.8: the commands of `commands` asked once others are applied, with those others.
    pub setups: Vec<(Edit, Vec<Edit>)>,
    pub layouts: Vec<String>,
    pub layout: Vec<String>,
    pub layout_steps: Vec<String>,
    pub proposals: Vec<(String, Option<usize>)>,
    pub module_state: Vec<String>,
    pub range_steps: Vec<(String, u64, u64)>,
    /// ATL-55.9: the ranges whole.
    pub range_details: Vec<(String, u64, u64)>,
    pub lists: Vec<ListQuery>,
    pub declarations: Vec<FunctionId>,
    pub evidence: Vec<StepAt>,
    pub fill_ins: Vec<StepAt>,
    pub carries: Vec<FunctionId>,
    pub source_forms: Vec<FormFor>,
    pub checks: Vec<CheckAsk>,
    pub constants: Vec<String>,
    pub constant_sets: Vec<(String, String)>,
    pub families: Vec<FamilyAsked>,
    pub headers: Vec<HeadersAsked>,
    pub arg_values: Vec<FunctionId>,
    pub constant_arguments: Vec<crate::Argument>,
    pub project: bool,
    pub pull_requests: bool,
    /// ATL-31: the project's progress.
    pub progress: bool,
    /// The functions with a note, in every library.
    pub notes: bool,
    /// ATL-59.26: the firmware dumps read, by directory.
    pub dumps: Vec<String>,
    pub function_pages: Vec<FunctionId>,
    pub assembly_ranges: Vec<atlas_api::AssemblyRange>,
    pub listings: Vec<FunctionId>,
    pub listing_cards: Vec<CallAt>,
    pub listing_menus: Vec<TokenAt>,
    pub follows: Vec<(View, CallAt)>,
    pub trials: Vec<TrialAsk>,
    pub globals: Vec<TokenAt>,
    /// ATL-23: the types the C names and their cards link to.
    pub types: Vec<atlas_api::TypeAt>,
    /// ATL-30: the functions whose summary card.
    pub summaries: Vec<FunctionId>,
    /// ATL-59.10: the globals whose functions that touch them, by library and address.
    pub pointer_targets: Vec<(View, TokenAt)>,
    pub pointer_accesses: Vec<atlas_api::PointerTarget>,
    pub touches: Vec<(String, u64)>,
    /// ATL-84: the functions whose call sites.
    pub call_sites: Vec<FunctionId>,
    pub data_xrefs: Vec<atlas_api::DataXrefsAsk>,
    /// ATL-103: the addresses typed into the palette, by library.
    pub functions_at: Vec<(String, u64)>,
    /// ATL-39: the unexported functions whose Name dialog.
    pub internals: Vec<FunctionId>,
    /// ATL-45: the locals whose split panel.
    pub split_panels: Vec<LocalId>,
    /// ATL-42: the images whose structures (by a function of each), and each structure's table.
    pub image_structures: Vec<FunctionId>,
    pub structure_tables: Vec<atlas_api::StructureAt>,
    /// ATL-44: the types whose size a field asks.
    pub type_sizes: Vec<atlas_api::TypeSizeAt>,
    /// ATL-12: the jobs, each started of a fresh Atlas after the commands, in order.
    pub jobs: Vec<Job>,
    /// ATL-17: the libraries whose headers, the site's paths and the functions whose address.
    pub preview_headers: Vec<String>,
    pub preview_pages: Vec<String>,
    pub preview_urls: Vec<FunctionId>,
    /// ATL-55.4: the functions whose result, and the edits whose after-preview.
    pub results: Vec<FunctionId>,
    pub edit_previews: Vec<Edit>,
    /// ATL-55.9: the edit trials.
    pub edit_trials: Vec<atlas_api::EditTrial>,
    /// ATL-55.11: the firmware comparisons, by library and by function, with the other firmware.
    pub firmware_comparisons: Vec<(String, String)>,
    pub code_comparisons: Vec<(FunctionId, String)>,
    /// ATL-55.11: the names whose NID is asked.
    pub nids: Vec<String>,
    /// ATL-85: the rows of a set of one's own asked for their refusals.
    pub value_rows: Vec<atlas_api::RowsAsk>,
    /// ATL-66.5: the functions whose side on the other platforms, and the questions asked of the
    /// project with its session on each other platform, by platform.
    pub other_sides: Vec<FunctionId>,
    /// ATL-66.8: the platform comparisons, by library and by function, with the other platform.
    pub platform_comparisons: Vec<(String, String)>,
    pub platform_codes: Vec<(FunctionId, String)>,
    /// atl-107.73: the functions whose instructions beside another platform's.
    pub code_pairs: Vec<(FunctionId, String)>,
    pub platforms: Vec<(String, Questions)>,
}

fn keys<K: Clone, V>(list: &[(K, V)]) -> Vec<K> {
    list.iter().map(|(k, _)| k.clone()).collect()
}

fn once<T: PartialEq>(v: &mut Vec<T>, x: T) {
    if !v.contains(&x) {
        v.push(x);
    }
}

impl Questions {
    /// The questions `r` answers.
    pub fn of(r: &Recording) -> Questions {
        let (f, c) = (&r.function_views, &r.code_views);
        let mut arg_values = Vec::new();
        for a in &r.arg_values {
            once(&mut arg_values, a.function.clone());
        }
        Questions {
            recorded_from: r.recorded_from.clone(),
            c: r.c.iter().map(|c| c.function.clone()).collect(),
            cards: keys(&r.cards),
            menus: keys(&r.menus),
            forms: r.forms.iter().map(|f| f.local.clone()).collect(),
            steps: r.steps.iter().map(|s| s.function.clone()).collect(),
            next_functions: keys(&r.next_functions),
            next_function_runs: keys(&r.next_function_runs),
            selected_function_runs: keys(&r.selected_function_runs),
            readings: r.readings.iter().map(|s| s.function.clone()).collect(),
            pages: r.pages.iter().map(|p| p.page.clone()).collect(),
            versions: r.versions.iter().map(|v| v.library.clone()).collect(),
            commands: keys(&r.commands),
            submissions: keys(&r.submissions),
            setups: r.setups.clone(),
            layouts: r.layouts.iter().map(|l| l.library.clone()).collect(),
            layout: r.layout.iter().map(|l| l.key.clone()).collect(),
            layout_steps: keys(&r.layout_steps),
            proposals: keys(&r.proposals),
            module_state: keys(&r.module_state),
            range_steps: keys(&r.range_steps),
            range_details: keys(&r.range_details),
            lists: keys(&f.lists),
            declarations: keys(&f.declarations),
            evidence: keys(&f.evidence),
            fill_ins: keys(&f.fill_ins),
            carries: keys(&f.carries),
            source_forms: keys(&f.source_forms),
            checks: keys(&f.checks),
            constants: r.constants.iter().map(|c| c.library.clone()).collect(),
            constant_sets: r
                .constant_sets
                .iter()
                .map(|s| (s.library.clone(), s.name.clone()))
                .collect(),
            families: keys(&r.families),
            headers: keys(&r.headers),
            arg_values,
            constant_arguments: r
                .constant_arguments
                .iter()
                .map(|d| d.row.argument.clone())
                .collect(),
            project: r.project.is_some(),
            pull_requests: r.pull_requests.is_some(),
            progress: r.progress.is_some(),
            notes: r.notes.is_some(),
            dumps: r.dumps.iter().map(|d| d.dump.clone()).collect(),
            function_pages: r
                .function_pages
                .iter()
                .map(|p| p.function.clone())
                .collect(),
            assembly_ranges: keys(&c.assembly_ranges),
            listings: keys(&c.listings),
            listing_cards: keys(&c.listing_cards),
            listing_menus: keys(&c.listing_menus),
            follows: keys(&c.follows),
            trials: keys(&c.trials),
            globals: keys(&c.globals),
            types: keys(&c.types),
            summaries: keys(&c.summaries),
            pointer_targets: keys(&c.pointer_targets),
            pointer_accesses: keys(&c.pointer_accesses),
            touches: keys(&c.touches),
            call_sites: keys(&c.call_sites),
            data_xrefs: keys(&c.data_xrefs),
            functions_at: keys(&c.functions_at),
            internals: keys(&c.internals),
            split_panels: keys(&c.split_panels),
            image_structures: keys(&r.structures.lists),
            structure_tables: keys(&r.structures.tables),
            type_sizes: keys(&r.structures.sizes),
            jobs: keys(&r.jobs),
            preview_headers: keys(&r.previews.headers),
            preview_pages: keys(&r.previews.pages),
            preview_urls: keys(&r.previews.urls),
            results: keys(&r.results),
            edit_previews: keys(&r.edit_previews),
            edit_trials: keys(&r.edit_trials),
            firmware_comparisons: keys(&r.firmware_comparisons),
            code_comparisons: keys(&r.code_comparisons),
            nids: keys(&r.nids),
            value_rows: keys(&r.value_rows),
            other_sides: keys(&r.other_sides),
            platform_comparisons: keys(&r.platform_comparisons),
            platform_codes: keys(&r.platform_codes),
            code_pairs: keys(&r.code_pairs),
            platforms: r
                .platforms
                .iter()
                .map(|(p, s)| (p.clone(), Questions::of(s)))
                .collect(),
        }
    }
}

/// A command, and its message or its refusal.
pub type Answered = (Edit, Result<String, atlas_api::Refusal>);

/// A command applied, and what it leaves unsaved (ATL-20).
pub type Unsaved = (Edit, atlas_api::Unsaved);

/// A job, and its record or its refusal (ATL-12).
pub type JobAnswered = (Job, Result<JobRecord, atlas_api::Refusal>);

/// What opens the Atlas asked: once for the queries, and again for each command.
pub type Open<'a> = &'a mut dyn FnMut() -> Result<Box<dyn Atlas>, String>;

/// The recording `open`'s Atlas answers `q` with: its queries of one ([`ask_queries`]), each
/// command of a fresh one ([`ask_commands`]).
pub fn ask(q: &Questions, open: Open) -> Result<Recording, String> {
    let a = open()?;
    let mut r = ask_queries(q, a.as_ref());
    drop(a);
    (r.commands, r.unsaved) = ask_commands(q, open)?;
    for submission in &q.submissions {
        let mut b = open()?;
        let mut ask = submission.clone();
        ask.against = b.revision();
        let preview = b.preview_submit_function(ask.clone());
        let answer = b.submit_function(ask).map(|a| a.message);
        let mut key = submission.clone();
        key.against = atlas_api::Revision(0);
        r.submission_previews.push((key.clone(), preview));
        r.submissions.push((key, answer));
    }
    // Reading is a domain computation: record its answer after edits instead of reconstructing it.
    for (edit, answer) in &r.commands {
        if answer.is_err() {
            continue;
        }
        let Some(affected) = reading_targets(edit, &r.readings) else {
            continue;
        };
        if affected.is_empty() {
            continue;
        }
        let mut b = open()?;
        for first in q
            .setups
            .iter()
            .filter(|(e, _)| e == edit)
            .flat_map(|(_, s)| s)
        {
            b.command(Command {
                against: b.revision(),
                edit: first.clone(),
            })
            .map_err(|r| format!("reading after {edit:?}: {r}"))?;
        }
        let before = reading_snapshot(b.as_ref(), &affected, edit, "before")?;
        r.readings_before.push((edit.clone(), before));
        b.command(Command {
            against: b.revision(),
            edit: edit.clone(),
        })
        .map_err(|r| format!("reading after {edit:?}: {r}"))?;
        let readings = reading_snapshot(b.as_ref(), &affected, edit, "after")?;
        r.readings_after.push((edit.clone(), readings));
    }
    r.setups = q.setups.clone();
    for (edit, _) in &q.setups {
        let mut b = open()?;
        let answer = b.command(Command {
            against: b.revision(),
            edit: edit.clone(),
        });
        let refusal = answer
            .err()
            .ok_or_else(|| format!("{edit:?} needs no setup"))?;
        r.setup_refusals.push((edit.clone(), Err(refusal)));
    }
    r.jobs = ask_jobs(q, open)?;
    // ATL-66.5: the project on each other platform, selected on a fresh Atlas of `open`'s.
    for (platform, sub) in &q.platforms {
        let mut on = || -> Result<Box<dyn Atlas>, String> {
            let mut a = open()?;
            let against = a.revision();
            a.select(atlas_api::Select {
                against,
                selection: atlas_api::Selection {
                    platform: platform.clone(),
                },
            })
            .map_err(|e| format!("{platform} not selected: {e}"))?;
            Ok(a)
        };
        r.platforms.push((platform.clone(), ask(sub, &mut on)?));
    }
    Ok(r)
}

/// Every affected reading is part of the transition. A backend failure must retain its
/// reason, never become a missing row that looks like different application semantics.
fn reading_snapshot(
    atlas: &dyn Atlas,
    affected: &[FunctionId],
    edit: &Edit,
    phase: &str,
) -> Result<Vec<atlas_api::Reading>, String> {
    affected
        .iter()
        .filter_map(|function| match atlas.reading(atlas.revision(), function) {
            Ok(reading) => Some(Ok(reading)),
            // Fake replay deliberately drops an unavailable conditional answer; the
            // contract test replays it from its recorded precondition separately.
            Err(atlas_api::Refusal::NotFound { .. }) if phase == "after" => None,
            Err(why) => Some(Err(format!(
                "reading {phase} {edit:?}, {function:?}: {why}"
            ))),
        })
        .collect()
}

/// Ask a fake's conditional reading answers from their recorded preconditions. Contract
/// tests use this beside [`ask`]: a fresh decompiler's C can differ from the initial query
/// session through callee type flow. Runtime replay must refuse such an incompatible
/// initial reading, while each recorded transition is still held to its exact answer.
pub fn ask_recorded_readings(recording: &Recording, asked: &mut Recording) -> Result<(), String> {
    asked.readings_before.clear();
    asked.readings_after.clear();
    for (edit, before) in &recording.readings_before {
        let affected = reading_targets(edit, &recording.readings).ok_or("not a reading edit")?;
        let mut fake = crate::Fake::new(recording.clone());
        for first in recording
            .setups
            .iter()
            .filter(|(e, _)| e == edit)
            .flat_map(|(_, s)| s)
        {
            fake.command(Command {
                against: fake.revision(),
                edit: first.clone(),
            })
            .map_err(|r| format!("reading setup: {r}"))?;
        }
        fake.recording
            .readings
            .retain(|r| !affected.contains(&r.function));
        fake.recording.readings.extend(before.iter().cloned());
        asked.readings_before.push((
            edit.clone(),
            reading_snapshot(&fake, &affected, edit, "before")?,
        ));
        fake.command(Command {
            against: fake.revision(),
            edit: edit.clone(),
        })
        .map_err(|r| format!("reading transition: {r}"))?;
        asked.readings_after.push((
            edit.clone(),
            reading_snapshot(&fake, &affected, edit, "after")?,
        ));
    }
    Ok(())
}

/// Which recorded answers an edit can invalidate; this computes no reading rules.
pub(crate) fn reading_targets(
    edit: &Edit,
    readings: &[atlas_api::Reading],
) -> Option<Vec<FunctionId>> {
    if let Edit::Object { function, .. } = edit {
        // Object choices live in names/, shared by every use of that object in this image.
        // Without re-resolving NIDs here, all readings touching its globals are affected.
        return Some(
            readings
                .iter()
                .filter(|r| {
                    r.function.library == function.library
                        && r.items.iter().any(|i| i.key.starts_with("global:"))
                })
                .map(|r| r.function.clone())
                .collect(),
        );
    }
    let (function, referenced) = match edit {
        Edit::Local(l) => (&l.local.function, None),
        Edit::Param { function, .. }
        | Edit::ReadingOpen { function, .. }
        | Edit::SplitLocal { function, .. }
        | Edit::Value { function, .. }
        | Edit::Returns { function, .. }
        | Edit::Arity { function, .. }
        | Edit::Variadic { function, .. }
        | Edit::NoArguments { function, .. }
        | Edit::FunctionName { function, .. }
        | Edit::Take { function, .. } => (function, None),
        Edit::Label {
            function, address, ..
        } => (function, Some(format!("function:{address:#x}"))),
        Edit::GlobalVariable { function, at, .. }
        | Edit::GlobalScalar { function, at, .. }
        | Edit::GlobalInstance { function, at, .. }
        | Edit::Global { function, at, .. } => (function, Some(format!("global:{at:#x}"))),
        _ => return None,
    };
    let affected: Vec<_> = readings
        .iter()
        .filter(|reading| {
            reading.function == *function
                || (reading.function.library == function.library
                    && referenced
                        .as_ref()
                        .is_some_and(|key| reading.items.iter().any(|i| i.key == *key)))
        })
        .map(|r| r.function.clone())
        .collect();
    Some(affected)
}

/// How long the project's progress may take to be computed for a recording.
const PROGRESS_LIMIT: std::time::Duration = std::time::Duration::from_secs(10 * 60);

/// The project's progress at `at` once nothing is computing (ATL-31): asked again until then. A
/// progress still computing past the limit is recorded as it is, which the check then shows.
pub fn settled(a: &dyn Atlas, at: atlas_api::Revision) -> Option<atlas_api::ProjectProgress> {
    let since = std::time::Instant::now();
    loop {
        let p = a.progress(at).ok()?;
        if p.computing.is_empty() || since.elapsed() > PROGRESS_LIMIT {
            return Some(p);
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// How long a job asked of a recording may run.
const JOB_LIMIT: std::time::Duration = std::time::Duration::from_secs(30 * 60);

/// The working tree reviewed (ATL-72) and the review finished: what a commit is made from.
fn reviewed(b: &mut dyn Atlas) -> Result<(), String> {
    let against = b.revision();
    let started = b
        .start_job(StartJob {
            against,
            job: Job::ReviewChanges,
        })
        .map_err(|r| format!("the working tree's review: {r}"))?;
    let since = std::time::Instant::now();
    while !started.watch.progress().state.ended() {
        if since.elapsed() > JOB_LIMIT {
            started.watch.cancel();
            return Err(format!("the working tree's review ran past {JOB_LIMIT:?}"));
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    b.finish_job(started.id)
        .map(|_| ())
        .map_err(|r| format!("the working tree's review: {r}"))
}

/// Each job of `q`, started of a fresh Atlas of `open`'s and waited for: its refusal, or its end,
/// the answer to finishing it and the project after that.
pub fn ask_jobs(q: &Questions, open: Open) -> Result<Vec<JobAnswered>, String> {
    let mut out = Vec::new();
    for job in &q.jobs {
        let mut b = open()?;
        // ATL-72: a commit is made from a review of the working tree, made first.
        if let Job::Commit { .. } = job {
            reviewed(b.as_mut())?;
        }
        let against = b.revision();
        let started = match b.start_job(StartJob {
            against,
            job: job.clone(),
        }) {
            Ok(s) => s,
            Err(r) => {
                out.push((job.clone(), Err(r)));
                continue;
            }
        };
        let since = std::time::Instant::now();
        let progress = loop {
            let p = started.watch.progress();
            if p.state.ended() {
                break p;
            }
            if since.elapsed() > JOB_LIMIT {
                started.watch.cancel();
                return Err(format!("{} ran past {JOB_LIMIT:?}", job.words()));
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        let finished = b.finish_job(started.id).map(|a| a.message);
        let finding = matches!(job, Job::Find { .. });
        let (project, project_progress) = match &finished {
            Ok(_) if finding => (None, None),
            Ok(_) => (
                b.project(b.revision()).ok(),
                settled(b.as_ref(), b.revision()),
            ),
            Err(_) => (None, None),
        };
        // ATL-51: a review finished, and each of its changes opened.
        let review = match (&finished, job) {
            (Ok(_), Job::Review { .. } | Job::ReviewChanges | Job::Commit { .. }) => b
                .review(b.revision())
                .ok()
                .map(|review| -> Result<crate::ReviewRecord, String> {
                    let at = b.revision();
                    let details = review
                        .changes
                        .iter()
                        .map(|c| (c.id, b.review_detail(at, c.id)))
                        .collect();
                    let functions = b.review_functions(at).unwrap_or_default();
                    // Ask After first: recording also holds its unaligned projection to the
                    // full answer, without teaching Fake a second review implementation.
                    let function_details = functions
                        .iter()
                        .map(|f| {
                            let after = b.review_function_after(at, &f.id);
                            let detail = b.review_function_detail(at, &f.id);
                            let expected = detail
                                .clone()
                                .map(atlas_api::ReviewDetail::without_c_alignment);
                            if after != expected {
                                return Err(format!("unaligned review differs for {:?}", f.id));
                            }
                            Ok((f.id.clone(), detail))
                        })
                        .collect::<Result<Vec<_>, String>>()?;
                    let function_callers = functions
                        .iter()
                        .map(|f| (f.id.clone(), b.review_call_sites(at, &f.id)))
                        .collect();
                    let mut marks = Vec::new();
                    if review.mine.is_none() {
                        for function in &functions {
                            for mark in [
                                atlas_api::ReviewMark::Ok,
                                atlas_api::ReviewMark::Returned {
                                    comment: "Please clarify this choice.".into(),
                                },
                                atlas_api::ReviewMark::Returned {
                                    comment: " ".into(),
                                },
                                atlas_api::ReviewMark::Unread,
                            ] {
                                let mut request = atlas_api::MarkReview {
                                    against: b.revision(),
                                    pr: review.pr.clone(),
                                    function: function.id.clone(),
                                    head: function.head.clone(),
                                    mark,
                                };
                                let answer = b.mark_review(request.clone()).map(|a| a.message);
                                request.against = atlas_api::Revision(0);
                                marks.push((request, answer));
                            }
                        }
                    }
                    let mut merges = Vec::new();
                    if review.mine.is_none() {
                        for mark in [
                            atlas_api::ReviewMark::Unread,
                            atlas_api::ReviewMark::Returned {
                                comment: "Please clarify this choice.".into(),
                            },
                            atlas_api::ReviewMark::Ok,
                        ] {
                            for function in &functions {
                                b.mark_review(atlas_api::MarkReview {
                                    against: b.revision(),
                                    pr: review.pr.clone(),
                                    function: function.id.clone(),
                                    head: function.head.clone(),
                                    mark: mark.clone(),
                                })
                                .map_err(|e| format!("setting up the recorded merge: {e}"))?;
                            }
                            let marks = b
                                .review_functions(b.revision())
                                .unwrap_or_default()
                                .into_iter()
                                .map(|f| (f.id, f.mark))
                                .collect();
                            let answer = b
                                .merge_review(atlas_api::MergeReview {
                                    against: b.revision(),
                                    pr: review.pr.clone(),
                                    head: review.head.clone(),
                                })
                                .map(|a| a.message);
                            merges.push(crate::ReviewMerge { marks, answer });
                        }
                    }
                    Ok(crate::ReviewRecord {
                        review,
                        details,
                        functions: Some(functions),
                        function_details,
                        function_callers,
                        marks,
                        merges,
                    })
                })
                .transpose()?,
            _ => None,
        };
        // ATL-59.12: what a Find finished found.
        let found = match (&finished, job) {
            (Ok(_), Job::Find { library, text }) => b
                .library_find(
                    b.revision(),
                    &atlas_api::FindAsk {
                        library: library.clone(),
                        text: text.clone(),
                    },
                )
                .ok(),
            _ => None,
        };
        out.push((
            job.clone(),
            Ok(JobRecord {
                progress,
                finished,
                project,
                project_progress,
                review,
                found,
            }),
        ));
    }
    Ok(out)
}

/// Each command of `q`, asked of a fresh Atlas of `open`'s, its setup applied first where it has
/// one (atl-108.8): its message, or its refusal; and, for each applied but a save or a discard,
/// what the whole sequence leaves unsaved (ATL-20). A setup refused is the error.
pub fn ask_commands(q: &Questions, open: Open) -> Result<(Vec<Answered>, Vec<Unsaved>), String> {
    let mut out = Vec::new();
    let mut unsaved = Vec::new();
    for edit in &q.commands {
        let mut b = open()?;
        let setup = q.setups.iter().filter(|(e, _)| e == edit);
        for first in setup.flat_map(|(_, s)| s) {
            let against = b.revision();
            b.command(Command {
                against,
                edit: first.clone(),
            })
            .map_err(|r| format!("{edit:?}'s setup {first:?} refused: {r}"))?;
        }
        let against = b.revision();
        let answer = b
            .command(Command {
                against,
                edit: edit.clone(),
            })
            .map(|applied| applied.message);
        let kept = !matches!(edit, Edit::Save { .. } | Edit::Discard);
        if kept && answer.is_ok() {
            if let Ok(left) = b.unsaved(b.revision()) {
                unsaved.push((edit.clone(), left));
            }
        }
        out.push((edit.clone(), answer));
    }
    Ok((out, unsaved))
}

/// The recording of `q`'s queries as `a` answers them at its revision, no command asked. A query
/// answered with a refusal where the recording's field holds only answers is left out, as a
/// recorder leaves it out.
pub fn ask_queries(q: &Questions, a: &dyn Atlas) -> Recording {
    let at = a.revision();
    let mut r = Recording {
        recorded_from: q.recorded_from.clone(),
        revision: Some(at),
        functions: a.functions(),
        ..Recording::default()
    };
    for f in &q.c {
        if let Ok(c) = a.function_c(at, f) {
            r.c.push(c);
        }
    }
    for k in &q.cards {
        r.cards.push((k.clone(), a.call_card(at, k)));
    }
    for k in &q.menus {
        r.menus.push((k.clone(), a.token_menu(at, k)));
    }
    for k in &q.forms {
        if let Ok(f) = a.customize_form(at, k) {
            r.forms.push(f);
        }
    }
    for k in &q.next_functions {
        r.next_functions.push((k.clone(), a.next_function(at, k)));
    }
    for k in &q.next_function_runs {
        r.next_function_runs
            .push((k.clone(), a.next_function_after(at, &k.0, &k.1)));
    }
    for k in &q.selected_function_runs {
        r.selected_function_runs
            .push((k.clone(), a.next_function_selected(at, &k.0, &k.1)));
    }

    for k in &q.readings {
        if let Ok(reading) = a.reading(at, k) {
            r.readings.push(reading);
        }
    }
    for k in &q.steps {
        if let Ok(s) = a.steps(at, k) {
            r.steps.push(s);
        }
    }
    for k in &q.pages {
        if let Ok(p) = a.manual(at, k) {
            r.pages.push(p);
        }
    }
    for k in &q.versions {
        if let Ok(v) = a.versions(at, k) {
            r.versions.push(v);
        }
    }
    for k in &q.layouts {
        if let Ok(l) = a.layouts(at, k) {
            r.layouts.push(l);
        }
    }
    for k in &q.layout {
        if let Ok(l) = a.layout(at, k) {
            r.layout.push(l);
        }
    }
    for k in &q.layout_steps {
        if let Ok(s) = a.layout_steps(at, k) {
            r.layout_steps.push((k.clone(), s));
        }
    }
    for (k, field) in &q.proposals {
        if let Ok(p) = a.layout_proposals(at, k, *field) {
            r.proposals.push(((k.clone(), *field), p));
        }
    }
    for k in &q.module_state {
        if let Ok(m) = a.module_state(at, k) {
            r.module_state.push((k.clone(), m));
        }
    }
    for (l, s, e) in &q.range_details {
        if let Ok(d) = a.range_detail(at, l, *s, *e) {
            r.range_details.push(((l.clone(), *s, *e), d));
        }
    }
    for (l, s, e) in &q.range_steps {
        if let Ok(steps) = a.range_steps(at, l, *s, *e) {
            r.range_steps.push(((l.clone(), *s, *e), steps));
        }
    }
    let v = &mut r.function_views;
    for k in &q.lists {
        v.lists.push((k.clone(), a.function_list(at, k)));
    }
    for k in &q.declarations {
        v.declarations.push((k.clone(), a.declaration(at, k)));
    }
    for k in &q.evidence {
        v.evidence.push((k.clone(), a.step_evidence(at, k)));
    }
    for k in &q.fill_ins {
        v.fill_ins.push((k.clone(), a.fill_in(at, k)));
    }
    for k in &q.carries {
        v.carries.push((k.clone(), a.carry(at, k)));
    }
    for k in &q.source_forms {
        v.source_forms.push((k.clone(), a.source_form(at, k)));
    }
    for k in &q.checks {
        v.checks.push((k.clone(), a.check_source(at, k)));
    }
    for k in &q.constants {
        if let Ok(c) = a.constants(at, k) {
            r.constants.push(c);
        }
    }
    for (l, s) in &q.constant_sets {
        if let Ok(c) = a.constant_set(at, l, s) {
            r.constant_sets.push(c);
        }
    }
    for k @ (l, family, argument) in &q.families {
        if let Ok(y) = a.constant_family(at, l, family, argument.as_ref()) {
            r.families.push((k.clone(), y));
        }
    }
    for k @ (l, tree, argument) in &q.headers {
        if let Ok(h) = a.constant_headers(at, l, tree, argument) {
            r.headers.push((k.clone(), h));
        }
    }
    for k in &q.arg_values {
        if let Ok(values) = a.arg_values(at, k) {
            r.arg_values.extend(values);
        }
    }
    for k in &q.constant_arguments {
        if let Ok(d) = a.constant_argument(at, k) {
            r.constant_arguments.push(d);
        }
    }
    if q.pull_requests {
        r.pull_requests = Some(a.pull_requests(at));
    }
    if q.project {
        r.project = a.project(at).ok();
        r.stores = r.project.iter().filter_map(|p| p.store.clone()).collect();
    }
    if q.progress {
        r.progress = settled(a, at);
    }
    if q.notes {
        r.notes = a.notes(at, None).ok();
    }
    for p in &q.dumps {
        if let Ok(d) = a.dump_at(at, p) {
            r.dumps.push(d);
        }
    }
    for k in &q.function_pages {
        if let Ok(p) = a.pages_of(at, k) {
            r.function_pages.push(p);
        }
    }
    let c = &mut r.code_views;
    for k in &q.assembly_ranges {
        c.assembly_ranges.push((k.clone(), a.assembly_range(at, k)));
    }
    for k in &q.listings {
        c.listings.push((k.clone(), a.listing(at, k)));
    }
    for k in &q.listing_cards {
        c.listing_cards.push((k.clone(), a.listing_card(at, k)));
    }
    for k in &q.listing_menus {
        c.listing_menus.push((k.clone(), a.listing_menu(at, k)));
    }
    for k @ (view, call) in &q.follows {
        c.follows.push((k.clone(), a.follow(at, *view, call)));
    }
    for k in &q.trials {
        c.trials.push((k.clone(), a.trial(at, k)));
    }
    for k in &q.globals {
        c.globals.push((k.clone(), a.global_proposal(at, k)));
    }
    for k in &q.types {
        c.types.push((k.clone(), a.type_card(at, k)));
    }
    for k in &q.summaries {
        c.summaries.push((k.clone(), a.summary(at, k)));
    }
    for k @ (view, token) in &q.pointer_targets {
        c.pointer_targets
            .push((k.clone(), a.pointer_targets(at, *view, token)));
    }
    for k in &q.pointer_accesses {
        c.pointer_accesses
            .push((k.clone(), a.pointer_accesses(at, k)));
    }
    for k @ (library, address) in &q.touches {
        c.touches
            .push((k.clone(), a.touches(at, library, *address)));
    }
    for k in &q.call_sites {
        c.call_sites.push((k.clone(), a.call_sites(at, k)));
    }
    for k in &q.data_xrefs {
        c.data_xrefs.push((k.clone(), a.data_xrefs(at, k)));
    }
    for k @ (library, address) in &q.functions_at {
        c.functions_at
            .push((k.clone(), a.function_at(at, library, *address)));
    }
    for k in &q.internals {
        c.internals.push((k.clone(), a.internal(at, k)));
    }
    for k in &q.split_panels {
        c.split_panels.push((k.clone(), a.split_panel(at, k)));
    }
    for k in &q.image_structures {
        r.structures
            .lists
            .push((k.clone(), a.image_structures(at, k)));
    }
    for k in &q.structure_tables {
        r.structures
            .tables
            .push((k.clone(), a.image_structure(at, k)));
    }
    for k in &q.type_sizes {
        r.structures
            .sizes
            .push((k.clone(), a.field_type_size(at, k)));
    }
    let p = &mut r.previews;
    for k in &q.preview_headers {
        p.headers.push((k.clone(), a.header(at, k)));
    }
    for k in &q.preview_pages {
        p.pages.push((k.clone(), a.preview_page(at, k)));
    }
    for k in &q.preview_urls {
        p.urls.push((k.clone(), a.preview_url(at, k)));
    }
    for k in &q.results {
        r.results.push((k.clone(), a.result(at, k)));
    }
    for k in &q.edit_previews {
        r.edit_previews.push((k.clone(), a.preview_edit(at, k)));
    }
    for k in &q.edit_trials {
        r.edit_trials.push((k.clone(), a.try_edits(at, k)));
    }
    for (l, fw) in &q.firmware_comparisons {
        let answer = a.firmware_comparison(at, l, fw);
        r.firmware_comparisons
            .push(((l.clone(), fw.clone()), answer));
    }
    for (f, fw) in &q.code_comparisons {
        let answer = a.code_comparison(at, f, fw);
        r.code_comparisons.push(((f.clone(), fw.clone()), answer));
    }
    for k in &q.other_sides {
        r.other_sides.push((k.clone(), a.other_sides(at, k)));
    }
    for (l, p) in &q.platform_comparisons {
        let answer = a.platform_comparison(at, l, p);
        r.platform_comparisons
            .push(((l.clone(), p.clone()), answer));
    }
    for (f, p) in &q.platform_codes {
        let answer = a.platform_code(at, f, p);
        r.platform_codes.push(((f.clone(), p.clone()), answer));
    }
    for (f, p) in &q.code_pairs {
        let answer = a.code_pairs(at, f, p);
        r.code_pairs.push(((f.clone(), p.clone()), answer));
    }
    for n in &q.nids {
        if let Ok(nid) = a.nid_of(at, n) {
            r.nids.push((n.clone(), nid));
        }
    }
    for k in &q.value_rows {
        r.value_rows.push((k.clone(), a.value_rows(at, k)));
    }
    r
}

/// Where two recordings answer differently, field by field, as their JSON; empty where they
/// answer alike.
pub fn differences(a: &Recording, b: &Recording) -> Vec<String> {
    let (Ok(Value::Object(a)), Ok(Value::Object(b))) =
        (serde_json::to_value(a), serde_json::to_value(b))
    else {
        return vec!["a recording does not serialise".into()];
    };
    let mut out = Vec::new();
    for (key, x) in &a {
        let y = b.get(key).unwrap_or(&Value::Null);
        if x == y {
            continue;
        }
        match (x, y) {
            (Value::Array(xs), Value::Array(ys)) => {
                for (i, (p, q)) in xs.iter().zip(ys).enumerate() {
                    if p != q {
                        out.push(format!("{key}[{i}]: {p} ≠ {q}"));
                    }
                }
                if xs.len() != ys.len() {
                    out.push(format!("{key}: {} answers ≠ {}", xs.len(), ys.len()));
                }
            }
            (Value::Object(xs), Value::Object(ys)) => {
                for (k, p) in xs {
                    let q = ys.get(k).unwrap_or(&Value::Null);
                    if p != q {
                        out.push(format!("{key}.{k}: {p} ≠ {q}"));
                    }
                }
            }
            _ => out.push(format!("{key}: {x} ≠ {y}")),
        }
    }
    // Optional answer collections disappear from JSON when empty. Losing the entire
    // collection must be caught just as losing one answer from a nonempty collection is.
    for (key, y) in &b {
        if !a.contains_key(key) {
            out.push(format!("{key}: null ≠ {y}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Fake;

    #[test]
    fn a_fake_asked_its_own_questions_answers_its_own_recording() {
        let r = crate::Fake::tiny().recording().clone();
        let q = Questions::of(&r);
        let base = r.clone();
        let mut open =
            || -> Result<Box<dyn Atlas>, String> { Ok(Box::new(Fake::new(base.clone()))) };
        let mut asked = ask(&q, &mut open).expect("asked");
        ask_recorded_readings(&r, &mut asked).expect("conditional readings");
        assert_eq!(differences(&r, &asked), Vec::<String>::new());
        // Control: one answer perturbed is found, and only it.
        let mut other = r.clone();
        other.versions[0].bar.push_str(" (perturbed)");
        let d = differences(&other, &asked);
        assert_eq!(d.len(), 1, "{d:?}");
        assert!(d[0].starts_with("versions[0]"), "{d:?}");
        let mut other = r.clone();
        other.setup_refusals.clear();
        assert!(differences(&other, &asked)
            .iter()
            .any(|d| d.starts_with("setup_refusals")));
    }

    /// atl-108.8: a command with a setup is asked once its setup is applied, so a setup the Atlas
    /// refuses is the error. The control: the same command without the setup is answered.
    #[test]
    fn a_command_is_asked_once_its_setup_is_applied() {
        let r = Fake::tiny().recording().clone();
        let (edit, answer) = r
            .commands
            .iter()
            .find(|(_, a)| a.is_ok())
            .cloned()
            .expect("an applied command");
        let unrecorded = Edit::Note {
            function: FunctionId::base("libSceTiny", "no such function"),
            text: "never recorded".into(),
        };
        let q = Questions {
            commands: vec![edit.clone()],
            setups: vec![(edit.clone(), vec![unrecorded])],
            ..Questions::default()
        };
        let mut open = || -> Result<Box<dyn Atlas>, String> { Ok(Box::new(Fake::new(r.clone()))) };
        let e = ask_commands(&q, &mut open).expect_err("its setup is refused");
        assert!(e.contains("setup"), "{e}");
        let alone = Questions {
            setups: Vec::new(),
            ..q
        };
        let (answers, _) = ask_commands(&alone, &mut open).expect("asked");
        assert_eq!(answers, vec![(edit, answer)]);
    }

    #[test]
    fn setup_sequences_replace_their_prerequisites_unsaved_state() {
        let r = Fake::tiny().recording().clone();
        assert_eq!(r.setups.len(), 2, "SEE ALSO and make/retype are recorded");
        let apply = |fake: &mut Fake, edit: &Edit| {
            fake.command(Command {
                against: fake.revision(),
                edit: edit.clone(),
            })
        };
        for (edit, setup) in &r.setups {
            let mut fake = Fake::new(r.clone());
            let pristine = fake.revision();
            let refusal = apply(&mut fake, edit).expect_err("a missing prerequisite is refused");
            assert!(matches!(refusal, atlas_api::Refusal::Refused { .. }));
            assert_eq!(fake.revision(), pristine);
            assert!(fake.unsaved(pristine).expect("answered").is_empty());
            for first in setup {
                apply(&mut fake, first).expect("setup applied");
            }
            let before = fake.unsaved(fake.revision()).expect("setup unsaved");
            apply(&mut fake, edit).expect("the prerequisite enables the command");
            let expected = &r
                .unsaved
                .iter()
                .find(|(e, _)| e == edit)
                .expect("the sequence's unsaved answer")
                .1;
            assert_eq!(
                &fake.unsaved(fake.revision()).expect("sequence unsaved"),
                expected
            );
            if matches!(edit, Edit::SeeAlso { .. }) {
                assert!(!before.is_empty());
                assert!(
                    expected.is_empty(),
                    "removing the added page cancels the edit"
                );
                assert_eq!(fake.unsaved(fake.revision()).expect("answered").edits(), 0);
            }
            apply(&mut fake, &Edit::Undo).expect("undo the command");
            assert_eq!(fake.unsaved(fake.revision()).expect("answered"), before);
            apply(&mut fake, &Edit::Redo).expect("redo the command");
            assert_eq!(&fake.unsaved(fake.revision()).expect("answered"), expected);
            if matches!(edit, Edit::SeeAlso { .. }) {
                let at = fake.revision();
                assert_eq!(apply(&mut fake, edit), Err(refusal.clone()));
                assert_eq!(fake.revision(), at, "the page is no longer listed");
            }
            apply(&mut fake, &Edit::Discard).expect("discard the sequence");
            let at = fake.revision();
            assert_eq!(apply(&mut fake, edit), Err(refusal.clone()));
            assert_eq!(fake.revision(), at);

            // An unrelated change survives replacement of the setup's contribution.
            let (note, left) = r
                .unsaved
                .iter()
                .find(|(e, u)| matches!(e, Edit::Note { .. }) && !u.is_empty())
                .expect("a note with an unsaved answer");
            let mut fake = Fake::new(r.clone());
            apply(&mut fake, note).expect("note applied");
            for first in setup {
                apply(&mut fake, first).expect("setup applied");
            }
            apply(&mut fake, edit).expect("sequence applied");
            let mut combined = left.clone();
            combined.merge(expected);
            assert_eq!(fake.unsaved(fake.revision()).expect("answered"), combined);

            // Controls: every sequence must have both answers; a missing unsaved answer also
            // makes the query fail instead of silently keeping the prerequisite's count.
            let mut missing = r.clone();
            missing.unsaved.retain(|(e, _)| e != edit);
            let mut fake = Fake::new(missing);
            assert!(fake
                .gaps()
                .contains(&format!("no unsaved answer to a {} command", edit.family())));
            for first in setup {
                apply(&mut fake, first).expect("setup applied");
            }
            apply(&mut fake, edit).expect("applied");
            assert!(matches!(
                fake.unsaved(fake.revision()),
                Err(atlas_api::Refusal::NotFound { .. })
            ));
            let mut missing = r.clone();
            missing.setup_refusals.retain(|(e, _)| e != edit);
            assert!(Fake::new(missing).gaps().contains(&format!(
                "no refusal without setup for a {} command",
                edit.family()
            )));
        }
    }
}

#[cfg(test)]
mod reading_snapshot_tests {
    use super::*;

    #[test]
    fn transition_reading_failures_keep_the_function_phase_and_reason_with_missing_answer_control()
    {
        let fake = crate::Fake::tiny();
        let reading = fake.recording().readings.first().unwrap().clone();
        let functions = vec![reading.function.clone()];
        let edit = Edit::ReadingOpen {
            function: reading.function.clone(),
            item: "synthetic:item".into(),
            reason: Some("Synthetic follow-up".into()),
            source: atlas_api::Source::Reading {
                corpus: None,
                image: reading.image.clone(),
                at: "0x0".into(),
            },
        };
        assert_eq!(
            reading_snapshot(&fake, &functions, &edit, "before").unwrap(),
            vec![reading]
        );
        let mut missing = fake.recording().clone();
        missing.readings.clear();
        let missing = crate::Fake::new(missing);
        let refusal = missing
            .reading(missing.revision(), &functions[0])
            .unwrap_err()
            .to_string();
        assert!(reading_snapshot(&missing, &functions, &edit, "after")
            .unwrap()
            .is_empty());
        let why = reading_snapshot(&missing, &functions, &edit, "before").unwrap_err();
        assert!(why.contains("reading before"), "{why}");
        assert!(why.contains(&functions[0].function), "{why}");
        assert!(why.contains(&refusal), "{why}");
    }
}
