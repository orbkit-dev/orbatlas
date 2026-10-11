// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-51, decision-17: include/libc-report.md, every export without the sce prefix held to
//! FreeBSD's manual pages. ⚠ The pinned trees are required: a missing one fails, never skips.

mod support;

use std::path::PathBuf;

use atlas_generate::libc_report::{current, pinned_trees, report};
use atlas_generate::libc_versions::Versions;
use atlas_shared::nid;
use serde_json::{json, Value};

fn root() -> PathBuf {
    support::root().to_path_buf()
}

/// ⚠ The report is generated. A hand edit, or one left behind by a change to measured/, is caught
/// here, as `ps4-abi libc-report --check` catches it.
#[test]
fn the_committed_report_is_what_the_tool_writes_now() {
    let text = current(
        &root().join("measured"),
        &root().join("external/ps4libdoc"),
        support::pinned(),
    )
    .expect("the pinned trees are fetched");
    // The committed report, generated beside the reference (support::root).
    let committed =
        std::fs::read_to_string(root().join("include/libc-report.md")).expect("committed");
    assert!(
        committed == text,
        "include/libc-report.md is not what atlas-cli libc-report writes now"
    );
}
/// The names ps4libdoc's module table written for these tests gives libkernel's image: every
/// export a test below measures.
const NAMED: &[&str] = &["open", "_open", "fstat", "sceKernelOpen"];

