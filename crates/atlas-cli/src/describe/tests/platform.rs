// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Session selectors over two synthetic firmware dumps; no reference data or owner store.
use super::*;
use atlas_api::{Edit, ReviewFunctionId, Source, StepState, SubmitFunction};
use atlas_app::commands::{measure, project, store, Locator};
use atlas_testkit::{sce, temp::TempDir};

const LIBRARY: &str = "libSceTiny";

fn fixture() -> (TempDir, Locator, atlas_app::settings::Settings) {
    fixture_with_ps4(&[], &[])
}

fn fixture_with_ps4(
    extra: &[&str],
    also: &[&str],
) -> (TempDir, Locator, atlas_app::settings::Settings) {
    let dir = TempDir::new().unwrap();
    let locator = Locator {
        home: Some(dir.join("home")),
        store_var: Some(dir.join("store").into_os_string()),
    };
    let mut io = Io {
        out: &mut Vec::new(),
        err: &mut Vec::new(),
    };
    assert_eq!(
        store::store(
            &store::StoreCommand::Init(dir.join("store")),
            &locator,
            &mut io
        ),
        0
    );
    let root = dir.join("project");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join("orbatlas.toml"),
        format!(
            r#"format = 1
[orbatlas]
commit = "{}"
measuring_digest = "{}"
[data]
measured = "measured"
external = "external"
names = "names"
annotations = "annotations"
sets = "sets"
hardware = "hardware"
[store]
needs = ["ps4/firmware/11.00", "ps5/firmware/13.60"]
"#,
            "a".repeat(40),
            project::running().measuring_digest
        ),
    )
    .unwrap();
    let flags: Vec<_> = ["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"]
        .into_iter()
        .chain(extra.iter().copied())
        .collect();
    for (platform, firmware, image) in [
        (
            "ps4",
            "11.00",
            sce::build_exporting(&dir.join("build4"), &flags, also).unwrap(),
        ),
        (
            "ps5",
            "13.60",
            sce::build_ps5_exporting(
                &dir.join("build5"),
                &[
                    "-fasynchronous-unwind-tables",
                    "-Wl,--eh-frame-hdr",
                    "-DTINY_VERSIONS",
                    "-DTINY_VERSIONS_NEWER",
                ],
                &["sceTinyAddedLater"],
            )
            .unwrap(),
        ),
    ] {
        let dump = dir.join(format!("dump-{platform}"));
        let target = dump.join("system/common/lib/libSceTiny.sprx");
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::copy(&image, &target).unwrap();
        assert_eq!(
            store::store(
                &store::StoreCommand::AddFirmware {
                    dump,
                    platform: platform.into(),
                    firmware: firmware.into(),
                },
                &locator,
                &mut io
            ),
            0
        );
        assert_eq!(
            measure::measure(
                &measure::Measure {
                    image: target,
                    library: LIBRARY.into(),
                    platform: Some(platform.into()),
                    firmware: Some(firmware.into()),
                    source_path: Some("/system/common/lib/libSceTiny.sprx".into()),
                    out: Some(root.join(format!("measured/{platform}/{LIBRARY}"))),
                    ..Default::default()
                },
                &mut io
            ),
            0
        );
    }
    let mut settings = atlas_app::settings::Settings::located().unwrap();
    settings.sce_symbols.dir = dir.join("no-symbol-hints");
    (dir, locator, settings)
}

fn parsed(spec: &crate::Spec, root: &std::path::Path, selectors: &[&str]) -> crate::Parsed {
    let mut args = vec!["--project".into(), root.display().to_string()];
    if spec.name == "describe" {
        args.extend([LIBRARY.into(), "--model".into(), "synthetic/model".into()]);
    }
    args.extend(selectors.iter().map(|s| (*s).into()));
    crate::parse(spec, &args).unwrap()
}

