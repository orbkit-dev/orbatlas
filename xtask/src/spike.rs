//! `record-spike`: ATL-1's recording, asked of atlas-app over a project made from the reference
//! data (orbdata) at the commit its clone's HEAD is (decision-22: recorded from HEAD when the spike's
//! tests need it, and never a reference anything is held to) and the owner's store (`$ORBATLAS_STORE`, read
//! only), as `cargo xtask record` asks it over tiny.c (record.rs): the questions are found by
//! asking, and asked again, each command of a fresh atlas-app after the edits it is made over. It
//! holds Sony's code as decompiled C, so it is written under `~/.cache/orbatlas-spike/`
//! (atlas_fake::spike_dir) and never into this repository.
//!
//! The project is a scratch copy (`git archive` of the checkout at that commit), so the commands
//! recorded write the copy's names/ and annotations/, never the clone's; it is removed after.
//! Before anything is asked, the judgements on the functions recorded whole are put to the spike's
//! own starting point ([`start`]), so the owner's naming never moves what the spike's tests see.

use std::path::{Path, PathBuf};

use atlas_api::{
    Atlas, BindTarget, CarrySection, Command, CustomizeLocal, Edit, FieldOf, FormFor, FunctionId,
    ListQuery, ListView, PageId, Part, SetKind, Source, Subject,
};
use atlas_app::api::function::{default_pick, first_pick};
use atlas_fake::replay;
use atlas_fake::{typed, Recording};

pub const LIBRARY: &str = "libSceRandom";
pub const NID: &str = "PI7jIZj4pcE";

/// Every function recorded whole (its C, menus, cards, forms, steps and views), the first the
/// spike's: sceKernelRename is the function view's (ATL-2.3), for its arity choice and the
/// FreeBSD page it carries; sceKernelGetCompiledSdkVersion, which the spike's function calls and
/// which reads a global, and libSceLibcInternal's memcpy, which nothing measures (ATL-2.4).
pub const FUNCTIONS: &[(&str, &str)] = &[
    (LIBRARY, NID),
    ("libkernel", "52NcYU9+lEo"),
    ("libkernel", "WB66evu8bsU"),
    ("libSceLibcInternal", "Q3VBxCXhUHs"),
];

/// A library's lists as recorded: every function, the named ones, and libkernel's by a search
/// and by the set orbsdk.
const SEARCHES: &[(&str, &str)] = &[("libkernel", "Rename")];
const SETS: &[(&str, &str)] = &[("libkernel", "orbsdk")];

/// A command and the edits it is made over, each of a fresh atlas-app.
struct Plan {
    setup: Vec<Edit>,
    edit: Edit,
}

fn plan(edit: Edit) -> Plan {
    Plan {
        setup: vec![],
        edit,
    }
}

fn f(library: &str, nid: &str) -> FunctionId {
    FunctionId {
        library: library.into(),
        function: nid.into(),
    }
}

pub fn run(args: &[String]) -> Result<(), String> {
    if !args.is_empty() {
        return Err("usage: cargo xtask record-spike (ORBATLAS_STORE set, read only)".into());
    }
    let store = std::env::var_os("ORBATLAS_STORE")
        .filter(|s| !s.is_empty())
        .ok_or("record-spike reads the store: set ORBATLAS_STORE to it (read only)")?;
    let (reference, commit) =
        atlas_app::commands::project::reference(&atlas_testkit::pins::Cache::from_env()?)?;
    let scratch = Scratch(std::env::temp_dir().join(format!(
        "orbatlas-spike-{}-{}",
        commit.get(..7).unwrap_or(&commit),
        std::process::id()
    )));
    let _ = std::fs::remove_dir_all(&scratch.0);
    atlas_app::commands::project::checkout(&reference, &commit, &scratch.0)?;
    // As the desktop opens it: the project the working directory, so nothing names where it lies.
    let back = std::env::current_dir().map_err(|e| e.to_string())?;
    std::env::set_current_dir(&scratch.0).map_err(|e| format!("{}: {e}", scratch.0.display()))?;
    let locator = atlas_app::commands::Locator {
        home: std::env::var_os("HOME").map(PathBuf::from),
        store_var: Some(store),
    };
    let recording = start(&locator).and_then(|()| record(&locator, &commit));
    std::env::set_current_dir(back).map_err(|e| e.to_string())?;
    drop(scratch);
    let recording = recording?;
    let path = atlas_fake::recording_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let text = serde_json::to_string_pretty(&recording).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    let fake = atlas_fake::Fake::new(recording);
    let gaps = fake.gaps();
    println!(
        "record-spike: {} ({} menus, {} cards, {} forms, {} commands); {} gaps",
        path.display(),
        fake.recording().menus.len(),
        fake.recording().cards.len(),
        fake.recording().forms.len(),
        fake.recording().commands.len(),
        gaps.len()
    );
    for g in gaps {
        println!("  {g}");
    }
    Ok(())
}

