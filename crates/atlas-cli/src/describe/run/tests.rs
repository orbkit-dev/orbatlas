use std::cell::RefCell;
use std::path::{Path, PathBuf};

use atlas_api::SubmitRefusal;
use atlas_app::tiny;
use atlas_testkit::{git, sce, temp::TempDir};
use serde_json::json;

use super::*;

fn git_at(root: &Path, args: &[&str]) -> String {
    let out = git::git().arg("-C").arg(root).args(args).output().unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().into()
}

struct Fixture {
    dir: TempDir,
    source: App,
    settings: atlas_app::settings::Settings,
}

#[test]
fn stale_external_save_is_reported_but_only_annotations_commit_with_clean_control() {
    let mut annotation_diff = None;
    for stale in [false, true] {
        let fixture = Fixture::new();
        let root = fixture.dir.path().join(tiny::REPO);
        let (mut out, mut err) = (Vec::new(), Vec::new());
        assert_eq!(
            atlas_app::commands::external::freebsd_man(
                &atlas_app::commands::external::FreebsdMan {
                    out: Some(root.join("external/freebsd-man")),
                    names: Some(root.join("names")),
                    measured: Some(root.join("measured/ps4")),
                    external: Some(root.join("external/ps4libdoc")),
                    check: false,
                },
                &fixture.settings,
                &mut Io {
                    out: &mut out,
                    err: &mut err
                },
            ),
            0,
            "{}",
            String::from_utf8_lossy(&err)
        );
        if stale {
            std::fs::write(
                root.join("external/freebsd-man/README.md"),
                "Stale synthetic README.\n",
            )
            .unwrap();
            std::fs::remove_file(root.join("external/freebsd-man/LICENSE-FreeBSD")).unwrap();
        }
        git_at(&root, &["add", "external"]);
        git_at(
            &root,
            &[
                "commit",
                "--allow-empty",
                "-m",
                "Synthetic external baseline",
            ],
        );
        let (scope, id, answer) = retries::target(&fixture);
        let transport = retries::Corrections::new([answer]);
        let (report, paths) =
            execute_with_transport(&fixture, &scope, &transport, Some(1), 1.try_into().unwrap());
        assert!(report.error.is_none(), "{report:#?}");
        assert_eq!(report.accepted.len(), 1, "{report:#?}");
        let accepted = &report.accepted[0];
        assert_eq!(accepted.id, id);
        let path = paths.last().unwrap();
        assert_eq!(
            git_at(
                path,
                &["show", "--format=", "--name-only", &accepted.commit]
            ),
            "annotations/ps4/11.00/libSceTiny.yaml"
        );
        assert!(git_at(path, &["diff", "fixture-base", "HEAD", "--", "external"]).is_empty());
        assert!(git_at(path, &["status", "--porcelain"]).is_empty());
        let diff = git_at(path, &["show", "--format=", &accepted.commit]);
        if let Some(clean) = &annotation_diff {
            assert_eq!(
                &diff, clean,
                "stale external data must not change the function edit"
            );
        } else {
            annotation_diff = Some(diff);
        }
        let serialized = serde_json::to_value(accepted).unwrap();
        if stale {
            assert_eq!(
                serialized["excluded_files"],
                json!([
                    "external/freebsd-man/LICENSE-FreeBSD",
                    "external/freebsd-man/README.md",
                ])
            );
            assert_eq!(
                std::fs::read_to_string(path.join("external/freebsd-man/README.md")).unwrap(),
                "Stale synthetic README.\n"
            );
            assert!(!path.join("external/freebsd-man/LICENSE-FreeBSD").exists());
        } else {
            assert!(serialized.get("excluded_files").is_none(), "{serialized}");
        }
    }
}

