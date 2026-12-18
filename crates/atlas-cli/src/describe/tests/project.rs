// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Real project and cache behavior over a byte-built module, never the owner's store.
// Reuse the std-only fixture owner without adding a dependency across the layer fence.
#[path = "../../../../atlas-testkit/src/temp.rs"]
mod fixture_temp;

use std::path::{Path, PathBuf};

use super::*;

const LIBRARY: &str = "libInvented";
const NIDS: [&str; 2] = ["AAAAAAAAAAA", "BBBBBBBBBBB"];

fn put(bytes: &mut [u8], at: usize, value: &[u8]) {
    bytes[at..at + value.len()].copy_from_slice(value);
}

/// Two exports of `mov eax, edi; ret` at 0x1000 and an unexported copy at 0x1010.
/// The program headers carry the loader tables and two unwind bounds; no input is copied.
fn module(nids: [&str; 2]) -> Vec<u8> {
    let mut bytes = vec![0; 0x2500];
    put(&mut bytes, 0, b"\x7fELF\x02\x01\x01\x09");
    put(&mut bytes, 0x10, &0xfe18u16.to_le_bytes());
    put(&mut bytes, 0x12, &62u16.to_le_bytes());
    put(&mut bytes, 0x14, &1u32.to_le_bytes());
    put(&mut bytes, 0x20, &64u64.to_le_bytes());
    put(&mut bytes, 0x34, &64u16.to_le_bytes());
    put(&mut bytes, 0x36, &56u16.to_le_bytes());
    put(&mut bytes, 0x38, &5u16.to_le_bytes());
    for (i, (kind, flags, offset, size)) in [
        (1u32, 5u32, 0x1000u64, 0x20u64),
        (1, 6, 0x2000, 0x500),
        (2, 6, 0x2000, 7 * 16),
        (0x6100_0000, 4, 0x2100, 0x100),
        (0x6474_e550, 4, 0x2300, 0x80),
    ]
    .into_iter()
    .enumerate()
    {
        let at = 64 + i * 56;
        put(&mut bytes, at, &kind.to_le_bytes());
        put(&mut bytes, at + 4, &flags.to_le_bytes());
        for field in [8, 16, 24] {
            put(&mut bytes, at + field, &offset.to_le_bytes());
        }
        for field in [32, 40] {
            put(&mut bytes, at + field, &size.to_le_bytes());
        }
        put(&mut bytes, at + 48, &0x1000u64.to_le_bytes());
    }
    for start in [0x1000, 0x1010] {
        put(&mut bytes, start, &[0x89, 0xf8, 0xc3]);
    }
    let mut strings = format!("\0{LIBRARY}\0").into_bytes();
    for (i, nid) in nids.iter().enumerate() {
        let at = 0x2180 + (i + 1) * 24;
        put(&mut bytes, at, &(strings.len() as u32).to_le_bytes());
        strings.extend_from_slice(format!("{nid}#A#A\0").as_bytes());
        bytes[at + 4] = 0x12;
        put(&mut bytes, at + 6, &1u16.to_le_bytes());
        put(&mut bytes, at + 8, &0x1000u64.to_le_bytes());
        put(&mut bytes, at + 16, &3u64.to_le_bytes());
    }
    put(&mut bytes, 0x2100, &strings);
    for (i, (tag, value)) in [
        (0x6100_0035u64, 0u64),
        (0x6100_0037, strings.len() as u64),
        (0x6100_0039, 0x80),
        (0x6100_003f, 72),
        (0x6100_000d, 1),
        (0x6100_0013, 1),
        (0, 0),
    ]
    .into_iter()
    .enumerate()
    {
        put(&mut bytes, 0x2000 + i * 16, &tag.to_le_bytes());
        put(&mut bytes, 0x2008 + i * 16, &value.to_le_bytes());
    }
    put(&mut bytes, 0x2300, &[1, 0x1b, 3, 0x3b]);
    put(&mut bytes, 0x2308, &2u32.to_le_bytes());
    for (i, start) in [0x1000i32, 0x1010].into_iter().enumerate() {
        let fde = 0x2340 + i * 0x20;
        put(&mut bytes, 0x230c + i * 8, &(start - 0x2300).to_le_bytes());
        put(
            &mut bytes,
            0x2310 + i * 8,
            &((fde - 0x2300) as i32).to_le_bytes(),
        );
        put(&mut bytes, fde, &16u32.to_le_bytes());
        put(
            &mut bytes,
            fde + 8,
            &(start - (fde + 8) as i32).to_le_bytes(),
        );
        put(&mut bytes, fde + 12, &3u32.to_le_bytes());
    }
    bytes
}

