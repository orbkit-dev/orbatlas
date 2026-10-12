// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-119, decision-29 §7: the version bar, what may be chosen at each step, the scope tags, `≠`
//! in the groups, and a names entry scoped to the selection, over a synthetic second firmware only:
//! two builds of tiny.c (-DTINY_VERSIONS) in which sceTinyGrows takes 3 arguments (the older, 9.00)
//! or 4 (the newer, 11.00), and tiny's sceTinySdkGate, whose two SDK arms differ. ⚠ No real
//! second-firmware data exists (ps4-abi ABI-122).
//!
//! Every behaviour is paired with its control.

mod support;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use atlas_app::findings::Finding;
use atlas_app::workbench::Workbench;
use atlas_app::{NamesPath, Session};
use atlas_generate::progress::{self, Group};
use atlas_generate::versions::Selection;
use atlas_shared::nid;
use serde_json::Value;

const LIBRARY: &str = "libSceTiny";
const GROWS: &str = "sceTinyGrows";
const LATER: &str = "sceTinyAddedLater";
const GATE: &str = "sceTinySdkGate";

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "ps4-abi-session-versions-{name}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        Scratch(dir)
    }
    fn join(&self, p: &str) -> PathBuf {
        self.0.join(p)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// The older build and the newer, each ingested once at firmware "0.00" and re-stamped per root
/// below; and tiny_caller's module, a second library.
struct Built {
    older: Value,
    newer: Value,
    caller: Value,
}

fn ingest(module: &Path, library: &str) -> Value {
    let options = atlas_measure::ingest::Options {
        library: library.into(),
        firmware: Some("0.00".into()),
        source_path: Some("tests/synthetic/tiny.c".into()),
        ..Default::default()
    };
    atlas_measure::ingest::ingest(module, &options).expect("the ingest runs")
}

fn built() -> &'static Built {
    static BUILT: OnceLock<Built> = OnceLock::new();
    BUILT.get_or_init(|| {
        let scratch = Scratch::new("build");
        let older = support::sce_module::build_exporting(
            &scratch.join("older"),
            &["-DTINY_VERSIONS"],
            &[GROWS],
        )
        .expect("the older tiny.c");
        let newer = support::sce_module::build_exporting(
            &scratch.join("newer"),
            &["-DTINY_VERSIONS", "-DTINY_VERSIONS_NEWER"],
            &[GROWS, LATER],
        )
        .expect("the newer tiny.c");
        let caller = support::sce_module::build_caller(&scratch.join("caller")).expect("builds");
        Built {
            older: ingest(&older, LIBRARY),
            newer: ingest(&newer, LIBRARY),
            caller: ingest(&caller, "libSceTinyCaller"),
        }
    })
}

/// `doc` as measured at `fw`, written to `<dir>/<its library>.json`. Only the firmware the ingest
/// was told is changed: every measured fact is the ingest's.
fn place(doc: &Value, fw: &str, dir: &Path) {
    let mut doc = doc.clone();
    doc["image"]["firmware"] = Value::String(fw.into());
    std::fs::create_dir_all(dir).expect("mkdir");
    let library = doc["library"].as_str().expect("a library").to_string();
    std::fs::write(
        dir.join(format!("{library}.json")),
        atlas_measure::ingest::render(&doc),
    )
    .expect("write");
}

/// A platform: the newer build at the reference 11.00, `older` at 9.00 where given, tiny_caller
/// beside it, and PS5 at 1.00 where `ps5`.
struct Platform {
    scratch: Scratch,
}

impl Platform {
    fn new(older: Option<&Value>, ps5: bool) -> Platform {
        let b = built();
        let scratch = Scratch::new("platform");
        place(&b.newer, "11.00", &scratch.join("measured"));
        place(&b.caller, "11.00", &scratch.join("measured"));
        if let Some(doc) = older {
            place(doc, "9.00", &scratch.join("measured/firmware/9.00"));
        }
        if ps5 {
            // A PS5 image: its root holds PS5's measurements alone (decision-20).
            let mut five = b.newer.clone();
            five["image"]["platform"] = "ps5".into();
            place(&five, "1.00", &scratch.join("measured/ps5"));
            std::fs::create_dir_all(scratch.join("names/ps5")).expect("mkdir");
        }
        std::fs::create_dir_all(scratch.join("names")).expect("mkdir");
        Platform { scratch }
    }

