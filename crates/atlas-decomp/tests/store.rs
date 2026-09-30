// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The decompiler over the console's own modules (ps4-abi's abi-core/tests/decomp.rs and
//! ghidra_facts.rs at f6c51e4, their store-bound tests, ATL-5.11): libSceIme read whole in under
//! 5 s and then from the cache, and libkernel's facts — its measured noreturn and syscall fixup, the
//! proven thin wrapper unlink, decomp's recovery of a callee nothing prototypes, clock_gettime's
//! FreeBSD types, and sceKernelGetProcessTime's CLOCK_PROCESS_CPUTIME_ID. Each check keeps its
//! control. The measurement and names/ are ps4-abi's committed data at [`COMMIT`], read with git
//! from the checkout at `$ORBATLAS_PS4_ABI` (default `$HOME/src/orbis-ports/ps4-abi`).
//!
//! What the generator declares is atlas-generate's, which this crate may not hold: a names entry is
//! declared by [`NamesEntries`] as tests/ghidra_facts.rs declares it, and nothing is declared from
//! the measurement alone (decision-14), so the libkernel facts leave sceKernelAvailableFlexibleMemory
//! Size's measured declaration, and every names/ prototype held to the kept typedefs, to atlas-app.
//!
//! ⚠ Ignored by `cargo test`: they read the store. `cargo xtask store-tests` runs them with
//! `$ORBATLAS_STORE` set (read only); without it they fail, never skip.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use atlas_decomp::decomp::{Decomp, Decompiler};
use atlas_decomp::ghidra_facts::{
    facts, facts_with, Declarations, Declared, Facts, Libc, Library, Prototype, Signature,
};
use atlas_decomp::listing::Naming;
use atlas_external::constants::Pinned;
use atlas_external::freebsd::Syscall;
use atlas_external::freebsd_layout::PinnedTypes;
use atlas_external::Tree;
use atlas_image::ghidra_image::binary_image;
use atlas_image::image::{self, Image};
use atlas_testkit::{nid, sha256};
use serde_json::{json, Map, Value};

/// ps4-abi's data commit (2026-09-30) the measurement and names/ are read at.
const COMMIT: &str = "b2e04c4";

// --- inputs ---------------------------------------------------------------------------------------

/// `<store>/ps4/firmware/11.00/system/common/lib/<name>`, read. The store is `$ORBATLAS_STORE`.
fn module(name: &str) -> Vec<u8> {
    let store = std::env::var_os("ORBATLAS_STORE")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .expect("this test reads the store: set ORBATLAS_STORE (cargo xtask store-tests)");
    let path = store
        .join("ps4/firmware/11.00/system/common/lib")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| {
        panic!(
            "{}: {e}: import the console's modules (store add-firmware)",
            path.display()
        )
    })
}

fn ps4_abi() -> PathBuf {
    std::env::var_os("ORBATLAS_PS4_ABI").map_or_else(
        || PathBuf::from(std::env::var("HOME").expect("HOME")).join("src/orbis-ports/ps4-abi"),
        PathBuf::from,
    )
}

/// `git <args>` in the ps4-abi checkout, every GIT_* variable cleared; its output, or `None` where
/// git refuses (a path the commit does not hold).
fn git(args: &[&str]) -> Option<Vec<u8>> {
    let mut c = Command::new("git");
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("GIT_") {
            c.env_remove(&key);
        }
    }
    let out = c
        .arg("-C")
        .arg(ps4_abi())
        .args(args)
        .output()
        .expect("git runs: a missing git is a failure, never a skip");
    out.status.success().then_some(out.stdout)
}

/// The file at `path` at [`COMMIT`], or `None` where the commit has none.
fn committed(path: &str) -> Option<String> {
    git(&["show", &format!("{COMMIT}:{path}")]).map(|b| String::from_utf8(b).expect("UTF-8"))
}

fn committed_json(path: &str) -> Option<Value> {
    committed(path).map(|t| serde_json::from_str(&t).unwrap_or_else(|e| panic!("{path}: {e}")))
}

