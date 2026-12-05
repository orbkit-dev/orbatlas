//! ATL-56's measurement (first phase): what the desktop asks after typical edits on libkernel, on
//! the owner's store, each query timed and each answer compared with the one before it.
//!
//! The real window (atlas-ui, in the background as the desktop runs it) is drawn headless, frame
//! after frame on an egui context of its own, over atlas-app opened as `orbatlas` opens a project; between atlas-ui's cache and
//! atlas-app sits a wrapper that times every query and command and digests every answer. An edit
//! goes through the window's own cache (`AtlasUi::atlas`, the `Cached`), so every view asks again
//! exactly what it asks after an edit made from it. Each edit is made, the window let settle, then
//! taken back (Undo) and let settle again, `--reps` times.
//!
//! ```text
//! ORBATLAS_STORE=~/ps4-abi-store cargo run --release -p orbatlas --example edit_costs -- \
//!     --project <a scratch copy of orbdata> --out costs.jsonl [--layout default|all] [--reps 5]
//! ```
//!
//! ⚠ It writes the project it is given (a save is measured): give it a copy. It reads the store
//! only. Each line of `--out` is one JSON record: a phase, a query or a command, its time.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use atlas_api::*;
use atlas_app::api::App;
use atlas_ui::AtlasUi;
use serde::Serialize;
use serde_json::json;

/// What the wrapper writes down, shared with the harness.
struct Log {
    out: std::fs::File,
    phase: String,
    /// When the phase began.
    since: Instant,
    /// A query or a command is running on the worker.
    busy: bool,
    /// When the worker last finished something.
    last: Instant,
    /// Each query's last answer's digest, by its key.
    digests: HashMap<String, u64>,
    /// Records of this phase, for the harness's summary line.
    queries: usize,
}

