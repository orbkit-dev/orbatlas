// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi decision-20, ABI-61: a structure from the pinned FreeBSD trees' headers, laid out for amd64 by the
//! pinned clang. (Whether a measured layout agrees with it reads the measurement, atlas-choices'.)
//! ⚠ The pinned trees and LLVM are required: a missing one fails, never skips.

mod support;

use atlas_external::freebsd_layout::{canonical_types, compiles, read, Layout, PinnedHeaders};
use atlas_external::Tree;
use atlas_testkit::pins::trees;
use support::bin;

fn stat(tree: &Tree) -> Layout {
    read(tree, &bin(), "struct stat *").unwrap_or_else(|e| panic!("{}: {e}", tree.label()))
}

/// Every offset and size of `layout` as `_Static_assert`s over `offsetof` and `sizeof`, one of them
/// moved by `shift` bytes.
fn asserts(layout: &Layout, shift: u64) -> String {
    let tag = &layout.tag;
    let mut out = format!(
        "_Static_assert(sizeof(struct {tag}) == {}, \"size\");\n",
        layout.size
    );
    for (i, m) in layout.members.iter().enumerate() {
        let at = m.offset + if i == 1 { shift } else { 0 };
        out.push_str(&format!(
            "_Static_assert(__builtin_offsetof(struct {tag}, {n}) == {at}, \"{n}\");\n\
             _Static_assert(sizeof(((struct {tag} *)0)->{n}) == {s}, \"{n}\");\n",
            n = m.name,
            s = m.size
        ));
    }
    out
}

/// AC1: struct stat is read from each pinned tree with every member's offset, size and line, and a
/// compile of its own holds every offset and size to clang's `offsetof` and `sizeof`. The control:
/// the same asserts with one offset moved by a byte fail that compile.
#[test]
fn struct_stat_is_read_from_each_pinned_tree_as_clang_lays_it_out() {
    for tree in trees::<atlas_external::Tree>() {
        let layout = stat(&tree);
        assert_eq!("sys/sys/stat.h", layout.header, "{}", tree.label());
        let names: Vec<&str> = layout.members.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(Some(&"st_dev"), names.first(), "{names:?}");
        assert!(names.contains(&"st_atim"), "{}: {names:?}", tree.label());
        assert!(names.contains(&"st_size"), "{names:?}");
        assert_eq!(tree.commit, layout.commit);
        let st_size = layout
            .members
            .iter()
            .find(|m| m.name == "st_size")
            .expect("st_size");
        assert_eq!(
            ("off_t", "int64_t", 8),
            (
                st_size.freebsd.as_str(),
                st_size.spelling.as_str(),
                st_size.size
            )
        );
        let atim = layout
            .members
            .iter()
            .find(|m| m.name == "st_atim")
            .expect("st_atim");
        assert_eq!("uint8_t[16]", atim.spelling);

        // Each cited line is the header's own: the tag on the structure's line, each name on its own.
        let text = std::fs::read_to_string(tree.dir.join(&layout.header)).expect("the header");
        let lines: Vec<&str> = text.lines().collect();
        assert!(
            lines[layout.line - 1].contains("struct stat"),
            "{}",
            lines[layout.line - 1]
        );
        for m in &layout.members {
            assert!(
                lines[m.line - 1].contains(&m.name),
                "{}: {}",
                m.name,
                lines[m.line - 1]
            );
        }

        compiles(&tree, &bin(), &asserts(&layout, 0))
            .unwrap_or_else(|e| panic!("{}: {e}", tree.label()));
        let moved = compiles(&tree, &bin(), &asserts(&layout, 1));
        assert!(moved.is_err(), "{}: a moved offset compiled", tree.label());
    }
}