/// The report over a measured libkernel of `functions` and `structures`, written for the test under
/// a directory named for `tag`, its exports named by a module table written for the test
/// ([`NAMED`]), never orbdata's external/ (decision-22).
fn report_of(tag: &str, functions: Value, structures: Value) -> String {
    let dir =
        std::env::temp_dir().join(format!("ps4-abi-libc-report-{}-{tag}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("mkdir");
    let doc = json!({
        "library": "libkernel",
        "image": {"name": "libkernel.sprx", "source_path": "/system/common/lib/libkernel.sprx",
                  "firmware": "11.00"},
        "functions": functions,
        "structures": structures,
    });
    std::fs::write(dir.join("libkernel.json"), doc.to_string()).expect("write");
    let external = dir.join("external");
    let table = external.join("system/common/lib/libkernel.sprx.json");
    std::fs::create_dir_all(table.parent().expect("a parent")).expect("mkdir");
    let symbols: Vec<Value> = NAMED
        .iter()
        .map(|n| json!([nid(n), "1.05-9.00", n]))
        .collect();
    std::fs::write(
        &table,
        json!({"libraries": [{"library": "libkernel", "export": true, "symbols": symbols}]})
            .to_string(),
    )
    .expect("write");
    let trees = pinned_trees(&support::pinned().trees).expect("the pinned trees are fetched");
    let versions = Versions::load(&support::pinned().trees, &support::pinned().bin)
        .expect("the pinned trees and LLVM")
        .expect("pins.toml pins FreeBSD");
    let text = report(
        &dir,
        &external,
        &["libkernel".to_string()],
        &trees,
        Some(&versions),
    )
    .expect("reports");
    std::fs::remove_dir_all(&dir).ok();
    text
}

/// A measured library of two exports, open and one sce name, written for the test: open with a
/// floor of `floor` and a ceiling of `ceiling`, where given.
fn scratch(variadic: bool, floor: u64, ceiling: Option<u64>) -> (PathBuf, String) {
    let record = |name: &str| {
        let mut r = json!({"nid": nid(name), "library": "libkernel", "address": "0x10",
               "arity": {"floor": {"value": floor}},
               "variadic": {"value": variadic, "method": "a test", "task": "ABI-6"}});
        if let Some(c) = ceiling {
            r["arity"]["ceiling"] = json!({"value": c});
        }
        r
    };
    let text = report_of(
        &format!("{variadic}-{floor}-{ceiling:?}"),
        json!({nid("open"): record("open"), nid("sceKernelOpen"): record("sceKernelOpen")}),
        json!({}),
    );
    (PathBuf::new(), text)
}

/// open measured as variadic with a floor of 2 agrees with its page in every tree; the sce export
/// is not in the report at all.
#[test]
fn an_export_agreeing_with_its_page_is_reported_so_and_sce_names_are_not_reported() {
    let (_, text) = scratch(true, 2, None);
    assert!(text.contains("### `open`"), "{text}");
    assert!(!text.contains("sceKernelOpen"), "{text}");
    assert!(text.contains("1 exports: 1 agree"), "{text}");
    assert!(!text.contains("DISAGREES"), "{text}");
    assert!(!text.contains("note:"), "{text}");
}

/// The control: the same export measured with a ceiling below the page's named parameters
/// disagrees, and the fact is named.
#[test]
fn a_planted_contradiction_is_reported_with_the_fact_it_contradicts() {
    let (_, text) = scratch(true, 1, Some(1));
    assert!(text.contains("DISAGREES"), "{text}");
    assert!(
        text.contains("2 integer parameter(s), above the measured ceiling of 1"),
        "{text}"
    );
    assert!(text.contains("1 disagree"), "{text}");
}

/// ps4-abi ABI-147: open measured as a bare stub, not variadic with a floor of 3, agrees with the variadic
/// page, and the report says how Sony's function takes the `...`.
#[test]
fn a_fixed_register_stub_under_a_variadic_page_agrees_with_a_note() {
    let (_, text) = scratch(false, 3, None);
    assert!(text.contains("1 exports: 1 agree"), "{text}");
    assert!(
        text.contains("  - note: the page is variadic and the function is not"),
        "{text}"
    );
}

/// Every typedef the comparison treats as a pointer is one in every pinned tree's
/// sys/sys/_pthreadtypes.h. The control: pthread_key_t is declared there too, is not a pointer, and
/// is not treated as one.
#[test]
fn the_pthread_pointer_typedefs_are_the_pinned_trees_own() {
    for tree in atlas_testkit::pins::trees::<atlas_external::Tree>() {
        let path = tree.dir.clone().join("sys/sys/_pthreadtypes.h");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{}: {e}; run `cargo xtask bootstrap`", path.display()));
        let typedef = |name: &str| {
            text.lines()
                .find(|l| l.starts_with("typedef") && l.trim_end().ends_with(&format!("{name};")))
                .map(str::to_string)
        };
        for name in atlas_external::freebsd_compare::PTHREAD_POINTERS {
            let line = typedef(name).unwrap_or_else(|| panic!("{}: no {name}", tree.label()));
            assert!(line.contains('*'), "{}: {line}", tree.label());
        }
        let key = typedef("pthread_key_t").expect("pthread_key_t is declared");
        assert!(!key.contains('*'), "{key}");
        assert!(!atlas_external::freebsd_compare::is_pointer(
            "pthread_key_t"
        ));
    }
}

/// `sys/sys/signal.h` of `tree`.
fn signal_h(tree: &atlas_external::Tree) -> String {
    let path = tree.dir.clone().join("sys/sys/signal.h");
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e}; run `cargo xtask bootstrap`", path.display()))
}

/// ps4-abi ABI-147: every typedef the comparison treats as a pointer for signal.h's sake is one in every
/// pinned tree's sys/sys/signal.h. The control: `__sighandler_t`, declared there too, is a function
/// type, not a pointer, and is not treated as one.
#[test]
fn the_signal_pointer_typedefs_are_the_pinned_trees_own() {
    for tree in atlas_testkit::pins::trees::<atlas_external::Tree>() {
        let text = signal_h(&tree);
        let typedef = |name: &str| {
            text.lines()
                .map(|l| l.split("/*").next().unwrap_or_default().trim_end())
                .find(|l| l.starts_with("typedef") && l.ends_with(&format!("{name};")))
                .map(str::to_string)
        };
        for name in atlas_external::freebsd_compare::SIGNAL_POINTERS {
            let line = typedef(name).unwrap_or_else(|| panic!("{}: no {name}", tree.label()));
            assert!(line.contains('*'), "{}: {line}", tree.label());
        }
        let handler = typedef("__sighandler_t(int)").expect("__sighandler_t is declared");
        assert!(!handler.contains('*'), "{handler}");
        assert!(!atlas_external::freebsd_compare::is_pointer(
            "__sighandler_t"
        ));
    }
}

/// The members of `union <tag> {` … `};` in `text`, by name.
fn union_members(text: &str, tag: &str) -> Vec<String> {
    let open = format!("union {tag} {{");
    text.lines()
        .skip_while(|l| l.trim() != open)
        .skip(1)
        .take_while(|l| !l.trim_start().starts_with("};"))
        .map(|l| l.split("/*").next().unwrap_or_default().trim())
        .filter(|l| l.ends_with(';'))
        .map(|l| {
            l.trim_end_matches(';')
                .rsplit(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .next()
                .unwrap_or_default()
                .to_string()
        })
        .collect()
}

/// `_Static_assert`s that `union <tag>` is `size` bytes and each of `members` is an integer or a
/// pointer (`__builtin_classify_type` 1 and 5), so of INTEGER class on amd64.
fn integer_asserts(tag: &str, members: &[String], size: u64) -> String {
    let mut out = format!("_Static_assert(sizeof(union {tag}) == {size}, \"size\");\n");
    for m in members {
        out.push_str(&format!(
            "_Static_assert(__builtin_classify_type(((union {tag} *)0)->{m}) == 1 || \
             __builtin_classify_type(((union {tag} *)0)->{m}) == 5, \"{m}\");\n"
        ));
    }
    out
}

/// ps4-abi ABI-147: each aggregate the comparison passes in one integer register is, in every pinned tree,
/// eight bytes whose every member is an integer or a pointer, as the pinned clang lays it out. The
/// controls: the same asserts with the size doubled fail that compile, and so do they over a union
/// planted with a `double` member.
#[test]
fn the_one_register_aggregates_are_one_integer_eightbyte_in_every_tree() {
    let bin = support::pinned().bin.clone();
    for tree in atlas_testkit::pins::trees::<atlas_external::Tree>() {
        let text = signal_h(&tree);
        for spelling in atlas_external::freebsd_compare::ONE_INTEGER_AGGREGATES {
            let tag = spelling.strip_prefix("union ").expect("a union");
            let members = union_members(&text, tag);
            assert!(members.len() >= 2, "{}: {members:?}", tree.label());
            atlas_external::freebsd_layout::compiles(
                &tree,
                &bin,
                &integer_asserts(tag, &members, 8),
            )
            .unwrap_or_else(|e| panic!("{}: {spelling}: {e}", tree.label()));
            assert!(
                atlas_external::freebsd_layout::compiles(
                    &tree,
                    &bin,
                    &integer_asserts(tag, &members, 16)
                )
                .is_err(),
                "{}: a doubled size compiled",
                tree.label()
            );
        }
        let planted = format!(
            "union ps4abi_planted {{ int i; double d; }};\n{}",
            integer_asserts("ps4abi_planted", &["i".into(), "d".into()], 8)
        );
        assert!(
            atlas_external::freebsd_layout::compiles(&tree, &bin, &planted).is_err(),
            "{}: a double member passed",
            tree.label()
        );
    }
}

// --- AC3: include/ beside FreeBSD's libc headers ---------------------------------------------------

/// The libc headers that declare what libkernel exports under names without the sce prefix.
const LIBC_HEADERS: &[&str] = &[
    "dirent.h",
    "errno.h",
    "fcntl.h",
    "poll.h",
    "pthread.h",
    "sched.h",
    "semaphore.h",
    "signal.h",
    "stdio.h",
    "stdlib.h",
    "string.h",
    "termios.h",
    "time.h",
    "unistd.h",
    "sys/event.h",
    "sys/mman.h",
    "sys/select.h",
    "sys/socket.h",
    "sys/stat.h",
    "sys/time.h",
    "sys/uio.h",
    "sys/wait.h",
];

/// The words of `VAR=` in a FreeBSD Makefile, across its continuation lines.
fn makefile_list(text: &str, var: &str) -> Vec<String> {
    let mut out = Vec::new();
    let lines = text
        .lines()
        .skip_while(|l| !l.starts_with(&format!("{var}=")));
    for line in lines {
        let body = line.strip_prefix(&format!("{var}=")).unwrap_or(line);
        out.extend(
            body.trim_end_matches('\\')
                .split_whitespace()
                .map(str::to_string),
        );
        if !line.trim_end().ends_with('\\') {
            break;
        }
    }
    out
}

/// `/usr/include` as FreeBSD's `include/Makefile` installs it, from the tree at `tree`, as links in
/// `dir`: `sys`, `machine` and `x86`, and each header that Makefile links from them to the top.
fn sysroot(tree: &std::path::Path, dir: &std::path::Path) {
    use std::os::unix::fs::symlink;
    std::fs::create_dir_all(dir).expect("mkdir");
    symlink(tree.join("sys/sys"), dir.join("sys")).expect("link");
    symlink(tree.join("sys/amd64/include"), dir.join("machine")).expect("link");
    symlink(tree.join("sys/x86/include"), dir.join("x86")).expect("link");
    let makefile =
        std::fs::read_to_string(tree.join("include/Makefile")).expect("include/Makefile");
    for (var, from) in [("LHDRS", "sys/sys"), ("PHDRS", "sys/sys")] {
        let list = makefile_list(&makefile, var);
        assert!(!list.is_empty(), "include/Makefile has no {var}");
        for h in list {
            symlink(tree.join(from).join(&h), dir.join(&h)).expect("link");
        }
    }
}

/// Compile `source` against FreeBSD's headers from `tree` and include/, in C or C++.
fn compile_beside_libc(
    tree: &atlas_external::Tree,
    source: &str,
    cxx: bool,
) -> std::process::Output {
    let bin = support::pinned().bin.clone();
    let clang = bin.join(if cxx { "clang++" } else { "clang" });
    assert!(
        clang.is_file(),
        "no {}: run `cargo xtask bootstrap`",
        clang.display()
    );
    let resource = std::process::Command::new(&clang)
        .arg("-print-resource-dir")
        .output()
        .expect("clang runs");
    let resource = PathBuf::from(String::from_utf8_lossy(&resource.stdout).trim());
    let scratch = std::env::temp_dir().join(format!(
        "ps4-abi-beside-libc-{}-{}-{cxx}-{}",
        std::process::id(),
        tree.short(),
        source.len()
    ));
    std::fs::remove_dir_all(&scratch).ok();
    let dir = tree.dir.clone();
    assert!(
        dir.is_dir(),
        "{}: run `cargo xtask bootstrap`",
        dir.display()
    );
    sysroot(&dir, &scratch.join("usr/include"));
    let file = scratch.join(if cxx { "tu.cc" } else { "tu.c" });
    std::fs::write(&file, source).expect("write");
    let done = std::process::Command::new(&clang)
        .arg(format!("--target=x86_64-unknown-freebsd{}", tree.name))
        .arg(if cxx { "-std=c++17" } else { "-std=c11" })
        .args(["-fsyntax-only", "-Wall", "-Wextra", "-Werror", "-nostdinc"])
        .args(cxx.then_some("-nostdinc++"))
        .arg("-isystem")
        .arg(resource.join("include"))
        .arg("-isystem")
        .arg(scratch.join("usr/include"))
        .arg("-isystem")
        .arg(dir.join("include"))
        .arg("-I")
        .arg(root().join("include"))
        .arg(&file)
        .output()
        .expect("the compiler runs");
    std::fs::remove_dir_all(&scratch).ok();
    done
}

/// Every libc header above, then every header in include/orbis.
fn everything() -> String {
    let mut out: Vec<String> = LIBC_HEADERS
        .iter()
        .map(|h| format!("#include <{h}>"))
        .collect();
    let mut ours: Vec<String> = std::fs::read_dir(root().join("include/orbis"))
        .expect("include/orbis")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".h"))
        .collect();
    ours.sort();
    assert!(!ours.is_empty(), "no header in include/orbis");
    out.extend(ours.iter().map(|h| format!("#include <orbis/{h}>")));
    out.push("typedef int orbis_translation_unit;".into());
    out.join("\n") + "\n"
}