impl Fixture {
    fn new() -> Self {
        Self::with(&[], &[])
    }
    /// Over tiny built with more flags, and the exports they add.
    fn with(more: &[&str], exports: &[&'static str]) -> Self {
        let dir = TempDir::new().unwrap();
        let out = dir.path().join("build");
        let (mut flags, mut also) = tiny::flags();
        flags.extend(more.iter().map(|f| f.to_string()));
        also.extend(exports);
        let flags: Vec<_> = flags.iter().map(String::as_str).collect();
        let apart = out.join("unmeasured");
        let modules = tiny::Modules {
            copy: None,
            shells: vec![],
            ps5: None,
            tiny: sce::build_exporting(&out, &flags, &also).unwrap(),
            caller: sce::build_caller(&out).unwrap(),
            unmeasured: sce::build_exporting_as(&apart, &[], &[], tiny::TINY_UNMEASURED).unwrap(),
            outer: sce::build_caller_as(&apart, tiny::TINY_OUTER, tiny::TINY_UNMEASURED).unwrap(),
        };
        let mut settings = atlas_app::settings::Settings::located().unwrap();
        tiny::build(dir.path(), &modules, &settings).unwrap();
        settings.sce_symbols.dir = dir.path().join("sce-symbols");
        let root = dir.path().join(tiny::REPO);
        git_at(&root, &["init", "-b", "fixture-base"]);
        for (key, value) in [
            ("user.name", "Synthetic Owner"),
            ("user.email", "owner@example.invalid"),
            ("commit.gpgsign", "false"),
        ] {
            git_at(&root, &["config", key, value]);
        }
        git_at(&root, &["add", "."]);
        git_at(&root, &["commit", "-m", "Synthetic tiny project"]);
        let source = tiny::open(dir.path(), &settings).unwrap();
        Self {
            dir,
            source,
            settings,
        }
    }

    fn open(&self, id: &ReviewFunctionId, serial: usize) -> Result<Session, String> {
        self.open_model(id, serial, "synthetic/model")
    }

    fn open_model(
        &self,
        id: &ReviewFunctionId,
        serial: usize,
        model: &str,
    ) -> Result<Session, String> {
        let root = self.dir.path().join(tiny::REPO);
        let batch = Batch::create(
            &root,
            &self.dir.path().join(format!("model-{serial}")),
            Config {
                model: model.into(),
                author_email: "model@example.invalid".into(),
                branch: format!("models/scripted-{serial}"),
                base: "fixture-base".into(),
                library: id.function.library.clone(),
                functions_per_batch: 50.try_into().unwrap(),
            },
        )?;
        let app = self.app_at(batch.worktree(), id, serial)?;
        Ok(Session { app, batch })
    }

    fn app_at(&self, root: &Path, id: &ReviewFunctionId, serial: usize) -> Result<App, String> {
        let mut inputs = tiny::inputs(&self.settings);
        inputs.root = root.into();
        inputs.platform = Some(id.platform.clone());
        inputs.firmware = Some(id.firmware.clone());
        inputs.modules = self.dir.path().join("store");
        inputs.corpora = Some(inputs.modules.clone());
        inputs.freebsd_pages = vec![
            (self.dir.path().join("freebsd"), tiny::TINY_TREE.into()),
            (
                self.dir.path().join("freebsd-older"),
                tiny::TINY_OLDER_TREE.into(),
            ),
        ];
        inputs.c_cache = None;
        inputs.xrefs_cache = None;
        inputs.review_cache = Some(self.dir.path().join(format!("review-{serial}")));
        let home = self.dir.path().join("git-home").display().to_string();
        inputs.git_env = vec![
            ("HOME".into(), home.clone()),
            ("XDG_CONFIG_HOME".into(), home),
            ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
        ];
        let app = App::open(
            inputs,
            Some(self.dir.path().join("store")),
            &id.function.library,
            "scripted",
        )?;
        Ok(app)
    }

    fn script(&self, scope: &Scope) -> Vec<(ReviewFunctionId, Value)> {
        let mut attempted = Vec::new();
        let mut script = Vec::new();
        loop {
            let next = scope.queue(&self.source, &attempted).unwrap();
            if next.functions.is_empty() {
                break;
            }
            for f in next.functions {
                assert!(!attempted.contains(&f.id), "the run cursor must advance");
                attempted.push(f.id.clone());
                if scope.selection.is_none()
                    && scope
                        .members
                        .as_ref()
                        .is_some_and(|members| !members.contains(&f.id.function))
                {
                    continue;
                }
                let context = super::super::context(&self.source, &f.id.function).unwrap();
                let insns = super::super::instructions(&context.assembly);
                let (&address, instruction) = insns.iter().next().unwrap();
                let choice = |value: Value| json!({"value":value,"confidence":0.5,"evidence":[{"address":address,"instruction":instruction}]});
                let internal = f.id.function.function.starts_with("fn_");
                let name = if internal {
                    format!("worker_{address:x}")
                } else {
                    sce::EXPORTS
                        .iter()
                        .copied()
                        .chain(tiny::flags().1.iter().copied())
                        .find(|name| {
                            self.source.nid_of(self.source.revision(), name).unwrap()
                                == f.id.function.function
                        })
                        .unwrap_or(&f.id.function.function)
                        .to_string()
                };
                // This converter cannot supply a console run for a non-SCE public name.
                // Script a wrong-name proposal instead: the ordinary submission gate refuses
                // it, rather than accepting a name that the later save gate cannot write.
                let name = if !internal && !name.starts_with("sce") {
                    "sceSyntheticUnsupported".into()
                } else {
                    name
                };
                let steps = if internal {
                    Vec::new()
                } else {
                    self.source
                        .steps(self.source.revision(), &f.id.function)
                        .unwrap()
                        .steps
                };
                let mut arity = 0;
                let mut returns = "int".to_string();
                for (step, s) in steps.iter().enumerate() {
                    if matches!(s.kind.as_str(), "arity" | "returns") {
                        let fill = self
                            .source
                            .fill_in(
                                self.source.revision(),
                                &atlas_api::StepAt {
                                    function: f.id.function.clone(),
                                    step,
                                },
                            )
                            .unwrap();
                        if let Some(a) = fill.arity {
                            arity = a.chosen.or(a.exact).or(a.floor).unwrap_or(0);
                        }
                        if s.kind == "returns" {
                            if let Some(ty) = fill
                                .fields
                                .iter()
                                .flat_map(|f| &f.value)
                                .next()
                                .cloned()
                                .or_else(|| fill.own.and_then(|o| o.base))
                            {
                                returns = ty;
                            }
                        }
                    }
                }
                let mut keys: BTreeSet<_> = context
                    .reading
                    .items
                    .iter()
                    .filter(|i| !i.settled())
                    .map(|i| i.key.clone())
                    .collect();
                keys.extend(
                    steps
                        .iter()
                        .filter(|s| {
                            s.form
                                && s.state != atlas_api::StepState::Done
                                && s.state != atlas_api::StepState::Waiting
                                && !matches!(
                                    s.kind.as_str(),
                                    "ready" | "name" | "arity" | "returns" | "param"
                                )
                        })
                        .map(atlas_api::words::step_key),
                );
                let answer = json!({
                    "name":choice(json!(name)),
                    "signature":choice(json!({"return_type":returns, "parameter_types":vec!["int";arity as usize], "variadic":false})),
                    "parameters":(0..arity).map(|position| json!({"position":position,"name":choice(json!(format!("arg_{position}"))),"ty":choice(json!("int"))})).collect::<Vec<_>>(),
                    "locals":[],"internal_functions":[],"globals":[],
                    "open_items":keys.into_iter().map(|item| {
                        let doc = item.starts_with("function:") || item.strip_prefix("step:").is_some_and(atlas_api::words::documentation);
                        json!({"item":item,"reason":choice(json!(if doc { "documentation pass" } else { "Synthetic evidence does not establish this meaning." }))})
                    }).collect::<Vec<_>>()
                });
                script.push((f.id, answer));
            }
        }
        script
    }
}

/// A canned answer per identity, independent of previous requests and responses. No network.
struct Scripted {
    answers: BTreeMap<FunctionId, Value>,
    requests: RefCell<Vec<Value>>,
    reuse: bool,
}

impl Transport for Scripted {
    fn complete(&self, request: &Value) -> Result<String, super::super::transport::Failure> {
        let context: Value = serde_json::from_str(
            request["messages"][1]["content"]
                .as_str()
                .unwrap()
                .strip_prefix("FUNCTION_CONTEXT\n")
                .unwrap(),
        )
        .unwrap();
        let id: FunctionId = serde_json::from_value(context["function"].clone()).unwrap();
        let answer = self
            .answers
            .get(&id)
            .expect("every function has a canned answer");
        let mut recorded = request.clone();
        if self.reuse {
            if let Some(previous) = self.requests.borrow().last() {
                let mut messages = previous["messages"].as_array().unwrap().clone();
                messages.push(json!({"role":"assistant","content":"first answer sentinel"}));
                messages.extend(
                    request["messages"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .skip(1)
                        .cloned(),
                );
                recorded["messages"] = json!(messages);
            }
        }
        self.requests.borrow_mut().push(recorded);
        Ok(
            json!({"choices":[{"message":{"content":answer.to_string()},"finish_reason":"stop"}],
            "usage":{"prompt_tokens":120,"completion_tokens":40,"total_tokens":160}})
            .to_string(),
        )
    }
}

#[derive(Default)]
struct Publication {
    published: BTreeMap<PathBuf, String>,
    requests: Vec<String>,
}
impl Publisher for Publication {
    fn publish(&mut self, worktree: &Path, branch: &str) -> Result<(), String> {
        assert_eq!(git_at(worktree, &["branch", "--show-current"]), branch);
        self.published
            .insert(worktree.into(), git_at(worktree, &["rev-parse", "HEAD"]));
        Ok(())
    }
}
struct Prs<'a>(&'a RefCell<Publication>);
struct Publishing<'a>(&'a RefCell<Publication>);
impl Publisher for Publishing<'_> {
    fn publish(&mut self, worktree: &Path, branch: &str) -> Result<(), String> {
        self.0.borrow_mut().publish(worktree, branch)
    }
}
impl PullRequests for Prs<'_> {
    fn create(&mut self, request: &atlas_app::model_batch::PullRequest) -> Result<String, String> {
        let mut state = self.0.borrow_mut();
        assert_eq!(
            state.published.get(&request.worktree),
            Some(&git_at(&request.worktree, &["rev-parse", "HEAD"]))
        );
        let url = format!("synthetic-pr/{}", state.requests.len() + 1);
        state.requests.push(url.clone());
        Ok(url)
    }
}

fn execute(
    f: &Fixture,
    scope: &Scope,
    script: &[(ReviewFunctionId, Value)],
    limit: Option<usize>,
    reuse: bool,
) -> (Report, Vec<Value>, Vec<PathBuf>) {
    let transport = Scripted {
        answers: script
            .iter()
            .map(|(id, answer)| (id.function.clone(), answer.clone()))
            .collect(),
        requests: RefCell::new(vec![]),
        reuse,
    };
    let (report, paths) =
        execute_with_transport(f, scope, &transport, limit, 1.try_into().unwrap());
    (report, transport.requests.into_inner(), paths)
}

fn execute_with_transport(
    f: &Fixture,
    scope: &Scope,
    transport: &dyn Transport,
    limit: Option<usize>,
    max_refusals: std::num::NonZeroUsize,
) -> (Report, Vec<PathBuf>) {
    execute_configured(f, scope, transport, limit, max_refusals, None)
}

fn execute_configured(
    f: &Fixture,
    scope: &Scope,
    transport: &dyn Transport,
    limit: Option<usize>,
    max_refusals: std::num::NonZeroUsize,
    escalation: Option<crate::describe::escalation::Config>,
) -> (Report, Vec<PathBuf>) {
    execute_ladder(
        f,
        scope,
        transport,
        limit,
        crate::describe::config::Ladder {
            timeout: std::time::Duration::from_secs(600),
            model: "synthetic/model".into(),
            escalation_models: vec![],
            tool: escalation,
            confidence_threshold: 0.0,
            max_refusals,
        },
    )
}

fn execute_ladder(
    f: &Fixture,
    scope: &Scope,
    transport: &dyn Transport,
    limit: Option<usize>,
    ladder: crate::describe::config::Ladder,
) -> (Report, Vec<PathBuf>) {
    let publication = RefCell::new(Publication::default());
    let mut paths = Vec::new();
    let mut open = |id: &ReviewFunctionId, serial, model: &str| {
        let session = f.open_model(id, serial, model)?;
        paths.push(session.batch.worktree().to_path_buf());
        Ok(session)
    };
    let mut report = Report {
        model: ladder.model,
        ..Default::default()
    };
    drive(
        &f.source,
        scope,
        limit,
        ladder.max_refusals,
        &mut Services {
            pass: Pass::First,
            escalation_models: ladder.escalation_models,
            confidence_threshold: ladder.confidence_threshold,
            escalation: ladder.tool,
            transport,
            open: &mut open,
            publisher: &mut Publishing(&publication),
            prs: &mut Prs(&publication),
        },
        &mut report,
        &mut Io {
            out: &mut Vec::new(),
            err: &mut Vec::new(),
        },
    )
    .unwrap_or_else(|why| {
        panic!(
            "{why}; accepted={:?}; refused={}",
            report.accepted.iter().map(|a| &a.id).collect::<Vec<_>>(),
            report.refused.len()
        )
    });
    assert_eq!(
        report.pull_requests.len(),
        publication.borrow().requests.len()
    );
    (report, paths)
}

