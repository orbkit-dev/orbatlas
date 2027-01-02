// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-66.5 (decision-20, one project, both platforms) over a store and a project of the test's
//! own: PS4 11.00 holds tiny.c built with every export its flags add, PS5 7.00 tiny.c built as a
//! PS5 module without them; the project needs both and measured libSceTiny on PS4. A selection
//! puts the session on a platform and every query answers for it; the queue is narrowed by where
//! a NID is exported; a function's side on the other platform is what its measurement there says,
//! else what the store's images export; a platform joins the project at a firmware, fixed. Every
//! check with its control.

mod support;

use std::path::PathBuf;

use atlas_api::{
    Atlas, Command, Configure, Edit, FunctionId, HereHolds, ListQuery, OnPlatforms, OtherIs,
    ProjectChange, Refusal, Select, Selection,
};
use atlas_app::api::App;
use atlas_app::commands::in_project::{in_project, InProject, SYSTEM_LIB};
use atlas_app::commands::{Cache, Io, Locator};
use atlas_project::{Project, Store, Tool};

struct Scratch(atlas_testkit::temp::TempDir);

struct World {
    s: Scratch,
    store: PathBuf,
    project: PathBuf,
}

impl World {
    /// The store and the project; the project needs `needs`.
    fn new(_name: &str, needs: &[&str]) -> World {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        std::fs::create_dir_all(&dir).expect("mkdir");
        let s = Scratch(dir);
        let build = s.0.join("build");
        let (flags, also) = atlas_app::tiny::flags();
        let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
        let tiny = atlas_testkit::sce::build_exporting(&build.join("tiny"), &flags, &also)
            .expect("tiny.c builds");
        let tiny5 = atlas_testkit::sce::build_ps5(&build.join("tiny5"), &flags).expect("PS5");
        for (dump, image) in [("dump4", &tiny), ("dump5", &tiny5)] {
            let lib = s.0.join(dump).join(SYSTEM_LIB);
            std::fs::create_dir_all(&lib).expect("mkdir");
            std::fs::copy(image, lib.join("libSceTiny.sprx")).expect("copy");
        }
        let store = s.0.join("store");
        Store::init(&store)
            .and_then(|st| {
                let read = &atlas_app::commands::store::read_dump;
                st.add_firmware(&s.0.join("dump4"), "ps4", "11.00", read)?;
                st.add_firmware(&s.0.join("dump5"), "ps5", "7.00", read)
            })
            .expect("a store");
        let project = s.0.join("project");
        std::fs::create_dir_all(&project).expect("mkdir");
        let mut p = Project::create(
            &project,
            Tool {
                commit: "0".repeat(40),
                measuring_digest: atlas_app::commands::project::running().measuring_digest,
            },
        )
        .expect("a project");
        p.file.store.needs = vec!["ps4/firmware/11.00".into()];
        p.save().expect("saved");
        let w = World { s, store, project };
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = in_project(
            &InProject {
                root: w.project.clone(),
                library: Some("libSceTiny".into()),
                ..InProject::default()
            },
            &w.locator(),
            Cache::at(&w.s.0.join("home")),
            &mut Io {
                out: &mut out,
                err: &mut err,
            },
        );
        assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));
        let mut p = Project::open(&w.project).expect("open");
        p.file.store.needs = needs.iter().map(|n| n.to_string()).collect();
        p.save().expect("saved");
        w
    }

    fn locator(&self) -> Locator {
        Locator {
            home: Some(self.s.0.join("home")),
            store_var: Some(self.store.clone().into_os_string()),
        }
    }

    fn open(&self) -> App {
        atlas_app::commands::project::open(
            &self.project,
            None,
            &self.locator(),
            Ok(support::settings()),
        )
        .unwrap_or_else(|e| panic!("{e}"))
        .app
    }

    /// PS4's measurement of libSceTiny laid in as PS5 7.00's, `change` made to it.
    fn measure_ps5(&self, change: impl FnOnce(&mut serde_json::Value)) {
        let mut doc: serde_json::Value =
            crate::support::ime::read_doc(&self.project.join("measured/ps4/libSceTiny"));
        doc["image"]["firmware"] = "7.00".into();
        doc["image"]["platform"] = "ps5".into();
        let image = self
            .store
            .join("ps5/firmware/7.00")
            .join(SYSTEM_LIB)
            .join("libSceTiny.sprx");
        doc["image"]["sha256"] =
            atlas_shared::sha256(&std::fs::read(image).expect("synthetic PS5 image")).into();
        change(&mut doc);
        let dir = self.project.join("measured/ps5");
        std::fs::create_dir_all(&dir).expect("mkdir");
        crate::support::ime::write_doc(&dir.join("libSceTiny"), &doc);
    }
}

const BOTH: &[&str] = &["ps4/firmware/11.00", "ps5/firmware/7.00"];

fn select(a: &mut App, platform: &str) -> Result<atlas_api::Applied, Refusal> {
    let against = a.revision();
    a.select(Select {
        against,
        selection: Selection {
            platform: platform.into(),
        },
    })
}

fn project(a: &App) -> atlas_api::Project {
    a.project(a.revision()).unwrap_or_else(|r| panic!("{r}"))
}

fn listed(a: &App, on: Option<OnPlatforms>) -> Vec<String> {
    let q = ListQuery {
        on,
        ..ListQuery::of("libSceTiny")
    };
    a.function_list(a.revision(), &q)
        .unwrap_or_else(|r| panic!("{r}"))
        .groups
        .into_iter()
        .flat_map(|g| g.rows)
        .map(|r| r.function.function)
        .collect()
}