/// ps4-abi decision-17: include/ declares nothing libc declares, so both compile together in one
/// translation unit, against each pinned tree, in C and C++: every header generated from orbdata's
/// HEAD (decision-22, a rule).
#[test]
fn include_compiles_beside_freebsds_libc_headers() {
    for tree in atlas_testkit::pins::trees::<atlas_external::Tree>() {
        for cxx in [false, true] {
            let done = compile_beside_libc(&tree, &everything(), cxx);
            assert!(
                done.status.success(),
                "{} (C++: {cxx}): {}",
                tree.label(),
                String::from_utf8_lossy(&done.stderr)
            );
        }
    }
}

/// The control: a declaration from measurement alone of the kind ps4-abi decision-14 made before
/// ps4-abi decision-17, `int64_t pthread_self(void)`, conflicts with libc's and fails the compile on it.
#[test]
fn a_measured_declaration_of_a_libc_name_fails_beside_libc() {
    let source = everything() + "#include <stdint.h>\nint64_t pthread_self(void);\n";
    for tree in atlas_testkit::pins::trees::<atlas_external::Tree>() {
        let done = compile_beside_libc(&tree, &source, false);
        let stderr = String::from_utf8_lossy(&done.stderr);
        assert!(!done.status.success(), "{}", tree.label());
        assert!(
            stderr.contains("conflicting types for 'pthread_self'"),
            "{}: {stderr}",
            tree.label()
        );
    }
}