/// libkernel's measurement as the generator reads it (atlas-generate's `measured_for`): the image's,
/// every caller corpus overlaid and the console's run beside it, none contradicting it.
fn libkernel_measured() -> Value {
    let image = committed_json("measured/libkernel.json").expect("measured/libkernel.json");
    let listed = git(&[
        "ls-tree",
        "-r",
        "--name-only",
        COMMIT,
        "--",
        "measured/callers",
    ])
    .expect("measured/callers");
    let mut corpora = Vec::new();
    for p in String::from_utf8(listed).expect("UTF-8").lines() {
        if p.ends_with("/libkernel.json") {
            corpora.push(committed_json(p).expect("a corpus"));
        }
    }
    for c in &corpora {
        assert!(atlas_choices::measured::corpus_contradictions(&image, c).is_empty());
    }
    let measured = atlas_choices::measured::corpus_overlay(&image, &corpora);
    match committed_json("measured/hardware/libkernel.json") {
        Some(hw) => {
            assert!(atlas_choices::measured::hardware_contradictions(&measured, &hw).is_empty());
            atlas_choices::measured::hardware_overlay(Some(&measured), Some(&hw))
        }
        None => measured,
    }
}

fn ghidra() -> Decomp {
    Decomp::at(&atlas_testkit::pins::ghidra().unwrap_or_else(|e| panic!("{e}")))
}

fn scratch(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("atlas-decomp-store-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Every FreeBSD tree pins.toml pins, in its order, where bootstrap fetched it.
fn trees() -> &'static Vec<Tree> {
    static T: OnceLock<Vec<Tree>> = OnceLock::new();
    T.get_or_init(|| {
        let pins = atlas_testkit::pins::Pins::workspace().expect("pins.toml");
        pins.freebsd
            .iter()
            .map(|t| Tree {
                name: t.name.clone(),
                commit: t.commit.clone(),
                dir: atlas_testkit::pins::freebsd(&t.name).unwrap_or_else(|e| panic!("{e}")),
            })
            .collect()
    })
}

fn bin() -> &'static PathBuf {
    static B: OnceLock<PathBuf> = OnceLock::new();
    B.get_or_init(|| atlas_testkit::pins::llvm_bin().unwrap_or_else(|e| panic!("{e}")))
}

fn families() -> Pinned<'static> {
    Pinned {
        trees: trees(),
        bin: bin(),
    }
}

type Tables = Vec<(String, BTreeMap<u64, Syscall>)>;

/// syscalls.master of every pinned FreeBSD tree, labelled as the trees are.
fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        trees()
            .iter()
            .map(|t| {
                let path = t.dir.join("sys/kern/syscalls.master");
                let text = std::fs::read_to_string(&path)
                    .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                (t.label(), atlas_external::freebsd::parse(&text))
            })
            .collect()
    })
}

struct Kernel {
    raw: Vec<u8>,
    measured: Value,
    names: Map<String, Value>,
    known: BTreeMap<String, String>,
}

/// The console's libkernel of 11.00, its measurement and names/ at [`COMMIT`], and ps4libdoc's
/// names of its exports.
fn libkernel() -> &'static Kernel {
    static K: OnceLock<Kernel> = OnceLock::new();
    K.get_or_init(|| {
        let raw = module("libkernel.sprx");
        let measured = libkernel_measured();
        let names = atlas_choices::names::read(
            &committed("names/libkernel.yaml").expect("names/libkernel.yaml"),
        )
        .expect("names/libkernel.yaml reads");
        // ps4libdoc's module file of the image, from the commit's external/ps4libdoc.
        let source = measured["image"]["source_path"]
            .as_str()
            .expect("a source path")
            .trim_start_matches('/')
            .to_string();
        let external = scratch("ps4libdoc");
        let file = format!("{source}.json");
        let text = committed(&format!("external/ps4libdoc/{file}"))
            .unwrap_or_else(|| panic!("external/ps4libdoc/{file} at {COMMIT}"));
        let to = external.join(&file);
        std::fs::create_dir_all(to.parent().expect("a parent")).expect("mkdir");
        std::fs::write(&to, text).expect("written");
        let known = atlas_external::ps4libdoc::known_names(
            "libkernel",
            measured["image"]["source_path"].as_str().unwrap_or(""),
            &external,
        )
        .expect("known names")
        .into_iter()
        .map(|(n, k)| (n, k.name))
        .collect();
        let _ = std::fs::remove_dir_all(external);
        Kernel {
            raw,
            measured,
            names,
            known,
        }
    })
}

fn kernel_naming(k: &Kernel) -> Naming<'static> {
    Naming {
        image: image::Naming {
            names: k.known.clone(),
            ..Default::default()
        },
        syscalls: tables(),
        ..Default::default()
    }
}