#[test]
fn a_selection_puts_the_session_on_a_platform_and_every_query_follows() {
    let w = World::new("select", BOTH);
    let mut a = w.open();
    let p = project(&a);
    assert_eq!(
        (p.platform.as_str(), p.firmware.as_deref()),
        ("ps4", Some("11.00"))
    );
    assert_eq!(p.platforms.len(), 2, "{:?}", p.platforms);
    let ps4 = a.functions();
    assert!(!ps4.is_empty());
    let before = a.revision();
    select(&mut a, "ps5").unwrap_or_else(|r| panic!("{r}"));
    assert!(a.revision().0 > before.0, "the revision did not move");
    let p = project(&a);
    assert_eq!(
        (p.platform.as_str(), p.firmware.as_deref()),
        ("ps5", Some("7.00"))
    );
    assert!(
        p.libraries.is_empty(),
        "PS4's libraries on PS5: {:?}",
        p.libraries
    );
    assert_eq!(p.unmeasured, vec!["libSceTiny".to_string()]);
    assert!(a.functions().is_empty());
    // PS5 measured: its functions, its steps, its result, from measured/ps5/ and names/ps5/.
    w.measure_ps5(|_| {});
    let mut a = w.open();
    select(&mut a, "ps5").unwrap_or_else(|r| panic!("{r}"));
    let fs = a.functions();
    assert_eq!(fs.len(), ps4.len(), "measured/ps5/ was not read");
    let f = fs[0].0.clone();
    a.steps(a.revision(), &f).unwrap_or_else(|r| panic!("{r}"));
    a.result(a.revision(), &f).unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(project(&a).libraries.len(), 1);
    // Back on PS4.
    select(&mut a, "ps4").unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(project(&a).platform, "ps4");
    // Controls: a platform the project does not hold is refused at the platform, and nothing
    // moves.
    let w = World::new("select-one", &["ps4/firmware/11.00"]);
    let mut a = w.open();
    let at = a.revision();
    match select(&mut a, "ps5") {
        Err(Refusal::Refused { field, why }) => {
            assert_eq!(field.as_deref(), Some("platform"));
            assert!(why.contains("holds no ps5"), "{why}");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(a.revision(), at);
    assert_eq!(project(&a).platforms.len(), 1);
}

#[test]
fn the_queue_is_narrowed_by_where_each_nid_is_exported() {
    let w = World::new("on", BOTH);
    let a = w.open();
    let every = listed(&a, None);
    let both = listed(&a, Some(OnPlatforms::Both));
    let ps4 = listed(
        &a,
        Some(OnPlatforms::Only {
            platform: "ps4".into(),
        }),
    );
    let ps5 = listed(
        &a,
        Some(OnPlatforms::Only {
            platform: "ps5".into(),
        }),
    );
    assert!(
        !both.is_empty() && !ps4.is_empty(),
        "both {both:?}, PS4 only {ps4:?}"
    );
    assert!(ps5.is_empty(), "a PS4 row on PS5 alone: {ps5:?}");
    assert_eq!(both.len() + ps4.len(), every.len());
    assert!(ps4.iter().all(|n| !both.contains(n)));
    // Control: a project that holds PS4 alone has every row on PS4 alone, and on every platform
    // it holds.
    let w = World::new("on-one", &["ps4/firmware/11.00"]);
    let a = w.open();
    assert_eq!(
        listed(&a, Some(OnPlatforms::Both)).len(),
        listed(&a, None).len()
    );
}

#[test]
fn a_function_s_side_on_the_other_platform_is_its_measurement_else_the_store_s_exports() {
    let w = World::new("sides", BOTH);
    let a = w.open();
    let both = listed(&a, Some(OnPlatforms::Both));
    let ps4 = listed(
        &a,
        Some(OnPlatforms::Only {
            platform: "ps4".into(),
        }),
    );
    let id = |nid: &str| FunctionId::base("libSceTiny", nid);
    let side = |a: &App, nid: &str| {
        let s = a
            .other_sides(a.revision(), &id(nid))
            .unwrap_or_else(|r| panic!("{r}"));
        assert_eq!(s.len(), 1, "{s:?}");
        s.into_iter().next().expect("one side")
    };
    // Nothing of PS5 measured: the store's PS5 image says.
    assert_eq!(side(&a, &both[0]).is, OtherIs::NotMeasured);
    assert_eq!(side(&a, &ps4[0]).is, OtherIs::Absent);
    // Measured on PS5, one fact otherwise: the same, and differs with that fact.
    let changed = both
        .iter()
        .find(|nid| {
            let doc: serde_json::Value =
                crate::support::ime::read_doc(&w.project.join("measured/ps4/libSceTiny"));
            doc["functions"][nid.as_str()]["arity"]["floor"]["value"].is_u64()
        })
        .expect("a function with an arity floor")
        .clone();
    let same = both
        .iter()
        .find(|n| **n != changed)
        .expect("another")
        .clone();
    w.measure_ps5(|doc| {
        let v = &mut doc["functions"][changed.as_str()]["arity"]["floor"]["value"];
        *v = (v.as_u64().unwrap_or(0) + 1).into();
    });
    let a = w.open();
    let s = side(&a, &changed);
    assert_eq!(s.is, OtherIs::Differs, "{s:?}");
    assert_eq!(s.facts.len(), 1, "{:?}", s.facts);
    assert_eq!(s.facts[0].fact, "arity floor");
    assert_eq!(
        (s.platform.as_str(), s.firmware.as_deref()),
        ("ps5", Some("7.00"))
    );
    // Control: the function left as it was is the same.
    assert_eq!(side(&a, &same).is, OtherIs::Same);
}

#[test]
fn a_platform_joins_the_project_at_a_firmware_of_the_store_and_it_is_fixed() {
    let w = World::new("join", &["ps4/firmware/11.00"]);
    let mut a = w.open();
    let change = |platform: &str, firmware: &str| Configure {
        against: atlas_api::Revision(0),
        change: ProjectChange::Firmware {
            platform: platform.into(),
            firmware: firmware.into(),
        },
    };
    let configure = |a: &mut App, p: &str, f: &str| {
        let mut c = change(p, f);
        c.against = a.revision();
        a.configure(c)
    };
    // Controls first: a firmware the store does not hold joins nothing.
    match configure(&mut a, "ps5", "9.00") {
        Err(Refusal::Refused { field, why }) => {
            assert_eq!(field.as_deref(), Some("firmware"));
            assert_eq!(why, "the store holds no ps5 9.00");
        }
        other => panic!("{other:?}"),
    }
    configure(&mut a, "ps5", "7.00").unwrap_or_else(|r| panic!("{r}"));
    let needs = Project::open(&w.project).expect("open").file.store.needs;
    assert!(
        needs.contains(&"ps5/firmware/7.00".to_string()),
        "{needs:?}"
    );
    assert!(project(&a)
        .platforms
        .iter()
        .any(|h| h.platform == "ps5" && h.firmware.as_deref() == Some("7.00")));
    select(&mut a, "ps5").unwrap_or_else(|r| panic!("{r}"));
    // Fixed: another firmware of PS5 is refused (11.7).
    match configure(&mut a, "ps5", "8.00") {
        Err(Refusal::Refused { field, why }) => {
            assert_eq!(field.as_deref(), Some("firmware"));
            assert_eq!(why, atlas_api::firmware_fixed("ps5", "7.00"));
        }
        other => panic!("{other:?}"),
    }
}

/// ATL-66.3: once PS5 is measured by `measure --library --platform ps5` (the store's PS5 image,
/// PS5's loader, measured/ps5/libSceTiny), every NID on both platforms answers its side as
/// measured, Same or Differs, never NotMeasured; a PS4-only NID stays Absent. The control is the
/// same project before the measurement, where the side is NotMeasured.
#[test]
fn measured_on_ps5_a_side_is_same_or_differs() {
    let w = World::new("sides-measured", BOTH);
    let id = |nid: &str| FunctionId::base("libSceTiny", nid);
    let sides = |a: &App, nids: &[String]| -> Vec<OtherIs> {
        nids.iter()
            .map(|n| {
                let s = a
                    .other_sides(a.revision(), &id(n))
                    .unwrap_or_else(|r| panic!("{r}"));
                s.into_iter().next().expect("one side").is
            })
            .collect()
    };
    let a = w.open();
    let both = listed(&a, Some(OnPlatforms::Both));
    let ps4 = listed(
        &a,
        Some(OnPlatforms::Only {
            platform: "ps4".into(),
        }),
    );
    assert!(sides(&a, &both).iter().all(|s| *s == OtherIs::NotMeasured));
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = in_project(
        &InProject {
            root: w.project.clone(),
            library: Some("libSceTiny".into()),
            platform: Some("ps5".into()),
            ..InProject::default()
        },
        &w.locator(),
        Cache::at(&w.s.0.join("home")),
        &mut Io {
            out: &mut out,
            err: &mut err,
        },
    );
    assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));
    assert!(w
        .project
        .join("measured/ps5/libSceTiny/core.json")
        .is_file());
    let a = w.open();
    let measured = sides(&a, &both);
    assert!(
        measured
            .iter()
            .all(|s| matches!(s, OtherIs::Same | OtherIs::Differs)),
        "{measured:?}"
    );
    assert!(measured.contains(&OtherIs::Same), "{measured:?}");
    assert!(sides(&a, &ps4).iter().all(|s| *s == OtherIs::Absent));
}

// --- ATL-66.7: an entry taken from the other platform in one step ----------------------------------

/// sceTinyTakesMode's entry as a person settles it: the return type and `params`, each with its
/// source, and `note` where given.
fn takes_mode(params: &[(&str, &str)], note: Option<&str>) -> String {
    let p = |name: &str, ty: &str| {
        format!(
            "  - {{\"name\": \"{name}\", \"type\": \"{ty}\", \"sources\": [{{\"for\": [\"name\", \
             \"type\"], \"kind\": \"reading\", \"image\": \"libSceTiny.sprx\", \"at\": \"0x0\"}}]}}\n"
        )
    };
    let mut text =
        "- function: \"sceTinyTakesMode\"\n  returns: \"int32_t\"\n  params:\n".to_string();
    for (name, ty) in params {
        text.push_str(&p(name, ty));
    }
    if let Some(n) = note {
        text.push_str(&format!("  note: \"{n}\"\n"));
    }
    text.push_str(
        "  sources:\n  - {\"for\": [\"returns\"], \"kind\": \"reading\", \"image\": \
         \"libSceTiny.sprx\", \"at\": \"0x0\"}\n",
    );
    portable_sources(text)
}

/// A source that a take carries to the other platform: it is of no image and of no run.
const PORTABLE: &str =
    "\"kind\": \"freebsd\", \"commit\": \"0123456789ab\", \"at\": \"synthetic.h:1\"";

/// These legacy take tests check transferred values, source retention and readiness.
/// Their evidence is portable; image evidence is covered by take.rs's tiny controls.
fn portable_sources(text: String) -> String {
    text.replace(
        "\"kind\": \"reading\", \"image\": \"libSceTiny.sprx\", \"at\": \"0x0\"",
        PORTABLE,
    )
}

impl World {
    /// The store's image of libSceTiny on `platform`.
    fn image(&self, platform: &str) -> PathBuf {
        let firmware = if platform == "ps4" { "11.00" } else { "7.00" };
        self.store
            .join(platform)
            .join("firmware")
            .join(firmware)
            .join(SYSTEM_LIB)
            .join("libSceTiny.sprx")
    }

    /// `entries` as `platform`'s names file of libSceTiny.
    fn names(&self, platform: &str, entries: &str) {
        let dir = if platform == "ps4" {
            self.project.join("names")
        } else {
            self.project.join("names").join(platform)
        };
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(
            dir.join("libSceTiny.yaml"),
            format!(
                "schema: \"{}\"\nlibrary: \"libSceTiny\"\n\nfunctions:\n{entries}",
                atlas_choices::names::SCHEMA
            ),
        )
        .expect("written");
    }

    /// The record of one run of each platform, as much of it as says that there is one.
    fn runs(&self) {
        for (platform, run) in [("ps4", "synth-four"), ("ps5", "synth-five")] {
            let dir = atlas_format::runs::dir_of(&self.project.join("hardware"), platform);
            std::fs::create_dir_all(&dir).expect("mkdir");
            let record = serde_json::json!({"schema": "orbatlas-hw-run/1", "run": run,
                                            "platform": platform});
            std::fs::write(dir.join(format!("{run}.json")), record.to_string()).expect("written");
        }
    }

    fn names_text(&self, platform: &str) -> String {
        let file = if platform == "ps4" {
            self.project.join("names/libSceTiny.yaml")
        } else {
            self.project
                .join("names")
                .join(platform)
                .join("libSceTiny.yaml")
        };
        std::fs::read_to_string(file).unwrap_or_default()
    }
}