// --- ps4-abi ABI-146: against FreeBSD 11 ---------------------------------------------------------------------

/// The summary's lines: the list under its heading, up to the first library.
fn differences(text: &str) -> Vec<&str> {
    text.split(&format!("## {}", atlas_generate::libc_report::DIFFERENCES))
        .nth(1)
        .and_then(|rest| rest.split("\n## ").next())
        .expect("the summary is in the report")
        .lines()
        .filter(|l| l.starts_with("- "))
        .collect()
}

/// fstat, with a measured layout of its second argument: 120 bytes and `accesses`.
fn fstat(accesses: Value) -> String {
    let record = json!({"nid": nid("fstat"), "library": "libkernel", "address": "0x10",
                        "arity": {"floor": {"value": 2}},
                        "variadic": {"value": false, "method": "a test", "task": "ABI-6"}});
    let key = format!("libkernel:{}:arg1", nid("fstat"));
    // ps4-abi ABI-151: a structure's write extent and access extent are recorded apart; the 120 bytes are a
    // write extent, the furthest access its own.
    let reach = accesses
        .as_array()
        .into_iter()
        .flatten()
        .map(|a| a["offset"].as_u64().unwrap_or(0) + a["width"].as_u64().unwrap_or(0))
        .max()
        .unwrap_or(0);
    report_of(
        &format!("fstat-{}", accesses.to_string().len()),
        json!({nid("fstat"): record}),
        json!({key: {"from": {"function_nid": nid("fstat"), "arg": 1},
                     "write_extent": {"bytes": 120, "method": "a test", "task": "ABI-146"},
                     "access_extent": {"bytes": reach, "method": "a test", "task": "ABI-151"},
                     "accesses": accesses, "holes": []}}),
    )
}