impl Log {
    fn write(&mut self, v: serde_json::Value) {
        let _ = writeln!(self.out, "{v}");
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn digest<T: Serialize>(v: &T) -> u64 {
    let s = serde_json::to_string(v).unwrap_or_default();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

/// atlas-app behind a stopwatch.
struct Timed {
    app: App,
    log: Arc<Mutex<Log>>,
}

impl Timed {
    fn timed<T: Serialize>(
        &self,
        name: &str,
        key: String,
        at: Revision,
        run: impl FnOnce(&App) -> T,
    ) -> T {
        let start = {
            let mut l = lock(&self.log);
            l.busy = true;
            l.since.elapsed()
        };
        let t = Instant::now();
        let got = run(&self.app);
        let ms = t.elapsed().as_secs_f64() * 1e3;
        let d = digest(&got);
        // A refusal is said, so an answer that changed into one is told from one recomputed.
        let refused = serde_json::to_value(&got).ok().and_then(|v| {
            v.get("Err")
                .map(|e| e.to_string().chars().take(300).collect::<String>())
        });
        let built = if name == "function_c" || name == "function_list" {
            Some(self.app.built())
        } else {
            None
        };
        let mut l = lock(&self.log);
        let before = l.digests.insert(key.clone(), d);
        let changed = before.map(|b| b != d);
        let phase = l.phase.clone();
        l.queries += 1;
        l.write(json!({
            "phase": phase, "kind": "query", "name": name, "key": key, "rev": at.0,
            "start_ms": start.as_secs_f64() * 1e3, "ms": ms, "changed": changed,
            "built": built, "refused": refused,
        }));
        l.busy = false;
        l.last = Instant::now();
        got
    }
}

macro_rules! via {
    ($($m:ident ( $($a:ident : $t:ty),* ) -> $r:ty;)*) => {
        $(fn $m(&self, at: Revision, $($a: $t),*) -> $r {
            let key = format!("{} {:?}", stringify!($m), ($(&$a,)*));
            self.timed(stringify!($m), key, at, |app| app.$m(at, $($a),*))
        })*
    };
}

impl Atlas for Timed {
    fn revision(&self) -> Revision {
        self.app.revision()
    }

    fn functions(&self) -> Vec<(FunctionId, String)> {
        let at = self.app.revision();
        self.timed("functions", "functions".into(), at, |app| app.functions())
    }

    via! {
        function_c(f: &FunctionId) -> Result<FunctionC, Refusal>;
        call_card(c: &CallAt) -> Result<CallCard, Refusal>;
        token_menu(t: &TokenAt) -> Result<TokenMenu, Refusal>;
        customize_form(l: &LocalId) -> Result<CustomizeForm, Refusal>;
        next_function(libraries: &[String]) -> Result<atlas_api::NextFunction, Refusal>;
        reading(f: &FunctionId) -> Result<atlas_api::Reading, Refusal>;
        steps(f: &FunctionId) -> Result<Steps, Refusal>;
        manual(p: &PageId) -> Result<ManualPage, Refusal>;
        header(l: &str) -> Result<HeaderPreview, Refusal>;
        preview_page(p: &str) -> Result<PreviewFile, Refusal>;
        preview_url(f: &FunctionId) -> Result<String, Refusal>;
        versions(l: &str) -> Result<Versions, Refusal>;
        layouts(l: &str) -> Result<Layouts, Refusal>;
        layout(k: &str) -> Result<Layout, Refusal>;
        layout_steps(k: &str) -> Result<StepList, Refusal>;
        layout_proposals(k: &str, f: Option<usize>) -> Result<Proposals, Refusal>;
        module_state(l: &str) -> Result<Vec<Range>, Refusal>;
        range_steps(l: &str, s: u64, e: u64) -> Result<StepList, Refusal>;
        range_detail(l: &str, s: u64, e: u64) -> Result<atlas_api::RangeDetail, Refusal>;
        firmware_comparison(l: &str, o: &str) -> Result<atlas_api::FirmwareComparison, Refusal>;
        code_comparison(f: &FunctionId, o: &str) -> Result<atlas_api::CodeComparison, Refusal>;
        nid_of(n: &str) -> Result<String, Refusal>;
        other_sides(f: &FunctionId) -> Result<Vec<atlas_api::OtherSide>, Refusal>;
        platform_comparison(l: &str, o: &str) -> Result<atlas_api::PlatformComparison, Refusal>;
        platform_code(f: &FunctionId, o: &str) -> Result<atlas_api::CodeComparison, Refusal>;
        function_list(q: &ListQuery) -> Result<FunctionList, Refusal>;
        notes(l: Option<&str>) -> Result<Vec<atlas_api::FunctionNote>, Refusal>;
        declaration(f: &FunctionId) -> Result<Declaration, Refusal>;
        step_evidence(s: &StepAt) -> Result<Vec<EvidenceEntry>, Refusal>;
        fill_in(s: &StepAt) -> Result<FillIn, Refusal>;
        carry(f: &FunctionId) -> Result<CarryView, Refusal>;
        source_form(o: &FormFor) -> Result<SourceForm, Refusal>;
        check_source(a: &CheckAsk) -> Result<Checked, Refusal>;
        constants(l: &str) -> Result<ConstantList, Refusal>;
        constant_set(l: &str, s: &str) -> Result<ConstantSet, Refusal>;
        value_rows(k: &atlas_api::RowsAsk) -> Result<atlas_api::RowsChecked, Refusal>;
        constant_family(l: &str, f: &Family, a: Option<&(FunctionId, usize)>) -> Result<FamilyYield, Refusal>;
        constant_argument(a: &(FunctionId, usize)) -> Result<ArgumentDetails, Refusal>;
        constant_headers(l: &str, t: &str, a: &(FunctionId, usize)) -> Result<Vec<HeaderProposal>, Refusal>;
        arg_values(f: &FunctionId) -> Result<Vec<ArgValues>, Refusal>;
        pages_of(f: &FunctionId) -> Result<FunctionPages, Refusal>;
        store_at(p: &str) -> Result<atlas_api::Store, Refusal>;
        dump_at(p: &str) -> Result<atlas_api::DumpRead, Refusal>;
        listing(f: &FunctionId) -> Result<Listing, Refusal>;
        listing_card(c: &CallAt) -> Result<CallCard, Refusal>;
        listing_menu(t: &TokenAt) -> Result<TokenMenu, Refusal>;
        follow(v: View, c: &CallAt) -> Result<Followed, Refusal>;
        trial(a: &TrialAsk) -> Result<Vec<CodeLine>, Refusal>;
        split_panel(l: &LocalId) -> Result<SplitPanel, Refusal>;
        global_proposal(t: &TokenAt) -> Result<GlobalProposal, Refusal>;
        type_card(t: &TypeAt) -> Result<TypeCard, Refusal>;
        summary(f: &FunctionId) -> Result<Summary, Refusal>;
        pointer_targets(view: View, token: &TokenAt) -> Result<Vec<atlas_api::PointerTarget>, Refusal>;
        pointer_accesses(target: &atlas_api::PointerTarget) -> Result<Vec<atlas_api::PointerAccess>, Refusal>;
        touches(l: &str, a: u64) -> Result<atlas_api::Touches, Refusal>;
        function_at(l: &str, a: u64) -> Result<atlas_api::FunctionAt, Refusal>;
        call_sites(f: &FunctionId) -> Result<atlas_api::CallSites, Refusal>;
        kept_c(f: &FunctionId) -> Result<FunctionC, Refusal>;
        kept_current(f: &FunctionId) -> Result<bool, Refusal>;
        library_find(a: &atlas_api::FindAsk) -> Result<atlas_api::LibraryFound, Refusal>;
        internal(f: &FunctionId) -> Result<Internal, Refusal>;
        image_structures(f: &FunctionId) -> Result<ImageStructures, Refusal>;
        image_structure(s: &StructureAt) -> Result<ImageStructure, Refusal>;
        field_type_size(s: &TypeSizeAt) -> Result<Option<u64>, Refusal>;
        review_detail(c: usize) -> Result<ReviewDetail, Refusal>;
        result(f: &FunctionId) -> Result<FunctionResult, Refusal>;
        preview_edit(e: &Edit) -> Result<EditPreview, Refusal>;
        try_edits(t: &atlas_api::EditTrial) -> Result<atlas_api::Tried, Refusal>;
    }

    fn project(&self, at: Revision) -> Result<Project, Refusal> {
        self.timed("project", "project".into(), at, |app| app.project(at))
    }

    fn progress(&self, at: Revision) -> Result<ProjectProgress, Refusal> {
        self.timed("progress", "progress".into(), at, |app| app.progress(at))
    }

    fn history(&self, at: Revision) -> Result<History, Refusal> {
        self.timed("history", "history".into(), at, |app| app.history(at))
    }

    fn unsaved(&self, at: Revision) -> Result<Unsaved, Refusal> {
        self.timed("unsaved", "unsaved".into(), at, |app| app.unsaved(at))
    }

    fn review(&self, at: Revision) -> Result<Review, Refusal> {
        self.timed("review", "review".into(), at, |app| app.review(at))
    }

    fn configure(&mut self, configure: Configure) -> Configured {
        self.app.configure(configure)
    }

    fn select(&mut self, select: atlas_api::Select) -> Result<Applied, Refusal> {
        self.app.select(select)
    }

    fn command(&mut self, command: Command) -> Result<Applied, Refusal> {
        let edit = format!("{:?}", command.edit);
        let start = {
            let mut l = lock(&self.log);
            l.busy = true;
            l.since.elapsed()
        };
        let t = Instant::now();
        let got = self.app.command(command);
        let ms = t.elapsed().as_secs_f64() * 1e3;
        let built = self.app.built();
        let mut l = lock(&self.log);
        let phase = l.phase.clone();
        l.write(json!({
            "phase": phase, "kind": "command", "edit": edit, "rev": self.app.revision().0,
            "start_ms": start.as_secs_f64() * 1e3, "ms": ms, "ok": got.is_ok(),
            "answer": format!("{got:?}"), "built": built,
        }));
        l.busy = false;
        l.last = Instant::now();
        got
    }

    fn start_job(&mut self, start: StartJob) -> Result<Started, Refusal> {
        self.app.start_job(start)
    }

    fn finish_job(&mut self, id: JobId) -> Result<Applied, Refusal> {
        self.app.finish_job(id)
    }
}

/// The children of this process: the decompiler's pid changes when it is started again.
fn children() -> Vec<String> {
    let me = std::process::id().to_string();
    std::process::Command::new("pgrep")
        .args(["-P", &me])
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .split_whitespace()
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

struct Run {
    ctx: egui::Context,
    ui: AtlasUi,
    size: egui::Vec2,
    log: Arc<Mutex<Log>>,
}

impl Run {
    /// One frame drawn, as the window draws it.
    fn frame(&mut self) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)),
            ..Default::default()
        };
        let ui = &mut self.ui;
        let _ = self.ctx.run_ui(input, |u| ui.ui(u));
    }