const MODE: &[(&str, &str)] = &[("mode", "int32_t")];

fn three() -> FunctionId {
    FunctionId::base("libSceTiny", atlas_testkit::nid("sceTinyTakesMode"))
}

fn take(a: &mut App, from: &str) -> Result<atlas_api::Applied, Refusal> {
    let against = a.revision();
    a.command(Command {
        against,
        edit: Edit::Take {
            function: three(),
            from: from.into(),
        },
    })
}

fn save(a: &mut App) {
    let against = a.revision();
    a.command(Command {
        against,
        edit: Edit::Save { confirmed: vec![] },
    })
    .map(|m| assert!(!m.message.contains("not saved"), "{}", m.message))
    .unwrap_or_else(|r| panic!("not saved: {r}"));
}

fn entry_there(a: &App) -> Option<atlas_api::EntryThere> {
    a.other_sides(a.revision(), &three())
        .unwrap_or_else(|r| panic!("{r}"))
        .into_iter()
        .next()
        .and_then(|s| s.entry)
}

/// AC #1: a PS4 entry offered on PS5 and taken in one step, recorded `from: "ps4"` with its
/// sources, saved; and a PS5 entry taken on PS4 the same way, `from: "ps5"`. Controls: nothing
/// is offered where the other platform has no entry, a second take is refused once it is taken,
/// and the session's own platform is refused as a source.
#[test]
fn an_entry_is_taken_from_the_other_platform_in_one_step_both_ways() {
    let w = World::new("take", BOTH);
    w.measure_ps5(|_| {});
    w.names("ps4", &takes_mode(MODE, Some("PS4's own words")));
    let mut a = w.open();
    select(&mut a, "ps5").unwrap_or_else(|r| panic!("{r}"));
    let offered = entry_there(&a).expect("PS4's entry is offered on PS5");
    assert_eq!(offered.here, HereHolds::Nothing);
    assert_eq!(offered.holds.params, 1);
    assert!(offered.holds.returns);
    let applied = take(&mut a, "ps4").unwrap_or_else(|r| panic!("{r}"));
    assert!(
        applied.message.contains("1 parameter"),
        "{}",
        applied.message
    );
    assert_eq!(
        entry_there(&a).map(|e| e.here),
        Some(HereHolds::Taken),
        "the side does not say it is taken"
    );
    // Control: taken once, a second take has nothing to take.
    assert!(
        matches!(take(&mut a, "ps4"), Err(Refusal::Refused { field: Some(f), .. }) if f == "from")
    );
    // Control: the session's own platform is no other platform.
    assert!(take(&mut a, "ps5").is_err());
    // One edit: Undo takes it back whole, Redo makes it again.
    for (edit, here) in [
        (Edit::Undo, HereHolds::Nothing),
        (Edit::Redo, HereHolds::Taken),
    ] {
        let against = a.revision();
        a.command(Command { against, edit })
            .unwrap_or_else(|r| panic!("{r}"));
        assert_eq!(entry_there(&a).map(|e| e.here), Some(here));
    }
    save(&mut a);
    let ps5 = w.names_text("ps5");
    assert!(ps5.contains("from: \"ps4\""), "{ps5}");
    assert!(
        ps5.contains("\"kind\": \"freebsd\""),
        "its sources are not kept: {ps5}"
    );
    assert!(
        !ps5.contains("PS4's own words"),
        "PS4's note was taken: {ps5}"
    );
    // The mirror: an entry settled on PS5 (its own words) taken on PS4, which has none.
    w.names("ps5", &takes_mode(MODE, Some("PS5's own words")));
    w.names("ps4", "");
    let mut a = w.open();
    assert_eq!(entry_there(&a).map(|e| e.here), Some(HereHolds::Nothing));
    take(&mut a, "ps5").unwrap_or_else(|r| panic!("{r}"));
    save(&mut a);
    let ps4 = w.names_text("ps4");
    assert!(ps4.contains("from: \"ps5\""), "{ps4}");
    assert!(ps4.contains("\"mode\""), "{ps4}");
    // Control: with no PS5 entry, nothing is offered on PS4 and a take is refused.
    w.names("ps5", "");
    let mut a = w.open();
    assert!(entry_there(&a).is_none());
    assert!(take(&mut a, "ps5").is_err());
}

/// AC #1: a measurement of the taking platform that disagrees refuses the take, naming the
/// measurement: PS5's sceTinyTakesMode planted with a floor of 2 arguments refuses PS4's one, and
/// nothing is taken. The control: an entry of two parameters is taken over the same floor.
#[test]
fn a_measurement_that_disagrees_refuses_the_take_naming_the_measurement() {
    let w = World::new("take-refused", BOTH);
    let nid = atlas_testkit::nid("sceTinyTakesMode");
    w.measure_ps5(|doc| {
        doc["functions"][&nid]["arity"]["floor"]["value"] = 2.into();
    });
    w.names("ps4", &takes_mode(MODE, None));
    let mut a = w.open();
    select(&mut a, "ps5").unwrap_or_else(|r| panic!("{r}"));
    assert!(entry_there(&a).is_some(), "nothing offered");
    let at = a.revision();
    match take(&mut a, "ps4") {
        Err(Refusal::Refused { why, .. }) => {
            assert!(why.contains("ps5 7.00's measurement refuses it"), "{why}");
            assert!(why.contains("measured integer floor is 2"), "{why}");
        }
        other => panic!("taken over a floor of 2: {other:?}"),
    }
    assert_eq!(a.revision(), at, "a refused take moved the revision");
    assert_eq!(
        entry_there(&a).map(|e| e.here),
        Some(HereHolds::Nothing),
        "something was taken"
    );
    // Control: two parameters fit the floor, and are taken.
    w.names(
        "ps4",
        &takes_mode(&[("mode", "int32_t"), ("also", "int32_t")], None),
    );
    let mut a = w.open();
    select(&mut a, "ps5").unwrap_or_else(|r| panic!("{r}"));
    take(&mut a, "ps4").unwrap_or_else(|r| panic!("{r}"));
}

// --- ATL-70: a take is a copy -------------------------------------------------------------------

/// `takes_mode`'s entry recorded as taken from `from`, in the shape ATL-66.7's take wrote it
/// (today's: `from` after the name, no other key of the take's).
fn taken_from(from: &str, params: &[(&str, &str)], note: Option<&str>) -> String {
    takes_mode(params, note).replacen(
        "- function: \"sceTinyTakesMode\"\n",
        &format!("- function: \"sceTinyTakesMode\"\n  from: \"{from}\"\n"),
        1,
    )
}

fn unsaved(a: &App) -> usize {
    a.unsaved(a.revision())
        .unwrap_or_else(|r| panic!("{r}"))
        .edits()
}

/// AC #1, both ways: an entry taken before (written as today's take writes it, no new key) is
/// Taken while the other platform's entry is what was taken, Changed once that entry changed;
/// taken again it is the other's as it is now, Taken, and the take is one unsaved edit. The
/// controls: unchanged there, the take is refused as having nothing to take; the same entry
/// without `from` is this platform's own.
#[test]
fn an_entry_whose_source_changed_since_it_was_taken_is_taken_again_both_ways() {
    let w = World::new("take-again", BOTH);
    w.measure_ps5(|_| {});
    for (here, there) in [("ps5", "ps4"), ("ps4", "ps5")] {
        let mode = &[("mode", "int32_t")];
        w.names(there, &takes_mode(mode, Some("their words")));
        w.names(here, &taken_from(there, mode, Some("our words")));
        let open = || {
            let mut a = w.open();
            if here != "ps4" {
                select(&mut a, here).unwrap_or_else(|r| panic!("{r}"));
            }
            a
        };
        let mut a = open();
        assert_eq!(entry_there(&a).map(|e| e.here), Some(HereHolds::Taken));
        // Control: unchanged there, there is nothing to take.
        assert!(take(&mut a, there).is_err(), "{here}: taken twice");
        // The other platform's entry changes on disk: this one says so.
        w.names(
            there,
            &takes_mode(&[("how", "int32_t")], Some("their words")),
        );
        let mut a = open();
        let e = entry_there(&a).expect("offered");
        assert_eq!(e.here, HereHolds::Changed, "{here}");
        assert!(!e.ready, "{here}: the entry there is not ready");
        take(&mut a, there).unwrap_or_else(|r| panic!("{here}: {r}"));
        assert_eq!(entry_there(&a).map(|e| e.here), Some(HereHolds::Taken));
        assert_eq!(unsaved(&a), 1, "{here}: a take is one unsaved edit");
        save(&mut a);
        let text = w.names_text(here);
        assert!(
            text.contains("\"how\"") && text.contains("our words"),
            "{text}"
        );
        assert!(text.contains(&format!("from: \"{there}\"")), "{text}");
        // Control: the same entry without from is this platform's own.
        w.names(here, &takes_mode(mode, Some("our words")));
        let a = open();
        assert_eq!(entry_there(&a).map(|e| e.here), Some(HereHolds::Own));
    }
}

