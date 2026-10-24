// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-70, doc-5 §3.2–§3.4: the header block, one findings line in full, and the code's marks and
//! their findings linking each other. Each check
//! has a control; every one works on a project of its own, its measurements written for the tests
//! (support::ime, decision-22) and FreeBSD's descriptions generated from the pinned trees.

mod support;

use std::path::{Path, PathBuf};

use atlas_app::code::Code;
use atlas_app::workbench::{Shown, Workbench};
use atlas_app::{NamesPath, Session, Sourced};
use atlas_shared::nid;
use serde_json::json;

/// sceImeGetPanelSize: named in the synthetic names file, floor 3, three pointers.
const PANEL_SIZE: &str = "ziPDcIjO0Vk";

/// A scratch directory of its own, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "ps4-abi-session-evidence-{name}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(dir.join("names")).expect("mkdir");
        // The runs a names entry cites are found beside names/ (ps4-abi ABI-57): the one the tests cite.
        std::fs::create_dir_all(dir.join("hardware")).expect("mkdir");
        std::fs::write(
            dir.join("hardware/2026-09-24-orb93b.json"),
            json!({"schema": "ps4-abi-hw-run/1", "run": "2026-09-24-orb93b"}).to_string(),
        )
        .expect("write");
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// libSceIme with the synthetic names document over the measurement written for the tests, and
/// ps4libdoc's names when `external`.
fn ime(dir: &Path, external: bool) -> Session {
    support::ime::project(dir);
    let path = NamesPath::new(dir.join("names/libSceIme.yaml")).expect("a names path");
    let session = Session::open(path, &dir.join("measured/ps4/libSceIme"))
        .expect("opens")
        .with_tools(support::tools().clone());
    if external {
        session
            .with_external(&dir.join("external/ps4libdoc"))
            .expect("external/ps4libdoc reads")
    } else {
        session
    }
}

// --- AC2: the block the header carries --------------------------------------------------------------

/// FreeBSD's descriptions as `ps4-abi generate` loads them (ps4-abi decision-24), once: from
/// external/freebsd-man as `atlas-cli external-freebsd-man` writes it from the pinned trees.
fn docs() -> atlas_external::freebsd_doc::Docs {
    static DOCS: std::sync::OnceLock<atlas_external::freebsd_doc::Docs> =
        std::sync::OnceLock::new();
    DOCS.get_or_init(|| {
        atlas_external::freebsd_doc::Docs::load(&support::settings().trees, support::freebsd_man())
            .expect("the pinned trees and external/freebsd-man")
    })
    .clone()
}

/// The generated header for `library` from the scratch names directory, as `ps4-abi generate`
/// writes it with ps4libdoc's names and FreeBSD's descriptions.
fn header(dir: &Path, library: &str) -> String {
    let ps4libdoc = dir.join("external/ps4libdoc");
    let files = atlas_generate::generate::generate_with(
        &dir.join("names"),
        &dir.join("measured/ps4"),
        Some(&ps4libdoc),
        Some(&docs()),
        support::tools().headers(),
        &[library.to_string()],
    )
    .expect("generates");
    files[&format!("{library}.h")].clone()
}