fn tool(app: &dyn Atlas, name: &str, arguments: Value) -> Value {
    let answer = crate::mcp::Server::new(app)
        .call(&json!({"name":name,"arguments":arguments}))
        .unwrap();
    assert_eq!(answer["isError"], false, "{answer}");
    answer
}

fn next(app: &dyn Atlas) -> ReviewFunctionId {
    let answer = tool(app, "next_function", json!({"library":LIBRARY}));
    let text = answer["content"][0]["text"]
        .as_str()
        .unwrap()
        .split_once('\n')
        .unwrap()
        .1;
    let next: atlas_api::NextFunction = serde_json::from_str(text).unwrap();
    next.functions
        .first()
        .expect("synthetic queue has work")
        .id
        .clone()
}

#[test]
fn mcp_platform_queues_reads_and_saves_ps5_with_default_ps4_control() {
    let (dir, locator, settings) = fixture();
    let root = dir.join("project");
    for (selectors, platform, firmware) in [
        (
            vec!["--platform", "ps5", "--firmware", "13.60"],
            "ps5",
            "13.60",
        ),
        (vec!["--platform", "ps5"], "ps5", "13.60"),
        (vec![], "ps4", "11.00"),
    ] {
        let p = parsed(&crate::MCP, &root, &selectors);
        let mut app = crate::open_project(&p, &root, &locator, Ok(settings.clone()))
            .unwrap()
            .app;
        let id = next(&app);
        assert_eq!(
            (id.platform.as_str(), id.firmware.as_str()),
            (platform, firmware)
        );
        assert_eq!(app.submitted_function(&id.function).unwrap(), id);
        let c = tool(
            &app,
            "function_c",
            json!({"library":LIBRARY,"function":id.function.function}),
        );
        assert!(c["content"][0]["text"].as_str().unwrap().len() > 20);
        let listing = app.listing(app.revision(), &id.function).unwrap();
        let line = listing
            .lines
            .iter()
            .find(|line| line.address.is_some())
            .unwrap();
        let source = Source::ModelReading {
            model: "synthetic/model".into(),
            image: listing.image.unwrap(),
            at: format!("{:#x}", line.address.unwrap()),
            insn: atlas_app::reading::instruction_text(
                line.address,
                line.note_at,
                line.line.tokens.iter().map(|t| t.text.as_str()),
            ),
        };
        let mut keys: Vec<_> = app
            .reading(app.revision(), &id.function)
            .unwrap()
            .items
            .into_iter()
            .filter(|item| !item.settled())
            .map(|item| item.key)
            .collect();
        if !id.function.function.starts_with("fn_") {
            keys.extend(
                app.steps(app.revision(), &id.function)
                    .unwrap()
                    .steps
                    .iter()
                    .filter(|step| {
                        step.form
                            && step.state != StepState::Done
                            && step.state != StepState::Waiting
                            && step.kind != "ready"
                    })
                    .map(atlas_api::words::step_key),
            );
        }
        assert!(!keys.is_empty());
        let submission = SubmitFunction {
            against: app.revision(),
            function: id.function.clone(),
            model: "synthetic/model".into(),
            batch: Edit::Batch {
                edits: keys
                    .into_iter()
                    .map(|item| Edit::ReadingOpen {
                        function: id.function.clone(),
                        item,
                        reason: Some("Needs synthetic caller evidence".into()),
                        source: source.clone(),
                    })
                    .collect(),
            },
        };
        let before = super::project::snapshot(&root);
        let result = crate::mcp::submit_tests::submitted(&mut app, &submission);
        assert_eq!(result["isError"], false, "{result}");
        assert!(!result["structuredContent"]["changes"]["files"]
            .as_array()
            .unwrap()
            .is_empty());
        assert!(root
            .join(format!("annotations/{platform}/{firmware}/{LIBRARY}.yaml"))
            .exists());
        let after = super::project::snapshot(&root);
        let changed: Vec<_> = after
            .iter()
            .filter(|(path, bytes)| before.get(*path) != Some(*bytes))
            .map(|(path, _)| path.to_string_lossy())
            .filter(|path| path.starts_with("annotations/") || path.starts_with("names/"))
            .collect();
        assert!(!changed.is_empty());
        assert!(
            changed.iter().all(|path| path
                .starts_with(&format!("annotations/{platform}/{firmware}/"))
                || path.starts_with(&format!("names/{platform}/"))),
            "{changed:?}"
        );
        assert!(app.unsaved(app.revision()).unwrap().is_empty());
        drop(app);
        // Each selector case starts with the same unnamed functions.
        std::fs::remove_dir_all(root.join("annotations")).unwrap();
    }
}