/// A names/ entry declared as tests/ghidra_facts.rs declares it: the entry's return and parameters,
/// and nothing for a function names/ does not declare.
struct NamesEntries;

impl Declarations for NamesEntries {
    fn declaration(
        &self,
        library: &Library,
        nid_: &str,
        known: Option<&str>,
    ) -> Result<(Declared, bool), String> {
        let e = library
            .names
            .get("functions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|e| e["function"].as_str().is_some_and(|n| nid(n) == nid_))
            .ok_or_else(|| {
                format!(
                    "{} has no names entry, and the test declares nothing from the measurement \
                     alone (decision-14)",
                    known.unwrap_or(nid_)
                )
            })?;
        let name = e["function"].as_str().unwrap_or("");
        let returns = e["returns"].as_str().unwrap_or("int").to_string();
        let params: Vec<(String, Option<String>)> = e["params"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|p| {
                (
                    p["type"].as_str().unwrap_or("").to_string(),
                    p["name"].as_str().map(str::to_string),
                )
            })
            .collect();
        let list: Vec<String> = params
            .iter()
            .map(|(t, n)| format!("{t} {}", n.as_deref().unwrap_or("")))
            .collect();
        Ok((
            Declared {
                text: format!("{returns} {name}({});", list.join(", ")),
                signature: Some(Signature {
                    returns,
                    params: Some(params),
                    variadic: false,
                }),
            },
            false,
        ))
    }
}

// --- decomp, as tests/ghidra_facts.rs runs it -------------------------------------------------------

/// decomp over `xml`: `commands` after the load, then each of `functions` decompiled; its output.
fn decomp(g: &Decomp, dir: &Path, xml: &str, commands: &[String], functions: &[&str]) -> String {
    let path = dir.join("image.xml");
    std::fs::write(&path, xml).expect("the XML");
    let mut script = format!("load file {}\noption readonly on\n", path.display());
    for c in commands {
        script.push_str(c);
        script.push('\n');
    }
    for f in functions {
        script.push_str(&format!("lo fu {f}\ndecompile\nprint C\n"));
    }
    script.push_str("quit\n");
    let mut child = Command::new(&g.binary)
        .env("SLEIGHHOME", &g.sleighhome)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("decomp runs");
    // Written from a thread: decomp answers every command, and a full pipe would stop both sides.
    let mut stdin = child.stdin.take().expect("stdin");
    let writer = std::thread::spawn(move || stdin.write_all(script.as_bytes()));
    let out = child.wait_with_output().expect("decomp exits");
    writer.join().expect("the writer").expect("the script");
    assert!(out.status.success(), "decomp: {out:?}");
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(text.contains("successfully loaded"), "{text}");
    text
}

/// Each line in which the console reports a command it refused.
fn refused(text: &str) -> Vec<&str> {
    let refusals = [
        "Command parsing error",
        "Execution error",
        "ERROR:",
        "Parse ERROR",
        "Function ERROR",
        "Low-level ERROR",
        "Decoding ERROR",
        "Error in C syntax",
        "Error compiling pcode",
        "Unable to proceed",
        "Skipping ",
    ];
    text.lines()
        .filter(|l| refusals.iter().any(|r| l.starts_with(r)) || l.contains("overlaps"))
        .collect()
}

/// [`decomp`]'s output by function, every command accepted.
fn run(
    g: &Decomp,
    dir: &Path,
    xml: &str,
    commands: &[String],
    functions: &[&str],
) -> BTreeMap<String, String> {
    let text = decomp(g, dir, xml, commands, functions);
    let no = refused(&text);
    assert!(no.is_empty(), "decomp refused: {no:?}\n{text}");
    let mut c = BTreeMap::new();
    for part in text.split("[decomp]> lo fu ").skip(1) {
        let name = part.lines().next().unwrap_or("").trim().to_string();
        let Some(printed) = part.split("[decomp]> print C").nth(1) else {
            continue;
        };
        let printed = printed.split("[decomp]>").next().unwrap_or("").trim();
        if functions.contains(&name.as_str()) {
            c.insert(name, printed.to_string());
        }
    }
    assert_eq!(functions.len(), c.len(), "{text}");
    c
}

fn address_of(f: &Facts, name: &str) -> u64 {
    f.functions
        .iter()
        .find(|(_, v)| v.name == name)
        .map(|(a, _)| *a)
        .unwrap_or_else(|| panic!("{name} is no function of the XML"))
}

fn hex_address(record: &Value) -> u64 {
    record["address"]
        .as_str()
        .and_then(|a| a.strip_prefix("0x"))
        .and_then(|h| u64::from_str_radix(h, 16).ok())
        .expect("an address")
}

fn pinned_types() -> PinnedTypes {
    PinnedTypes::new(trees().clone(), bin().clone())
}

// --- the tests -------------------------------------------------------------------------------------

/// Every export of the console's libSceIme (11.00) in under 5 s, one process, and a second pass
/// from the cache. The control: the same image opened with other commands has no cache.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn libsceime_decompiles_in_under_five_seconds_then_from_the_cache() {
    let raw = module("libSceIme.sprx");
    let sha = sha256(&raw);
    let elf = atlas_image::sce::unwrap_self(raw.clone()).expect("an ELF");
    let addresses: BTreeSet<u64> = atlas_image::sce::SceImage::parse(&elf)
        .expect("an SCE image")
        .exports
        .iter()
        .filter(|e| e.is_function)
        .map(|e| e.address)
        .collect();
    assert!(addresses.len() > 50, "{}", addresses.len());