#[test]
fn library_runs_through_the_gate_and_commits_each_acceptance_with_open_item_control() {
    let fixture = Fixture::new();
    let scope = Scope::read(&fixture.source, tiny::TINY).unwrap();
    let script = fixture.script(&scope);
    assert!(script.len() > 2);
    let (report, requests, paths) = execute(&fixture, &scope, &script, None, false);
    assert_eq!(
        requests.len(),
        script.len(),
        "every answerable function was sent"
    );
    assert_eq!(report.accepted.len() + report.refused.len(), script.len());
    assert!(report.accepted.len() >= 2, "{report:#?}");
    assert!(
        !report.pull_requests.is_empty(),
        "a nonempty batch opens a PR"
    );
    assert!(
        report
            .refused
            .iter()
            .all(|f| matches!(f.refusal, Failure::Submission(_))),
        "every typed answer reached submit_function: {report:#?}"
    );
    let commits: usize = paths
        .iter()
        .map(|path| {
            git_at(path, &["rev-list", "--count", "fixture-base..HEAD"])
                .parse::<usize>()
                .unwrap()
        })
        .sum();
    assert_eq!(commits, report.accepted.len());
    for accepted in &report.accepted {
        let path = paths
            .iter()
            .find(|p| git_at(p, &["rev-list", "HEAD"]).contains(&accepted.commit))
            .unwrap();
        let message = git_at(path, &["show", "-s", "--format=%B", &accepted.commit]);
        assert!(message.contains(&accepted.id.function.function));
        assert!(!message.contains("Claude"));
        assert_eq!(
            git_at(
                path,
                &["show", "-s", "--format=%an <%ae>", &accepted.commit]
            ),
            "synthetic/model <model@example.invalid>"
        );
        assert_eq!(accepted.usage["total_tokens"], 160);
        let diff = git_at(path, &["show", "--format=", &accepted.commit]);
        assert!(diff.contains("synthetic/model"));
        let answer = &script.iter().find(|(id, _)| id == &accepted.id).unwrap().1;
        assert!(
            diff.contains(answer["name"]["value"].as_str().unwrap()),
            "the accepted name is applied"
        );
        assert!(!diff
            .lines()
            .any(|line| line.starts_with('+') && line.contains("ready: true")));
    }
    assert_eq!(
        git_at(
            &fixture.dir.path().join(tiny::REPO),
            &["branch", "--show-current"]
        ),
        "fixture-base"
    );
    assert!(git_at(
        &fixture.dir.path().join(tiny::REPO),
        &["status", "--porcelain"]
    )
    .is_empty());

    // Same canned answer, one missing reason: the actual gate refuses, with no commit.
    let target = report
        .accepted
        .iter()
        .find(|a| {
            a.id.function.function.starts_with("fn_")
                && script.iter().any(|(id, answer)| {
                    *id == a.id && !answer["open_items"].as_array().unwrap().is_empty()
                })
        })
        .unwrap();
    let (id, mut answer) = script
        .iter()
        .find(|(id, _)| id == &target.id)
        .unwrap()
        .clone();
    assert!(!answer["open_items"].as_array().unwrap().is_empty());
    answer["open_items"] = json!([]);
    let isolated = Scope {
        selection: None,
        libraries: scope.libraries.clone(),
        members: Some(BTreeSet::from([id.function.clone()])),
    };
    // New branch/worktree names keep the control separate from the successful run.
    for path in &paths {
        git_at(
            &fixture.dir.path().join(tiny::REPO),
            &["worktree", "remove", path.to_str().unwrap()],
        );
    }
    for serial in 1..=paths.len() {
        git_at(
            &fixture.dir.path().join(tiny::REPO),
            &["branch", "-D", &format!("models/scripted-{serial}")],
        );
    }
    let (control, _, control_paths) = execute(&fixture, &isolated, &[(id, answer)], None, false);
    assert!(control.accepted.is_empty());
    assert!(control.pull_requests.is_empty());
    assert!(
        matches!(&control.refused[0].refusal, Failure::Submission(SubmitRefusal::Items { items }) if items.iter().any(|i| matches!(i.item, atlas_api::SubmitItem::Reading { .. })))
    );
    assert_eq!(
        git_at(
            &control_paths[0],
            &["rev-list", "--count", "fixture-base..HEAD"]
        ),
        "0"
    );
    assert_eq!(control.refused[0].usage["total_tokens"], 160);
}

fn isolated_requests(requests: &[Value]) -> bool {
    requests.len() == 2
        && requests
            .iter()
            .all(|r| r["messages"].as_array().is_some_and(|m| m.len() == 2))
        && requests[0]["messages"][0] == requests[1]["messages"][0]
        && !requests[1].to_string().contains("first answer sentinel")
}

#[test]
fn each_function_gets_a_fresh_conversation_with_reused_message_list_control() {
    let fixture = Fixture::new();
    let scope = Scope::read(&fixture.source, tiny::TINY).unwrap();
    let script = fixture.script(&scope);
    let (report, requests, paths) = execute(&fixture, &scope, &script, Some(2), false);
    assert_eq!(report.accepted.len() + report.refused.len(), 2);
    assert!(isolated_requests(&requests));
    let first: Value = serde_json::from_str(
        requests[0]["messages"][1]["content"]
            .as_str()
            .unwrap()
            .strip_prefix("FUNCTION_CONTEXT\n")
            .unwrap(),
    )
    .unwrap();
    let second_bytes = requests[1]["messages"][1]["content"].as_str().unwrap();
    assert!(!second_bytes.contains(first["function"]["function"].as_str().unwrap()));
    assert!(!second_bytes.contains(&format!(
        "0x{:x}",
        first["reading"]["address"].as_u64().unwrap()
    )));
    assert!(!second_bytes.contains(script[0].1["name"]["value"].as_str().unwrap()));
    let second: Value = serde_json::from_str(
        requests[1]["messages"][1]["content"]
            .as_str()
            .unwrap()
            .strip_prefix("FUNCTION_CONTEXT\n")
            .unwrap(),
    )
    .unwrap();
    let second_id: FunctionId = serde_json::from_value(second["function"].clone()).unwrap();
    // Exact independent context rules out injected names, addresses, answers and ids from #1.
    let baseline =
        super::super::Prompt::new(&super::super::context(&fixture.source, &second_id).unwrap())
            .request("synthetic/model");
    assert_eq!(requests[1], baseline);
    assert_eq!(
        requests[0]["messages"][0]["content"]
            .as_str()
            .unwrap()
            .as_bytes(),
        requests[1]["messages"][0]["content"]
            .as_str()
            .unwrap()
            .as_bytes()
    );
    for path in &paths {
        git_at(
            &fixture.dir.path().join(tiny::REPO),
            &["worktree", "remove", path.to_str().unwrap()],
        );
    }
    for serial in 1..=paths.len() {
        git_at(
            &fixture.dir.path().join(tiny::REPO),
            &["branch", "-D", &format!("models/scripted-{serial}")],
        );
    }
    let (_, leaking, _) = execute(&fixture, &scope, &script, Some(2), true);
    assert!(
        !isolated_requests(&leaking),
        "control: reused conversation must fail isolation"
    );
}

