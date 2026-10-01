// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What the front ends run over the domain (ATL-5.11): atlas-cli's commands (`measure`, `check`,
//! `generate`, `manuals`, `libc-report`, `site`, `store`, `validate`), carried from ps4-abi's
//! probe-cli at f6c51e4, and the project the desktop opens ([`project`]). A front end reads its
//! arguments into these types and prints nothing of its own; every line goes through [`Io`].

pub mod check;
pub mod generate;
pub mod measure;
pub mod project;
pub mod store;

use std::io::Write;

/// Where the store is: `ORBATLAS_STORE`, else the configuration file (atlas-project's).
pub use atlas_project::Locator;

/// Where the pinned inputs and the reference data's clone are: under the home directory a front
/// end reads (atlas-project's).
pub use atlas_project::pins::Cache;

/// The exit code of a usage error: the front end prints its usage after the reason.
pub const USAGE: i32 = 2;

/// A command's output and its diagnostics, one line each.
pub struct Io<'a> {
    pub out: &'a mut dyn Write,
    pub err: &'a mut dyn Write,
}

impl Io<'_> {
    /// A line of output.
    pub fn out(&mut self, line: &str) {
        let _ = writeln!(self.out, "{line}");
    }

    /// A line of diagnostics.
    pub fn err(&mut self, line: &str) {
        let _ = writeln!(self.err, "{line}");
    }

    /// Output exactly as given.
    pub fn raw(&mut self, text: &str) {
        let _ = self.out.write_all(text.as_bytes());
    }
}

/// A command run over buffers: its code, its output and its diagnostics, for a test.
pub fn captured(run: impl FnOnce(&mut Io<'_>) -> i32) -> (i32, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(&mut Io {
        out: &mut out,
        err: &mut err,
    });
    (
        code,
        String::from_utf8_lossy(&out).into_owned(),
        String::from_utf8_lossy(&err).into_owned(),
    )
}