/// A typedef'd structure resolves to its tag, and an array typedef decays as a parameter does.
#[test]
fn a_typedef_and_an_array_parameter_resolve_to_their_structure() {
    for tree in trees::<atlas_external::Tree>() {
        let sigset = read(&tree, &bin(), "sigset_t *").expect("sigset_t");
        assert_eq!(("__sigset", 16), (sigset.tag.as_str(), sigset.size));
        assert_eq!(
            vec![("__bits", "uint32_t[4]")],
            sigset
                .members
                .iter()
                .map(|m| (m.name.as_str(), m.spelling.as_str()))
                .collect::<Vec<_>>()
        );
        let jmp = read(&tree, &bin(), "sigjmp_buf").expect("sigjmp_buf");
        assert_eq!("_sigjmp_buf", jmp.tag);
        let poll = read(&tree, &bin(), "struct pollfd[]").expect("struct pollfd[]");
        assert_eq!(("pollfd", 8), (poll.tag.as_str(), poll.size));
    }
}

/// The control: a pointer to a pointer typedef, or to a scalar, is no structure, and is refused
/// with why.
#[test]
fn what_is_not_a_structure_is_refused() {
    let tree = trees::<atlas_external::Tree>().remove(0);
    let mutex = read(&tree, &bin(), "pthread_mutex_t *").expect_err("a pointer, not a structure");
    assert!(mutex.contains("not a structure"), "{mutex}");
    let int = read(&tree, &bin(), "int *").expect_err("a scalar");
    assert!(int.contains("not a structure"), "{int}");
}

/// A `freebsd` header source is looked up as the member its line declares, in the tree pinned at
/// its commit. The controls: a line inside no member, and a commit no tree is pinned at.
#[test]
fn a_header_source_is_the_member_its_line_declares() {
    let tree = trees::<atlas_external::Tree>().remove(0);
    let headers = PinnedHeaders::new(trees::<atlas_external::Tree>(), bin());
    let layout = headers.layout(&tree, "stat").expect("struct stat");
    let st_size = layout
        .members
        .iter()
        .find(|m| m.name == "st_size")
        .expect("st_size");
    let at = layout.at(st_size.line);
    let found = headers.member(&tree.commit, &at).expect("the member");
    assert_eq!((st_size.offset, st_size.size), (found.offset, found.size));
    assert_eq!("st_size", found.name);
    let above = headers.member(&tree.commit, &layout.at(layout.line));
    assert!(above.is_err(), "{above:?}");
    let elsewhere = headers.member(&"0".repeat(40), &at);
    assert!(
        elsewhere.is_err_and(|e| e.contains("no FreeBSD tree is pinned")),
        "a commit no tree is pinned at"
    );
    assert!(headers.declares_type("struct stat"));
    assert!(headers.declares_type("socklen_t"));
    assert!(!headers.declares_type("__atlas_no_such_t"), "control");
}

/// atl-107.75: a type asked of the headers goes into a source clang reads, and a line break in it
/// would add a line, an `#include` among them: it is refused, whether the file it names exists or
/// not. The control: the types without one are answered, beside a refused one too.
#[test]
fn a_type_with_a_line_break_is_asked_of_no_header() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let marked = dir.join("marked.h");
    std::fs::write(
        &marked,
        "typedef int marked_t;\nstruct marked { int a; };\n",
    )
    .expect("written");
    let planted = |last: &str| format!("int a;\n#include \"{}\"\n{last}", marked.display());
    let tree = trees::<Tree>().remove(0);
    let ty = planted("typedef marked_t");
    let names = [ty.clone(), "pid_t".to_string()];
    let found = canonical_types(&tree, &bin(), &names).expect("read");
    assert!(found[&ty].as_ref().unwrap_err().contains("line break"));
    assert_eq!(Ok("int".to_string()), found["pid_t"]);
    let headers = PinnedHeaders::new(vec![tree.clone()], bin());
    assert!(!headers.declares_type(&ty));
    assert!(headers.declares_type("pid_t"));
    assert!(headers.type_declaration(&ty).is_err());
    assert!(headers.type_declaration("pid_t").is_ok());
    let pointer = planted("static void f(struct marked *);\nstatic void g(struct marked *");
    let refused = read(&tree, &bin(), &pointer).expect_err("refused");
    assert!(refused.contains("line break"), "{refused}");
}