struct Scratch(fixture_temp::TempDir);

fn fixture(
    _name: &str,
) -> (
    Scratch,
    atlas_app::commands::Locator,
    atlas_app::settings::Settings,
) {
    fixture_with_nids(NIDS)
}

fn fixture_with_nids(
    nids: [&str; 2],
) -> (
    Scratch,
    atlas_app::commands::Locator,
    atlas_app::settings::Settings,
) {
    let scratch = Scratch(fixture_temp::TempDir::new().expect("fixture directory"));
    let root = scratch.0.join("project");
    std::fs::create_dir_all(&root).unwrap();
    let locator = atlas_app::commands::Locator {
        home: Some(scratch.0.join("home")),
        store_var: Some(scratch.0.join("store").into_os_string()),
    };
    let mut output = Vec::new();
    let mut err = Vec::new();
    let mut io = Io {
        out: &mut output,
        err: &mut err,
    };
    use atlas_app::commands::store::{store, StoreCommand};
    assert_eq!(
        store(
            &StoreCommand::Init(scratch.0.join("store")),
            &locator,
            &mut io
        ),
        0
    );
    let title = scratch.0.join("title");
    std::fs::create_dir_all(&title).unwrap();
    std::fs::write(title.join("eboot.bin"), module(nids)).unwrap();
    assert_eq!(
        store(
            &StoreCommand::AddCallers {
                dir: title,
                id: Some("cusa-99999".into()),
                platform: Some("ps4".into()),
            },
            &locator,
            &mut io
        ),
        0
    );
    let image = scratch.0.join("dump/system/common/lib/libInvented.sprx");
    std::fs::create_dir_all(image.parent().unwrap()).unwrap();
    std::fs::write(&image, module(nids)).unwrap();
    assert_eq!(
        store(
            &StoreCommand::AddFirmware {
                dump: scratch.0.join("dump"),
                platform: "ps4".into(),
                firmware: "1.00".into()
            },
            &locator,
            &mut io
        ),
        0
    );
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
needs = ["ps4/firmware/1.00"]
"#,
            "a".repeat(40),
            atlas_app::commands::project::running().measuring_digest
        ),
    )
    .unwrap();
    let mut settings = atlas_app::settings::Settings::located().unwrap();
    // SCE symbol hints are irrelevant here; no personal list is consulted.
    settings.sce_symbols.dir = scratch.0.join("no-symbol-hints");
    let code = atlas_app::commands::measure::measure(
        &atlas_app::commands::measure::Measure {
            image,
            library: LIBRARY.into(),
            firmware: Some("1.00".into()),
            source_path: Some("/system/common/lib/libInvented.sprx".into()),
            out: Some(root.join("measured/ps4/libInvented")),
            ..Default::default()
        },
        &mut io,
    );
    assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));
    (scratch, locator, settings)
}

/// Paths and file bytes, including newly created cache files. Symlinks are not followed.
pub(super) fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn visit(root: &Path, at: &Path, files: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in std::fs::read_dir(at).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                visit(root, &entry.path(), files);
            } else {
                files.insert(
                    entry.path().strip_prefix(root).unwrap().to_path_buf(),
                    std::fs::read(entry.path()).unwrap(),
                );
            }
        }
    }
    let mut files = BTreeMap::new();
    visit(root, root, &mut files);
    files
}