/// The scratch project, removed when dropped.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// atlas-app over the project in the working directory, `LIBRARY` open.
fn open(locator: &atlas_app::commands::Locator) -> Result<Box<dyn Atlas>, String> {
    let opened = atlas_app::commands::project::open(
        Path::new("."),
        Some(LIBRARY),
        locator,
        atlas_app::settings::Settings::located(),
    )?;
    Ok(Box::new(opened.app))
}

/// The judgements on the functions recorded whole, as the spike's tests start from them whatever
/// the owner has judged since (decision-22: no test follows the owner's naming): the spike's
/// function ready, the others not; no section of a FreeBSD page carried and no page under SEE
/// ALSO. Made as a person makes them, by atlas-app's commands, and saved into the scratch copy
/// before anything is recorded; a judgement atlas-app refuses fails the recording.
fn start(locator: &atlas_app::commands::Locator) -> Result<(), String> {
    let mut a = open(locator)?;
    let mut edits = Vec::new();
    let mut last = Vec::new();
    for (k, (l, n)) in FUNCTIONS.iter().enumerate() {
        let function = f(l, n);
        let wanted = k == 0;
        let at = a.revision();
        // A library nothing measures has no steps and takes no judgement (ATL-2.4): nothing of
        // it to put.
        let Ok(steps) = a.steps(at, &function) else {
            continue;
        };
        let mut ready = false;
        let mut listed = Vec::new();
        let mut arity = None;
        let params = steps.steps.iter().filter(|s| s.kind == "param").count() as u32;
        for (step, s) in steps.steps.iter().enumerate() {
            let open_arity = s.kind == "arity" && wanted && s.state != atlas_api::StepState::Done;
            if !open_arity && !matches!(s.kind.as_str(), "see_also" | "ready") {
                continue;
            }
            let at_step = atlas_api::StepAt {
                function: function.clone(),
                step,
            };
            let fill = a
                .fill_in(at, &at_step)
                .map_err(|r| format!("{l} {n}'s {} step: {r}", s.kind))?;
            match s.kind.as_str() {
                "ready" => ready = fill.ready.unwrap_or(false),
                "see_also" => listed.extend(fill.see_also.map(|c| c.listed).unwrap_or_default()),
                _ => arity = fill.arity.map(|c| c.values),
            }
        }
        // The function judged ready settles its count first where the measurement leaves it
        // open: the arguments its entry names, chosen within the bounds and read at its entry.
        if let Some(values) = arity {
            if !values.contains(&params) {
                return Err(format!(
                    "{l} {n}: its {params} arguments are not within the measured bounds {values:?}"
                ));
            }
            let entry = a
                .function_c(at, &function)
                .map_err(|r| format!("{l} {n}'s C: {r}"))?
                .address;
            last.push(Edit::Arity {
                function: function.clone(),
                arity: params,
                source: Source::Reading {
                    corpus: None,
                    image: format!("{l}.sprx"),
                    at: format!("{entry:#x}"),
                },
                also: vec![],
            });
        }
        // Not ready first, so nothing of it is taken back from a ready entry; ready last, over
        // the rest.
        let judged = Edit::Ready {
            function: function.clone(),
            ready: wanted,
        };
        if ready && !wanted {
            edits.push(judged.clone());
        }
        if let Ok(carry) = a.carry(at, &function) {
            for s in carry.sections.iter().filter(|s| s.carried) {
                edits.push(Edit::Carry {
                    function: function.clone(),
                    section: s.section,
                    carried: false,
                    chosen: None,
                });
            }
        }
        for page in listed {
            edits.push(Edit::SeeAlso {
                function: function.clone(),
                page,
                listed: false,
            });
        }
        if wanted && !ready {
            last.push(judged);
        }
    }
    edits.extend(last);
    edits.push(Edit::Save { confirmed: vec![] });
    for edit in edits {
        let against = a.revision();
        a.command(Command {
            against,
            edit: edit.clone(),
        })
        .map_err(|r| format!("the spike's starting judgement {edit:?} was refused: {r}"))?;
    }
    Ok(())
}

