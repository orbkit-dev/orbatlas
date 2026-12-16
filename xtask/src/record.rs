//! `record`: atlas-fake's committed recording (crates/atlas-fake/recordings/tiny.json), asked of
//! atlas-app over the synthetic project built from tiny.c (atlas_app::tiny, its modules built by
//! atlas-testkit with the pinned LLVM). No code of Sony's, no text of FreeBSD's and no host path
//! enters it, so it may be committed. `--check` fails on any difference.
//!
//! The questions are found by asking: every token, call and local of each function recorded whole,
//! every step, every subject with a source and each pick its form offers, the layouts, the module
//! state, the constants, the project, and one command of every kind. They are then asked again of
//! a fresh atlas-app (atlas_fake::replay::ask), each command of one of its own, which is how
//! atlas-app's test asks the committed questions (crates/atlas-app/tests/atlas.rs).

use std::path::{Path, PathBuf};

use atlas_api::{
    Atlas, BindTarget, CallAt, Edit, Family, FormFor, FunctionId, ListQuery, ListView, LocalId,
    Part, Source, StepAt, Subject, TokenAt, TrialAsk, View,
};
use atlas_app::api::function::{asks, default_pick, first_pick};
use atlas_app::tiny;
use atlas_fake::replay::{self, Questions};
use atlas_fake::{typed, Recording};

pub fn recording_file() -> PathBuf {
    crate::tools::root().join("crates/atlas-fake/recordings/tiny.json")
}

/// The stale project's recording (ATL-12).
pub fn stale_file() -> PathBuf {
    crate::tools::root().join("crates/atlas-fake/recordings/stale.json")
}

/// The review project's recording (ATL-51).
pub fn review_file() -> PathBuf {
    crate::tools::root().join("crates/atlas-fake/recordings/review.json")
}

/// The recording of tiny's project measured on both platforms (ATL-66.7).
pub fn both_file() -> PathBuf {
    crate::tools::root().join("crates/atlas-fake/recordings/both.json")
}

pub fn run(args: &[String]) -> Result<(), String> {
    if matches!(args, [a] if a == "--review-model-snapshot") {
        return crate::screenshots::review_model_run();
    }
    let (check, review_only) = match args {
        [] => (false, false),
        [a] if a == "--check" => (true, false),
        [a] if a == "--review" => (false, true),
        [a, b] if (a == "--check" && b == "--review") || (a == "--review" && b == "--check") => {
            (true, true)
        }
        other => return Err(format!("record takes --check and --review, not {other:?}")),
    };
    let scratch = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    if review_only {
        let made = (|| {
            let _open = project(&scratch)?;
            let recording = review(&scratch)?;
            let mut text = serde_json::to_string_pretty(&recording).map_err(|e| e.to_string())?;
            text.push('\n');
            Ok::<_, String>(text)
        })();
        let _ = std::fs::remove_dir_all(&scratch);
        let text = made?;
        let path = review_file();
        if check {
            let was = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
            if was != text {
                return Err("review recording differs: run `cargo xtask record --review`".into());
            }
        } else {
            std::fs::write(&path, text).map_err(|e| e.to_string())?;
        }
        println!(
            "record: {}{}",
            path.display(),
            if check {
                " is what atlas-app answers"
            } else {
                ""
            }
        );
        return Ok(());
    }
    let made = render(&scratch);
    let _ = std::fs::remove_dir_all(&scratch);
    let (text, stale, review, both, gaps) = made?;
    let files = [
        (recording_file(), text),
        (stale_file(), stale),
        (review_file(), review),
        (both_file(), both),
    ];
    if check {
        for (path, text) in &files {
            let was =
                std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
            if was != *text {
                return Err(format!(
                    "{} differs from what atlas-app answers: run `cargo xtask record`",
                    path.display()
                ));
            }
            println!("record: {} is what atlas-app answers", path.display());
        }
        return record_outputs(true);
    }
    for (path, text) in &files {
        std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        println!("record: {}", path.display());
    }
    println!("record: {} gaps", gaps.len());
    for g in gaps {
        println!("  {g}");
    }
    record_outputs(false)
}