pub(super) struct FromContext {
    pub(super) refuse: bool,
    pub(super) calls: RefCell<usize>,
}
impl Transport for FromContext {
    fn complete(&self, request: &Value) -> Result<String, transport::Failure> {
        *self.calls.borrow_mut() += 1;
        let context: Value = serde_json::from_str(
            request["messages"][1]["content"]
                .as_str()
                .unwrap()
                .strip_prefix("FUNCTION_CONTEXT\n")
                .unwrap(),
        )
        .unwrap();
        let (address, instruction) = context["assembly"]
            .as_str()
            .unwrap()
            .lines()
            .find_map(|line| line.split_once("  ").filter(|(at, _)| at.starts_with("0x")))
            .unwrap();
        let address = u64::from_str_radix(address.trim_start_matches("0x"), 16).unwrap();
        let mut answer = sample(&BTreeMap::from([(address, instruction.into())]));
        if self.refuse {
            answer.as_object_mut().unwrap().remove("signature");
        }
        Ok(completion(&answer).to_string())
    }
}

#[test]
fn real_project_dry_run_preserves_files_and_cache_with_planted_write_controls() {
    let (scratch, locator, settings) = fixture("no-writes");
    let root = scratch.0.join("project");
    let f = FunctionId::base(LIBRARY, NIDS[0]);
    let p = crate::parse(
        &crate::DESCRIBE,
        &[
            "--project".into(),
            root.display().to_string(),
            LIBRARY.into(),
        ],
    )
    .unwrap();
    let before = snapshot(&scratch.0);
    for refuse in [false, true] {
        let transport = FromContext {
            refuse,
            calls: RefCell::new(0),
        };
        let result = project_dry_run(
            &p,
            &locator,
            Ok(settings.clone()),
            &f,
            "invented/model",
            &transport,
            &mut Io {
                out: &mut Vec::new(),
                err: &mut Vec::new(),
            },
        );
        assert_eq!(result.is_ok(), !refuse, "{result:?}");
        assert_eq!(*transport.calls.borrow(), 1);
        assert_eq!(snapshot(&scratch.0), before);
    }
    // A caller corpus is refused (it supplies no SDK image identity), after reading its C.
    // That read is precisely where ordinary open would persist a decompiler cache file.
    let caller = FunctionId::base("corpus:cusa-99999/eboot.bin", "fn_1010");
    let transport = FromContext {
        refuse: false,
        calls: RefCell::new(0),
    };
    let refusal = project_dry_run(
        &p,
        &locator,
        Ok(settings.clone()),
        &caller,
        "invented/model",
        &transport,
        &mut Io {
            out: &mut Vec::new(),
            err: &mut Vec::new(),
        },
    )
    .unwrap_err();
    assert!(refusal.contains("same image"), "{refusal}");
    assert_eq!(*transport.calls.borrow(), 0);
    assert_eq!(snapshot(&scratch.0), before);
    // Control at the exact boundary the command uses: the ordinary open keeps that C.
    let opened =
        atlas_app::commands::project::open(&root, None, &locator, Ok(settings.clone())).unwrap();
    let refusal = dry_run(
        &opened.app,
        &caller,
        "invented/model",
        &FromContext {
            refuse: false,
            calls: RefCell::new(0),
        },
        &mut Io {
            out: &mut Vec::new(),
            err: &mut Vec::new(),
        },
    )
    .unwrap_err();
    assert!(refusal.contains("same image"), "{refusal}");
    let written = snapshot(&scratch.0);
    assert_ne!(
        written, before,
        "control: replacing read-only open with ordinary open must fail the snapshot"
    );
    assert!(
        written
            .keys()
            .any(|path| !before.contains_key(path) && path.starts_with("home/.cache")),
        "control exercises a real cache write"
    );
    let planted = root.join("names/planted.yaml");
    std::fs::create_dir_all(planted.parent().unwrap()).unwrap();
    std::fs::write(&planted, "invented write").unwrap();
    assert_ne!(
        snapshot(&scratch.0),
        written,
        "control: a project write also fails the same check"
    );
}