    fn session(&self) -> Session {
        let path =
            NamesPath::new(self.scratch.join(&format!("names/{LIBRARY}.yaml"))).expect("a path");
        Session::open(
            path,
            &self.scratch.join(&format!("measured/{LIBRARY}.json")),
        )
        .expect("opens")
        .with_tools(support::tools().clone())
    }

    fn wb(&self) -> Workbench {
        Workbench::new(self.session())
    }
}

/// The finding whose text holds `what`.
fn finding(findings: &[Finding], what: &str) -> Finding {
    findings
        .iter()
        .find(|f| f.text.contains(what))
        .cloned()
        .unwrap_or_else(|| panic!("no finding holds {what:?}: {findings:#?}"))
}

/// The finding labelled `label`.
fn labelled(findings: &[Finding], label: &str) -> Finding {
    findings
        .iter()
        .find(|f| f.label == label)
        .cloned()
        .unwrap_or_else(|| panic!("no finding labelled {label:?}"))
}

/// The selection at firmware `fw`, every SDK.
fn at(wb: &Workbench, fw: &str) -> Selection {
    Selection {
        firmware: fw.into(),
        arm: None,
        ..wb.session.selection().clone()
    }
}

// --- AC1: the bar, the choices, the tags; a fresh opening, the next library and a platform switch --

#[test]
fn the_bar_and_the_choices_select_a_firmware_and_the_evidence_follows() {
    let p = Platform::new(Some(&built().older), false);
    let mut wb = p.wb();

    // A fresh opening is at the reference, and the bar says so.
    assert_eq!(Selection::reference(), *wb.session.selection());
    let bar = wb.version_bar(Some(&nid(GROWS)));
    assert!(
        bar.starts_with("PS4 · 11.00 · SDK every · declared: 11.00 · "),
        "{bar}"
    );
    assert!(bar.ends_with("names/libSceTiny.yaml"), "{bar}");
    let arity = labelled(&wb.findings(&nid(GROWS)), "arity");
    assert!(arity.text.contains("floor 4"), "{arity:?}");
    // Tagged with the version selected, which a front end shows dimmed.
    assert_eq!(Some(wb.session.selection().tag()), arity.scope);
    assert_eq!(Some("[ps4 11.00]".to_string()), arity.scope);

    // The platform, then the firmware, newest first; the function has no gate, so no arm.
    assert_eq!(vec!["ps4"], wb.session.platforms());
    let offered: Vec<String> = atlas_app::versions::firmwares(&wb.session)
        .into_iter()
        .map(|c| c.text)
        .collect();
    assert_eq!(vec!["11.00 (declared)", "9.00"], offered);
    assert!(atlas_app::versions::arms(&wb.session, &nid(GROWS)).is_empty());
    let to = at(&wb, "9.00");
    wb.session.select(to).expect("9.00 is measured");
    assert_eq!("9.00", wb.session.selection().firmware);
    assert!(wb
        .version_bar(Some(&nid(GROWS)))
        .starts_with("PS4 · 9.00 · SDK every · declared: 11.00"));

    // The evidence is 9.00's, tagged 9.00, the version selected.
    let arity = labelled(&wb.findings(&nid(GROWS)), "arity");
    assert!(arity.text.contains("floor 3"), "{arity:?}");
    assert!(!arity.text.contains("floor 4"), "{arity:?}");
    assert_eq!(Some("[ps4 9.00]".to_string()), arity.scope);
    // An export 9.00 lacks says so, at 9.00.
    finding(&wb.findings(&nid(LATER)), "not exported at [ps4 9.00]");

    // Another library opened keeps the version selected.
    wb.open_library("libSceTinyCaller").expect("opens");
    assert_eq!("libSceTinyCaller", wb.session.library());
    assert_eq!("9.00", wb.session.selection().firmware);

    // The control: a fresh opening over the same trees is at the reference again.
    let again = p.wb();
    assert_eq!(Selection::reference(), *again.session.selection());
}