    let started = Instant::now();
    let image = Image::read(raw.clone()).expect("libSceIme's image");
    let mut d = Decompiler::new(ghidra());
    d.open(
        &sha,
        binary_image(&image, &image::Naming::default()),
        Vec::new(),
    );
    let mut first = Vec::new();
    let mut pid = None;
    for at in &addresses {
        let f = d
            .decompile(&sha, *at)
            .unwrap_or_else(|e| panic!("{at:#x}: {e}"));
        assert!(!f.tokens.is_empty());
        pid = pid.or(d.pid(&sha));
        assert_eq!(pid, d.pid(&sha), "one process for the image");
        first.push(f);
    }
    let cold = started.elapsed();

    let again = Instant::now();
    for (at, f) in addresses.iter().zip(&first) {
        assert!(Arc::ptr_eq(f, &d.cached(&sha, *at).expect("cached")));
        assert!(Arc::ptr_eq(f, &d.decompile(&sha, *at).expect("cached")));
    }
    let warm = again.elapsed();
    eprintln!(
        "libSceIme: {} exports decompiled in {cold:?}, served again in {warm:?}",
        addresses.len()
    );
    assert!(cold < Duration::from_secs(5), "{cold:?}");
    assert!(warm < Duration::from_millis(50), "{warm:?}");

    let at = *addresses.iter().next().expect("an export");
    let image = Image::read(raw).expect("its image");
    d.open(
        &sha,
        binary_image(&image, &image::Naming::default()),
        vec!["option readonly off".into()],
    );
    assert!(d.cached(&sha, at).is_none());
}

/// The console's libkernel, every fact of its measurement and names/ sent, and every command
/// accepted: scePthreadExit's measured noreturn, and the carry flag of the syscall convention in
/// its munmap wrapper. Each has its control: no measurement (a return) and a fixup that leaves the
/// carry flag alone (`in_CF`). (ps4-abi's third fact, sceKernelAvailableFlexibleMemorySize declared
/// from the measurement alone, is the generator's: atlas-app's.)
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn libkernel_facts_are_all_accepted_and_each_changes_the_output() {
    let g = ghidra();
    let dir = scratch("libkernel");
    let k = libkernel();
    let image = Image::read(k.raw.clone()).expect("libkernel");
    let naming = kernel_naming(k);
    let written = binary_image(&image, &naming);
    let lib = [Library {
        measured: &k.measured,
        names: &k.names,
    }];
    let fam = families();
    let f = facts(&image, &naming, &lib, &written, &NamesEntries, &fam);
    eprintln!(
        "{} commands; {} of {} functions prototyped by us; {} syscalls, {} with a prototype",
        f.commands.len(),
        f.functions.values().filter(|v| !v.is_guess()).count(),
        f.functions.len(),
        f.syscalls.len(),
        f.syscalls
            .values()
            .filter(|s| s.prototype.is_some())
            .count()
    );
    let exit = "scePthreadExit";
    assert!(f.commands.contains(&format!("option noreturn {exit}")));
    let munmap = k.measured["functions"]
        .as_object()
        .expect("functions")
        .iter()
        .find(|(_, r)| {
            r["syscalls"]
                .as_array()
                .is_some_and(|s| s.len() == 1 && s[0]["nr"] == 73)
                && f.functions
                    .get(&hex_address(r))
                    .is_some_and(|v| !v.name.contains(['-', '+']))
        })
        .map(|(n, _)| k.known.get(n).cloned().unwrap_or(n.clone()))
        .expect("a wrapper of munmap");
    let wanted = [exit, munmap.as_str()];
    let c = run(&g, &dir, &written.xml, &f.commands, &wanted);
    assert!(c[exit].contains("does not return"), "{}", c[exit]);
    assert!(c[&munmap].contains("sys_munmap("), "{}", c[&munmap]);
    assert!(c[&munmap].contains("syscall_failed"), "{}", c[&munmap]);
    assert!(!c[&munmap].contains("in_CF"), "{}", c[&munmap]);

    // The controls: no measurement or names, and a fixup that does not read the carry flag.
    let bare = facts(&image, &naming, &[], &written, &NamesEntries, &fam);
    assert!(!bare.commands.contains(&format!("option noreturn {exit}")));
    let without: Vec<String> = bare
        .commands
        .iter()
        .map(|c| match c.split_once(" CF = ") {
            Some((head, _)) if c.starts_with("fixup callother") => format!("{head} }}"),
            _ => c.clone(),
        })
        .collect();
    let c2 = run(&g, &dir, &written.xml, &without, &wanted);
    assert!(!c2[exit].contains("does not return"), "{}", c2[exit]);
    assert!(c2[&munmap].contains("in_CF"), "{}", c2[&munmap]);
    let _ = std::fs::remove_dir_all(dir);
}