#[test]
fn export_aliases_come_from_the_real_image_with_removal_control() {
    let (scratch, locator, settings) = fixture("aliases");
    let opened = atlas_app::commands::project::open_read_only(
        &scratch.0.join("project"),
        &locator,
        Ok(settings),
    )
    .unwrap();
    let f = FunctionId::base(LIBRARY, NIDS[0]);
    let ctx = context(&opened.app, &f).unwrap();
    assert_eq!(ctx.nids, NIDS);
    let mut r = Fake::tiny().recording().clone();
    let original = function(&Fake::tiny(), "sceTinyTakesPath");
    let listing = r
        .code_views
        .listings
        .iter_mut()
        .find(|(id, _)| id == &original)
        .unwrap()
        .1
        .as_mut()
        .unwrap();
    listing.exports = NIDS.map(str::to_string).to_vec();
    assert_eq!(
        context(&Fake::new(r.clone()), &original).unwrap().nids,
        NIDS
    );
    r.code_views
        .listings
        .iter_mut()
        .find(|(id, _)| id == &original)
        .unwrap()
        .1
        .as_mut()
        .unwrap()
        .exports
        .pop();
    assert_ne!(
        context(&Fake::new(r), &original).unwrap().nids,
        NIDS,
        "control: omitting the alias fails the complete-set check"
    );
}

/// A synthetic measured signature with exact bounds, laid over this test's byte-built image.
/// The real application supplies the invented name's NID; no reference data is read or copied.
fn signature_fixture(
    name: &str,
    integers: u64,
    vectors: u64,
) -> (Scratch, atlas_app::api::App, FunctionId) {
    signature_fixture_with_params(name, integers, vectors, true)
}

fn signature_fixture_with_params(
    _name: &str,
    integers: u64,
    vectors: u64,
    prepopulate: bool,
) -> (Scratch, atlas_app::api::App, FunctionId) {
    // The chosen name must identify an actual export in the byte-built image.
    // Rekeying only measured/ would leave decomp with a different binary NID,
    // so the prototype would never reach its C despite the synthetic bounds.
    let nid = atlas_testkit::nid("sceInventedFunction");
    let (scratch, locator, settings) = fixture_with_nids([&nid, NIDS[1]]);
    let root = scratch.0.join("project");
    let open = || {
        atlas_app::commands::project::open_read_only(&root, &locator, Ok(settings.clone()))
            .unwrap()
            .app
    };
    let app = open();
    let function = FunctionId::base(
        LIBRARY,
        app.nid_of(app.revision(), "sceInventedFunction").unwrap(),
    );
    drop(app);
    let measured = root.join("measured/ps4/libInvented");
    for kind in ["core", "gates", "globals", "kernel", "structures", "values"] {
        let path = measured.join(format!("{kind}.json"));
        let mut doc: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        if let Some(functions) = doc.get_mut("functions").and_then(Value::as_object_mut) {
            if let Some(record) = functions.get_mut(&function.function) {
                if kind == "core" {
                    // Bound text uses the file's existing method ids. Only the counts change.
                    for (key, count) in [
                        ("arity", integers),
                        ("float_arity", vectors),
                        ("stack_arity", 0),
                    ] {
                        let mut bound = record["arity"]["floor"].clone();
                        bound["value"] = json!(count);
                        record[key] = json!({"floor": bound, "ceiling": bound});
                    }
                    record["nid"] = json!(function.function);
                }
            }
        }
        std::fs::write(&path, serde_json::to_vec(&doc).unwrap()).unwrap();
    }
    if prepopulate && integers + vectors != 0 {
        // Keep the review-2 coverage of an existing list alongside unnamed-export coverage.
        let params: Vec<_> = (0..vectors)
            .map(|_| json!({"type": "double"}))
            .chain((0..integers).map(|_| json!({"type": "int"})))
            .collect();
        let names = format!(
            "schema: \"orbatlas-names/1\"\nlibrary: \"{LIBRARY}\"\nfunctions:\n\
             - function: \"sceInventedFunction\"\n  params: {}\n",
            json!(params)
        );
        std::fs::create_dir_all(root.join("names")).unwrap();
        std::fs::write(root.join("names/libInvented.yaml"), names).unwrap();
    }
    let app = open();
    (scratch, app, function)
}

