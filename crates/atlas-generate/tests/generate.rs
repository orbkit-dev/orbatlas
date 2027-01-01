// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The generated headers: that they are current, that they compile alone, that they claim exactly
//! what was measured — and that a wrong number fails the build on its own assertion. ps4-abi ABI-4, ported
//! in ps4-abi ABI-15; the names are the Python's.
//!
//! ⚠ The negative control is the point of the file: the compile is required to fail **with the
//! message of the constant that was perturbed**, matched as a string. orbsdk's first perturbation
//! controls failed on an unrelated `#ifdef` guard and were reported as working.

mod ime;
mod kernel;
mod support;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use atlas_choices::names::read;
use atlas_generate::generate::{generate, libraries, Refused};
use serde_json::{json, Map, Value};

const STRUCT: &str = "libSceIme:WmYDzdC4EHI:arg0";

fn root() -> PathBuf {
    support::root().to_path_buf()
}

fn include() -> PathBuf {
    root().join("include/orbis")
}

/// libSceIme's header from the test names document (tests/synthetic/libSceIme.names.yaml), whose
/// names and fields these tests are about. The committed header is held to the generator by
/// `test_include_is_exactly_what_the_generator_writes_now`.
fn header() -> String {
    atlas_generate::generate::header_text(
        "libSceIme",
        &measured_doc(),
        &names_doc(),
        "names/libSceIme.yaml",
        "measured/libSceIme.json",
        &Default::default(),
        support::pinned().headers(),
    )
    .expect("the test names document generates")
}

/// `fields`, each given a source of the right shape and no truth (ps4-abi decision-18).
fn sourced_fields(fields: Value) -> Value {
    let mut fields = fields;
    for f in fields.as_array_mut().into_iter().flatten() {
        f["sources"] = json!([{"for": ["name", "type"], "kind": "reading",
                                "image": "libSceIme.sprx", "at": "0x0"}]);
    }
    fields
}

/// The LLVM pins.toml pins (`cargo xtask bootstrap` fetches it). ⚠ Missing it is a failure, never a skip: a compile
/// check that silently does not run is the kind of check this repository exists to avoid.
fn clang(cxx: bool) -> PathBuf {
    let name = if cxx { "clang++" } else { "clang" };
    let bin = support::pinned().bin.clone();
    assert!(
        bin.join(name).is_file(),
        "no {name} in {}: run `cargo xtask bootstrap`",
        bin.display()
    );
    bin.join(name)
}

/// The console's target, as orbsdk compiles for it (ps4-abi ABI-106). ⚠ The headers are compiled for this
/// and nothing else: the host is not a consumer, and a pass there can hide a size, an alignment or a
/// builtin type the console build sees differently.
const TARGET: &str = "x86_64-unknown-freebsd11";

/// `source`, written as `name` in a scratch directory, compiled with the pinned clang for [`TARGET`]
/// against FreeBSD 11's pinned headers and nothing of the host's, with `include_dir` on the path.
/// `args` come before the file. ⚠ A missing clang or FreeBSD 11 tree fails, never skips.
fn compile_for_the_console(
    include_dir: &Path,
    name: &str,
    source: &str,
    cxx: bool,
    args: &[&str],
) -> Output {
    let clang = clang(cxx);
    let tree = atlas_testkit::pins::trees::<atlas_external::Tree>()
        .into_iter()
        .find(|t| t.name == "11")
        .expect("pins.toml pins FreeBSD 11, the console's");
    let dir = tree.dir.clone();
    assert!(
        dir.is_dir(),
        "{}: run `cargo xtask bootstrap`",
        dir.display()
    );
    let resource = Command::new(&clang)
        .arg("-print-resource-dir")
        .output()
        .expect("the compiler runs");
    let resource = PathBuf::from(String::from_utf8_lossy(&resource.stdout).trim());
    let scratch = Scratch::new("compile");
    atlas_external::freebsd_layout::sysroot(&dir, &scratch.0.join("usr/include"))
        .expect("a sysroot");
    let file = scratch.0.join(name);
    std::fs::write(&file, source).expect("write");
    Command::new(&clang)
        .arg(format!("--target={TARGET}"))
        .arg(if cxx { "-std=c++17" } else { "-std=c11" })
        .arg("--sysroot")
        .arg(&scratch.0)
        .arg("-nostdinc")
        .args(cxx.then_some("-nostdinc++"))
        .arg("-isystem")
        .arg(resource.join("include"))
        .arg("-isystem")
        .arg(scratch.0.join("usr/include"))
        .arg("-isystem")
        .arg(dir.join("include"))
        .arg("-I")
        .arg(include_dir)
        .args(args)
        .arg(&file)
        .output()
        .expect("the compiler runs")
}

/// The warnings every header is held to.
const STRICT: &[&str] = &["-Wall", "-Wextra", "-Werror", "-pedantic", "-fsyntax-only"];

/// One translation unit that includes `headers` and nothing else, compiled for the console.
fn compile_headers(include_dir: &Path, headers: &[String], cxx: bool) -> Output {
    let mut source = String::new();
    for h in headers {
        source.push_str(&format!("#include <orbis/{h}>\n"));
    }
    // One declaration after the include: a header of macros alone is an empty translation unit,
    // which -pedantic rejects for the translation unit, not for the header.
    source.push_str("typedef int orbis_translation_unit;\n");
    let name = if cxx { "only.cc" } else { "only.c" };
    compile_for_the_console(include_dir, name, &source, cxx, STRICT)
}

/// One translation unit that includes nothing but this header.
fn compile_header(include_dir: &Path, header: &str, cxx: bool) -> Output {
    compile_headers(include_dir, &[header.to_string()], cxx)
}

struct Scratch(atlas_testkit::temp::TempDir);

impl Scratch {
    fn new(_name: &str) -> Self {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        Scratch(dir)
    }
}

/// The measurement of libSceIme written for the tests (tests/ime: atlas-testkit's synthetic
/// libSceIme.measured.json, the facts the test names document's notes state, every address and
/// sha256 invented), floors alone, as libSceIme's measurement bounds none of the named lists.
fn floors_doc() -> Value {
    ime::measured()
}

/// [`floors_doc`] with the bounds the test names document's fixed lists need laid over it: each
/// named function's integer ceiling at its floor, and its float and stack ceilings at 0. The floors
/// alone bound none of them, so their lists are not exact (ps4-abi ABI-97).
fn measured_doc() -> Value {
    let mut doc = floors_doc();
    for nid in ["WmYDzdC4EHI", "RPydv-Jr1bc", "ziPDcIjO0Vk"] {
        let record = &mut doc["functions"][nid];
        let bound = |value: Value| {
            json!({"value": value, "callers": ["test.sprx:fn_0:0x0"],
                   "source": "a ceiling written for a test", "assumes": "nothing: a test wrote it",
                   "method": "written by hand", "task": "ABI-97"})
        };
        record["arity"]["ceiling"] = bound(record["arity"]["floor"]["value"].clone());
        record["float_arity"] = json!({"ceiling": bound(json!(0))});
        record["stack_arity"] = json!({"ceiling": bound(json!(0))});
    }
    doc
}

fn names_doc() -> Map<String, Value> {
    let text = std::fs::read_to_string(atlas_testkit::synthetic("libSceIme.names.yaml"))
        .expect("the test names document");
    read(&text).expect("reads")
}

/// A names document back out in the file's own format — enough of a writer for a test to perturb a
/// file and hand it to the real reader.
fn write_names(path: &Path, doc: &Map<String, Value>) {
    let mut lines = vec![
        format!("schema: {}", doc["schema"]),
        format!("library: {}", doc["library"]),
    ];
    for (section, key) in [("functions", "function"), ("structures", "structure")] {
        let Some(entries) = doc
            .get(section)
            .and_then(Value::as_array)
            .filter(|e| !e.is_empty())
        else {
            continue;
        };
        lines.push(format!("{section}:"));
        for entry in entries {
            lines.push(format!("- {key}: {}", entry[key]));
            for (name, value) in entry.as_object().expect("an entry") {
                if name == key {
                    continue;
                }
                match value {
                    // Several measured keys are one line (ps4-abi decision-22).
                    Value::Array(_) if name == "measured" => {
                        lines.push(format!("  {name}: {value}"));
                    }
                    Value::Array(items) => {
                        lines.push(format!("  {name}:"));
                        lines.extend(items.iter().map(|i| format!("  - {i}")));
                    }
                    other => lines.push(format!("  {name}: {other}")),
                }
            }
        }
    }
    std::fs::write(path, lines.join("\n") + "\n").expect("write");
}

/// The generator over a scratch copy of the two trees, optionally perturbed. The headers are
/// written to `<scratch>/include/orbis`.
fn generated(
    names: Option<&Map<String, Value>>,
    measured: Option<&Value>,
) -> (Result<(), Refused>, Scratch) {
    let scratch = Scratch::new("tree");
    let names_dir = scratch.0.join("names");
    let measured_dir = scratch.0.join("measured/ps4");
    std::fs::create_dir_all(&names_dir).expect("mkdir");
    std::fs::create_dir_all(&measured_dir).expect("mkdir");
    write_names(
        &names_dir.join("libSceIme.yaml"),
        names.unwrap_or(&names_doc()),
    );
    support::write_library(&measured_dir, measured.unwrap_or(&measured_doc()));
    let result = generate(
        &names_dir,
        &measured_dir,
        &["libSceIme".to_string()],
        support::pinned().headers(),
    )
    .map(|files| {
        let out = scratch.0.join("include/orbis");
        std::fs::create_dir_all(&out).expect("mkdir");
        for (name, text) in files {
            std::fs::write(out.join(name), text).expect("write");
        }
    });
    (result, scratch)
}

fn structure_of<'d>(doc: &'d mut Map<String, Value>, name: &str) -> &'d mut Value {
    doc["structures"]
        .as_array_mut()
        .expect("structures")
        .iter_mut()
        .find(|s| s["structure"] == name)
        .expect("the structure")
}

fn function_of<'d>(doc: &'d mut Map<String, Value>, name: &str) -> &'d mut Value {
    doc["functions"]
        .as_array_mut()
        .expect("functions")
        .iter_mut()
        .find(|f| f["function"] == name)
        .expect("the function")
}

/// Each `_Static_assert` as (condition, message with its literals joined).
fn assertions(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        let Some(condition) = line
            .strip_prefix("_Static_assert(")
            .and_then(|l| l.strip_suffix(','))
        else {
            continue;
        };
        let mut message = String::new();
        while let Some(part) = lines.peek() {
            let part = part.trim();
            let Some(literal) = part.strip_prefix('"') else {
                break;
            };
            let end = literal.rfind('"').unwrap_or(literal.len());
            message.push_str(&literal[..end]);
            let done = part.ends_with(");");
            lines.next();
            if done {
                break;
            }
        }
        out.push((condition.to_string(), message));
    }
    out
}

/// FreeBSD's descriptions as `ps4-abi generate` reads them (ps4-abi decision-24): every pinned tree, and
/// external/freebsd-man. ⚠ Missing either fails, never skips.
fn docs() -> atlas_external::freebsd_doc::Docs {
    atlas_external::freebsd_doc::Docs::load(
        &support::pinned().trees,
        &root().join(atlas_external::freebsd_doc::DIR),
    )
    .expect("the pinned trees and external/freebsd-man")
}

/// What the header's comments carried before ATL-34, now each declaration's evidence (its manual
/// page's EVIDENCE and its page on the site), as (evidence, declaration): every function of `names`
/// or `measured`'s provenance comment, wrapped as the header wrapped it, with the declaration it
/// was above; and every structure's evidence, with `struct <name>`.
fn evidence_blocks(
    measured: &Value,
    names: &Map<String, Value>,
    known: &std::collections::BTreeMap<String, String>,
) -> Vec<(String, String)> {
    let library = measured["library"].as_str().unwrap_or("libSceIme");
    let names_path = format!("names/{library}.yaml");
    let mut nids: Vec<String> = measured["functions"]
        .as_object()
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();
    for e in names
        .get("functions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        nids.push(atlas_shared::nid(e["function"].as_str().unwrap_or("")));
    }
    nids.sort();
    nids.dedup();
    let mut out = Vec::new();
    for nid in nids {
        let Ok(p) = atlas_generate::generate::function_provenance_of(
            measured,
            names,
            &nid,
            known,
            &names_path,
            &format!("measured/{library}.json"),
        ) else {
            continue;
        };
        let declaration = p
            .after
            .iter()
            .find(|l| !l.starts_with('#'))
            .cloned()
            .unwrap_or_default();
        let comment = atlas_generate::ascii::plain(&p.comment().join("\n"));
        out.push((comment, declaration));
    }
    for e in names
        .get("structures")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let Ok(ev) = atlas_generate::generate::structure_evidence(
            e,
            measured,
            &names_path,
            &atlas_choices::names::constant_set_sizes(names),
        ) {
            let name = e["structure"].as_str().unwrap_or("");
            out.push((
                atlas_generate::ascii::plain(&ev.join("\n * ")),
                format!("struct {name}"),
            ));
        }
    }
    out
}

/// [`evidence_blocks`] as one text.
fn evidence(measured: &Value, names: &Map<String, Value>) -> String {
    evidence_blocks(measured, names, &Default::default())
        .into_iter()
        .map(|(e, d)| format!("{e}\n{d}\n"))
        .collect()
}

/// The evidence of what [`generated`] wrote into `scratch`.
fn evidence_in(scratch: &Scratch) -> String {
    let names =
        read(&std::fs::read_to_string(scratch.0.join("names/libSceIme.yaml")).expect("names"))
            .expect("reads");
    let measured =
        atlas_generate::generate::measured_for(&scratch.0.join("measured/ps4"), "libSceIme")
            .expect("measured");
    evidence(&measured, &names)
}

/// Every header in include/orbis: the named libraries' and those declared from measurement alone.
fn headers_on_disk() -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(include())
        .expect("include/orbis")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".h"))
        .collect();
    out.sort();
    out
}

// --- what is on disk ------------------------------------------------------------------------------

/// ⚠ include/ is generated. A hand edit there, or a header left behind by a change to measured/ or
/// names/, is caught here.
#[test]
fn test_include_is_exactly_what_the_generator_writes_now() {
    let mut wanted = libraries(&root().join("names"));
    wanted.extend(atlas_generate::generate::measured_libraries(
        &root().join("measured/ps4"),
    ));
    wanted.sort();
    wanted.dedup();
    let mut files = atlas_generate::generate::generate_with(
        &root().join("names"),
        &root().join("measured/ps4"),
        Some(&root().join("external/ps4libdoc")),
        Some(&docs()),
        support::pinned().headers(),
        &wanted,
    )
    .expect("the committed trees generate");
    files.retain(|name, _| name.ends_with(".h"));
    let mut on_disk: Vec<String> = std::fs::read_dir(include())
        .expect("include/orbis")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".h"))
        .collect();
    on_disk.sort();
    // decision-17: kernel_error.h is the pinned tree's, written by outputs::headers beside these.
    on_disk.retain(|n| n != atlas_generate::kernel_error::FILE);
    assert_eq!(files.keys().cloned().collect::<Vec<_>>(), on_disk);
    for (name, text) in files {
        // The committed header, generated beside the reference (support::root).
        let current = std::fs::read_to_string(include().join(&name)).expect("readable");
        assert!(
            current == text,
            "include/orbis/{name} is not what the generator writes now"
        );
    }
    // ps4-abi decision-29 §4: the availability data beside the headers, byte for byte (ps4-abi ABI-118).
    let roots = atlas_generate::roots::of_platform(
        &root().join("measured/ps4"),
        atlas_format::conventions::REFERENCE,
    )
    .expect("the roots");
    let doc = atlas_generate::availability::availability(
        &roots,
        &atlas_generate::generate::measured_libraries(&root().join("measured/ps4")),
        Some(&root().join("external/ps4libdoc")),
        atlas_format::firmware::ROWS,
        "ps4",
    )
    .expect("the committed roots give availability");
    assert!(
        std::fs::read_to_string(include().join(atlas_generate::availability::FILE)).ok()
            == Some(atlas_generate::availability::render(&doc)),
        "include/orbis/availability.json is not what the generator writes now"
    );
}

#[test]
fn test_every_header_compiles_on_its_own_in_c() {
    for name in headers_on_disk() {
        let done = compile_header(&root().join("include"), &name, false);
        assert!(
            done.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&done.stderr)
        );
    }
}