#[test]
fn an_arm_is_chosen_for_a_gated_function_and_its_facts_are_tagged() {
    let p = Platform::new(None, false);
    let mut wb = p.wb();
    // One firmware: it is offered, then the function's arms.
    assert_eq!(1, atlas_app::versions::firmwares(&wb.session).len());
    let arms = atlas_app::versions::arms(&wb.session, &nid(GATE));
    let offered: Vec<&str> = arms.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(3, offered.len(), "{offered:?}");
    assert!(
        offered[1].starts_with("below 0x05000000 (below 5.00, a display only)"),
        "{offered:?}"
    );
    assert!(offered[2].ends_with("(declared)"), "{offered:?}");
    let to = Selection {
        arm: arms[1].arm,
        ..wb.session.selection().clone()
    };
    wb.session.select(to).expect("the arm");
    assert_eq!(Some((None, Some(0x0500_0000))), wb.session.selection().arm);
    assert!(
        wb.version_bar(Some(&nid(GATE)))
            .contains("SDK below 0x05000000 (below 5.00, a display only)"),
        "{}",
        wb.version_bar(Some(&nid(GATE)))
    );
    let findings = wb.findings(&nid(GATE));
    let selected = wb.session.selection().tag();
    // The arm's own facts, tagged with the arm, the version selected; the record's, the declared
    // arm's, with another.
    let arm = finding(&findings, "planted 0x04ffffff");
    assert_eq!(
        Some("[ps4 11.00 · sdk below 0x05000000]".to_string()),
        arm.scope
    );
    assert_eq!(Some(&selected), arm.scope.as_ref());
    let arity = labelled(&findings, "arity");
    assert_eq!(
        Some("[ps4 11.00 · sdk from 0x05000000]".to_string()),
        arity.scope
    );
    assert_ne!(Some(&selected), arity.scope.as_ref());

    // The control: a function with no gate offers no arm.
    assert!(atlas_app::versions::arms(&wb.session, &nid("sceTinyPassesSecond")).is_empty());
    wb.session.select(at(&wb, "11.00")).expect("11.00");
    assert_eq!(None, wb.session.selection().arm);
}

#[test]
fn a_platform_switch_opens_that_platforms_names_file() {
    let p = Platform::new(None, true);
    let mut wb = p.wb();
    assert!(wb
        .version_bar(None)
        .ends_with(&format!("names/{LIBRARY}.yaml")));
    assert_eq!(vec!["ps4", "ps5"], wb.session.platforms());
    wb.session.select_platform("ps5").expect("ps5 is measured");
    assert_eq!("ps5", wb.session.selection().platform);
    assert_eq!("1.00", wb.session.selection().firmware);
    let bar = wb.version_bar(None);
    assert!(
        bar.starts_with("PS5 · 1.00 · SDK every · declared: 1.00 · "),
        "{bar}"
    );
    assert!(bar.ends_with(&format!("names/ps5/{LIBRARY}.yaml")), "{bar}");

    // The control: back to PS4, its own names file again.
    wb.session.select_platform("ps4").expect("ps4");
    assert_eq!("ps4", wb.session.selection().platform);
    assert!(wb
        .version_bar(None)
        .ends_with(&format!("names/{LIBRARY}.yaml")));
    assert!(!wb.version_bar(None).contains("ps5/"));
}

// --- AC2: ≠ and the percentage over the range -------------------------------------------------------

fn grows_row(wb: &Workbench) -> atlas_app::marks::Row {
    wb.marks()
        .rows
        .iter()
        .find(|r| r.nid == nid(GROWS))
        .expect("listed")
        .clone()
}

#[test]
fn an_older_root_that_differs_marks_the_row_and_lowers_its_percentage() {
    let b = built();
    let differs = Platform::new(Some(&b.older), false).wb();
    // The control: 9.00 measured the same build, so nothing differs.
    let same = Platform::new(Some(&b.newer), false).wb();
    let alone = Platform::new(None, false).wb();

    let (d, s, a) = (grows_row(&differs), grows_row(&same), grows_row(&alone));
    assert!(d.differs, "sceTinyGrows is ≠");
    assert!(!s.differs && !a.differs);
    assert!(d.permille < s.permille, "{} < {}", d.permille, s.permille);
    assert_eq!(
        s.permille, a.permille,
        "no difference, the percentage of one root"
    );
    assert_eq!(s.group, a.group);
    // No sixth group: the row stays in one of the five.
    assert!(Group::ALL.contains(&d.group));
    let entry = differs
        .marks()
        .function_progress(&nid(GROWS))
        .cloned()
        .expect("an entry");
    let missing: Vec<String> = entry
        .row
        .progress
        .missing()
        .filter(|e| e.across.is_some())
        .map(|e| format!("{} — {}", e.what, e.methods_text()))
        .collect();
    assert!(
        missing.iter().any(
            |m| m.starts_with("≠ [ps4 9.00] arity floor 3 (declared: 4)")
                && m.contains("a person: scope it with `when` for firmware 9.00")
        ),
        "{missing:?}"
    );
    // An export 9.00 lacks is a difference no names entry can carry.
    let later = differs
        .marks()
        .function_progress(&nid(LATER))
        .cloned()
        .expect("an entry");
    assert!(
        later
            .row
            .progress
            .missing()
            .any(|e| e.what.contains("not exported at 9.00")
                && e.methods_text()
                    .starts_with("none known: only the availability data")),
        "{:?}",
        later.row.progress.elements
    );
}