fn signature_proposal(
    app: &atlas_app::api::App,
    function: &FunctionId,
    params: &[(&str, &str)],
) -> batch::Proposal {
    let insns = instructions(&app.listing(app.revision(), function).unwrap());
    let mut value = sample(&insns);
    value["signature"]["value"]["parameter_types"] =
        json!(params.iter().map(|(_, ty)| ty).collect::<Vec<_>>());
    let template = value["parameters"][0].clone();
    value["parameters"] = json!(params
        .iter()
        .enumerate()
        .map(|(position, (name, ty))| {
            let mut param = template.clone();
            param["position"] = json!(position);
            param["name"]["value"] = json!(name);
            param["ty"]["value"] = json!(ty);
            param
        })
        .collect::<Vec<_>>());
    // Positions, not the model's array order, define the signature.
    value["parameters"].as_array_mut().unwrap().reverse();
    for key in ["locals", "internal_functions", "globals"] {
        value[key] = json!([]);
    }
    batch::convert(
        answer::parse(&value.to_string(), &insns).unwrap(),
        function,
        "invented/model",
        "libInvented.sprx",
    )
    .unwrap()
}

fn apply(
    app: &mut atlas_app::api::App,
    edit: atlas_api::Edit,
) -> Result<atlas_api::Applied, atlas_api::Refusal> {
    app.command(atlas_api::Command {
        against: app.revision(),
        edit,
    })
}

fn declared(app: &atlas_app::api::App, function: &FunctionId) -> atlas_api::Declaration {
    app.declaration(app.revision(), function).unwrap()
}

#[test]
fn mapped_parameter_type_passes_submission_with_unknown_type_control() {
    let (_scratch, mut app, function) = signature_fixture_with_params("mapped-type", 1, 0, false);
    let actual = context(&app, &function).unwrap();
    let raw = actual.c.lines[0]
        .tokens
        .iter()
        .find(|t| t.kind == atlas_api::TokenKind::Type)
        .unwrap();
    assert_eq!(
        raw.text, "xunknown4",
        "the pinned decompiler emitted this built-in"
    );
    let rendered = atlas_app::api::code::model_c_line(
        &atlas_api::CodeLine {
            tokens: vec![raw.clone()],
            calls: vec![],
            addresses: vec![],
        },
        &actual.types,
    );
    assert_eq!(rendered, "uint32_t");
    assert_ne!(
        rendered, raw.text,
        "control: copy the model-facing type, not the unsupported raw name"
    );
    let prompt = Prompt::new(&actual);
    assert!(prompt.function.contains("uint32_t param_1"));
    let proposal = signature_proposal(&app, &function, &[("value", &rendered)]);
    // Reasons must use the reading keys after these choices, as the real gate does.
    apply(&mut app, proposal.batch.clone()).unwrap();
    let ctx = context(&app, &function).unwrap();
    apply(&mut app, atlas_api::Edit::Undo).unwrap();
    let mut batch = proposal.batch;
    let atlas_api::Edit::Batch { edits } = &mut batch else {
        panic!("a batch")
    };
    let source = edits
        .iter()
        .find_map(|edit| match edit {
            atlas_api::Edit::Returns { source, .. } => Some(source.clone()),
            _ => None,
        })
        .unwrap();
    let mut keys: BTreeSet<_> = ctx
        .reading
        .items
        .iter()
        .filter(|i| !i.settled())
        .map(|i| i.key.clone())
        .collect();
    keys.extend(ctx.steps.iter().filter_map(|row| {
        let step: atlas_api::Step = serde_json::from_value(row["step"].clone()).unwrap();
        (step.form
            && step.state != atlas_api::StepState::Done
            && step.state != atlas_api::StepState::Waiting
            && !matches!(
                step.kind.as_str(),
                "name" | "arity" | "returns" | "param" | "ready"
            ))
        .then(|| atlas_api::words::step_key(&step))
    }));
    edits.extend(keys.into_iter().map(|item| atlas_api::Edit::ReadingOpen {
        function: function.clone(),
        item,
        reason: Some("Synthetic unresolved meaning".into()),
        source: source.clone(),
    }));
    let submit = |app: &mut atlas_app::api::App, batch| {
        app.submit_function(atlas_api::SubmitFunction {
            against: app.revision(),
            function: function.clone(),
            model: "invented/model".into(),
            batch,
        })
    };
    let mut unknown = batch.clone();
    let atlas_api::Edit::Batch { edits } = &mut unknown else {
        panic!("a batch")
    };
    for edit in edits {
        if let atlas_api::Edit::Param {
            part: atlas_api::Part::Type,
            text,
            ..
        } = edit
        {
            *text = "InventedUnknownType".into();
        }
    }
    let revision = app.revision();
    let refused = submit(&mut app, unknown).unwrap_err();
    let refusal = serde_json::to_string(&refused).unwrap();
    assert!(
        refusal.contains("argument 1") && refusal.contains("type"),
        "{refused:?}"
    );
    assert_eq!(
        app.revision(),
        revision,
        "control: unknown types remain refused atomically"
    );
    submit(&mut app, batch).expect("mapped C type passes the real submission gate");
    assert_eq!(
        declared(&app, &function).in_header.unwrap().c,
        "int sceInventedFunction(uint32_t value);"
    );
    assert!(atlas_app::api::function::integer_arity(&["InventedUnknownType".into()]).is_err());
}