/// `entry` with its arity chosen `n`, backed by a portable synthetic console run.
fn with_arity(entry: &str, n: u64) -> String {
    portable_sources(entry.replacen(
        "- function: \"sceTinyTakesMode\"\n",
        &format!(
            "- function: \"sceTinyTakesMode\"\n  arity: {{\"value\": {n}, \"sources\": [{{\"for\": \
             [\"arity\"], \"kind\": \"reading\", \"image\": \"libSceTiny.sprx\", \"at\": \
             \"0x0\"}}]}}\n"
        ),
        1,
    ))
}

fn arity_step(a: &App) -> atlas_api::Step {
    a.steps(a.revision(), &three())
        .unwrap_or_else(|r| panic!("{r}"))
        .steps
        .into_iter()
        .find(|s| s.kind == "arity")
        .expect("the arity step")
}

/// A count chosen with its source settles the argument count where no caller bounds it, as on
/// PS5, whose library no corpus reaches (sceKernelGetDirectMemorySize taken from PS4, 0 chosen
/// from a reading, stayed open on PS5 on the integer ceiling nothing there measures): the entry
/// taken from PS4 with its arity chosen is settled on PS5, and so is the same entry PS5's own.
/// The test's store has no caller, so neither platform measures a ceiling. The control: with no
/// arity chosen the step stays open on that ceiling; without the fix the two others stay open too.
#[test]
fn a_chosen_count_taken_from_ps4_settles_the_count_where_ps5_measures_no_ceiling() {
    let w = World::new("take-arity", BOTH);
    let nid = atlas_testkit::nid("sceTinyTakesMode");
    w.measure_ps5(|doc| {
        // No caller of the test's store reaches it: nothing bounds it from above.
        assert!(
            doc["functions"][&nid]["arity"]["ceiling"].is_null(),
            "a ceiling measured"
        );
    });
    w.names("ps4", &with_arity(&takes_mode(MODE, None), 1));
    for (what, entry) in [
        ("taken", with_arity(&taken_from("ps4", MODE, None), 1)),
        ("own", with_arity(&takes_mode(MODE, None), 1)),
        ("control", taken_from("ps4", MODE, None)),
    ] {
        w.names("ps5", &entry);
        let mut a = w.open();
        select(&mut a, "ps5").unwrap_or_else(|r| panic!("{r}"));
        let s = arity_step(&a);
        let open: Vec<&str> = s.open.iter().map(|o| o.what.as_str()).collect();
        if what == "control" {
            assert_ne!(s.state, atlas_api::StepState::Done, "{what}: {s:?}");
            assert!(open.contains(&"integer ceiling"), "{what}: {open:?}");
        } else {
            assert_eq!(s.state, atlas_api::StepState::Done, "{what}: {s:?}");
            assert!(open.is_empty(), "{what}: {open:?}");
        }
    }
}

/// AC #1: an edit in the session of a part a take wrote makes the entry this platform's own (its
/// `from` dropped, counted as the same edit of an entry never taken), so the other platform's
/// unchanged entry is not said to have changed; Undo puts the take back. The control: an edit of
/// another function keeps it taken.
#[test]
fn an_edit_of_a_taken_part_makes_the_entry_this_platform_s_own() {
    let w = World::new("take-edited", BOTH);
    w.measure_ps5(|_| {});
    let mode = &[("mode", "int32_t")];
    w.names("ps4", &takes_mode(mode, None));
    w.names(
        "ps5",
        &format!(
            "{}- function: \"sceTinyTakesBuffer\"\n  params:\n  - {{\"name\": \"b\"}}\n",
            taken_from("ps4", mode, None)
        ),
    );
    let mut a = w.open();
    select(&mut a, "ps5").unwrap_or_else(|r| panic!("{r}"));
    let edit = |a: &mut App, edit: Edit| {
        let against = a.revision();
        a.command(Command { against, edit })
            .unwrap_or_else(|r| panic!("{r}"));
    };
    let source = support::reading(&a, &three());
    let param = |function: FunctionId, to: &str| Edit::Param {
        function,
        index: 0,
        part: atlas_api::Part::Name,
        text: to.into(),
        source: source.clone(),
        also: vec![],
    };
    let buffer = FunctionId::base("libSceTiny", atlas_testkit::nid("sceTinyTakesBuffer"));
    // Control: an edit of another function keeps this one taken.
    edit(&mut a, param(buffer, "data"));
    assert_eq!(entry_there(&a).map(|e| e.here), Some(HereHolds::Taken));
    let one = unsaved(&a);
    edit(&mut a, param(three(), "how"));
    assert_eq!(entry_there(&a).map(|e| e.here), Some(HereHolds::Own));
    // Counted as the same edit of the other function is, the `from` dropped not at all.
    assert_eq!(unsaved(&a), 2 * one);
    let parts: Vec<String> = a
        .unsaved(a.revision())
        .expect("unsaved")
        .files
        .into_iter()
        .flat_map(|f| f.parts)
        .collect();
    assert!(!parts.iter().any(|p| p.ends_with(" from")), "{parts:?}");
    edit(&mut a, Edit::Undo);
    assert_eq!(entry_there(&a).map(|e| e.here), Some(HereHolds::Taken));
}

// --- ATL-73: a take sent from this side -----------------------------------------------------------

/// `takes_mode`'s entry with a chosen arity of one and, if `ready`, marked ready: an entry that
/// can be ready.
fn settled(ready: bool) -> String {
    let mut text = takes_mode(MODE, Some("this side's words"));
    text.push_str(
        "  arity: {\"value\": 1, \"sources\": [{\"for\": [\"arity\"], \"kind\": \"reading\", \"image\": \
         \"libSceTiny.sprx\", \"at\": \"0x0\"}]}\n",
    );
    if ready {
        text.push_str("  ready: true\n");
    }
    portable_sources(text)
}

fn send_there(a: &App) -> Option<atlas_api::EntrySend> {
    a.other_sides(a.revision(), &three())
        .unwrap_or_else(|r| panic!("{r}"))
        .into_iter()
        .next()
        .and_then(|s| s.send)
}

fn take_there(a: &mut App, to: &str) -> Result<atlas_api::Applied, Refusal> {
    let against = a.revision();
    a.command(Command {
        against,
        edit: Edit::TakeThere {
            function: three(),
            to: to.into(),
        },
    })
}

/// AC #1, both ways: where the other platform measures every fact the same and holds nothing of
/// the function, this side's entry is offered there and taken in one step without switching, ready
/// there as it is here, one unsaved edit of the other platform's file; Undo takes it back and
/// Redo makes it again; Save writes that file, `from` naming this side. The controls: once taken
/// there it is offered no more, and an entry not ready here is not ready there.
#[test]
fn an_entry_is_taken_to_the_other_platform_from_this_side_both_ways() {
    let w = World::new("take-there", BOTH);
    w.measure_ps5(|_| {});
    for (here, there) in [("ps4", "ps5"), ("ps5", "ps4")] {
        w.names(here, &settled(true));
        w.names(there, "");
        let mut a = w.open();
        if here != "ps4" {
            select(&mut a, here).unwrap_or_else(|r| panic!("{r}"));
        }
        let offered = send_there(&a).unwrap_or_else(|| panic!("{here}: not offered"));
        assert!(offered.ready, "{here}: not ready there");
        assert_eq!(offered.there, HereHolds::Nothing);
        let applied = take_there(&mut a, there).unwrap_or_else(|r| panic!("{here}: {r}"));
        assert!(
            applied.message.contains("ready there"),
            "{}",
            applied.message
        );
        assert!(
            send_there(&a).is_none(),
            "{here}: offered again once taken there"
        );
        let u = a.unsaved(a.revision()).expect("unsaved");
        assert_eq!(u.edits(), 1, "{here}: {u:?}");
        assert_eq!(u.files[0].platform.as_deref(), Some(there), "{u:?}");
        for (edit, sent) in [(Edit::Undo, true), (Edit::Redo, false)] {
            let against = a.revision();
            a.command(Command { against, edit })
                .unwrap_or_else(|r| panic!("{r}"));
            assert_eq!(send_there(&a).is_some(), sent, "{here}");
        }
        save(&mut a);
        let text = w.names_text(there);
        assert!(text.contains(&format!("from: \"{here}\"")), "{text}");
        assert!(
            text.contains("ready: true") && text.contains("\"mode\""),
            "{text}"
        );
        assert!(
            !text.contains("this side's words"),
            "its note was taken: {text}"
        );
        assert!(w.names_text(here).contains("this side's words"));
        // Control: not ready here, not ready there.
        w.names(here, &settled(false));
        w.names(there, "");
        let mut a = w.open();
        if here != "ps4" {
            select(&mut a, here).unwrap_or_else(|r| panic!("{r}"));
        }
        assert!(!send_there(&a).expect("offered").ready);
        take_there(&mut a, there).unwrap_or_else(|r| panic!("{r}"));
        save(&mut a);
        assert!(!w.names_text(there).contains("ready: true"));
    }
}