/// ABI-131: unlink (libkernel 0x690) is a proven thin wrapper of syscall 10 that names/ does not
/// declare, so it gets `int unlink(char *path)` from syscalls.master, and sceKernelUnlink, which
/// forwards to it, prints `unlink(path)`. Every function so prototyped has a verdict of true. The
/// controls: every record whose verdict is false (each kind present) gets no FreeBSD prototype, the
/// comment is lost with its `warning` type left on, and unlink with its verdict flipped prints
/// Ghidra's guess and an empty call again.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn a_proven_thin_wrapper_gets_freebsds_prototype_and_one_not_proven_gets_none() {
    let g = ghidra();
    let dir = scratch("wrapper");
    let k = libkernel();
    let image = Image::read(k.raw.clone()).expect("libkernel");
    let naming = kernel_naming(k);
    let written = binary_image(&image, &naming);
    let lib = [Library {
        measured: &k.measured,
        names: &k.names,
    }];
    let fam = families();
    let f = facts(&image, &naming, &lib, &written, &NamesEntries, &fam);
    let records = k.measured["functions"].as_object().expect("functions");
    let unlink_at = hex_address(&records["VAzswvTOCzI"]);
    assert_eq!(0x690, unlink_at);
    let unlink = &f.functions[&unlink_at];
    assert_eq!("unlink", unlink.name);
    match &unlink.prototype {
        Prototype::Wrapper {
            nr,
            line,
            source,
            corroborated_by,
        } => {
            assert_eq!(10, *nr);
            assert_eq!("parse line extern int4 unlink(char *path);", line);
            assert!(source.contains("sys/kern/syscalls.master:"), "{source}");
            assert_eq!(Some("unlink"), corroborated_by.as_deref());
        }
        other => panic!("{other:?}"),
    }
    assert!(f
        .commands
        .contains(&"parse line extern int4 unlink(char *path);".to_string()));

    let verdicts_at = |at: u64| -> Vec<bool> {
        records
            .values()
            .filter(|r| hex_address(r) == at)
            .filter_map(|r| r["wrapper"]["value"].as_bool())
            .collect()
    };
    let wrapped: Vec<u64> = f
        .functions
        .iter()
        .filter(|(_, v)| matches!(v.prototype, Prototype::Wrapper { .. }))
        .map(|(a, _)| *a)
        .collect();
    for at in &wrapped {
        assert!(verdicts_at(*at).contains(&true), "{at:#x}");
    }
    let mut kinds = BTreeSet::new();
    for (nid_, r) in records {
        let w = &r["wrapper"];
        let at = hex_address(r);
        if w["value"] != false {
            continue;
        }
        if let Some(v) = f.functions.get(&at) {
            assert!(
                !matches!(v.prototype, Prototype::Wrapper { .. }),
                "{nid_} at {at:#x}: {:?}",
                v.prototype
            );
        }
        for kind in ["passthrough", "one_syscall", "floor_equals_arity"] {
            if w[kind] == false {
                kinds.insert(kind);
            }
        }
    }
    assert_eq!(3, kinds.len(), "{kinds:?}");

    let wanted = ["sceKernelUnlink", "unlink"];
    let c = run(&g, &dir, &written.xml, &f.commands, &wanted);
    assert!(
        c["sceKernelUnlink"].contains("unlink(path)"),
        "{}",
        c["sceKernelUnlink"]
    );
    assert!(
        c["unlink"].contains("int4 unlink(char *path)"),
        "{}",
        c["unlink"]
    );
    assert!(
        c["unlink"].contains("prototype: FreeBSD's, of syscall 10 through a proven thin wrapper"),
        "{}",
        c["unlink"]
    );

    // The comment survives only because it carries no `warning` type: decomp deletes those when
    // unlink's analysis restarts. The control: the same commands with that type left on.
    let warned: Vec<String> = f
        .commands
        .iter()
        .filter(|c| !c.starts_with("option commentinstruction warning"))
        .cloned()
        .collect();
    assert_eq!(f.commands.len(), warned.len() + 2);
    let lost = run(&g, &dir, &written.xml, &warned, &["unlink"]);
    assert!(!lost["unlink"].contains("prototype:"), "{}", lost["unlink"]);

    // The control: the same measurement with unlink's verdict false.
    let mut flipped = k.measured.clone();
    flipped["functions"]["VAzswvTOCzI"]["wrapper"]["value"] = json!(false);
    let f2 = facts(
        &image,
        &naming,
        &[Library {
            measured: &flipped,
            names: &k.names,
        }],
        &written,
        &NamesEntries,
        &fam,
    );
    assert!(f2.functions[&unlink_at].is_guess());
    assert!(!f2
        .commands
        .iter()
        .any(|c| c.contains("extern int4 unlink(")));
    let c2 = run(&g, &dir, &written.xml, &f2.commands, &wanted);
    assert!(
        c2["sceKernelUnlink"].contains("unlink()"),
        "{}",
        c2["sceKernelUnlink"]
    );
    assert!(
        c2["unlink"].contains("prototype: Ghidra's guess"),
        "{}",
        c2["unlink"]
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// ABI-131: with unlink's verdict false it has neither a declaration nor a wrapper prototype, so it
/// is recoverable, and through the driver sceKernelUnlink's call to it carries the parameters
/// decomp recovered from unlink's own code, the C saying that is Ghidra's guess. The control: the
/// same image opened without recovery prints the empty call and says nothing.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn a_callee_nothing_prototypes_gets_decomps_own_recovery_said_to_be_ghidras_guess() {
    let k = libkernel();
    let image = Image::read(k.raw.clone()).expect("libkernel");
    let naming = kernel_naming(k);
    let written = binary_image(&image, &naming);
    let mut flipped = k.measured.clone();
    flipped["functions"]["VAzswvTOCzI"]["wrapper"]["value"] = json!(false);
    let f = facts(
        &image,
        &naming,
        &[Library {
            measured: &flipped,
            names: &k.names,
        }],
        &written,
        &NamesEntries,
        &families(),
    );
    assert!(f.recoverable.contains("unlink"));
    assert!(
        !f.recoverable.contains("sceKernelUnlink"),
        "names/ declares it"
    );
    let at = address_of(&f, "sceKernelUnlink");
    let said =
        "Ghidra's guess: decomp recovered the parameters of unlink, __error from their own code";

    let mut d = Decompiler::new(ghidra());
    d.open_recovering(
        "kernel-recovering",
        written.clone(),
        f.commands.clone(),
        f.recoverable.clone(),
    );
    let recovered = d
        .decompile("kernel-recovering", at)
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(recovered.c.contains(said), "{}", recovered.c);
    assert!(recovered.c.contains("unlink(path"), "{}", recovered.c);
    assert!(!recovered.c.contains("unlink()"), "{}", recovered.c);

    d.open("kernel-plain", written, f.commands.clone());
    let plain = d
        .decompile("kernel-plain", at)
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(plain.c.contains("unlink()"), "{}", plain.c);
    assert!(!plain.c.contains("decomp recovered"), "{}", plain.c);
}