/// ⚠ C++ is where `sceFoo()` would quietly become `sceFoo(void)`, so this is not a courtesy check.
#[test]
fn test_every_header_compiles_on_its_own_in_cxx() {
    for name in headers_on_disk() {
        let done = compile_header(&root().join("include"), &name, true);
        assert!(
            done.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&done.stderr)
        );
    }
}

/// ps4-abi ABI-106: every header in one translation unit, as a port that includes several sees them.
#[test]
fn every_header_compiles_with_every_other_for_the_console() {
    let all = headers_on_disk();
    assert!(!all.is_empty(), "no header");
    for cxx in [false, true] {
        let done = compile_headers(&root().join("include"), &all, cxx);
        assert!(
            done.status.success(),
            "C++: {cxx}: {}",
            String::from_utf8_lossy(&done.stderr)
        );
    }
}

/// The control on every compile above: the helper compiles for the console's FreeBSD on amd64,
/// whatever the host. Each assertion is one a host compile on some supported host fails: arm64
/// macOS has an 8-byte `long double`, Linux is not `__FreeBSD__`, and neither defines `__x86_64__`
/// on arm64.
#[test]
fn the_headers_are_compiled_for_the_console_and_not_for_the_host() {
    let source = "#include <orbis/types.h>\n\
                  #if !defined(__FreeBSD__) || __FreeBSD__ != 11 || !defined(__x86_64__)\n\
                  #error not the console's target\n\
                  #endif\n\
                  _Static_assert(sizeof(long double) == 16, \"long double\");\n\
                  _Static_assert(sizeof(wchar_t) == 4, \"wchar_t\");\n\
                  _Static_assert(sizeof(long) == 8 && sizeof(void *) == 8, \"LP64\");\n";
    for cxx in [false, true] {
        let name = if cxx { "target.cc" } else { "target.c" };
        let done = compile_for_the_console(&root().join("include"), name, source, cxx, STRICT);
        assert!(
            done.status.success(),
            "C++: {cxx}: {}",
            String::from_utf8_lossy(&done.stderr)
        );
    }
    // And the same check is not vacuous: a different FreeBSD fails it.
    let done = compile_for_the_console(
        &root().join("include"),
        "other.c",
        source,
        false,
        &["--target=x86_64-unknown-freebsd12", "-fsyntax-only"],
    );
    assert!(
        String::from_utf8_lossy(&done.stderr).contains("not the console's target"),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
}

/// ps4-abi ABI-106 AC2: a type the console's target lacks fails the compile on that type. `__SVInt8_t` is
/// AArch64's SVE vector, which clang accepts on an arm64 host and refuses on amd64 — so a
/// host-target compile on the machine this repository is tested on would have passed it.
#[test]
fn a_type_the_console_lacks_fails_the_compile() {
    let mut doc = names_doc();
    let param = &mut function_of(&mut doc, "sceImeGetPanelSize")["params"][0];
    param["type"] = json!("const __SVInt8_t *");
    let (result, _) = generated(Some(&doc), None);
    let refusal = result.expect_err("an undeclarable type is refused before generation");
    assert!(
        refusal.0.contains("undeclared-type") && refusal.0.contains("__SVInt8_t"),
        "{refusal}"
    );

    // The valid generated header compiles. Plant the foreign type afterwards to keep the
    // compiler-target control independent of the check that now refuses the invalid input.
    let (result, scratch) = generated(None, None);
    result.expect("generates");
    for cxx in [false, true] {
        let done = compile_header(&scratch.0.join("include"), "libSceIme.h", cxx);
        assert!(
            done.status.success(),
            "C++: {cxx}: {}",
            String::from_utf8_lossy(&done.stderr)
        );
    }
    let path = scratch.0.join("include/orbis/libSceIme.h");
    let text = std::fs::read_to_string(&path).expect("read");
    let planted = text.replace("uint32_t *width", "const __SVInt8_t *width");
    assert_ne!(planted, text, "the control must alter a declaration");
    std::fs::write(path, planted).expect("write");
    for cxx in [false, true] {
        let done = compile_header(&scratch.0.join("include"), "libSceIme.h", cxx);
        let stderr = String::from_utf8_lossy(&done.stderr);
        assert!(
            !done.status.success(),
            "C++: {cxx}: the compile did not fail"
        );
        assert!(
            stderr.contains("unknown type name '__SVInt8_t'"),
            "C++: {cxx}: {stderr}"
        );
    }
}

// --- what the header says -------------------------------------------------------------------------

#[test]
fn test_an_unmeasured_arity_is_unspecified_and_never_void() {
    let text = header();
    assert!(text.contains("int32_t sceImeClose();"));
    assert!(!text.contains("sceImeClose(void)"));
}

/// Every function `text` declares `(void)` whose record in `measured` does not bound the integer,
/// float and stack arguments at 0 and say it is not variadic (ps4-abi decision-14), unless its
/// entry in `names` holds a count of 0 the person chose with a source (ATL-78: the chosen count 0
/// says no argument of any kind, and the header's note says it is the person's).
fn unearned_voids(text: &str, measured: &Value, names: &Map<String, Value>) -> Vec<String> {
    let chose_none = |name: &str| {
        names
            .get("functions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|e| e["function"] == name)
            .is_some_and(|e| atlas_choices::names::chosen_arity(e) == Some(0))
    };
    text.lines()
        .filter_map(|l| l.strip_suffix("(void);"))
        .filter_map(|l| {
            l.rsplit(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .next()
        })
        .filter(|name| {
            let r = &measured["functions"][atlas_shared::nid(name)];
            let zero = |key: &str| r[key]["ceiling"]["value"].as_u64() == Some(0);
            let measured = zero("arity")
                && zero("float_arity")
                && zero("stack_arity")
                && r["variadic"]["value"] == false;
            !(measured || chose_none(name))
        })
        .map(str::to_string)
        .collect()
}

/// ⚠ `(void)` is a claim, legal only behind a measured ceiling of 0 for every kind of argument and a
/// measurement that the function is not variadic, or a count of 0 the person chose (ATL-78): held
/// here in every header include/ carries, not only in one written for a test. The controls: a
/// `(void)` planted over a record without them is caught, and the same with a chosen 0 is not.
#[test]
fn test_no_declaration_anywhere_claims_zero_parameters_without_a_measured_ceiling() {
    let mut checked = 0;
    for name in headers_on_disk() {
        let Some(library) = name.strip_suffix(".h").filter(|l| !l.contains('.')) else {
            continue;
        };
        // types.h and kernel_error.h (decision-17) declare no function.
        if library == "types" || format!("{library}.h") == atlas_generate::kernel_error::FILE {
            continue;
        }
        let text = std::fs::read_to_string(include().join(&name)).expect("readable");
        // A system image's header (ps4-abi ABI-154) declares functions of the libraries measured beside it.
        let owners: Vec<String> =
            if atlas_format::layout::has_library(&root().join("measured/ps4"), library) {
                vec![library.to_string()]
            } else {
                atlas_generate::generate::measured_libraries(&root().join("measured/ps4"))
                    .into_iter()
                    .filter(|l| {
                        let m =
                            atlas_generate::generate::image_for(&root().join("measured/ps4"), l)
                                .expect("measured");
                        atlas_generate::generate::system_images(&m)
                            .iter()
                            .any(|i| atlas_generate::roots::stem(i) == library)
                    })
                    .collect()
            };
        assert!(!owners.is_empty(), "{name}: no measurement declares it");
        checked += 1;
        // Unearned is unearned against every measurement that could declare it.
        let mut wrong: Option<Vec<String>> = None;
        for owner in owners {
            let measured =
                atlas_generate::generate::measured_for(&root().join("measured/ps4"), &owner)
                    .expect("measured");
            let names = std::fs::read_to_string(root().join(format!("names/{owner}.yaml")))
                .map(|t| read(&t).expect("names reads"))
                .unwrap_or_default();
            let here = unearned_voids(&text, &measured, &names);
            wrong = Some(match wrong {
                None => here,
                Some(w) => w.into_iter().filter(|v| here.contains(v)).collect(),
            });
        }
        assert_eq!(Vec::<String>::new(), wrong.unwrap_or_default(), "{name}");
    }
    assert!(checked > 0, "no header: the check above ran over nothing");
    let planted = "int32_t sceImeClose(void);\n";
    assert_eq!(
        vec!["sceImeClose"],
        unearned_voids(planted, &floors_doc(), &Map::new())
    );
    let chosen: Map<String, Value> = serde_json::from_value(json!({"functions": [{
        "function": "sceImeClose",
        "arity": {"value": 0, "sources": [{"for": ["arity"], "kind": "reading"}]}
    }]}))
    .expect("a names document");
    assert_eq!(
        Vec::<String>::new(),
        unearned_voids(planted, &floors_doc(), &chosen)
    );
}

/// The decompiler is given the list a person wrote even while the header waits for exact arity
/// (option D): `function_declaration_as_written` answers the written list and says it is pending.
/// The control: the header's own declaration of the same entry stays unspecified, and a declared
/// entry is not pending.
#[test]
fn a_pending_entry_is_written_out_for_a_display_and_unspecified_in_the_header() {
    let names = names_doc();
    let nid = atlas_shared::nid("sceImeOpen");
    let (written, pending) = atlas_generate::generate::function_declaration_as_written(
        &floors_doc(),
        &names,
        &nid,
        None,
    )
    .expect("declared as written");
    assert!(pending);
    assert!(
        written
            .text()
            .contains("sceImeOpen(const SceImeParam *param);"),
        "{}",
        written.text()
    );
    let header = atlas_generate::generate::function_declaration(&floors_doc(), &names, &nid, None)
        .expect("the header's");
    assert_eq!("int32_t sceImeOpen();", header.text());
    let (_, declared_pending) = atlas_generate::generate::function_declaration_as_written(
        &measured_doc(),
        &names,
        &nid,
        None,
    )
    .expect("declared");
    assert!(!declared_pending);
}

/// AC1: the generator refuses a fixed list the measurement does not fix on its own, not only
/// behind `ps4-abi check`: the declaration a screen shows is the header's (ps4-abi doc-5 §3.2). The control
/// is the same entry over the bounds the test writes.
#[test]
fn the_generator_declares_no_fixed_list_the_measurement_does_not_fix() {
    let names = names_doc();
    let nid = atlas_shared::nid("sceImeOpen");
    let pending = atlas_generate::generate::function_declaration(&floors_doc(), &names, &nid, None)
        .expect("pending is declared, unspecified");
    assert_eq!("int32_t sceImeOpen();", pending.text());
    let declared =
        atlas_generate::generate::function_declaration(&measured_doc(), &names, &nid, None)
            .expect("declared");
    assert!(declared
        .text()
        .contains("sceImeOpen(const SceImeParam *param);"));
}

/// atl-107.55: a `void` that stands on a reading over a measured write of rax is declared `void`,
/// its note and its evidence saying what it rests on, and no width is held to; so is a type wider
/// than the write (atl-107.81), neither saying that the measurement supports it. The control: the
/// same entry returning the measured width carries that width and none of it.
#[test]
fn a_void_read_in_the_code_is_declared_with_what_it_rests_on() {
    let nid = atlas_shared::nid("sceImeClose");
    let written = |returns: &str| {
        let mut names = names_doc();
        let entry = names["functions"]
            .as_array_mut()
            .expect("functions")
            .iter_mut()
            .find(|f| f["function"] == "sceImeClose")
            .expect("named");
        entry["returns"] = json!(returns);
        let header = atlas_generate::generate::header_text(
            "libSceIme",
            &measured_doc(),
            &names,
            "names/libSceIme.yaml",
            "measured/libSceIme.json",
            &Default::default(),
            support::pinned().headers(),
        )
        .expect("generates");
        let evidence = atlas_generate::generate::function_provenance_of(
            &measured_doc(),
            &names,
            &nid,
            &Default::default(),
            "names/libSceIme.yaml",
            "measured/libSceIme.json",
        )
        .expect("evidence")
        .sentences
        .join("\n");
        (header, evidence)
    };
    let note = "return type void: a reading of the code, over a measured write of rax";
    let (header, evidence) = written("void");
    assert!(header.contains("\nvoid sceImeClose();"), "{header}");
    assert!(header.contains(note), "{header}");
    assert!(
        evidence.contains("return void by a reading of the code")
            && evidence.contains("no measured caller reads it")
            && !evidence.contains("return width held to"),
        "{evidence}"
    );
    let (header, evidence) = written("void *");
    assert!(header.contains("\nvoid * sceImeClose();"), "{header}");
    let wider = "a reading of the code, wider than the measured 32-bit write of rax";
    assert!(
        header.contains(&format!(
            "return type void *: {wider}; no measured caller reads it"
        )),
        "{header}"
    );
    assert!(
        evidence.contains("return void *, 64 bits, by a reading of the code")
            && evidence.contains("32 bits wide and does not support it")
            && !evidence.contains("return width held to"),
        "{evidence}"
    );
    // A double comes back in xmm0: neither text compares it with the write of rax.
    let (header, evidence) = written("double");
    assert!(
        header.contains("return type double: a reading of the code, returned in xmm0")
            && !header.contains("wider than"),
        "{header}"
    );
    assert!(
        evidence.contains("the measured write of rax says nothing of it")
            && !evidence.contains("does not support it"),
        "{evidence}"
    );
    let (header, evidence) = written("int32_t");
    assert!(header.contains("\nint32_t sceImeClose();"), "{header}");
    assert!(
        !header.contains(note) && !header.contains(wider),
        "{header}"
    );
    assert!(
        evidence.contains("return width held to") && !evidence.contains("by a reading of the code"),
        "{evidence}"
    );
}

/// Option D, the three controls in one header: a pending entry is `()` with its proposal and the
/// bounds it waits for, and generates; the same entry over planted bounds is its fixed list with no
/// edit to names/; an entry that contradicts a measured floor is still refused.
#[test]
fn a_pending_entry_is_unspecified_until_its_bounds_are_measured() {
    let names = names_doc();
    let (result, scratch) = generated(Some(&names), Some(&floors_doc()));
    result.expect("pending entries generate");
    let text = std::fs::read_to_string(scratch.0.join("include/orbis/libSceIme.h")).expect("read");
    let joined = evidence_in(&scratch).replace("\n * ", " ");
    assert!(text.contains("int32_t sceImeOpen();"), "{text}");
    assert!(text.contains("int32_t sceImeGetPanelSize();"), "{text}");
    assert!(
        joined.contains(
            "proposes sceImeGetPanelSize(const void *param, uint32_t *width, uint32_t *height)"
        ),
        "{joined}"
    );
    assert!(
        joined.contains("Missing: no integer ceiling; no float ceiling; no stack ceiling."),
        "{joined}"
    );
    let compiled = compile_header(&scratch.0.join("include"), "libSceIme.h", false);
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );

    let (result, scratch) = generated(Some(&names), Some(&measured_doc()));
    result.expect("exact");
    let text = std::fs::read_to_string(scratch.0.join("include/orbis/libSceIme.h")).expect("read");
    assert!(
        text.contains(
            "int32_t sceImeGetPanelSize(const void *param, uint32_t *width, uint32_t *height);"
        ),
        "{text}"
    );
    assert!(!evidence_in(&scratch).contains("PENDING"), "{text}");

    let mut short = names_doc();
    function_of(&mut short, "sceImeGetPanelSize")["params"]
        .as_array_mut()
        .expect("params")
        .pop();
    let (result, _) = generated(Some(&short), Some(&floors_doc()));
    assert!(result
        .expect_err("refused")
        .0
        .contains("fewer-than-the-floor"));
}

/// In C++ `f()` means `f(void)`; the ellipsis form is C++'s way of saying what C's `f()` says.
#[test]
fn test_the_cxx_declaration_of_an_unmeasured_function_keeps_the_arguments_unspecified() {
    assert!(header().contains("int32_t sceImeClose(...);"));
}

/// ps4-abi ABI-15 AC3 made executable: the C++ spelling is what a C++ compiler actually sees, and the C one
/// what a C compiler sees. A call with an argument compiles in both, which (void) — or a bare `()`
/// in C++ — would refuse.
#[test]
fn an_unmeasured_function_can_be_called_with_arguments_from_c_and_from_cxx() {
    // Freshly generated rather than the committed file, so this tests the generator itself.
    let (result, tree) = generated(None, None);
    result.expect("generates");
    for cxx in [false, true] {
        let done = compile_for_the_console(
            &tree.0.join("include"),
            if cxx { "call.cc" } else { "call.c" },
            "#include <orbis/libSceIme.h>\nint call(void) { return sceImeClose(7); }\n",
            cxx,
            STRICT,
        );
        assert!(
            done.status.success(),
            "cxx={cxx}: {}",
            String::from_utf8_lossy(&done.stderr)
        );
    }
}

#[test]
fn test_an_unmeasured_run_of_bytes_is_filler_and_says_so() {
    let text = header();
    let line = text
        .lines()
        .find(|l| l.contains("uint8_t unmeasured4[92];"))
        .expect("the filler field");
    assert!(line.ends_with("/* +0x04 */"), "{line}");
    let ev = evidence(&measured_doc(), &names_doc());
    assert!(
        ev.contains("SceImeParam.unmeasured4 (+0x04): no measured type; filler"),
        "{ev}"
    );
}

/// A type the person doubted has to reach the reader of the header, who never opens names/.
#[test]
fn test_unsure_survives_into_the_header() {
    let text = header();
    let line = text
        .lines()
        .find(|l| l.contains("uint32_t size;"))
        .expect("the size field");
    assert!(line.ends_with("/* +0x00 */"), "{line}");
    let ev = evidence(&measured_doc(), &names_doc());
    assert!(
        ev.contains("SceImeParam.size (+0x00): WARNING: UNSURE"),
        "{ev}"
    );
}

#[test]
fn test_every_measured_size_and_offset_is_asserted_with_its_method() {
    let asserts = assertions(&header());
    let conditions: Vec<&str> = asserts.iter().map(|(c, _)| c.as_str()).collect();
    assert!(conditions.contains(&"sizeof(SceImeParam) == 96"));
    assert!(conditions.contains(&"offsetof(SceImeParam, size) == 0"));
    assert!(conditions.contains(&"offsetof(SceImeParam, unmeasured4) == 4"));
    for (condition, message) in &asserts {
        assert!(message.contains("ABI-"), "{condition}");
        assert!(
            message.len() > 60,
            "{condition}: the message names no method"
        );
    }
}

/// ⚠ Not to the extent: an extent and an access are different measurements with different methods.
/// Nor to the 32-byte clear at 0, which covers the byte and begins no field (ps4-abi decision-21).
#[test]
fn test_an_offset_is_attributed_to_the_access_that_reached_it() {
    let asserts = assertions(&header());
    let (_, message) = asserts
        .iter()
        .find(|(c, _)| c == "offsetof(SceImeParam, size) == 0")
        .expect("the size assertion");
    assert!(
        message.contains("an access of 4 byte(s) began"),
        "{message}"
    );
    assert!(!message.contains("write extent"), "{message}");
}

/// AC3: an offset is attributed to an access that BEGAN there, not to the first one listed that
/// covers the byte. The planted 8-byte store at 4 covers byte 8 and comes first; the one at 8 begins
/// there. The control: without the store at 8 no access begins at 8 and nothing is generated.
#[test]
fn an_offset_is_attributed_to_the_access_beginning_there_not_one_covering_it() {
    let mut doc = names_doc();
    structure_of(&mut doc, "SceImeParam")["fields"] = sourced_fields(json!([
        {"offset": 0, "name": "first", "type": "uint8_t[8]"},
        {"offset": 8, "name": "aligned", "type": "uint64_t"},
        {"offset": 16, "name": "rest", "type": "uint8_t[80]"}]));
    let mut measured = measured_with_a_store_at(4);
    let accesses = measured["structures"][STRUCT]["accesses"]
        .as_array_mut()
        .expect("accesses");
    let covering = accesses.pop().expect("the store at 4");
    accesses.insert(0, covering);
    let (result, _) = generated(Some(&doc), Some(&measured));
    assert!(result.is_err(), "no access begins at 8, so no field does");
    measured["structures"][STRUCT]["accesses"]
        .as_array_mut()
        .expect("accesses")
        .push(
            json!({"offset": 8, "width": 8, "access": "write", "zero": false,
                     "evidence": "observed", "at": "0x8", "method": "the store planted at 8",
                     "task": "ABI-97"}),
        );
    let (result, scratch) = generated(Some(&doc), Some(&measured));
    result.expect("generates");
    let text = std::fs::read_to_string(scratch.0.join("include/orbis/libSceIme.h")).expect("read");
    let asserts = assertions(&text);
    let (_, message) = asserts
        .iter()
        .find(|(c, _)| c == "offsetof(SceImeParam, aligned) == 8")
        .expect("the assertion");
    assert!(message.contains("the store planted at 8"), "{message}");
    assert!(!message.contains("planted by a test"), "{message}");
}

#[test]
fn test_every_declaration_names_the_image_and_the_firmware() {
    let found = evidence_blocks(&measured_doc(), &names_doc(), &Default::default());
    assert!(found.len() >= 4, "{found:?}");
    for (block, declaration) in found {
        if declaration.starts_with("_Static_assert") || declaration.starts_with("struct ") {
            continue;
        }
        assert!(block.contains("libSceIme.sprx"), "{declaration}");
        assert!(block.contains("firmware 11.00"), "{declaration}");
        assert!(block.contains("sha256"), "{declaration}");
    }
}

#[test]
fn test_every_declaration_with_a_measured_fact_names_a_method_and_a_task() {
    for (block, declaration) in evidence_blocks(&measured_doc(), &names_doc(), &Default::default())
    {
        if !block.contains("arity floor") && !block.contains("bytes, from") {
            continue;
        }
        assert!(block.contains("method:"), "{declaration}");
        assert!(block.contains("ABI-"), "{declaration}");
    }
}

#[test]
fn test_the_header_says_the_names_are_choices_and_where_they_came_from() {
    let text = header();
    assert!(text.contains("names/libSceIme.yaml"));
    assert!(
        text.replace("\n * ", " ")
            .contains("are a person's choices"),
        "{text}"
    );
    assert!(evidence(&measured_doc(), &names_doc()).contains("are choices from"));
}

#[test]
fn test_the_header_carries_the_full_sha256_of_the_image_it_was_generated_from() {
    let sha = measured_doc()["image"]["sha256"]
        .as_str()
        .expect("sha256")
        .to_string();
    assert!(header().contains(&sha));
}

// --- ⚠ the negative controls ----------------------------------------------------------------------

/// The committed measurement with an 8-byte non-zero store planted at `offset` of SceImeParam, so a
/// named field may begin there (ps4-abi decision-21): the real one begins a field only at 0.
fn measured_with_a_store_at(offset: u64) -> Value {
    let mut doc = measured_doc();
    doc["structures"][STRUCT]["accesses"]
        .as_array_mut()
        .expect("accesses")
        .push(
            json!({"offset": offset, "width": 8, "access": "write", "zero": false,
                     "evidence": "observed", "at": "0x0", "method": "planted by a test",
                     "task": "ABI-97"}),
        );
    doc
}

/// ⚠ THE control this task exists for, and the one no cross-check replaces. The names checker adds
/// field sizes arithmetically, so this layout is consistent with the measurement — three fields over
/// exactly 96 bytes, every byte under a measured access, the named one where an access began — and
/// the compiler still puts the uint64_t at 8 rather than at 4. The compile must fail ON THAT
/// OFFSET'S OWN MESSAGE.
#[test]
fn test_a_names_file_the_compiler_lays_out_differently_fails_on_that_offsets_assertion() {
    let mut doc = names_doc();
    structure_of(&mut doc, "SceImeParam")["fields"] = sourced_fields(json!([
        {"offset": 0, "name": "first", "type": "uint8_t[4]"},
        {"offset": 4, "name": "misaligned", "type": "uint64_t"},
        {"offset": 12, "name": "rest", "type": "uint8_t[84]"}]));
    let (result, scratch) = generated(Some(&doc), Some(&measured_with_a_store_at(4)));
    result.expect("the generator must not refuse before the compiler can");
    let compiled = compile_header(&scratch.0.join("include"), "libSceIme.h", false);
    let stderr = String::from_utf8_lossy(&compiled.stderr);
    assert!(!compiled.status.success(), "the compile did not fail");
    assert!(
        stderr.contains("SceImeParam.misaligned is at offset 4"),
        "{stderr}"
    );
    assert!(
        stderr.to_lowercase().contains("static assertion failed"),
        "{stderr}"
    );
}

/// The control on the control: move the uint64_t to where the compiler agrees and it compiles.
#[test]
fn test_the_same_layout_laid_out_as_the_measurement_says_compiles() {
    let mut doc = names_doc();
    structure_of(&mut doc, "SceImeParam")["fields"] = sourced_fields(json!([
        {"offset": 0, "name": "first", "type": "uint8_t[8]"},
        {"offset": 8, "name": "aligned", "type": "uint64_t"},
        {"offset": 16, "name": "rest", "type": "uint8_t[80]"}]));
    let (result, scratch) = generated(Some(&doc), Some(&measured_with_a_store_at(8)));
    result.expect("generates");
    let compiled = compile_header(&scratch.0.join("include"), "libSceIme.h", false);
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
}

/// The other half, and it fails earlier than a compile: perturb the measured extent and the names
/// file no longer agrees with it, so nothing is generated. ⚠ This is why ps4-abi ABI-4 AC6 as written was
/// unreachable; the control above is the reachable and more valuable one.
#[test]
fn test_a_perturbed_measured_extent_is_refused_before_a_header_is_written() {
    let mut doc = measured_doc();
    doc["structures"][STRUCT]["write_extent"]["bytes"] = json!(88);
    doc["structures"][STRUCT]["access_extent"]["bytes"] = json!(88);
    let (result, _scratch) = generated(None, Some(&doc));
    let refused = result.expect_err("refused");
    assert!(
        refused.0.contains("size-differs-from-the-measured-extent"),
        "{refused}"
    );
}

const STRUCT2: &str = "libSceIme:mJ9TWcl-fMk:arg1";

/// The committed measurement with a second layout of `extent` bytes, one 8-byte store at 0, and
/// the test names document's SceImeParam bound to both, with a call-site source (ps4-abi decision-22).
fn bound_to_two(extent: u64) -> (Map<String, Value>, Value) {
    let mut measured = measured_doc();
    measured["structures"][STRUCT2] = json!({
        "from": {"function_nid": "mJ9TWcl-fMk", "arg": 1},
        "write_extent": {"bytes": extent, "method": "write extent, a second function's",
                 "assumes": "the object begins there", "task": "ABI-1"},
        "accesses": [{"offset": 0, "width": 8, "access": "write", "zero": false,
                      "evidence": "observed", "at": "0x700", "method": "sigprobe", "task": "ABI-1"}],
        "holes": [], "not_established": {},
    });
    let mut names = names_doc();
    let s = structure_of(&mut names, "SceImeParam");
    s["measured"] = json!([STRUCT, STRUCT2]);
    s["sources"].as_array_mut().expect("sources").push(
        json!({"for": ["binding"], "key": STRUCT2, "kind": "call-site",
                     "image": "eboot.bin", "at": "0x1234"}),
    );
    (names, measured)
}

/// AC2 (ps4-abi decision-22): one definition for a structure bound to two layouts, every bound layout's
/// extent asserted, and it compiles. The control: a second layout larger than the fields is refused
/// before a header is written.
#[test]
fn a_structure_bound_to_two_layouts_is_one_definition_asserting_every_extent() {
    let (names, measured) = bound_to_two(64);
    let (result, scratch) = generated(Some(&names), Some(&measured));
    result.expect("generates");
    let text = std::fs::read_to_string(scratch.0.join("include/orbis/libSceIme.h")).expect("read");
    assert_eq!(1, text.matches("struct SceImeParam {").count(), "{text}");
    let asserts = assertions(&text);
    let conditions: Vec<&str> = asserts.iter().map(|(c, _)| c.as_str()).collect();
    assert!(
        conditions.contains(&"sizeof(SceImeParam) == 96"),
        "{conditions:?}"
    );
    let (_, message) = asserts
        .iter()
        .find(|(c, _)| c == "sizeof(SceImeParam) >= 64")
        .expect("the second layout's extent is asserted");
    assert!(message.contains(STRUCT2), "{message}");
    let ev = evidence_in(&scratch);
    assert!(
        ev.contains(&format!("binding of {STRUCT2}: call-site")),
        "{ev}"
    );
    let compiled = compile_header(&scratch.0.join("include"), "libSceIme.h", false);
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );

    let (names, measured) = bound_to_two(128);
    let (result, _scratch) = generated(Some(&names), Some(&measured));
    let refused = result.expect_err("a layout larger than the fields is refused");
    assert!(
        refused.0.contains("size-differs-from-the-measured-extent"),
        "{refused}"
    );
}

/// ps4-abi ABI-151: a layout read past its writes gives a lower bound, never the size. Bound beside the
/// layout that sizes SceImeParam, its access extent (64) is asserted as `>=` and its write extent (8)
/// nowhere as `==`. The controls: the same layout reaching past the size is refused, and the sizing
/// layout itself read past its writes leaves no measured size, so the header is refused.
#[test]
fn a_layout_read_past_its_writes_is_asserted_only_as_a_lower_bound() {
    let (names, mut measured) = bound_to_two(8);
    let reads_past = |measured: &mut Value, reach: u64| {
        let s = &mut measured["structures"][STRUCT2];
        s["accesses"].as_array_mut().expect("accesses").push(
            json!({"offset": reach - 8, "width": 8, "access": "read", "zero": null,
                   "evidence": "observed", "at": "0x708", "method": "sigprobe", "task": "ABI-1"}),
        );
        s["access_extent"] = json!({"bytes": reach, "method": "access extent, a test",
                                    "assumes": "a lower bound", "task": "ABI-151"});
    };
    reads_past(&mut measured, 64);
    let (result, scratch) = generated(Some(&names), Some(&measured));
    result.expect("generates");
    let text = std::fs::read_to_string(scratch.0.join("include/orbis/libSceIme.h")).expect("read");
    let asserts = assertions(&text);
    let conditions: Vec<&str> = asserts.iter().map(|(c, _)| c.as_str()).collect();
    assert!(
        conditions.contains(&"sizeof(SceImeParam) == 96"),
        "{conditions:?}"
    );
    assert!(
        conditions.contains(&"sizeof(SceImeParam) >= 64"),
        "{conditions:?}"
    );
    assert!(!conditions
        .iter()
        .any(|c| c.ends_with("== 8") || c.ends_with(">= 8")));
    let ev = evidence_in(&scratch);
    assert!(
        ev.contains("an access extent (a lower bound) of 64 bytes"),
        "{ev}"
    );

    let (names, mut measured) = bound_to_two(8);
    reads_past(&mut measured, 104);
    let (result, _scratch) = generated(Some(&names), Some(&measured));
    let refused = result.expect_err("an access extent past the size is refused");
    assert!(refused.0.contains("access-past-the-size"), "{refused}");

    let mut measured = measured_doc();
    measured["structures"][STRUCT]["access_extent"]["bytes"] = json!(104);
    let (result, _scratch) = generated(None, Some(&measured));
    let refused = result.expect_err("no size where the only layout is read past its writes");
    assert!(refused.0.contains("no-measured-size"), "{refused}");
}

#[test]
fn test_a_fact_with_no_task_is_refused_rather_than_given_a_comment_with_a_hole() {
    let mut doc = measured_doc();
    doc["functions"]["WmYDzdC4EHI"]["arity"]["floor"]
        .as_object_mut()
        .expect("the floor")
        .remove("task");
    let (result, _scratch) = generated(None, Some(&doc));
    assert!(result.expect_err("refused").0.contains("carries no task"));
}

#[test]
fn test_a_fact_with_no_method_is_refused() {
    let mut doc = measured_doc();
    doc["structures"][STRUCT]["write_extent"]
        .as_object_mut()
        .expect("the size")
        .remove("method");
    let (result, _scratch) = generated(None, Some(&doc));
    assert!(result.expect_err("refused").0.contains("carries no method"));
}

/// ⚠ `params: []` would generate `(void)`, allowed only behind a measured ceiling of 0. Without one
/// it is pending (option D): sceImeClose(), which claims nothing, never (void).
#[test]
fn test_an_empty_parameter_list_with_no_measured_ceiling_of_zero_is_refused() {
    let mut doc = names_doc();
    function_of(&mut doc, "sceImeClose")["params"] = json!([]);
    let (result, scratch) = generated(Some(&doc), None);
    result.expect("pending, not refused");
    let text = std::fs::read_to_string(scratch.0.join("include/orbis/libSceIme.h")).expect("read");
    assert!(!text.contains("sceImeClose(void);"), "{text}");
    assert!(text.contains("int32_t sceImeClose();"), "{text}");
    assert!(
        evidence_in(&scratch).contains("PENDING, waiting for exact arity"),
        "{text}"
    );
}

// --- the one case where (void) is honest ----------------------------------------------------------

/// The control for the refusal above: `(void)` is not forbidden, it is *earned*.
#[test]
fn test_a_measured_ceiling_of_zero_generates_void() {
    let mut doc = measured_doc();
    let sha = doc["image"]["sha256"].clone();
    let record = &mut doc["functions"]["TmVP8LzcFcY"];
    record["arity"] = json!({"ceiling": {
        "value": 0, "callers": ["libSceIme.sprx:fn_0:0x10"],
        "source": "one caller passing nothing",
        "assumes": "the caller was compiled against the prototype",
        "method": "sigprobe calls[]", "task": "ABI-7"}});
    record["callers"] = json!([{"id": "libSceIme.sprx:fn_0:0x10",
                                "image_sha256": sha,
                                "first_call": true}]);
    record["assumptions"]["ceiling_from_first_call"] = json!(true);
    let zero = json!({"ceiling": {
        "value": 0, "callers": ["libSceIme.sprx:fn_0:0x10"], "source": "one caller passing nothing",
        "assumes": "the caller was compiled against the prototype", "method": "sigprobe calls[]",
        "task": "ABI-38"}});
    let mut names = names_doc();
    function_of(&mut names, "sceImeClose")["params"] = json!([]);
    // ps4-abi ABI-97: an integer ceiling of 0 is not all of (void). Each of the float and the stack ceiling
    // missing leaves it pending: sceImeClose(), with the bound it waits for (option D).
    for (have, lacks) in [
        ("float_arity", "stack_arity"),
        ("stack_arity", "float_arity"),
    ] {
        let mut partial = doc.clone();
        partial["functions"]["TmVP8LzcFcY"][have] = zero.clone();
        let (result, scratch) = generated(Some(&names), Some(&partial));
        result.expect("a pending entry generates");
        let text =
            std::fs::read_to_string(scratch.0.join("include/orbis/libSceIme.h")).expect("read");
        let phrase = if lacks == "float_arity" {
            "no float ceiling"
        } else {
            "no stack ceiling"
        };
        let joined = evidence_in(&scratch).replace("\n * ", " ");
        assert!(joined.contains(&format!("Missing: {phrase}.")), "{joined}");
        assert!(joined.contains("proposes sceImeClose(void)"), "{text}");
        assert!(text.contains("int32_t sceImeClose();"), "{text}");
        assert!(!text.contains("sceImeClose(void);"), "{text}");
    }
    let record = &mut doc["functions"]["TmVP8LzcFcY"];
    record["float_arity"] = zero.clone();
    record["stack_arity"] = zero;
    let (result, scratch) = generated(Some(&names), Some(&doc));
    result.expect("generates");
    let text = std::fs::read_to_string(scratch.0.join("include/orbis/libSceIme.h")).expect("read");
    assert!(text.contains("int32_t sceImeClose(void);"));
    assert!(evidence_in(&scratch).contains("arity ceiling 0"));
    let compiled = compile_header(&scratch.0.join("include"), "libSceIme.h", false);
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
}

// --- ps4-abi ABI-5: the thin wrappers ---------------------------------------------------------------------

/// The synthetic libkernel's header (tests/kernel: four exports written for the tests).
fn kernel_header() -> String {
    kernel::header(
        &kernel::measured(),
        &kernel::names(),
        false,
        support::pinned().headers(),
    )
}

/// The synthetic libkernel's evidence ([`evidence_blocks`]).
fn kernel_evidence() -> Vec<(String, String)> {
    evidence_blocks(&kernel::measured(), &kernel::names(), &kernel::known())
}

/// AC3 and AC4 where a reader meets them: each wrapper's comment names the syscalls.master commit
/// and says the agreement is about shape, not behaviour. The control: the function that is no
/// wrapper (sceKernelUsleep) says no such thing.
#[test]
fn each_wrapper_declaration_carries_its_commit_and_its_limit() {
    let evidence = kernel_evidence();
    let block_of = |name: &str| {
        evidence
            .iter()
            .find(|(_, d)| d.contains(&format!(" {name}(")))
            .unwrap_or_else(|| panic!("{name} is declared"))
            .0
            .replace("\n * ", " ")
    };
    for (name, nr) in [
        ("sceKernelStat", 188),
        ("sceKernelMunmap", 73),
        ("sceKernelUnlink", 10),
    ] {
        let joined = block_of(name);
        assert!(
            joined.contains(&format!("thin wrapper: YES, over syscall {nr}")),
            "{name}: {joined}"
        );
        assert!(joined.contains("FreeBSD 5ed7eb0d97ba"), "{name}");
        assert!(joined.contains("shape, not behaviour"), "{name}");
    }
    assert!(!block_of("sceKernelUsleep").contains("thin wrapper: YES"));
}

/// ATL-68: a function whose stub makes a syscall says its number in its comment, with how it was
/// read, and no name: the synthetic libkernel's sceKernelUsleep (declared from the measurement
/// alone) and sceKernelStat (named) each given a PS5 stub's record. The controls: without the
/// record the comment says nothing of a stub, and a record with no method gives no declaration.
#[test]
fn a_syscall_stub_is_named_by_its_number_only() {
    for name in ["sceKernelUsleep", "sceKernelStat"] {
        let block_of = |measured: &Value| {
            evidence_blocks(measured, &kernel::names(), &kernel::known())
                .into_iter()
                .find(|(_, d)| d.contains(&format!(" {name}(")))
                .map(|(c, _)| c.replace("\n * ", " "))
        };
        let nid = atlas_shared::nid(name);
        let mut measured = kernel::measured();
        let plain = block_of(&measured).expect("declared");
        assert!(!plain.contains("syscall stub"), "{name}: {plain}");
        measured["functions"][&nid]["syscall_stub"] = serde_json::json!({
            "nr": 240, "method": "its first twelve bytes read",
            "assumes": "entered at its address", "task": "ATL-68",
        });
        let joined = block_of(&measured).expect("declared");
        assert!(
            joined.contains(
                "syscall stub: makes syscall 240; its name and the kernel's arity are not measured."
            ),
            "{name}: {joined}"
        );
        assert!(joined.contains("syscall stub method: its first twelve bytes read"));
        assert!(joined.contains("ATL-68"), "{name}: {joined}");
        measured["functions"][&nid]["syscall_stub"]
            .as_object_mut()
            .expect("an object")
            .remove("method");
        assert_eq!(None, block_of(&measured), "{name}: refused with no method");
    }
}

/// `struct stat` is declared as a tag so the prototype and a consumer mean one type, and it is
/// never defined: its layout is the platform's.
#[test]
fn a_struct_tag_in_a_parameter_is_declared_and_never_defined() {
    let text = kernel_header();
    assert!(text.contains("\nstruct stat;\n"), "{text}");
    assert!(!text.contains("struct stat {"));
    // The control: a header whose parameters name no foreign tag declares none.
    assert!(!header().contains("Tags the declarations below name"));
}

// --- ps4-abi decision-8: the names headers -----------------------------------------------------------------

/// Every `#define ORBIS_NID_` line of `text` whose name does not hash to the NID beside it, and how
/// many lines were checked.
fn misnamed(text: &str) -> (Vec<String>, usize) {
    let mut wrong = Vec::new();
    let mut checked = 0;
    for line in text.lines().filter(|l| l.starts_with("#define ORBIS_NID_")) {
        let mut words = line.split_whitespace();
        let macro_name = words.nth(1).expect("a macro name");
        let nid = words.next().expect("a NID").trim_matches('"');
        let name = macro_name.trim_start_matches("ORBIS_NID_");
        if nid != atlas_shared::nid(name) {
            wrong.push(line.to_string());
        }
        checked += 1;
    }
    (wrong, checked)
}

/// Every names header include/ carries, generated from the reference.
fn names_headers_on_disk() -> Vec<String> {
    headers_on_disk()
        .into_iter()
        .filter(|n| n.ends_with(".names.h"))
        .collect()
}

/// Every name in every names header hashes to the NID beside it — checked here over each file
/// generated from orbdata's HEAD, not trusted from the generator. The control: a line planted with
/// another export's NID is found.
#[test]
fn every_name_in_a_names_header_hashes_to_its_nid() {
    let files = names_headers_on_disk();
    assert!(!files.is_empty(), "no names header");
    let mut checked = 0;
    for name in &files {
        let text = std::fs::read_to_string(include().join(name)).expect("a names header");
        let (wrong, n) = misnamed(&text);
        assert_eq!(Vec::<String>::new(), wrong, "{name}");
        checked += n;
    }
    assert!(checked > 0, "no NID line in {files:?}");
    let planted = format!(
        "#define ORBIS_NID_sceKernelStat \"{}\"  /* not in the dumps */\n",
        atlas_shared::nid("sceKernelUnlink")
    );
    assert_eq!(1, misnamed(&planted).0.len());
}

/// A names header gives each export the first of ps4libdoc's dumps that lists it, and its ranges:
/// over the synthetic libkernel with a module table written for the test, sceKernelStat listed
/// from 1.05 to 9.00. The control: an export the table does not list says it is not in the dumps.
#[test]
fn a_names_header_gives_the_first_dump_and_the_ranges() {
    let s = Scratch::new("names-h");
    let measured = kernel::measured();
    let names_dir = s.0.join("names");
    let measured_dir = s.0.join("measured/ps4");
    std::fs::create_dir_all(&names_dir).expect("mkdir");
    std::fs::create_dir_all(&measured_dir).expect("mkdir");
    support::write_library(&measured_dir, &measured);
    let table = s.0.join("external/system/common/lib/libkernel.sprx.json");
    std::fs::create_dir_all(table.parent().expect("a parent")).expect("mkdir");
    let stat = atlas_shared::nid("sceKernelStat");
    std::fs::write(
        &table,
        json!({"libraries": [{"library": "libkernel", "export": true,
                              "symbols": [[stat, "1.05-9.00", "sceKernelStat"]]}]})
        .to_string(),
    )
    .expect("write");
    let header = || {
        atlas_generate::generate::generate_with(
            &names_dir,
            &measured_dir,
            Some(&s.0.join("external")),
            None,
            support::pinned().headers(),
            &["libkernel".to_string()],
        )
        .expect("generates")
        .remove("libkernel.names.h")
        .expect("the names header")
    };
    let text = &header();
    assert!(
        text.contains(&format!("\"{stat}\"  /* since 1.05 (1.05-9.00) */")),
        "{text}"
    );
    assert!(!text.contains("ORBIS_NID_sceKernelUnlink"), "{text}");
    // atl-107.78: ps5rs names the one the table does not, says so, and is thanked; ps4libdoc's row
    // is as it was. The control is the header above, which has neither.
    support::write_ps5rs(&s.0.join("external"), &["sceKernelStat", "sceKernelUnlink"]);
    let both = header();
    let unlink = atlas_shared::nid("sceKernelUnlink");
    assert!(
        both.contains(&format!("\"{unlink}\"  /* from ps5rs */")),
        "{both}"
    );
    assert!(both.contains(&format!("\"{stat}\"  /* since 1.05 (1.05-9.00) */")));
    assert!(both.contains("ps5rs at 955000000000") && both.contains(atlas_external::ps5rs::URL));
    assert!(!text.contains("ps5rs"), "{text}");
    // Every name ps5rs's: the file credits that list alone. The control is `both`, of two lists.
    let theirs = "Names from ps4libdoc";
    assert!(both.contains(theirs), "{both}");
    std::fs::write(&table, json!({"libraries": []}).to_string()).expect("write");
    let only = header();
    assert!(only.contains("Names from ps5rs at 955000000000"), "{only}");
    assert!(only.contains(&format!("\"{unlink}\"  /* from ps5rs */")));
    assert!(!only.contains(theirs) && !only.contains("dumps"), "{only}");
}

/// The names headers' lines that are neither a macro nor a comment.
fn stray(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|l| !l.starts_with(['#', ' ', '/']) && !l.is_empty())
        .collect()
}