#[test]
fn not_answerable_is_reported_without_a_request_with_removal_control() {
    let fake = atlas_fake::Fake::tiny();
    let mut recording = fake.recording().clone();
    let scope = Scope {
        selection: None,
        libraries: vec![tiny::TINY.into()],
        members: None,
    };
    let (_, answer) = recording
        .next_functions
        .iter_mut()
        .find(|(q, _)| q == &scope.libraries)
        .unwrap();
    let mut id = answer.as_ref().unwrap().functions[0].id.clone();
    id.function.function = "fn_ffff".into();
    let skipped = NextFunctionUnavailable {
        id,
        returned: vec![atlas_api::FunctionReturn {
            pr: "synthetic/1".into(),
            comment: "Recheck this image".into(),
        }],
        reason: "synthetic alternate image identity".into(),
    };
    *answer = Ok(atlas_api::NextFunction {
        functions: vec![],
        not_answerable: vec![skipped.clone()],
        ..Default::default()
    });
    let transport = Scripted {
        answers: BTreeMap::new(),
        requests: RefCell::new(vec![]),
        reuse: false,
    };
    let publication = RefCell::new(Publication::default());
    let run = |recording, scope: &Scope| {
        let mut report = Report {
            model: "synthetic/model".into(),
            ..Default::default()
        };
        drive(
            &atlas_fake::Fake::new(recording),
            scope,
            None,
            1.try_into().unwrap(),
            &mut Services {
                pass: Pass::First,
                escalation_models: vec![],
                confidence_threshold: 0.0,
                escalation: None,
                transport: &transport,
                open: &mut |_, _, _| panic!("skipped work never opens a batch"),
                publisher: &mut Publishing(&publication),
                prs: &mut Prs(&publication),
            },
            &mut report,
            &mut Io {
                out: &mut Vec::new(),
                err: &mut Vec::new(),
            },
        )
        .unwrap();
        report
    };
    assert_eq!(
        run(recording.clone(), &scope).skipped.as_slice(),
        std::slice::from_ref(&skipped)
    );
    let selection = atlas_api::NextFunctionSelection::Set("tiny".into());
    recording.selected_function_runs = vec![(
        (selection.clone(), Vec::new()),
        Ok(atlas_api::NextFunction {
            not_answerable: vec![skipped.clone()],
            ..Default::default()
        }),
    )];
    let empty_platform = Scope {
        libraries: Vec::new(),
        members: None,
        selection: Some(selection),
    };
    assert_eq!(run(recording.clone(), &empty_platform).skipped, [skipped]);
    let empty_library_scope = Scope {
        selection: None,
        ..empty_platform
    };
    assert!(
        run(recording.clone(), &empty_library_scope)
            .skipped
            .is_empty(),
        "control: only a target selection can report work without measured libraries"
    );
    let unrelated = Scope {
        selection: None,
        libraries: scope.libraries.clone(),
        members: Some(BTreeSet::new()),
    };
    assert!(
        run(recording.clone(), &unrelated).skipped.is_empty(),
        "a set does not report other library members"
    );
    recording
        .next_functions
        .iter_mut()
        .find(|(q, _)| q == &scope.libraries)
        .unwrap()
        .1
        .as_mut()
        .unwrap()
        .not_answerable
        .clear();
    assert!(
        run(recording, &scope).skipped.is_empty(),
        "control: omitted queue entries fail the report check"
    );
    assert!(transport.requests.borrow().is_empty());
}

#[test]
fn alternate_identity_reaches_the_session_with_base_open_control() {
    let fake = atlas_fake::Fake::tiny();
    let scope = Scope {
        selection: None,
        libraries: vec![tiny::TINY.into()],
        members: None,
    };
    let transport = Scripted {
        answers: BTreeMap::new(),
        requests: RefCell::new(vec![]),
        reuse: false,
    };
    let publication = RefCell::new(Publication::default());
    for image in [Some("alternate.sprx"), None] {
        let mut recording = fake.recording().clone();
        let answer = recording
            .next_functions
            .iter_mut()
            .find(|(q, _)| q == &scope.libraries)
            .unwrap()
            .1
            .as_mut()
            .unwrap();
        answer.functions.truncate(1);
        answer.functions[0].id.function.image = image.map(str::to_string);
        let function = answer.functions[0].id.function.clone();
        let mut opened = Vec::new();
        let mut report = Report {
            model: "synthetic/model".into(),
            ..Default::default()
        };
        let error = drive(
            &atlas_fake::Fake::new(recording),
            &scope,
            Some(1),
            1.try_into().unwrap(),
            &mut Services {
                pass: Pass::First,
                escalation_models: vec![],
                confidence_threshold: 0.0,
                escalation: None,
                transport: &transport,
                open: &mut |id, _, _| {
                    opened.push(id.clone());
                    Err("base session opened".into())
                },
                publisher: &mut Publishing(&publication),
                prs: &mut Prs(&publication),
            },
            &mut report,
            &mut Io {
                out: &mut Vec::new(),
                err: &mut Vec::new(),
            },
        )
        .unwrap_err();
        assert_eq!(error, "base session opened");
        assert_eq!(opened.len(), 1);
        assert_eq!(opened[0].function, function);
        assert_eq!(opened[0].function.image.as_deref(), image);
    }
    assert!(transport.requests.borrow().is_empty());
}

#[test]
fn a_set_submits_its_callees_through_the_shared_queue_with_library_control() {
    let fixture = Fixture::new();
    std::fs::write(
        fixture.dir.join(tiny::REPO).join("sets/focused.list"),
        "schema orbatlas-set/1\nlibSceTiny:sceTinySplitsSlot synthetic target\n",
    )
    .unwrap();
    let scope = Scope::read_first(&fixture.source, "sets/focused.list").unwrap();
    let expected = scope.queue(&fixture.source, &[]).unwrap();
    assert!(scope.libraries.len() > 1);
    let script = fixture.script(&scope);
    let (report, requests, _) = execute(&fixture, &scope, &script, Some(1), false);
    assert_eq!(requests.len(), 1);
    assert_eq!(report.accepted.len() + report.refused.len(), 1);
    let context: Value = serde_json::from_str(
        requests[0]["messages"][1]["content"]
            .as_str()
            .unwrap()
            .strip_prefix("FUNCTION_CONTEXT\n")
            .unwrap(),
    )
    .unwrap();
    let function: FunctionId = serde_json::from_value(context["function"].clone()).unwrap();
    assert_eq!(function, expected.functions[0].id.function);
    assert!(
        function.function.starts_with("fn_"),
        "callee precedes the set's exports"
    );
    let documentation = Scope::read(&fixture.source, "sets/focused.list").unwrap();
    assert_eq!(documentation.libraries, [tiny::TINY]);
    assert!(!documentation.members.as_ref().unwrap().contains(&function));
    let library = Scope::read(&fixture.source, tiny::TINY).unwrap();
    let targeted = fixture.script(&scope);
    let all = fixture.script(&library);
    assert!(
        all.iter()
            .any(|(id, _)| !targeted.iter().any(|(target, _)| target == id)),
        "control: the library includes unrelated work"
    );
    assert!(Scope::read(&fixture.source, "synthetic-absent-set").is_err());
}

#[test]
fn a_helper_from_this_run_reaches_its_caller_as_accepted_choices_with_history_control() {
    helper_context_isolation(false);
}

#[test]
fn a_public_helper_reaches_its_caller_without_evidence_with_old_projection_control() {
    helper_context_isolation(true);
}