/// ABI-159, on the thin-wrapper path: libkernel's own clock_gettime's syscalls.master prototype
/// reaches decomp with its types carried: `clockid_t` a typedef of the pinned headers' `int`,
/// `struct timespec` laid out from them. The control: with no headers given, the same row loses
/// them (`clockid_t` read as a register, `timespec` a named opaque type).
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn a_thin_wrappers_prototype_carries_freebsds_types_from_the_pinned_headers() {
    let g = ghidra();
    let dir = scratch("wrapper-types");
    let k = libkernel();
    let image = Image::read(k.raw.clone()).expect("libkernel");
    let naming = kernel_naming(k);
    let written = binary_image(&image, &naming);
    let lib = [Library {
        measured: &k.measured,
        names: &k.names,
    }];
    let types = pinned_types();
    let fam = families();
    let f = facts_with(
        &image,
        &naming,
        &lib,
        &written,
        &NamesEntries,
        &Libc {
            pages: None,
            types: &types,
            families: &fam,
        },
    );
    let at = address_of(&f, "clock_gettime");
    match &f.functions[&at].prototype {
        Prototype::Wrapper { line, .. } => assert_eq!(
            "parse line extern int4 clock_gettime(clockid_t clock_id, timespec *tp);",
            line
        ),
        other => panic!("{other:?}"),
    }
    for c in [
        "parse line typedef int4 clockid_t;",
        "parse line struct timespec { int64_t tv_sec; int64_t tv_nsec; };",
    ] {
        assert!(f.commands.contains(&c.to_string()), "{c}");
    }
    let c = run(&g, &dir, &written.xml, &f.commands, &["clock_gettime"]);
    let text = &c["clock_gettime"];
    assert!(
        text.contains("int4 clock_gettime(clockid_t clock_id,timespec *tp)"),
        "{text}"
    );

    // The control: the same row with no headers to carry its types from.
    let bare = facts(&image, &naming, &lib, &written, &NamesEntries, &fam);
    match &bare.functions[&at].prototype {
        Prototype::Wrapper { line, .. } => assert_eq!(
            "parse line extern int4 clock_gettime(xunknown8 clock_id, timespec *tp);",
            line
        ),
        other => panic!("{other:?}"),
    }
    assert!(bare
        .commands
        .contains(&"parse line typedef xunknown1 timespec;".to_string()));
    assert!(!bare
        .commands
        .iter()
        .any(|c| c.contains("struct timespec {")));
    let _ = std::fs::remove_dir_all(dir);
}

