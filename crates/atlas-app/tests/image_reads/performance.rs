//! Operation counts, rather than elapsed time, guard the GUI's multi-image reading path.
use super::*;
use serde_json::{json, Value};

fn reset_counts() {
    IMAGE_PROJECTIONS.with(|count| count.set(0));
    OPENED_VIEWS.with(|count| count.set(0));
}

fn counts() -> (usize, usize) {
    (
        IMAGE_PROJECTIONS.with(Cell::get),
        OPENED_VIEWS.with(Cell::get),
    )
}

fn new_session(root: &Path, measured: Value) -> Session {
    Session::from_parts(
        crate::NamesPath::new(root.join("names/libScePerf.yaml")).unwrap(),
        measured,
        None,
    )
    .unwrap()
}

/// The former per-function open loop, kept as a control for the operation-count assertion.
fn per_function_scan(code: &Code, session: &Session) -> Vec<crate::pointer_access::Access> {
    let measured = session.shown_measured().unwrap();
    let mut functions = BTreeMap::<u64, Vec<(u64, u64)>>::new();
    for a in session.accesses_in(measured, 0, u64::MAX) {
        if a.width == Some(8) && a.access == "read" {
            functions
                .entry(a.function)
                .or_default()
                .push((a.at, a.address));
        }
    }
    let mut found = Vec::new();
    for (function, loads) in functions {
        let (start, end, _) = code.function_around(session, function).unwrap().unwrap();
        found.extend(
            code.instructions(session, measured, |image, _| {
                crate::pointer_access::walk(&image.bytes_from(start)?, start, end, &loads)
            })
            .unwrap(),
        );
    }
    found
}

#[test]
fn pointer_scan_opens_once_independent_of_function_count_with_per_function_control() {
    use iced_x86::{Decoder, DecoderOptions, Mnemonic, OpKind};
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let names = (0..64).map(|i| format!("atlasPerf{i}")).collect::<Vec<_>>();
    let mut source = String::from("static unsigned atlas_values[64];\nstatic unsigned *volatile atlas_pointer = atlas_values;\n");
    for (i, name) in names.iter().enumerate() {
        source.push_str(&format!(
            "unsigned {name}(void) {{ unsigned *p = atlas_pointer; return p[{i}]; }}\n"
        ));
    }
    let header = root.join("perf.h");
    std::fs::write(&header, source).unwrap();
    let built = atlas_testkit::sce::build_copy_as(
        &root.join("build"),
        &[
            "-include",
            header.to_str().unwrap(),
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
        ],
        &names.iter().map(String::as_str).collect::<Vec<_>>(),
        "libScePerf",
    )
    .unwrap();
    let modules = root.join("store/ps4/firmware/1.00/system/common/lib");
    std::fs::create_dir_all(&modules).unwrap();
    let binary = modules.join("libScePerf.sprx");
    std::fs::copy(&built, &binary).unwrap();
    let mut measured = atlas_measure::ingest::ingest(
        &binary,
        &atlas_measure::ingest::Options {
            library: "libScePerf".into(),
            ..Default::default()
        },
    )
    .unwrap();
    measured["functions"]["foreign"] =
        json!({"only_in":"libScePerf_sys.sprx", "samples":vec![0; 1024]});
    measured["other_images"] = json!({"libScePerf_sys.sprx":{
        "name":"libScePerf_sys.sprx", "source_path":"system/common/lib/libScePerf_sys.sprx",
        "sha256":"synthetic other image"
    }});
    let opened = open_from(&root.join("store"), None, &measured).unwrap();
    let mut accesses = Vec::new();
    let mut global = None;
    for name in &names {
        let start = atlas_format::conventions::address(
            measured["functions"][atlas_shared::nid(name)]["address"]
                .as_str()
                .unwrap(),
        )
        .unwrap();
        let (_, end) = opened.bounds(start).unwrap();
        let bytes = opened.image.bytes_from(start).unwrap();
        let mut decoder = Decoder::with_ip(
            64,
            &bytes[..(end - start) as usize],
            start,
            DecoderOptions::NONE,
        );
        let load = decoder
            .iter()
            .find(|insn| {
                insn.mnemonic() == Mnemonic::Mov
                    && insn.op0_kind() == OpKind::Register
                    && insn.op0_register().size() == 8
                    && insn.op1_kind() == OpKind::Memory
                    && insn.is_ip_rel_memory_operand()
            })
            .unwrap();
        let address = load.ip_rel_memory_address();
        assert_eq!(*global.get_or_insert(address), address);
        accesses.push(json!({"function":format!("{start:#x}"),"at":format!("{:#x}",load.ip()),"width":8,"access":"read"}));
    }
    for count in [1, 64] {
        let mut measured = measured.clone();
        measured["globals"] = json!({"addresses":[{"address":format!("{:#x}",global.unwrap()),"accesses":&accesses[..count]}]});
        let mut session = new_session(&root, measured);
        let code = Code::open(&root.join("store"), session.shown_measured().unwrap());
        reset_counts();
        let found = code.pointer_accesses(&session).unwrap();
        assert_eq!(found.len(), count);
        assert_eq!(
            counts(),
            (1, 1),
            "{count} functions must share one projection and opened view"
        );
        // A second global lookup shares the complete pointer scan too.
        assert_eq!(code.pointer_accesses(&session).unwrap(), found);
        assert_eq!(counts(), (1, 1));
        reset_counts();
        assert_eq!(per_function_scan(&code, &session), found);
        assert_eq!(
            counts(),
            (0, 2 * count),
            "control must expose per-function opens"
        );
        session.lib.revision = crate::next_revision();
        reset_counts();
        assert_eq!(code.pointer_accesses(&session).unwrap(), found);
        assert_eq!(counts(), (1, 1), "a revision still opens only once");
    }
}