/// ⚠ A names header declares no function: nothing knows a return type (ps4-abi decision-8): every
/// names header generated from orbdata's HEAD. The control: a declaration planted is found.
#[test]
fn a_names_header_declares_no_function() {
    let files = names_headers_on_disk();
    assert!(!files.is_empty(), "no names header");
    for name in files {
        let text = std::fs::read_to_string(include().join(&name)).expect("read");
        assert_eq!(
            Vec::<&str>::new(),
            stray(&text),
            "{name}: neither a macro nor a comment"
        );
    }
    assert_eq!(
        vec!["int sceKernelStat();"],
        stray("#define X 1\nint sceKernelStat();\n")
    );
}

// --- declarations from measurement alone (ps4-abi decision-14, ABI-39) ------------------------------------

const MEASURED_ONLY: &str = "sceTestMeasuredOnly";

/// A record meeting every condition of ps4-abi decision-14: floor 2 equal to ceiling 2, a pointer then an
/// integer, not variadic, float ceiling 0, and callers reading the return at 32 bits, as the callee
/// writes it.
fn declarable() -> Value {
    let fact = |value: u64, task: &str| {
        json!({"value": value, "callers": [], "source": "a test", "assumes": "a test",
               "method": "a test", "task": task})
    };
    let mut floor = fact(2, "ABI-1");
    floor.as_object_mut().expect("an object").remove("callers");
    json!({
        "nid": atlas_shared::nid(MEASURED_ONLY),
        "library": "libSceIme",
        "address": "0x10",
        "arity": {"floor": floor, "ceiling": fact(2, "ABI-7")},
        "float_arity": {"ceiling": fact(0, "ABI-38")},
        "stack_arity": {"ceiling": fact(0, "ABI-31")},
        "variadic": {"value": false, "method": "a test", "task": "ABI-6"},
        "classes": [
            {"position": 0, "class": "pointer", "method": "a test", "task": "ABI-1"},
            {"position": 1, "class": "int", "method": "a test", "task": "ABI-1"},
        ],
        "return_use": {"reads": {"32": 5}, "widest_read": 32, "address": 0, "sites": 5,
                       "source": "5 call sites", "task": "ABI-28"},
        "returns": [{"by": "instruction", "bits": 32, "import_value": false, "at": "0x20",
                     "ret_at": "0x24", "task": "ABI-18"}],
        "not_established": {"fields": "a test"},
        "assumptions": {"import_call_returns": "placeholder", "ceiling_from_first_call": false},
    })
}