/// The outputs recording shares the same entry point as the API recordings. Its writer is
/// selected explicitly; a normal test run only reads the snapshot.
fn record_outputs(check: bool) -> Result<(), String> {
    let mut command = crate::tools::command(crate::tools::require("cargo-nextest")?);
    command.current_dir(crate::tools::root()).args([
        "nextest",
        "run",
        "--package",
        "atlas-app",
        "--test",
        "outputs",
        "-E",
        if check {
            "test(=tinys_outputs_are_the_recorded_ones)"
        } else {
            "test(=record_tiny_outputs)"
        },
    ]);
    if check {
        command.env_remove("ORBATLAS_RECORD");
    } else {
        command
            .args(["--run-ignored", "ignored-only"])
            .env("ORBATLAS_RECORD", "tiny-outputs");
    }
    let status = command
        .status()
        .map_err(|e| format!("record outputs: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("record outputs: the synthetic outputs refused".into())
    }
}

/// The pinned tools, located as the application locates them, from the workspace's pins.toml.
pub fn settings() -> Result<atlas_app::settings::Settings, String> {
    let pins = atlas_testkit::pins::Pins::workspace()?;
    let cache = atlas_testkit::pins::Cache::from_env()?;
    atlas_app::settings::Settings::from_pins(&pins, &cache).map_err(String::from)
}

/// tiny.c's modules, built into `out` by the pinned LLVM.
pub fn modules(out: &Path) -> Result<tiny::Modules, String> {
    use atlas_testkit::sce;
    let (flags, also) = tiny::flags();
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    let apart = out.join("unmeasured");
    let copy_flags = tiny::copy_flags();
    let copy_flags: Vec<&str> = copy_flags.iter().map(String::as_str).collect();
    Ok(tiny::Modules {
        // ATL-100.7: tiny's code in another image, for the identity kind.
        copy: Some(sce::build_copy_as(
            &out.join("copy"),
            &copy_flags,
            &tiny::TINY_COPY_EXPORTS,
            tiny::TINY_COPY,
        )?),
        tiny: sce::build_exporting(out, &flags, &also)?,
        caller: sce::build_caller(out)?,
        unmeasured: sce::build_exporting_as(&apart, &[], &[], tiny::TINY_UNMEASURED)?,
        shells: tiny::SHELLS
            .iter()
            .map(|(p, ns, name, members)| {
                let file = atlas_testkit::cil::assembly_file(
                    &out.join("shell"),
                    p,
                    &[(ns, name, members)],
                )?;
                Ok((p.to_string(), file))
            })
            .collect::<Result<_, String>>()?,
        ps5: Some(sce::build_ps5(&out.join("ps5"), &flags)?),
        outer: sce::build_caller_as(&apart, tiny::TINY_OUTER, tiny::TINY_UNMEASURED)?,
    })
}

/// The synthetic project in `scratch`, built, and a way to open it again.
pub fn project(scratch: &Path) -> Result<impl FnMut() -> Result<Box<dyn Atlas>, String>, String> {
    let settings = settings()?;
    let built = modules(&scratch.join("build"))?;
    tiny::build(scratch, &built, &settings)?;
    let scratch = scratch.to_path_buf();
    Ok(
        move || -> Result<Box<dyn Atlas>, String> {
            Ok(Box::new(tiny::open(&scratch, &settings)?))
        },
    )
}

/// The recordings' texts, as committed (tiny's, the stale project's, the review project's and the
/// one measured on both platforms), and the fake's gaps in them.
#[allow(clippy::type_complexity)]
pub fn render(scratch: &Path) -> Result<(String, String, String, String, Vec<String>), String> {
    let mut open = project(scratch)?;
    let q = {
        let a = open()?;
        questions(a.as_ref())?
    };
    let r = replay::ask(&q, &mut open)?;
    let s = stale(scratch)?;
    let v = review(scratch)?;
    let b = both(scratch)?;
    let mut gaps = atlas_fake::Fake::new(r.clone()).gaps();
    // ATL-66.7: every entry offered to take there has its answer.
    gaps.extend(
        atlas_fake::Fake::new(b.clone())
            .gaps()
            .into_iter()
            .filter(|g| g.starts_with("no answer to the take")),
    );
    gaps.extend(atlas_fake::job_gaps(&[&r, &s, &v]));
    let text = |r: &Recording| -> Result<String, String> {
        let mut text = serde_json::to_string_pretty(r).map_err(|e| e.to_string())?;
        text.push('\n');
        Ok(text)
    };
    Ok((text(&r)?, text(&s)?, text(&v)?, text(&b)?, gaps))
}

/// The review project's questions (ATL-51): the project, and each job of `tiny::review_jobs`.
pub fn review_questions() -> Questions {
    Questions {
        recorded_from: "atlas-app over tiny's project as a git repository with pull requests \
                        (atlas_app::tiny::review), built from tiny.c by atlas-testkit (`cargo \
                        xtask record`)"
            .into(),
        project: true,
        pull_requests: true,
        jobs: tiny::review_jobs(),
        ..Questions::default()
    }
}

/// The review project's recording, of a review project made afresh from the one in `scratch`.
pub fn review(scratch: &Path) -> Result<Recording, String> {
    let settings = settings()?;
    let dir = tiny::review(scratch)?;
    let mut open = move || -> Result<Box<dyn Atlas>, String> {
        Ok(Box::new(tiny::open_review(&dir, &settings)?))
    };
    replay::ask(&review_questions(), &mut open)
}

/// The stale project's questions (ATL-12): the project, as opening it noticed its measured/ was
/// made with another digest, and each job of `tiny::stale_jobs`.
pub fn stale_questions() -> Questions {
    Questions {
        recorded_from: "atlas-app over tiny's project made stale (atlas_app::tiny::stale), \
                        built from tiny.c by atlas-testkit (`cargo xtask record`)"
            .into(),
        project: true,
        progress: true,
        dumps: vec!["../dump".into()],
        jobs: tiny::stale_jobs(),
        ..Questions::default()
    }
}

/// The stale project's recording, of a stale project made afresh from the one in `scratch`.
pub fn stale(scratch: &Path) -> Result<Recording, String> {
    let settings = settings()?;
    let dir = tiny::stale(scratch)?;
    let mut open = move || -> Result<Box<dyn Atlas>, String> {
        Ok(Box::new(tiny::open_stale(&dir, &settings)?))
    };
    replay::ask(&stale_questions(), &mut open)
}

/// ATL-55.11, board `Unnamed`: names typed for a function known only by its NID (synthetic: none
/// hashes to one of tiny's), whose NIDs the recording holds; and searches that find nothing, so
/// the queue's close matches are drawn.
pub const TYPED_NAMES: [&str; 2] = ["sceTinyGetObject", "sceTinyGetObj"];
/// A search no name of tiny's holds, a letter swapped from one that does (board `States`).
pub const NO_MATCH: &str = "Tkaes";

fn once<T: PartialEq>(v: &mut Vec<T>, x: T) {
    if !v.contains(&x) {
        v.push(x);
    }
}

fn f(name: &str) -> FunctionId {
    FunctionId::base(tiny::TINY, atlas_testkit::nid(name))
}

/// The functions recorded whole: the one the views are asked about, the one a FreeBSD page is
/// written for, the one whose argument is a structure, the one with a merged variable, the one
/// whose argument a set of constants is bound to, one that reads a global, and the one whose stack
/// protector the C folds (ATL-24), the one that passes a function by its address (ATL-25), and the
/// one that runs tiny's device init by pthread_once (ATL-29, ATL-30), the two a person splits a
/// local of (ATL-45), and the errno-wrapper whose ERRORS are carried as the values it returns
/// (ATL-57), and the one only sce_symbols names (ATL-65, decision-20); the one measured with no
/// argument and named with no list (ATL-76); the one only a string of its image names (ATL-59.5);
/// the set tiny's member in libSceTinyCaller (ATL-74); and the one whose result takes values its
/// code returns and a caller compares it with (ATL-86); the one whose errors list a code Sony's
/// image (tiny's synthetic shell) names, which its errors step proposes (decision-25).
fn whole() -> Vec<FunctionId> {
    [
        tiny::TINY_FUNCTION,
        tiny::TINY_PAGE,
        tiny::TINY_LAYOUT_FUNCTION,
        tiny::TINY_MERGED,
        "sceTinyTakesMode",
        tiny::TINY_OBJECT_READER,
        tiny::TINY_IMPORT_READER,
        tiny::TINY_STRUCTURE_LOCAL,
        tiny::TINY_CANARY,
        tiny::TINY_PASSES,
        tiny::TINY_DEVICE,
        tiny::TINY_SPLIT_REGISTER,
        tiny::TINY_SPLIT_SLOT,
        tiny::TINY_ERRNO,
        tiny::TINY_LONE,
        tiny::TINY_NO_ARGUMENTS,
        tiny::TINY_STRING_NAMED,
        tiny::TINY_RESULT_VALUES,
        tiny::TINY_ERRORS,
    ]
    .iter()
    .map(|n| f(n))
    .chain([
        FunctionId::base(tiny::TINY, GLOBAL_READER),
        // ATL-74: the set's member in libSceTinyCaller, which its queue opens there.
        FunctionId::base(tiny::TINY_CALLER, atlas_testkit::nid(tiny::SET_CALLER)),
    ])
    .collect()
}

/// The export of tiny.c whose C reads a global of the image's data (by its NID: tiny.c exports it
/// under no name ps4libdoc knows).
const GLOBAL_READER: &str = "daSK3+x2RDQ";

/// A form's checks, once each.
fn form(a: &dyn Atlas, q: &mut Questions, of: FormFor) {
    if q.source_forms.contains(&of) {
        return;
    }
    if let Ok(sf) = a.source_form(a.revision(), &of) {
        for ask in asks(&sf) {
            once(&mut q.checks, ask);
        }
    }
    q.source_forms.push(of);
}

/// Every question the recording answers, found by asking `a`.
fn questions(a: &dyn Atlas) -> Result<Questions, String> {
    let lib = tiny::TINY.to_string();
    let plan = Plan {
        library: lib.clone(),
        whole: whole(),
        callees_of: vec![f(tiny::TINY_SPLIT_SLOT)],
        recorded_from: "atlas-app over the synthetic project of atlas_app::tiny, built from \
                        tiny.c by atlas-testkit (`cargo xtask record`)"
            .into(),
        versions: vec![lib.clone(), tiny::TINY_CALLER.into()],
        lists: vec![
            ListQuery::of(&lib),
            ListQuery {
                view: ListView::Named,
                search: "Takes".into(),
                ..ListQuery::of(&lib)
            },
            // ATL-74: the set from every library, which names none; searched, a row of the other.
            ListQuery {
                set: Some(tiny::SET.into()),
                ..ListQuery::default()
            },
            ListQuery {
                set: Some(tiny::SET.into()),
                search: atlas_testkit::nid(tiny::SET_CALLER)[..5].to_string(),
                ..ListQuery::default()
            },
            // ATL-55.6: the queue's search, by a name and by a NID.
            ListQuery {
                search: "Takes".into(),
                ..ListQuery::of(&lib)
            },
            ListQuery {
                search: "MJ0kZ".into(),
                ..ListQuery::of(&lib)
            },
            // ATL-65: by the name sce_symbols proposes for a row that reads its NID.
            ListQuery {
                search: "LoneA".into(),
                ..ListQuery::of(&lib)
            },
            // ATL-55.11, board `States`: a search that finds nothing, in the library and in the
            // set, its close matches drawn from the list unsearched.
            ListQuery {
                search: NO_MATCH.into(),
                ..ListQuery::of(&lib)
            },
            ListQuery {
                set: Some(tiny::SET.into()),
                search: NO_MATCH.into(),
                ..ListQuery::default()
            },
            // ATL-14: a library opened beside the first, one with no names file yet.
            ListQuery::of(tiny::TINY_CALLER),
            // ATL-39: the starts the image does not export.
            ListQuery {
                view: ListView::Internal,
                ..ListQuery::of(&lib)
            },
            // ATL-66.5: narrowed by where each NID is exported, PS4 alone, PS5 alone, both.
            ListQuery {
                on: Some(atlas_api::OnPlatforms::Only {
                    platform: "ps4".into(),
                }),
                ..ListQuery::of(&lib)
            },
            ListQuery {
                on: Some(atlas_api::OnPlatforms::Only {
                    platform: "ps5".into(),
                }),
                ..ListQuery::of(&lib)
            },
            ListQuery {
                on: Some(atlas_api::OnPlatforms::Both),
                ..ListQuery::of(&lib)
            },
        ],
    };
    let mut q = found(a, &plan, &tiny_families, &tiny_bindings)?;
    // ABI-136.22: an export of a library nothing measures, its C and its listing read only in
    // the store's image of it, the image a line of it cited is read in.
    let unmeasured = FunctionId::base(
        tiny::TINY_UNMEASURED,
        atlas_testkit::nid(tiny::TINY_FUNCTION),
    );
    if !q.c.contains(&unmeasured) {
        ask_function(a, &unmeasured, &mut q)?;
    }
    once(&mut q.lists, ListQuery::of(tiny::TINY_UNMEASURED));
    // ATL-42: the image's structures, asked by the first function recorded, and each one's table.
    if let Some(first) = whole().first() {
        q.image_structures.push(first.clone());
        if let Ok(l) = a.image_structures(a.revision(), first) {
            for s in l.structures {
                q.structure_tables.push(atlas_api::StructureAt {
                    function: first.clone(),
                    name: s.name,
                });
            }
        }
        // ATL-55.9: each gap's proposal tried on the C of the first function that uses the
        // structure (Module state's after-preview).
        for at in q.structure_tables.clone() {
            if let Ok(t) = a.image_structure(a.revision(), &at) {
                if let Some(user) = t.users.first() {
                    for p in t.rows.iter().flat_map(|r| &r.proposals) {
                        once(
                            &mut q.edit_trials,
                            atlas_api::EditTrial {
                                of: atlas_api::TrialOf::Code {
                                    function: user.clone(),
                                },
                                edits: vec![p.edit.clone()],
                            },
                        );
                    }
                }
            }
        }
        // ATL-44: the size of each type a table holds or proposes, and of those a test types.
        let mut spellings: Vec<String> = Vec::new();
        for at in &q.structure_tables {
            if let Ok(t) = a.image_structure(a.revision(), at) {
                spellings.push(at.name.clone());
                for r in &t.rows {
                    spellings.extend(r.ty.clone());
                    spellings.extend(r.proposals.iter().filter_map(|p| p.ty.clone()));
                }
            }
        }
        spellings.extend(typed::FIELD_TYPES.iter().map(|t| t.to_string()));
        spellings.push(typed::VARIABLE_NARROW.to_string());
        spellings.push(typed::VARIABLE_POINTER.to_string());
        spellings.push(typed::VARIABLE_UNTOLD.to_string());
        // ATL-55.9: and by the function each API structure is the argument of, as a field's panel
        // holds a type typed to the field's bytes.
        let mut asked = vec![first.clone()];
        for key in &q.layout {
            if let Some(of) = a.layout(a.revision(), key).ok().and_then(|l| l.of) {
                if !asked.contains(&of.function) {
                    asked.push(of.function);
                }
            }
        }
        for function in asked {
            for spelling in &spellings {
                let at = atlas_api::TypeSizeAt {
                    function: function.clone(),
                    spelling: spelling.clone(),
                };
                if !q.type_sizes.contains(&at) {
                    q.type_sizes.push(at);
                }
            }
        }
    }
    // Owner, 2026-10-16: the cards Name…'s type warns by, of the global reader: a type the
    // decompiler is told nothing of, and one it knows.
    for name in [typed::VARIABLE_UNTOLD, typed::VARIABLE_NARROW] {
        once(
            &mut q.types,
            atlas_api::TypeAt {
                function: FunctionId::base(tiny::TINY, GLOBAL_READER),
                name: name.into(),
            },
        );
    }
    // ATL-66.5: each function recorded whole, on the other platform; and the project with its
    // session on PS5, where tiny measures nothing: ATL-77, its set's list there, every member not
    // measured.
    q.other_sides = whole();
    q.platforms = vec![(
        "ps5".to_string(),
        Questions {
            recorded_from: q.recorded_from.clone(),
            project: true,
            progress: true,
            lists: vec![
                ListQuery::of(&lib),
                ListQuery {
                    set: Some(tiny::SET.into()),
                    ..ListQuery::default()
                },
            ],
            versions: vec![lib.clone()],
            ..Questions::default()
        },
    )];
    // The functions with a note, every library, as the palette and atlas-cli notes ask.
    q.notes = true;
    address_questions(a, &mut q);
    own_questions(a, &mut q);
    values_questions(a, &mut q);
    in_place_questions(a, &mut q);
    type_links(a, &mut q, None);
    let answered = replay::ask_queries(&q, a);
    q.commands = commands(a, &answered)?;
    submission_questions(a, &answered, &mut q)?;
    // The pending names use Apply's commands, with the same sources and no history.
    for edit in &q.commands {
        let (function, edit) = match edit {
            Edit::GlobalVariable { function, .. }
            | Edit::GlobalInstance { function, .. }
            | Edit::Object { function, .. }
            | Edit::Global { function, .. } => (
                function,
                Edit::Batch {
                    edits: vec![edit.clone()],
                },
            ),
            Edit::SplitLocal { function, .. } | Edit::Value { function, .. } => {
                (function, edit.clone())
            }
            _ => continue,
        };
        if answered.c.iter().any(|c| c.function == *function) {
            once(
                &mut q.trials,
                TrialAsk::Edits {
                    function: function.clone(),
                    edit: Box::new(edit),
                },
            );
        }
    }
    pending_questions(&answered, &mut q);
    // ATL-55.4: and of each command of a function's entry, as a person types it.
    for e in q.commands.iter().filter(|e| e.function().is_some()) {
        once(&mut q.edit_previews, e.clone());
    }
    // ATL-12: Regenerate, which fails here (no image of the store's system/common/lib exports
    // libSceTinyOuter) and leaves measured/ as it was.
    q.jobs = vec![atlas_api::Job::Regenerate];
    // ATL-59.12: Find over the whole library: a text several functions' C holds, one none
    // holds, and nothing typed, which is refused.
    for text in ["10054", "no_such_name_anywhere", ""] {
        q.jobs.push(atlas_api::Job::Find {
            library: tiny::TINY.to_string(),
            text: text.to_string(),
        });
    }
    setup_commands(&answered, &mut q);
    Ok(q)
}

/// atl-108.8: the commands a person makes one after another, each asked once the ones before it
/// are applied (replay's setups): the page function's first page proposed under SEE ALSO removed
/// once it is added, and the first local typed as a structure of the image once Customize
/// variable's Make it has made the structure (what its Apply then sends).
fn setup_commands(r: &Recording, q: &mut Questions) {
    let mut add = |edit: Edit, setup: Vec<Edit>| {
        once(&mut q.commands, edit.clone());
        once(&mut q.setups, (edit, setup));
    };
    let page_function = f(tiny::TINY_PAGE);
    let proposed = r
        .function_views
        .fill_ins
        .iter()
        .filter(|(at, _)| at.function == page_function)
        .find_map(|(_, fill)| fill.as_ref().ok()?.see_also.as_ref()?.proposed.first());
    if let Some(page) = proposed {
        let see = |listed: bool| Edit::SeeAlso {
            function: page_function.clone(),
            page: page.clone(),
            listed,
        };
        add(see(false), vec![see(true)]);
    }
    if let Some(form) = r.forms.first() {
        let source = form.source.pick.clone();
        let structure = Edit::ImageStructure {
            function: form.local.function.clone(),
            name: typed::IMAGE_STRUCTURE.into(),
            size: typed::IMAGE_STRUCTURE_SIZE,
            source: source.clone(),
        };
        let retyped = Edit::Local(atlas_api::CustomizeLocal {
            local: form.local.clone(),
            name: typed::local(0),
            ty: format!("struct {}", typed::IMAGE_STRUCTURE),
            array: None,
            source,
        });
        add(retyped, vec![structure]);
    }
}

/// The panels' pending values, including a split with only its first rows named and a global
/// structure and its field named together. Sources are exactly the forms' offered readings.
pub(crate) fn pending_questions(r: &Recording, q: &mut Questions) {
    let mut add = |function: &FunctionId, edit: Edit| {
        once(
            &mut q.trials,
            TrialAsk::Edits {
                function: function.clone(),
                edit: Box::new(edit),
            },
        );
    };
    for c in &r.c {
        for (k, value) in c.values.iter().enumerate() {
            let Some(storage) = &value.storage else {
                continue;
            };
            let source = c
                .lines
                .iter()
                .flat_map(|l| &l.tokens)
                .filter(|t| t.value == Some(k))
                .find_map(|t| match &t.subject {
                    Some(Subject::Local { storage }) => r
                        .forms
                        .iter()
                        .find(|f| f.local.function == c.function && f.local.storage == *storage)
                        .map(|f| f.source.pick.clone()),
                    _ => None,
                });
            if let Some(source) = source {
                let edit = Edit::Value {
                    function: c.function.clone(),
                    storage: storage.clone(),
                    name: typed::value(k),
                    source,
                };
                // Apply keeps the same offered source as the trial, not the function entry.
                once(&mut q.commands, edit.clone());
                add(&c.function, edit);
            }
        }
    }
    for (local, panel) in &r.code_views.split_panels {
        let Ok(panel) = panel else { continue };
        let Some(source) = panel.source.as_ref().map(|s| s.pick.clone()) else {
            continue;
        };
        let keys: std::collections::HashSet<_> = panel
            .definitions
            .iter()
            .filter_map(|d| d.key.as_ref())
            .collect();
        let mut parts: Vec<atlas_api::SplitPart> = Vec::new();
        for d in panel.definitions.iter().filter(|_| keys.len() >= 2) {
            let Some(storage) = &d.key else { continue };
            if parts.iter().any(|p| p.storage == *storage) {
                continue;
            }
            let k = parts.len();
            parts.push(atlas_api::SplitPart {
                storage: storage.clone(),
                range: None,
                name: typed::split(k),
                ty: d.ty.clone(),
            });
            add(
                &local.function,
                Edit::SplitLocal {
                    function: local.function.clone(),
                    parts: parts.clone(),
                    source: source.clone(),
                },
            );
            if let Some(ty) = typed::SPLIT_TYPES.get(k) {
                parts[k].ty = Some((*ty).to_string());
                add(
                    &local.function,
                    Edit::SplitLocal {
                        function: local.function.clone(),
                        parts: parts.clone(),
                        source: source.clone(),
                    },
                );
            }
        }
        let mut parts = Vec::new();
        for (k, range) in panel
            .ranges
            .iter()
            .enumerate()
            .filter(|_| panel.ranges.len() >= 2)
        {
            parts.push(atlas_api::SplitPart {
                storage: local.storage.clone(),
                range: Some((range.from, range.to)),
                name: typed::split(k),
                ty: range
                    .ty
                    .clone()
                    .or_else(|| range.inferred.as_ref().map(|(t, _)| t.clone())),
            });
            add(
                &local.function,
                Edit::SplitLocal {
                    function: local.function.clone(),
                    parts: parts.clone(),
                    source: source.clone(),
                },
            );
        }
    }
    for (token, proposal) in &r.code_views.globals {
        let Ok(g) = proposal else { continue };
        if g.object.is_some() {
            continue;
        }
        let Some(source) = g.source.as_ref().map(|s| s.pick.clone()) else {
            continue;
        };
        if g.width == Some(8) {
            // Name… before Make it: the pointer spelling typed in the guide, without a
            // structure made yet. Apply and Make it are separate choices.
            add(
                &token.function,
                Edit::Batch {
                    edits: vec![Edit::GlobalVariable {
                        function: token.function.clone(),
                        at: g.address,
                        size: 8,
                        name: typed::VARIABLE.into(),
                        ty: Some(format!("{} *", typed::POINTEE)),
                        source: source.clone(),
                        structure: None,
                    }],
                },
            );
        }
        let global = Edit::Global {
            function: token.function.clone(),
            at: g.start,
            size: g.size,
            name: typed::GLOBAL.into(),
            source: source.clone(),
        };
        for field in [None, Some(typed::GLOBAL_FIELD)] {
            let mut edits = vec![global.clone()];
            if let Some(field) = field {
                edits.push(Edit::GlobalField {
                    function: token.function.clone(),
                    at: g.start,
                    offset: g.offset,
                    size: g.width.unwrap_or(8),
                    part: Part::Name,
                    text: field.into(),
                    source: source.clone(),
                });
            }
            add(&token.function, Edit::Batch { edits });
        }
    }
}

/// ATL-103: an address the palette is typed, past every function of tiny's image.
pub const NO_FUNCTION_AT: u64 = 0x10_0000;

/// ATL-103: the addresses typed into the palette: each unexported function of tiny recorded
/// (tiny_device_init, fn_ba0, which no call of the image reaches, among them) at its start and
/// inside it, the first export recorded the same, and the control, an address in no function.
fn address_questions(a: &dyn Atlas, q: &mut Questions) {
    let at = a.revision();
    let lib = tiny::TINY.to_string();
    let export = whole().into_iter().next();
    let functions: Vec<FunctionId> =
        q.c.iter()
            .filter(|g| g.library == lib && g.function.starts_with("fn_"))
            .cloned()
            .chain(export)
            .collect();
    for g in functions {
        let Ok(c) = a.function_c(at, &g) else {
            continue;
        };
        once(&mut q.functions_at, (lib.clone(), c.address));
        once(&mut q.functions_at, (lib.clone(), c.address + 4));
    }
    once(&mut q.functions_at, (lib, NO_FUNCTION_AT));
}

/// ATL-85: a type of its own made from sceTinyTakesPath's return type step as the family panel
/// makes it: the function, the base its form proposes (one value at a time), the source its type
/// is offered to rest on, and the call sites each row is proposed.
struct OwnPlan {
    function: FunctionId,
    base: String,
    source: Option<Source>,
    sites: atlas_api::CallSites,
}

fn own_plan(a: &dyn Atlas) -> Option<OwnPlan> {
    let at = a.revision();
    let function = f(typed::own::FUNCTION);
    let steps = a.steps(at, &function).ok()?;
    let step = steps.steps.iter().position(|s| s.kind == "returns")?;
    let fill = a
        .fill_in(
            at,
            &StepAt {
                function: function.clone(),
                step,
            },
        )
        .ok()?;
    let own = fill.own?;
    Some(OwnPlan {
        base: own.base.unwrap_or_else(|| "int32_t".into()),
        source: own.source.map(|l| l.pick),
        sites: a.call_sites(at, &function).ok()?,
        function,
    })
}

/// ATL-85: the rows of the type of its own as the panel asks them as they are typed: the second
/// with no source yet (refused at it), and both sourced.
fn own_questions(a: &dyn Atlas, q: &mut Questions) {
    let Some(p) = own_plan(a) else {
        return;
    };
    for sourced in [[true, false], [true, true]] {
        once(
            &mut q.value_rows,
            atlas_api::RowsAsk {
                library: tiny::TINY.into(),
                base: p.base.clone(),
                rows: typed::own::rows(&p.sites, sourced),
                set: None,
                was: None,
            },
        );
    }
}

/// ATL-86: what fnFlagsGate's return type step offers for a type of its own, its values proposed.
fn values_plan(a: &dyn Atlas) -> Option<atlas_api::OwnType> {
    let at = a.revision();
    let function = f(typed::values::FUNCTION);
    let steps = a.steps(at, &function).ok()?;
    let step = steps.steps.iter().position(|s| s.kind == "returns")?;
    a.fill_in(at, &StepAt { function, step }).ok()?.own
}

/// ATL-86: the rows the panel proposes, as it asks them before anything is typed (each refused
/// at its name), and the row kept once named and sourced.
fn values_questions(a: &dyn Atlas, q: &mut Questions) {
    let Some(own) = values_plan(a) else {
        return;
    };
    for rows in [typed::values::proposed(&own), typed::values::kept(&own)] {
        once(
            &mut q.value_rows,
            atlas_api::RowsAsk {
                library: tiny::TINY.into(),
                base: own.base.clone().unwrap_or_else(|| "int32_t".into()),
                rows,
                set: None,
                was: None,
            },
        );
    }
}

/// ATL-85: the type of its own made in one edit, its rows each with its source; refused at the
/// row with none; and a family of one's own made in Constants' panel, named and nothing more.
/// ATL-86: the type of its own made from the values proposed, one kept.
fn own_commands(a: &dyn Atlas, add: &mut dyn FnMut(Edit)) {
    if let Some(own) = values_plan(a) {
        add(typed::values::edit(&own, tiny::TINY));
    }
    add(Edit::ConstantOwn {
        library: tiny::TINY.into(),
        set: "atlas_set".into(),
        kind: atlas_api::SetKind::Enum,
        base: "int32_t".into(),
        note: None,
        rows: vec![atlas_api::ValueRow {
            value: String::new(),
            name: String::new(),
            source: None,
            note: None,
        }],
        of: None,
        bind: None,
        source: None,
    });
    let Some(p) = own_plan(a) else {
        return;
    };
    for sourced in [[true, true], [true, false]] {
        add(Edit::ConstantOwn {
            library: tiny::TINY.into(),
            set: typed::own::SET.into(),
            kind: atlas_api::SetKind::Enum,
            base: p.base.clone(),
            note: Some(typed::own::NOTE.into()),
            rows: typed::own::rows(&p.sites, sourced),
            of: Some(atlas_api::OwnFor::Returns {
                function: p.function.clone(),
            }),
            bind: None,
            source: p.source.clone(),
        });
    }
}

/// What a family yields and the headers proposed for the argument tiny's set is bound to.
fn tiny_families(_: &dyn Atlas, q: &mut Questions) {
    let lib = tiny::TINY.to_string();
    let mode = (f("sceTinyTakesMode"), 0);
    q.families.push((
        lib.clone(),
        Family {
            tree: "11".into(),
            header: "sys/sys/time.h".into(),
            prefix: "CLOCK_".into(),
        },
        Some(mode.clone()),
    ));
    q.headers.push((lib, "11".into(), mode));
}

/// A binding of tiny's set checked at a line of FreeBSD 11's sys/sys/time.h, and past its end.
fn tiny_bindings(_: &dyn Atlas, q: &mut Questions) {
    for line in ["401", "100000"] {
        let mut pick = atlas_api::Pick::new();
        for (k, v) in [
            ("kind", "freebsd"),
            ("commit", "5ed7eb0d97ba4436218e810f61bd059acba984c2"),
            ("file", "sys/sys/time.h"),
            ("line", line),
        ] {
            pick.insert(k.into(), v.into());
        }
        once(
            &mut q.checks,
            atlas_api::CheckAsk {
                of: FormFor::Binding {
                    library: tiny::TINY.into(),
                    set: tiny::CONSTANTS.into(),
                },
                pick,
                also: vec![],
            },
        );
    }
}

/// What a recording is found from: the library open, the functions recorded whole, what it says
/// it was recorded from, the libraries whose versions it records and the lists.
pub struct Plan {
    pub library: String,
    pub whole: Vec<FunctionId>,
    /// Functions whose every unexported callee is recorded whole too (ATL-45: tiny's split slot,
    /// in a hidden function).
    pub callees_of: Vec<FunctionId>,
    pub recorded_from: String,
    pub versions: Vec<String>,
    pub lists: Vec<ListQuery>,
}

/// What more a plan asks, of the Atlas and the questions found so far.
pub type More<'a> = &'a dyn Fn(&dyn Atlas, &mut Questions);

/// Every question of `plan` but the commands, found by asking `a`: each function recorded whole
/// (its C, its tokens, calls, locals, globals and label, its listing, steps, forms and pages),
/// the first unexported start the C calls, the layouts, the module state and the constants of
/// the library; `after_constants` and `after_forms` ask what else the plan records there.
pub fn found(
    a: &dyn Atlas,
    plan: &Plan,
    after_constants: More,
    after_forms: More,
) -> Result<Questions, String> {
    let at = a.revision();
    let lib = plan.library.clone();
    let mut q = Questions {
        recorded_from: plan.recorded_from.clone(),
        project: true,
        progress: true,
        ..Questions::default()
    };
    q.next_functions = vec![
        vec![tiny::TINY.into()],
        vec![tiny::TINY_CALLER.into()],
        vec![tiny::TINY.into(), tiny::TINY_CALLER.into()],
        vec!["absent".into()],
    ];
    for scope in &q.next_functions {
        if let Ok(next) = a.next_function(at, scope) {
            let mut attempted: Vec<_> = next.functions.into_iter().map(|f| f.id).collect();
            attempted.sort();
            if !attempted.is_empty() {
                q.next_function_runs.push((scope.clone(), attempted));
            }
        }
    }
    for selection in [
        atlas_api::NextFunctionSelection::Set(tiny::SET.into()),
        atlas_api::NextFunctionSelection::Functions(plan.whole.clone()),
    ] {
        q.selected_function_runs
            .push((selection.clone(), Vec::new()));
        if let Ok(next) = a.next_function_selected(at, &selection, &[]) {
            let mut attempted: Vec<_> = next.functions.into_iter().map(|f| f.id).collect();
            attempted.sort();
            if !attempted.is_empty() {
                q.selected_function_runs.push((selection, attempted));
            }
        }
    }
    q.versions = plan.versions.clone();
    q.lists = plan.lists.clone();
    let mut functions = plan.whole.clone();
    // The first unexported start the C calls: its own code, named by a label.
    for g in plan.whole.clone() {
        let Ok(c) = a.function_c(at, &g) else {
            continue;
        };
        let callee = c
            .lines
            .iter()
            .flat_map(|l| &l.calls)
            .filter_map(|k| k.target.clone())
            .find(|t| t.function.starts_with("fn_"));
        if let Some(t) = callee {
            once(&mut functions, t);
            break;
        }
    }
    // ATL-25: each unexported start a C passes by its address, so that following it lands.
    for g in plan.whole.clone() {
        let Ok(c) = a.function_c(at, &g) else {
            continue;
        };
        for t in c
            .lines
            .iter()
            .flat_map(|l| &l.calls)
            .filter(|k| k.passed)
            .filter_map(|k| k.target.clone())
            .filter(|t| t.function.starts_with("fn_"))
        {
            once(&mut functions, t);
        }
    }
    for g in &plan.callees_of {
        let Ok(c) = a.function_c(at, g) else {
            continue;
        };
        for t in c
            .lines
            .iter()
            .flat_map(|l| &l.calls)
            .filter_map(|k| k.target.clone())
            .filter(|t| t.function.starts_with("fn_"))
        {
            once(&mut functions, t);
        }
    }
    for g in &functions {
        ask_function(a, g, &mut q)?;
    }
    // ATL-84: each function's call sites, and the first caller of each source of the first two
    // functions recorded whole, its code read as the tab opens it: a library's, and a corpus
    // image's, read only.
    for g in &plan.whole {
        once(&mut q.call_sites, g.clone());
    }
    for sites in plan
        .whole
        .iter()
        .take(2)
        .filter_map(|g| a.call_sites(at, g).ok())
    {
        for group in &sites.groups {
            if let Some(opens) = group.sites.iter().find_map(|s| s.opens.clone()) {
                if !q.c.contains(&opens) && a.function_c(at, &opens).is_ok() {
                    ask_function(a, &opens, &mut q)?;
                }
                // ATL-84: and each function of a corpus image its caller's C calls, read as a
                // call followed there reads it.
                if atlas_api::CorpusImage::of(&opens.library).is_none() {
                    continue;
                }
                let own: Vec<FunctionId> = a
                    .function_c(at, &opens)
                    .map(|c| {
                        c.lines
                            .iter()
                            .flat_map(|l| &l.calls)
                            .filter_map(|k| k.target.clone())
                            .filter(|t| t.library == opens.library)
                            .collect()
                    })
                    .unwrap_or_default();
                for to in own {
                    if !q.c.contains(&to) && a.function_c(at, &to).is_ok() {
                        ask_function(a, &to, &mut q)?;
                    }
                }
            }
        }
    }
    // ATL-55.4: the after-preview of each step's proposal.
    for g in q.steps.clone() {
        if let Ok(steps) = a.steps(at, &g) {
            for t in steps.steps.iter().filter_map(|s| s.take.as_ref()) {
                once(&mut q.edit_previews, t.edit.clone());
            }
        }
    }

    // ATL-2.5: the layouts, each one's steps and proposals, and the module state.
    q.layouts.push(lib.clone());
    if let Ok(layouts) = a.layouts(at, &lib) {
        for row in &layouts.rows {
            q.layout.push(row.key.clone());
            q.layout_steps.push(row.key.clone());
            q.proposals.push((row.key.clone(), None));
            if let Ok(l) = a.layout(at, &row.key) {
                for field in l.fields.iter().filter(|x| !x.filler) {
                    q.proposals.push((row.key.clone(), Some(field.index)));
                }
            }
        }
    }
    // ATL-55.9: each structure step's proposal tried on its definition (the card's after-view).
    for key in q.layout_steps.clone() {
        if let Ok(steps) = a.layout_steps(at, &key) {
            for p in steps.steps.iter().filter_map(|x| x.proposal.as_ref()) {
                once(
                    &mut q.edit_trials,
                    atlas_api::EditTrial {
                        of: atlas_api::TrialOf::Layout { key: key.clone() },
                        edits: p.edits.clone(),
                    },
                );
            }
        }
    }
    // ATL-55.11, board `Firmware`: the library beside each other firmware it is measured at, and
    // beside 9.00 whatever it is measured at (tiny is measured at 11.00 only: its refusal), and
    // the C of its first function beside the same.
    // Each library whose versions are recorded (ATL-55.11: the spike's libkernel too).
    let mut compared = vec![lib.clone()];
    for l in &plan.versions {
        once(&mut compared, l.clone());
    }
    for l in compared {
        let mut others: Vec<String> = a
            .versions(at, &l)
            .map(|v| v.firmwares.into_iter().map(|c| c.id).collect())
            .unwrap_or_default();
        if !others.is_empty() {
            others.remove(0);
        }
        once(&mut others, "9.00".to_string());
        let first = plan.whole.iter().find(|f| f.library == l);
        for fw in others {
            once(&mut q.firmware_comparisons, (l.clone(), fw.clone()));
            if let Some(f) = first {
                once(&mut q.code_comparisons, (f.clone(), fw));
            }
        }
        // ATL-66.8: beside each other platform the project holds (refused where the library
        // is not measured there), and the C of its first function beside the same.
        let current = a.project(at).map(|p| p.platform).unwrap_or_default();
        let held = a.project(at).map(|p| p.platforms).unwrap_or_default();
        for other in held.into_iter().map(|h| h.platform) {
            if other == current {
                continue;
            }
            once(&mut q.platform_comparisons, (l.clone(), other.clone()));
            if let Some(f) = first {
                once(&mut q.platform_codes, (f.clone(), other));
            }
        }
    }
    // ATL-55.11, board `Unnamed`: the NID of each name the library's functions go by, and of the
    // names a test types for one known only by its NID, so the check as it is typed is answered.
    for (f, name) in a.functions() {
        if f.library == lib && name != f.function {
            once(&mut q.nids, name);
        }
    }
    for typed in TYPED_NAMES {
        once(&mut q.nids, typed.to_string());
    }
    q.module_state.push(lib.clone());
    if let Ok(ranges) = a.module_state(at, &lib) {
        for r in &ranges {
            q.range_steps.push((lib.clone(), r.start, r.end));
            // ATL-55.9: each range whole, as Module state shows it, and the C of the first
            // function that touches it (its result).
            q.range_details.push((lib.clone(), r.start, r.end));
            if let Some(u) = a
                .range_detail(at, &lib, r.start, r.end)
                .ok()
                .and_then(|d| d.users.into_iter().next())
            {
                if !q.c.contains(&u) {
                    ask_function(a, &u, &mut q)?;
                }
            }
        }
    }
    // ATL-2.6: the constants, each set whole, what a family yields and the headers proposed for
    // the argument a set is bound to.
    q.constants.push(lib.clone());
    if let Ok(list) = a.constants(at, &lib) {
        for g in list.groups.iter().filter(|g| g.id != "proposed") {
            for row in &g.rows {
                q.constant_sets.push((lib.clone(), row.name.clone()));
            }
        }
        // ATL-15: each argument whole, and what each family it proposes yields for it.
        for row in &list.arguments {
            once(&mut q.constant_arguments, row.argument.clone());
            // ATL-55.9: the function's result and declaration, Constants' header fragment.
            once(&mut q.results, row.argument.0.clone());
            once(&mut q.declarations, row.argument.0.clone());
            if let Ok(d) = a.constant_argument(at, &row.argument) {
                for f in d.families.iter().filter(|f| f.none.is_none()) {
                    once(
                        &mut q.families,
                        (lib.clone(), f.family.clone(), Some(row.argument.clone())),
                    );
                }
            }
        }
    }
    after_constants(a, &mut q);
    // ATL-2.9: the form of every subject the views name with a source.
    let answered = replay::ask_queries(&q, a);
    for of in atlas_fake::source_subjects(&answered) {
        if !matches!(of, FormFor::Local { .. }) {
            form(a, &mut q, of);
        }
    }
    after_forms(a, &mut q);
    Ok(q)
}

/// Include links of late-added type cards as well as types discovered in a function's C.
fn type_links(a: &dyn Atlas, q: &mut Questions, function: Option<&FunctionId>) {
    let at = a.revision();
    // ATL-23: and of each type those cards link to, followed to the end.
    let mut k = 0;
    while k < q.types.len() {
        let ty = q.types[k].clone();
        k += 1;
        if function.is_some_and(|f| *f != ty.function) {
            continue;
        }
        if let Ok(card) = a.type_card(at, &ty) {
            for name in card.links() {
                once(
                    &mut q.types,
                    atlas_api::TypeAt {
                        function: ty.function.clone(),
                        name,
                    },
                );
            }
        }
    }
}

/// Every question of function `g` found by asking `a`: its C, its tokens' menus, calls, locals,
/// globals and label, its listing, and (an export's) steps, forms and pages.
fn ask_function(a: &dyn Atlas, g: &FunctionId, q: &mut Questions) -> Result<(), String> {
    once(&mut q.call_sites, g.clone());
    let at = a.revision();
    let Ok(c) = a.function_c(at, g) else {
        return Err(format!("no C of {}", g.function));
    };
    q.c.push(g.clone());
    q.readings.push(g.clone());
    // ATL-30: its summary card.
    q.summaries.push(g.clone());
    for (i, line) in c.lines.iter().enumerate() {
        for k in 0..line.calls.len() {
            let call = CallAt {
                function: g.clone(),
                line: i,
                call: k,
            };
            q.cards.push(call.clone());
            q.follows.push((View::C, call));
        }
        for (j, t) in line.tokens.iter().enumerate() {
            if t.text.trim().is_empty() {
                continue;
            }
            let token = TokenAt {
                function: g.clone(),
                line: i,
                token: j,
            };
            q.menus.push(token.clone());
            // ATL-23: the card of each type a token names.
            if let Some(ty) = atlas_fake::type_of(g, &t.subject) {
                once(&mut q.types, ty);
            }
            if matches!(
                &t.subject,
                Some(Subject::Global { .. } | Subject::Field { .. })
            ) {
                once(&mut q.pointer_targets, (View::C, token.clone()));
                if let Ok(targets) = a.pointer_targets(at, View::C, &token) {
                    for target in targets {
                        once(&mut q.pointer_accesses, target);
                    }
                }
            }
            match &t.subject {
                Some(Subject::Local { storage }) => once(
                    &mut q.forms,
                    LocalId {
                        function: g.clone(),
                        storage: storage.clone(),
                    },
                ),
                Some(Subject::Global { address }) => {
                    q.globals.push(token.clone());
                    // Also record the in-place control: an offset query is answered even where
                    // this global's value never reaches a pointer access.
                    once(
                        &mut q.pointer_accesses,
                        atlas_api::PointerTarget {
                            library: g.library.clone(),
                            global: *address,
                            name: t.text.trim().to_string(),
                            offset: 0,
                        },
                    );
                    // ATL-59.10: the functions that touch it.
                    once(&mut q.touches, (g.library.clone(), *address));
                    if let Ok(p) = a.global_proposal(at, &token) {
                        // ATL-16: an object's source cites its reading address.
                        if let Some(o) = &p.object {
                            form(
                                a,
                                q,
                                FormFor::Global {
                                    function: g.clone(),
                                    at: o.reading_at,
                                    part: Part::Name,
                                },
                            );
                        }
                        form(
                            a,
                            q,
                            FormFor::Global {
                                function: g.clone(),
                                at: p.start,
                                part: Part::Name,
                            },
                        );
                        form(
                            a,
                            q,
                            FormFor::GlobalField {
                                function: g.clone(),
                                at: p.start,
                                offset: p.offset,
                                part: Part::Name,
                            },
                        );
                    }
                }
                _ => {}
            }
        }
    }
    type_links(a, q, Some(g));
    // Each value of a merged variable: a local of its own register and usepoint.
    if c.banner.is_none() {
        for v in &c.values {
            if let Some(storage) = &v.storage {
                form(
                    a,
                    q,
                    FormFor::Local {
                        local: LocalId {
                            function: g.clone(),
                            storage: storage.clone(),
                        },
                        part: Part::Name,
                    },
                );
            }
        }
    }
    // Each local: its forms in annotations/, and the C with a name and a type tried.
    for local in q
        .forms
        .clone()
        .into_iter()
        .filter(|l| l.function == *g)
        .enumerate()
    {
        let (k, local) = local;
        for part in [Part::Name, Part::Type] {
            form(
                a,
                q,
                FormFor::Local {
                    local: local.clone(),
                    part,
                },
            );
        }
        if let Ok(cf) = a.customize_form(at, &local) {
            q.trials.push(TrialAsk::Local {
                local: local.clone(),
                name: typed::local(k),
                ty: cf.ty.clone(),
            });
        }
        // ATL-45: its split panel.
        once(&mut q.split_panels, local.clone());
    }
    // A label of the first unexported start the C calls, else of the function shown.
    let unexported = c.lines.iter().flat_map(|l| &l.calls).find_map(|k| {
        let t = k.target.as_ref()?;
        u64::from_str_radix(t.function.strip_prefix("fn_")?, 16).ok()
    });
    if c.banner.is_none() {
        form(
            a,
            q,
            FormFor::Label {
                function: g.clone(),
                address: unexported.unwrap_or(c.address),
            },
        );
        // ATL-39: an unexported function's own name, from its own C, and its Name dialog.
        if g.function.starts_with("fn_") {
            form(
                a,
                q,
                FormFor::Label {
                    function: g.clone(),
                    address: c.address,
                },
            );
            q.internals.push(g.clone());
        }
    }
    if let Ok(l) = a.listing(at, g) {
        for (i, line) in l.lines.iter().enumerate() {
            if !line.line.calls.is_empty() {
                let call = CallAt {
                    function: g.clone(),
                    line: i,
                    call: 0,
                };
                q.listing_cards.push(call.clone());
                q.follows.push((View::Listing, call));
            }
            for (j, t) in line.line.tokens.iter().enumerate() {
                if !t.text.trim().is_empty() {
                    q.listing_menus.push(TokenAt {
                        function: g.clone(),
                        line: i,
                        token: j,
                    });
                }
            }
        }
    }
    q.listings.push(g.clone());
    if g.function.starts_with("fn_") {
        return Ok(());
    }
    q.steps.push(g.clone());
    // ATL-55.8: the source of a FreeBSD page pointed at where none matches (board `Errors`).
    let page = FormFor::Part {
        function: g.clone(),
        part: atlas_api::FieldOf::FreebsdPage.part(),
    };
    if a.source_form(at, &page).is_ok() {
        form(a, q, page);
    }
    // ATL-55.4: its result.
    q.results.push(g.clone());
    q.declarations.push(g.clone());
    q.carries.push(g.clone());
    q.function_pages.push(g.clone());
    if a.arg_values(at, g).is_ok_and(|v| !v.is_empty()) {
        q.arg_values.push(g.clone());
    }
    if let Ok(steps) = a.steps(at, g) {
        for i in 0..steps.steps.len() {
            let step = StepAt {
                function: g.clone(),
                step: i,
            };
            q.evidence.push(step.clone());
            q.fill_ins.push(step.clone());
            if let Ok(fill) = a.fill_in(at, &step) {
                for field in fill.fields.iter().filter(|x| x.of.sourced()) {
                    form(
                        a,
                        q,
                        FormFor::Part {
                            function: g.clone(),
                            part: field.of.part(),
                        },
                    );
                }
            }
        }
    }
    if let Ok(p) = a.pages_of(at, g) {
        for page in p.manual.into_iter().chain(p.freebsd) {
            once(&mut q.pages, page);
        }
    }
    // ATL-17: its address in the site, the page there, and its library's headers.
    once(&mut q.preview_urls, g.clone());
    if let Ok(url) = a.preview_url(at, g) {
        once(&mut q.preview_pages, url);
    }
    // ATL-35: the index of the type pages the function pages link.
    once(&mut q.preview_pages, "types/index.html".to_string());
    once(&mut q.preview_headers, g.library.clone());
    Ok(())
}

/// The `#define` of FreeBSD 11's sys/sys/time.h a binding of `clockid` cites.
fn freebsd_401() -> Source {
    Source::Freebsd {
        commit: "5ed7eb0d97ba4436218e810f61bd059acba984c2".into(),
        file: "sys/sys/time.h".into(),
        line: 401,
    }
}

/// The first `#define` of FreeBSD 11's sys/sys/time.h CLOCK_*, which a set made from the family
/// cites for its binding.
fn freebsd_384() -> Source {
    Source::Freebsd {
        commit: "5ed7eb0d97ba4436218e810f61bd059acba984c2".into(),
        file: "sys/sys/time.h".into(),
        line: 384,
    }
}

/// The reading of `c`'s own address, which the edits of it cite.
fn reading_of(c: &atlas_api::FunctionC) -> Source {
    Source::Reading {
        corpus: None,
        image: format!("{}.sprx", c.function.library),
        at: format!("{:#x}", c.address),
    }
}

/// Gate answers are recorded from the application, never reconstructed by the fake.
fn submission_questions(a: &dyn Atlas, r: &Recording, q: &mut Questions) -> Result<(), String> {
    let reading = r
        .readings
        .iter()
        .find(|r| r.function.function.starts_with("fn_"))
        .ok_or("no internal reading for submit_function")?;
    let listing = a
        .listing(a.revision(), &reading.function)
        .map_err(|e| e.to_string())?;
    let line = listing
        .lines
        .iter()
        .find(|l| l.address.is_some())
        .ok_or("no instruction")?;
    let source = Source::ModelReading {
        model: "synthetic/model".into(),
        image: reading.image.clone(),
        at: format!("{:#x}", line.address.unwrap()),
        insn: atlas_app::reading::instruction_text(
            line.address,
            line.note_at,
            line.line.tokens.iter().map(|t| t.text.as_str()),
        ),
    };
    let reasons: Vec<_> = reading
        .items
        .iter()
        .filter(|i| !i.settled())
        .map(|i| Edit::ReadingOpen {
            function: reading.function.clone(),
            item: i.key.clone(),
            reason: Some("Needs another reading of the caller".into()),
            source: source.clone(),
        })
        .collect();
    let ready = Edit::Ready {
        function: reading.function.clone(),
        ready: true,
    };
    let incomplete = Edit::Label {
        function: reading.function.clone(),
        address: reading.address,
        name: "synthetic_worker".into(),
        source,
        prototype: None,
        description: None,
    };
    for edits in [reasons, vec![incomplete], vec![ready]] {
        let batch = Edit::Batch { edits };
        q.submissions.push(atlas_api::SubmitFunction {
            against: atlas_api::Revision(0),
            function: reading.function.clone(),
            model: "synthetic/model".into(),
            batch: batch.clone(),
        });
        if let Edit::Batch { edits } = &batch {
            for edit in edits {
                once(&mut q.commands, edit.clone());
            }
        }
        once(&mut q.commands, batch);
    }
    Ok(())
}

/// One command of every kind, each asked of the project as built: the edits a person makes of the
/// recorded functions, with the texts atlas_fake::typed names, and a refusal of several.
fn commands(a: &dyn Atlas, r: &Recording) -> Result<Vec<Edit>, String> {
    let at = a.revision();
    let mut out: Vec<Edit> = Vec::new();
    let mut add = |e: Edit| {
        if !out.contains(&e) {
            out.push(e);
        }
    };
    let first = r.c.first().ok_or("the recording holds no C")?;
    let read = reading_of(first);
    // atl-107.1: both writing paths, plus a refusal for each missing model field.
    let named =
        r.c.iter()
            .find(|c| c.function.function == atlas_testkit::nid(tiny::TINY_PAGE))
            .ok_or("the recording holds no named function for the model's choice")?;
    let model_reading = |function: &FunctionId| -> Result<Source, String> {
        let listing = a.listing(at, function).map_err(|e| e.to_string())?;
        let line = listing
            .lines
            .iter()
            .find(|line| line.address.is_some())
            .ok_or("the model's function has no instruction")?;
        let insn = atlas_app::reading::instruction_text(
            line.address,
            line.note_at,
            line.line.tokens.iter().map(|t| t.text.as_str()),
        );
        Ok(Source::ModelReading {
            model: "example/model".into(),
            image: listing.image.ok_or("the model's image has no name")?,
            at: format!("{:#x}", line.address.unwrap()),
            insn,
        })
    };
    let model = model_reading(&named.function)?;
    for key in [None, Some("at"), Some("insn")] {
        let mut pick = model.pick();
        if let Some(key) = key {
            pick.insert(key.into(), String::new());
        }
        add(Edit::Doc {
            function: named.function.clone(),
            param: None,
            text: typed::DOC.into(),
            source: Source::from_pick(&pick).expect("all fields present"),
            also: vec![],
        });
    }
    if let Some(form) = r.forms.first() {
        add(Edit::Local(atlas_api::CustomizeLocal {
            local: form.local.clone(),
            name: "model_local".into(),
            ty: form.ty.clone(),
            array: form.array,
            source: model_reading(&form.local.function)?,
        }));
    }

    // ATL-58: a returned number named from the C line, as its menu sends it.
    for c in &r.c {
        for line in &c.lines {
            if !line.tokens.iter().any(|t| t.text.trim() == "return") {
                continue;
            }
            let (Some(address), Some(image)) = (line.addresses.first(), c.image.as_ref()) else {
                continue;
            };
            for token in &line.tokens {
                if token.kind != atlas_api::TokenKind::Constant {
                    continue;
                }
                let number = token.text.as_str();
                let value = number
                    .strip_prefix("0x")
                    .and_then(|s| u32::from_str_radix(s, 16).ok())
                    .or_else(|| {
                        number
                            .strip_prefix("-0x")
                            .and_then(|s| i32::from_str_radix(s, 16).ok())
                            .map(|v| (-v) as u32)
                    })
                    .or_else(|| number.parse::<i32>().ok().map(|v| v as u32));
                let Some(value) = value.filter(|v| *v != 0) else {
                    continue;
                };
                let source = Source::Reading {
                    corpus: None,
                    image: image.clone(),
                    at: format!("{address:#x}"),
                };
                add(Edit::ErrorName {
                    function: c.function.clone(),
                    code: format!("0x{value:08X}"),
                    name: "ORBIS_TINY_ERROR_CHOSEN".into(),
                    source: source.clone(),
                    returned: Some(source),
                });
            }
        }
    }
    for reading in &r.readings {
        if let Some(item) = reading.items.iter().find(|i| !i.settled()) {
            for reason in [
                Some("Needs another reading of the caller".into()),
                None,
                Some("  ".into()),
            ] {
                add(Edit::ReadingOpen {
                    function: reading.function.clone(),
                    item: item.key.clone(),
                    reason,
                    source: Source::Reading {
                        corpus: None,
                        image: reading.image.clone(),
                        at: format!("{:#x}", reading.address),
                    },
                });
            }
        }
    }
    function_commands(r, &read, &mut add);
    layout_commands(r, &read, &mut add);
    module_state_commands(r, &mut add);
    constant_step_commands(r, &mut add);
    annotation_commands(r, &read, &mut add)?;
    take_commands(r, &mut add);
    set_commands(&read, &mut add);
    set_base_commands(r, &mut add);
    own_commands(a, &mut add);
    in_place_commands(a, &mut add);
    let _ = at;
    // ATL-59.9: the parameter's name and type as one answer, recorded by the same commands.
    if let Some(name) = out.iter().find(|e| {
        matches!(
            e,
            Edit::Param {
                part: Part::Name,
                ..
            }
        )
    }) {
        if let Edit::Param {
            function,
            index,
            source,
            ..
        } = name
        {
            let ty = Edit::Param {
                function: function.clone(),
                index: *index,
                part: Part::Type,
                text: "int".into(),
                source: source.clone(),
                also: vec![],
            };
            let batch = Edit::Batch {
                edits: vec![name.clone(), ty.clone()],
            };
            if !out.contains(&ty) {
                out.push(ty);
            }
            out.push(batch);
        }
    }
    Ok(out)
}

/// ATL-55.9: each argument's steps as Constants' card sends them: the family its names step
/// proposes made for the argument alone, citing the family's first `#define`; its names applied to
/// its type and no longer to it alone; each value no name covers named `SCE_TINY_MODE_99`, with the
/// source its family offers.
fn constant_step_commands(r: &Recording, add: &mut dyn FnMut(Edit)) {
    for d in &r.constant_arguments {
        let library = d.row.argument.0.library.clone();
        // What names apply to on this argument alone, as atlas-app offers it.
        let param = d
            .make
            .targets
            .iter()
            .map(|(t, _)| t)
            .find(|t| !matches!(t, BindTarget::Type { .. }))
            .cloned()
            .unwrap_or_else(|| BindTarget::Param {
                function: d.row.argument.0.clone(),
                param: d.row.argument.1,
            });
        if let (None, Some(from)) = (&d.row.set, &d.make.from) {
            let source = d
                .families
                .iter()
                .find(|f| f.family == *from)
                .and_then(|f| f.source.clone())
                .or_else(|| d.make.source.clone());
            add(Edit::ConstantMake {
                library: library.clone(),
                set: d.make.name.clone(),
                kind: d.make.kind,
                base: d.make.base.clone(),
                from: Some(from.clone()),
                values: vec![],
                bind: Some(param.clone()),
                source: source.clone(),
            });
            // And under the name of a family that exists: refused at its name.
            add(Edit::ConstantMake {
                library: library.clone(),
                set: tiny::CONSTANTS.into(),
                kind: d.make.kind,
                base: d.make.base.clone(),
                from: Some(from.clone()),
                values: vec![],
                bind: Some(param.clone()),
                source,
            });
        }
        let Some(set) = &d.row.set else { continue };
        let sources = r
            .constant_sets
            .iter()
            .find(|s| s.library == library && s.name == *set);
        if let Some(ty) = d.make.targets.iter().find_map(|(t, _)| match t {
            BindTarget::Type { ty } => Some(ty.clone()),
            _ => None,
        }) {
            if let Some(src) = sources
                .and_then(|s| s.bindings.iter().find(|b| b.target == param))
                .and_then(|b| b.sources.first().cloned())
            {
                add(Edit::ConstantBind {
                    library: library.clone(),
                    set: set.clone(),
                    target: BindTarget::Type { ty },
                    source: src,
                });
                add(Edit::ConstantUnbind {
                    library: library.clone(),
                    set: set.clone(),
                    target: param.clone(),
                });
            }
        }
        if let Some(offered) = sources.and_then(|s| s.steps.sources.first()) {
            for g in &d.gaps {
                let Some(p) = d.passed.iter().find(|p| p.words == *g) else {
                    continue;
                };
                add(Edit::ConstantValue {
                    library: library.clone(),
                    set: set.clone(),
                    value: p.value,
                    name: "SCE_TINY_MODE_99".into(),
                    source: offered.pick.clone(),
                    note: None,
                    was: None,
                });
            }
        }
    }
}

/// ATL-55.9: each range's one question answered as Module state sends it: one structure laid over
/// it and its variable, two stretches cut where the second access begins, one value over its first
/// bytes; each with a reading of an instruction accessing the range, names the tests type.
fn module_state_commands(r: &Recording, add: &mut dyn FnMut(Edit)) {
    for ((library, start, end), d) in &r.range_details {
        // decision-18: what a function hands out, moved to Structures (refused in tiny, where
        // nothing is laid where the pointer points).
        if let Some(ret) = &d.returned {
            add(Edit::MoveToStructures {
                layout: ret.layout.clone(),
            });
        }
        let Some((image, _)) = r.functions.iter().find(|(f, _)| f.library == *library) else {
            continue;
        };
        let (start, end) = (*start, *end);
        let size = end - start;
        let Some(at) = d.accesses.first().map(|a| a.at).or_else(|| {
            r.c.iter()
                .find(|c| c.function.library == *library)
                .map(|c| c.address)
        }) else {
            continue;
        };
        let source = r
            .range_steps
            .iter()
            .find(|((lib, s, e), _)| lib == library && *s == start && *e == end)
            .and_then(|(_, steps)| steps.sources.first())
            .map(|s| s.pick.clone())
            .unwrap_or_else(|| Source::Reading {
                corpus: None,
                image: d.image.clone(),
                at: format!("{at:#x}"),
            });
        add(Edit::ImageStructure {
            function: image.clone(),
            name: typed::GLOBAL.into(),
            size,
            source: source.clone(),
        });
        add(Edit::GlobalInstance {
            function: image.clone(),
            at: start,
            structure: typed::GLOBAL.into(),
            name: typed::VARIABLE.into(),
            count: 1,
            source: source.clone(),
        });
        let mut starts: Vec<u64> = d.accesses.iter().map(|a| a.offset).collect();
        starts.sort_unstable();
        starts.dedup();
        if let Some(cut) = starts.iter().find(|o| **o > 0 && **o < size) {
            add(Edit::Global {
                function: image.clone(),
                at: start,
                size: *cut,
                name: typed::GLOBAL.into(),
                source: source.clone(),
            });
            add(Edit::Global {
                function: image.clone(),
                at: start + cut,
                size: size - cut,
                name: typed::GLOBAL_FIELD.into(),
                source: source.clone(),
            });
        }
        let first = d
            .accesses
            .iter()
            .filter(|a| a.offset == 0)
            .filter_map(|a| a.width)
            .max()
            .unwrap_or(size.min(8));
        add(Edit::GlobalScalar {
            function: image.clone(),
            at: start,
            size: first,
            part: Part::Name,
            text: typed::VARIABLE.into(),
            source: source.clone(),
        });
        // Each 8-byte access's bytes named a variable typed a pointer to a structure, in one
        // edit, as Module state's Rename or retype sends it.
        for a in d.accesses.iter().filter(|a| a.width == Some(8)) {
            add(Edit::GlobalVariable {
                function: image.clone(),
                at: start + a.offset,
                size: 8,
                name: typed::VARIABLE.into(),
                ty: Some(typed::VARIABLE_POINTER.into()),
                source: source.clone(),
                structure: None,
            });
            // And the structure it points to made with it, its size not known yet, as the
            // pointer's box sends it (owner, 2026-10-16).
            add(Edit::GlobalVariable {
                function: image.clone(),
                at: start + a.offset,
                size: 8,
                name: typed::VARIABLE.into(),
                ty: Some(format!("struct {} *", typed::POINTEE)),
                source: source.clone(),
                structure: Some(atlas_api::NewStructure {
                    observed: false,
                    name: typed::POINTEE.into(),
                    size: None,
                }),
            });
        }
    }
}

/// The first count the arity step of `function` offers, settled as the person's own reading (the
/// default pick of the form's `reading` kind), as the step card sends it.
fn arity_as_read(
    r: &Recording,
    function: &FunctionId,
    sf: &atlas_api::SourceForm,
    add: &mut dyn FnMut(Edit),
) {
    let reading = sf
        .kinds
        .iter()
        .find(|k| k.kind == "reading")
        .map(default_pick)
        .and_then(|p| Source::from_pick(&p).ok());
    let first = r
        .function_views
        .fill_ins
        .iter()
        .filter(|(at, _)| at.function == *function)
        .find_map(|(_, f)| f.as_ref().ok()?.arity.as_ref()?.values.first().copied());
    if let (Some(reading), Some(n)) = (reading, first) {
        add(Edit::Arity {
            function: function.clone(),
            arity: n,
            source: reading,
            also: vec![],
        });
    }
}

/// The function view's edits: its parts, its name and FreeBSD's page, the sections carried, see
/// also and ready.
fn function_commands(r: &Recording, read: &Source, add: &mut dyn FnMut(Edit)) {
    // names/: the function view's parts, each with the pick its form offers first.
    for (of, sf) in &r.function_views.source_forms {
        let (FormFor::Part { function, part }, Ok(sf)) = (of, sf) else {
            continue;
        };
        // ATL-55.4: the count the code shows at least, settled as the person's own reading, as
        // the step card offers it, whatever the form offers first (ATL-78 follow-up: a function
        // no FreeBSD page proposes, sceTinyDeviceSize, settled at 0 so).
        if part == "arity" {
            arity_as_read(r, function, sf, add);
        }
        let Some(pick) = first_pick(sf) else { continue };
        let Ok(source) = Source::from_pick(&pick) else {
            continue;
        };
        let param = part
            .split_once('.')
            .and_then(|(i, p)| Some((i.parse::<usize>().ok()?, p)));
        match (part.as_str(), param) {
            ("doc", _) => {
                add(Edit::Doc {
                    function: function.clone(),
                    param: None,
                    text: typed::DOC.into(),
                    source: source.clone(),
                    also: vec![],
                });
                let kind = pick.get("kind").cloned().unwrap_or_default();
                if let Some(back) = sf.backs.iter().find(|b| b.kinds.contains(&kind)) {
                    add(Edit::Doc {
                        function: function.clone(),
                        param: None,
                        text: typed::DOC.into(),
                        source: source.clone(),
                        also: vec![back.id.clone()],
                    });
                }
                if let Source::Reading { image, .. } = &source {
                    add(Edit::Doc {
                        function: function.clone(),
                        param: None,
                        text: typed::DOC.into(),
                        source: Source::Reading {
                            corpus: None,
                            image: image.clone(),
                            at: "zz".into(),
                        },
                        also: vec![],
                    });
                }
            }
            ("returns_doc", _) => add(Edit::ReturnsDoc {
                function: function.clone(),
                text: typed::RETURNS_DOC.into(),
                source: source.clone(),
                also: vec![],
            }),
            ("errors", _) => add(Edit::Error {
                function: function.clone(),
                code: typed::ERROR_CODE.into(),
                text: typed::ERROR_TEXT.into(),
                source: source.clone(),
                also: vec![],
            }),
            ("arity", _) => {
                for n in typed::ARITIES {
                    add(Edit::Arity {
                        function: function.clone(),
                        arity: *n,
                        source: source.clone(),
                        also: vec![],
                    });
                }
            }
            ("returns", _) => add(Edit::Returns {
                function: function.clone(),
                ty: typed::RETURNS.into(),
                source: source.clone(),
                also: vec![],
            }),
            (_, Some((index, p))) => {
                let (part, text) = match p {
                    "name" => (Part::Name, typed::PARAM_NAME),
                    _ => (Part::Type, typed::PARAM_TYPE),
                };
                add(Edit::Param {
                    function: function.clone(),
                    index,
                    part,
                    text: text.into(),
                    source: source.clone(),
                    also: vec![],
                });
            }
            _ => {}
        }
    }
    // The return type an entry holds, set again as the card sends it once a line of the C is
    // cited for its step: the type shown, the line's address read.
    for (at, fill) in &r.function_views.fill_ins {
        let Ok(fill) = fill else { continue };
        let Some(ty) = fill
            .fields
            .iter()
            .find(|f| f.of == atlas_api::FieldOf::Returns)
            .and_then(|f| f.value.first())
        else {
            continue;
        };
        let line =
            r.c.iter()
                .filter(|c| c.function == at.function)
                .find_map(|c| c.lines.iter().find_map(|l| l.addresses.first()));
        if let Some(address) = line {
            add(Edit::Returns {
                function: at.function.clone(),
                ty: ty.clone(),
                source: Source::Reading {
                    corpus: None,
                    image: format!("{}.sprx", at.function.library),
                    at: format!("{address:#x}"),
                },
                also: vec![],
            });
        }
    }
    // ATL-22: every step's best proposal taken from its row; a name taken so, misspelt at the
    // field, is refused.
    for steps in &r.steps {
        for t in steps.steps.iter().filter_map(|s| s.take.as_ref()) {
            add(t.edit.clone());
            if let Edit::FunctionName { function, name } = &t.edit {
                add(Edit::FunctionName {
                    function: function.clone(),
                    name: format!("{name}Wrong"),
                });
            }
        }
    }
    // ATL-76: a function its ready step offers to declare (void), declared so as the card's one
    // button sends it; the control, one whose floor is above 0, refused.
    for steps in &r.steps {
        let offered = steps.steps.iter().any(|s| {
            matches!(
                &s.reason,
                atlas_api::Reason::NotReady {
                    writes_less: Some(w),
                    ..
                } if w.takes_none
            )
        });
        if offered {
            add(Edit::NoArguments {
                function: steps.function.clone(),
            });
        }
    }
    add(Edit::NoArguments {
        function: f(tiny::TINY_PAGE),
    });
    // ATL-29: every name proposed for a global taken.
    for (_, g) in &r.code_views.globals {
        for n in g.iter().flat_map(|g| &g.names) {
            add(n.edit.clone());
        }
    }
    // A name hashing to the NID, and one that does not.
    let paged = f(tiny::TINY_PAGE);
    for name in [
        tiny::TINY_PAGE.to_string(),
        format!("{}Wrong", tiny::TINY_PAGE),
    ] {
        add(Edit::FunctionName {
            function: paged.clone(),
            name,
        });
    }
    add(Edit::FreebsdPage {
        function: paged.clone(),
        page: atlas_api::PageId {
            name: tiny::TINY_PAGE.into(),
            section: "2".into(),
        },
        source: read.clone(),
        also: vec![],
    });
    // FreeBSD's page carried: each section and each paragraph the other way.
    for (function, carry) in &r.function_views.carries {
        let Ok(carry) = carry else { continue };
        for s in &carry.sections {
            add(Edit::Carry {
                function: function.clone(),
                section: s.section,
                carried: !s.carried,
                chosen: None,
            });
            // ATL-55.8: carried as ticked on the manual page, one of those ticked by default
            // left out.
            let ticked: Vec<String> = s
                .paragraphs
                .iter()
                .filter(|p| p.ticked)
                .map(|p| p.id.clone())
                .collect();
            if !s.carried && ticked.len() > 1 {
                add(Edit::Carry {
                    function: function.clone(),
                    section: s.section,
                    carried: true,
                    chosen: Some(ticked[..ticked.len() - 1].to_vec()),
                });
            }
            for p in &s.paragraphs {
                add(Edit::Paragraph {
                    function: function.clone(),
                    section: s.section,
                    paragraph: p.id.clone(),
                    ticked: !p.ticked,
                });
            }
        }
    }
    // SEE ALSO and ready, of each function whose steps have them.
    for (step, fill) in &r.function_views.fill_ins {
        let Ok(fill) = fill else { continue };
        let g = &step.function;
        // decision-25: each name of an error code a step proposes, taken as it proposes it.
        for p in &fill.error_names {
            add(p.edit.clone());
        }
        if let Some(s) = &fill.see_also {
            if let Some(page) = s.proposed.first() {
                add(Edit::SeeAlso {
                    function: g.clone(),
                    page: page.clone(),
                    listed: true,
                });
            }
            if let Some(page) = s.listed.first() {
                add(Edit::SeeAlso {
                    function: g.clone(),
                    page: page.clone(),
                    listed: false,
                });
            }
            add(Edit::SeeAlso {
                function: g.clone(),
                page: typed::SEE_ALSO.into(),
                listed: true,
            });
        }
        if let Some(ready) = fill.ready {
            add(Edit::Ready {
                function: g.clone(),
                ready: !ready,
            });
            // The person's note, written on a named function at any step, ready or not.
            add(Edit::Note {
                function: g.clone(),
                text: typed::NOTE.into(),
            });
        }
    }
}

/// The layouts view's edits (ATL-2.5): the structure, its fields, its shape.
fn layout_commands(r: &Recording, read: &Source, add: &mut dyn FnMut(Edit)) {
    // ATL-2.5: the structure, a field named by hand, by its proposal and typed by its proposal, a
    // filler split and a split refused, a field merged.
    // Each with the source its steps offer first, as the layouts view sends it.
    // ATL-55.9: every structure step's proposal, as its card's one button sends it; each named
    // field's name taken away from its menu.
    for (_, steps) in &r.layout_steps {
        for p in steps.steps.iter().filter_map(|x| x.proposal.as_ref()) {
            for e in &p.edits {
                add(e.clone());
            }
        }
    }
    for l in r.layout.iter().filter(|l| l.name.is_some()) {
        for f in l.fields.iter().filter(|f| !f.filler) {
            add(Edit::RemoveField {
                layout: l.key.clone(),
                index: f.index,
            });
        }
    }
    let layout = tiny::tiny_layout();
    let offered = r
        .layout_steps
        .iter()
        .find(|(k, _)| *k == layout)
        .and_then(|(_, s)| s.sources.first())
        .map_or_else(|| read.clone(), |l| l.pick.clone());
    add(Edit::Structure {
        layout: layout.clone(),
        name: "atlas_struct".into(),
        source: offered.clone(),
    });
    add(Edit::Field {
        layout: layout.clone(),
        index: 1,
        part: Part::Name,
        text: "handle".into(),
        source: offered,
    });
    if let Some((_, p)) = r
        .proposals
        .iter()
        .find(|((k, i), _)| *k == layout && *i == Some(1))
    {
        if let Some(n) = p.names.first() {
            add(Edit::Field {
                layout: layout.clone(),
                index: 1,
                part: Part::Name,
                text: n.name.clone(),
                source: n.source.clone(),
            });
        }
        if let Some(t) = p.types.first() {
            add(Edit::Field {
                layout: layout.clone(),
                index: 1,
                part: Part::Type,
                text: t.ty.clone(),
                source: Source::Measurement {
                    fact: t.why.clone(),
                },
            });
        }
    }
    for at in [16, 4] {
        add(Edit::Split {
            layout: layout.clone(),
            at,
        });
    }
    add(Edit::Merge {
        layout: layout.clone(),
        index: 0,
    });
    for e in shape_edits(r, &layout) {
        add(e);
    }
    for e in structure_edits(r, &layout) {
        add(e);
    }
}

/// The edits of annotations/ and of the image's data: locals, values, labels, globals.
fn annotation_commands(
    r: &Recording,
    read: &Source,
    add: &mut dyn FnMut(Edit),
) -> Result<(), String> {
    let c_of = |g: &FunctionId| r.c.iter().find(|c| c.function == *g);
    // annotations/: each local named, one refused, one typed as a structure of the image; each
    // value of a merged variable named alone; a label; a global structure, a scalar, a field.
    for (k, form) in r.forms.iter().enumerate() {
        add(Edit::Local(atlas_api::CustomizeLocal {
            local: form.local.clone(),
            name: typed::local(k),
            ty: form.ty.clone(),
            array: form.array,
            source: form.source.pick.clone(),
        }));
    }
    if let Some(form) = r.forms.first() {
        add(Edit::Local(atlas_api::CustomizeLocal {
            local: form.local.clone(),
            name: "1bad".into(),
            ty: form.ty.clone(),
            array: form.array,
            source: form.source.pick.clone(),
        }));
        let g = &form.local.function;
        add(Edit::ImageStructure {
            function: g.clone(),
            name: typed::IMAGE_STRUCTURE.into(),
            size: typed::IMAGE_STRUCTURE_SIZE,
            source: form.source.pick.clone(),
        });
    }
    for c in &r.c {
        for (k, v) in c.values.iter().enumerate() {
            let Some(storage) = &v.storage else { continue };
            add(Edit::Value {
                function: c.function.clone(),
                storage: storage.clone(),
                name: typed::value(k),
                source: reading_of(c),
            });
        }
        let callee = c.lines.iter().flat_map(|l| &l.calls).find_map(|k| {
            let t = k.target.as_ref()?;
            u64::from_str_radix(t.function.strip_prefix("fn_")?, 16).ok()
        });
        if let (Some(address), None) = (callee, &c.banner) {
            // Code I read, as the label's form offers it when that kind is chosen.
            let of = FormFor::Label {
                function: c.function.clone(),
                address,
            };
            let offered = r
                .function_views
                .source_forms
                .iter()
                .find(|(k, _)| *k == of)
                .and_then(|(_, sf)| sf.as_ref().ok())
                .and_then(|sf| sf.kinds.iter().find(|k| k.kind == "reading"))
                .map(default_pick)
                .and_then(|p| Source::from_pick(&p).ok());
            add(Edit::Label {
                description: None,
                function: c.function.clone(),
                address,
                name: typed::LABEL.into(),
                source: offered.unwrap_or_else(|| reading_of(c)),
                prototype: None,
            });
        }
        // ATL-39: an unexported function named from its own C, then typed with it, and a
        // prototype refused (a parameter with no name).
        if let (Some(address), None) = (unexported_at(&c.function), &c.banner) {
            let of = FormFor::Label {
                function: c.function.clone(),
                address,
            };
            let source = r
                .function_views
                .source_forms
                .iter()
                .find(|(k, _)| *k == of)
                .and_then(|(_, sf)| sf.as_ref().ok())
                .and_then(|sf| sf.kinds.iter().find(|k| k.kind == "reading"))
                .map(default_pick)
                .and_then(|p| Source::from_pick(&p).ok())
                .unwrap_or_else(|| reading_of(c));
            for prototype in [
                None,
                Some(typed::prototype()),
                Some(atlas_api::InternalPrototype {
                    params: vec![atlas_api::Param {
                        ty: typed::PROTOTYPE_PARAM.0.into(),
                        name: String::new(),
                    }],
                    ..typed::prototype()
                }),
            ] {
                add(Edit::Label {
                    description: None,
                    function: c.function.clone(),
                    address,
                    name: typed::LABEL.into(),
                    source: source.clone(),
                    prototype,
                });
            }
        }
    }
    // ATL-45: each local of two definitions or more split, each named and typed apart; then all
    // under one name; one refused (one name, two types); and a slot's ranges named.
    for (local, panel) in &r.code_views.split_panels {
        let Ok(panel) = panel else { continue };
        let Some(c) = c_of(&local.function) else {
            continue;
        };
        if c.banner.is_some() {
            continue;
        }
        let source = panel
            .source
            .as_ref()
            .map_or_else(|| reading_of(c), |s| s.pick.clone());
        let keys: Vec<atlas_api::Storage> = panel
            .definitions
            .iter()
            .filter_map(|d| d.key.clone())
            .fold(Vec::new(), |mut v, k| {
                if !v.contains(&k) {
                    v.push(k);
                }
                v
            });
        let ty = |k: usize| typed::SPLIT_TYPES.get(k).map(|t| t.to_string());
        let split = |parts: Vec<atlas_api::SplitPart>| Edit::SplitLocal {
            function: local.function.clone(),
            parts,
            source: source.clone(),
        };
        if keys.len() >= 2 {
            let part = |k: usize, name: String, ty: Option<String>| atlas_api::SplitPart {
                storage: keys[k].clone(),
                range: None,
                name,
                ty,
            };
            add(split(
                (0..keys.len())
                    .map(|k| part(k, typed::split(k), ty(k)))
                    .collect(),
            ));
            add(split(
                (0..keys.len())
                    .map(|k| part(k, typed::SPLIT_SHARED.into(), ty(0)))
                    .collect(),
            ));
            add(split(
                (0..keys.len())
                    .map(|k| part(k, typed::SPLIT_SHARED.into(), ty(k)))
                    .collect(),
            ));
        }
        if panel.ranges.len() >= 2 {
            add(split(
                panel
                    .ranges
                    .iter()
                    .enumerate()
                    .map(|(k, x)| atlas_api::SplitPart {
                        storage: local.storage.clone(),
                        range: Some((x.from, x.to)),
                        name: typed::split(k),
                        ty: x.inferred.as_ref().map(|(t, _)| t.clone()),
                    })
                    .collect(),
            ));
        }
    }
    // ATL-39: every name proposed for an unexported function taken, from its Name dialog and from
    // a menu of a C naming it.
    for (_, i) in &r.code_views.internals {
        for n in i.iter().flat_map(|i| &i.names) {
            add(n.edit.clone());
        }
    }
    for (_, m) in &r.menus {
        for e in m
            .iter()
            .flat_map(|m| &m.items)
            .filter_map(|i| i.edit.clone())
        {
            if matches!(e, Edit::Label { .. }) {
                add(e);
            }
        }
    }
    // The datum of the export that reads a global (tiny.c's own state), whichever function the
    // recording lists first.
    if let Some((token, g)) = r
        .code_views
        .globals
        .iter()
        .filter(|(t, _)| t.function.function == GLOBAL_READER)
        .find_map(|(t, g)| Some((t, g.as_ref().ok().filter(|g| g.object.is_none())?)))
    {
        let source = g
            .source
            .as_ref()
            .map(|s| s.pick.clone())
            .unwrap_or_else(|| c_of(&token.function).map_or(read.clone(), reading_of));
        add(Edit::Global {
            function: token.function.clone(),
            at: g.start,
            size: g.size,
            name: typed::GLOBAL.into(),
            source: source.clone(),
        });
        add(Edit::GlobalField {
            function: token.function.clone(),
            at: g.start,
            offset: g.offset,
            size: g.width.unwrap_or(8),
            part: Part::Name,
            text: typed::GLOBAL_FIELD.into(),
            source: source.clone(),
        });
        // ATL-16: the same datum named a single variable.
        add(Edit::GlobalScalar {
            function: token.function.clone(),
            at: g.address,
            size: g.width.unwrap_or(8),
            part: Part::Name,
            text: typed::VARIABLE.into(),
            source: source.clone(),
        });
        // The same datum named a variable of a narrower type: it covers the bytes its type's size
        // gives, as the panel sends it.
        if let Ok(Some(narrow)) = r.structures.size(&atlas_api::TypeSizeAt {
            function: token.function.clone(),
            spelling: typed::VARIABLE_NARROW.into(),
        }) {
            add(Edit::GlobalScalar {
                function: token.function.clone(),
                at: g.address,
                size: narrow,
                part: Part::Name,
                text: typed::VARIABLE.into(),
                source: source.clone(),
            });
            // As Name…'s A variable of its own sends it: its name and its type in one edit.
            add(Edit::GlobalVariable {
                function: token.function.clone(),
                at: g.address,
                size: narrow,
                name: typed::VARIABLE.into(),
                ty: Some(typed::VARIABLE_NARROW.into()),
                source: source.clone(),
                structure: None,
            });
        }
        // A variable of its own typed by a name the decompiler is told nothing of: kept, and said
        // (owner, 2026-10-16).
        add(Edit::GlobalVariable {
            function: token.function.clone(),
            at: g.address,
            size: g.width.unwrap_or(8),
            name: typed::VARIABLE.into(),
            ty: Some(typed::VARIABLE_UNTOLD.into()),
            source: source.clone(),
            structure: None,
        });
        // A variable of its own named with no type, as Name… sends it; and a name taken away
        // where none is (refused: nothing is named there in tiny).
        for name in [typed::VARIABLE, ""] {
            add(Edit::GlobalVariable {
                function: token.function.clone(),
                at: g.address,
                size: g.width.unwrap_or(8),
                name: name.into(),
                ty: None,
                source: source.clone(),
                structure: None,
            });
        }
        // ATL-40: the same datum placed as an instance of a structure tiny's annotations/ has.
        if let Some(structure) = g.structures.first() {
            add(Edit::GlobalInstance {
                function: token.function.clone(),
                at: g.address,
                structure: structure.name.clone(),
                name: typed::INSTANCE.into(),
                count: 1,
                source: source.clone(),
            });
        }
    }
    // ATL-16: each data object exported or imported, named in names/ by its NID, then typed.
    for (token, g) in r
        .code_views
        .globals
        .iter()
        .filter_map(|(t, g)| Some((t, g.as_ref().ok()?)))
    {
        let Some(o) = &g.object else { continue };
        let source = g
            .source
            .as_ref()
            .map(|s| s.pick.clone())
            .unwrap_or_else(|| c_of(&token.function).map_or(read.clone(), reading_of));
        for ty in [None, Some(typed::VARIABLE_TYPE.to_string())] {
            add(Edit::Object {
                function: token.function.clone(),
                nid: o.nid.clone(),
                library: o.imported_from.clone(),
                name: typed::OBJECT.into(),
                ty,
                structure: None,
                source: source.clone(),
            });
        }
    }
    // The fixtures' edits of the image's data (ATL-2.5), which the layouts view types.
    let image = r
        .functions
        .first()
        .map(|(g, _)| g.clone())
        .ok_or("no function")?;
    let data = |at: &str| Source::Reading {
        corpus: None,
        image: "libSceTiny.sprx".into(),
        at: at.into(),
    };
    add(Edit::Global {
        function: image.clone(),
        at: 0x10030,
        size: 16,
        name: "TinyState".into(),
        source: data("0x8a4"),
    });
    // A scalar over the first range, with the source its steps offer first.
    if let Some(((_, start, _), steps)) = r.range_steps.first() {
        add(Edit::GlobalScalar {
            function: image.clone(),
            at: *start,
            size: 4,
            part: Part::Name,
            text: "gTinyStateStart".into(),
            source: steps
                .sources
                .first()
                .map_or_else(|| data("0x704"), |l| l.pick.clone()),
        });
    }
    for (offset, size, name) in [(0, 4, "a"), (6, 2, "half")] {
        add(Edit::GlobalField {
            function: image.clone(),
            at: 0x10030,
            offset,
            size,
            part: Part::Name,
            text: name.into(),
            source: data("0x8a4"),
        });
    }
    structure_commands(r, add);
    Ok(())
}

/// ATL-42: the edits of an image's structure, each of every kind, each asked of tiny as it is: a
/// field removed, rewritten, split, merged, its size and its name; the controls refused at their
/// field (a name twice, a type that does not fill its field, a field past the size); and every
/// proposal of a gap taken.
fn structure_commands(r: &Recording, add: &mut dyn FnMut(Edit)) {
    use atlas_api::StructureChange as C;
    for (at, table) in &r.structures.tables {
        let Ok(t) = table else { continue };
        let edit = |change: C| Edit::Restructure {
            function: at.function.clone(),
            structure: at.name.clone(),
            change,
        };
        let fields: Vec<&atlas_api::FieldRow> =
            t.rows.iter().filter(|r| r.name.is_some()).collect();
        for p in t.rows.iter().flat_map(|r| &r.proposals) {
            add(p.edit.clone());
        }
        let (Some(first), Some(last)) = (fields.first(), fields.last()) else {
            continue;
        };
        let name = |f: &atlas_api::FieldRow| f.name.clone().unwrap_or_default();
        let at_last = t.reading(last.offset, last.size);
        add(edit(C::Remove {
            offset: last.offset,
        }));
        add(edit(C::Field {
            offset: last.offset,
            size: last.size,
            name: typed::FIELD.into(),
            ty: last.ty.clone(),
            source: at_last.clone(),
        }));
        // The controls: a name twice, a type that does not fill its field, a field past the end.
        add(edit(C::Field {
            offset: last.offset,
            size: last.size,
            name: name(first),
            ty: last.ty.clone(),
            source: at_last.clone(),
        }));
        add(edit(C::Field {
            offset: last.offset,
            size: last.size,
            name: name(last),
            ty: Some(format!("uint8_t [{}]", last.size + 1)),
            source: at_last.clone(),
        }));
        // ATL-44: the last field typed int, its size following (4), and int [11], 44 bytes, which
        // does not fit.
        add(edit(C::Field {
            offset: last.offset,
            size: 4,
            name: name(last),
            ty: Some("int".into()),
            source: at_last.clone(),
        }));
        add(edit(C::Field {
            offset: last.offset,
            size: 44,
            name: name(last),
            ty: Some("int [11]".into()),
            source: at_last.clone(),
        }));
        add(edit(C::Field {
            offset: t.size,
            size: 4,
            name: typed::FIELD.into(),
            ty: None,
            source: t.reading(t.size, 4),
        }));
        if first.size > 1 {
            add(edit(C::Split {
                offset: first.offset,
                at: first.offset + first.size / 2,
                name: format!("field_{:#x}", first.offset + first.size / 2),
                source: t.reading(first.offset + first.size / 2, 1),
            }));
        }
        if fields.len() > 1 {
            add(edit(C::Merge {
                offset: first.offset,
            }));
        }
        add(edit(C::Size { size: t.size + 8 }));
        add(edit(C::Rename {
            name: format!("{}{}", at.name, typed::RENAMED),
            source: t.reading(0, t.size),
        }));
        // Removed, alone and with its instances.
        for instances in [false, true] {
            add(edit(C::Delete { instances }));
        }
    }
}

/// Every edit of a set (ATL-2.6): of the set the project holds, and a new one.
fn set_commands(read: &Source, add: &mut dyn FnMut(Edit)) {
    let lib = tiny::TINY.to_string();
    // ATL-2.6: every edit of a set: of the set the project holds, and a new one.
    let set = tiny::CONSTANTS.to_string();
    let mode = f("sceTinyTakesMode");
    let clock = Family {
        tree: "11".into(),
        header: "sys/sys/time.h".into(),
        prefix: "CLOCK_".into(),
    };
    for edit in [
        // decision-24: a set of one's own is made with its base, refused at `base` without one.
        Edit::ConstantNew {
            library: lib.clone(),
            set: "atlas_set".into(),
            kind: atlas_api::SetKind::Enum,
            base: Some("int32_t".into()),
        },
        Edit::ConstantNew {
            library: lib.clone(),
            set: "atlas_unbased".into(),
            kind: atlas_api::SetKind::Enum,
            base: None,
        },
        Edit::ConstantNew {
            library: lib.clone(),
            set: set.clone(),
            kind: atlas_api::SetKind::Enum,
            base: None,
        },
        Edit::ConstantKind {
            library: lib.clone(),
            set: set.clone(),
            kind: atlas_api::SetKind::Flags,
        },
        Edit::ConstantFrom {
            library: lib.clone(),
            set: set.clone(),
            from: Some(clock.clone()),
        },
        Edit::ConstantFrom {
            library: lib.clone(),
            set: set.clone(),
            from: Some(Family {
                prefix: "CLOCK_NOSUCH_".into(),
                ..clock
            }),
        },
        // As the constants view makes them of the set as built (its tests' edits).
        Edit::ConstantValue {
            library: lib.clone(),
            set: set.clone(),
            value: 16,
            name: "SCE_CLOCK_EXAMPLE".into(),
            source: Source::Reading {
                corpus: None,
                image: "libSceTiny.sprx".into(),
                at: "0x0".into(),
            },
            note: None,
            was: None,
        },
        Edit::ConstantBind {
            library: lib.clone(),
            set: set.clone(),
            target: BindTarget::Type {
                ty: "clockid_t".into(),
            },
            source: freebsd_401(),
        },
        Edit::ConstantBind {
            library: lib.clone(),
            set: set.clone(),
            target: BindTarget::Param {
                function: mode.clone(),
                param: 0,
            },
            source: Source::Reading {
                corpus: None,
                image: "libSceTiny.sprx".into(),
                at: "0x0".into(),
            },
        },
        Edit::ConstantValue {
            library: lib.clone(),
            set: set.clone(),
            value: 17,
            name: "SCE_CLOCK_ATLAS".into(),
            source: read.clone(),
            note: None,
            was: None,
        },
        Edit::ConstantRemoveValue {
            library: lib.clone(),
            set: set.clone(),
            value: 16,
        },
        Edit::ConstantBind {
            library: lib.clone(),
            set: set.clone(),
            target: BindTarget::Type {
                ty: "atlas_t".into(),
            },
            source: read.clone(),
        },
        Edit::ConstantUnbind {
            library: lib.clone(),
            set: set.clone(),
            target: BindTarget::Param {
                function: mode,
                param: 0,
            },
        },
        Edit::ConstantRemove {
            library: lib.clone(),
            set: set.clone(),
        },
    ] {
        add(edit);
    }
    // ATL-15: a set made whole for clock_gettime's clock_id as the dialog fills it in, made and
    // bound to its type, made alone, and refused at its name (a set of that name is made).
    // decision-24: the panel gives the base it proposes, a 32-bit integer of the kind.
    let make = Edit::ConstantMake {
        library: lib.clone(),
        set: "clockid_t".into(),
        kind: atlas_api::SetKind::Enum,
        base: Some("int32_t".into()),
        from: Some(Family {
            tree: "11".into(),
            header: "sys/sys/time.h".into(),
            prefix: "CLOCK_".into(),
        }),
        values: vec![],
        bind: Some(BindTarget::Type {
            ty: "clockid_t".into(),
        }),
        source: Some(freebsd_384()),
    };
    add(make.clone());
    // A set made by A new set…, named, its values the person's to come, bound to nothing.
    add(Edit::ConstantMake {
        library: lib.clone(),
        set: "atlas_set".into(),
        kind: atlas_api::SetKind::Enum,
        base: Some("int32_t".into()),
        from: None,
        values: vec![],
        bind: None,
        source: None,
    });
    if let Edit::ConstantMake {
        library,
        set: made,
        kind,
        base,
        from,
        values,
        source,
        ..
    } = make
    {
        add(Edit::ConstantMake {
            library: library.clone(),
            set: made,
            kind,
            base: base.clone(),
            from: from.clone(),
            values: values.clone(),
            bind: None,
            source: source.clone(),
        });
        add(Edit::ConstantMake {
            library,
            set,
            kind,
            base,
            from,
            values,
            bind: Some(BindTarget::Type {
                ty: "clockid_t".into(),
            }),
            source,
        });
    }
    add(Edit::Save { confirmed: vec![] });
    add(Edit::Discard);
}

/// decision-24 (owner, 2026-10-14): the base of the set the project holds changed, as the family's
/// panel sends it, with the source its steps offer first: to a wider integer, and to one that is no
/// fixed-width integer (refused at `base`).
fn set_base_commands(r: &Recording, add: &mut dyn FnMut(Edit)) {
    let Some(s) = r
        .constant_sets
        .iter()
        .find(|s| s.library == tiny::TINY && s.name == tiny::CONSTANTS)
    else {
        return;
    };
    let Some(offered) = s.steps.sources.first() else {
        return;
    };
    for base in ["int64_t", "int"] {
        add(Edit::ConstantBase {
            library: s.library.clone(),
            set: s.name.clone(),
            base: base.into(),
            source: offered.pick.clone(),
        });
    }
}

/// ATL-6's edits of a recording: a suggestion taken and one no parameter has; a flow's name taken,
/// and one where no flow proposes; a structure bound by a candidate where one is, and on `layout`
/// where none may be; a field added and the structure made opaque where one is bound, each
/// refused where none is.
pub fn shape_edits(r: &Recording, layout: &str) -> Vec<Edit> {
    let mut out: Vec<Edit> = Vec::new();
    let mut push = |e: Edit| {
        if !out.contains(&e) {
            out.push(e);
        }
    };
    for (step, fill) in &r.function_views.fill_ins {
        let Ok(fill) = fill else { continue };
        let index = fill.fields.iter().find_map(|x| match x.of {
            atlas_api::FieldOf::Param { index, .. } => Some(index),
            _ => None,
        });
        let Some(index) = index else { continue };
        if let Some(s) = fill.suggestions.first() {
            push(Edit::TakeSuggestion {
                function: step.function.clone(),
                index,
                rank: s.rank,
            });
            push(Edit::TakeSuggestion {
                function: step.function.clone(),
                index,
                rank: 99,
            });
        }
        push(Edit::AcceptFlow {
            function: step.function.clone(),
            index,
        });
    }
    for l in &r.layout {
        if let Some(c) = l.candidates.first() {
            push(Edit::BindStructure {
                layout: l.key.clone(),
                rank: c.rank,
            });
        }
    }
    push(Edit::BindStructure {
        layout: layout.into(),
        rank: 1,
    });
    if let Some(bound) = r.layout.iter().find(|l| l.name.is_some()) {
        push(Edit::AddField {
            layout: bound.key.clone(),
        });
        for opaque in [!bound.opaque, bound.opaque] {
            push(Edit::Opaque {
                layout: bound.key.clone(),
                opaque,
            });
        }
    }
    if let Some(unbound) = r
        .layout
        .iter()
        .find(|l| l.name.is_none() && !l.key.ends_with(":ret"))
    {
        push(Edit::AddField {
            layout: unbound.key.clone(),
        });
    }
    out
}

/// ATL-8's edits of a recording: a structure judged ready and unsure, and back, each refused where
/// it is so already; a field removed and one it has not; FreeBSD's layout taken where it proposes
/// one; each of the first layout bound, the first unbound of an argument and `layout`; and two candidate ranges
/// merged where they are adjacent, and two that are not.
pub fn structure_edits(r: &Recording, layout: &str) -> Vec<Edit> {
    let mut out: Vec<Edit> = Vec::new();
    let mut push = |e: Edit| {
        if !out.contains(&e) {
            out.push(e);
        }
    };
    let bound = r.layout.iter().find(|l| l.name.is_some());
    for l in r.layout.iter().filter(|l| l.freebsd.is_some()) {
        push(Edit::TakeFreebsd {
            layout: l.key.clone(),
        });
    }
    let judged = |l: &atlas_api::Layout| {
        (
            l.key.clone(),
            l.ready,
            l.unsure,
            l.fields.first().map(|f| f.index),
        )
    };
    let shown = bound
        .into_iter()
        .chain(
            r.layout
                .iter()
                .find(|l| l.name.is_none() && !l.key.ends_with(":ret")),
        )
        .map(judged);
    let given = r
        .layout
        .iter()
        .find(|l| l.key == layout)
        .map(judged)
        .unwrap_or((layout.to_string(), false, false, None));
    for (key, ready, unsure, first) in shown.chain([given]) {
        for ready in [!ready, ready] {
            push(Edit::StructureReady {
                layout: key.clone(),
                ready,
            });
        }
        for unsure in [!unsure, unsure] {
            push(Edit::StructureUnsure {
                layout: key.clone(),
                unsure,
            });
        }
        for index in first.into_iter().chain([99]) {
            push(Edit::RemoveField {
                layout: key.clone(),
                index,
            });
        }
        push(Edit::TakeFreebsd { layout: key });
    }
    for (library, ranges) in &r.module_state {
        let Some((function, _)) = r.functions.iter().find(|(f, _)| f.library == *library) else {
            continue;
        };
        let source = |start: u64| {
            r.range_steps
                .iter()
                .find(|((l, s, _), _)| l == library && *s == start)
                .and_then(|(_, steps)| steps.sources.first())
                .map(|line| line.pick.clone())
        };
        // The first pair that is adjacent merges; the first that is not names the boundary that
        // is not there.
        for adjacent in [true, false] {
            let pair = ranges
                .windows(2)
                .find(|p| (p[0].end == p[1].start) == adjacent);
            let Some([a, b]) = pair else { continue };
            let Some(source) = source(a.start) else {
                continue;
            };
            push(Edit::MergeRanges {
                function: function.clone(),
                start: a.start,
                middle: a.end,
                end: b.end,
                name: "atlas_merged".into(),
                source,
            });
        }
    }
    out
}

/// The address of an unexported function, from its identity `fn_<hex address>`; `None` for an
/// export.
fn unexported_at(f: &FunctionId) -> Option<u64> {
    u64::from_str_radix(f.function.strip_prefix("fn_")?, 16).ok()
}

/// ATL-66.7: the first function's take from each other platform, offered or not (tiny's PS5
/// measures nothing, so it is refused there), and every take an entry on another platform offers;
/// ATL-73: the same of a take there.
pub fn take_commands(r: &Recording, add: &mut dyn FnMut(Edit)) {
    for (k, (function, sides)) in r.other_sides.iter().enumerate() {
        for s in sides.iter().flatten() {
            if k == 0 || s.entry.is_some() {
                add(Edit::Take {
                    function: function.clone(),
                    from: s.platform.clone(),
                });
            }
            // ATL-73: the first function's take there, offered or not, and every one a side offers.
            if k == 0 || s.send.is_some() {
                add(Edit::TakeThere {
                    function: function.clone(),
                    to: s.platform.clone(),
                });
            }
        }
    }
}

/// The functions of the recording of tiny measured on both platforms (ATL-66.7): the one PS5's
/// measurement refuses PS4's entry of, the one each platform names otherwise, the one PS5 alone
/// names, the one PS4 alone names, and (ATL-70) the one PS5 took from PS4 before PS4's entry
/// changed.
fn take_functions() -> Vec<FunctionId> {
    [
        tiny::TAKE_REFUSED,
        "sceTinyTakesBuffer",
        tiny::TAKE_FROM_PS5,
        tiny::TINY_PAGE,
        tiny::TAKE_CHANGED,
    ]
    .iter()
    .map(|n| f(n))
    .collect()
}

/// The questions of the recording of tiny measured on both platforms, found by asking `a`: the
/// functions of [`take_functions`] whole, their side on the other platform, and every take it
/// offers, with its after-preview.
fn both_questions(a: &dyn Atlas) -> Result<Questions, String> {
    let lib = tiny::TINY.to_string();
    let plan = Plan {
        library: lib.clone(),
        whole: take_functions(),
        callees_of: vec![],
        recorded_from: "atlas-app over tiny's project measured on PS4 and PS5 with names on both \
                        (atlas_app::tiny::both), built from tiny.c by atlas-testkit (`cargo xtask \
                        record`)"
            .into(),
        versions: vec![lib.clone()],
        lists: vec![ListQuery::of(&lib)],
    };
    let mut q = found(a, &plan, &|_, _| {}, &|_, _| {})?;
    q.other_sides = take_functions();
    // ATL-66.8: the library beside each other platform, and the C of the first function
    // compared and of each function of the takes there on both.
    let at = a.revision();
    let current = a.project(at).map(|p| p.platform).unwrap_or_default();
    let held: Vec<String> = a
        .project(at)
        .map(|p| p.platforms.into_iter().map(|h| h.platform).collect())
        .unwrap_or_default();
    for other in held.into_iter().filter(|p| *p != current) {
        once(&mut q.platform_comparisons, (lib.clone(), other.clone()));
        let Ok(c) = a.platform_comparison(at, &lib, &other) else {
            continue;
        };
        let on_both = |f: &FunctionId| {
            c.functions.iter().any(|x| {
                x.function == *f
                    && matches!(
                        x.compared,
                        atlas_api::Compared::Same | atlas_api::Compared::Differs
                    )
            })
        };
        let first = c.functions.first().map(|f| f.function.clone());
        for f in first.into_iter().chain(take_functions()) {
            if on_both(&f) {
                once(&mut q.platform_codes, (f, other.clone()));
            }
        }
    }
    let answered = replay::ask_queries(&q, a);
    let mut commands = Vec::new();
    take_commands(&answered, &mut |e| commands.push(e));
    // Every function's take, and take there, offered or not.
    for function in take_functions() {
        for s in a.other_sides(a.revision(), &function).unwrap_or_default() {
            once(
                &mut commands,
                Edit::Take {
                    function: function.clone(),
                    from: s.platform.clone(),
                },
            );
            // ATL-73: and the take there, offered or not.
            once(
                &mut commands,
                Edit::TakeThere {
                    function: function.clone(),
                    to: s.platform,
                },
            );
        }
    }
    q.edit_previews = commands.clone();
    q.commands = commands;
    Ok(q)
}

/// The recording of tiny's project measured on both platforms (ATL-66.7), made afresh from the
/// one in `scratch`: on PS4, and with its session on PS5.
pub fn both(scratch: &Path) -> Result<Recording, String> {
    let settings = settings()?;
    let dir = tiny::both(scratch)?;
    let mut open = move || -> Result<Box<dyn Atlas>, String> {
        Ok(Box::new(tiny::open_both(&dir, &settings)?))
    };
    let mut q = {
        let a = open()?;
        both_questions(a.as_ref())?
    };
    let sub = {
        let mut a = open()?;
        let against = a.revision();
        a.select(atlas_api::Select {
            against,
            selection: atlas_api::Selection {
                platform: "ps5".into(),
            },
        })
        .map_err(|e| format!("ps5 not selected: {e}"))?;
        both_questions(a.as_ref())?
    };
    q.platforms = vec![("ps5".to_string(), sub)];
    replay::ask(&q, &mut open)
}

/// tiny's family clockid as the family panel edits it in place (owner, 2026-10-15).
fn in_place_set(a: &dyn Atlas) -> Option<atlas_api::ConstantSet> {
    a.constant_set(a.revision(), tiny::TINY, typed::in_place::SET)
        .ok()
}

/// Its value of one's own as the panel asks it, as filled and as typed: renamed, and given a name
/// FreeBSD's family has (refused at the row).
fn in_place_questions(a: &dyn Atlas, q: &mut Questions) {
    let Some(s) = in_place_set(a) else {
        return;
    };
    let current = s
        .values
        .iter()
        .find(|v| v.value == typed::in_place::VALUE)
        .map(|v| v.name.clone())
        .unwrap_or_default();
    for name in [
        current.as_str(),
        typed::in_place::NAME,
        typed::in_place::TAKEN,
    ] {
        if let Some(ask) = typed::in_place::ask(&s, name) {
            once(&mut q.value_rows, ask);
        }
    }
}

/// Its value renamed in place, one edit; the family renamed, and renamed as a standard type
/// (refused at `to`).
fn in_place_commands(a: &dyn Atlas, add: &mut dyn FnMut(Edit)) {
    let Some(s) = in_place_set(a) else {
        return;
    };
    if let Some(e) = typed::in_place::edit(&s, typed::in_place::NAME) {
        add(e);
    }
    for to in [typed::in_place::RENAMED, typed::in_place::TAKEN_TYPE] {
        add(typed::in_place::rename(tiny::TINY, to));
    }
}

#[cfg(test)]
mod pending_controls {
    use super::*;

    /// A value's offered source belongs to both preview and Apply. Removing the forms
    /// removes these queries, so a recording cannot silently substitute the entry's source.
    #[test]
    fn value_trials_and_commands_use_the_forms_source() {
        let mut recording = atlas_fake::Fake::tiny().recording().clone();
        let mut q = Questions::default();
        pending_questions(&recording, &mut q);
        let values: Vec<_> = q
            .trials
            .iter()
            .filter_map(|ask| match ask {
                TrialAsk::Edits { edit, .. } if matches!(edit.as_ref(), Edit::Value { .. }) => {
                    Some(edit.as_ref())
                }
                _ => None,
            })
            .collect();
        assert!(!values.is_empty());
        for edit in values {
            assert!(q.commands.contains(edit));
        }
        recording.forms.clear();
        let mut control = Questions::default();
        pending_questions(&recording, &mut control);
        assert!(!control.trials.iter().any(|ask| matches!(ask, TrialAsk::Edits { edit, .. } if matches!(edit.as_ref(), Edit::Value { .. }))));
        assert!(!control
            .commands
            .iter()
            .any(|e| matches!(e, Edit::Value { .. })));
    }
}

#[cfg(test)]
mod reading_record_tests {
    use super::*;
    #[test]
    fn late_type_cards_also_record_their_link_targets() {
        let fake = atlas_fake::Fake::tiny();
        let (at, card) = fake
            .recording()
            .code_views
            .types
            .iter()
            .find(|(_, c)| c.as_ref().is_ok_and(|c| !c.links().is_empty()))
            .unwrap();
        let target = atlas_api::TypeAt {
            function: at.function.clone(),
            name: card.as_ref().unwrap().links()[0].clone(),
        };
        let mut q = Questions {
            types: vec![at.clone()],
            ..Questions::default()
        };
        assert!(
            !q.types.contains(&target),
            "control: late card without link discovery"
        );
        type_links(&fake, &mut q, None);
        assert!(q.types.contains(&target));
    }
}