#[test]
fn image_projection_is_reused_and_invalidated_with_uncached_and_foreign_image_controls() {
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let measured = json!({
        "library":"libScePerf", "image":{"source_path":"base.sprx","sha256":"same bytes","platform":"ps5","firmware":"1.00"},
        "functions":{"base":{"address":"0x10"},"foreign":{"only_in":"other.sprx","address":"0x20"}},
        "globals":{"addresses":[{"address":"0x100"}]},
        "other_images":{"other.sprx":{"name":"other.sprx","source_path":"other.sprx","sha256":"same bytes"}}
    });
    let mut session = new_session(&root, measured.clone());
    let code = Code::open(&root.join("missing-store"), &measured);
    reset_counts();
    let base = code.measured_view(&session, "base.sprx").unwrap();
    for _ in 0..64 {
        assert!(Arc::ptr_eq(
            &base,
            &code.measured_view(&session, "base.sprx").unwrap()
        ));
        assert_eq!(
            code.image_view(&session, &base).unwrap().as_ref(),
            base.as_ref()
        );
    }
    assert_eq!(counts(), (1, 0));
    let other = code.measured_view(&session, "other.sprx").unwrap();
    assert!(Arc::ptr_eq(
        &other,
        &code.measured_view(&session, "other").unwrap()
    ));
    // Canonical cache keys must not change the requested spelling in a refusal.
    for unknown in ["missing.sprx", "missing"] {
        assert_eq!(
            code.measured_view(&session, unknown).unwrap_err(),
            measured_image(&measured, unknown).unwrap_err()
        );
    }
    assert!(other["functions"].get("base").is_none());
    assert!(base["functions"].get("foreign").is_none());
    assert!(other.get("globals").is_none());
    assert!(base.get("globals").is_some());
    assert!(!Arc::ptr_eq(&base, &other));
    assert_eq!(
        other.as_ref(),
        measured_image(&measured, "other.sprx").unwrap().as_ref()
    );
    assert_eq!(
        base.as_ref(),
        measured_image(&measured, "base.sprx").unwrap().as_ref()
    );
    // Control: bypassing the cache performs one full projection per item.
    reset_counts();
    for _ in 0..64 {
        assert!(matches!(
            measured_image(&measured, "base.sprx").unwrap(),
            std::borrow::Cow::Owned(_)
        ));
    }
    assert_eq!(counts(), (64, 0));
    session.lib.revision = crate::next_revision();
    let revised = code.measured_view(&session, "base.sprx").unwrap();
    assert!(!Arc::ptr_eq(&base, &revised));
    assert_eq!(base, revised);
    assert_eq!(
        code.views.borrow().len(),
        1,
        "superseded views are released"
    );
    // Caller-owned documents at the same image/revision may have different facts.
    let mut changed = measured.clone();
    changed["globals"]["addresses"] = json!([]);
    assert_ne!(
        code.image_view(&session, &changed).unwrap().as_ref(),
        revised.as_ref()
    );
    assert_eq!(code.measured_view(&session, "base.sprx").unwrap(), revised);
    // Editing scopes can substitute a document without advancing the session revision.
    let outer = std::mem::replace(&mut session.lib.measured, changed);
    session.original_measurement = Some(outer);
    let scoped = code.measured_view(&session, "base.sprx").unwrap();
    assert_ne!(scoped, revised);
    session.lib.measured = session.original_measurement.take().unwrap();
    assert!(Arc::ptr_eq(
        &revised,
        &code.measured_view(&session, "base.sprx").unwrap()
    ));
    for (field, value) in [
        ("source_path", "new.sprx"),
        ("sha256", "new digest"),
        ("firmware", "2.00"),
        ("platform", "ps4"),
    ] {
        let mut changed = measured.clone();
        changed["image"][field] = json!(value);
        let previous = std::mem::replace(&mut session.lib.measured, changed);
        let name = record_image(session.shown_measured().unwrap(), &Value::Null);
        assert!(!Arc::ptr_eq(
            &revised,
            &code.measured_view(&session, name).unwrap()
        ));
        session.lib.measured = previous;
    }
}