#[test]
fn answer_accepts_instruction_whitespace_with_operand_and_interior_address_controls() {
    let (_scratch, mut app, function) = signature_fixture("instruction-spacing", 0, 0);
    let ctx = context(&app, &function).unwrap();
    let insns = instructions(&ctx.assembly);
    let printed = &atlas_app::reading::normalize_instruction(&insns[&0x1000]);
    let raw = ctx
        .assembly
        .lines
        .iter()
        .find(|line| line.address == Some(0x1000))
        .unwrap();
    let raw: String = raw
        .line
        .tokens
        .iter()
        .take(raw.note_at.unwrap_or(usize::MAX))
        .skip(1)
        .map(|t| t.text.as_str())
        .collect();
    assert_ne!(
        &raw, printed,
        "control: the fixture has multi-space alignment"
    );
    assert_eq!(printed, "mov eax, edi");
    let prompt = Prompt::new(&ctx);
    let shown: Value =
        serde_json::from_str(prompt.function.strip_prefix("FUNCTION_CONTEXT\n").unwrap()).unwrap();
    assert!(shown["assembly"]
        .as_str()
        .unwrap()
        .lines()
        .any(|line| line == format!("0x1000  {raw}")));

    let proposal = signature_proposal(&app, &function, &[]);
    let value = serde_json::to_value(&proposal.answer).unwrap();
    for quote in [printed.clone(), raw, " \t mov \t eax,  edi \n".into()] {
        let mut spaced = value.clone();
        spaced["signature"]["evidence"][0]["instruction"] = json!(quote);
        let parsed = answer::parse(&spaced.to_string(), &insns).unwrap();
        let proposal =
            batch::convert(parsed, &function, "invented/model", "libInvented.sprx").unwrap();
        apply(&mut app, proposal.batch).expect("whitespace-only differences pass the real gate");
        apply(&mut app, atlas_api::Edit::Undo).unwrap();
    }
    for (address, quote) in [(0x1000, "mov eax, esi"), (0x1001, "mov eax, edi")] {
        let mut broken = value.clone();
        broken["signature"]["evidence"][0] = json!({"address":address,"instruction":quote});
        let why = answer::parse(&broken.to_string(), &insns).unwrap_err();
        assert!(why.contains("answer.signature.evidence"), "{why}");
        assert!(why.contains("does not match"), "{why}");
    }
}