/// [`settled`]'s entry with its argument read in this platform's image, a source no take
/// carries: taken, the argument is left to read there.
fn read_here(ready: bool) -> String {
    settled(ready).replacen(
        PORTABLE,
        "\"kind\": \"reading\", \"image\": \"libSceTiny.sprx\", \"at\": \"0x0\"",
        1,
    )
}

/// atl-107.68: an offer tries the entry on the other platform, reading its C there, only once the
/// entry it starts from is marked ready, both ways: this platform's entry offered there and the
/// other's offered here. Until then it says the reading is not checked, never that nothing is left
/// to read. Counted, not timed. The controls: the same entries marked ready are tried, and say
/// what is left to read or that nothing is; and the entry made ready in the session is.
#[test]
fn an_offer_is_tried_on_the_other_platform_only_once_its_entry_is_ready_both_ways() {
    use atlas_api::TakeReading;
    let w = World::new("take-once-ready", BOTH);
    w.measure_ps5(|_| {});
    for (here, there) in [("ps4", "ps5"), ("ps5", "ps4")] {
        // The session on the platform of the entry (it is offered there), or on the other (its
        // entry is offered here): the offer's reading, and how many trials the answer took.
        let asked = |text: &str, on: &str| -> (TakeReading, usize) {
            w.names(here, text);
            w.names(there, "");
            let mut a = w.open();
            if on != "ps4" {
                select(&mut a, on).unwrap_or_else(|r| panic!("{r}"));
            }
            let before = a.takes_tried();
            let reading = if on == here {
                send_there(&a).expect("offered there").reading
            } else {
                entry_there(&a).expect("offered here").reading
            };
            (reading, a.takes_tried() - before)
        };
        for on in [here, there] {
            for text in [settled(false), read_here(false)] {
                assert_eq!(
                    asked(&text, on),
                    (TakeReading::NotChecked, 0),
                    "{here}'s entry, not ready, asked on {on}"
                );
            }
            // Control: ready, the same entry is tried, and nothing is left to read.
            assert_eq!(
                asked(&settled(true), on),
                (TakeReading::Checked { open: vec![] }, 1),
                "{here}'s entry, ready, asked on {on}"
            );
            // Control: ready with a part read in its own image alone, that part is left to read.
            let (reading, tried) = asked(&read_here(true), on);
            let open = reading.open().expect("checked");
            assert_eq!(tried, 1);
            assert_eq!(
                open.iter().map(|i| i.key.as_str()).collect::<Vec<_>>(),
                [
                    "taken:function:params:0:name",
                    "taken:function:params:0:type",
                    "variable:mode"
                ],
                "{here}'s entry, ready, asked on {on}"
            );
        }
        // Marked ready in the session, the next answer has the check; not ready again, it has not.
        w.names(here, &settled(false));
        w.names(there, "");
        let mut a = w.open();
        if here != "ps4" {
            select(&mut a, here).unwrap_or_else(|r| panic!("{r}"));
        }
        for ready in [true, false] {
            let against = a.revision();
            a.command(Command {
                against,
                edit: Edit::Ready {
                    function: three(),
                    ready,
                },
            })
            .unwrap_or_else(|r| panic!("{r}"));
            let before = a.takes_tried();
            let sent = send_there(&a).expect("offered there");
            assert_eq!(sent.ready, ready);
            assert_eq!(sent.reading.open().is_some(), ready, "{sent:?}");
            assert_eq!(a.takes_tried() - before, usize::from(ready));
        }
    }
}

/// atl-107.68: an entry not ready, whose offer was not checked, is checked whole when it is taken,
/// both ways: once as the take is resolved and once over the state it writes, and what it leaves
/// to read is said. The control: the same take of an entry with portable sources alone leaves
/// nothing.
#[test]
fn a_take_of_an_entry_not_ready_is_checked_whole_both_ways() {
    let w = World::new("take-checked", BOTH);
    w.measure_ps5(|_| {});
    for (here, there) in [("ps4", "ps5"), ("ps5", "ps4")] {
        for on in [here, there] {
            for (text, left) in [(read_here(false), true), (settled(false), false)] {
                w.names(here, &text);
                w.names(there, "");
                let mut a = w.open();
                if on != "ps4" {
                    select(&mut a, on).unwrap_or_else(|r| panic!("{r}"));
                }
                let before = a.takes_tried();
                let applied = if on == here {
                    take_there(&mut a, there)
                } else {
                    take(&mut a, here)
                }
                .unwrap_or_else(|r| panic!("{here}'s entry taken on {on}: {r}"));
                assert_eq!(a.takes_tried() - before, 2, "{here}'s entry, taken on {on}");
                let said = &applied.message;
                assert_eq!(said.contains("Left open: Function"), left, "{said}");
                assert!(!said.contains("has not been checked yet"), "{said}");
            }
        }
    }
}

/// atl-107.68: where the image of the platform taken to is gone, its C cannot be read: the offer of
/// a ready entry and the message of any take say so, both ways, never that nothing is left to read,
/// and what the names alone leave open is still named. The take is accepted, not ready there. The
/// control: the image back, the same offer and takes say nothing of it.
#[test]
fn a_take_whose_c_cannot_be_read_there_says_so_both_ways() {
    use atlas_api::{words, TakeReading};
    let w = World::new("take-unread", BOTH);
    w.measure_ps5(|_| {});
    for (here, there) in [("ps4", "ps5"), ("ps5", "ps4")] {
        let image = w.image(there);
        let aside = image.with_extension("aside");
        let not_read = words::take_unread(&there.to_uppercase());
        for on in [here, there] {
            for gone in [true, false] {
                if gone {
                    std::fs::rename(&image, &aside).expect("the image put aside");
                }
                for (text, ready, left) in [
                    (settled(true), true, false),
                    (read_here(true), true, true),
                    (settled(false), false, false),
                ] {
                    let at = format!("{here}'s entry on {on}, gone {gone}, ready {ready}");
                    w.names(here, &text);
                    w.names(there, "");
                    let mut a = w.open();
                    if on != "ps4" {
                        select(&mut a, on).unwrap_or_else(|r| panic!("{r}"));
                    }
                    let (reading, sent_ready) = if on == here {
                        let sent = send_there(&a).expect("offered there");
                        (sent.reading, sent.ready)
                    } else {
                        (entry_there(&a).expect("offered here").reading, false)
                    };
                    match &reading {
                        TakeReading::NotChecked => assert!(!ready, "{at}"),
                        TakeReading::Unread { open } => {
                            assert!(ready && gone, "{at}");
                            assert_eq!(!open.is_empty(), left, "{at}: {open:?}");
                            assert!(!sent_ready, "{at}: ready there over no C");
                        }
                        TakeReading::Checked { .. } => assert!(ready && !gone, "{at}"),
                    }
                    let applied = if on == here {
                        take_there(&mut a, there)
                    } else {
                        take(&mut a, here)
                    }
                    .unwrap_or_else(|r| panic!("{at}: {r}"));
                    let said = &applied.message;
                    assert_eq!(said.contains(&not_read), gone, "{at}: {said}");
                    assert_eq!(said.contains("Left open: Function"), left, "{at}: {said}");
                    if gone {
                        assert!(!said.contains("ready there"), "{at}: {said}");
                    }
                }
                if gone {
                    std::fs::rename(&aside, &image).expect("the image put back");
                }
            }
        }
    }
}

/// atl-107.68: the other platform's names file does not open. The offer of an entry not ready tries
/// nothing there, so the function's sides still answer, the offer not checked; the take is refused
/// and changes nothing. The controls: ready, the entry is tried there and the sides are refused, as
/// before; and the file whole, the same take is made.
#[test]
fn an_offer_over_a_file_that_does_not_open_is_not_checked_and_its_take_refused() {
    use atlas_api::TakeReading;
    let w = World::new("take-broken-file", BOTH);
    w.measure_ps5(|_| {});
    for (here, there) in [("ps4", "ps5"), ("ps5", "ps4")] {
        let open = |ready: bool, broken: bool| {
            w.names(here, &settled(ready));
            w.names(there, "");
            let mut a = w.open();
            if here != "ps4" {
                select(&mut a, here).unwrap_or_else(|r| panic!("{r}"));
            }
            // Broken once the session is on `here`: the project opens on PS4, over its file.
            if broken {
                w.names(there, "- function: [\n");
            }
            a
        };
        let mut a = open(false, true);
        let sent = send_there(&a).expect("offered there");
        assert_eq!(sent.reading, TakeReading::NotChecked, "{here}");
        let (at, before) = (a.revision(), w.names_text(there));
        let refused = take_there(&mut a, there);
        assert!(refused.is_err(), "{here}: taken: {refused:?}");
        assert_eq!(a.revision(), at, "a refused take moved");
        assert_eq!(w.names_text(there), before);
        // Control: ready, the trial opens that file, and its refusal is the answer.
        let a = open(true, true);
        assert!(a.other_sides(a.revision(), &three()).is_err(), "{here}");
        // Control: the file whole, the take is made.
        let mut a = open(false, false);
        take_there(&mut a, there).unwrap_or_else(|r| panic!("{here}: {r}"));
    }
}