#[test]
fn imported_listing_context_is_reused_with_uncached_and_changed_library_controls() {
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let measured = json!({
        "library":"libScePerf", "image":{"source_path":"base.sprx","sha256":"base","platform":"ps4","firmware":"1.00"},
        "functions":{"base":{"address":"0x10"},"foreign":{"only_in":"other.sprx","address":"0x20"}},
        "other_images":{"other.sprx":{"name":"other.sprx","source_path":"other.sprx","sha256":"other"}}
    });
    let session = new_session(&root, measured.clone());
    let mut imported = measured.clone();
    imported["library"] = json!("libSceImport");
    session.others.borrow_mut().insert(
        "libSceImport".into(),
        Ok(crate::Library::new(
            crate::NamesPath::new(root.join("names/libSceImport.yaml")).unwrap(),
            imported,
            None,
        )
        .unwrap()),
    );
    let code = Code::open(&root.join("missing-store"), &measured);
    LIBRARY_PARTS_READS.with(|count| count.set(0));
    reset_counts();
    let parts = code
        .library_parts_at(&session, &measured, "libSceImport", "1.00")
        .unwrap();
    let view = code.imported_view(&session, &parts, "base.sprx").unwrap();
    for _ in 0..64 {
        let next = code
            .library_parts_at(&session, &measured, "libSceImport", "1.00")
            .unwrap();
        assert!(Arc::ptr_eq(&parts, &next));
        assert!(Arc::ptr_eq(
            &view,
            &code.imported_view(&session, &next, "base.sprx").unwrap()
        ));
        assert_eq!(
            code.image_view(&session, &view).unwrap().as_ref(),
            view.as_ref()
        );
    }
    assert_eq!(LIBRARY_PARTS_READS.with(Cell::get), 1);
    assert_eq!(counts(), (1, 0));
    assert!(view["functions"].get("foreign").is_none());
    // Control: the former listing loop clones and projects per destination.
    LIBRARY_PARTS_READS.with(|count| count.set(0));
    reset_counts();
    for _ in 0..64 {
        let (doc, _) = session.library_parts_at("libSceImport", "1.00").unwrap();
        assert_eq!(
            measured_image(&doc, "base.sprx").unwrap().as_ref(),
            view.as_ref()
        );
    }
    assert_eq!(LIBRARY_PARTS_READS.with(Cell::get), 64);
    assert_eq!(counts(), (64, 0));
    // An imported library edit does not need to change the caller's revision.
    {
        let mut others = session.others.borrow_mut();
        let library = others.get_mut("libSceImport").unwrap().as_mut().unwrap();
        library
            .names
            .insert("note".into(), json!("changed synthetic choices"));
        library.touch();
    }
    let changed = code
        .library_parts_at(&session, &measured, "libSceImport", "1.00")
        .unwrap();
    assert!(!Arc::ptr_eq(&parts, &changed));
    assert_ne!(parts.names, changed.names);
    assert!(!Arc::ptr_eq(
        &view,
        &code.imported_view(&session, &changed, "base.sprx").unwrap()
    ));
    assert!(code
        .library_parts_at(&session, &measured, "libSceImport", "2.00")
        .is_none());
    // Exercise the listing's actual destination resolver, including unavailable binaries.
    let mut wb = crate::workbench::Workbench::new(session).with_code(code);
    let shown = crate::workbench::Shown::Export("base".into());
    let jump = Jump::Import {
        nid: "base".into(),
        library: Some("libSceImport".into()),
    };
    LIBRARY_PARTS_READS.with(|count| count.set(0));
    reset_counts();
    for _ in 0..64 {
        let destination = wb.jump_destination(&shown, &jump);
        assert_eq!(
            destination.function,
            Some(atlas_api::FunctionId::base("libSceImport", "base"))
        );
        assert!(destination.unavailable.is_some());
    }
    assert_eq!(LIBRARY_PARTS_READS.with(Cell::get), 0);
    assert_eq!(counts(), (0, 64));
    // Removing code availability keeps the measured navigation identity.
    wb.code = None;
    let destination = wb.jump_destination(&shown, &jump);
    assert_eq!(
        destination.function,
        Some(atlas_api::FunctionId::base("libSceImport", "base"))
    );
    assert!(destination.unavailable.is_some());
}