fn record(locator: &atlas_app::commands::Locator, commit: &str) -> Result<Recording, String> {
    let a = open(locator)?;
    let whole: Vec<FunctionId> = FUNCTIONS.iter().map(|(l, n)| f(l, n)).collect();
    let mut libraries: Vec<String> = FUNCTIONS.iter().map(|(l, _)| l.to_string()).collect();
    libraries.dedup();
    let mut lists = Vec::new();
    for l in &libraries {
        lists.push(ListQuery::of(l));
        lists.push(ListQuery {
            view: ListView::Named,
            ..ListQuery::of(l)
        });
        for (_, search) in SEARCHES.iter().filter(|(x, _)| x == l) {
            lists.push(ListQuery {
                search: (*search).into(),
                ..ListQuery::of(l)
            });
        }
        // ATL-74: a set's list names no library: the set from every library.
        for (_, set) in SETS.iter().filter(|(x, _)| x == l) {
            lists.push(ListQuery {
                set: Some((*set).into()),
                ..ListQuery::default()
            });
        }
    }
    let plan = crate::record::Plan {
        library: LIBRARY.into(),
        whole: whole.clone(),
        callees_of: Vec::new(),
        recorded_from: format!(
            "atlas-app over the reference data at {} and the owner's store (`cargo xtask \
             record-spike`): {}",
            commit.get(..7).unwrap_or(commit),
            FUNCTIONS
                .iter()
                .map(|(l, n)| format!("{l} {n}"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        versions: vec![LIBRARY.into(), "libkernel".into()],
        lists,
    };
    let none: crate::record::More = &|_, _| {};
    let mut q = crate::record::found(a.as_ref(), &plan, none, none)?;
    // The page the spike's manual view opened first: FreeBSD's unlink(2).
    let unlink = PageId {
        name: "unlink".into(),
        section: "2".into(),
    };
    if !q.pages.contains(&unlink) {
        q.pages.insert(0, unlink);
    }
    // ATL-66.7, ATL-73: a project holding more than one platform has the spike's function on
    // each other platform, whose takes and takes there are planned as tiny's are.
    let at = a.revision();
    if a.project(at).map_or(0, |p| p.platforms.len()) > 1 {
        q.other_sides = vec![whole[0].clone()];
    }
    // The functions with a note, every library, as the palette and atlas-cli notes ask.
    q.notes = true;
    let mut r = replay::ask_queries(&q, a.as_ref());
    drop(a);
    // The functions the spike lists: those it records whole, under the names their C gives.
    r.functions =
        r.c.iter()
            .filter(|c| whole.contains(&c.function))
            .map(|c| (c.function.clone(), c.name.clone()))
            .collect();
    (r.commands, r.unsaved) = commands(&plans(&r)?, locator)?;
    Ok(r)
}

/// Each plan's command, asked of a fresh atlas-app after the edits it is made over: its message,
/// or its refusal; and, for each applied but a save or a discard, what is unsaved after it (the
/// edits it is made over included, ATL-20).
fn commands(
    plans: &[Plan],
    locator: &atlas_app::commands::Locator,
) -> Result<(Vec<replay::Answered>, Vec<replay::Unsaved>), String> {
    let mut out: Vec<replay::Answered> = Vec::new();
    let mut unsaved: Vec<replay::Unsaved> = Vec::new();
    for p in plans {
        if out.iter().any(|(e, _)| *e == p.edit) {
            continue;
        }
        let mut a = open(locator)?;
        for s in &p.setup {
            let against = a.revision();
            a.command(Command {
                against,
                edit: s.clone(),
            })
            .map_err(|r| format!("the edit a command is made over was refused: {r}"))?;
        }
        let against = a.revision();
        let answer = a
            .command(Command {
                against,
                edit: p.edit.clone(),
            })
            .map(|applied| applied.message);
        let kept = !matches!(p.edit, Edit::Save { .. } | Edit::Discard);
        if kept && answer.is_ok() {
            if let Ok(left) = a.unsaved(a.revision()) {
                unsaved.push((p.edit.clone(), left));
            }
        }
        out.push((p.edit.clone(), answer));
    }
    Ok((out, unsaved))
}

/// One command of every kind: the edits a person makes of the spike's function and of the others
/// recorded whole, with the texts atlas_fake::typed names, and a refusal of several.
fn plans(r: &Recording) -> Result<Vec<Plan>, String> {
    let c = r.c.first().ok_or("the recording holds no C")?;
    let function = c.function.clone();
    let address = c.address;
    let first = r
        .forms
        .iter()
        .find(|f| f.local.function == function)
        .ok_or("the recording holds no local's form")?;
    let image = match &first.source.pick {
        Source::Reading { image, .. } => image.clone(),
        _ => format!("{LIBRARY}.sprx"),
    };
    let read = Source::Reading {
        corpus: None,
        image,
        at: format!("{address:#x}"),
    };
    let mut plans = Vec::new();
    // annotations/: each local named, one as an array of bytes, one refused, one typed unnamed.
    for (k, form) in r
        .forms
        .iter()
        .filter(|f| f.local.function == function)
        .enumerate()
    {
        plans.push(plan(Edit::Local(CustomizeLocal {
            local: form.local.clone(),
            name: typed::local(k),
            ty: form.ty.clone(),
            array: form.array,
            source: form.source.pick.clone(),
        })));
    }
    if let Some(form) = r
        .forms
        .iter()
        .find(|f| f.local.function == function && f.array.is_some())
    {
        plans.push(plan(Edit::Local(CustomizeLocal {
            local: form.local.clone(),
            name: "atlas_bytes".into(),
            ty: "uint8_t".into(),
            array: form.array,
            source: form.source.pick.clone(),
        })));
    }
    let base = CustomizeLocal {
        local: first.local.clone(),
        name: first.name.clone(),
        ty: first.ty.clone(),
        array: first.array,
        source: first.source.pick.clone(),
    };
    plans.push(plan(Edit::Local(CustomizeLocal {
        name: "1bad".into(),
        ..base.clone()
    })));
    plans.push(plan(Edit::Local(CustomizeLocal {
        ty: "uint64_t".into(),
        array: None,
        ..base.clone()
    })));

    plans.extend(name_plans(r, c, &read));

    plans.extend(structure_plans(r, c, &read));

    plans.extend(data_plans(c, &read));

    // constants: a value of a set not made, then every other edit of a set, each over a set made.
    let set = "atlas_set".to_string();
    plans.push(plan(Edit::ConstantValue {
        library: LIBRARY.into(),
        set: set.clone(),
        value: 1,
        name: "SCE_RANDOM_ATLAS".into(),
        source: read.clone(),
        note: None,
        was: None,
    }));
    plans.extend(function_view_plans(r));
    plans.extend(see_also_plans(r));
    plans.extend(set_plans(&read, set));
    plans.extend(code_view_plans(r, first)?);
    // ATL-66.7, ATL-73: the spike's function's take from each other platform and take there.
    crate::record::take_commands(r, &mut |e| plans.push(plan(e)));

    // Save and discard, each over the first local named.
    let named = Edit::Local(CustomizeLocal {
        name: typed::local(0),
        ..base
    });
    for edit in [Edit::Save { confirmed: vec![] }, Edit::Discard] {
        plans.push(Plan {
            setup: vec![named.clone()],
            edit,
        });
    }
    Ok(plans)
}

/// names/: the spike's function, its name, a parameter, its return, doc, error, page, arity,
/// and a section of FreeBSD's page carried.
fn name_plans(r: &Recording, c: &atlas_api::FunctionC, read: &Source) -> Vec<Plan> {
    let function = c.function.clone();
    let mut plans = Vec::new();
    for name in [c.name.clone(), format!("{}Wrong", c.name)] {
        plans.push(plan(Edit::FunctionName {
            function: function.clone(),
            name,
        }));
    }
    for (part, text) in [(Part::Name, "atlas_param"), (Part::Type, "void *")] {
        plans.push(plan(Edit::Param {
            function: function.clone(),
            index: 0,
            part,
            text: text.into(),
            source: read.clone(),
            also: vec![],
        }));
    }
    plans.push(plan(Edit::Returns {
        function: function.clone(),
        ty: "int32_t".into(),
        source: read.clone(),
        also: vec![],
    }));
    let bad = Source::Reading {
        corpus: None,
        image: format!("{LIBRARY}.sprx"),
        at: "zz".into(),
    };
    for source in [read.clone(), bad] {
        plans.push(plan(Edit::Doc {
            function: function.clone(),
            param: None,
            text: typed::DOC.into(),
            source,
            also: vec![],
        }));
    }
    // ATL-55.4: what RETURN VALUES says, typed.
    plans.push(plan(Edit::ReturnsDoc {
        function: function.clone(),
        text: typed::RETURNS_DOC.into(),
        source: read.clone(),
        also: vec![],
    }));
    plans.push(plan(Edit::Error {
        function: function.clone(),
        code: "SCE_RANDOM_ERROR_ATLAS".into(),
        text: typed::ERROR_TEXT.into(),
        source: read.clone(),
        also: vec![],
    }));
    plans.push(plan(Edit::FreebsdPage {
        function: function.clone(),
        page: PageId {
            name: "getrandom".into(),
            section: "2".into(),
        },
        source: read.clone(),
        also: vec![],
    }));
    // The arity: the first value offered, and one beyond every value offered.
    let values: Vec<u32> = r
        .function_views
        .fill_ins
        .iter()
        .filter(|(at, _)| at.function == function)
        .find_map(|(_, fill)| fill.as_ref().ok()?.arity.clone())
        .map(|a| a.values)
        .unwrap_or_default();
    let beyond = values.iter().max().map_or(7, |m| m + 1);
    for n in values.first().copied().into_iter().chain([beyond]) {
        plans.push(plan(Edit::Arity {
            function: function.clone(),
            arity: n,
            source: read.clone(),
            also: vec![],
        }));
    }
    // ATL-76: declared (void), accepted where the count is settled at 0 and refused elsewhere.
    plans.push(plan(Edit::NoArguments {
        function: function.clone(),
    }));
    plans.push(plan(Edit::Carry {
        function: function.clone(),
        section: CarrySection::Description,
        carried: true,
        chosen: None,
    }));

    plans
}

/// A structure, by a layout key of the function's first parameter, and its edits; a merge of
/// ranges libSceRandom does not have.
fn structure_plans(r: &Recording, c: &atlas_api::FunctionC, read: &Source) -> Vec<Plan> {
    let function = c.function.clone();
    let address = c.address;
    let mut plans = Vec::new();
    // A structure, by a layout key of the function's first parameter: named, a field named, a
    // filler split and a field merged.
    let layout = format!("{LIBRARY}:{NID}:arg0");
    plans.push(plan(Edit::Structure {
        layout: layout.clone(),
        name: "atlas_struct".into(),
        source: read.clone(),
    }));
    plans.push(plan(Edit::Field {
        layout: layout.clone(),
        index: 0,
        part: Part::Name,
        text: "atlas_field".into(),
        source: read.clone(),
    }));
    plans.push(plan(Edit::Split {
        layout: layout.clone(),
        at: 4,
    }));
    plans.push(plan(Edit::Merge {
        layout: layout.clone(),
        index: 0,
    }));
    // ATL-6: suggestions and flows taken, a structure bound, a field added, opaque; of the spike's
    // layout too where the recording holds none bound.
    plans.extend(crate::record::shape_edits(r, &layout).into_iter().map(plan));
    plans.push(plan(Edit::AddField {
        layout: layout.clone(),
    }));
    plans.push(plan(Edit::Opaque {
        layout: layout.clone(),
        opaque: true,
    }));
    // ATL-8: ready, unsure, a field removed, FreeBSD's layout taken, ranges merged.
    plans.extend(
        crate::record::structure_edits(r, &layout)
            .into_iter()
            .map(plan),
    );
    // libSceRandom has no candidate ranges: a merge of two that are not there is refused.
    plans.push(plan(Edit::MergeRanges {
        function: function.clone(),
        start: address,
        middle: address + 8,
        end: address + 16,
        name: "atlas_merged".into(),
        source: read.clone(),
    }));
    // decision-18: libSceRandom hands nothing out, so moving what its function returns is refused.
    plans.push(plan(Edit::MoveToStructures {
        layout: format!("{}:{}:ret", function.library, function.function),
    }));

    plans
}

/// annotations/: a label, a global, a scalar over its first bytes and a field of it.
fn data_plans(c: &atlas_api::FunctionC, read: &Source) -> Vec<Plan> {
    let function = c.function.clone();
    let address = c.address;
    let mut plans = Vec::new();
    // annotations/: a label of the first unexported call, else of the function shown; a global
    // over the first data address the C names (else the function's own, which is refused as
    // data), a scalar over its first bytes and a field of the structure laid there.
    let label_at = c
        .lines
        .iter()
        .flat_map(|l| &l.calls)
        .find_map(|call| {
            let t = call.target.as_ref()?;
            u64::from_str_radix(t.function.strip_prefix("fn_")?, 16).ok()
        })
        .unwrap_or(address);
    plans.push(plan(Edit::Label {
        function: function.clone(),
        address: label_at,
        name: typed::LABEL.into(),
        source: read.clone(),
        prototype: None,
    }));
    let global = c
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        // A datum of the image's own: an object exported or imported is named in names/ (ATL-16).
        .filter(|t| t.said.as_ref().is_none_or(|s| s.kind != "object"))
        .find_map(|t| match t.subject {
            Some(Subject::Global { address }) => Some(address),
            _ => None,
        })
        .unwrap_or(address);
    plans.push(plan(Edit::Global {
        function: function.clone(),
        at: global,
        size: 8,
        name: typed::GLOBAL.into(),
        source: read.clone(),
    }));
    plans.push(plan(Edit::GlobalScalar {
        function: function.clone(),
        at: global,
        size: 4,
        part: Part::Name,
        text: "atlas_scalar".into(),
        source: read.clone(),
    }));
    plans.push(plan(Edit::GlobalVariable {
        function: function.clone(),
        at: global,
        size: 8,
        name: "atlas_scalar".into(),
        ty: Some(typed::VARIABLE_POINTER.into()),
        source: read.clone(),
        structure: None,
    }));
    plans.push(plan(Edit::GlobalField {
        function: function.clone(),
        at: global,
        offset: 0,
        size: 4,
        part: Part::Name,
        text: "atlas_member".into(),
        source: read.clone(),
    }));
    // ATL-42: a structure of the image's annotations/ changed: its size (refused where the image
    // has none of that name, which is an answer too).
    plans.push(plan(Edit::Restructure {
        function: function.clone(),
        structure: typed::IMAGE_STRUCTURE.into(),
        change: atlas_api::StructureChange::Size {
            size: typed::IMAGE_STRUCTURE_SIZE,
        },
    }));
    // ATL-16: libkernel's exported __stack_chk_guard, which sceKernelGetCompiledSdkVersion's
    // canary reads, named in names/ by its NID.
    plans.push(plan(Edit::Object {
        function: f("libkernel", "WB66evu8bsU"),
        nid: "f7uOxY9mM1U".into(),
        library: None,
        name: typed::OBJECT.into(),
        ty: None,
        source: Source::Reading {
            corpus: None,
            image: "libkernel.sprx".into(),
            at: "0x61410".into(),
        },
    }));

    plans
}

/// Every edit of a set but a value, each over the set `set` made.
fn set_plans(read: &Source, set: String) -> Vec<Plan> {
    let mut plans = Vec::new();
    // decision-24: a set of one's own is made with its base (owner, 2026-10-14).
    let made = Edit::ConstantNew {
        library: LIBRARY.into(),
        set: set.clone(),
        kind: SetKind::Enum,
        base: Some("int32_t".into()),
    };
    plans.push(plan(made.clone()));
    let ty = BindTarget::Type {
        ty: "atlas_t".into(),
    };
    for edit in [
        Edit::ConstantKind {
            library: LIBRARY.into(),
            set: set.clone(),
            kind: SetKind::Flags,
        },
        Edit::ConstantBase {
            library: LIBRARY.into(),
            set: set.clone(),
            base: "int64_t".into(),
            source: read.clone(),
        },
        Edit::ConstantFrom {
            library: LIBRARY.into(),
            set: set.clone(),
            from: Some(atlas_api::Family {
                tree: "11".into(),
                header: "sys/sys/time.h".into(),
                prefix: "CLOCK_".into(),
            }),
        },
        Edit::ConstantRemoveValue {
            library: LIBRARY.into(),
            set: set.clone(),
            value: 1,
        },
        Edit::ConstantBind {
            library: LIBRARY.into(),
            set: set.clone(),
            target: ty.clone(),
            source: read.clone(),
        },
        Edit::ConstantUnbind {
            library: LIBRARY.into(),
            set: set.clone(),
            target: ty,
        },
        Edit::ConstantRemove {
            library: LIBRARY.into(),
            set: set.clone(),
        },
        // The set renamed wherever it is spelled (decision-24).
        Edit::ConstantRename {
            library: LIBRARY.into(),
            set: set.clone(),
            to: format!("{set}_renamed"),
        },
    ] {
        plans.push(Plan {
            setup: vec![made.clone()],
            edit,
        });
    }
    // ATL-15: a set made whole, from CLOCK_* and bound to a type, by the reading.
    plans.push(plan(Edit::ConstantMake {
        library: LIBRARY.into(),
        set: format!("{set}_made"),
        kind: SetKind::Enum,
        base: Some("int32_t".into()),
        from: Some(atlas_api::Family {
            tree: "11".into(),
            header: "sys/sys/time.h".into(),
            prefix: "CLOCK_".into(),
        }),
        values: vec![],
        bind: Some(BindTarget::Type {
            ty: "clockid_t".into(),
        }),
        source: Some(read.clone()),
    }));
    // ATL-85: a set of one's own made from its rows, each with its source and a note, bound to
    // nothing.
    plans.push(plan(Edit::ConstantOwn {
        library: LIBRARY.into(),
        set: format!("{set}_own"),
        kind: SetKind::Enum,
        base: "int32_t".into(),
        note: Some("atlas: a note".into()),
        rows: vec![atlas_api::ValueRow {
            value: "1".into(),
            name: "SCE_RANDOM_ATLAS_OWN".into(),
            source: Some(read.clone()),
            note: Some("atlas: a value's note".into()),
        }],
        of: None,
        bind: None,
        source: None,
    }));
    plans
}

/// ATL-2.3: an edit of each part the function view fills in, of each function recorded whole
/// after the first, with the pick its source form offers first and the texts atlas_fake::typed
/// names; one refused on its pick; one backing another part too; each paragraph and section of
/// FreeBSD's page toggled.
fn function_view_plans(r: &Recording) -> Vec<Plan> {
    let mut plans = Vec::new();
    let v = &r.function_views;
    let spike = r.functions.first().map(|(f, _)| f);
    for (of, form) in &v.source_forms {
        let (FormFor::Part { function, part }, Ok(form)) = (of, form) else {
            continue;
        };
        if Some(function) == spike {
            continue;
        }
        let Some(pick) = first_pick(form) else {
            continue;
        };
        // A pick the form offers first that writes no source is not recorded as an edit.
        let Ok(source) = Source::from_pick(&pick) else {
            continue;
        };
        let param = part
            .split_once('.')
            .and_then(|(i, p)| Some((i.parse::<usize>().ok()?, p)));
        match (part.as_str(), param) {
            ("doc", _) => {
                let doc = |source: Source, also: Vec<String>| {
                    plan(Edit::Doc {
                        function: function.clone(),
                        param: None,
                        text: typed::DOC.into(),
                        source,
                        also,
                    })
                };
                plans.push(doc(source.clone(), vec![]));
                let kind = pick.get("kind").cloned().unwrap_or_default();
                if let Some(back) = form.backs.iter().find(|b| b.kinds.contains(&kind)) {
                    plans.push(doc(source.clone(), vec![back.id.clone()]));
                }
                let mut bad = form
                    .kinds
                    .iter()
                    .find(|k| k.kind == "reading")
                    .map(default_pick)
                    .unwrap_or_default();
                bad.insert("at".into(), "zz".into());
                if let Ok(bad) = Source::from_pick(&bad) {
                    plans.push(doc(bad, vec![]));
                }
            }
            ("errors", _) => plans.push(plan(Edit::Error {
                function: function.clone(),
                code: typed::ERROR_CODE.into(),
                text: typed::ERROR_TEXT.into(),
                source,
                also: vec![],
            })),
            ("arity", _) => {
                for n in typed::ARITIES {
                    plans.push(plan(Edit::Arity {
                        function: function.clone(),
                        arity: *n,
                        source: source.clone(),
                        also: vec![],
                    }));
                }
            }
            ("returns", _) => plans.push(plan(Edit::Returns {
                function: function.clone(),
                ty: typed::RETURNS.into(),
                source,
                also: vec![],
            })),
            (_, Some((index, p))) => {
                let (part, text) = match p {
                    "name" => (Part::Name, typed::PARAM_NAME),
                    _ => (Part::Type, typed::PARAM_TYPE),
                };
                plans.push(plan(Edit::Param {
                    function: function.clone(),
                    index,
                    part,
                    text: text.into(),
                    source,
                    also: vec![],
                }));
            }
            _ => {}
        }
    }
    for (function, carry) in &v.carries {
        let Ok(carry) = carry else { continue };
        if Some(function) == spike {
            continue;
        }
        for s in &carry.sections {
            plans.push(plan(Edit::Carry {
                function: function.clone(),
                section: s.section,
                carried: !s.carried,
                chosen: None,
            }));
            // ATL-55.8: carried as ticked on the manual page, one ticked by default left out.
            let ticked: Vec<String> = s
                .paragraphs
                .iter()
                .filter(|p| p.ticked)
                .map(|p| p.id.clone())
                .collect();
            if !s.carried && ticked.len() > 1 {
                plans.push(plan(Edit::Carry {
                    function: function.clone(),
                    section: s.section,
                    carried: true,
                    chosen: Some(ticked[..ticked.len() - 1].to_vec()),
                }));
            }
            for p in &s.paragraphs {
                plans.push(plan(Edit::Paragraph {
                    function: function.clone(),
                    section: s.section,
                    paragraph: p.id.clone(),
                    ticked: !p.ticked,
                }));
            }
        }
    }
    plans
}

/// SEE ALSO and ready (ATL-2.9), of each function whose steps have them: a page proposed added,
/// and removed again over its adding where the function is named; a page listed removed; a page
/// typed added; ready turned the other way.
fn see_also_plans(r: &Recording) -> Vec<Plan> {
    let mut plans = Vec::new();
    let mut seen = Vec::new();
    let named = |f: &FunctionId| {
        r.function_views.fill_ins.iter().any(|(at, fill)| {
            at.function == *f
                && fill.as_ref().is_ok_and(|fill| {
                    fill.fields.iter().any(|x| {
                        x.of == FieldOf::Name && x.value.first().is_some_and(|v| !v.is_empty())
                    })
                })
        })
    };
    for (at, fill) in &r.function_views.fill_ins {
        let Ok(fill) = fill else { continue };
        let f = &at.function;
        // decision-25: the first name Sony's image gives an error code the function returns or
        // lists, taken as its step proposes it.
        if let Some(p) = fill.error_names.first() {
            if !seen.contains(&(f.clone(), "error_name")) {
                seen.push((f.clone(), "error_name"));
                plans.push(plan(p.edit.clone()));
            }
        }
        if let Some(s) = &fill.see_also {
            if seen.contains(&(f.clone(), "see_also")) {
                continue;
            }
            seen.push((f.clone(), "see_also"));
            let see = |page: &str, listed: bool| Edit::SeeAlso {
                function: f.clone(),
                page: page.into(),
                listed,
            };
            if let Some(page) = s.proposed.first() {
                plans.push(plan(see(page, true)));
                if named(f) {
                    plans.push(Plan {
                        setup: vec![see(page, true)],
                        edit: see(page, false),
                    });
                }
            }
            if let Some(page) = s.listed.first() {
                plans.push(plan(see(page, false)));
            }
            if !s.listed.iter().any(|p| p == typed::SEE_ALSO) {
                plans.push(plan(see(typed::SEE_ALSO, true)));
            }
        }
        if let Some(ready) = fill.ready {
            if seen.contains(&(f.clone(), "ready")) {
                continue;
            }
            seen.push((f.clone(), "ready"));
            plans.push(plan(Edit::Ready {
                function: f.clone(),
                ready: !ready,
            }));
            // The person's note, on a named function at any step.
            if named(f) {
                plans.push(plan(Edit::Note {
                    function: f.clone(),
                    text: typed::NOTE.into(),
                }));
            }
        }
    }
    plans
}

/// ATL-2.4: each value of the first function's merged variables named alone (and split out,
/// ATL-45); a structure of its
/// image, and its first local typed as it; its first local with the first source its form in
/// annotations/ offers; the structure over the first global the functions read, and its field.
fn code_view_plans(r: &Recording, first: &atlas_api::CustomizeForm) -> Result<Vec<Plan>, String> {
    let mut plans = Vec::new();
    let c = r.c.first().ok_or("the recording holds no C")?;
    let function = c.function.clone();
    let source = first.source.pick.clone();
    for (k, v) in c.values.iter().enumerate() {
        let Some(storage) = &v.storage else { continue };
        let token = c
            .lines
            .iter()
            .flat_map(|l| &l.tokens)
            .find(|t| t.value == Some(k));
        let Some(t) = token else { continue };
        let pick = match &t.subject {
            Some(Subject::Local { storage: s }) => r
                .forms
                .iter()
                .find(|f| f.local.function == function && f.local.storage == *s)
                .map(|f| f.source.pick.clone())
                .unwrap_or_else(|| source.clone()),
            _ => source.clone(),
        };
        plans.push(plan(Edit::Value {
            function: function.clone(),
            storage: storage.clone(),
            name: typed::value(k),
            source: pick.clone(),
        }));
        // ATL-45: the same value split out, named and typed.
        plans.push(plan(Edit::SplitLocal {
            function: function.clone(),
            parts: vec![atlas_api::SplitPart {
                storage: storage.clone(),
                range: None,
                name: typed::split(k),
                ty: Some(typed::SPLIT_TYPES[0].into()),
            }],
            source: pick,
        }));
    }
    let structure = Edit::ImageStructure {
        function: function.clone(),
        name: typed::IMAGE_STRUCTURE.into(),
        size: typed::IMAGE_STRUCTURE_SIZE,
        source: source.clone(),
    };
    plans.push(plan(structure.clone()));
    plans.push(Plan {
        setup: vec![structure],
        edit: Edit::Local(CustomizeLocal {
            local: first.local.clone(),
            name: typed::local(0),
            ty: format!("struct {}", typed::IMAGE_STRUCTURE),
            array: None,
            source: source.clone(),
        }),
    });
    let local_form = r
        .function_views
        .source_forms
        .iter()
        .find_map(|(of, f)| match (of, f) {
            (
                FormFor::Local {
                    local,
                    part: Part::Name,
                },
                Ok(f),
            ) if *local == first.local => Some(f),
            _ => None,
        });
    if let Some(pick) = local_form.and_then(first_pick) {
        if let Ok(other) = Source::from_pick(&pick) {
            if other != source {
                plans.push(plan(Edit::Local(CustomizeLocal {
                    local: first.local.clone(),
                    name: typed::local(0),
                    ty: first.ty.clone(),
                    array: first.array,
                    source: other,
                })));
            }
        }
    }
    let global = r
        .code_views
        .globals
        .iter()
        // A datum of the image's own: an object exported or imported is named in names/ (ATL-16).
        .find_map(|(at, g)| Some((at, g.as_ref().ok().filter(|g| g.object.is_none())?)));
    if let Some((at, g)) = global {
        if let Some(src) = &g.source {
            let structure = Edit::Global {
                function: at.function.clone(),
                at: g.start,
                size: g.size,
                name: typed::GLOBAL.into(),
                source: src.pick.clone(),
            };
            plans.push(plan(structure.clone()));
            plans.push(Plan {
                setup: vec![structure],
                edit: Edit::GlobalField {
                    function: at.function.clone(),
                    at: g.start,
                    offset: g.offset,
                    size: g.width.unwrap_or(8),
                    part: Part::Name,
                    text: typed::GLOBAL_FIELD.into(),
                    source: src.pick.clone(),
                },
            });
        }
    }
    // ATL-40, ATL-55.2: a datum placed as an instance of a structure the code proposes for it, as
    // `cargo xtask record` places one of tiny's (the spike's are all objects: refused or not, the
    // answer is recorded).
    let instance = r.code_views.globals.iter().find_map(|(at, g)| {
        let g = g.as_ref().ok()?;
        Some((at, g, g.structures.first()?, g.source.as_ref()?))
    });
    if let Some((at, g, structure, src)) = instance {
        plans.push(plan(Edit::GlobalInstance {
            function: at.function.clone(),
            at: g.address,
            structure: structure.name.clone(),
            name: typed::INSTANCE.into(),
            count: 1,
            source: src.pick.clone(),
        }));
    }
    Ok(plans)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A command made over another is asked after it: the plan keeps its setup. The control: a
    /// plan of none has none.
    #[test]
    fn a_command_made_over_an_edit_keeps_it() {
        let made = Edit::ConstantNew {
            library: LIBRARY.into(),
            set: "atlas_set".into(),
            kind: SetKind::Enum,
            base: None,
        };
        let p = Plan {
            setup: vec![made.clone()],
            edit: Edit::ConstantRemove {
                library: LIBRARY.into(),
                set: "atlas_set".into(),
            },
        };
        assert_eq!(p.setup, vec![made]);
        assert!(plan(Edit::Discard).setup.is_empty());
    }
}