#[test]
fn describe_selectors_cover_both_passes_and_dry_run_with_invalid_selection_controls() {
    let (dir, locator, settings) = fixture();
    let root = dir.join("project");
    for pass in ["first", "doc"] {
        for selectors in [
            vec!["--platform", "ps5"],
            vec!["--platform", "ps5", "--firmware", "13.60"],
            vec![],
        ] {
            let mut selectors = selectors;
            selectors.extend(["--pass", pass]);
            let p = parsed(&crate::DESCRIBE, &root, &selectors);
            let app = crate::open_project(&p, &root, &locator, Ok(settings.clone()))
                .unwrap()
                .app;
            let id = next(&app);
            assert_eq!(
                id.platform,
                if p.value("--platform").is_some() {
                    "ps5"
                } else {
                    "ps4"
                }
            );
            assert_eq!(
                id.firmware,
                if id.platform == "ps5" {
                    "13.60"
                } else {
                    "11.00"
                }
            );
            if pass == "first" {
                // This export exists only in PS5: dropping the dry-run selectors must fail.
                let function = if id.platform == "ps5" {
                    FunctionId::base(LIBRARY, atlas_testkit::nid("sceTinyAddedLater"))
                } else {
                    id.function.clone()
                };
                let transport = super::project::FromContext {
                    refuse: false,
                    calls: RefCell::new(0),
                };
                let mut dry_selectors = selectors.clone();
                dry_selectors.extend(["--dry-run", &function.function]);
                let dry = parsed(&crate::DESCRIBE, &root, &dry_selectors);
                validate(&dry).unwrap();
                let result = project_dry_run(
                    &dry,
                    &locator,
                    Ok(settings.clone()),
                    &function,
                    "synthetic/model",
                    &transport,
                    &mut Io {
                        out: &mut Vec::new(),
                        err: &mut Vec::new(),
                    },
                );
                assert!(result.is_ok(), "{result:?}");
                assert_eq!(*transport.calls.borrow(), 1);
            }
        }
    }
    for spec in [&crate::MCP, &crate::DESCRIBE] {
        for (selectors, expected) in [
            (
                vec!["--platform", "unknown"],
                "unknown is no platform: one of ps4, ps5",
            ),
            (
                vec!["--platform", "ps5", "--firmware", "99.99"],
                "ps5 firmware 99.99 is not needed by this project",
            ),
            (
                vec!["--firmware", "13.60"],
                "ps4 firmware 13.60 is not needed by this project",
            ),
        ] {
            let p = parsed(spec, &root, &selectors);
            let error = crate::open_project(&p, &root, &locator, Ok(settings.clone()))
                .err()
                .unwrap();
            assert_eq!(error, expected);
            assert_eq!(
                error,
                project::open_read_only_on(
                    &root,
                    p.value("--platform"),
                    p.value("--firmware"),
                    &locator,
                    Ok(settings.clone())
                )
                .err()
                .unwrap()
            );
        }
    }
}