/// The block of sceImeGetPanelSize, named in names/, and of a function declared from measurement
/// alone is the block `ps4-abi generate` writes for it, line for line, provenance first. The control:
/// after an edit, the block is the regenerated header's and the old one is in neither; a function
/// the header does not declare has why and no block.
#[test]
fn the_block_is_exactly_the_one_the_generated_header_carries() {
    let dir = Scratch::new("block");
    let mut wb = Workbench::new(ime(&dir.0, true).with_docs(Ok(docs())));
    // A person's doc (ps4-abi decision-24), so the block carries a /** */ block too.
    wb.session
        .set_doc(PANEL_SIZE, None, "Writes the panel's size.")
        .expect("a doc");
    wb.session
        .set_source(
            PANEL_SIZE,
            Sourced::Function,
            json!({"for": ["doc"], "kind": "console-run", "run": "2026-09-24-orb93b"}),
        )
        .expect("sourced");
    wb.session.save().expect("saves");
    assert!(
        wb.marks().faults.is_empty(),
        "the synthetic file is consistent"
    );
    let generated = header(&dir.0, "libSceIme");

    let block = wb.header_block(PANEL_SIZE);
    // ATL-34: the header carries a link to the evidence, not the evidence.
    assert_eq!(
        Some("/* evidence: orbkit.dev/libSceIme/sceImeGetPanelSize.html#evidence */"),
        block.first().map(String::as_str),
        "{block:?}"
    );
    assert!(
        !block.iter().any(|l| l.contains("method")),
        "no provenance comment: {block:?}"
    );
    assert!(
        generated.contains(&format!("\n{}\n", block.join("\n"))),
        "the block is not the header's:\n{}\n--- header:\n{generated}",
        block.join("\n")
    );
    // Its three pointers rest on a floor alone, so it is pending (ps4-abi ABI-97, option D): the block is
    // the header's `()` pair, with the list the names file proposes above it.
    assert_eq!(
        Some("#endif"),
        block.last().map(String::as_str),
        "{block:?}"
    );
    assert!(
        block
            .iter()
            .any(|l| l.starts_with("int32_t sceImeGetPanelSize();")),
        "{block:?}"
    );
    let manual = wb
        .session
        .manual_page(PANEL_SIZE)
        .expect("a page")
        .replace('\n', " ");
    assert!(
        manual.contains("PENDING, waiting for exact arity"),
        "the evidence: {manual}"
    );
    assert!(
        block
            .iter()
            .any(|l| l == " * @brief Writes the panel's size."),
        "the doc block: {block:?}"
    );

    // FreeBSD's description (ps4-abi decision-24): sceKernelMunmap, with the same descriptions the
    // generator reads. The control: a session without them says so, and its block is not the
    // header's.
    support::ime::kernel_munmap(&dir.0);
    support::ime::keyboard(&dir.0, false);
    let kernel_header = header(&dir.0, "libkernel");
    let kernel = |with_docs: bool| {
        let session = Session::open(
            NamesPath::new(dir.0.join("names/libkernel.yaml")).expect("a names path"),
            &dir.0.join("measured/ps4/libkernel"),
        )
        .expect("opens")
        .with_tools(support::tools().clone())
        .with_external(&dir.0.join("external/ps4libdoc"))
        .expect("external/ps4libdoc reads");
        let wb = Workbench::new(if with_docs {
            session.with_docs(Ok(docs()))
        } else {
            session
        });
        wb.header_block(&nid("sceKernelMunmap"))
    };
    let block = kernel(true);
    assert!(
        block
            .iter()
            .any(|l| l.starts_with(" * FreeBSD munmap(2) at 5ed7eb0d97ba")),
        "{block:?}"
    );
    assert!(
        kernel_header.contains(&format!("\n{}\n", block.join("\n"))),
        "the block is not the header's:\n{}",
        block.join("\n")
    );
    let block = kernel(false);
    assert!(block[0].contains("were not loaded"), "{block:?}");
    let from = block
        .iter()
        .position(|l| l.starts_with("/* evidence: orbkit.dev/libkernel/sceKernelMunmap.html"))
        .expect("the evidence link");
    assert!(!block.iter().any(|l| l == "/**"));
    assert!(!kernel_header.contains(&format!("\n{}\n", block[from..].join("\n"))));

    // A function no names entry declares, declared from its measurement alone (ps4-abi decision-14): in
    // libSceKeyboard, which nothing names.
    let keyboard = header(&dir.0, "libSceKeyboard");
    let other = Workbench::new(
        Session::open(
            NamesPath::new(dir.0.join("names/libSceKeyboard.yaml")).expect("a names path"),
            &dir.0.join("measured/ps4/libSceKeyboard"),
        )
        .expect("opens")
        .with_tools(support::tools().clone())
        .with_external(&dir.0.join("external/ps4libdoc"))
        .expect("external/ps4libdoc reads")
        .with_docs(Ok(docs())),
    );
    let section = &keyboard[keyboard
        .find("functions declared from measurement alone")
        .expect("the section")..];
    let alone = section
        .lines()
        .find_map(|l| {
            let name = l
                .strip_prefix("/* evidence: orbkit.dev/libSceKeyboard/")?
                .strip_suffix(".html#evidence */")?;
            Some(nid(name))
        })
        .expect("the header declares one function from measurement alone");
    let block = other.header_block(&alone);
    assert!(
        block[0].starts_with("/* evidence: orbkit.dev/libSceKeyboard/"),
        "{block:?}"
    );
    let manual = other.session.manual_page(&alone).expect("a page");
    assert!(
        manual.contains("DECLARED FROM MEASUREMENT ALONE"),
        "the evidence: {manual}"
    );
    assert!(keyboard.contains(&format!("\n{}\n", block.join("\n"))));

    // Control: an edit changes the block, which is then the regenerated header's, and the old
    // block is in neither.
    let before = wb.header_block(&nid("sceImeOpen"));
    let open = nid("sceImeOpen");
    wb.session
        .set_doc(&open, None, "Opens the IME.")
        .expect("a doc");
    wb.session
        .set_source(
            &open,
            Sourced::Function,
            json!({"for": ["doc"], "kind": "console-run", "run": "2026-09-24-orb93b"}),
        )
        .expect("sourced");
    let after = wb.header_block(&open);
    assert_ne!(before, after);
    wb.session.save().expect("saves");
    let regenerated = header(&dir.0, "libSceIme");
    assert!(regenerated.contains(&format!("\n{}\n", after.join("\n"))));
    assert!(!regenerated.contains(&format!("\n{}\n", before.join("\n"))));
    assert!(generated.contains(&format!("\n{}\n", before.join("\n"))));

    // Control: a function the header does not declare — libc's, with no sce prefix.
    let undeclared = wb
        .marks()
        .rows
        .iter()
        .find(|r| r.name.is_none() && wb.session.declaration(&r.nid).is_err())
        .map(|r| r.nid.clone())
        .expect("a function the header does not declare");
    let why = wb.header_block(&undeclared);
    assert!(
        why[0].starts_with("○ the header carries no block"),
        "{why:?}"
    );
    assert!(!regenerated.contains(&format!("NID {undeclared}.")));
}