fn helper_context_isolation(public: bool) {
    let fixture = Fixture::new();
    let scope = Scope::read(&fixture.source, tiny::TINY).unwrap();
    let script = fixture.script(&scope);
    let helper_id = if public {
        fixture
            .source
            .nid_of(fixture.source.revision(), "sceKernelGetCompiledSdkVersion")
            .unwrap()
    } else {
        "fn_600".into()
    };
    let helper = script
        .iter()
        .find(|(id, _)| id.function.function == helper_id)
        .expect("helper has an open reading and is queued")
        .0
        .clone();
    let caller = script
        .iter()
        .find(|(id, _)| {
            fixture
                .source
                .function_c(fixture.source.revision(), &id.function)
                .unwrap()
                .lines
                .iter()
                .flat_map(|l| &l.calls)
                .any(|c| c.target.as_ref() == Some(&helper.function))
        })
        .unwrap()
        .0
        .clone();
    let scope = Scope {
        selection: None,
        libraries: scope.libraries,
        members: Some(BTreeSet::from([
            helper.function.clone(),
            caller.function.clone(),
        ])),
    };
    let mut script: Vec<_> = script
        .into_iter()
        .filter(|(id, _)| scope.members.as_ref().unwrap().contains(&id.function))
        .collect();
    let helper_answer = &mut script.iter_mut().find(|(id, _)| id == &helper).unwrap().1;
    helper_answer["name"]["confidence"] = json!(0.314159);
    if public {
        // This synthetic SDK helper writes a 32-bit result through its pointer argument.
        helper_answer["signature"]["value"]["parameter_types"] = json!(["uint32_t *"]);
        helper_answer["parameters"][0]["ty"]["value"] = json!("uint32_t *");
        // Signature edits can change the decompiler's variable identities. Build explicit
        // reasons from the post-edit reading, rather than carrying stale pre-edit keys.
        let mut preview = fixture.open(&helper, 1000).unwrap();
        let mut answer = helper_answer.clone();
        answer["open_items"] = json!([]);
        let wire = Scripted {
            answers: BTreeMap::from([(helper.function.clone(), answer)]),
            requests: RefCell::new(vec![]),
            reuse: false,
        };
        let proposed = super::super::proposal(
            &preview.app,
            &helper.function,
            "synthetic/model",
            &wire,
            &mut Io {
                out: &mut Vec::new(),
                err: &mut Vec::new(),
            },
            &mut Value::Null,
        )
        .unwrap();
        preview
            .app
            .command(atlas_api::Command {
                against: preview.app.revision(),
                edit: proposed.batch,
            })
            .unwrap();
        let reading = preview
            .app
            .reading(preview.app.revision(), &helper.function)
            .unwrap();
        let steps = preview
            .app
            .steps(preview.app.revision(), &helper.function)
            .unwrap();
        let mut keys: BTreeSet<_> = reading
            .items
            .iter()
            .filter(|i| !i.settled())
            .map(|i| i.key.clone())
            .collect();
        keys.extend(
            steps
                .steps
                .iter()
                .filter(|s| {
                    s.form
                        && s.state != atlas_api::StepState::Done
                        && s.state != atlas_api::StepState::Waiting
                        && s.kind != "ready"
                })
                .map(atlas_api::words::step_key),
        );
        let mut reason = helper_answer["name"].clone();
        reason["value"] = json!("Synthetic evidence does not establish this meaning.");
        helper_answer["open_items"] = json!(keys
            .into_iter()
            .map(|item| {
                let mut reason = reason.clone();
                if item.starts_with("function:")
                    || item
                        .strip_prefix("step:")
                        .is_some_and(atlas_api::words::documentation)
                {
                    reason["value"] = json!("documentation pass");
                }
                json!({"item":item,"reason":reason})
            })
            .collect::<Vec<_>>());
    } else {
        helper_answer["signature"]["value"]["parameter_types"] = json!(["int"]);
        let mut name = helper_answer["name"].clone();
        name["value"] = json!("input_value");
        let mut ty = name.clone();
        ty["value"] = json!("int");
        helper_answer["parameters"] = json!([{ "position":0, "name":name, "ty":ty }]);
        helper_answer["open_items"]
            .as_array_mut()
            .unwrap()
            .retain(|i| {
                let key = i["item"].as_str().unwrap();
                key.starts_with("local:") || key.starts_with("function:")
            });
    }
    if public {
        // The synthetic SDK gate caller reads a 32-bit value through its second argument.
        let caller_answer = &mut script.iter_mut().find(|(id, _)| id == &caller).unwrap().1;
        caller_answer["signature"]["value"]["parameter_types"][1] = json!("uint32_t *");
        caller_answer["parameters"][1]["ty"]["value"] = json!("uint32_t *");
    }
    let (report, requests, paths) = execute(&fixture, &scope, &script, None, false);
    assert!(
        report.accepted.iter().any(|a| a.id == helper),
        "{report:#?}"
    );
    assert!(isolated_requests(&requests));
    let parse = |r: &Value| -> Value {
        serde_json::from_str(
            r["messages"][1]["content"]
                .as_str()
                .unwrap()
                .strip_prefix("FUNCTION_CONTEXT\n")
                .unwrap(),
        )
        .unwrap()
    };
    assert_eq!(parse(&requests[0])["function"], json!(helper.function));
    let mut caller_context = parse(&requests[1]);
    assert_eq!(caller_context["function"], json!(caller.function));
    let callee = caller_context["accepted_callees"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["function"] == json!(helper.function))
        .unwrap();
    let answer = &script.iter().find(|(id, _)| id == &helper).unwrap().1;
    let choice = |of: Value| {
        callee["choices"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["of"] == of)
            .unwrap()["value"]
            .clone()
    };
    assert_eq!(
        choice(json!({"field":"name"})),
        json!([answer["name"]["value"]])
    );
    assert_eq!(
        choice(json!({"field":"returns"})),
        json!([answer["signature"]["value"]["return_type"]])
    );
    assert!(callee["choices"]
        .as_array()
        .unwrap()
        .iter()
        .all(|c| c["of"]["field"] != "doc"));
    assert_eq!(
        callee["review"],
        json!({"origin":"model","model":"synthetic/model","from_this_run":true,"reviewed":false})
    );
    let saved = fixture.app_at(&paths[0], &caller, 100).unwrap();
    let independent = super::super::context(&saved, &caller.function).unwrap();
    let mut accepted_entry = independent
        .accepted_callees
        .into_iter()
        .find(|c| c["function"] == json!(helper.function))
        .unwrap();
    accepted_entry["review"] = callee["review"].clone();
    assert_eq!(
        *callee, accepted_entry,
        "only the ordinary accepted entry and run review marker cross functions"
    );
    assert!(callee.get("evidence").is_none());
    assert!(callee.get("confidence").is_none());
    let isolated = |r: &Value| {
        let bytes = r["messages"][1]["content"].as_str().unwrap();
        r["messages"].as_array().unwrap().len() == 2
            && !bytes.contains("0.314159")
            && !bytes.contains("\\\"evidence\\\"")
            && !bytes.contains("first answer sentinel")
    };
    assert!(isolated(&requests[1]));
    let values_only = |entry: &Value| {
        entry
            .as_object()
            .unwrap()
            .keys()
            .all(|k| matches!(k.as_str(), "function" | "choices" | "review"))
            && entry["choices"].as_array().unwrap().iter().all(|c| {
                c.as_object()
                    .unwrap()
                    .keys()
                    .all(|k| matches!(k.as_str(), "of" | "value"))
            })
    };
    assert!(values_only(callee));
    if public {
        // Control: the former public projection serialized the entire sourced FillField.
        let at = saved.revision();
        let steps = saved.steps(at, &helper.function).unwrap();
        let step = steps
            .steps
            .iter()
            .position(|s| s.kind == "returns")
            .unwrap();
        let fill = saved
            .fill_in(
                at,
                &atlas_api::StepAt {
                    function: helper.function.clone(),
                    step,
                },
            )
            .unwrap();
        let field = fill.fields.iter().find(|f| f.source.is_some()).unwrap();
        let source = field.source.as_ref().unwrap();
        let evidence_free = |request: &Value| {
            let content = request["messages"][1]["content"].as_str().unwrap();
            !content.contains(&json!(source.label).to_string())
                && !content.contains(&json!(source.text).to_string())
        };
        assert!(
            evidence_free(&requests[1]),
            "helper's citation leaked into the caller request"
        );
        let mut leaking_context = parse(&requests[1]);
        let entry = leaking_context["accepted_callees"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|c| c["function"] == json!(helper.function))
            .unwrap();
        // Control: an entire FillField leaks the earlier answer's ModelReading citation.
        entry["returns"] = json!([field]);
        assert!(!values_only(entry));
        let mut leaking = requests[1].clone();
        leaking["messages"][1]["content"] = json!(format!(
            "FUNCTION_CONTEXT\n{}",
            serde_json::to_string_pretty(&leaking_context).unwrap()
        ));
        assert!(
            !evidence_free(&leaking),
            "control: the old projection leaks helper evidence"
        );
    }
    // No earlier answer or confidence crosses through another context field.
    caller_context["accepted_callees"] = json!([]);
    assert!(!caller_context.to_string().contains("0.314159"));
    // Control: replaying the helper's prior messages and raw answer fails the same check.
    let mut leaking = requests[1].clone();
    leaking["messages"]
        .as_array_mut()
        .unwrap()
        .extend(requests[0]["messages"].as_array().unwrap().clone());
    leaking["messages"]
        .as_array_mut()
        .unwrap()
        .push(json!({"role":"assistant","content":answer.to_string()}));
    assert!(!isolated(&leaking));
}