/// libSceIme's header with `record` added under its NID, and the name known as it would be from
/// external/.
fn header_with(record: Value) -> String {
    let mut measured = measured_doc();
    let nid = atlas_shared::nid(MEASURED_ONLY);
    measured["functions"][&nid] = record;
    let known = [(nid, MEASURED_ONLY.to_string())].into_iter().collect();
    atlas_generate::generate::header_text(
        "libSceIme",
        &measured,
        &names_doc(),
        "names/libSceIme.yaml",
        "measured/libSceIme.json",
        &known,
        support::pinned().headers(),
    )
    .expect("generates")
}

/// The evidence of [`header_with`]'s header, flattened: every declaration's.
fn evidence_with(record: Value) -> String {
    let mut measured = measured_doc();
    let nid = atlas_shared::nid(MEASURED_ONLY);
    measured["functions"][&nid] = record;
    let known = [(nid, MEASURED_ONLY.to_string())].into_iter().collect();
    evidence_blocks(&measured, &names_doc(), &known)
        .into_iter()
        .map(|(e, d)| format!("{e}\n{d}\n"))
        .collect::<String>()
        .replace("\n * ", " ")
}

#[test]
fn test_a_function_meeting_decision_14_is_declared_from_its_measurement() {
    let text = header_with(declarable());
    assert!(
        text.contains(&format!("int32_t {MEASURED_ONLY}(void *, int64_t);")),
        "{text}"
    );
    assert!(evidence_with(declarable()).contains("DECLARED FROM MEASUREMENT ALONE (decision-14)"));
    assert!(text.contains(&format!(
        "/* evidence: abi.orbkit.dev/libSceIme/{MEASURED_ONLY}.html#evidence */"
    )));
    assert!(text.contains("1 function(s) with a known name and no names entry"));
    // And it compiles, in C and C++.
    let scratch = Scratch::new("measured-only");
    let dir = scratch.0.join("orbis");
    std::fs::create_dir_all(&dir).expect("mkdir");
    std::fs::write(dir.join("libSceIme.h"), &text).expect("write");
    std::fs::write(dir.join("types.h"), atlas_generate::generate::TYPES_H).expect("write");
    for cxx in [false, true] {
        let done = compile_header(&scratch.0, "libSceIme.h", cxx);
        assert!(
            done.status.success(),
            "{}",
            String::from_utf8_lossy(&done.stderr)
        );
    }
}

