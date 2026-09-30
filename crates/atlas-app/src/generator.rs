// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What the decompiler is told from the generator (ATL-5.8's boundary): atlas-decomp may not hold
//! atlas-generate, so the generator's declaration of a function ([`Generated`]) and libc-report's
//! verdict on a libc export ([`LibcReport`]) reach it through its traits, implemented here.

use atlas_choices::libc::Pages;
use atlas_decomp::ghidra_facts::{
    read_back, Declarations, Declared, LibcDeclaration, LibcDeclared, LibcPages, Library, Part,
};
use atlas_generate::generate::{self, Status};
use atlas_generate::libc_report::{self, LIBC_LIBRARIES};
use serde_json::Value;

/// No constant family can be read: the pinned tools were not located.
pub struct NoFamilies;

impl atlas_external::constants::Families for NoFamilies {
    fn family(
        &self,
        tree: &str,
        header: &str,
        prefix: &str,
    ) -> Result<atlas_external::constants::Family, String> {
        let why = crate::settings::current().err().unwrap_or_default();
        Err(format!(
            "FreeBSD {tree}'s {header} ({prefix}*) is not read: {why}"
        ))
    }
}

/// Where the errno template's failure path reads errno, for the listing: the measurement's rule
/// (atlas-measure's `wrappers::recognise`, ps4-abi ABI-43).
pub fn errno_of(image: &atlas_image::image::Image, address: u64) -> Option<u64> {
    atlas_measure::wrappers::recognise(image.module(), address).map(|w| w.errno_function)
}

/// The generator's declaration of a function, as `generate` writes it.
pub struct Generated;

/// The parts of a generated declaration as read back needs them.
pub fn parts(d: &generate::Declaration) -> Vec<(String, Part)> {
    d.parts
        .iter()
        .map(|p| {
            let part = match p.status {
                None => Part::Punctuation,
                Some(Status::Unknown) => Part::Unknown,
                Some(_) => Part::Said,
            };
            (p.text.clone(), part)
        })
        .collect()
}

impl Declarations for Generated {
    fn declaration(
        &self,
        library: &Library,
        nid: &str,
        known: Option<&str>,
    ) -> Result<(Declared, bool), String> {
        let (d, pending) =
            generate::function_declaration_as_written(library.measured, library.names, nid, known)?;
        Ok((
            Declared {
                text: d.text(),
                signature: read_back(&parts(&d)),
            },
            pending,
        ))
    }
}

/// libc's pages as libc-report reads them: each tree's label and pages, in pins.toml's order.
pub struct LibcReport<'p> {
    pub pages: &'p [(String, Pages)],
}

fn ours(d: libc_report::LibcDeclaration) -> LibcDeclaration {
    LibcDeclaration {
        tree: d.tree,
        page: d.page,
        returns: d.returns,
        params: d.params.into_iter().map(|p| (p.ty, p.name)).collect(),
        variadic: d.variadic,
        prototype: d.prototype,
    }
}

impl LibcPages for LibcReport<'_> {
    fn declared(&self, export: &str, record: &Value) -> Option<LibcDeclared> {
        let trees = self.pages.iter().map(|(l, p)| (l.as_str(), p));
        Some(
            match libc_report::libc_declaration(trees, export, record)? {
                libc_report::LibcDeclared::Agrees(d) => LibcDeclared::Agrees(ours(d)),
                libc_report::LibcDeclared::Disagrees { tree, page, .. } => {
                    LibcDeclared::Disagrees { tree, page }
                }
            },
        )
    }

    fn unchecked(&self, library: &str, name: &str) -> Option<LibcDeclaration> {
        if !LIBC_LIBRARIES.contains(&library) {
            return None;
        }
        let trees = self.pages.iter().map(|(l, p)| (l.as_str(), p));
        libc_report::libc_unchecked(trees, name).map(ours)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_decomp::ghidra_facts::Signature;
    use atlas_generate::generate::Part as G;

    fn part(text: &str, status: Option<Status>) -> G {
        G {
            text: text.into(),
            shown: None,
            status,
        }
    }

    /// The generator's parts read back into the return and the parameters; the control, a
    /// declaration whose parameter's parts are punctuation only, reads back into none.
    #[test]
    fn a_generated_declaration_reads_back_into_its_signature() {
        let s = Some(Status::Sourced);
        let d = generate::Declaration {
            parts: vec![
                part("int", s),
                part(" ", None),
                part("sceFoo", s),
                part("(", None),
                part("const char *", s),
                part(" ", None),
                part("path", s),
                part(", ", None),
                part("int", Some(Status::Measured)),
                part(" ", None),
                part("", Some(Status::Unknown)),
                part(");", None),
            ],
        };
        assert_eq!(
            read_back(&parts(&d)),
            Some(Signature {
                returns: "int".into(),
                params: Some(vec![
                    ("const char *".into(), Some("path".into())),
                    ("int".into(), None),
                ]),
                variadic: false,
            })
        );
        let broken = generate::Declaration {
            parts: vec![
                part("int", s),
                part("(", None),
                part("x", None),
                part(");", None),
            ],
        };
        assert_eq!(read_back(&parts(&broken)), None);
    }

    /// An import from a library other than libc's is never given libc's unchecked page, whatever
    /// the pages hold: the rule is LIBC_LIBRARIES'.
    #[test]
    fn only_an_import_from_libc_gets_its_unchecked_page() {
        let none: Vec<(String, Pages)> = Vec::new();
        let r = LibcReport { pages: &none };
        assert_eq!(r.unchecked("libkernel", "strlen"), None);
        assert_eq!(r.unchecked("libSceLibcInternal", "strlen"), None);
    }
}