#[test]
fn dirty_model_worktree_is_refused_before_sending_and_preserved_with_clean_control() {
    let fixture = Fixture::new();
    let scope = Scope::read(&fixture.source, tiny::TINY).unwrap();
    let script = fixture.script(&scope);
    let transport = Scripted {
        answers: script
            .iter()
            .map(|(id, a)| (id.function.clone(), a.clone()))
            .collect(),
        requests: RefCell::new(vec![]),
        reuse: false,
    };
    let mut path = None;
    let mut open = |id: &ReviewFunctionId, serial, _model: &str| {
        let session = fixture.open(id, serial)?;
        let root = session.batch.worktree();
        // Include staged, unstaged and untracked owner work (and a path with spaces).
        std::fs::write(root.join("owner note.txt"), "owner's untracked text").unwrap();
        std::fs::write(root.join("names/owner-staged.yaml"), "owner's staged text").unwrap();
        git_at(root, &["add", "names/owner-staged.yaml"]);
        std::fs::write(root.join("names/owner-staged.yaml"), "owner's later text").unwrap();
        path = Some(root.to_path_buf());
        Ok(session)
    };
    let publication = RefCell::new(Publication::default());
    let mut report = Report {
        model: "synthetic/model".into(),
        ..Default::default()
    };
    let error = drive(
        &fixture.source,
        &scope,
        Some(1),
        1.try_into().unwrap(),
        &mut Services {
            pass: Pass::First,
            escalation_models: vec![],
            confidence_threshold: 0.0,
            escalation: None,
            transport: &transport,
            open: &mut open,
            publisher: &mut Publishing(&publication),
            prs: &mut Prs(&publication),
        },
        &mut report,
        &mut Io {
            out: &mut Vec::new(),
            err: &mut Vec::new(),
        },
    )
    .unwrap_err();
    assert!(error.contains("changes outside this run"));
    let refusal = report.worktree_refusal.unwrap();
    assert_eq!(
        refusal.files,
        [
            PathBuf::from("names/owner-staged.yaml"),
            PathBuf::from("owner note.txt")
        ]
    );
    assert!(transport.requests.borrow().is_empty());
    let path = path.unwrap();
    assert_eq!(
        std::fs::read_to_string(path.join("owner note.txt")).unwrap(),
        "owner's untracked text"
    );
    assert_eq!(
        std::fs::read_to_string(path.join("names/owner-staged.yaml")).unwrap(),
        "owner's later text"
    );
    assert_eq!(
        git_at(&path, &["show", ":names/owner-staged.yaml"]),
        "owner's staged text"
    );
    // Control: a clean, separate model worktree starts and sends normally.
    let clean = Fixture::new();
    let (report, requests, _) = execute(
        &clean,
        &Scope::read(&clean.source, tiny::TINY).unwrap(),
        &script,
        Some(1),
        false,
    );
    assert_eq!(requests.len(), 1);
    assert_eq!(report.accepted.len() + report.refused.len(), 1);
}

#[cfg(unix)]
#[test]
fn a_save_failure_between_names_and_annotations_restores_head_with_partial_save_control() {
    use std::os::unix::fs::PermissionsExt;
    struct Permissions(PathBuf, std::fs::Permissions);
    impl Drop for Permissions {
        fn drop(&mut self) {
            std::fs::set_permissions(&self.0, self.1.clone()).unwrap();
        }
    }
    let fixture = Fixture::new();
    let scope = Scope::read(&fixture.source, tiny::TINY).unwrap();
    let script = fixture.script(&scope);
    let transport = Scripted {
        answers: script
            .iter()
            .map(|(id, a)| (id.function.clone(), a.clone()))
            .collect(),
        requests: RefCell::new(vec![]),
        reuse: false,
    };
    let mut serial = 0;
    let mut candidate = || {
        for (id, _) in &script {
            if id.function.function.starts_with("fn_") {
                continue;
            }
            serial += 1;
            let mut session = fixture.open(id, serial).unwrap();
            let proposal = super::super::proposal(
                &session.app,
                &id.function,
                "synthetic/model",
                &transport,
                &mut Io {
                    out: &mut Vec::new(),
                    err: &mut Vec::new(),
                },
                &mut Value::Null,
            )
            .unwrap();
            if session
                .app
                .submit_function(SubmitFunction {
                    against: session.app.revision(),
                    function: id.function.clone(),
                    model: "synthetic/model".into(),
                    batch: proposal.batch,
                })
                .is_ok()
            {
                let unsaved = session.app.unsaved(session.app.revision()).unwrap();
                if unsaved.files.iter().any(|f| f.file == "names")
                    && unsaved.files.iter().any(|f| f.file == "annotations")
                {
                    return (id.clone(), session);
                }
            }
        }
        panic!("a canned public answer must change names and annotations");
    };
    let (id, mut session) = candidate();
    let root = session.batch.worktree().to_path_buf();
    let directory = root.join(format!("annotations/{}/{}", id.platform, id.firmware));
    let permissions = Permissions(
        directory.clone(),
        std::fs::metadata(&directory).unwrap().permissions(),
    );
    std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o555)).unwrap();
    let initial = git_at(&root, &["rev-parse", "HEAD"]);
    let publication = RefCell::new(Publication::default());
    session
        .app
        .command(atlas_api::Command {
            against: session.app.revision(),
            edit: atlas_api::Edit::Undo,
        })
        .unwrap();
    let mut opened = Some(session);
    let only = Scope {
        selection: None,
        libraries: scope.libraries,
        members: Some(BTreeSet::from([id.function.clone()])),
    };
    let mut report = Report {
        model: "synthetic/model".into(),
        ..Default::default()
    };
    let sent_before = transport.requests.borrow().len();
    let why = drive(
        &fixture.source,
        &only,
        None,
        1.try_into().unwrap(),
        &mut Services {
            pass: Pass::First,
            escalation_models: vec![],
            confidence_threshold: 0.0,
            escalation: None,
            transport: &transport,
            open: &mut |_, _, _| Ok(opened.take().unwrap()),
            publisher: &mut Publishing(&publication),
            prs: &mut Prs(&publication),
        },
        &mut report,
        &mut Io {
            out: &mut Vec::new(),
            err: &mut Vec::new(),
        },
    )
    .unwrap_err();
    assert_eq!(transport.requests.borrow().len(), sent_before + 1);
    assert!(report.accepted.is_empty());
    assert_eq!(report.refused.len(), 1);
    assert_eq!(report.refused[0].id, id);
    assert!(matches!(&report.refused[0].refusal, Failure::Persistence(message) if message == &why));
    assert_eq!(report.refused[0].usage["total_tokens"], 160);
    assert!(why.contains("not saved"), "{why}");
    assert_eq!(git_at(&root, &["rev-parse", "HEAD"]), initial);
    assert!(git_at(&root, &["status", "--porcelain"]).is_empty());
    assert!(publication.borrow().requests.is_empty());
    drop(permissions);
    // Control: an ordinary partial Save, without the model transaction, leaves names changed
    // when the same filesystem failure prevents writing the annotations.
    let (control_id, mut control) = candidate();
    let control_root = control.batch.worktree().to_path_buf();
    let directory = control_root.join(format!(
        "annotations/{}/{}",
        control_id.platform, control_id.firmware
    ));
    let permissions = Permissions(
        directory.clone(),
        std::fs::metadata(&directory).unwrap().permissions(),
    );
    std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o555)).unwrap();
    let saved = control
        .app
        .command(atlas_api::Command {
            against: control.app.revision(),
            edit: atlas_api::Edit::Save { confirmed: vec![] },
        })
        .unwrap();
    assert!(saved.message.contains("not saved"));
    let changed = git_at(&control_root, &["diff", "--name-only", "HEAD"]);
    assert!(
        changed.lines().any(|p| p.starts_with("names/")),
        "{changed}"
    );
    assert!(
        !changed.lines().any(|p| p.starts_with("annotations/")),
        "{changed}"
    );
    drop(permissions);
}