/// libSceIme's header with one more function, [`MEASURED_ONLY`] of [`declarable`]'s record with its
/// return unmeasured, declared by a names entry of the types `returns` and `param` (none: no list).
fn header_of_types(returns: &str, param: Option<&str>) -> String {
    let mut record = declarable();
    record["return_use"] = Value::Null;
    record["returns"] = Value::Null;
    let mut measured = measured_doc();
    measured["functions"][atlas_shared::nid(MEASURED_ONLY)] = record;
    let mut names = names_doc();
    let source = names["functions"][0]["sources"][0].clone();
    let mut both = source.clone();
    both["for"] = json!(["name", "type"]);
    let mut entry = json!({"function": MEASURED_ONLY, "returns": returns, "sources": [source]});
    if let Some(ty) = param {
        entry["params"] = json!([
            {"name": "start", "type": ty, "sources": [both.clone()]},
            {"name": "count", "type": "int64_t", "sources": [both]},
        ]);
    }
    names["functions"].as_array_mut().unwrap().push(entry);
    atlas_generate::generate::header_text(
        "libSceIme",
        &measured,
        &names,
        "names/libSceIme.yaml",
        "measured/libSceIme.json",
        &Default::default(),
        support::pinned().headers(),
    )
    .unwrap_or_else(|why| panic!("{returns} {param:?}: {why:?}"))
}

/// Whether `text` compiles as libSceIme.h, in C and in C++.
fn compiles(text: &str) -> [bool; 2] {
    let scratch = Scratch::new("function-pointers");
    let dir = scratch.0.join("orbis");
    std::fs::create_dir_all(&dir).expect("mkdir");
    std::fs::write(dir.join("libSceIme.h"), text).expect("write");
    std::fs::write(dir.join("types.h"), atlas_generate::generate::TYPES_H).expect("write");
    [false, true].map(|cxx| {
        compile_header(&scratch.0, "libSceIme.h", cxx)
            .status
            .success()
    })
}

/// atl-107.71: a function pointer is declared with its signature, as a parameter and as what the
/// function returns, and the header compiles in C and in C++. The controls: the same function with a
/// plain `void *`, whose header compiles and spells none, and the declaration with the name beside
/// the type, which compiles in neither.
#[test]
fn a_function_pointer_is_declared_around_its_name_and_a_name_beside_it_compiles_in_neither() {
    let f = MEASURED_ONLY;
    let plain = header_of_types("void *", Some("void *"));
    assert!(plain.contains(&format!("void * {f}(void *start, int64_t count);")));
    assert!(!plain.contains("(*start)"));
    assert_eq!([true, true], compiles(&plain));
    for (returns, param, declared) in [
        (
            "int32_t",
            Some("void *(*)(void *)"),
            format!("int32_t {f}(void *(*start)(void *), int64_t count);"),
        ),
        (
            "void (*)(int32_t)",
            Some("int32_t (**)(const struct stat *, ...)"),
            format!(
                "void (*{f}(int32_t (**start)(const struct stat *, ...), int64_t count))(int32_t);"
            ),
        ),
        (
            "void (*(*)(void (*)(void)))(SceImeParam *)",
            Some("void (*)(int32_t (*)(uint8_t[4]), char16_t)"),
            format!(
                "void (*(*{f}(void (*start)(int32_t (*)(uint8_t[4]), char16_t), int64_t count))\
                 (void (*)(void)))(SceImeParam *);"
            ),
        ),
        (
            "void (*)(int32_t)",
            None,
            format!("void (*{f}())(int32_t);"),
        ),
    ] {
        let text = header_of_types(returns, param);
        assert!(text.contains(&declared), "{declared} in {text}");
        if param.is_none() {
            assert!(
                text.contains(&format!("void (*{f}(...))(int32_t);")),
                "{text}"
            );
        }
        assert_eq!([true, true], compiles(&text), "{declared}");
        let beside = text.replace(&declared, &format!("{returns} {f}(int64_t count);"));
        let beside = if returns == "int32_t" {
            text.replace("(*start)(void *)", "(*)(void *) start")
        } else {
            beside
        };
        assert_ne!(text, beside);
        assert!(!compiles(&beside)[0], "{returns} {f}");
        if param.is_some() {
            assert!(!compiles(&beside)[1], "{returns} {f}");
        }
    }
}

/// `declarable()` with its floor from a run that answered one call instead of running it (ps4-abi ABI-144).
fn answered(record: &mut Value) {
    let floor = &mut record["arity"]["floor"];
    floor["planted"] = json!(
        "the call at 0x1782f to 0x95a0 answered, returning 0 without running, imports return 0"
    );
    floor["answered_calls"] = json!([{"at": "0x1782f", "target": "0x95a0"}]);
}

/// ps4-abi ABI-144 safeguard 1: a floor from an answered-call run is declared only with a ceiling it meets,
/// and its comment names the call answered and what the floor then assumes. The control: the same
/// record with a floor from a plain run carries no such sentence.
#[test]
fn a_floor_from_answered_calls_is_named_in_the_comment_and_declared_only_at_its_ceiling() {
    let flat = |t: &str| t.replace("\n * ", " ");
    let plain = flat(&header_with(declarable()));
    assert!(plain.contains(&format!(" {MEASURED_ONLY}(")), "{plain}");
    assert!(
        !evidence_with(declarable()).contains("floor from answered calls"),
        "{plain}"
    );
    let mut record = declarable();
    answered(&mut record);
    let text = flat(&header_with(record.clone()));
    assert!(
        text.contains(&format!("int32_t {MEASURED_ONLY}(void *, int64_t);")),
        "{text}"
    );
    let text = evidence_with(record.clone());
    assert!(
        text.contains(
            "floor from answered calls: the run that gave it answered the call at 0x1782f to \
             0x95a0 with 0 instead of running it"
        ),
        "{text}"
    );
    assert!(text.contains("callee-saved registers"), "{text}");
    assert!(text.contains("System V"), "{text}");
    assert!(
        text.contains("the path after a 0 return is one the function can take"),
        "{text}"
    );
    // Safeguard 2: alone, with no ceiling, it declares nothing; above the ceiling, nothing either.
    let mut alone = record.clone();
    alone["arity"]
        .as_object_mut()
        .expect("arity")
        .remove("ceiling");
    let text = flat(&header_with(alone));
    assert!(!text.contains(&format!(" {MEASURED_ONLY}(")), "{text}");
    assert!(text.contains("1 no arity ceiling"), "{text}");
    let mut above = record;
    above["arity"]["floor"]["value"] = json!(3);
    let text = flat(&header_with(above));
    assert!(!text.contains(&format!(" {MEASURED_ONLY}(")), "{text}");
    assert!(
        text.contains("1 floor above ceiling, a contradiction"),
        "{text}"
    );
}

/// The controls: each condition of ps4-abi decision-14 taken away in turn leaves the function undeclared,
/// and the header counts it under that condition.
#[test]
fn test_each_condition_of_decision_14_taken_away_leaves_the_function_undeclared() {
    type Perturb = Box<dyn Fn(&mut Value)>;
    let cases: Vec<(&str, Perturb)> = vec![
        (
            "no arity ceiling",
            Box::new(|r| {
                r["arity"].as_object_mut().expect("arity").remove("ceiling");
            }),
        ),
        (
            "floor below ceiling",
            Box::new(|r| r["arity"]["ceiling"]["value"] = json!(3)),
        ),
        (
            "variadic, or not measured",
            Box::new(|r| r["variadic"]["value"] = json!(true)),
        ),
        (
            "float arguments not bounded at 0",
            Box::new(|r| {
                r.as_object_mut().expect("record").remove("float_arity");
            }),
        ),
        (
            "a parameter whose class no use showed",
            Box::new(|r| {
                r["classes"].as_array_mut().expect("classes").pop();
            }),
        ),
        (
            "a parameter whose class the callee and its callers disagree on",
            Box::new(|r| r["caller_classes"] = caller_class(1, "pointer")),
        ),
        (
            "more than six integer arguments",
            Box::new(|r| {
                r["arity"]["floor"]["value"] = json!(7);
                r["arity"]["ceiling"]["value"] = json!(7);
            }),
        ),
        (
            "stack arguments not bounded at 0",
            Box::new(|r| r["stack_arity"]["ceiling"]["value"] = json!(1)),
        ),
        (
            "a floor only FreeBSD's syscall table gives, uncorroborated",
            Box::new(|r| r["arity"]["floor"]["kernel_table"] = kernel_table(538, "bindat", None)),
        ),
        (
            "return width not established",
            Box::new(|r| {
                r["return_use"]["reads"] = json!({"32": 5});
                r["returns"][0]["bits"] = json!(64);
            }),
        ),
    ];
    for (why, perturb) in cases {
        let mut record = declarable();
        perturb(&mut record);
        let text = header_with(record);
        assert!(
            !text.contains(&format!(" {MEASURED_ONLY}(")),
            "{why}: still declared\n{text}"
        );
        let flat = text.replace("\n * ", " ");
        assert!(
            flat.contains(&format!("1 {why}")),
            "{why}: not counted\n{text}"
        );
    }
}

/// What callers passed at `position` (ps4-abi ABI-41), as the ingest records it.
fn caller_class(position: u64, class: &str) -> Value {
    json!([{"position": position, "class": class, "sites": 3, "source": "3 call sites",
            "method": "a test", "assumes": "a test", "task": "ABI-41"}])
}

/// ps4-abi ABI-100: the control of the disagreement above — callers passing what the callee's use showed
/// leave the declaration as it was.
#[test]
fn callers_agreeing_with_the_callees_class_leave_the_declaration() {
    let mut record = declarable();
    record["caller_classes"] = caller_class(1, "int");
    let text = header_with(record);
    assert!(
        text.contains(&format!("int32_t {MEASURED_ONLY}(void *, int64_t);")),
        "{text}"
    );
}

/// A floor's `kernel_table` (ps4-abi ABI-89): both arguments counted only because they reached syscall
/// `nr`, which FreeBSD calls `name`, corroborated by the export `by` or by none.
fn kernel_table(nr: u64, name: &str, by: Option<&str>) -> Value {
    json!({"own_floor": null, "method": "a test", "assumes": "a test", "task": "ABI-89",
           "syscalls": [{"nr": nr, "kernel_arity": 2, "arguments": [0, 1],
                         "freebsd_name": name, "corroborated_by": by}]})
}

/// ps4-abi ABI-89 AC2: the floor of 2 rests on a planted Sony-reused number, 538, and the declaration it
/// would have given is refused (in the controls of ps4-abi decision-14 above). The control: the same floor
/// on 136, corroborated by an export named `mkdir`, is still declared, and says so.
#[test]
fn a_floor_the_table_gives_is_declared_only_when_an_export_corroborates_its_number() {
    let mkdir = atlas_shared::nid("mkdir");
    let record_of_mkdir = || {
        let mut record = declarable();
        record["arity"]["floor"]["kernel_table"] = kernel_table(136, "mkdir", Some(&mkdir));
        record
    };
    let text = header_with(record_of_mkdir());
    assert!(
        text.contains(&format!("int32_t {MEASURED_ONLY}(void *, int64_t);")),
        "{text}"
    );
    let flat = evidence_with(record_of_mkdir());
    assert!(
        flat.contains(&format!(
            "syscall 136 (FreeBSD's mkdir, arity 2), corroborated by export {mkdir}"
        )),
        "{text}"
    );

    let mut record = declarable();
    record["arity"]["floor"]["kernel_table"] = kernel_table(538, "bindat", None);
    let text = header_with(record);
    assert!(!text.contains(&format!(" {MEASURED_ONLY}(")), "{text}");
}

/// A names entry wins: a function the names file declares is never also declared from its
/// measurement, whatever the measurement allows.
#[test]
fn test_a_names_entry_wins_over_a_declaration_from_measurement() {
    let named = "sceImeParamInit";
    let nid = atlas_shared::nid(named);
    let mut measured = measured_doc();
    let mut record = declarable();
    record["nid"] = json!(nid);
    record["arity"]["floor"]["value"] = json!(1);
    record["arity"]["ceiling"]["value"] = json!(1);
    record["classes"].as_array_mut().expect("classes").pop();
    measured["functions"][&nid] = record;
    let known = [(nid, named.to_string())].into_iter().collect();
    let text = atlas_generate::generate::header_text(
        "libSceIme",
        &measured,
        &names_doc(),
        "names/libSceIme.yaml",
        "measured/libSceIme.json",
        &known,
        support::pinned().headers(),
    )
    .expect("generates");
    assert_eq!(1, text.matches(&format!(" {named}(")).count(), "{text}");
    assert!(!text.contains("DECLARED FROM MEASUREMENT ALONE"));
}

/// ps4-abi decision-17: a function meeting ps4-abi decision-14 whose name lacks the sce prefix is libc's to declare,
/// so it is counted and left undeclared. The control is
/// `test_a_function_meeting_decision_14_is_declared_from_its_measurement`: the same record under an
/// sce name is declared.
#[test]
fn a_name_without_the_sce_prefix_is_never_declared_from_its_measurement() {
    let name = "pthread_test_measured_only";
    let nid = atlas_shared::nid(name);
    let mut measured = measured_doc();
    let mut record = declarable();
    record["nid"] = json!(nid);
    measured["functions"][&nid] = record;
    let known = [(nid, name.to_string())].into_iter().collect();
    let text = atlas_generate::generate::header_text(
        "libSceIme",
        &measured,
        &names_doc(),
        "names/libSceIme.yaml",
        "measured/libSceIme.json",
        &known,
        support::pinned().headers(),
    )
    .expect("generates");
    assert!(!text.contains(&format!(" {name}(")), "{text}");
    let flat = text.replace("\n * ", " ");
    assert!(
        flat.contains("1 more have no sce prefix: libc declares them"),
        "{text}"
    );
}

// --- ps4-abi decision-19: Sony's exports without the sce prefix, after a console run -----------------------

const NONSCE_RUN: &str = "2026-09-27-nonsce-test";

/// libSceIme's module entry point, which its image exports without the sce prefix, named with
/// `sources` as the source of its function.
fn with_unprefixed(sources: Value) -> Map<String, Value> {
    let mut doc = names_doc();
    doc["functions"]
        .as_array_mut()
        .expect("functions")
        .push(json!({"function": "InitializeImeModule", "returns": "int64_t", "sources": sources}));
    doc
}

fn console_run(parts: &[&str], run: &str) -> Value {
    json!({"for": parts, "kind": "console-run", "run": run})
}

/// The generator over a scratch tree of names/, measured/ and hardware/, where hardware/ holds one
/// run directory per `(run, function)` whose record says the run called that function.
fn generated_with_runs(
    names: &Map<String, Value>,
    runs: &[(&str, &str)],
) -> (
    Result<std::collections::BTreeMap<String, String>, Refused>,
    Scratch,
) {
    let scratch = Scratch::new("unprefixed");
    let names_dir = scratch.0.join("names");
    let measured_dir = scratch.0.join("measured/ps4");
    std::fs::create_dir_all(&names_dir).expect("mkdir");
    std::fs::create_dir_all(&measured_dir).expect("mkdir");
    let library = names["library"].as_str().expect("a library");
    write_names(&names_dir.join(format!("{library}.yaml")), names);
    // The module entry point, exported without the sce prefix, measured without an arity.
    let mut measured = measured_doc();
    let entry = atlas_shared::nid("InitializeImeModule");
    measured["functions"][&entry] = json!({
        "nid": entry, "library": "libSceIme", "address": "0x1500",
        "variadic": {"value": false, "method": "prologue read", "task": "ABI-6"},
        "assumptions": {"ceiling_from_first_call": null, "import_call_returns": "placeholder"},
        "not_established": {"arity": "written for the tests"}});
    measured["library"] = library.into();
    for record in measured["functions"]
        .as_object_mut()
        .expect("functions")
        .values_mut()
    {
        record["library"] = library.into();
    }
    support::write_library(&measured_dir, &measured);
    for (run, function) in runs {
        let dir = scratch.0.join("hardware").join(run);
        std::fs::create_dir_all(&dir).expect("mkdir");
        let record = json!({"schema": atlas_format::runs::RUN_DIR_SCHEMA, "run": run,
                            "log": "run.klog", "targets": {},
                            "calls": {"init": {"function": function, "library": library}}});
        std::fs::write(dir.join("run.json"), record.to_string()).expect("write");
        std::fs::write(dir.join("run.klog"), "").expect("write");
    }
    let result = generate(
        &names_dir,
        &measured_dir,
        &[library.to_string()],
        support::pinned().headers(),
    );
    (result, scratch)
}