#[test]
fn a_gates_arms_are_versions_of_the_range_too() {
    let wb = Platform::new(None, false).wb();
    let gate = wb
        .marks()
        .function_progress(&nid(GATE))
        .cloned()
        .expect("an entry");
    assert!(gate.row.differs(), "{:?}", gate.row.progress.elements);
    assert!(gate.row.progress.missing().any(|e| e
        .what
        .starts_with("≠ [ps4 11.00 · sdk below 0x05000000] stub_calls [592]")));
    // A floor measured on one arm only is no difference (owner, 2026-09-27).
    assert!(!gate
        .row
        .progress
        .elements
        .iter()
        .any(|e| e.what.contains("] floor")));
    // The control: the arms that agree add nothing (sceTinyPassesSecond has no gate at all).
    let plain = wb
        .marks()
        .function_progress(&nid("sceTinyPassesSecond"))
        .cloned()
        .expect("an entry");
    assert!(!plain.row.differs());
}

/// Every committed library's groups with its one root are what they were: a difference is a missing
/// element with a person's method or none known, and neither moves an entry between groups. The
/// control: a planted difference with a method a console could apply moves an exhausted entry.
#[test]
fn every_committed_librarys_groups_are_unchanged_with_one_root() {
    let root = support::root().to_path_buf();
    let measured = root.join("measured");
    let mut libraries: Vec<String> = std::fs::read_dir(&measured)
        .expect("measured/")
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .map(|e| {
            e.path()
                .file_stem()
                .expect("a stem")
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    libraries.sort();
    assert!(libraries.len() >= 9, "{libraries:?}");
    let mut exhausted = None;
    for library in &libraries {
        let lib = progress::load(
            &measured,
            &root.join("names"),
            &root.join("external/ps4libdoc"),
            &[],
            support::tools().headers(),
            library,
        )
        .expect("loads");
        for e in &lib.entries {
            let mut without = e.row.clone();
            without.progress.elements.retain(|el| el.across.is_none());
            assert_eq!(
                e.group,
                progress::group_of(&without, &e.faults),
                "{library}: {}",
                e.row.shown()
            );
            if e.group == Group::Exhausted && exhausted.is_none() {
                exhausted = Some(e.clone());
            }
        }
    }
    let mut planted = exhausted.expect("an exhausted entry somewhere");
    planted.row.progress.elements.push(progress::Element {
        what: "≠ planted".into(),
        person: false,
        established: false,
        methods: vec![progress::Method::ConsoleReadExtent],
        across: Some("[ps4 9.00]".into()),
    });
    assert_ne!(
        Group::Exhausted,
        progress::group_of(&planted.row, &planted.faults)
    );
}

// --- AC3: naming under a selection, scoping, and a refusal naming the declared version -------------

/// sceTinyGrows named with `n` parameters, two 32-bit integers and then pointers, each sourced.
fn name_grows(wb: &mut Workbench, n: usize) {
    let grows = nid(GROWS);
    wb.session.name_function(&grows, GROWS).expect("named");
    wb.session.set_returns(&grows, "int32_t").expect("returns");
    wb.session
        .set_source(
            &grows,
            atlas_app::Sourced::Function,
            serde_json::json!({"for": ["returns"], "kind": "measurement", "fact": "returns: a 32-bit write to eax"}),
        )
        .expect("sourced");
    for i in 0..n {
        wb.session.add_param(&grows).expect("added");
        wb.session
            .set_param(
                &grows,
                i,
                atlas_app::Part::Type,
                if i < 2 { "int32_t" } else { "int32_t *" },
            )
            .expect("typed");
        wb.session
            .set_source(
                &grows,
                atlas_app::Sourced::Param(i),
                serde_json::json!({"for": ["type"], "kind": "measurement", "fact": format!("widths[{i}]")}),
            )
            .expect("sourced");
    }
}

#[test]
fn a_name_under_another_firmware_is_saved_unscoped_and_the_declared_version_holds_it() {
    let p = Platform::new(Some(&built().older), false);
    let mut wb = p.wb();
    wb.session.select(at(&wb, "9.00")).expect("9.00");
    assert_eq!("9.00", wb.session.selection().firmware);

    // Four parameters, as the declared 11.00 measures, typed while 9.00 is selected: saved
    // unscoped, and 9.00's floor of 3 differs, pending, not refused.
    name_grows(&mut wb, 4);
    assert_eq!("every version", wb.session.function_scope(&nid(GROWS)));
    let message = wb.save(&[]).message;
    let saved = std::fs::read_to_string(p.scratch.join(&format!("names/{LIBRARY}.yaml")))
        .unwrap_or_else(|e| panic!("{e}: {message}"));
    assert!(!saved.contains("when"), "{saved}");
    assert_eq!(2, saved.matches("int32_t *").count(), "{saved}");

    // The control: three parameters are what 9.00 measures, and the declared version refuses them,
    // and says it is the declared version that does.
    let q = Platform::new(Some(&built().older), false);
    let mut wb = q.wb();
    wb.session.select(at(&wb, "9.00")).expect("9.00");
    name_grows(&mut wb, 3);
    let message = wb.save(&[]).message;
    assert!(
        !q.scratch.join(&format!("names/{LIBRARY}.yaml")).exists(),
        "{message}"
    );
    assert!(
        message.contains("contradiction(s) with the declared version [ps4 11.00]"),
        "{message}"
    );
}

/// Scoped at 9.00, the entry is copied into a `when` variant for 9.00 (ps4-abi decision-29 §7), which edits
/// then change while 9.00 is selected, the unscoped entry untouched, and which check accepts over
/// every version. The controls: at the declared version with every SDK there is nothing to scope to,
/// and scoping again at 9.00 finds the variant already there.
#[test]
fn scoping_to_the_selection_makes_a_variant_check_accepts() {
    let p = Platform::new(Some(&built().older), false);
    let mut wb = p.wb();
    name_grows(&mut wb, 4);
    let before = wb.session.render();

    let said = wb
        .session
        .scope_function(&nid(GROWS))
        .map_err(|e| e.to_string())
        .expect_err("nothing to scope to");
    assert!(
        said.contains("the declared version with every SDK"),
        "{said}"
    );
    assert_eq!(before, wb.session.render());

    wb.session.select(at(&wb, "9.00")).expect("9.00");
    let said = wb
        .session
        .scope_function(&nid(GROWS))
        .map_err(|e| e.to_string())
        .expect("scoped");
    assert!(
        said.starts_with("sceTinyGrows · when firmware 9.00: a variant of the entry"),
        "{said}"
    );
    assert_eq!("when firmware 9.00", wb.session.function_scope(&nid(GROWS)));
    let again = wb
        .session
        .scope_function(&nid(GROWS))
        .map_err(|e| e.to_string())
        .unwrap_or_else(|e| e);
    assert!(again.contains("already is the variant"), "{again}");

    // 9.00 measures three arguments: the variant loses its fourth, the unscoped entry keeps it.
    wb.session.remove_param(&nid(GROWS), 3).expect("removed");
    let message = wb.save(&[]).message;
    let path = p.scratch.join(&format!("names/{LIBRARY}.yaml"));
    let saved = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{e}: {message}"));
    assert!(saved.contains("when: {\"firmware\":[\"9.00\"]}"), "{saved}");
    assert_eq!(3, saved.matches("int32_t *").count(), "{saved}");

    // check, over both roots, accepts the file, and nothing is pending any more.
    let names = atlas_choices::names::read(&saved).expect("reads");
    let measured = p.scratch.join("measured");
    let roots = atlas_generate::roots::of_platform(&measured, "11.00").expect("roots");
    let declared = atlas_generate::roots::measured_in(&roots[1], LIBRARY)
        .expect("reads")
        .expect("measured");
    let older = atlas_generate::roots::older_measured(&roots, LIBRARY).expect("reads");
    let report = atlas_choices::scopes::report_versions(
        &names,
        Some(&declared),
        None,
        &[],
        &older,
        support::tools().headers(),
        &atlas_generate::progress::Checklist {
            families: &support::tools().families(),
        },
    );
    assert!(report.faults.is_empty(), "{:?}", report.faults);
    assert!(
        !report.differs.iter().any(|f| f.at.contains(GROWS)),
        "{:?}",
        report.differs
    );

    // Back at the declared version, the unscoped entry applies again.
    wb.session.select(at(&wb, "11.00")).expect("11.00");
    assert_eq!("11.00", wb.session.selection().firmware);
    assert_eq!("every version", wb.session.function_scope(&nid(GROWS)));
}

/// ps4-abi ABI-128: a structure's entry scoped to the selection becomes a `when` variant, which is then the
/// entry that applies there, the unscoped one still applying at the declared version. The controls:
/// at the declared version with every SDK there is nothing to scope to, an unnamed layout has no
/// entry to copy, and scoping again finds the variant already there.
#[test]
fn a_structure_is_scoped_to_the_selection() {
    // Both builds write *out the same way, so a variant for it would be unused (check refuses one
    // over agreeing facts): 9.00's write is planted two bytes wide, so the versions differ.
    let mut older = built().older.clone();
    let out = format!("{LIBRARY}:{}:arg2", nid(GROWS));
    let accesses = older["structures"][&out]["accesses"]
        .as_array_mut()
        .expect("9.00 measures *out");
    for a in accesses.iter_mut().filter(|a| a["access"] == "write") {
        a["width"] = serde_json::json!(2);
    }
    let p = Platform::new(Some(&older), false);
    let mut wb = p.wb();
    let rows = wb.session.structures();
    let i = rows
        .iter()
        .position(|r| r.key == out)
        .expect("the layout of sceTinyGrows' *out");
    let key = rows[i].key.clone();
    let before = wb.session.render();

    let said = wb
        .session
        .scope_structure(&key)
        .map_err(|e| e.to_string())
        .expect_err("nothing to scope to");
    assert!(
        said.contains("the declared version with every SDK"),
        "{said}"
    );
    assert_eq!(before, wb.session.render());

    wb.session
        .select(at(&wb, "9.00"))
        .expect("9.00 is measured");
    let said = wb
        .session
        .scope_structure(&key)
        .map_err(|e| e.to_string())
        .expect_err("no entry");
    assert!(said.contains("name the structure first"), "{said}");

    wb.session.name_structure(&key, "TinyOut").expect("named");
    assert_eq!(Some(0), wb.session.structure_entry(&key));
    let said = wb
        .session
        .scope_structure(&key)
        .map_err(|e| e.to_string())
        .expect("scoped");
    assert!(
        said.starts_with("TinyOut · when firmware 9.00: a variant of the entry"),
        "{said}"
    );
    assert_eq!(Some(1), wb.session.structure_entry(&key));
    let rendered = wb.session.render();
    assert_eq!(
        2,
        rendered.matches("structure: \"TinyOut\"").count(),
        "{rendered}"
    );
    assert!(
        rendered.contains("when: {\"firmware\":[\"9.00\"]}"),
        "{rendered}"
    );
    let again = wb
        .session
        .scope_structure(&key)
        .map_err(|e| e.to_string())
        .unwrap_or_else(|e| e);
    assert!(again.contains("already is the variant"), "{again}");

    wb.session
        .select(at(&wb, "11.00"))
        .expect("11.00 is measured");
    assert_eq!(Some(0), wb.session.structure_entry(&key));
}

/// What a `when` variant would be for each selection, and which entry applies: the seam scoping and
/// the edits rest on, over a names document built in memory, never a file.
#[test]
fn the_entry_that_applies_is_the_variant_covering_the_selection() {
    use atlas_generate::versions::{covers, when_for, when_words};
    let fw9 = when_for("9.00", "11.00", None).expect("a scope");
    assert_eq!(serde_json::json!({"firmware": ["9.00"]}), fw9);
    let every = atlas_choices::scopes::EVERY_SDK;
    assert!(covers(&fw9, "9.00", every));
    assert!(!covers(&fw9, "11.00", every));
    let low = when_for("11.00", "11.00", Some((None, Some(0x0500_0000)))).expect("a scope");
    assert_eq!(
        serde_json::json!({"sdk": {"from": null, "below": "0x05000000"}}),
        low
    );
    assert!(covers(&low, "11.00", (None, Some(0x0500_0000))));
    assert!(!covers(&low, "11.00", (Some(0x0500_0000), None)));
    assert!(!covers(&low, "11.00", every));
    assert_eq!("when firmware 9.00", when_words(Some(&fw9)));
    assert_eq!("when sdk below 0x05000000", when_words(Some(&low)));
    assert_eq!("every version", when_words(None));
    // The control: the declared version with every SDK has no scope.
    assert_eq!(None, when_for("11.00", "11.00", None));
}