// --- AC3: one findings line in full; a code mark and its finding select each other -----------------

/// One findings line in full: its fact, assumption, method and task. The control: the arity line's
/// text has no variadic method and not the whole evidence's first line; the next line's has the
/// variadic method and not the arity's; the whole evidence has the NID and the address.
#[test]
fn a_findings_line_in_full_has_its_assumption_method_and_task() {
    let dir = Scratch::new("one");
    let wb = Workbench::new(ime(&dir.0, false));
    let findings = wb.findings(PANEL_SIZE);
    assert_eq!("arity", findings[0].label);
    assert_eq!("floor 3 .. no ceiling", findings[0].text);
    let text = findings[0].detail().join("\n");
    assert!(text.starts_with("arity — floor 3"), "{text}");
    assert!(text.contains("arity floor 3 — the callee itself"), "{text}");
    assert!(
        text.contains("assumes: the run followed one path"),
        "{text}"
    );
    assert!(
        text.contains("method: sigprobe run of the callee: the highest integer argument"),
        "{text}"
    );
    assert!(text.contains("task: ABI-1"), "{text}");
    assert!(!text.contains("prologue read"), "{text}");
    assert!(!text.contains("NID ziPDcIjO0Vk at 0x18a0"), "{text}");

    assert_eq!(
        ("variadic", "no (prologue)"),
        (findings[1].label.as_str(), findings[1].text.as_str())
    );
    let variadic = findings[1].detail().join("\n");
    assert!(variadic.contains("method: prologue read"), "{variadic}");
    assert!(variadic.contains("task: ABI-6"), "{variadic}");
    assert!(!variadic.contains("highest integer argument"), "{variadic}");

    let whole = wb.session.function_evidence(PANEL_SIZE).join("\n");
    assert!(whole.contains("NID ziPDcIjO0Vk at 0x18a0"), "{whole}");
}