/// An export without the sce prefix that names/ backs with a console run which called it is declared
/// in <orbis/libSceIme.unprefixed.h>, never in <orbis/libSceIme.h>, which only points at it; the new
/// header compiles on its own in C and C++. The control is the same tree with the names entry taken
/// away: the export is still measured and still known, and no header declares it.
#[test]
fn an_export_without_the_sce_prefix_is_declared_in_its_own_header_after_a_console_run() {
    let names = with_unprefixed(json!([console_run(&["function", "returns"], NONSCE_RUN)]));
    let (result, scratch) = generated_with_runs(&names, &[(NONSCE_RUN, "InitializeImeModule")]);
    let files = result.expect("generates");
    let own = files
        .get("libSceIme.unprefixed.h")
        .expect("the header for exports without the sce prefix");
    assert!(own.contains("int64_t InitializeImeModule("), "{own}");
    assert!(own.contains("#include <orbis/libSceIme.h>"), "{own}");
    assert!(
        own.replace("\n * ", " ")
            .contains(&format!("called it (decision-19): {NONSCE_RUN}, recorded")),
        "{own}"
    );
    assert!(
        own.contains("/* evidence: abi.orbkit.dev/libSceIme/InitializeImeModule.html#evidence */"),
        "{own}"
    );
    assert!(
        evidence_in(&scratch)
            .replace("\n * ", " ")
            .contains(&format!(
                "source of the function and returns: console-run {NONSCE_RUN}"
            )),
        "{own}"
    );
    let sony = &files["libSceIme.h"];
    assert!(!sony.contains(" InitializeImeModule("), "{sony}");
    assert!(
        sony.replace("\n * ", " ")
            .contains("declared in <orbis/libSceIme.unprefixed.h>"),
        "{sony}"
    );
    let include = scratch.0.join("include");
    std::fs::create_dir_all(include.join("orbis")).expect("mkdir");
    for (name, text) in &files {
        std::fs::write(include.join("orbis").join(name), text).expect("write");
    }
    for cxx in [false, true] {
        let compiled = compile_header(&include, "libSceIme.unprefixed.h", cxx);
        assert!(
            compiled.status.success(),
            "{}",
            String::from_utf8_lossy(&compiled.stderr)
        );
    }

    // The control: no names entry, the same runs, and nothing declares it.
    let (result, _scratch) =
        generated_with_runs(&names_doc(), &[(NONSCE_RUN, "InitializeImeModule")]);
    let files = result.expect("generates");
    assert!(!files.contains_key("libSceIme.unprefixed.h"), "{files:?}");
    assert!(files
        .values()
        .all(|text| !text.contains(" InitializeImeModule(")));
}

/// atl-107.91: a library with a dot in its name has headers whose include guards are macros' names,
/// so each header compiles alone with every warning an error, in C and C++, and its guard is not
/// the one of the library with an underscore there. The control is the guard with the dot kept, as
/// it was written: the same header is refused. (A names header needs a list of known names; its guard
/// is tested beside `Target::guard`.)
#[test]
fn a_library_with_a_dot_in_its_name_has_headers_that_compile() {
    let run = json!([console_run(&["function", "returns"], NONSCE_RUN)]);
    let guards = |library: &str| {
        let mut names = with_unprefixed(run.clone());
        names.insert("library".into(), library.into());
        let (result, scratch) = generated_with_runs(&names, &[(NONSCE_RUN, "InitializeImeModule")]);
        let files = result.expect("generates");
        let include = scratch.0.join("include");
        std::fs::create_dir_all(include.join("orbis")).expect("mkdir");
        for (name, text) in &files {
            std::fs::write(include.join("orbis").join(name), text).expect("write");
        }
        let mut guards = Vec::new();
        for kind in ["h", "unprefixed.h"] {
            let header = format!("{library}.{kind}");
            let guard = files[&header]
                .lines()
                .find_map(|l| l.strip_prefix("#ifndef "))
                .expect("a guard")
                .to_string();
            for cxx in [false, true] {
                let compiled = compile_header(&include, &header, cxx);
                assert!(
                    compiled.status.success(),
                    "{header}: {}",
                    String::from_utf8_lossy(&compiled.stderr)
                );
            }
            guards.push(guard);
        }
        (guards, include, scratch)
    };
    let (dotted, include, _scratch) = guards("libSceIme.native");
    assert_eq!(
        dotted,
        [
            "ORBIS_LIBSCEIME_dot_NATIVE_H",
            "ORBIS_LIBSCEIME_dot_NATIVE_UNPREFIXED_H"
        ]
    );
    let (underscore, ..) = guards("libSceIme_native");
    assert!(underscore.iter().all(|g| !dotted.contains(g)));

    let header = include.join("orbis/libSceIme.native.h");
    let text = std::fs::read_to_string(&header).expect("written");
    std::fs::write(&header, text.replace("_dot_", ".")).expect("write");
    let compiled = compile_header(&include, "libSceIme.native.h", false);
    assert!(
        !compiled.status.success(),
        "a dot in a macro's name compiled"
    );
}

/// Each way the console run can fail to back the declaration refuses the header: a run that is not
/// under hardware/, a run that called another function, and a function backed by a reading rather
/// than a run. The control is the first test's tree, which generates.
#[test]
fn a_declaration_without_the_sce_prefix_is_refused_unless_a_recorded_run_called_it() {
    let names = with_unprefixed(json!([console_run(&["function", "returns"], NONSCE_RUN)]));
    let (result, _s) =
        generated_with_runs(&names, &[("2026-09-27-another", "InitializeImeModule")]);
    let why = result.expect_err("a run not recorded").0;
    assert!(why.contains("no run of that id under hardware/"), "{why}");
    let (result, _s) = generated_with_runs(&names, &[(NONSCE_RUN, "FinalizeImeModule")]);
    let why = result.expect_err("a run that called something else").0;
    assert!(
        why.contains("records a call of InitializeImeModule"),
        "{why}"
    );
    let reading = with_unprefixed(json!([{"for": ["function", "returns"], "kind": "reading",
                                          "image": "libSceIme.sprx", "at": "0x0"}]));
    let (result, _s) = generated_with_runs(&reading, &[(NONSCE_RUN, "InitializeImeModule")]);
    let why = result.expect_err("a reading, not a run").0;
    assert!(why.contains("not-sce"), "{why}");
    let (result, _s) = generated_with_runs(&names, &[(NONSCE_RUN, "InitializeImeModule")]);
    result.expect("the control generates");
}

/// ps4-abi decision-17 still decides a name FreeBSD's libc declares: a console run does not make it ours. The
/// pinned trees have a page for getpid and none for getargc, so the same entry and the same run are
/// refused for one and accepted for the other.
#[test]
fn a_console_run_does_not_make_a_name_libc_declares_ours() {
    let entry = |name: &str| {
        json!({"function": name, "returns": "int32_t",
               "sources": [console_run(&["function", "returns"], NONSCE_RUN)]})
    };
    let call = |function: &str| atlas_format::runs::RunCall {
        run: NONSCE_RUN.into(),
        tag: "t".into(),
        function: function.into(),
        library: Some("libkernel".into()),
        method: "call".into(),
        task: None,
        log: String::new(),
        lines: Vec::new(),
    };
    let fault = |name: &str| {
        atlas_generate::generate::unprefixed_fault(
            &entry(name),
            "names/libkernel.yaml",
            Some(shared_docs()),
            &[call(name)],
        )
    };
    let why = fault("getpid").expect("libc's");
    assert!(why.contains("decision-17"), "{why}");
    assert_eq!(None, fault("getargc"));
}

/// Every function a header's text declares, with its declaration line.
fn declared_functions(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let Some(open) = line.find('(') else { continue };
        if !line.trim_end().ends_with(");") || line.starts_with([' ', '#', '/']) {
            continue;
        }
        let function = line[..open]
            .rsplit(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .next()
            .unwrap_or("");
        out.push((function.to_string(), line.to_string()));
    }
    out
}

/// ps4-abi decision-17 over the committed headers: every function declared outside a `.unprefixed.h` is
/// Sony's own API, and every one declared in one lacks the prefix, in a header that cites a console
/// run (ps4-abi decision-19). The control is `declared_functions` finding a header's functions at all.
#[test]
fn every_committed_declaration_has_the_sce_prefix() {
    assert!(declared_functions(&kernel_header())
        .iter()
        .any(|(f, _)| f == "sceKernelStat"));
    for name in headers_on_disk() {
        let text = std::fs::read_to_string(include().join(&name)).expect("readable");
        let unprefixed = name.ends_with(".unprefixed.h");
        for (function, line) in declared_functions(&text) {
            assert_eq!(
                !unprefixed,
                atlas_choices::names::is_sony_api(&function),
                "{name}: {line}"
            );
        }
        if unprefixed {
            assert!(
                text.contains("each declared because a console run"),
                "{name}"
            );
        }
    }
}

// --- ps4-abi decision-18: each name's source travels with its declaration ---------------------------------

/// Every source in names/ reaches the header beside what it backs. The control: a parameter without
/// a source in the test document says nothing of one.
#[test]
fn each_source_is_named_beside_what_it_backs() {
    let block = kernel_evidence()
        .into_iter()
        .find(|(_, d)| d.contains(" sceKernelStat("))
        .expect("sceKernelStat is declared");
    let joined = block.0.replace("\n * ", " ");
    assert!(
        joined.contains(
            "source of the returns: freebsd 5ed7eb0d97ba4436218e810f61bd059acba984c2 \
             sys/kern/syscalls.master:366"
        ),
        "{joined}"
    );
    assert!(
        joined.contains("param 0 (path): source of the name and type: freebsd"),
        "{joined}"
    );
    let mut doc = names_doc();
    function_of(&mut doc, "sceImeGetPanelSize")["params"][0]
        .as_object_mut()
        .expect("a parameter")
        .remove("sources");
    let measured = measured_doc();
    let faults = atlas_choices::names::check_all(
        &doc,
        Some(&measured),
        None,
        &[],
        support::pinned().headers(),
    );
    assert!(
        faults.iter().any(|f| f.code == "missing-source"),
        "{faults:?}"
    );
}

/// ps4-abi ABI-76, decision-38: a name for an unexported function is a reading aid, never a declaration: it
/// lives in annotations/, which the generator never reads (its code names no such directory), and
/// a label left in names/ refuses the header, pointing there. The control: the same names without
/// it generate the header.
#[test]
fn labels_live_in_annotations_which_the_generator_never_reads() {
    // The generator's code: generate.rs and each of its parts, every one read.
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![src.join("generate.rs")];
    files.extend(
        std::fs::read_dir(src.join("generate"))
            .expect("src/generate/")
            .map(|e| e.expect("an entry").path()),
    );
    assert!(files.len() > 5, "{files:?}");
    for file in &files {
        let code = std::fs::read_to_string(file).expect("a source file");
        assert!(!code.contains("annotations"), "{}", file.display());
    }
    let measured = measured_doc();
    let generate = |doc: &Map<String, Value>| {
        atlas_generate::generate::header_text(
            "libSceIme",
            &measured,
            doc,
            "names/libSceIme.yaml",
            "measured/libSceIme.json",
            &Default::default(),
            support::pinned().headers(),
        )
    };
    assert_eq!(header(), generate(&names_doc()).expect("the control"));
    let mut labelled = names_doc();
    labelled.insert(
        "labels".into(),
        json!([{"address": "0x7ab0", "name": "ime_helper", "sources": [
            {"for": ["name"], "kind": "reading", "image": "libSceIme.sprx", "at": "0x7ab0"}]}]),
    );
    let refused = generate(&labelled).expect_err("a label in names/ is refused");
    assert!(refused.0.contains("label-in-names"), "{}", refused.0);
}

// --- ps4-abi decision-24: documentation above the declarations (ps4-abi ABI-45) -----------------------------------

const RUN: &str = "2026-09-24-orb93b";

/// The test names document with a person's doc on sceImeGetPanelSize, its `width` and `height`, and
/// on sceImeClose, whose declaration is the `#ifdef` pair; each doc sourced by a console run.
fn documented_names() -> Map<String, Value> {
    let run = json!({"for": ["doc"], "kind": "console-run", "run": RUN});
    let mut doc = names_doc();
    let panel = function_of(&mut doc, "sceImeGetPanelSize");
    panel["doc"] = json!("Writes the panel's width and height.");
    panel["sources"]
        .as_array_mut()
        .expect("sources")
        .push(run.clone());
    for (i, text) in [(1, "where the width goes"), (2, "where the height goes")] {
        panel["params"][i]["doc"] = json!(text);
        panel["params"][i]["sources"]
            .as_array_mut()
            .expect("sources")
            .push(run.clone());
    }
    let close = function_of(&mut doc, "sceImeClose");
    close["doc"] = json!("Closes the IME.");
    close["sources"].as_array_mut().expect("sources").push(run);
    doc
}

fn documented_header() -> String {
    atlas_generate::generate::header_text(
        "libSceIme",
        &measured_doc(),
        &documented_names(),
        "names/libSceIme.yaml",
        "measured/libSceIme.json",
        &Default::default(),
        support::pinned().headers(),
    )
    .expect("the documented names generate")
}

/// The lines directly above the first line that starts with `declaration`, back to the provenance
/// comment's first line.
fn above<'t>(text: &'t str, declaration: &str) -> Vec<&'t str> {
    let lines: Vec<&str> = text.lines().collect();
    let at = lines
        .iter()
        .position(|l| l.starts_with(declaration))
        .unwrap_or_else(|| panic!("{declaration} is not declared"));
    let start = lines[..at]
        .iter()
        .rposition(|l| l.starts_with("/* "))
        .expect("a provenance comment");
    lines[start..at].to_vec()
}

/// A person's doc becomes a `/** */` block with `@brief` and `@param`, the last comment before the
/// declaration and after the provenance comment, which is unchanged. The control: the same file
/// without the docs has no block at all, and the header is the one it was.
#[test]
fn a_persons_doc_is_the_block_directly_above_the_declaration() {
    let text = documented_header();
    let lines = above(&text, "int32_t sceImeGetPanelSize(");
    let open = lines.iter().position(|l| *l == "/**").expect("a /** block");
    assert_eq!(Some(&" */"), lines.last(), "{lines:#?}");
    assert_eq!(
        lines[..open],
        ["/* evidence: abi.orbkit.dev/libSceIme/sceImeGetPanelSize.html#evidence */"],
        "{lines:#?}"
    );
    let block = lines[open..].join("\n");
    assert_eq!(
        "/**\n * @brief Writes the panel's width and height.\n *\n * @param width where the \
         width goes\n * @param height where the height goes\n */",
        block
    );
    // The evidence names the doc's run.
    let provenance = evidence(&measured_doc(), &documented_names());
    assert!(provenance.contains(&format!("source of the doc: console-run {RUN}")));
    let plain = header();
    assert!(!plain.contains("/**"), "a block with nothing to say");
    assert!(!plain.contains("Descriptions marked FreeBSD"));
    assert!(
        !text.contains("Descriptions marked FreeBSD"),
        "no FreeBSD text, no licence"
    );
}