#[test]
fn converted_zero_parameter_batch_passes_the_real_gate_with_redundant_edit_control() {
    let (_scratch, mut app, function) = signature_fixture("zero-batch", 0, 0);
    let proposal = signature_proposal(&app, &function, &[]);
    let mut broken = proposal.batch.clone();
    let atlas_api::Edit::Batch { edits } = &mut broken else {
        panic!("a batch")
    };
    let arity = edits
        .iter()
        .position(|edit| matches!(edit, atlas_api::Edit::Arity { .. }))
        .unwrap();
    edits.insert(
        arity + 1,
        atlas_api::Edit::NoArguments {
            function: function.clone(),
        },
    );
    let before = declared(&app, &function);
    let revision = app.revision();
    let refused = apply(&mut app, broken).unwrap_err();
    assert!(
        refused.to_string().contains("declared (void) already"),
        "{refused}"
    );
    assert_eq!(
        app.revision(),
        revision,
        "control: refused batch rolls back"
    );
    assert_eq!(declared(&app, &function), before);

    apply(&mut app, proposal.batch).expect("zero arguments converted through the real gate");
    assert_eq!(
        declared(&app, &function).in_header.unwrap().c,
        "int sceInventedFunction(void);"
    );
    let saved = apply(&mut app, atlas_api::Edit::Save { confirmed: vec![] }).unwrap();
    assert!(saved.message.starts_with("saved"), "{}", saved.message);
}

#[test]
fn converted_mixed_parameter_batch_counts_integer_arguments_with_all_integer_control() {
    for (name, first_type, integers, vectors) in [
        ("mixed-batch", "double", 1, 1),
        ("qualified-mixed-batch", "const double", 1, 1),
        ("integer-batch", "int", 2, 0),
    ] {
        let (_scratch, mut app, function) = signature_fixture(name, integers, vectors);
        let proposal =
            signature_proposal(&app, &function, &[("scale", first_type), ("value", "int")]);
        if vectors != 0 {
            let mut broken = proposal.batch.clone();
            let atlas_api::Edit::Batch { edits } = &mut broken else {
                panic!("a batch")
            };
            let arity = edits
                .iter_mut()
                .find_map(|edit| match edit {
                    atlas_api::Edit::Arity { arity, .. } => Some(arity),
                    _ => None,
                })
                .unwrap();
            *arity = 2;
            let before = declared(&app, &function);
            let revision = app.revision();
            let refused = apply(&mut app, broken).unwrap_err();
            assert!(
                refused.to_string().contains("outside what is measured"),
                "{refused}"
            );
            assert_eq!(app.revision(), revision);
            assert_eq!(declared(&app, &function), before);
        }
        apply(&mut app, proposal.batch).expect("ABI-classified signature passes the real gate");
        assert_eq!(
            declared(&app, &function).in_header.unwrap().c,
            format!("int sceInventedFunction({first_type} scale, int value);")
        );
        let saved = apply(&mut app, atlas_api::Edit::Save { confirmed: vec![] }).unwrap();
        assert!(saved.message.starts_with("saved"), "{}", saved.message);
    }
}