/// ABI-161, the owner's case: libkernel with CLOCK_* bound to clockid_t, the type clock_gettime's
/// syscalls.master prototype carries: sceKernelGetProcessTime's call reads
/// CLOCK_PROCESS_CPUTIME_ID. The control: libkernel's names as they are read 0xf.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn sce_kernel_get_process_time_reads_clock_process_cputime_id_with_the_set_bound() {
    let g = ghidra();
    let dir = scratch("process-time");
    let k = libkernel();
    let image = Image::read(k.raw.clone()).expect("libkernel");
    let naming = kernel_naming(k);
    let written = binary_image(&image, &naming);
    let types = pinned_types();
    let fam = families();
    let mut bound = k.names.clone();
    bound.insert(
        "constants".into(),
        json!([{"set": "clockid", "kind": "enum",
                "from": {"tree": "11", "header": "sys/sys/time.h", "prefix": "CLOCK_"}}]),
    );
    bound.insert(
        "bindings".into(),
        json!([{"set": "clockid", "type": "clockid_t",
                "sources": [{"for": ["binding"], "kind": "freebsd",
                             "commit": "5ed7eb0d97ba4436218e810f61bd059acba984c2",
                             "at": "sys/sys/time.h:401"}]}]),
    );
    let c_of = |names: &Map<String, Value>| {
        let lib = [Library {
            measured: &k.measured,
            names,
        }];
        let f = facts_with(
            &image,
            &naming,
            &lib,
            &written,
            &NamesEntries,
            &Libc {
                pages: None,
                types: &types,
                families: &fam,
            },
        );
        run(
            &g,
            &dir,
            &written.xml,
            &f.commands,
            &["sceKernelGetProcessTime"],
        )
        .remove("sceKernelGetProcessTime")
        .expect("printed")
    };
    let with = c_of(&bound);
    assert!(
        with.contains("clock_gettime(CLOCK_PROCESS_CPUTIME_ID,"),
        "{with}"
    );
    let without = c_of(&k.names);
    assert!(without.contains("clock_gettime(0xf,"), "{without}");
    let _ = std::fs::remove_dir_all(dir);
}