#[test]
fn describe_runs_select_platform_in_first_and_committed_doc_pass_with_default_control() {
    let (dir, locator, settings) = fixture();
    let root = dir.join("project");
    let git = |args: &[&str]| {
        let out = atlas_testkit::git::git()
            .arg("-C")
            .arg(&root)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    git(&["init", "-b", "main"]);
    git(&["config", "user.name", "Synthetic Owner"]);
    git(&["config", "user.email", "owner@example.invalid"]);
    git(&["config", "commit.gpgsign", "false"]);
    git(&["add", "."]);
    git(&["commit", "-m", "Synthetic two-platform project"]);

    struct Refuse;
    impl Transport for Refuse {
        fn complete(&self, _: &Value) -> Result<String, transport::Failure> {
            // No acceptance, publication or network request is needed to check routing.
            Err(transport::Failure::Connection)
        }
    }
    for pass in ["first", "doc"] {
        for selected in [true, false] {
            let destination = dir.join(format!("worktrees-{pass}-{selected}"));
            let mut selectors = vec![
                "--pass",
                pass,
                "--branch",
                "models/session",
                "--worktree",
                destination.to_str().unwrap(),
                "--author-email",
                "model@example.invalid",
                "--remote",
                "unused",
                "--limit",
                "1",
            ];
            if selected {
                selectors.extend(["--platform", "ps5", "--firmware", "13.60"]);
            }
            // Each run needs a distinct branch prefix in this synthetic repository.
            let branch = format!("models/{pass}-{selected}");
            selectors[3] = &branch;
            let p = parsed(&crate::DESCRIBE, &root, &selectors);
            validate(&p).unwrap();
            let mut output = Vec::new();
            run::project_with(
                &p,
                "synthetic/model",
                &Refuse,
                &mut Io {
                    out: &mut output,
                    err: &mut Vec::new(),
                },
                &locator,
                settings.clone(),
            )
            .unwrap();
            let report: Value = serde_json::from_slice(&output).unwrap();
            let rows = report[if pass == "first" {
                "functions"
            } else {
                "skipped"
            }]
            .as_array()
            .unwrap();
            assert!(!rows.is_empty(), "{report}");
            for row in rows {
                assert_eq!(row["id"]["platform"], if selected { "ps5" } else { "ps4" });
                assert_eq!(
                    row["id"]["firmware"],
                    if selected { "13.60" } else { "11.00" }
                );
            }
            assert!(report["accepted"].as_array().unwrap().is_empty());
            assert!(report["pull_requests"].as_array().unwrap().is_empty());
        }
    }
}

#[test]
fn set_queue_uses_selected_platform_and_reports_absent_exports_with_default_control() {
    use atlas_api::NextFunctionSelection;
    let (dir, locator, settings) = fixture_with_ps4(&["-DTINY_VERSIONS"], &["sceTinyGrows"]);
    let root = dir.join("project");
    std::fs::create_dir_all(root.join("sets")).unwrap();
    for top in ["system", "system_ex"] {
        std::fs::create_dir_all(root.join("external/ps4libdoc").join(top)).unwrap();
    }
    std::fs::write(root.join("external/ps4libdoc/known-names.json"), "{}").unwrap();
    std::fs::write(
        root.join("sets/one.list"),
        "schema orbatlas-set/1\nlibSceTiny:sceTinyGrows synthetic queue target\n",
    )
    .unwrap();
    let mut present = false;
    for (selectors, platform, firmware) in [
        (
            vec!["--platform", "ps5", "--firmware", "13.60"],
            "ps5",
            "13.60",
        ),
        (vec![], "ps4", "11.00"),
    ] {
        let p = parsed(&crate::MCP, &root, &selectors);
        let app = crate::open_project(&p, &root, &locator, Ok(settings.clone()))
            .unwrap()
            .app;
        let next = app
            .next_function_selected(
                app.revision(),
                &NextFunctionSelection::Set("one".into()),
                &[],
            )
            .unwrap();
        let text = tool(&app, "next_function", json!({"set":"sets/one.list"}));
        let text = text["content"][0]["text"]
            .as_str()
            .unwrap()
            .split_once('\n')
            .unwrap()
            .1;
        assert_eq!(serde_json::from_str::<Value>(text).unwrap(), json!(next));
        for id in next
            .functions
            .iter()
            .map(|f| &f.id)
            .chain(next.not_answerable.iter().map(|f| &f.id))
        {
            assert_eq!(
                (id.platform.as_str(), id.firmware.as_str()),
                (platform, firmware)
            );
        }
        if platform == "ps5" {
            assert!(next.functions.is_empty());
            assert_eq!(next.not_answerable.len(), 1);
            assert!(next.not_answerable[0]
                .reason
                .contains("selected platform/firmware"));
        } else {
            assert!(next.not_answerable.is_empty());
            assert!(
                !next.functions.is_empty(),
                "control: the same export is available on PS4"
            );
            let target =
                FunctionId::base(LIBRARY, app.nid_of(app.revision(), "sceTinyGrows").unwrap());
            let explicit = app
                .next_function_selected(
                    app.revision(),
                    &NextFunctionSelection::Functions(vec![target]),
                    &[],
                )
                .unwrap();
            assert_eq!(
                next, explicit,
                "set and explicit targets share one traversal"
            );
            present = true;
        }
    }
    assert!(present);
    // Removing every measurement on the selected platform must still report the set entry.
    // The PS4 measurement and the project platform/firmware selection remain unchanged.
    std::fs::remove_dir_all(root.join("measured/ps5")).unwrap();
    let p = parsed(
        &crate::MCP,
        &root,
        &["--platform", "ps5", "--firmware", "13.60"],
    );
    let app = crate::open_project(&p, &root, &locator, Ok(settings))
        .unwrap()
        .app;
    let next = app
        .next_function_selected(
            app.revision(),
            &NextFunctionSelection::Set("one".into()),
            &[],
        )
        .unwrap();
    assert!(next.functions.is_empty());
    assert_eq!(next.not_answerable.len(), 1);
    assert_eq!(next.not_answerable[0].id.platform, "ps5");
    assert_eq!(next.not_answerable[0].id.firmware, "13.60");
}

#[test]
fn targeted_mcp_and_describe_ignore_unrelated_firmware_and_refuse_unknown_identities_with_controls()
{
    let (dir, locator, settings) = fixture();
    let root = dir.join("project");
    let other = sce::build_caller_ps5(&dir.join("unrelated-build")).unwrap();
    assert_eq!(
        measure::measure(
            &measure::Measure {
                image: other,
                library: "libSceTinyCaller".into(),
                platform: Some("ps5".into()),
                firmware: Some("12.00".into()),
                source_path: Some("/system/common/lib/libSceTinyCaller.sprx".into()),
                out: Some(root.join("measured/ps5/libSceTinyCaller")),
                ..Default::default()
            },
            &mut Io {
                out: &mut Vec::new(),
                err: &mut Vec::new()
            }
        ),
        0
    );
    let caller4 = sce::build_caller(&dir.join("caller4")).unwrap();
    assert_eq!(
        measure::measure(
            &measure::Measure {
                image: caller4,
                library: "libSceTinyCaller".into(),
                platform: Some("ps4".into()),
                firmware: Some("11.00".into()),
                source_path: Some("/system/common/lib/libSceTinyCaller.sprx".into()),
                out: Some(root.join("measured/ps4/libSceTinyCaller")),
                ..Default::default()
            },
            &mut Io {
                out: &mut Vec::new(),
                err: &mut Vec::new()
            }
        ),
        0
    );
    std::fs::create_dir_all(root.join("sets")).unwrap();
    for top in ["system", "system_ex"] {
        let directory = root.join("external/ps4libdoc").join(top);
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join(".gitkeep"), "").unwrap();
    }
    std::fs::write(root.join("external/ps4libdoc/known-names.json"), "{}").unwrap();
    std::fs::write(
        root.join("sets/one.list"),
        "schema orbatlas-set/1\nlibSceTiny:sceTinyTakesBuffer synthetic target\n",
    )
    .unwrap();
    let p = parsed(
        &crate::MCP,
        &root,
        &["--platform", "ps5", "--firmware", "13.60"],
    );
    let app = crate::open_project(&p, &root, &locator, Ok(settings.clone()))
        .unwrap()
        .app;
    let target = FunctionId::base(LIBRARY, atlas_testkit::nid("sceTinyTakesBuffer"));
    let mut server = crate::mcp::Server::new(&app);
    let unavailable = server
        .call(&json!({"name":"next_function","arguments":{"library":"libSceTinyCaller"}}))
        .unwrap();
    assert_eq!(
        unavailable["isError"], true,
        "control: that firmware really is absent"
    );
    for arguments in [
        json!({"set":"one"}),
        json!({"functions":[target.clone()]}),
        json!({"functions":[{"library":LIBRARY,"function":target.function,"image":"libSceTiny.sprx"}]}),
    ] {
        let answer = server
            .call(&json!({"name":"next_function","arguments":arguments}))
            .unwrap();
        assert_eq!(answer["isError"], false, "{answer}");
        let text = answer["content"][0]["text"]
            .as_str()
            .unwrap()
            .split_once('\n')
            .unwrap()
            .1;
        let next: atlas_api::NextFunction = serde_json::from_str(text).unwrap();
        assert!(!next.functions.is_empty(), "{next:?}");
        assert!(next.not_answerable.is_empty(), "{next:?}");
        assert!(next.unavailable_images.is_empty());
    }
    for bad in [
        FunctionId::base(LIBRARY, "fn_not_hex"),
        FunctionId::base(LIBRARY, "unknown_nid"),
        FunctionId::base("libSceAbsent", &target.function),
        FunctionId::in_image(LIBRARY, &target.function, "missing.sprx"),
    ] {
        let answer = server.call(&json!({"name":"next_function","arguments":{"functions":[target.clone(),bad.clone()]}})).unwrap();
        assert_eq!(answer["isError"], true, "{answer}");
        let error = answer["content"][0]["text"].as_str().unwrap();
        assert!(
            error.contains("functions[2]")
                && error.contains(&bad.library)
                && error.contains(&bad.function),
            "{error}"
        );
    }
    std::fs::write(root.join("sets/mixed.list"), "schema orbatlas-set/1\nlibSceTinyCaller:sceTinyCallerOne valid at another firmware\nlibSceTiny:sceTinyTakesBuffer available target\n").unwrap();
    let answer = tool(&app, "next_function", json!({"set":"mixed"}));
    let text = answer["content"][0]["text"]
        .as_str()
        .unwrap()
        .split_once('\n')
        .unwrap()
        .1;
    let mixed: atlas_api::NextFunction = serde_json::from_str(text).unwrap();
    assert!(!mixed.functions.is_empty());
    assert_eq!(mixed.not_answerable.len(), 1);
    assert_eq!(
        mixed.not_answerable[0].id.function.library,
        "libSceTinyCaller"
    );
    assert!(mixed.not_answerable[0]
        .reason
        .contains("selected platform/firmware"));
    let listed = app
        .function_list(
            app.revision(),
            &atlas_api::ListQuery {
                set: Some("mixed".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(listed
        .groups
        .iter()
        .flat_map(|g| &g.rows)
        .any(|r| r.function == target));
    assert!(listed.unavailable_images.iter().any(|image| {
        image.library == "libSceTinyCaller"
            && image.platform == "ps5"
            && image.firmware == "13.60"
            && image.reason.contains("not measured at")
    }));
    assert!(
        app.function_list(
            app.revision(),
            &atlas_api::ListQuery::of("libSceTinyCaller")
        )
        .is_err(),
        "control: listing the unavailable member alone still fails"
    );
    // Describe's explicit dry-run entry uses the same reading identity validation. No
    // invalid entry may reach the provider, while the valid entry makes one request.
    let transport = super::project::FromContext {
        refuse: false,
        calls: RefCell::new(0),
    };
    for function in [
        FunctionId::base(LIBRARY, "fn_not_hex"),
        FunctionId::base(LIBRARY, "unknown_nid"),
        FunctionId::base("libSceAbsent", &target.function),
        target.clone(),
    ] {
        let p = parsed(
            &crate::DESCRIBE,
            &root,
            &[
                "--platform",
                "ps5",
                "--firmware",
                "13.60",
                "--dry-run",
                &function.function,
            ],
        );
        let result = project_dry_run(
            &p,
            &locator,
            Ok(settings.clone()),
            &function,
            "synthetic/model",
            &transport,
            &mut Io {
                out: &mut Vec::new(),
                err: &mut Vec::new(),
            },
        );
        if function == target {
            assert!(result.is_ok(), "{result:?}");
        } else {
            let why = result.unwrap_err();
            assert!(
                why.contains(&function.function) || why.contains(&function.library),
                "{why}"
            );
        }
    }
    assert_eq!(
        *transport.calls.borrow(),
        1,
        "control: only the valid identity reaches the provider"
    );
    // Both coordinators must survive unrelated firmware and report unavailable members.
    for args in [
        ["init", "-b", "main"].as_slice(),
        &["config", "user.name", "Synthetic Owner"],
        &["config", "user.email", "owner@example.invalid"],
        &["config", "commit.gpgsign", "false"],
        &["add", "."],
        &["commit", "-m", "Synthetic selected queue"],
    ] {
        assert!(atlas_testkit::git::git()
            .arg("-C")
            .arg(&root)
            .args(args)
            .output()
            .unwrap()
            .status
            .success());
    }
    struct Refuse;
    impl Transport for Refuse {
        fn complete(&self, _: &Value) -> Result<String, transport::Failure> {
            Err(transport::Failure::Connection)
        }
    }
    for (pass, set, skipped) in [
        ("first", "one", 0),
        ("first", "mixed", 1),
        ("doc", "one", 1),
        ("doc", "mixed", 2),
    ] {
        let destination = dir.join(format!("worktrees-{pass}-{set}"));
        let branch = format!("models/{pass}-{set}");
        let mut p = parsed(
            &crate::DESCRIBE,
            &root,
            &[
                "--pass",
                pass,
                "--platform",
                "ps5",
                "--firmware",
                "13.60",
                "--branch",
                &branch,
                "--worktree",
                destination.to_str().unwrap(),
                "--author-email",
                "model@example.invalid",
                "--remote",
                "unused",
                "--limit",
                "1",
            ],
        );
        p.positional[0] = set.into();
        let mut output = Vec::new();
        run::project_with(
            &p,
            "synthetic/model",
            &Refuse,
            &mut Io {
                out: &mut output,
                err: &mut Vec::new(),
            },
            &locator,
            settings.clone(),
        )
        .unwrap();
        let report: Value = serde_json::from_slice(&output).unwrap();
        assert_eq!(report["error"], Value::Null, "{report}");
        assert_eq!(
            report["functions"].as_array().unwrap().len(),
            usize::from(pass == "first"),
            "{report}"
        );
        assert_eq!(
            report["skipped"].as_array().unwrap().len(),
            skipped,
            "{report}"
        );
        if set == "mixed" {
            assert_eq!(
                report["skipped"][0]["id"]["function"]["library"],
                "libSceTinyCaller"
            );
        }
        if pass == "doc" {
            assert!(
                report["skipped"].as_array().unwrap().iter().any(|row| {
                    row["id"]["function"]["library"] == LIBRARY
                        && row["id"]["function"]["function"] == target.function
                        && row["id"]["platform"] == "ps5"
                        && row["id"]["firmware"] == "13.60"
                }),
                "available members still reach documentation eligibility: {report}"
            );
        }
    }
}