#[test]
fn converted_batch_creates_parameters_on_an_unnamed_export_and_saves_them() {
    for (name, params, vectors) in [
        ("unnamed-integer", vec![("value", "int")], 0),
        (
            "unnamed-mixed",
            vec![("scale", "double"), ("value", "int")],
            1,
        ),
    ] {
        let (scratch, mut app, function) = signature_fixture_with_params(name, 1, vectors, false);
        let before = declared(&app, &function);
        assert!(before.in_header.is_none(), "the export starts unnamed");
        assert!(!scratch.0.join("project/names/libInvented.yaml").exists());
        let proposal = signature_proposal(&app, &function, &params);
        let insns = instructions(&app.listing(app.revision(), &function).unwrap());
        // This exact converted batch must fail with "no such parameter" if slot creation
        // is removed from Session::set_param (the mutation control run for this regression).
        apply(&mut app, proposal.batch.clone())
            .expect("newly named export gains its typed parameters");
        let expected = format!(
            "int sceInventedFunction({});",
            params
                .iter()
                .map(|(name, ty)| format!("{ty} {name}"))
                .collect::<Vec<_>>()
                .join(", ")
        );
        assert_eq!(declared(&app, &function).in_header.unwrap().c, expected);
        apply(&mut app, atlas_api::Edit::Undo).unwrap();
        assert_eq!(declared(&app, &function), before);

        // Control: a typed slot beyond the measured/chosen integer count is still refused,
        // including the name and all slots the batch added before reaching that edit.
        for (ty, message) in [
            ("int", "past what is measured"),
            ("double", "more-floats-than-the-ceiling"),
        ] {
            let mut broken = proposal.batch.clone();
            let atlas_api::Edit::Batch { edits } = &mut broken else {
                panic!("a batch")
            };
            edits.push(atlas_api::Edit::Param {
                function: function.clone(),
                index: params.len(),
                part: atlas_api::Part::Type,
                text: ty.into(),
                source: atlas_api::Source::ModelReading {
                    model: "invented/model".into(),
                    image: "libInvented.sprx".into(),
                    at: "0x1000".into(),
                    insn: insns[&0x1000].clone(),
                },
                also: vec![],
            });
            let revision = app.revision();
            let refused = apply(&mut app, broken).unwrap_err();
            assert!(refused.to_string().contains(message), "{refused}");
            assert_eq!(app.revision(), revision);
            assert_eq!(declared(&app, &function), before);
        }

        apply(&mut app, proposal.batch).expect("newly named export gains its typed parameters");
        let saved = apply(&mut app, atlas_api::Edit::Save { confirmed: vec![] }).unwrap();
        assert!(saved.message.starts_with("saved"), "{}", saved.message);

        // Read a fresh application from the saved project, without keeping the edited session.
        drop(app);
        let locator = atlas_app::commands::Locator {
            home: Some(scratch.0.join("home")),
            store_var: Some(scratch.0.join("store").into_os_string()),
        };
        let mut settings = atlas_app::settings::Settings::located().unwrap();
        settings.sce_symbols.dir = scratch.0.join("no-symbol-hints");
        let app = atlas_app::commands::project::open_read_only(
            &scratch.0.join("project"),
            &locator,
            Ok(settings),
        )
        .unwrap()
        .app;
        assert_eq!(declared(&app, &function).in_header.unwrap().c, expected);
    }
}

#[test]
fn description_opens_the_exact_queue_image_with_unavailable_image_controls() {
    let (scratch, locator, settings) = fixture("queue-image");
    let root = scratch.0.join("project");
    let id = atlas_api::ReviewFunctionId {
        platform: "ps4".into(),
        firmware: "11.00".into(),
        function: FunctionId::base(LIBRARY, NIDS[0]),
    };
    let before = snapshot(&scratch.0);
    let opened =
        atlas_app::commands::project::open_description(&root, &id, &locator, Ok(settings.clone()))
            .unwrap();
    assert_eq!(opened.app.submitted_function(&id.function).unwrap(), id);
    for (platform, firmware) in [("ps4", "99.99"), ("ps5", "1.00")] {
        let wrong = atlas_api::ReviewFunctionId {
            platform: platform.into(),
            firmware: firmware.into(),
            ..id.clone()
        };
        assert!(
            atlas_app::commands::project::open_description(
                &root,
                &wrong,
                &locator,
                Ok(settings.clone())
            )
            .is_err(),
            "control: do not fall back to the viewer's image"
        );
    }
    assert_eq!(snapshot(&scratch.0), before);
}