/// tiny.c's module in a module cache, measured from there, the code looked for there.
fn tiny(dir: &Path) -> Workbench {
    let module = support::sce_module::build(&dir.join("build"), &[]).expect("tiny.c builds");
    let cache = dir.join("ps4/firmware");
    let placed = cache.join("1.00/system/common/lib/libSceTiny.sprx");
    std::fs::create_dir_all(placed.parent().expect("a parent")).expect("mkdir");
    std::fs::copy(&module, &placed).expect("placed");
    let options = atlas_measure::ingest::Options {
        library: "libSceTiny".into(),
        ..Default::default()
    };
    let measured = atlas_measure::ingest::ingest(&placed, &options).expect("ingests");
    let path = NamesPath::new(dir.join("names/libSceTiny.yaml")).expect("a names path");
    let session = Session::from_parts(path, measured, None)
        .expect("opens")
        .with_tools(support::tools().clone());
    let code = Code::open(dir, session.measured());
    Workbench::new(session).with_code(code)
}

/// In sceTinyPassesSecond's code, the call that passes its second argument on is marked; its line
/// links the finding of that flow, whose detail has the flows' method. The other way, that
/// finding's next address is the call's line. The control: a line with no mark links no finding,
/// and a finding with no address leads to no line.
#[test]
fn a_code_mark_and_its_finding_link_each_other() {
    let dir = Scratch::new("link");
    let mut wb = tiny(&dir.0);
    let passes = nid("sceTinyPassesSecond");
    let shown = wb.shown("libSceTiny", &passes).expect("shown");
    assert_eq!(Shown::Export(passes.clone()), shown);
    let lines = wb.code_lines(&shown).expect("the image was found");
    let findings = wb.findings(&passes);
    let flow = findings
        .iter()
        .position(|f| {
            f.label == "flow"
                && f.text
                    .contains(&format!("#1 → {}#0", nid("sceTinyTakesPath")))
        })
        .unwrap_or_else(|| panic!("a flow of the second argument: {findings:?}"));
    let at = findings[flow].at[0];
    let call = lines
        .iter()
        .position(|l| l.address == Some(at))
        .expect("the call is listed");

    // The code links the finding.
    let unmarked = atlas_app::findings::addresses(&lines)
        .iter()
        .position(|a| a.is_none_or(|a| findings.iter().all(|f| !f.at.contains(&a))))
        .expect("a line no finding was seen at");
    assert!(unmarked < call, "the label comes first");
    assert!(
        atlas_app::findings::linked(&lines, unmarked, &findings).is_empty(),
        "the control: nothing linked"
    );
    let linked = atlas_app::findings::linked(&lines, call, &findings);
    assert!(linked.contains(&flow), "{linked:?}");
    assert!(linked.iter().all(|i| findings[*i].at.contains(&at)));
    assert!(findings[flow].text.contains(&nid("sceTinyTakesPath")));
    let text = findings[flow].detail().join("\n");
    assert!(text.contains(&format!("seen at {at:#x}")), "{text}");
    assert!(text.contains("task: ABI-53"), "{text}");

    // The finding leads to the code: the arity line, which has no address, nowhere; the flow to
    // its call.
    assert!(findings[0].at.is_empty());
    assert_eq!(None, findings[0].next_address(lines[0].address));
    let next = findings[flow]
        .next_address(lines[0].address)
        .expect("an address");
    let line = lines
        .iter()
        .position(|l| l.address == Some(next))
        .expect("listed");
    assert_eq!(call, line);
    assert!(
        lines[call].text().contains("call"),
        "{}",
        lines[call].text()
    );
}

// --- The callers' use of the result (ps4-abi ABI-28), over caller corpora ------------------------