#[test]
fn a_description_after_the_first_sentence_is_its_own_paragraph() {
    let mut names = documented_names();
    function_of(&mut names, "sceImeGetPanelSize")["doc"] =
        json!("Writes the panel's width and height. Processes pending events. Invokes callbacks.");
    let text = atlas_generate::generate::header_text(
        "libSceIme",
        &measured_doc(),
        &names,
        "names/libSceIme.yaml",
        "measured/libSceIme.json",
        &Default::default(),
        support::pinned().headers(),
    )
    .expect("header");
    assert!(text.contains(
        " * @brief Writes the panel's width and height.\n *\n * Processes pending events. Invokes callbacks."
    ));
    let control = documented_header();
    assert!(!control.contains(" * Processes pending events."));
    assert!(control.contains(" * @brief Closes the IME.\n */"));
}

/// `sceImeClose()` is an `#ifdef` pair; a comment is not attached across a directive, so the block
/// is written inside each branch, directly above each declaration.
#[test]
fn an_unspecified_declaration_carries_the_block_in_each_branch() {
    let text = documented_header();
    for declaration in ["int32_t sceImeClose(...);", "int32_t sceImeClose();"] {
        let lines = above(&text, declaration);
        let n = lines.len();
        assert_eq!(
            [" * @brief Closes the IME.", " */"],
            lines[n - 2..],
            "{declaration}: {lines:#?}"
        );
    }
}

