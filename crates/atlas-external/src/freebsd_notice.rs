// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Page notices read from a pinned tree, grouped without losing which pages they came from.
//! Pages without their own terms use COPYRIGHT from the same pinned commit.

use std::collections::{BTreeMap, BTreeSet};

use crate::program::Program;

/// One output's notices, each distinct block once, with every source page and full commit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Notices {
    fallback: BTreeMap<String, BTreeSet<(String, String)>>,
    blocks: BTreeMap<Vec<String>, BTreeSet<(String, String)>>,
}

impl Notices {
    /// Read `page` relative to `tree`, preserving its leading comments verbatim. Missing files
    /// are errors. Pages without their own terms use COPYRIGHT from the same commit.
    pub fn read(&mut self, tree: &crate::Tree, page: &str) -> Result<(), String> {
        let identity = (page.to_string(), tree.commit.clone());
        if self.blocks.values().any(|pages| pages.contains(&identity)) {
            return Ok(());
        }
        let path = tree.checkout()?.join(page);
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let block = crate::freebsd_carry::notice(&text);
        let terms = block.join("\n").to_ascii_lowercase();
        if ![
            "copyright",
            "permission",
            "public domain",
            "public-domain",
            "redistribution",
            "license",
            "licence",
        ]
        .iter()
        .any(|word| terms.contains(word))
        {
            let cached = self
                .fallback
                .iter()
                .find(|(_, pages)| pages.iter().any(|(_, commit)| commit == &tree.commit))
                .map(|(text, _)| text.clone());
            let copyright = if let Some(text) = cached {
                text
            } else {
                let output = atlas_shared::git::git()
                    .arg("-C")
                    .arg(&tree.dir)
                    .args(["show", &format!("{}:COPYRIGHT", tree.commit)])
                    .answered()
                    .map_err(|e| format!("COPYRIGHT at {}: {e}", tree.commit))?;
                if !output.status.success() {
                    return Err(format!(
                        "COPYRIGHT at {}: {}",
                        tree.commit,
                        String::from_utf8_lossy(&output.stderr)
                    ));
                }
                String::from_utf8(output.stdout).map_err(|e| e.to_string())?
            };
            self.fallback
                .entry(copyright)
                .or_default()
                .insert((page.into(), tree.commit.clone()));
        }
        self.blocks
            .entry(block)
            .or_default()
            .insert((page.to_string(), tree.commit.clone()));
        Ok(())
    }

    /// Combine outputs' notices, keeping shared blocks and source identities once each.
    pub fn extend(&mut self, other: &Self) {
        for (block, pages) in &other.fallback {
            self.fallback
                .entry(block.clone())
                .or_default()
                .extend(pages.iter().cloned());
        }
        for (block, pages) in &other.blocks {
            self.blocks
                .entry(block.clone())
                .or_default()
                .extend(pages.iter().cloned());
        }
    }

    /// Plain text, in stable order, with only the mdoc comment prefix removed. No wording of
    /// the notice is interpreted or rewritten, including permission or public-domain statements.
    pub fn render(&self) -> String {
        let mut out = String::new();
        for (copyright, pages) in &self.fallback {
            out.push_str("FreeBSD top-level COPYRIGHT supplies the terms for these pages without their own copyright or licence block:\n");
            for (page, commit) in pages {
                out.push_str(&format!("== {page} at {commit}\n"));
            }
            out.push('\n');
            out.push_str(copyright);
            out.push_str("\n\n");
        }
        for (block, pages) in &self.blocks {
            for (page, commit) in pages {
                out.push_str(&format!("== {page} at {commit}\n"));
            }
            out.push('\n');
            for line in block {
                let text = line.strip_prefix(".\\\"").unwrap_or(line);
                out.push_str(text.strip_prefix(' ').unwrap_or(text));
                out.push('\n');
            }
            out.push('\n');
        }
        out
    }
}
