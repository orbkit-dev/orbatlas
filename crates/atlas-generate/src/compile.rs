// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A generated header compiled alone for the console by the pinned clang, nothing written (ATL-17):
//! whether its `_Static_assert`s hold. Its includes of `<orbis/…>` are taken from the files
//! generated with it, the rest from the compiler's own freestanding headers (`<stdint.h>`,
//! `<stddef.h>`, which are all `types.h` includes) and, where a FreeBSD tree is given, that tree's
//! headers as it installs them: what a header including a FreeBSD family's header (decision-19)
//! needs.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use atlas_external::program::Program;

/// The console's target, as every generated header is compiled for.
pub const TARGET: &str = "x86_64-unknown-freebsd11";

/// How many `_Static_assert`s `text` makes.
pub fn asserts_in(text: &str) -> usize {
    text.lines()
        .filter(|l| l.trim_start().starts_with("_Static_assert("))
        .count()
}

/// `header`'s text with each `#include <orbis/X>` of a file in `files` replaced by that file's
/// text, each file once, as the preprocessor would read them.
pub fn inlined(files: &BTreeMap<String, String>, header: &str) -> Option<String> {
    fn put(
        files: &BTreeMap<String, String>,
        name: &str,
        seen: &mut BTreeSet<String>,
        out: &mut String,
    ) {
        if !seen.insert(name.to_string()) {
            return;
        }
        let Some(text) = files.get(name) else { return };
        for line in text.lines() {
            let included = line
                .trim()
                .strip_prefix("#include <orbis/")
                .and_then(|r| r.strip_suffix('>'));
            match included {
                Some(other) if files.contains_key(other) => put(files, other, seen, out),
                _ => {
                    out.push_str(line);
                    out.push('\n');
                }
            }
        }
    }
    files.get(header)?;
    let mut out = String::new();
    put(files, header, &mut BTreeSet::new(), &mut out);
    Some(out)
}

/// `header` of `files` compiled alone for the console by the clang in `bin`, from its standard
/// input, against `freebsd`'s headers where a tree is given: `Ok` with how many asserts it makes
/// where it compiles, else that and the first error. `Err` of no count where it cannot be compiled
/// at all.
pub fn compile_alone(
    bin: &Path,
    files: &BTreeMap<String, String>,
    header: &str,
    freebsd: Option<&atlas_external::Tree>,
) -> Result<Result<usize, (usize, String)>, String> {
    let source = inlined(files, header).ok_or_else(|| format!("no {header} is generated"))?;
    let count = asserts_in(&source);
    let clang = bin.join("clang");
    let includes = freebsd
        .map(|t| atlas_external::freebsd_layout::Includes::of(t, bin))
        .transpose()?;
    let mut child = Command::new(&clang)
        .arg(format!("--target={TARGET}"))
        .args(["-std=c11", "-ffreestanding", "-fsyntax-only"])
        .args(includes.iter().flat_map(|i| i.args()))
        .args(["-x", "c", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .started()
        .map_err(|e| format!("{}: {e}", clang.display()))?;
    // One declaration after the header: a header of macros alone is an empty translation unit.
    let unit = format!("{source}typedef int orbis_translation_unit;\n");
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(unit.as_bytes())
            .map_err(|e| format!("{}: {e}", clang.display()))?;
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("{}: {e}", clang.display()))?;
    if out.status.success() {
        return Ok(Ok(count));
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    let first = stderr
        .lines()
        .find(|l| l.contains("error:"))
        .unwrap_or("the compiler failed")
        .to_string();
    Ok(Err((count, first)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An include of a file generated with it is inlined once; the control, an include of a file
    /// not generated, is kept for the compiler.
    #[test]
    fn an_include_of_a_file_generated_with_it_is_inlined() {
        let mut files = BTreeMap::new();
        files.insert(
            "a.h".to_string(),
            "#include <orbis/types.h>\n#include <orbis/types.h>\n#include <orbis/other.h>\nint a;\n"
                .to_string(),
        );
        files.insert("types.h".to_string(), "typedef int t;\n".to_string());
        assert_eq!(
            inlined(&files, "a.h").as_deref(),
            Some("typedef int t;\n#include <orbis/other.h>\nint a;\n")
        );
        assert_eq!(inlined(&files, "missing.h"), None);
        assert_eq!(
            asserts_in("_Static_assert(1, \"x\");\n  _Static_assert(2, \"y\");\n"),
            2
        );
    }
}
