//! Facts established by somebody else, from pinned sources, into external/ (ps4-abi decision-8):
//! FreeBSD's manual pages ([`mdoc`], [`freebsd_man`], [`freebsd_compare`]), its one-line
//! descriptions and the sections carried from a page ([`freebsd_doc`], [`freebsd_carry`]), its
//! syscall table ([`freebsd`]), its error numbers ([`errno`]), its structures and constant families as the pinned clang reads the
//! headers ([`freebsd_layout`], [`constants`]), ps4libdoc's names ([`ps4libdoc`]) and ps5rs's
//! ([`ps5rs`]), read by one path ([`known`]), and zecoxao/sce_symbols's, read at run time
//! ([`sce_symbols`]). Beside them, how every program is
//! started ([`program`]), for each crate above that runs one.
//!
//! ⚠ Every input is passed by the caller: the FreeBSD trees as [`Tree`]s, the pinned clang's `bin`,
//! the ps4libdoc clone. Nothing here reads pins.toml or knows where a cache is (decision-2).
#![forbid(unsafe_code)]

use std::path::PathBuf;

pub mod constants;
pub mod errno;
pub mod freebsd;
pub mod freebsd_carry;
pub mod freebsd_compare;
pub mod freebsd_doc;
pub mod freebsd_layout;
pub mod freebsd_man;
pub mod freebsd_notice;
pub mod known;
pub mod mdoc;
pub mod program;
pub mod ps4libdoc;
pub mod ps5rs;
pub mod sce_symbols;

/// One pinned FreeBSD tree, as the caller found it: pins.toml's `[freebsd.<name>]`, and where it is
/// fetched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tree {
    /// The table's name: `11`, `9`.
    pub name: String,
    /// The full 40-digit commit.
    pub commit: String,
    /// The checkout.
    pub dir: PathBuf,
}

/// A tree from its name, its commit and its checkout, as atlas-testkit's `pins::trees` gives them.
impl From<(String, String, PathBuf)> for Tree {
    fn from((name, commit, dir): (String, String, PathBuf)) -> Self {
        Tree { name, commit, dir }
    }
}

impl Tree {
    /// The first twelve characters of the commit, as trees and pins are named by.
    pub fn short(&self) -> &str {
        self.commit.get(..12).unwrap_or(&self.commit)
    }

    /// How a proposal or a pin names the tree: `FreeBSD 11 @ 5ed7eb0d97ba`.
    pub fn label(&self) -> String {
        format!("FreeBSD {} @ {}", self.name, self.short())
    }

    /// The tree's checkout, or an error where it is not there.
    pub fn checkout(&self) -> Result<&std::path::Path, String> {
        if self.dir.is_dir() {
            Ok(&self.dir)
        } else {
            Err(format!(
                "{}: missing; run `cargo xtask bootstrap`",
                self.dir.display()
            ))
        }
    }

    /// The tree's syscall table, `sys/kern/syscalls.master` parsed (ps4-abi ABI-5); an error where the tree
    /// was not fetched.
    pub fn syscalls(&self) -> Result<std::collections::BTreeMap<u64, freebsd::Syscall>, String> {
        let master = self.dir.join("sys/kern/syscalls.master");
        let text = std::fs::read_to_string(&master)
            .map_err(|e| format!("{}: {e}; run `cargo xtask bootstrap`", master.display()))?;
        Ok(freebsd::parse(&text))
    }
}

/// A page reference, `name(section)`, as its name and section; `None` when it is not one. The
/// section is a digit and an optional lowercase suffix, as mdoc's `.Xr` takes it.
pub fn page_ref(entry: &str) -> Option<(&str, &str)> {
    let (name, rest) = entry.split_once('(')?;
    let section = rest.strip_suffix(')')?;
    let name_ok = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'));
    let section_ok = section.starts_with(|c: char| ('1'..='9').contains(&c))
        && section.chars().skip(1).all(|c| c.is_ascii_lowercase());
    (name_ok && section_ok).then_some((name, section))
}