/// AC #4: a structure that agrees with FreeBSD 11's `struct stat` — 120 bytes, a 2-byte read of
/// st_mode at +8 — is not in the list, and fstat is as FreeBSD 11. The control: a 4-byte read at
/// +10 straddles st_nlink into st_uid, and fstat is listed with the fact.
#[test]
fn a_structure_that_differs_from_freebsd_11_is_listed_and_one_that_matches_is_not() {
    let same = fstat(json!([{"offset": 8, "width": 2, "access": "read"}]));
    assert!(
        same.contains("- against FreeBSD 11 @ 5ed7eb0d97ba: as FreeBSD 11 @ 5ed7eb0d97ba"),
        "{same}"
    );
    assert!(same.contains("struct stat (sys/sys/stat.h:"), "{same}");
    assert_eq!(Vec::<&str>::new(), differences(&same), "{same}");

    let other = fstat(json!([{"offset": 10, "width": 4, "access": "read"}]));
    let listed = differences(&other);
    assert_eq!(1, listed.len(), "{other}");
    assert!(
        listed[0].starts_with("- `fstat` (libkernel), arg 1: struct stat *:"),
        "{other}"
    );
    assert!(
        listed[0].contains("straddles the end of st_nlink"),
        "{other}"
    );
    assert!(
        other.contains("differs from FreeBSD 11 @ 5ed7eb0d97ba in arg 1"),
        "{other}"
    );
}

/// _open as a proven thin wrapper of syscall 5, FreeBSD's open in both trees, with a floor its page
/// agrees with (ps4-abi ABI-147 has why a real stub's floor of 3 does not yet): not listed. The
/// control: the same wrapper issuing 6, which is close, is listed with the number open has.
#[test]
fn a_syscall_number_other_than_freebsd_11s_is_listed_and_its_own_is_not() {
    let wrapper = |nr: u64| {
        let record = json!({"nid": nid("_open"), "library": "libkernel", "address": "0x10",
                            "arity": {"floor": {"value": 2}},
                            "variadic": {"value": true, "method": "a test", "task": "ABI-6"},
                            "wrapper": {"value": true, "syscall": nr, "task": "ABI-5"}});
        report_of(
            &format!("open-{nr}"),
            json!({nid("_open"): record}),
            json!({}),
        )
    };
    let own = wrapper(5);
    assert!(
        own.contains("decided by: the prototype, syscall 5"),
        "{own}"
    );
    assert_eq!(Vec::<&str>::new(), differences(&own), "{own}");

    let other = wrapper(6);
    let listed = differences(&other);
    assert_eq!(1, listed.len(), "{other}");
    assert!(
        listed[0].contains("syscall 6: 6 is `int close(int fd);`"),
        "{other}"
    );
    assert!(listed[0].contains("_open is syscall 5"), "{other}");
}

/// Constants are not measured, and the report says so for every libc export.
#[test]
fn constants_are_stated_as_not_measured() {
    let text = fstat(json!([]));
    assert!(text.contains("; constants: not measured"), "{text}");
    assert!(
        text.contains("Constants (`O_*`, `MAP_*`, errno values"),
        "{text}"
    );
}