/// AC #1: not offered, and refused, where a fact differs there (PS5's floor planted at two) or the
/// other platform holds an entry of its own. The control is the test above, where both hold.
#[test]
fn an_entry_is_not_taken_there_where_a_fact_differs_or_there_is_one_of_its_own() {
    let w = World::new("take-there-not", BOTH);
    let nid = atlas_testkit::nid("sceTinyTakesMode");
    w.measure_ps5(|doc| {
        doc["functions"][&nid]["arity"]["floor"]["value"] = 2.into();
    });
    w.names("ps4", &settled(true));
    let mut a = w.open();
    assert!(send_there(&a).is_none(), "offered over a differing fact");
    assert!(take_there(&mut a, "ps5").is_err());
    let w = World::new("take-there-own", BOTH);
    w.measure_ps5(|_| {});
    w.names("ps4", &settled(true));
    w.names("ps5", &takes_mode(&[("how", "int32_t")], None));
    let mut a = w.open();
    assert!(send_there(&a).is_none(), "offered over PS5's own entry");
    assert!(take_there(&mut a, "ps5").is_err());
    // Control: the same with nothing there is offered.
    w.names("ps5", "");
    let a = w.open();
    assert!(send_there(&a).is_some());
}

/// sceTinyTakesBuffer's entry, which `settled_seeing` names in its see also.
const BUFFER_ENTRY: &str = "- function: \"sceTinyTakesBuffer\"\n  returns: \"int32_t\"\n  \
    sources:\n  - {\"for\": [\"returns\"], \"kind\": \"freebsd\", \"commit\": \"0123456789ab\", \"at\": \"synthetic.h:1\"}\n";

/// [`settled`]'s entry, ready, whose see also names sceTinyTakesBuffer(3).
fn settled_seeing() -> String {
    format!("{}  see_also: [\"sceTinyTakesBuffer(3)\"]\n", settled(true))
}

/// ATL-73 (decision-20, owner 2026-10-12): a take whose see also names a function the platform
/// taken to does not declare yet is refused when it is made, never at the save, naming the
/// function, and the offer says so before the click; both ways, and the take from the other side
/// too. The control: that function declared there, the same take is taken and its file saved.
#[test]
fn a_take_waits_on_the_functions_its_see_also_names_there() {
    let w = World::new("take-needs", BOTH);
    w.measure_ps5(|_| {});
    // FreeBSD's descriptions as external/ holds them, a row of ours for each pinned tree and
    // no text of FreeBSD's: a see also is held to them.
    let docs = w
        .project
        .join(atlas_external::freebsd_doc::DIR)
        .join(atlas_external::freebsd_doc::FILE);
    std::fs::create_dir_all(docs.parent().expect("a parent")).expect("mkdir");
    let mut rows = format!("{}\n", atlas_external::freebsd_doc::COLUMNS);
    for t in atlas_testkit::pins::trees::<atlas_external::Tree>() {
        rows.push_str(&format!(
            "sceTinyTakesPath\t2\ta synthetic function\tlib/libc/sys/sceTinyTakesPath.2\t{}\n",
            t.commit
        ));
    }
    std::fs::write(&docs, rows).expect("written");
    for (here, there) in [("ps4", "ps5"), ("ps5", "ps4")] {
        let open = || {
            let mut a = w.open();
            if here != "ps4" {
                select(&mut a, here).unwrap_or_else(|r| panic!("{r}"));
            }
            a
        };
        w.names(here, &format!("{}{BUFFER_ENTRY}", settled_seeing()));
        w.names(there, "");
        let mut a = open();
        let offered = send_there(&a).unwrap_or_else(|| panic!("{here}: not offered"));
        assert_eq!(offered.needs.len(), 1, "{here}: {offered:?}");
        assert_eq!(offered.needs[0].name, "sceTinyTakesBuffer");
        assert!(offered.needs[0].function.is_some(), "it cannot be opened");
        let at = a.revision();
        match take_there(&mut a, there) {
            Err(Refusal::Refused { why, .. }) => assert!(
                why.contains("its see also names sceTinyTakesBuffer(3)")
                    && why.contains(&format!(
                        "which {} does not declare yet",
                        there.to_uppercase()
                    ))
                    && why.contains("Take sceTinyTakesBuffer there first"),
                "{why}"
            ),
            other => panic!("{here}: taken over what {there} does not declare: {other:?}"),
        }
        assert_eq!(a.revision(), at, "a refused take moved");
        // The take from the other side, on that platform, waits the same way.
        let mut b = w.open();
        if there != "ps4" {
            select(&mut b, there).unwrap_or_else(|r| panic!("{r}"));
        }
        let e = entry_there(&b).expect("offered from the other side");
        assert_eq!(e.needs.len(), 1, "{e:?}");
        match take(&mut b, here) {
            Err(Refusal::Refused { why, .. }) => {
                assert!(why.contains("Take sceTinyTakesBuffer here first"), "{why}")
            }
            other => panic!("taken over what {there} does not declare: {other:?}"),
        }
        // Control: declared there, the take is taken and its file saved.
        w.names(here, &format!("{}{BUFFER_ENTRY}", settled_seeing()));
        w.names(there, BUFFER_ENTRY);
        let mut a = open();
        assert!(send_there(&a).expect("offered").needs.is_empty());
        take_there(&mut a, there).unwrap_or_else(|r| panic!("{here}: {r}"));
        save(&mut a);
        assert!(w.names_text(there).contains("sceTinyTakesBuffer(3)"));
    }
}

/// atl-107.120: a run backs an entry of the platform it was made on, and `check` refuses it for one
/// of the other, both ways, whichever kind of source cites it. The run is invented. The controls:
/// the same entry on the run's own platform, and a run that no record is of, which is not judged by
/// its platform.
#[test]
fn a_run_backs_no_entry_of_the_other_platform() {
    let w = World::new("run-platform", BOTH);
    w.measure_ps5(|_| {});
    w.runs();
    let said_of = |platform: &str, source: &str, named: &dyn Fn(PathBuf) -> PathBuf| {
        let entry = takes_mode(MODE, None).replace(PORTABLE, source);
        assert!(entry.contains(source), "{entry}");
        w.names(platform, &entry);
        let names = match platform {
            "ps4" => w.project.join("names/libSceTiny.yaml"),
            other => w.project.join("names").join(other).join("libSceTiny.yaml"),
        };
        let measured = w.project.join("measured").join(platform).join("libSceTiny");
        let check = atlas_app::commands::check::Check {
            positional: [named(names), measured]
                .map(|p| p.display().to_string())
                .to_vec(),
            no_store: true,
            ..Default::default()
        };
        let (mut out, mut err) = (Vec::new(), Vec::new());
        atlas_app::commands::check::check(
            &check,
            &support::settings(),
            &mut Io {
                out: &mut out,
                err: &mut err,
            },
        );
        out.extend(err);
        String::from_utf8_lossy(&out).into_owned()
    };
    let said = |platform: &str, source: &str| said_of(platform, source, &|p| p);
    for (here, own, other, dir) in [
        ("ps4", "synth-four", "synth-five", "hardware/ps5/"),
        ("ps5", "synth-five", "synth-four", "hardware/"),
    ] {
        for kind in [
            "\"kind\": \"console-run\"",
            "\"kind\": \"model-run\", \"model\": \"synthetic/model\", \"tag\": \"one\"",
        ] {
            let cited = |run: &str| said(here, &format!("{kind}, \"run\": \"{run}\""));
            let refused = cited(other);
            assert!(refused.contains("run-of-another-platform"), "{refused}");
            let why = format!("the run {other} is of ");
            assert!(refused.contains(&why), "{refused}");
            assert!(
                refused.contains(&format!("in {dir}, and the entry")),
                "{refused}"
            );
            for run in [own, "synth-none"] {
                let fine = cited(run);
                assert!(!fine.contains("run-of-another-platform"), "{run}: {fine}");
            }
            // The same where `check` is started inside names/, with the file as it is named there.
            let before = std::env::current_dir().expect("a directory");
            let within = w.project.join("names");
            std::env::set_current_dir(&within).expect("entered");
            let at = |run: &str| {
                let of = |p: PathBuf| p.strip_prefix(&within).expect("in names/").to_path_buf();
                said_of(here, &format!("{kind}, \"run\": \"{run}\""), &of)
            };
            let (refused, fine) = (at(other), at(own));
            std::env::set_current_dir(before).expect("left");
            assert!(refused.contains("run-of-another-platform"), "{refused}");
            assert!(!fine.contains("run-of-another-platform"), "{fine}");
        }
    }
}

/// atl-107.120: the session takes a run of its own platform for a source and refuses the other's,
/// both ways, naming the directory it looked in. The controls are each other's.
#[test]
fn a_session_offers_the_runs_of_its_platform() {
    let w = World::new("run-session", BOTH);
    w.measure_ps5(|_| {});
    w.runs();
    for (here, own, other, dir) in [
        ("ps4", "synth-four", "synth-five", "hardware/:"),
        ("ps5", "synth-five", "synth-four", "hardware/ps5/:"),
    ] {
        w.names(here, "- function: \"sceTinyTakesMode\"\n");
        let mut a = w.open();
        if here != "ps4" {
            select(&mut a, here).unwrap_or_else(|r| panic!("{r}"));
        }
        let mut cite = |run: &str| {
            let against = a.revision();
            let edit = Edit::Returns {
                function: tiny(&atlas_shared::nid("sceTinyTakesMode")),
                ty: "int32_t".into(),
                source: atlas_api::Source::ConsoleRun { run: run.into() },
                also: Vec::new(),
            };
            a.command(Command { against, edit })
        };
        match cite(other) {
            Err(Refusal::Refused { why, .. }) => {
                assert!(why.contains(&format!("no run {other} in {dir}")), "{why}")
            }
            refused => panic!("{here}: the other platform's run: {refused:?}"),
        }
        cite(own).unwrap_or_else(|r| panic!("{here}: {r}"));
    }
}