    fn begin(&mut self, phase: &str) {
        let mut l = lock(&self.log);
        l.phase = phase.to_string();
        l.since = Instant::now();
        l.last = Instant::now();
        l.queries = 0;
        let kids = children();
        l.write(json!({"phase": phase, "kind": "begin", "children": kids}));
        eprintln!("== {phase}");
    }

    /// Frames until the worker has had nothing to do for `quiet` and the window shows no Loading.
    fn settle(&mut self) -> f64 {
        let quiet = Duration::from_millis(700);
        let start = Instant::now();
        let mut frames = 0u64;
        loop {
            self.frame();
            frames += 1;
            std::thread::sleep(Duration::from_millis(4));
            let (busy, last) = {
                let l = lock(&self.log);
                (l.busy, l.last)
            };
            if !busy && last.elapsed() > quiet {
                break;
            }
            assert!(
                start.elapsed() < Duration::from_secs(300),
                "still asking after 300 s"
            );
        }
        let mut l = lock(&self.log);
        // The time to the last answer, from the phase's beginning.
        let settled = (l.last - l.since).as_secs_f64() * 1e3;
        let kids = children();
        let (phase, queries) = (l.phase.clone(), l.queries);
        l.write(
            json!({"phase": phase, "kind": "settled", "ms": settled, "frames": frames,
            "queries": queries, "children": kids}),
        );
        eprintln!("   settled in {settled:.0} ms, {queries} queries, {frames} frames");
        settled
    }