/// A caller corpus `id` of libSceIme WRITTEN FOR THE TESTS under `dir`'s measured/callers: the
/// sites calling sceImeGetPanelSize, each with its first use of the result, and the summary
/// atlas-measure would count from them.
fn corpus(dir: &Path, id: &str, uses: &[(&str, serde_json::Value)]) {
    let mut reads = serde_json::Map::new();
    let (mut sign, mut overwritten) = (0, 0);
    for (_, u) in uses {
        if u["by"] == "read" {
            let k = reads.entry(u["bits"].to_string()).or_insert(json!(0));
            *k = json!(k.as_u64().unwrap_or(0) + 1);
            sign += u64::from(u["extend"] == "sign");
        } else {
            overwritten += 1;
        }
    }
    let doc = json!({
        "schema": "ps4-abi-callers/2",
        "library": "libSceIme",
        "corpus": {"id": id},
        "callee": {"image_sha256": "1e".repeat(32)},
        "functions": {PANEL_SIZE: {
            "callers": uses.iter().map(|(site, u)| json!({
                "id": site, "image_sha256": "4b".repeat(32), "result_use": u})).collect::<Vec<_>>(),
            "return_use": {"sites": uses.len(), "reads": reads, "address": 0,
                "sign_extended": sign, "zero_extended": 0, "overwritten": overwritten,
                "returned": 0, "call_before": 0,
                "source": format!("{} call site(s) of {id}, written for the tests", uses.len()),
                "method": "written for the tests",
                "assumes": "⚠ a read never gives the return's type (written for the tests)",
                "task": "ABI-28"},
        }},
    });
    let out = dir.join(format!("measured/ps4/callers/{id}/libSceIme"));
    write_corpus(&out, &doc);
}

/// The owner's 2026-10-13 bug: the returns step's evidence counts the callers' use of the result
/// in every corpus, each corpus's summary once, with the sites it counted. The controls: the
/// overlaid record carries the first corpus's summary, which is not counted again as the system
/// modules'; with no corpus, no set shows a use.
#[test]
fn the_callers_use_of_the_result_is_counted_in_every_corpus() {
    use atlas_api::Fact;
    let read = |at: &str, bits: u64, extend: Option<&str>| json!({"by": "read", "at": at, "bits": bits, "extend": extend, "address": false});
    let dir = Scratch::new("result-use");
    support::ime::project(&dir.0);
    corpus(
        &dir.0,
        "cusa-01234",
        &[("eboot.bin:fn_1000:0x1024", read("0x1029", 32, None))],
    );
    corpus(
        &dir.0,
        "cusa-05678",
        &[
            ("eboot.bin:fn_2000:0x2040", read("0x2045", 8, Some("sign"))),
            (
                "eboot.bin:fn_3000:0x3010",
                json!({"by": "overwritten", "at": "0x3015"}),
            ),
        ],
    );
    let path = NamesPath::new(dir.0.join("names/libSceIme.yaml")).expect("a names path");
    let session = Session::open(path, &dir.0.join("measured/ps4/libSceIme")).expect("opens");
    assert!(
        session.record(PANEL_SIZE)["return_use"].is_object(),
        "the overlay lays the first corpus's summary over the record"
    );
    let uses = atlas_app::result_use::of(&session, PANEL_SIZE);
    let corpora: Vec<(&str, usize)> = uses
        .groups
        .iter()
        .map(|g| (g.corpus.as_str(), g.sites.len()))
        .collect();
    assert_eq!(vec![("cusa-01234", 1), ("cusa-05678", 2)], corpora);
    assert_eq!(
        Fact::ResultUse {
            sites: 3,
            corpora: vec!["cusa-01234".into(), "cusa-05678".into()],
            reads: vec![(32, 1), (8, 1)],
            sign_extended: 1,
            zero_extended: 0,
            address: 0,
            overwritten: 1,
            returned: 0,
            call_before: 0,
        },
        uses.fact()
    );

    // Control: no corpus, no use shown.
    let bare = Scratch::new("result-use-none");
    let session = ime(&bare.0, false);
    let uses = atlas_app::result_use::of(&session, PANEL_SIZE);
    assert!(uses.groups.is_empty(), "{uses:?}");
    assert!(matches!(uses.fact(), Fact::ResultUse { sites: 0, .. }));
}