/// atl-107.120: `ingest-klog` writes a PS5's files beside PS4's, holds them with `--check`, names one
/// that no run gives, and refuses a PS5's run where PS4's directory alone is named. The run is
/// atlas-testkit's synthetic one, said to be of a PS5.
#[test]
fn ingest_klog_writes_and_holds_the_files_of_a_ps5() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let at = atlas_testkit::synthetic("hardware/runs/2026-01-11-synth-b");
    let read = |ext: &str| std::fs::read_to_string(at.with_extension(ext)).expect("written");
    let mut record: serde_json::Value = serde_json::from_str(&read("json")).expect("JSON");
    let run = "2026-02-03-synth-ps5";
    for (key, value) in [("run", run), ("platform", "ps5"), ("firmware", "13.60")] {
        record[key] = value.into();
    }
    record["log"] = format!("{run}.klog").into();
    let log = read("klog")
        .replace("11.008.001 (0x11008001)", "13.590.001 (0x13590001)")
        .replace("<118>", "");
    let write = |path: PathBuf, text: String| {
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("mkdir");
        std::fs::write(path, text).expect("written");
    };
    write(dir.join(format!("hardware/ps5/{run}.klog")), log);
    write(
        dir.join(format!("hardware/ps5/{run}.json")),
        record.to_string(),
    );
    for t in record["targets"].as_object().expect("targets").values() {
        let library = t["library"].as_str().expect("a library");
        let id = atlas_shared::nid(t["function"].as_str().expect("a function"));
        let core = serde_json::json!({
            "image": {"platform": "ps5", "firmware": "13.60", "source_path": t["module"]},
            "functions": {id: {}}});
        write(
            dir.join(format!("measured/ps5/{library}/core.json")),
            core.to_string(),
        );
    }
    let ingest = |out: &str, check: bool| {
        let k = atlas_app::commands::klog::IngestKlog {
            hardware: Some(dir.join("hardware")),
            out: Some(dir.join(out)),
            external: Some(atlas_testkit::synthetic("hardware/ps4libdoc")),
            check,
            ..Default::default()
        };
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut io = Io {
            out: &mut out,
            err: &mut err,
        };
        let code = atlas_app::commands::klog::ingest_klog(&k, &mut io);
        (code, String::from_utf8_lossy(&err).into_owned())
    };
    let usual = "measured/ps4/hardware";
    let file = dir.join("measured/ps5/hardware/libkernel.json");
    let (code, err) = ingest(usual, true);
    assert_eq!(code, 1);
    assert!(err.contains("not what the klogs give now"), "{err}");
    assert!(!file.exists(), "--check wrote");
    assert_eq!(ingest(usual, false), (0, String::new()));
    assert!(file.is_file());
    assert!(!dir.join(usual).join("libkernel.json").exists());
    assert_eq!(ingest(usual, true), (0, String::new()));
    // One beside the run's own file, and one in a directory that no run reaches.
    for root in ["hardware", "firmware/12.00/hardware"] {
        let stale = dir.join(format!("measured/ps5/{root}/libSceStale.json"));
        write(stale.clone(), "{}".into());
        let (code, err) = ingest(usual, true);
        assert_eq!(code, 1, "{root}");
        assert!(
            err.contains("libSceStale.json: no run gives this file"),
            "{err}"
        );
        std::fs::remove_file(stale).expect("removed");
    }
    // The run's record is the one PS4's directory alone has no place for.
    let (code, err) = ingest("elsewhere", false);
    assert_eq!(code, 1, "{err}");
    assert!(!dir.join("elsewhere").exists());
}

/// atl-107.120: a take leaves a source by a console's run behind, both ways. The control is a source
/// of no platform, which goes with it.
#[test]
fn a_take_leaves_a_console_run_behind() {
    let w = World::new("run-take", BOTH);
    w.measure_ps5(|_| {});
    let run = "{\"for\": [\"returns\"], \"kind\": \"console-run\", \"run\": \"synthetic-take\"}";
    for (from, to) in [("ps4", "ps5"), ("ps5", "ps4")] {
        w.names(from, &format!("{}  - {run}\n", takes_mode(MODE, None)));
        w.names(to, "");
        let mut a = w.open();
        if to != "ps4" {
            select(&mut a, to).unwrap_or_else(|r| panic!("{r}"));
        }
        take(&mut a, from).unwrap_or_else(|r| panic!("{r}"));
        save(&mut a);
        let text = w.names_text(to);
        assert!(text.contains(&format!("from: \"{from}\"")), "{text}");
        assert!(text.contains("\"kind\": \"freebsd\""), "{text}");
        assert!(!text.contains("console-run"), "{text}");
        assert!(w.names_text(from).contains(run));
    }
}

// --- ATL-66.8: a library on PS4 beside PS5 -----------------------------------------------------

fn tiny(nid: &str) -> FunctionId {
    FunctionId::base("libSceTiny", nid)
}

fn compared(a: &App, other: &str) -> atlas_api::PlatformComparison {
    a.platform_comparison(a.revision(), "libSceTiny", other)
        .unwrap_or_else(|r| panic!("{r}"))
}

fn row<'c>(c: &'c atlas_api::PlatformComparison, nid: &str) -> &'c atlas_api::PlatformFunction {
    c.functions
        .iter()
        .find(|f| f.function.function == nid)
        .unwrap_or_else(|| panic!("{nid} is not compared"))
}

use atlas_app::tiny::ONLY_ON_PS5;

/// PS5's measurement planted from PS4's: one function taken out (on PS4 only), one put in (on
/// PS5 only), sceTinyTakesMode's floor 2, and the first layout's extent 8 bytes more; the
/// function that layout is reached through and where, returned.
fn plant(doc: &mut serde_json::Value) -> (String, String) {
    let gone = atlas_testkit::nid("sceTinyPassesSecond");
    let record = doc["functions"][&gone].clone();
    doc["functions"]
        .as_object_mut()
        .expect("functions")
        .remove(&gone);
    doc["functions"][atlas_testkit::nid(ONLY_ON_PS5)] = record;
    doc["functions"][atlas_testkit::nid("sceTinyTakesMode")]["arity"]["floor"]["value"] = 2.into();
    let (key, layout) = doc["structures"]
        .as_object_mut()
        .and_then(|s| s.iter_mut().find(|(_, l)| l["access_extent"].is_object()))
        .expect("a layout with an access extent");
    let bytes = layout["access_extent"]["bytes"].as_u64().expect("bytes");
    layout["access_extent"]["bytes"] = (bytes + 8).into();
    let mut parts = key.splitn(3, ':').skip(1);
    let nid = parts.next().expect("nid").to_string();
    (nid, parts.next().expect("where").to_string())
}

