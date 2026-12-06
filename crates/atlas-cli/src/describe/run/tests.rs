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
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().into()
}

struct Fixture {
    dir: TempDir,
    source: App,
    settings: atlas_app::settings::Settings,
}

impl Fixture {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        let out = dir.path().join("build");
        let (flags, also) = tiny::flags();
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
        let root = self.dir.path().join(tiny::REPO);
        let batch = Batch::create(
            &root,
            &self.dir.path().join(format!("model-{serial}")),
            Config {
                model: "synthetic/model".into(),
                author_email: "model@example.invalid".into(),
                branch: format!("models/scripted-{serial}"),
                base: "fixture-base".into(),
                library: id.function.library.clone(),
                functions_per_batch: 50.try_into().unwrap(),
            },
        )?;
        let mut inputs = tiny::inputs(&self.settings);
        inputs.root = batch.worktree().into();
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
        Ok(Session { app, batch })
    }

    fn script(&self, scope: &Scope) -> Vec<(ReviewFunctionId, Value)> {
        let mut attempted = Vec::new();
        let mut script = Vec::new();
        loop {
            let next = self
                .source
                .next_function_after(self.source.revision(), &scope.libraries, &attempted)
                .unwrap();
            if next.functions.is_empty() {
                break;
            }
            for f in next.functions {
                assert!(!attempted.contains(&f.id), "the run cursor must advance");
                attempted.push(f.id.clone());
                if scope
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
                let text = choice(json!(format!("Scripted reading of {name}.")));
                let mut keys: BTreeSet<_> = context
                    .reading
                    .items
                    .iter()
                    .filter(|i| {
                        !i.settled() && i.key != format!("function:{:#x}", context.reading.address)
                    })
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
                                    "ready" | "name" | "arity" | "returns" | "param" | "doc"
                                )
                        })
                        .map(atlas_api::words::step_key),
                );
                let answer = json!({
                    "name":choice(json!(name)), "description":text,
                    "signature":choice(json!({"return_type":returns, "parameter_types":vec!["int";arity as usize], "variadic":false})),
                    "parameters":(0..arity).map(|position| json!({"position":position,"name":choice(json!(format!("arg_{position}"))),"ty":choice(json!("int")),"description":text})).collect::<Vec<_>>(),
                    "return":text,"errors":[],"side_effects":[],"locals":[],"internal_functions":[],"globals":[],
                    "open_items":keys.into_iter().map(|item| json!({"item":item,"reason":choice(json!("Synthetic evidence does not establish this meaning."))})).collect::<Vec<_>>()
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
    let publication = RefCell::new(Publication::default());
    let mut paths = Vec::new();
    let mut open = |id: &ReviewFunctionId, serial| {
        let session = f.open(id, serial)?;
        paths.push(session.batch.worktree().to_path_buf());
        Ok(session)
    };
    let mut report = Report {
        model: "synthetic/model".into(),
        ..Default::default()
    };
    drive(
        &f.source,
        scope,
        limit,
        &mut Services {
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
    (report, transport.requests.into_inner(), paths)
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
        assert!(
            diff.contains("Scripted reading of"),
            "the accepted answer is applied"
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
    assert!(!second_bytes.contains(script[0].1["description"]["value"].as_str().unwrap()));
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
            &mut Services {
                transport: &transport,
                open: &mut |_, _| panic!("skipped work never opens a batch"),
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
    assert_eq!(run(recording.clone(), &scope).skipped, [skipped]);
    let unrelated = Scope {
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
fn a_set_submits_only_its_members_with_unknown_target_control() {
    let fixture = Fixture::new();
    let scope = Scope::read(&fixture.source, tiny::SET).unwrap();
    let members = scope.members.as_ref().unwrap();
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
    assert!(members.contains(&function));
    assert!(Scope::read(&fixture.source, "synthetic-absent-set").is_err());
}
