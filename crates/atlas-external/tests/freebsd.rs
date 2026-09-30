// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The pinned FreeBSD table, read. ⚠ The tree pins.toml pins must be present
//! (`cargo xtask bootstrap`): this suite runs locally, and a table test that skipped would never be
//! seen.

mod support;

use atlas_external::freebsd::parse;

/// syscalls.master in the FreeBSD 11 tree pins.toml pins, which the measurement's pin names.
fn pinned() -> std::path::PathBuf {
    support::tree("5ed7eb0d97ba")
        .dir
        .join("sys/kern/syscalls.master")
}

#[test]
fn the_six_wrapped_syscalls_have_the_arities_their_prototypes_declare() {
    let path = pinned();
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e} — run `cargo xtask bootstrap`", path.display()));
    let table = parse(&text);
    // The tree's own reading of the same file is this one.
    assert_eq!(
        Ok(table.len()),
        support::tree("5ed7eb0d97ba").syscalls().map(|t| t.len())
    );
    for (nr, arity, name) in [
        (188, 2, "stat("),
        (189, 2, "fstat("),
        (73, 2, "munmap("),
        (128, 2, "rename("),
        (137, 1, "rmdir("),
        (10, 1, "unlink("),
        (20, 0, "getpid("),
    ] {
        let s = &table[&nr];
        assert_eq!(arity, s.arity, "{nr}");
        assert!(s.prototype.contains(name), "{nr}: {}", s.prototype);
    }
    assert!(table.len() > 380, "{} entries", table.len());
}