#[test]
fn interrupted_second_batch_is_recovered_by_project_startup_with_no_preflight_control() {
    use sha2::{Digest, Sha256};

    let fixture = Fixture::new();
    let source = fixture.dir.path().join(tiny::REPO);
    let worktrees = fixture.dir.path().join("batches");
    let config = |serial| Config {
        model: "synthetic/model".into(),
        author_email: "model@example.invalid".into(),
        branch: format!("models/recovery/{serial}"),
        base: "fixture-base".into(),
        library: tiny::TINY.into(),
        functions_per_batch: 1.try_into().unwrap(),
    };
    let first = Batch::create(&source, &worktrees.join("1"), config(1)).unwrap();
    git_at(
        first.worktree(),
        &["commit", "--allow-empty", "-m", "Completed first batch"],
    );
    let first_head = git_at(first.worktree(), &["rev-parse", "HEAD"]);
    let second = Batch::create(&source, &worktrees.join("2"), config(2)).unwrap();
    let root = second.worktree();
    let head = git_at(root, &["rev-parse", "HEAD"]);
    let names = git_at(root, &["ls-files", "names"])
        .lines()
        .next()
        .unwrap()
        .to_string();
    let original = std::fs::read(root.join(&names)).unwrap();
    let mut partial = original.clone();
    partial.extend_from_slice(b"\n# interrupted second model batch\n");
    let journal = PathBuf::from(git_at(root, &["rev-parse", "--absolute-git-dir"]))
        .join("atlas-model-function.json");
    // Materialize the durable state at the interruption boundary: the journal is written
    // before replacing names; annotations and the commit still have their HEAD content.
    let interrupt = || {
        std::fs::write(
            &journal,
            serde_json::to_vec(&json!({
                "root": root.canonicalize().unwrap(), "head": head,
                "files": { &names: format!("{:x}", Sha256::digest(&partial)) }, "temps": []
            }))
            .unwrap(),
        )
        .unwrap();
        std::fs::write(root.join(&names), &partial).unwrap();
        assert!(!git_at(root, &["status", "--porcelain"]).is_empty());
    };
    interrupt();
    // Control: the former startup prepared only batch 1, then failed to recreate its branch.
    // Batch 2 is still half-applied; checking only the next destination cannot recover it.
    atlas_app::model_batch::prepare_worktree(first.worktree()).unwrap();
    assert!(Batch::create(&source, &worktrees.join("1"), config(1)).is_err());
    assert_eq!(std::fs::read(root.join(&names)).unwrap(), partial);
    assert!(journal.exists());

    let parsed = crate::args::parse(
        &crate::DESCRIBE,
        &[
            tiny::TINY.into(),
            "--project".into(),
            source.display().to_string(),
            "--worktree".into(),
            worktrees.display().to_string(),
            "--branch".into(),
            "models/recovery".into(),
            "--base".into(),
            "fixture-base".into(),
            "--author-email".into(),
            "model@example.invalid".into(),
            "--remote".into(),
            "unused".into(),
            "--model".into(),
            "synthetic/model".into(),
        ],
    )
    .unwrap();
    let locator = atlas_app::commands::Locator {
        home: Some(fixture.dir.path().join("home")),
        store_var: Some(fixture.dir.path().join("store").into_os_string()),
    };
    let transport = Scripted {
        answers: BTreeMap::new(),
        requests: RefCell::new(vec![]),
        reuse: false,
    };
    let rerun = || {
        let mut out = Vec::new();
        let error = project_with(
            &parsed,
            "synthetic/model",
            &transport,
            &mut Io {
                out: &mut out,
                err: &mut Vec::new(),
            },
            &locator,
            fixture.settings.clone(),
        )
        .unwrap_err();
        (error, serde_json::from_slice::<Value>(&out).unwrap())
    };
    let (error, report) = rerun();
    assert!(error.contains("already exists"), "{error}");
    assert_eq!(report["error"], error);
    assert!(report["worktree_refusal"].is_null());
    assert_eq!(std::fs::read(root.join(&names)).unwrap(), original);
    assert!(git_at(root, &["status", "--porcelain"]).is_empty());
    assert!(!journal.exists());
    assert_eq!(git_at(root, &["rev-parse", "HEAD"]), head);
    assert_eq!(git_at(first.worktree(), &["rev-parse", "HEAD"]), first_head);
    assert!(transport.requests.borrow().is_empty());

    // Every existing worktree is preflighted even beyond a hole in the serials. Unowned
    // changes there must be reported and preserved before batch 1 can fail creation.
    let later = Batch::create(&source, &worktrees.join("4"), config(4)).unwrap();
    std::fs::write(
        later.worktree().join("owner note.txt"),
        "synthetic owner work",
    )
    .unwrap();
    let (_, report) = rerun();
    assert_eq!(
        report["worktree_refusal"]["worktree"],
        json!(worktrees.join("4"))
    );
    assert_eq!(
        report["worktree_refusal"]["files"],
        json!(["owner note.txt"])
    );
    assert_eq!(
        std::fs::read_to_string(later.worktree().join("owner note.txt")).unwrap(),
        "synthetic owner work"
    );
    assert!(transport.requests.borrow().is_empty());
}

mod retries;
mod stale;

#[path = "tests/escalation.rs"]
mod tools;

mod ladder;

mod documentation;

mod doc_pass;

#[test]
fn alternate_export_and_internal_describe_through_fake_model_and_commit_with_dropped_image_controls(
) {
    describe_image_functions(false);
}

#[test]
fn shared_export_image_internal_describes_through_fake_model_with_dropped_image_control() {
    describe_image_functions(true);
}

fn describe_image_functions(shared: bool) {
    let mut fixture = Fixture::new();
    let base = sce::build_copy_as(
        &fixture.dir.path().join("image-base"),
        &["-DTINY_VERSIONS", "-DTINY_VERSIONS_NEWER"],
        if shared {
            &["fnNoArgs", "fnBumps", "sceTinyStateGet"]
        } else {
            &["fnNoArgs"]
        },
        tiny::TINY,
    )
    .unwrap();
    let other = sce::build_copy_as(
        &fixture.dir.path().join("image-alternate"),
        &["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"],
        &["fnNoArgs", "fnBumps", "sceTinyStateGet"],
        tiny::TINY,
    )
    .unwrap();
    let images =
        tiny::image_reads_with_globals(fixture.dir.path(), &base, &other, &fixture.settings)
            .unwrap();
    let root = fixture.dir.path().join(tiny::REPO);
    let measured = root.join("measured/ps4").join(tiny::TINY);
    std::fs::remove_dir_all(&measured).unwrap();
    std::fs::create_dir_all(&measured).unwrap();
    for file in std::fs::read_dir(fixture.dir.path().join("measured/ps4").join(tiny::TINY)).unwrap()
    {
        let file = file.unwrap();
        std::fs::copy(file.path(), measured.join(file.file_name())).unwrap();
    }
    for file in [
        format!("names/{}.yaml", tiny::TINY),
        format!("annotations/ps4/11.00/{}.yaml", tiny::TINY),
    ] {
        std::fs::remove_file(root.join(file)).unwrap();
    }
    // The replacement binary has a different digest; the original fixture's caller
    // measurements describe its old binary and are not inputs to this isolated run.
    std::fs::remove_dir_all(root.join("measured/ps4/callers")).unwrap();
    git_at(&root, &["add", "."]);
    git_at(
        &root,
        &["commit", "-m", "Synthetic alternate image measurements"],
    );
    let public = FunctionId::in_image(
        tiny::TINY,
        images
            .app
            .nid_of(images.app.revision(), "sceTinyStateGet")
            .unwrap(),
        "libSceTiny_sys.sprx",
    );
    let id = ReviewFunctionId {
        platform: "ps4".into(),
        firmware: "11.00".into(),
        function: public.clone(),
    };
    fixture.source = fixture.app_at(&root, &id, 0).unwrap();
    // This synthetic no-argument getter needs no changing parameter/local choices.
    // The base has no unwind index, so dropping the image cannot open its address there.
    let address = sce::functions(&fixture.dir.path().join("image-alternate/tiny.so")).unwrap()
        ["sceTinyLoneA"];
    let internal =
        FunctionId::in_image(tiny::TINY, format!("fn_{address:x}"), "libSceTiny_sys.sprx");
    let scope = Scope {
        selection: None,
        libraries: vec![tiny::TINY.into()],
        members: Some(if shared {
            [internal.clone()].into()
        } else {
            [public.clone(), internal.clone()].into()
        }),
    };
    let script = fixture.script(&scope);
    assert_eq!(script.len(), if shared { 1 } else { 2 });
    for (id, _) in &script {
        assert_eq!(id.function.image.as_deref(), Some("libSceTiny_sys.sprx"));
        // Control: an omitted image opens the base, where neither function exists.
        assert!(super::super::context(
            &fixture.source,
            &FunctionId::base(&id.function.library, &id.function.function)
        )
        .is_err());
    }
    let (report, requests, paths) = execute(&fixture, &scope, &script, None, false);
    assert!(
        report.refused.is_empty(),
        "{:?}",
        serde_json::to_value(&report).unwrap()
    );
    assert_eq!(
        report.accepted.len(),
        if shared { 1 } else { 2 },
        "{:?}",
        serde_json::to_value(&report).unwrap()
    );
    assert_eq!(requests.len(), if shared { 1 } else { 2 });
    for request in &requests {
        let ctx: Value = serde_json::from_str(
            request["messages"][1]["content"]
                .as_str()
                .unwrap()
                .strip_prefix("FUNCTION_CONTEXT\n")
                .unwrap(),
        )
        .unwrap();
        assert_eq!(ctx["function"]["image"], "libSceTiny_sys.sprx");
        assert_eq!(ctx["reading"]["image"], "libSceTiny_sys.sprx");
    }
    for accepted in &report.accepted {
        let path = paths
            .iter()
            .find(|p| git_at(p, &["rev-list", "HEAD"]).contains(&accepted.commit))
            .unwrap();
        let message = git_at(path, &["show", "-s", "--format=%B", &accepted.commit]);
        assert!(message.contains("Image: libSceTiny_sys.sprx"), "{message}");
        let diff = git_at(path, &["show", "--format=", &accepted.commit]);
        assert!(diff.contains("synthetic/model"));
        assert!(diff.contains("libSceTiny_sys.sprx"));
        assert!(!diff
            .lines()
            .any(|l| l.starts_with('+') && l.contains("ready: true")));
    }
    assert_eq!(
        report.accepted.iter().any(|f| f.id.function == public),
        !shared
    );
    assert!(report.accepted.iter().any(|f| f.id.function == internal));
}