/// atl-107.61: whether the shown image holds a function is asked by every form of it, many times in
/// its steps, and copies no measurement. The control: the view that answered it before is a copy.
#[test]
fn asking_a_function_of_its_own_image_projects_nothing_with_a_view_control() {
    use atlas_api::Atlas;
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let flags = ["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"];
    let mut base_flags = flags.to_vec();
    base_flags.extend(["-DTINY_VERSIONS", "-DTINY_VERSIONS_NEWER"]);
    let build = |name: &str, flags: &[&str], exports: &[&str]| {
        atlas_testkit::sce::build_copy_as(&root.join(name), flags, exports, crate::tiny::TINY)
            .unwrap()
    };
    let base = build("base", &base_flags, &["fnNoArgs"]);
    let alternate = build("alternate", &flags, &["fnNoArgs", "fnBumps"]);
    let settings = crate::settings::Settings::located().unwrap();
    let app = crate::tiny::image_reads(&root, &base, &alternate, &settings)
        .unwrap()
        .app;
    let measured =
        atlas_format::layout::read(&root.join("measured/ps4"), crate::tiny::TINY).unwrap();
    let own = record_image(&measured, &Value::Null);
    let view = measured_image(&measured, own).unwrap();
    let (held, elsewhere) = (atlas_shared::nid("fnNoArgs"), atlas_shared::nid("fnBumps"));
    let ask = |function: &str| {
        let function = atlas_api::FunctionId::base(crate::tiny::TINY, function);
        app.declaration(app.revision(), &function)
    };
    ask(&held).unwrap();
    for (function, holds) in [(&held, true), (&elsewhere, false)] {
        assert_eq!(is_own_function(&measured, function), holds);
        assert_eq!(view["functions"].get(function).is_some(), holds);
        reset_counts();
        assert_eq!(ask(function).is_ok(), holds);
        assert_eq!(counts().0, 0, "{function}");
    }
    measured_image(&measured, own).unwrap();
    assert_eq!(counts().0, 1);
}