/// The dump of every declaration named `name` in a translation unit that includes `header` alone.
fn ast_dump(include_dir: &Path, header: &str, name: &str, cxx: bool) -> String {
    let filter = format!("-ast-dump-filter={name}");
    let out = compile_for_the_console(
        include_dir,
        if cxx { "only.cc" } else { "only.c" },
        &format!("#include <orbis/{header}>\n"),
        cxx,
        &["-fsyntax-only", "-Xclang", "-ast-dump", "-Xclang", &filter],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// ⚠ Where clangd reads it, checked by the pinned clang itself: the doc is the comment clang attaches
/// to the declaration, in C and in C++. The control: a declaration with no block has none attached,
/// so the provenance comment above it is not taken for documentation.
#[test]
fn clang_attaches_the_block_to_the_declaration() {
    let (result, scratch) = generated(Some(&documented_names()), None);
    result.expect("generates");
    let include = scratch.0.join("include");
    for cxx in [false, true] {
        let panel = ast_dump(&include, "libSceIme.h", "sceImeGetPanelSize", cxx);
        assert!(panel.contains("FullComment"), "{panel}");
        assert!(
            panel.contains("Writes the panel's width and height."),
            "{panel}"
        );
        assert!(panel.contains("ParamCommandComment"), "{panel}");
        let close = ast_dump(&include, "libSceIme.h", "sceImeClose", cxx);
        assert!(close.contains("Closes the IME."), "{close}");
        let open = ast_dump(&include, "libSceIme.h", "sceImeOpen", cxx);
        assert!(open.contains("FunctionDecl"), "{open}");
        assert!(!open.contains("FullComment"), "{open}");
    }
}

/// FreeBSD's descriptions from the pinned trees alone (tests/kernel), loaded once.
fn shared_docs() -> &'static atlas_external::freebsd_doc::Docs {
    kernel::pinned_docs()
}

/// The synthetic libkernel's header (tests/kernel), with `names` in place of its names file, and
/// FreeBSD's descriptions when `with_docs`.
fn kernel_generated(names: &Map<String, Value>, with_docs: bool) -> String {
    kernel::header(
        &kernel::measured(),
        names,
        with_docs,
        support::pinned().headers(),
    )
}

/// The synthetic libkernel's names file (tests/kernel).
fn kernel_names() -> Map<String, Value> {
    kernel::names()
}

/// sceKernelMunmap, an errno wrapper of munmap(2) whose page agrees with the measurement (the synthetic
/// libkernel's, tests/kernel), carries the pinned FreeBSD's one line, the errno sentence, then the
/// line's reference, and the licence once at the top. The controls: without FreeBSD's descriptions
/// there is no block and no licence; a person's doc replaces FreeBSD's text and keeps the errno
/// sentence.
#[test]
fn freebsds_description_is_carried_with_its_reference_where_the_page_agrees() {
    let text = kernel_generated(&kernel_names(), true);
    let lines = above(&text, "int sceKernelMunmap(");
    let open = lines.iter().position(|l| *l == "/**").expect("a block");
    let block = lines[open..].join("\n").replace("\n * ", " ");
    assert!(block.contains("@brief remove a mapping"), "{block}");
    assert!(
        block.contains("FreeBSD munmap(2) at 5ed7eb0d97ba (lib/libc/sys/munmap.2), matched by"),
        "{block}"
    );
    assert!(
        block.contains("Sony's behaviour is not measured."),
        "{block}"
    );
    assert!(
        block.contains(atlas_external::freebsd_doc::ERRNO),
        "{block}"
    );
    // The facts first, whose the brief is last (the control: the old order had it before ERRNO).
    let errno = block
        .find(atlas_external::freebsd_doc::ERRNO)
        .expect("errno");
    assert!(
        errno < block.find("FreeBSD munmap(2)").expect("the reference"),
        "{block}"
    );
    assert!(
        block.ends_with("Sony's behaviour is not measured.\n */"),
        "{block}"
    );
    let top = &text[..text.find("*/").expect("the top comment")];
    assert_eq!(1, text.matches("Descriptions marked FreeBSD").count());
    assert!(top.contains("Descriptions marked FreeBSD"));

    let bare = kernel_generated(&kernel_names(), false);
    // A person's doc elsewhere in names/ still has its block; only FreeBSD's are gone.
    assert!(!above(&bare, "int sceKernelMunmap(").contains(&"/**"));
    assert!(!bare.contains("FreeBSD munmap(2)"));
    assert!(!bare.contains("Descriptions marked FreeBSD"));
    // The evidence link is the same with or without the block.
    let provenance = |t: &str| above(t, "int sceKernelMunmap(")[0].to_string();
    assert_eq!(provenance(&bare), provenance(&text));

    let mut names = kernel_names();
    let munmap = function_of(&mut names, "sceKernelMunmap");
    munmap["doc"] = json!("Unmaps the range.");
    munmap["sources"]
        .as_array_mut()
        .expect("sources")
        .push(json!({"for": ["doc"], "kind": "console-run", "run": RUN}));
    let mine = kernel_generated(&names, true);
    let lines = above(&mine, "int sceKernelMunmap(");
    let open = lines.iter().position(|l| *l == "/**").expect("a block");
    let block = lines[open..].join("\n");
    assert!(block.contains("@brief Unmaps the range."), "{block}");
    assert!(!block.contains("FreeBSD"), "{block}");
    assert!(
        block.contains(atlas_external::freebsd_doc::ERRNO),
        "{block}"
    );
}

/// ps4-abi ABI-130: sceKernelUsleep converts errno itself, outside the errno-wrapper template and the
/// errno-return forwarder, and its block carries the errno sentence (over the synthetic libkernel,
/// tests/kernel). The control: the same record without its errno_conversion carries none.
#[test]
fn an_errno_conversion_found_anywhere_carries_the_errno_sentence() {
    let mut measured = kernel::measured();
    let usleep = atlas_shared::nid("sceKernelUsleep");
    let block = |measured: &Value| {
        let text = kernel::header(measured, &kernel_names(), true, support::pinned().headers());
        let lines = above(&text, "int32_t sceKernelUsleep(");
        let open = lines.iter().position(|l| *l == "/**").expect("a block");
        lines[open..].join("\n").replace("\n * ", " ")
    };
    let record = &measured["functions"][&usleep];
    assert!(record["errno_conversion"].is_object(), "{record}");
    assert!(record["errno_wrapper"].is_null() && record["forwarder"].is_null());
    let with = block(&measured);
    assert!(with.contains(atlas_external::freebsd_doc::ERRNO), "{with}");
    measured["functions"][&usleep]
        .as_object_mut()
        .expect("a record")
        .remove("errno_conversion");
    let without = block(&measured);
    assert!(!without.contains("0x80020000 | errno"), "{without}");
}

/// The page is taken only where it agrees with the measurement: munmap(2) takes two arguments, and
/// a record whose floor is three matches no page. The control is the record as written (the
/// synthetic libkernel's, tests/kernel).
#[test]
fn a_page_that_disagrees_with_the_measurement_describes_nothing() {
    let measured = kernel::measured();
    let nid = atlas_shared::nid("sceKernelMunmap");
    let known = |n: &str| (n == nid).then(|| "sceKernelMunmap".to_string());
    let record = measured["functions"][&nid].clone();
    let found = shared_docs()
        .describe(&nid, &record, Some("sceKernelMunmap"), &known)
        .expect("munmap(2) agrees");
    assert_eq!("munmap", found.description.name);
    let mut perturbed = record;
    perturbed["arity"]["floor"]["value"] = json!(3);
    assert_eq!(
        None,
        shared_docs().describe(&nid, &perturbed, Some("sceKernelMunmap"), &known)
    );
}

// --- SDK gates (ps4-abi ABI-112) ---------------------------------------------------------------------------

fn gated(differs: Value, lower_floor: Value) -> Value {
    json!({"sdk_gates": {
        "gates": [{"in": "0x14aa0", "at": "0x14ac8", "condition": "jbe", "constant": "0x07ffffff",
                   "threshold": "0x08000000"}],
        "arms": [
            {"sdk": {"from": null, "below": "0x08000000"}, "planted": "0x07ffffff",
             "floor": lower_floor, "syscalls": [240], "stub_calls": [], "end": "returned"},
            {"sdk": {"from": "0x08000000", "below": null}, "planted": "0x08000000",
             "floor": null, "syscalls": [240], "stub_calls": [], "end": "returned"}],
        "differs": differs,
        "declared": {"from": "0x08000000", "below": null}}})
}

/// A fact the arms have differently is shown arm by arm and never as one; the control, arms that
/// agree, shows no arm at all. A function without a gate says nothing of one.
#[test]
fn a_gated_declaration_names_each_arm_where_they_differ() {
    let lines = atlas_generate::generate::gate_lines(&gated(json!(["floor"]), json!(1)))
        .expect("a gated function has lines");
    let text = lines.join("\n");
    assert!(text.contains("jbe 0x07ffffff at 0x14ac8"), "{text}");
    assert!(
        text.contains("declared arm's, SDK 0x08000000 and above"),
        "{text}"
    );
    assert!(text.contains("arm SDK below 0x08000000: floor 1"), "{text}");
    assert!(
        text.contains("arm SDK 0x08000000 and above: floor null"),
        "{text}"
    );
    let same = atlas_generate::generate::gate_lines(&gated(json!([]), Value::Null))
        .expect("a gated function has lines")
        .join("\n");
    assert!(!same.contains("arm SDK"), "{same}");
    assert!(same.contains("the same floor"), "{same}");
    assert_eq!(None, atlas_generate::generate::gate_lines(&json!({})));
}

// --- no wchar_t in Sony's API (ATL-43) -----------------------------------------------------------

/// Whether `text` spells `wchar_t` (or a typedef whose chain reaches it) as a word.
fn spells_wchar_t(text: &str) -> bool {
    atlas_choices::names::spells_wchar_t(text)
}

/// Every header and manual page the generator writes from the reference spells no `wchar_t`: its
/// width is the toolchain's (4 bytes for FreeBSD, 2 for Sony's x86_64-scei-ps4). The control: the
/// scan finds it in a header that does spell it.
#[test]
fn no_generated_output_spells_wchar_t() {
    let mut scanned = 0;
    for dir in ["include", "man"] {
        for (path, bytes) in support::files_under(&root().join(dir)) {
            let text = String::from_utf8_lossy(&bytes);
            assert!(!spells_wchar_t(&text), "{dir}/{path} spells wchar_t");
            scanned += 1;
        }
    }
    assert!(scanned > 0, "no output");
    assert!(spells_wchar_t(&header().replace("uint32_t *", "wchar_t *")));
}

/// A names file that spells wchar_t generates nothing: the check refuses it first, with the hint.
/// The control: the same file with char16_t generates a header that compiles in C and in C++, with
/// `<uchar.h>` included for C, and a header that spells no char16_t includes no `<uchar.h>`.
#[test]
fn wchar_t_is_refused_before_a_header_is_written_and_char16_t_is_declared() {
    let with = |spelling: &str| {
        let mut doc = names_doc();
        function_of(&mut doc, "sceImeGetPanelSize")["params"][1]["type"] = json!(spelling);
        doc
    };
    let (result, _scratch) = generated(Some(&with("const wchar_t *")), None);
    let refused = result.expect_err("refused");
    assert!(
        refused.0.contains("wide-char-type") && refused.0.contains("char16_t"),
        "{refused}"
    );

    let (result, scratch) = generated(Some(&with("char16_t *")), None);
    result.expect("char16_t generates");
    let text = std::fs::read_to_string(scratch.0.join("include/orbis/libSceIme.h")).expect("read");
    assert!(text.contains("char16_t *width"), "{text}");
    assert!(
        text.contains(
            "#include <orbis/types.h>\n#ifndef __cplusplus\n#include <uchar.h>\n#endif\n"
        ),
        "{text}"
    );
    assert!(!spells_wchar_t(&text), "{text}");
    for cxx in [false, true] {
        let done = compile_header(&scratch.0.join("include"), "libSceIme.h", cxx);
        assert!(
            done.status.success(),
            "C++: {cxx}: {}",
            String::from_utf8_lossy(&done.stderr)
        );
    }
    assert!(!header().contains("<uchar.h>"));
}

/// Saved POSIX spellings keep their names and obtain their declarations from the pinned
/// catalog. Every generated header compiles in both languages; removing its new declaration
/// fails on that type, rather than on an unrelated guard or measurement assertion.
#[test]
fn catalog_prototype_headers_compile_in_c_and_cxx_with_removed_declaration_controls() {
    for (spelling, bits) in [
        ("pid_t", 32),
        ("off_t", 64),
        ("mode_t", 16),
        ("sigset_t *", 64),
        ("struct sigaction *", 64),
        ("const timespec *", 64),
        ("timeval *", 64),
    ] {
        let mut doc = names_doc();
        function_of(&mut doc, "sceImeClose")["returns"] = json!(spelling);
        function_of(&mut doc, "sceImeGetPanelSize")["params"][1]["type"] =
            json!(if spelling.ends_with('*') {
                spelling.to_string()
            } else {
                format!("{spelling} *")
            });
        let mut measured = measured_doc();
        let record = &mut measured["functions"][atlas_shared::nid("sceImeClose")];
        record["return_use"] = Value::Null;
        record["returns"][0]["bits"] = json!(bits);
        let (result, scratch) = generated(Some(&doc), Some(&measured));
        result.unwrap_or_else(|e| panic!("{spelling}: {e}"));
        let path = scratch.0.join("include/orbis/libSceIme.h");
        let header = std::fs::read_to_string(&path).unwrap();
        assert!(
            header.contains(&format!("{spelling} sceImeClose("))
                || header.contains(&format!("{spelling}sceImeClose(")),
            "{header}"
        );
        let declarations =
            atlas_choices::names::header_declarations(&doc, support::pinned().headers()).unwrap();
        assert!(!declarations.is_empty(), "{spelling}");
        // A consumer needs the header structure's definition too, not just an opaque tag.
        let use_type = if spelling == "struct sigaction *" {
            "_Static_assert(sizeof(struct sigaction) > 0, \"catalog structure\");\n"
        } else {
            ""
        };
        let complete = format!("{header}{use_type}");
        std::fs::write(&path, &complete).unwrap();
        for cxx in [false, true] {
            let done = compile_header(&scratch.0.join("include"), "libSceIme.h", cxx);
            assert!(
                done.status.success(),
                "{spelling}, C++={cxx}: {}",
                String::from_utf8_lossy(&done.stderr)
            );
        }
        let removed = complete.replace(declarations.trim_end(), "");
        assert_ne!(removed, complete);
        std::fs::write(&path, removed).unwrap();
        for cxx in [false, true] {
            let done = compile_header(&scratch.0.join("include"), "libSceIme.h", cxx);
            let error = String::from_utf8_lossy(&done.stderr);
            assert!(!done.status.success(), "removed {spelling}, C++={cxx}");
            let (base, _, _) = atlas_choices::described::type_base(spelling).unwrap();
            assert!(error.contains(&base), "{error}");
        }
    }
}

/// atl-107.89: an opaque structure two functions point to is declared once, as an incomplete type,
/// and the header compiles as C and as C++. The controls: its declaration taken away, its size asked
/// for, and arithmetic on a pointer to it do not compile.
#[test]
fn an_opaque_structure_is_declared_once_in_c_and_cxx_with_layout_controls() {
    let mut doc = names_doc();
    let entry = json!({"structure": "SceImeDevice",
        "id": format!("str_{}", "5a".repeat(32)), "opaque": true,
        "sources": [{"for": ["structure"], "kind": "reading", "image": "libSceIme.sprx",
            "at": "0x0", "note": "a source written for a test"}]});
    match doc["structures"].as_array_mut() {
        Some(list) => list.push(entry),
        None => doc["structures"] = json!([entry]),
    }
    function_of(&mut doc, "sceImeGetPanelSize")["params"][0]["type"] = json!("SceImeDevice *");
    function_of(&mut doc, "sceImeGetPanelSize")["params"][1]["type"] = json!("SceImeDevice **");
    let (result, scratch) = generated(Some(&doc), None);
    result.unwrap_or_else(|e| panic!("{e}"));
    let include = scratch.0.join("include");
    let path = include.join("orbis/libSceIme.h");
    let header = std::fs::read_to_string(&path).unwrap();
    let declaration = "typedef struct SceImeDevice SceImeDevice;";
    assert_eq!(1, header.matches(declaration).count(), "{header}");
    assert!(!header.contains("struct SceImeDevice {"), "{header}");
    let compiles = |text: &str, cxx| {
        std::fs::write(&path, text).unwrap();
        let done = compile_header(&include, "libSceIme.h", cxx);
        let error = String::from_utf8_lossy(&done.stderr).into_owned();
        done.status.success().then_some(()).ok_or(error)
    };
    for cxx in [false, true] {
        compiles(&header, cxx).unwrap_or_else(|e| panic!("C++={cxx}: {e}"));
        for bad in [
            header
                .replace(declaration, "")
                .replace("struct SceImeDevice;", ""),
            format!("{header}enum {{ SIZE = sizeof(SceImeDevice) }};\n"),
            format!(
                "{header}static inline SceImeDevice *next(SceImeDevice *d) {{ return d + 1; }}\n"
            ),
        ] {
            let error = compiles(&bad, cxx).expect_err("a control compiles");
            assert!(error.contains("SceImeDevice"), "{error}");
        }
    }
}

#[test]
fn every_scalar_prototype_header_compiles_with_unknown_type_control() {
    for (spelling, _) in atlas_choices::described::SCALARS {
        if *spelling == "wchar_t" {
            continue;
        }
        let mut doc = names_doc();
        function_of(&mut doc, "sceImeGetPanelSize")["params"][1]["type"] =
            json!(format!("const {spelling} *"));
        let (result, scratch) = generated(Some(&doc), None);
        result.unwrap_or_else(|e| panic!("{spelling}: {e}"));
        for cxx in [false, true] {
            let done = compile_header(&scratch.0.join("include"), "libSceIme.h", cxx);
            assert!(
                done.status.success(),
                "{spelling}, C++={cxx}: {}",
                String::from_utf8_lossy(&done.stderr)
            );
        }
    }
    let mut doc = names_doc();
    function_of(&mut doc, "sceImeGetPanelSize")["params"][1]["type"] =
        json!("SyntheticNoDeclaration *");
    let (result, _) = generated(Some(&doc), None);
    assert!(result.unwrap_err().0.contains("undeclared-type"));
}

/// decision-24: a set of one's own is a type. Its header writes `typedef int32_t
/// SceCommonDialogStatus;` before the structures and the prototypes, and its values as `#define`s
/// after them; a function returns it and another takes a pointer to it, and the header compiles in
/// C and in C++ with every warning an error, the set its base's size. The control: the same
/// spellings with no set of that name are refused, a type nothing can size.
#[test]
fn a_set_of_ones_own_is_a_type_the_header_declares() {
    let source = json!([{"for": ["value", "name"], "kind": "reading", "image": "libSceIme.sprx",
                         "at": "0x0", "note": "a source written for a test"}]);
    let mut doc = names_doc();
    function_of(&mut doc, "sceImeClose")["returns"] = json!("SceCommonDialogStatus");
    function_of(&mut doc, "sceImeGetPanelSize")["params"][1]["type"] =
        json!("SceCommonDialogStatus *");
    let generate_with = |doc: &Map<String, Value>| {
        let scratch = Scratch::new("set-type");
        let names_dir = scratch.0.join("names");
        let measured_dir = scratch.0.join("measured/ps4");
        std::fs::create_dir_all(&names_dir).expect("mkdir");
        std::fs::create_dir_all(&measured_dir).expect("mkdir");
        std::fs::write(
            names_dir.join("libSceIme.yaml"),
            atlas_choices::names::write(doc, ""),
        )
        .expect("write");
        support::write_library(&measured_dir, &measured_doc());
        let files = generate(
            &names_dir,
            &measured_dir,
            &["libSceIme".to_string()],
            support::pinned().headers(),
        );
        (files, scratch)
    };
    // The control first: no set of the name.
    let (refused, _) = generate_with(&doc);
    let why = format!("{:?}", refused.expect_err("refused"));
    assert!(why.contains("unknown-type"), "{why}");
    doc.insert(
        "constants".into(),
        json!([{"set": "SceCommonDialogStatus", "kind": "enum", "base": "int32_t", "values": [
            {"value": 0, "name": "SCE_COMMON_DIALOG_STATUS_NONE", "sources": source},
            {"value": 1, "name": "SCE_COMMON_DIALOG_STATUS_RUNNING", "sources": source},
            {"value": 2, "name": "SCE_COMMON_DIALOG_STATUS_FINISHED", "sources": source},
        ]}]),
    );
    function_of(&mut doc, "sceImeClose")["returns_doc"] = json!("The current status.");
    function_of(&mut doc, "sceImeClose")["sources"].as_array_mut().expect("sources")
        .push(json!({"for": ["returns_doc"], "kind": "reading", "image": "libSceIme.sprx", "at": "0x0"}));
    let (files, scratch) = generate_with(&doc);
    let files = files.expect("generates");
    let text = &files["libSceIme.h"];
    assert!(text.contains(" * @return The current status.\n *\n *         One of SCE_COMMON_DIALOG_STATUS_NONE, SCE_COMMON_DIALOG_STATUS_RUNNING, or\n *         SCE_COMMON_DIALOG_STATUS_FINISHED."), "{text}");
    let mut control = doc.clone();
    function_of(&mut control, "sceImeClose")["returns"] = json!("int32_t");
    let control = generate_with(&control).0.expect("ordinary return");
    assert!(!control["libSceIme.h"].contains("One of SCE_COMMON_DIALOG_STATUS"));
    assert!(control["libSceIme.h"].contains(" * @return The current status.\n */"));
    let mut unwritten = doc.clone();
    function_of(&mut unwritten, "sceImeClose")
        .as_object_mut()
        .expect("entry")
        .remove("returns_doc");
    let unwritten = generate_with(&unwritten).0.expect("set without prose");
    assert!(unwritten["libSceIme.h"].contains(" * @return One of SCE_COMMON_DIALOG_STATUS_NONE,"));
    let mut flags = doc.clone();
    flags["constants"][0]["kind"] = json!("flags");
    let flags = generate_with(&flags).0.expect("flags return");
    assert!(flags["libSceIme.h"].contains("A bitwise OR of flags from"));
    assert!(!flags["libSceIme.h"].contains("One of SCE_COMMON_DIALOG_STATUS"));
    let typedef = text
        .find("typedef int32_t SceCommonDialogStatus;\n")
        .expect("the typedef");
    let structures = text.find("/* --- structures").expect("structures");
    let close = text
        .find("SceCommonDialogStatus sceImeClose();")
        .expect("returns the set");
    let defines = text
        .find("#define SCE_COMMON_DIALOG_STATUS_FINISHED 2 ")
        .expect("a value's #define");
    assert!(
        typedef < structures && structures < close && close < defines,
        "{text}"
    );
    assert!(text.contains("SceCommonDialogStatus *width"), "{text}");
    assert!(!text.contains("enum "), "no C enum: {text}");
    let out = scratch.0.join("include/orbis");
    std::fs::create_dir_all(&out).expect("mkdir");
    for (name, body) in &files {
        let body = if name == "libSceIme.h" {
            body.replace(
                "#endif /* ORBIS_LIBSCEIME_H */",
                "_Static_assert(sizeof(SceCommonDialogStatus) == 4 && \
                 SCE_COMMON_DIALOG_STATUS_FINISHED == 2, \"the set's base\");\n\
                 #endif /* ORBIS_LIBSCEIME_H */",
            )
        } else {
            body.clone()
        };
        std::fs::write(out.join(name), body).expect("write");
    }
    for cxx in [false, true] {
        let done = compile_header(&scratch.0.join("include"), "libSceIme.h", cxx);
        assert!(
            done.status.success(),
            "C++: {cxx}: {}",
            String::from_utf8_lossy(&done.stderr)
        );
    }
}

/// Both platform trees carry the data commit, recorded orbatlas and measuring digest, unchanged
/// on a second generation. The control removes PS5's opening stamp and fails the same check.
#[test]
fn both_platforms_keep_the_data_provenance() {
    let scratch = Scratch::new("platform-stamps");
    let paths = atlas_generate::reader::Paths {
        measured: scratch.0.join("measured"),
        names: scratch.0.join("names"),
        external: scratch.0.join("external/ps4libdoc"),
        freebsd_man: scratch.0.join("external/freebsd-man"),
        include: scratch.0.join("include"),
    };
    for target in atlas_generate::platform::TARGETS {
        let on = paths.on(*target);
        std::fs::create_dir_all(&on.names).expect("names directory");
        write_names(&on.names.join("libSceIme.yaml"), &names_doc());
        let mut doc = measured_doc();
        doc["image"]["platform"] = json!(target.platform);
        doc["tools"] = json!([{"name": "orbatlas"}]);
        support::write_library(&on.measured, &doc);
    }
    std::fs::create_dir_all(&paths.freebsd_man).expect("FreeBSD directory");
    let descriptions: Vec<_> = support::pinned()
        .trees
        .iter()
        .map(|tree| atlas_external::freebsd_doc::Description {
            name: "synthetic_function".into(),
            section: "3".into(),
            text: "a synthetic description".into(),
            page: "synthetic.3".into(),
            commit: tree.commit.clone(),
        })
        .collect();
    for (name, text) in atlas_external::freebsd_doc::descriptions_files(&descriptions) {
        std::fs::write(paths.freebsd_man.join(name), text).expect("synthetic descriptions");
    }
    std::fs::write(
        scratch.0.join("orbatlas.toml"),
        "[orbatlas]\ncommit = 'synthetic-orbatlas'\n",
    )
    .expect("project file");
    let git = |args: &[&str]| {
        let out = atlas_testkit::git::git()
            .arg("-C")
            .arg(&scratch.0)
            .args([
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "commit.gpgsign=false",
            ])
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .args(args)
            .output()
            .expect("git runs");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    git(&["init", "-q"]);
    git(&["add", "."]);
    git(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.invalid",
        "commit",
        "-qm",
        "synthetic inputs",
    ]);
    let commit = git(&["rev-parse", "HEAD"]);
    let generate = || {
        atlas_generate::outputs::trees(&paths, support::pinned(), atlas_format::firmware::ROWS)
            .expect("both trees generate")
    };
    let first = generate();
    assert_eq!(first, generate());
    let has_stamp = |text: &str| {
        let opening = text.split("\n *\n").next().expect("opening");
        opening.contains(&commit)
            && opening.contains("orbatlas synthetic-orbatlas")
            && opening.contains("measuring digest")
            && !opening.contains("uncommitted")
    };
    for target in atlas_generate::platform::TARGETS {
        let tree = target.tree;
        let header = &first[&format!("{tree}/libSceIme.h")];
        assert!(has_stamp(header), "{header}");
        let measured =
            atlas_generate::generate::measured_for(&paths.on(*target).measured, "libSceIme")
                .expect("synthetic measurement");
        let digest = measured["tools"][0]["revision"].as_str().expect("digest");
        assert!(
            header.contains(digest.trim_start_matches("sha256:")),
            "{header}"
        );
    }
    let ps5 = &first["prospero/libSceIme.h"];
    let without_stamp = ps5.split_once("\n *\n").expect("opening").1;
    assert!(!has_stamp(without_stamp));
}

/// Nested dimensions stay after the identifier in fields, parameters and exported globals.
/// The old field spelling is planted back into the same header and must fail compilation.
#[test]
fn nested_array_declarators_compile_with_old_spelling_control() {
    let mut doc = names_doc();
    structure_of(&mut doc, "SceImeParam")["fields"] = sourced_fields(json!([
        {"offset": 0, "name": "matrix", "type": "uint32_t [2][3]"},
        {"offset": 24, "name": "rest", "type": "uint8_t [72]"}
    ]));
    let mut text = atlas_generate::generate::header_text(
        "libSceIme",
        &measured_doc(),
        &doc,
        "names/libSceIme.yaml",
        "measured/libSceIme.json",
        &Default::default(),
        support::pinned().headers(),
    )
    .expect("nested array field generates");
    assert!(text.contains("uint32_t matrix[2][3]"), "{text}");
    let object = json!({"nid": "synthetic-array", "name": "synthetic_matrix",
        "type": "uint32_t [2][3]", "sources": []});
    let measured =
        json!({"library": "libSceIme", "objects": {"synthetic-array": {"size": {"bytes": 24}}}});
    let global = atlas_generate::generate::object_line(
        &object,
        &measured,
        &atlas_shared::types::Sizes::default(),
        "names/libSceIme.yaml",
        0,
    )
    .expect("nested array global generates");
    assert!(
        global.contains("extern uint32_t synthetic_matrix[2][3];"),
        "{global}"
    );
    text.push_str(&format!("\n{global}\n"));
    let mut parameters = names_doc();
    function_of(&mut parameters, "sceImeOpen")["params"] = json!([
        {"name": "matrix", "type": "uint32_t [2][3]"},
        {"type": "uint32_t [2][3]"}
    ]);
    let (declaration, _) = atlas_generate::generate::function_declaration_as_written(
        &measured_doc(),
        &parameters,
        &atlas_shared::nid("sceImeOpen"),
        None,
    )
    .expect("array parameters render");
    let declaration = declaration
        .text()
        .replace("sceImeOpen", "synthetic_array_parameters");
    assert!(
        declaration.contains("uint32_t matrix[2][3], uint32_t [2][3]"),
        "{declaration}"
    );
    text.push_str(&format!("\n{declaration}\n"));
    let internal = atlas_choices::annotations::Prototype {
        returns: "uint32_t".into(),
        params: vec![("uint32_t [2][3]".into(), "matrix".into())],
    }
    .declared("synthetic_internal");
    assert_eq!(
        "uint32_t synthetic_internal(uint32_t matrix[2][3])",
        internal
    );
    text.push_str(&format!("\n{internal};\n"));

    // Use asymmetric dimensions: sizeof alone cannot catch a swapped row/column order.
    let checks = "\n_Static_assert(sizeof(((SceImeParam *)0)->matrix[0]) == 12, \"row order\");\n_Static_assert(sizeof(synthetic_matrix[0]) == 12, \"global row order\");\n";
    let scratch = Scratch::new("nested-array");
    std::fs::create_dir(scratch.0.join("orbis")).unwrap();
    std::fs::write(
        scratch.0.join("orbis/types.h"),
        atlas_generate::generate::types_h(atlas_generate::platform::ORBIS),
    )
    .unwrap();
    for cxx in [false, true] {
        let source = if cxx {
            checks.replace("_Static_assert", "static_assert")
        } else {
            checks.into()
        };
        let done = compile_for_the_console(
            &scratch.0,
            if cxx { "arrays.cc" } else { "arrays.c" },
            &format!("{text}{source}"),
            cxx,
            STRICT,
        );
        assert!(
            done.status.success(),
            "C++: {cxx}: {}",
            String::from_utf8_lossy(&done.stderr)
        );
        let broken = text.replace("uint32_t matrix[2][3]", "uint32_t [2] matrix[3]");
        assert_ne!(broken, text);
        let done = compile_for_the_console(
            &scratch.0,
            if cxx { "broken.cc" } else { "broken.c" },
            &broken,
            cxx,
            STRICT,
        );
        assert!(!done.status.success(), "the old array spelling compiled");
        let error = String::from_utf8_lossy(&done.stderr);
        assert!(
            error.contains("error:") && error.contains("matrix"),
            "{error}"
        );
    }
}