/// ATL-86: the values the result takes, each with where it is seen: the constants the code's ways
/// out leave at the instructions that set them, the ways out that leave none counted by why, and
/// each corpus's compares at the compare in its caller. The controls: with neither read, no
/// value is shown; a site that compares nothing adds a site and no value.
#[test]
fn the_values_the_result_takes_are_shown_where_each_is_seen() {
    use atlas_api::{Fact, NoValue, Where};
    let dir = Scratch::new("result-values");
    support::ime::project(&dir.0);
    let file = dir.0.join("measured/ps4/libSceIme");
    let mut doc: serde_json::Value = crate::support::ime::read_doc(&file);
    doc["functions"][PANEL_SIZE]["returned_values"] = json!({
        "exits": [
            {"at": "0x2650", "in": "0x2370", "value": "0x1", "signed": 1, "bits": 32,
             "set_at": "0x2646"},
            {"at": "0x2660", "in": "0x2370", "value": "0x1", "signed": 1, "bits": 32,
             "set_at": "0x2656"},
            {"at": "0x2670", "in": "0x2370", "value": "0x0", "signed": 0, "bits": 32,
             "set_at": "0x2668"},
            {"at": "0x2680", "in": "0x2370", "none": "call", "set_at": "0x2678"},
        ],
        "method": "written for the tests", "assumes": "written for the tests", "task": "ATL-86",
    });
    crate::support::ime::write_doc(&file, &doc);
    let compares = |value: &str, signed: i64| {
        json!({"compared": [{"at": "0x1029", "register": "rax", "bits": 32, "value": value,
            "signed": signed, "offset": "0x0",
            "jump": {"at": "0x102c", "condition": "je", "target": "0x1020"}}],
            "ends": [{"end": "call", "at": "0x1024"}], "complete": true})
    };
    let corpus_with = |id: &str, sites: serde_json::Value| {
        let doc = json!({
            "schema": "ps4-abi-callers/2", "library": "libSceIme", "corpus": {"id": id},
            "callee": {"image_sha256": "1e".repeat(32)},
            "functions": {PANEL_SIZE: {
                "callers": sites,
                "result_compares": {"sites": 2, "unread": 0, "compared": 1, "switch": 0,
                    "incomplete": 0, "values": [{"value": "0x1", "signed": 1, "bits": 32, "sites": 1}],
                    "source": "written for the tests", "method": "written for the tests",
                    "assumes": "written for the tests", "task": "ATL-86"},
            }},
        });
        let out = dir.0.join(format!("measured/ps4/callers/{id}/libSceIme"));
        write_corpus(&out, &doc);
    };
    corpus_with(
        "cusa-01234",
        json!([
            {"id": "eboot.bin:fn_1000:0x1024", "image_sha256": "4b".repeat(32),
             "result_compared": compares("0x1", 1)},
            {"id": "eboot.bin:fn_2000:0x2040", "image_sha256": "4b".repeat(32),
             "result_compared": {"compared": [], "ends": [{"end": "overwritten", "at": "0x2048"}],
                                 "complete": true}},
        ]),
    );
    let path = NamesPath::new(dir.0.join("names/libSceIme.yaml")).expect("a names path");
    let session = Session::open(path, &file).expect("opens");
    let values = atlas_app::result_values::of(&session, PANEL_SIZE);
    let site = |corpus: &str, id: &str, _: &str, address: u64| {
        let (module, rest) = id.split_once(':')?;
        Some(Where::Site {
            module: module.into(),
            function: rest.split(':').next()?.into(),
            address,
            corpus: Some(corpus.into()),
            opens: None,
        })
    };
    let Fact::ResultValues {
        returned,
        unsettled,
        compared,
        sites,
        corpora,
    } = values.fact(&site)
    else {
        panic!("a ResultValues fact");
    };
    let module = values.module.clone();
    let code = |address| Where::Code {
        module: module.clone(),
        address,
    };
    assert_eq!(
        vec![
            (0, vec![code(0x2668)]),
            (1, vec![code(0x2646), code(0x2656)])
        ],
        returned
            .iter()
            .map(|v| (v.value, v.at.clone()))
            .collect::<Vec<_>>()
    );
    assert_eq!(vec![(NoValue::Call, 1)], unsettled);
    assert_eq!(2, sites);
    assert_eq!(vec!["cusa-01234".to_string()], corpora);
    assert_eq!(1, compared.len());
    assert_eq!(1, compared[0].value);
    assert_eq!(
        vec![Where::Site {
            module: "eboot.bin".into(),
            function: "fn_1000".into(),
            address: 0x1029,
            corpus: Some("cusa-01234".into()),
            opens: None,
        }],
        compared[0].at
    );

    // Control: nothing read, nothing shown.
    let bare = Scratch::new("result-values-none");
    let session = ime(&bare.0, false);
    let values = atlas_app::result_values::of(&session, PANEL_SIZE);
    assert!(
        values.groups.is_empty() && values.returned.is_none(),
        "{values:?}"
    );
    assert!(matches!(
        values.fact(&site),
        Fact::ResultValues { sites: 0, ref returned, ref compared, .. }
            if returned.is_empty() && compared.is_empty()
    ));
}