    /// `edit` made through the window's cache, as a view makes it.
    fn command(&mut self, edit: Edit) -> Result<Applied, Refusal> {
        let ui = &mut self.ui;
        let against = ui.atlas.revision();
        let t = Instant::now();
        let got = ui.atlas.command(Command { against, edit });
        let ms = t.elapsed().as_secs_f64() * 1e3;
        let mut l = lock(&self.log);
        let phase = l.phase.clone();
        l.write(json!({"phase": phase, "kind": "through-cache", "ms": ms, "ok": got.is_ok()}));
        got
    }

    fn select(&mut self, f: &FunctionId) {
        let ui = &mut self.ui;
        ui.sel.function = Some(f.clone());
        ui.sel.token = None;
        ui.sel.step = None;
        ui.sel.line = None;
    }
}

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1).cloned())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let project = PathBuf::from(arg(&args, "--project").expect("--project <a scratch copy>"));
    let out = PathBuf::from(arg(&args, "--out").expect("--out <file.jsonl>"));
    let layout = arg(&args, "--layout").unwrap_or_else(|| "default".into());
    let reps: usize = arg(&args, "--reps").map_or(5, |r| r.parse().expect("--reps n"));

    let mut locator = atlas_app::commands::Locator::from_process();
    if let (Some(var), Ok(here)) = (locator.store_var.clone(), std::env::current_dir()) {
        locator.store_var = Some(here.join(var).into_os_string());
    }
    let out = std::fs::File::create(&out).expect("--out");
    std::env::set_current_dir(&project).expect("the project");
    let log = Arc::new(Mutex::new(Log {
        out,
        phase: "open".into(),
        since: Instant::now(),
        busy: false,
        last: Instant::now(),
        digests: HashMap::new(),
        queries: 0,
    }));
    let uptime = std::process::Command::new("uptime")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    lock(&log).write(json!({"kind": "machine", "uptime": uptime, "layout": layout, "reps": reps}));

    // Opened as orbatlas opens a project: once to find what the edits are made of (not timed),
    // dropped, then again for the window, so its first C is decompiled cold.
    let open = || {
        atlas_app::commands::project::open(
            std::path::Path::new("."),
            Some("libkernel"),
            &locator,
            atlas_app::settings::Settings::located(),
        )
        .unwrap_or_else(|e| panic!("{e}"))
        .app
    };
    let app = open();

    // What the edits are made of, read before the window (and not timed).
    let functions = app.functions();
    let by_name = |n: &str| {
        functions
            .iter()
            .find(|(f, name)| name == n && f.library == "libkernel")
            .map(|(f, _)| f.clone())
            .unwrap_or_else(|| panic!("libkernel lists no {n}"))
    };
    let rename = by_name("sceKernelRename");
    let time = by_name("sceKernelGetProcessTime");
    let rev = app.revision();
    let rename_c = app.function_c(rev, &rename).expect("sceKernelRename's C");
    let time_c = app
        .function_c(rev, &time)
        .expect("sceKernelGetProcessTime's C");
    let read = |at: u64| Source::Reading {
        corpus: None,
        image: "libkernel.sprx".into(),
        at: format!("{at:#x}"),
    };
    let steps = app.steps(rev, &rename).expect("sceKernelRename's steps");
    let arity = (0..steps.steps.len())
        .find_map(|step| {
            let at = StepAt {
                function: rename.clone(),
                step,
            };
            app.fill_in(rev, &at).ok()?.arity
        })
        .expect("sceKernelRename's arity step");
    let other_arity = *arity
        .values
        .iter()
        .find(|v| Some(**v) != arity.chosen)
        .expect("another arity offered");
    eprintln!(
        "arity of sceKernelRename: {:?}, chosen {:?}; tried {other_arity}",
        arity.values, arity.chosen
    );
    // A local of sceKernelGetProcessTime's C, by its first token that is one.
    let local = time_c
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find_map(|t| match &t.subject {
            Some(Subject::Local { storage }) => Some(LocalId {
                function: time.clone(),
                storage: storage.clone(),
            }),
            _ => None,
        })
        .expect("a local in sceKernelGetProcessTime's C");
    let form = app.customize_form(rev, &local).expect("the local's form");
    eprintln!("local: {:?} {} {}", local.storage, form.ty, form.name);
    // An image structure that libkernel's annotations hold.
    let structures = app
        .image_structures(rev, &time)
        .expect("libkernel's image structures");
    eprintln!("image structures: {structures:?}");
    // An API layout: nanosleep's rmtp (sceKernelNanosleep, arg1), as atlas-app's store test reads it.
    let layout_key = "libkernel:QvsZxomvUHs:arg1".to_string();
    let layout_now = app.layout(rev, &layout_key).expect("the layout");
    eprintln!("layout: {layout_now:?}");

    drop(app);
    let t = Instant::now();
    let app = open();
    let open_ms = t.elapsed().as_secs_f64() * 1e3;
    lock(&log).write(json!({"phase": "open", "kind": "project-open", "ms": open_ms}));
    eprintln!("project opened in {open_ms:.0} ms");
    let ui = AtlasUi::in_background(
        Box::new(Timed {
            app,
            log: log.clone(),
        }),
        None,
        atlas_ui::cache::BUDGET,
    );
    let mut ui = ui;
    ui.library_given = Some("libkernel".into());
    // ATL-55.5: the columns are fixed; `all` shows as much of Functions as they hold at once, the
    // function list open beside the C and the steps (the evidence never shows beside the list).
    let size = if layout == "all" {
        ui.show_tab(atlas_ui::Tab::Functions);
        (2560.0, 1600.0)
    } else {
        (1440.0, 900.0)
    };
    ui.sel.layout = Some(layout_key.clone());
    {
        let mut l = lock(&log);
        l.phase = "first frames".into();
        l.since = Instant::now();
    }
    let mut run = Run {
        ctx: egui::Context::default(),
        ui,
        size: egui::vec2(size.0, size.1),
        log,
    };
    run.settle();

    // Switching functions, for reference.
    for i in 0..reps {
        run.begin(&format!("switch to sceKernelRename #{i}"));
        run.select(&rename);
        run.settle();
        run.begin(&format!("switch to sceKernelGetProcessTime #{i}"));
        run.select(&time);
        run.settle();
    }

    struct Plan {
        name: &'static str,
        on: FunctionId,
        /// Made once before the repetitions, and kept.
        setup: Vec<Edit>,
        edit: Box<dyn Fn(usize) -> Edit>,
    }
    let r = rename.clone();
    let ra = rename_c.address;
    let tm = time.clone();
    let ta = time_c.address;
    let f = form.clone();
    let lk = layout_key.clone();
    let structure = "SysctlMibCache".to_string();
    let plans: Vec<Plan> = vec![
        Plan {
            name: "param name",
            on: rename.clone(),
            setup: vec![],
            edit: {
                let r = r.clone();
                Box::new(move |i| Edit::Param {
                    function: r.clone(),
                    index: 0,
                    part: Part::Name,
                    text: format!("atlas_from{i}"),
                    source: read(ra),
                    also: vec![],
                })
            },
        },
        Plan {
            name: "param type",
            on: rename.clone(),
            setup: vec![],
            edit: {
                let r = r.clone();
                Box::new(move |i| Edit::Param {
                    function: r.clone(),
                    index: 0,
                    part: Part::Type,
                    text: if i % 2 == 0 { "const void *" } else { "char *" }.into(),
                    source: read(ra),
                    also: vec![],
                })
            },
        },
        Plan {
            name: "arity",
            on: rename.clone(),
            setup: vec![],
            edit: {
                let r = r.clone();
                Box::new(move |_| Edit::Arity {
                    function: r.clone(),
                    arity: other_arity,
                    source: read(ra),
                    also: vec![],
                })
            },
        },
        Plan {
            name: "description",
            on: rename.clone(),
            setup: vec![],
            edit: {
                let r = r.clone();
                Box::new(move |i| Edit::Doc {
                    function: r.clone(),
                    param: None,
                    text: format!("Renames a file, measured {i}."),
                    source: read(ra),
                    also: vec![],
                })
            },
        },
        Plan {
            name: "local rename",
            on: time.clone(),
            setup: vec![],
            edit: Box::new(move |i| {
                Edit::Local(CustomizeLocal {
                    local: f.local.clone(),
                    name: format!("atlas_local{i}"),
                    ty: f.ty.clone(),
                    array: f.array,
                    source: f.source.pick.clone(),
                })
            }),
        },
        Plan {
            name: "image structure field",
            on: time.clone(),
            setup: vec![],
            edit: {
                let tm = tm.clone();
                Box::new(move |i| Edit::Restructure {
                    function: tm.clone(),
                    structure: structure.clone(),
                    change: StructureChange::Field {
                        offset: 8,
                        size: 4,
                        name: format!("atlas_len{i}"),
                        ty: Some("uint32_t".into()),
                        source: read(ta),
                    },
                })
            },
        },
        Plan {
            name: "api structure name",
            on: rename.clone(),
            setup: vec![],
            edit: {
                let lk = layout_key.clone();
                Box::new(move |i| Edit::Structure {
                    layout: lk.clone(),
                    name: format!("atlas_ts{i}"),
                    source: read(ra),
                })
            },
        },
        Plan {
            name: "api structure field",
            on: rename.clone(),
            // libkernel binds no API structure: one is named, and given a field, first.
            setup: vec![
                Edit::Structure {
                    layout: layout_key.clone(),
                    name: "atlas_timespec".into(),
                    source: read(ra),
                },
                Edit::AddField {
                    layout: layout_key.clone(),
                },
            ],
            edit: Box::new(move |i| Edit::Field {
                layout: lk.clone(),
                index: 0,
                part: Part::Name,
                text: format!("atlas_field{i}"),
                source: read(ra),
            }),
        },
    ];

    for p in &plans {
        run.begin(&format!("select for {}", p.name));
        run.select(&p.on);
        run.settle();
        for e in &p.setup {
            run.begin(&format!("setup for {}", p.name));
            if let Err(e) = run.command(e.clone()) {
                panic!("{}: setup refused: {e:?}", p.name);
            }
            run.settle();
        }
        for i in 0..reps {
            run.begin(&format!("{} #{i}", p.name));
            match run.command((p.edit)(i)) {
                Ok(_) => {}
                Err(e) => panic!("{}: refused: {e:?}", p.name),
            }
            run.settle();
            run.begin(&format!("undo {} #{i}", p.name));
            run.command(Edit::Undo).expect("undo");
            run.settle();
        }
    }

    // A save after an edit: the edit's own time includes what a save writes (ATL-53).
    for i in 0..reps.min(3) {
        run.begin(&format!("select for save #{i}"));
        run.select(&rename);
        run.settle();
        run.begin(&format!("param name before save #{i}"));
        run.command((plans[0].edit)(100 + i)).expect("the edit");
        run.settle();
        run.begin(&format!("save #{i}"));
        run.command(Edit::Save { confirmed: vec![] }).expect("save");
        run.settle();
    }
    eprintln!("done");
}