/// AC #1, #2: the library on PS4 beside PS5, every function of either: on both the same, on both
/// otherwise with each fact that differs named (the floor, a layout's extent), on PS4 only, on
/// PS5 only; each row its facts on both. Controls: an unchanged PS5 measurement compares every
/// function the same, and the step card's side (`other_sides`) names the same facts, by one rule.
#[test]
fn a_library_is_compared_on_both_platforms_fact_by_fact() {
    let w = World::new("compare", BOTH);
    // Control: a PS5 measurement laid in unchanged differs in nothing.
    w.measure_ps5(|_| {});
    let a = w.open();
    let c = compared(&a, "ps5");
    assert_eq!((c.platform.as_str(), c.other.as_str()), ("ps4", "ps5"));
    assert_eq!(c.other_firmware.as_deref(), Some("7.00"));
    assert!(!c.functions.is_empty());
    assert!(
        c.functions
            .iter()
            .all(|f| f.compared == atlas_api::Compared::Same && f.facts.iter().all(|x| !x.differs)),
        "{:?}",
        c.functions.iter().map(|f| f.compared).collect::<Vec<_>>()
    );
    let mut planted = None;
    w.measure_ps5(|d| planted = Some(plant(d)));
    let (layout_nid, at) = planted.expect("planted");
    let a = w.open();
    let c = compared(&a, "ps5");
    let mode = row(&c, &atlas_testkit::nid("sceTinyTakesMode"));
    assert_eq!(mode.compared, atlas_api::Compared::Differs);
    let floor = mode
        .facts
        .iter()
        .find(|f| f.fact == "arity floor")
        .expect("the floor on both");
    assert!(floor.differs, "{floor:?}");
    assert_eq!(floor.there.as_deref(), Some("2"));
    // Each row its facts on each platform: the facts that agree are there too, not differing.
    assert!(mode
        .facts
        .iter()
        .any(|f| !f.differs && f.here.is_some() && f.there.is_some()));
    let layout = row(&c, &layout_nid);
    let extent = format!("{at} access_extent");
    assert!(
        layout.facts.iter().any(|f| f.fact == extent && f.differs),
        "{:?}",
        layout.facts
    );
    assert_eq!(layout.compared, atlas_api::Compared::Differs);
    let gone = row(&c, &atlas_testkit::nid("sceTinyPassesSecond"));
    assert_eq!(gone.compared, atlas_api::Compared::Absent);
    assert!(gone.facts.iter().all(|f| f.there.is_none() && !f.differs));
    let only = row(&c, &atlas_testkit::nid(ONLY_ON_PS5));
    assert_eq!(only.compared, atlas_api::Compared::Only);
    assert!(only
        .facts
        .iter()
        .all(|f| f.here.is_none() && f.there.is_some()));
    // This platform's functions first, the other's alone after.
    assert_eq!(
        c.functions.last().map(|f| f.compared),
        Some(atlas_api::Compared::Only)
    );
    // Control: everything else is the same.
    assert!(c
        .functions
        .iter()
        .filter(|f| ![mode.function.function.as_str(), layout_nid.as_str()]
            .contains(&f.function.function.as_str()))
        .all(|f| matches!(
            f.compared,
            atlas_api::Compared::Same | atlas_api::Compared::Absent | atlas_api::Compared::Only
        )));
    // One rule: the step card's side names the same facts that differ.
    for f in [mode, layout] {
        let side = a
            .other_sides(a.revision(), &f.function)
            .unwrap_or_else(|r| panic!("{r}"))
            .into_iter()
            .next()
            .expect("the PS5 side");
        let named: Vec<&str> = side.facts.iter().map(|d| d.fact.as_str()).collect();
        let differing: Vec<&str> = f
            .facts
            .iter()
            .filter(|d| d.differs)
            .map(|d| d.fact.as_str())
            .collect();
        assert_eq!(named, differing);
        assert_eq!(side.is, OtherIs::Differs);
    }
}

/// The comparison refused where it cannot be made, at its field: the session's own platform, a
/// platform the project does not hold, the library not measured on the other. Control: measured
/// there, it is answered.
#[test]
fn a_comparison_is_refused_with_no_other_platform_to_compare() {
    let w = World::new("compare-refused", BOTH);
    let a = w.open();
    let refused = |other: &str| match a.platform_comparison(a.revision(), "libSceTiny", other) {
        Err(Refusal::Refused { field, why }) => {
            assert_eq!(field.as_deref(), Some("other"));
            why
        }
        other => panic!("not refused: {other:?}"),
    };
    assert!(refused("ps4").contains("the session is on ps4"));
    assert!(refused("ps3").contains("holds no ps3"));
    assert!(refused("ps5").contains("not measured on ps5"));
    assert!(matches!(
        a.platform_code(
            a.revision(),
            &tiny(&atlas_testkit::nid("sceTinyTakesMode")),
            "ps5"
        ),
        Err(Refusal::Refused { .. })
    ));
    w.measure_ps5(|_| {});
    let a = w.open();
    assert!(a
        .platform_comparison(a.revision(), "libSceTiny", "ps5")
        .is_ok());
}

/// AC #2: a function on both platforms, measured from each platform's own image, shows its C
/// side by side, aligned: lines both have side by side, each side's own marked. Control: one PS4
/// exports alone has no C on PS5 to compare.
#[test]
fn a_function_on_both_shows_its_c_side_by_side_aligned() {
    let w = World::new("compare-code", BOTH);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = in_project(
        &InProject {
            root: w.project.clone(),
            library: Some("libSceTiny".into()),
            platform: Some("ps5".into()),
            ..InProject::default()
        },
        &w.locator(),
        Cache::at(&w.s.0.join("home")),
        &mut Io {
            out: &mut out,
            err: &mut err,
        },
    );
    assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));
    let a = w.open();
    let c = compared(&a, "ps5");
    let on_both = c
        .functions
        .iter()
        .find(|f| f.function.function == atlas_testkit::nid("sceTinyTakesMode"))
        .expect("on both");
    assert!(matches!(
        on_both.compared,
        atlas_api::Compared::Same | atlas_api::Compared::Differs
    ));
    let cc = a
        .platform_code(a.revision(), &on_both.function, "ps5")
        .unwrap_or_else(|r| panic!("{r}"));
    let mut alternate = on_both.function.clone();
    alternate.image = Some("alternate-synthetic.sprx".into());
    let fake = atlas_fake::Fake::new(atlas_fake::Recording {
        platform_codes: vec![((on_both.function.clone(), "ps5".into()), Ok(cc.clone()))],
        ..Default::default()
    });
    for api in [&a as &dyn Atlas, &fake] {
        assert!(api
            .platform_code(api.revision(), &on_both.function, "ps5")
            .is_ok());
        let why = api
            .platform_code(api.revision(), &alternate, "ps5")
            .unwrap_err();
        assert!(why
            .to_string()
            .contains("alternate image not yet supported"));
    }
    assert_eq!((cc.firmware.as_str(), cc.other.as_str()), ("ps4", "ps5"));
    let paired = cc
        .lines
        .iter()
        .filter(|l| l.here.is_some() && l.there.is_some())
        .count();
    assert!(paired > 0, "{:?}", cc.lines);
    assert!(cc
        .lines
        .iter()
        .all(|l| l.differs == (l.here.is_none() || l.there.is_none())));
    assert!(
        cc.lines.iter().any(|l| l
            .here
            .as_deref()
            .is_some_and(|t| t.contains(&on_both.function.function))),
        "{:#?}",
        cc.lines
    );
    // Control: a function PS4 exports alone.
    let alone = c
        .functions
        .iter()
        .find(|f| f.compared == atlas_api::Compared::Absent)
        .expect("one PS4 exports alone");
    match a.platform_code(a.revision(), &alone.function, "ps5") {
        Err(Refusal::Refused { why, .. }) => assert!(why.contains("not exported at ps5"), "{why}"),
        other => panic!("compared: {other:?}"),
    }
}

/// ATL-74: a set's list follows the platform the session is on: on PS5 the members PS5's
/// measured/ holds, read from it, a member PS5 does not measure left out, and (ATL-77) counted
/// among those not measured, by its name; the project's count of the set is the list's on each
/// platform. The control: on PS4 the same set lists both, and none is not measured.
#[test]
fn a_sets_list_is_of_the_platform_the_session_is_on() {
    let w = World::new("set", BOTH);
    for d in [
        "external/ps4libdoc/system",
        "external/ps4libdoc/system_ex",
        "sets",
    ] {
        std::fs::create_dir_all(w.project.join(d)).expect("mkdir");
    }
    // ps4libdoc as a project with none of it holds it: no table, no known name.
    std::fs::write(
        w.project.join("external/ps4libdoc/known-names.json"),
        r#"{"names": {}}"#,
    )
    .expect("written");
    std::fs::write(
        w.project.join("sets/two.list"),
        format!(
            "schema {}\nlibSceTiny:sceTinyTakesPath  the test\nlibSceTiny:sceTinyPassesSecond  \
             the test\n",
            atlas_choices::sets::SCHEMA
        ),
    )
    .expect("written");
    let passes = atlas_testkit::nid("sceTinyPassesSecond");
    w.measure_ps5(|doc| {
        doc["functions"]
            .as_object_mut()
            .expect("functions")
            .remove(&passes);
    });
    let listed = |a: &App| {
        let q = ListQuery {
            set: Some("two".into()),
            ..ListQuery::default()
        };
        let l = a
            .function_list(a.revision(), &q)
            .unwrap_or_else(|r| panic!("{r}"));
        let libraries: Vec<String> = l.libraries.into_iter().map(|(n, _)| n).collect();
        let mut rows: Vec<String> = l
            .groups
            .into_iter()
            .flat_map(|g| g.rows)
            .map(|r| r.function.function)
            .collect();
        rows.sort();
        // The project's count of the set: its list's.
        let p = loop {
            let p = a.progress(a.revision()).unwrap_or_else(|r| panic!("{r}"));
            if p.computing.is_empty() {
                break p;
            }
            a.settle_progress();
        };
        let count = p.sets.iter().find(|s| s.set == "two").expect("counted");
        assert_eq!(count.tally, l.tally, "{count:?}");
        assert_eq!(count.libraries as usize, libraries.len());
        (libraries, rows, l.unmeasured)
    };
    let mut a = w.open();
    let takes = atlas_testkit::nid("sceTinyTakesPath");
    let mut both = vec![takes.clone(), passes.clone()];
    both.sort();
    let lib = || vec!["libSceTiny".to_string()];
    assert_eq!(listed(&a), (lib(), both.clone(), vec![]));
    select(&mut a, "ps5").unwrap_or_else(|r| panic!("{r}"));
    let unmeasured = vec!["sceTinyPassesSecond".to_string()];
    assert_eq!(listed(&a), (lib(), vec![takes], unmeasured));
    // Control: back on PS4, both again, none not measured.
    select(&mut a, "ps4").unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(listed(&a), (lib(), both, vec![]));
}