#[test]
fn describe_keeps_unavailable_import_identities_with_present_binary_and_dropped_image_controls() {
    let root = TempDir::new().unwrap();
    let settings = atlas_app::settings::Settings::located().unwrap();
    let base = sce::build_copy_as(
        &root.join("base"),
        &["-DTINY_VERSIONS", "-DTINY_VERSIONS_NEWER"],
        &["fnNoArgs", "sceTinyPassesSecond"],
        tiny::TINY,
    )
    .unwrap();
    let other = sce::build_copy_as(
        &root.join("other"),
        &["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"],
        &["fnNoArgs", "fnBumps", "sceTinyTakesPath"],
        tiny::TINY,
    )
    .unwrap();
    tiny::image_reads(&root, &base, &other, &settings).unwrap();
    let binary = sce::build_caller(&root.join("caller")).unwrap();
    let modules = root.join("store/ps4/firmware/11.00/system/common/lib");
    tiny::image_import_caller(&root, &binary, &settings).unwrap();
    let open = || {
        let mut inputs =
            atlas_app::launch::Inputs::new(&root, root.join("store"), settings.clone());
        inputs.pinned_pages = false;
        App::opened(inputs, None, None, "synthetic unavailable context").unwrap()
    };
    let caller = FunctionId::base(
        tiny::TINY_CALLER,
        open()
            .nid_of(open().revision(), "sceTinyCallerTwo")
            .unwrap(),
    );
    let available = super::super::context(&open(), &caller).unwrap();
    for binary in ["libSceTiny_sys.sprx", "libSceTiny.sprx"] {
        std::fs::remove_file(modules.join(binary)).unwrap();
    }
    let unavailable = super::super::context(&open(), &caller).unwrap();
    for (name, image) in [
        ("sceTinyTakesPath", Some("libSceTiny_sys.sprx")),
        ("sceTinyPassesSecond", None),
    ] {
        let function = FunctionId {
            library: tiny::TINY.into(),
            function: open().nid_of(open().revision(), name).unwrap(),
            image: image.map(str::to_string),
        };
        let correct = |ctx: &super::super::Context| {
            ctx.unavailable_callees.iter().any(|c| {
                c["function"] == json!(function)
                    && c["why"]
                        .as_str()
                        .is_some_and(|why| why.contains(image.unwrap_or("libSceTiny.sprx")))
            })
        };
        assert!(
            correct(&unavailable),
            "{:?}",
            unavailable.unavailable_callees
        );
        assert!(!correct(&available), "present binary answers normally");
        if image.is_some() {
            let mut dropped = serde_json::to_value(&unavailable).unwrap();
            for callee in dropped["unavailable_callees"].as_array_mut().unwrap() {
                callee["function"].as_object_mut().unwrap().remove("image");
            }
            assert!(
                !dropped["unavailable_callees"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|c| c["function"] == json!(function)),
                "dropped-image control"
            );
        }
    }
}

#[test]
fn image_loops_keep_describe_queue_and_report_with_each_binary_removed_controls() {
    use crate::mcp::image_availability as images;
    let mut expected = BTreeSet::new();
    images::table(|app, removed| {
        let rows = images::queue(app, removed);
        if removed.is_none() {
            assert!(rows.iter().any(|id| id.image.is_none()));
            assert!(rows
                .iter()
                .any(|id| id.image.as_deref() == Some(images::ALTERNATE)));
            expected = rows.clone();
        }
        assert_eq!(rows, images::readable(&expected, removed));
        let scope = Scope {
            selection: None,
            libraries: vec![tiny::TINY.into()],
            members: None,
        };
        let transport = Scripted {
            answers: BTreeMap::new(),
            requests: RefCell::new(vec![]),
            reuse: false,
        };
        let publication = RefCell::new(Publication::default());
        let mut report = Report::default();
        // A zero limit still reads the source queue and reports unavailable images. No batch
        // or model request is needed to exercise the coordinator's diagnostic projection.
        drive(
            app,
            &scope,
            Some(0),
            1.try_into().unwrap(),
            &mut Services {
                pass: Pass::First,
                escalation_models: vec![],
                confidence_threshold: 0.0,
                escalation: None,
                transport: &transport,
                open: &mut |_, _, _| panic!("a zero-limit run never opens a batch"),
                publisher: &mut Publishing(&publication),
                prs: &mut Prs(&publication),
            },
            &mut report,
            &mut Io {
                out: &mut Vec::new(),
                err: &mut Vec::new(),
            },
        )
        .unwrap();
        images::diagnostics(&report.unavailable_images, removed);
        assert!(transport.requests.borrow().is_empty());
        let serialized = serde_json::to_value(&report).unwrap();
        assert_eq!(
            serialized.get("unavailable_images").is_some(),
            removed.is_some()
        );
    });
}

#[test]
fn documentation_image_loop_keeps_readable_rows_with_each_binary_removed_controls() {
    use crate::mcp::image_availability as images;
    let recording = atlas_fake::Fake::tiny().recording().clone();
    let mut steps = recording
        .steps
        .iter()
        .find(|s| s.function.library == tiny::TINY)
        .unwrap()
        .steps
        .clone();
    for step in &mut steps {
        step.state = atlas_api::StepState::Done;
        if atlas_api::words::documentation(&step.kind) {
            step.state = atlas_api::StepState::Todo;
            step.notes = vec![atlas_api::words::left_open("documentation pass")];
        }
    }
    images::table(|app, removed| {
        let base = FunctionId::base(tiny::TINY, app.nid_of(app.revision(), "fnNoArgs").unwrap());
        let alternate = FunctionId::in_image(
            tiny::TINY,
            app.nid_of(app.revision(), "fnBumps").unwrap(),
            images::ALTERNATE,
        );
        let scope = Scope {
            selection: None,
            libraries: vec![tiny::TINY.into()],
            members: None,
        };
        let mut report = Report::default();
        // Supply eligibility only. Lists, image identities, code reads and errors are the real
        // App's in every case of the binary-removal table. Existing doc-pass tests hold the
        // production eligibility reader to accepted steps and their documentation reasons.
        let queue = documentation_queue_for(app, &scope, &mut report, |_| {
            super::super::doc::items(&steps).map(|_| ())
        })
        .unwrap();
        assert_eq!(
            queue
                .into_iter()
                .map(|f| f.id.function)
                .collect::<BTreeSet<_>>(),
            images::readable(&[base, alternate].into(), removed)
        );
        images::diagnostics(&report.unavailable_images, removed);
        assert_eq!(report.skipped.len(), usize::from(removed.is_some()));
        if let Some(name) = removed {
            assert!(report.skipped[0].reason.contains(name));
        }
    });
}

#[test]
fn set_file_order_reaches_the_shared_queue_with_reversed_file_control() {
    use atlas_api::NextFunctionSelection;
    let fixture = Fixture::new();
    let path = fixture.dir.join(tiny::REPO).join("sets/ordered.list");
    let first = fixture
        .source
        .nid_of(fixture.source.revision(), "sceTinySplitsSlot")
        .unwrap();
    let second = fixture
        .source
        .nid_of(fixture.source.revision(), "sceTinySplitsRegister")
        .unwrap();
    let queue = |entries: &[&str]| {
        std::fs::write(
            &path,
            format!(
                "schema orbatlas-set/1\n{}",
                entries
                    .iter()
                    .map(|name| format!("libSceTiny:{name} synthetic set order\n"))
                    .collect::<String>()
            ),
        )
        .unwrap();
        let mut attempted = Vec::new();
        let mut roots = Vec::new();
        loop {
            let next = fixture
                .source
                .next_function_selected(
                    fixture.source.revision(),
                    &NextFunctionSelection::Set("ordered".into()),
                    &attempted,
                )
                .unwrap();
            assert!(next.not_answerable.is_empty(), "{next:?}");
            if next.functions.is_empty() {
                break;
            }
            for item in next.functions {
                assert!(!attempted.contains(&item.id));
                if [first.as_str(), second.as_str()].contains(&item.id.function.function.as_str()) {
                    roots.push(item.id.function.function.clone());
                }
                attempted.push(item.id);
            }
        }
        roots
    };
    assert_eq!(
        queue(&["sceTinySplitsSlot", "sceTinySplitsRegister"]),
        [first.clone(), second.clone()]
    );
    assert_eq!(
        queue(&["sceTinySplitsRegister", "sceTinySplitsSlot"]),
        [second, first]
    );
}