/// `doc`, what a corpus shows, written as its files into `dir` (decision-26), at a digest no
/// code makes.
fn write_corpus(dir: &Path, doc: &serde_json::Value) {
    let mut doc = doc.clone();
    doc["schema"] = atlas_format::schema::CALLERS.into();
    atlas_format::layout::write(
        dir,
        &doc,
        atlas_format::layout::Family::Corpus,
        &atlas_format::layout::unmeasured,
        None,
    )
    .unwrap_or_else(|e| panic!("{e}"));
}

/// The queue carries the first check's facts and precise fallback, with no counts read from prose.
#[test]
fn queue_conflicts_carry_argument_counts_and_precise_fallbacks() {
    use atlas_api::{ArgumentBound, ArgumentClass, Atlas, ListQuery};
    let dir = Scratch::new("queue-conflict-facts");
    drop(ime(&dir.0, false));
    let path = dir.0.join("names/libSceIme.yaml");
    let original = std::fs::read_to_string(&path).unwrap();
    let reduced = original
        .lines()
        .filter(|line| !line.contains("\"name\": \"height\""))
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(&path, &reduced).unwrap();
    let open = || {
        let inputs =
            atlas_app::launch::Inputs::new(dir.0.clone(), dir.0.join("store"), support::settings());
        atlas_app::api::App::open(inputs, None, "libSceIme", "synthetic").unwrap()
    };
    let list = |app: &atlas_app::api::App| {
        app.function_list(app.revision(), &ListQuery::of("libSceIme"))
            .unwrap()
    };
    let row = |list: atlas_api::FunctionList| {
        list.groups
            .into_iter()
            .flat_map(|g| g.rows)
            .find(|r| r.function.function == PANEL_SIZE)
            .unwrap()
    };
    let app = open();
    let conflict = row(list(&app)).conflict.expect("count conflict");
    assert_eq!(conflict.code, "fewer-than-the-floor");
    let counts = conflict.arguments.expect("typed count");
    assert_eq!(
        (counts.class, counts.entered, counts.measured, counts.bound),
        (ArgumentClass::Integer, 2, 3, ArgumentBound::Minimum)
    );
    let session = Session::open(
        NamesPath::new(path.clone()).unwrap(),
        &dir.0.join("measured/ps4/libSceIme"),
    )
    .unwrap()
    .with_tools(support::tools().clone());
    let fault = session
        .faults()
        .into_iter()
        .find(|f| f.code == conflict.code)
        .expect("same checker fault");
    assert_eq!(conflict.precise, fault.message);
    // Control: the complete list removes the conflict.
    std::fs::write(&path, &original).unwrap();
    assert!(row(list(&open())).conflict.is_none());
    // Another checker fault keeps the exact diagnostic and its code, without fabricated counts.
    let mut doc = atlas_choices::names::read(&original).unwrap();
    let entry = doc["functions"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|e| e["function"] == "sceImeGetPanelSize")
        .unwrap();
    entry["returns"] = json!("uint64_t");
    std::fs::write(&path, atlas_choices::names::write(&doc, "")).unwrap();
    let fallback = row(list(&open())).conflict.expect("return-width conflict");
    assert_eq!(fallback.code, "returns-not-the-measured-width");
    assert!(fallback.arguments.is_none());
    let session = Session::open(
        NamesPath::new(path.clone()).unwrap(),
        &dir.0.join("measured/ps4/libSceIme"),
    )
    .unwrap()
    .with_tools(support::tools().clone());
    assert_eq!(
        fallback.precise,
        session
            .faults()
            .iter()
            .find(|f| f.code == fallback.code)
            .unwrap()
            .message
    );
}
