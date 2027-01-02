// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What a review checks (ATL-51), each over the two sides of the pull request by the code the
//! commands run, never by anything of the pull request's:
//!
//! - `files`: what it changes, and nothing written that is not a plain file;
//! - `check`: the check before and after, over every library it changes (each side's session, the
//!   save's own check), annotations/ held to its image and sets/ resolved: a contradiction it adds;
//! - `generated`: the headers and the manual pages generated from each side (the live preview's
//!   path, `atlas-cli generate` and `manuals` byte for byte), compared;
//! - `measured`: a measured/ it changes regenerated from the reviewer's store (`measure --all
//!   --check` over the head), a firmware the store lacks cannot be verified;
//! - `hardware`: a console run it adds: its klog and record, each its own mask of the user id
//!   (decision-14), and measured/<platform>/hardware what `ingest-klog` gives the runs.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use atlas_api::{ChangedFile, Conflict, Found, Outcome, Remade, ReviewCheck};

use crate::api::App;
use crate::commands::in_project::{self, Ran};
use crate::commands::jobs::Place;
use crate::commands::Io;

fn check(name: &str, outcome: Outcome, said: impl Into<String>, lines: Vec<String>) -> ReviewCheck {
    ReviewCheck {
        check: name.to_string(),
        outcome,
        said: said.into(),
        lines,
        found: None,
    }
}

/// `c` with what it found, as facts (ATL-55.10).
fn found(mut c: ReviewCheck, f: Found) -> ReviewCheck {
    c.found = Some(f);
    c
}

/// `files`: every file the pull request changes, as git says it; one git says is a symbolic link
/// or a submodule, and one the review did not write, fail.
pub(crate) fn files(files: &[ChangedFile], refused: &[String]) -> ReviewCheck {
    let mut lines: Vec<String> = files
        .iter()
        .map(|f| format!("{} {}", f.status, f.path))
        .collect();
    let bad: Vec<&ChangedFile> = files.iter().filter(|f| f.status.contains('(')).collect();
    lines.extend(refused.iter().cloned());
    let facts = Found::Files {
        changed: files.len(),
        not_plain: bad.len() + refused.len(),
    };
    if !bad.is_empty() || !refused.is_empty() {
        let c = check(
            "files",
            Outcome::Fail,
            format!(
                "{} file(s) changed, {} not a plain file: data is plain files",
                files.len(),
                bad.len() + refused.len()
            ),
            lines,
        );
        return found(c, facts);
    }
    let c = check(
        "files",
        Outcome::Pass,
        format!("{} file(s) changed, each a plain file", files.len()),
        lines,
    );
    found(c, facts)
}

/// A fault of a side's check: what it is keyed by (without its `at`: an entry added above
/// another moves it), how it is shown, and the conflict it is.
struct Fault {
    key: String,
    shown: String,
    conflict: Conflict,
}

/// The library a file is of, by its whole name: `names/libX.yaml`'s, `names/ps5/libX.native.yaml`'s,
/// `annotations/ps5/13.60/libX.yaml`'s.
fn library_of(file: &str) -> Option<String> {
    super::mine::of_file(file).map(|(_, library)| library)
}

/// The entry a fault at `at` is about, and the NID its name hashes to where it is a function's.
fn subject_of(at: &str) -> (String, Option<String>) {
    let mut parts = at.splitn(2, '.');
    let table = parts.next().unwrap_or("");
    let rest = parts.next().unwrap_or(at);
    let subject = rest.split('.').next().unwrap_or(rest).to_string();
    let nid = (table == "functions" && !subject.is_empty()).then(|| atlas_shared::nid(&subject));
    (subject, nid)
}

/// What the checks take of one side on one platform, so that it need not stay open beside the
/// others (atl-107.65).
pub(crate) struct Checked {
    faults: Vec<Fault>,
    /// The readings of a person's that the tool did not verify, and the sets with numbers that are
    /// not shown.
    not_verified: BTreeSet<String>,
    outputs: Result<Outputs, String>,
}

impl Checked {
    /// `side`, whose files lie at `root`, checked and then generated from; `next` is told between
    /// the two, and ends it.
    pub fn of(
        platform: &str,
        side: &App,
        root: &Path,
        libraries: &BTreeSet<String>,
        files: &[ChangedFile],
        next: &mut dyn FnMut() -> Result<(), String>,
    ) -> Result<Checked, String> {
        let faults = faults(platform, side, root, libraries, files);
        let not_verified = libraries
            .iter()
            .flat_map(|library| side.library_not_verified(library))
            .collect();
        next()?;
        Ok(Checked {
            faults,
            not_verified,
            outputs: outputs(side),
        })
    }

    /// A side that measures nothing on the platform.
    pub fn none(why: &str) -> Checked {
        Checked {
            faults: Vec::new(),
            not_verified: BTreeSet::new(),
            outputs: Err(why.to_string()),
        }
    }
}

/// What a side's check says of the libraries, annotations files and sets given, each fault as
/// `<file>: <at>: <code>: <message>`.
fn faults(
    platform: &str,
    side: &App,
    root: &Path,
    libraries: &BTreeSet<String>,
    files: &[ChangedFile],
) -> Vec<Fault> {
    let mut out = Vec::new();
    // A message naming a path of the side names it from the side's top, so the same fault on
    // both sides is the same fault (ATL-72: a set that does not resolve on either).
    let top = format!("{}/", root.display());
    let mut put = |file: &str, at: &str, code: &str, message: &str| {
        let message = message.replace(&top, "");
        let message = message.as_str();
        let (subject, nid) = subject_of(at);
        out.push(Fault {
            key: format!("{file}: {code}: {message}"),
            shown: format!("{file}: {at}: {code}: {message}"),
            conflict: Conflict {
                file: file.to_string(),
                library: library_of(file),
                at: at.to_string(),
                subject,
                code: code.to_string(),
                nid,
                message: message.to_string(),
            },
        });
    };
    for lib in libraries {
        let measured = format!("measured/{platform}/{lib}");
        let file = if platform == atlas_format::conventions::DEFAULT_PLATFORM {
            format!("names/{lib}.yaml")
        } else {
            format!("names/{platform}/{lib}.yaml")
        };
        if !root.join(&file).is_file() {
            continue;
        }
        if !atlas_format::layout::is_measured(&root.join(&measured)) {
            put(
                &file,
                "library",
                "unmeasured",
                "no measured/ file is of this library",
            );
            continue;
        }
        match side.library_faults(lib) {
            Ok(faults) => {
                for f in faults {
                    put(&file, &f.at, f.code, &f.message);
                }
            }
            Err(e) => put(&file, "", "unchecked", &format!("check could not say: {e}")),
        }
    }
    for f in files {
        let path = root.join(&f.path);
        if !path.is_file() {
            continue;
        }
        if f.path.starts_with("annotations/") && f.path.ends_with(".yaml") {
            let read = std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|t| atlas_choices::annotations::read(&t).map_err(|e| e.to_string()));
            let doc = match read {
                Ok(d) => d,
                Err(e) => {
                    put(&f.path, "", "unreadable", &e);
                    continue;
                }
            };
            let measured = crate::commands::check::measured_of_annotations(&path)
                .and_then(|m| atlas_format::layout::read_library(&m))
                .and_then(|m| crate::commands::check::annotation_measured(&doc, &m));
            match measured {
                Ok(m) => {
                    for x in side
                        .annotation_faults(&doc, &m)
                        .into_iter()
                        .chain(side.reading_faults(&doc, &m))
                    {
                        put(&f.path, &x.at, x.code, &x.message);
                    }
                }
                Err(e) => put(&f.path, "", "unmeasured", &e),
            }
        } else if let Some(name) = f
            .path
            .strip_prefix("sets/")
            .and_then(|n| n.strip_suffix(".list"))
        {
            if let Err(e) = crate::launch::set(root, &root.join("sets"), name) {
                for line in e.lines() {
                    put(&f.path, "", "set", line);
                }
            }
        }
    }
    out
}

/// `check`: each fault the head's check finds and the base's does not, over every library,
/// annotations file and set the pull request changes; and every head file that does not read.
pub(crate) fn contradictions(
    base: &Checked,
    head: &Checked,
    libraries: &BTreeSet<String>,
    unreadable: &[String],
) -> ReviewCheck {
    let (before, after) = (&base.faults, &head.faults);
    let mut was: BTreeMap<&str, usize> = BTreeMap::new();
    for f in before {
        *was.entry(f.key.as_str()).or_default() += 1;
    }
    let mut new = Vec::new();
    let mut conflicts = Vec::new();
    for f in after {
        match was.get_mut(f.key.as_str()) {
            Some(n) if *n > 0 => *n -= 1,
            _ => {
                new.push(f.shown.clone());
                conflicts.push(f.conflict.clone());
            }
        }
    }
    let mut now: BTreeMap<&str, usize> = BTreeMap::new();
    for f in after {
        *now.entry(f.key.as_str()).or_default() += 1;
    }
    let mut fixed = Vec::new();
    for f in before {
        match now.get_mut(f.key.as_str()) {
            Some(n) if *n > 0 => *n -= 1,
            _ => fixed.push(f.shown.clone()),
        }
    }
    let not_verified: Vec<String> = head
        .not_verified
        .difference(&base.not_verified)
        .cloned()
        .collect();
    let facts = Found::Conflicts {
        new: conflicts,
        gone: fixed.len(),
        unreadable: unreadable.len(),
        not_verified: not_verified.clone(),
    };
    let mut lines: Vec<String> = unreadable
        .iter()
        .map(|u| format!("unreadable: {u}"))
        .collect();
    lines.extend(new.iter().map(|n| format!("new: {n}")));
    lines.extend(fixed.iter().map(|n| format!("gone: {n}")));
    lines.extend(not_verified);
    let checked = if libraries.is_empty() {
        "no library".to_string()
    } else {
        libraries.iter().cloned().collect::<Vec<_>>().join(", ")
    };
    lines.push(format!("checked: {checked}, the libraries it changes"));
    if !new.is_empty() || !unreadable.is_empty() {
        let c = check(
            "check",
            Outcome::Fail,
            format!(
                "{} new contradiction(s), {} file(s) that do not read",
                new.len(),
                unreadable.len()
            ),
            lines,
        );
        return found(c, facts);
    }
    let c = check(
        "check",
        Outcome::Pass,
        format!(
            "no new contradiction ({} before, {} after)",
            before.len(),
            after.len()
        ),
        lines,
    );
    found(c, facts)
}

/// What a side generates: every header file and manual page by its path, and what the generator
/// refuses, by library.
pub(crate) struct Outputs {
    pub files: BTreeMap<String, String>,
    pub refused: BTreeMap<String, String>,
}

/// Every library's headers and manual pages generated from `side`, as the live preview generates
/// them (ATL-17), unsaved edits none.
fn outputs(side: &App) -> Result<Outputs, String> {
    let made = side
        .with_preview(|p, g| -> Result<Outputs, String> {
            let tree = atlas_generate::platform::Target::of_dir(&g.paths.measured);
            let mut files = BTreeMap::new();
            let mut refused = BTreeMap::new();
            for lib in p.libraries(g)? {
                match p.headers(g, &lib) {
                    Ok(h) => {
                        for (name, text) in h {
                            files.insert(format!("include/{}", tree.header(&name)), text);
                        }
                    }
                    Err(e) => {
                        refused.insert(lib.clone(), format!("headers: {e}"));
                        continue;
                    }
                }
                match p.manuals(g, &lib) {
                    Ok(pages) => {
                        for m in pages {
                            files.insert(
                                format!(
                                    "{}/{}",
                                    atlas_generate::manuals::DIR,
                                    atlas_generate::manuals::file(tree, &m.name)
                                ),
                                m.text,
                            );
                        }
                    }
                    Err(e) => {
                        refused.insert(lib.clone(), format!("manual pages: {e}"));
                    }
                }
            }
            Ok(Outputs { files, refused })
        })
        .map_err(|r| r.to_string())?;
    made
}

/// `generated`: include/ and man/ as each side generates them, file by file; the generator
/// refusing the head where it took the base fails.
pub(crate) fn generated(base: &Checked, head: &Checked) -> ReviewCheck {
    let (b, h) = match (&base.outputs, &head.outputs) {
        (_, Err(e)) => {
            return check(
                "generated",
                Outcome::Fail,
                "the pull request's side generates nothing",
                vec![e.clone()],
            )
        }
        (Err(e), Ok(h)) => {
            let lines = vec![format!("the base generates nothing: {e}")];
            return check(
                "generated",
                if h.refused.is_empty() {
                    Outcome::Pass
                } else {
                    Outcome::Fail
                },
                format!("{} file(s) generated from the pull request", h.files.len()),
                lines,
            );
        }
        (Ok(b), Ok(h)) => (b, h),
    };
    let mut lines = Vec::new();
    let mut names: BTreeSet<&String> = b.files.keys().collect();
    names.extend(h.files.keys());
    let (mut added, mut removed, mut changed) = (0, 0, 0);
    let mut gone = Vec::new();
    for n in names {
        match (b.files.get(n), h.files.get(n)) {
            (None, Some(t)) => {
                added += 1;
                lines.push(format!("{n}: new, {} line(s)", t.lines().count()));
            }
            (Some(_), None) => {
                removed += 1;
                gone.push(n.clone());
                lines.push(format!("{n}: no longer generated"));
            }
            (Some(x), Some(y)) if x != y => {
                changed += 1;
                let (plus, minus) = super::lines::counted(&super::lines::diff(x, y, 0));
                lines.push(format!("{n}: {plus} line(s) added, {minus} removed"));
            }
            _ => {}
        }
    }
    let mut refused = 0;
    let mut libraries = Vec::new();
    for (lib, why) in &h.refused {
        if b.refused.get(lib) != Some(why) {
            refused += 1;
            if !libraries.contains(lib) {
                libraries.push(lib.clone());
            }
            lines.push(format!("refused: {lib}: {why}"));
        }
    }
    let facts = Found::Generated {
        changed,
        added,
        gone,
        refused: libraries,
    };
    let said = format!(
        "{changed} file(s) of include/ and man/ changed, {added} new, {removed} no longer generated"
    );
    if refused > 0 {
        let c = check(
            "generated",
            Outcome::Fail,
            format!("the generator refuses {refused} library(ies) of the pull request; {said}"),
            lines,
        );
        return found(c, facts);
    }
    found(check("generated", Outcome::Pass, said, lines), facts)
}

/// Whether `path` is measured/'s console part: a platform's `hardware/` and
/// `firmware/<fw>/hardware/`, which `ingest-klog` gives and the `hardware` check holds.
fn console_part(path: &str) -> bool {
    let Some(rest) = path
        .strip_prefix("measured/")
        .and_then(|r| r.split_once('/'))
        .filter(|(p, _)| atlas_shared::platforms::is_platform(p))
        .map(|(_, r)| r)
    else {
        return false;
    };
    rest.starts_with("hardware/")
        || rest
            .strip_prefix("firmware/")
            .and_then(|r| r.split_once('/'))
            .is_some_and(|(_, r)| r.starts_with("hardware/"))
}

/// A writer that keeps each line, and tells `also` it.
struct Kept<'a> {
    lines: Vec<String>,
    buf: Vec<u8>,
    also: &'a mut dyn FnMut(String),
}

impl Kept<'_> {
    fn push(&mut self, raw: &[u8]) {
        let line = String::from_utf8_lossy(raw).trim_end().to_string();
        (self.also)(line.clone());
        self.lines.push(line);
    }
}

impl std::io::Write for Kept<'_> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.buf.extend_from_slice(bytes);
        while let Some(i) = self.buf.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=i).collect();
            self.push(&line);
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// `measured`: a static measured/ the pull request changes regenerated from the reviewer's store
/// over the head (`measure --all --check`), byte for byte; what the store lacks cannot be
/// verified here, and fails the verdict as a difference does.
pub(crate) fn measured(
    files: &[ChangedFile],
    head: &Path,
    place: &Place,
    cancelled: &dyn Fn() -> bool,
    line: &mut dyn FnMut(String),
) -> ReviewCheck {
    let changed: Vec<&ChangedFile> = files
        .iter()
        .filter(|f| f.path.starts_with("measured/") && !console_part(&f.path))
        .collect();
    let n = changed.len();
    let m = |c: ReviewCheck, r: Remade| {
        found(
            c,
            Found::Measured {
                measured: r,
                files: n,
            },
        )
    };
    if changed.is_empty() {
        let c = check(
            "measured",
            Outcome::Pass,
            "measured/ is not changed, but for what the console's runs give",
            Vec::new(),
        );
        return m(c, Remade::Untouched);
    }
    let mut lines: Vec<String> = changed
        .iter()
        .map(|f| format!("{} {}", f.status, f.path))
        .collect();
    let at = Place {
        root: head.to_path_buf(),
        store: place.store.clone(),
        home: place.home.clone(),
        sweep: place.sweep.clone(),
    };
    let mut ctx = match at.context() {
        Ok(c) => c,
        Err(e) => {
            lines.push(e);
            let c = check(
                "measured",
                Outcome::CannotVerify,
                "measured/ cannot be made again here (fails by default)",
                lines,
            );
            return m(c, Remade::CannotVerify);
        }
    };
    let digest = atlas_measure::ingest::MEASURING_DIGEST;
    if ctx.project.file.orbatlas.measuring_digest != digest {
        lines.push(format!(
            "orbatlas.toml says measured/ was made with the measuring digest {}; this orbatlas \
             measures with {digest}",
            ctx.project.file.orbatlas.measuring_digest
        ));
        let c = check(
            "measured",
            Outcome::CannotVerify,
            "measured/ was made by other measuring code: cannot verify here (fails by default)",
            lines,
        );
        return m(c, Remade::CannotVerify);
    }
    let measured = ctx.measured();
    let mut out = Kept {
        lines: Vec::new(),
        buf: Vec::new(),
        also: line,
    };
    let mut sink = Vec::new();
    let ran = {
        let mut io = Io {
            out: &mut sink,
            err: &mut out,
        };
        in_project::all_into(&mut ctx, &measured, &measured, true, cancelled, &mut io)
    };
    let shown = format!("{}/", head.display());
    let said: Vec<String> = out
        .lines
        .iter()
        .map(|l| l.replace(&shown, ""))
        .filter(|l| !l.starts_with("note: ") && !l.ends_with("difference(s) or failure(s)"))
        .collect();
    match ran {
        Ran::Cancelled => m(
            check("measured", Outcome::CannotVerify, "cancelled", lines),
            Remade::Cancelled,
        ),
        Ran::Done(0) => m(
            check(
                "measured",
                Outcome::Pass,
                format!(
                    "{} file(s) of measured/ changed, each what the reviewer's store gives",
                    changed.len()
                ),
                lines,
            ),
            Remade::Reproduces,
        ),
        Ran::Done(_) => {
            let lacking = |l: &String| l.contains("holds no");
            let cannot = !said.is_empty() && said.iter().all(lacking);
            lines.extend(said);
            if cannot {
                m(check(
                    "measured",
                    Outcome::CannotVerify,
                    "the reviewer's store lacks what measured/ is made from: cannot verify (fails \
                     by default)",
                    lines,
                ), Remade::CannotVerify)
            } else {
                m(
                    check(
                        "measured",
                        Outcome::Fail,
                        "measured/ is not what the reviewer's store gives: it does not reproduce",
                        lines,
                    ),
                    Remade::Differs,
                )
            }
        }
    }
}

/// `hardware`: each console run the pull request adds or changes under hardware/: its klog with
/// its record, neither holding a user id unmasked (decision-14), and measured/<platform>/hardware what
/// `ingest-klog` gives the head's runs. The raw capture is the owner's and never published, so a
/// klog is held to the cut's rule here, never to its capture.
pub(crate) fn hardware(files: &[ChangedFile], head: &Path) -> ReviewCheck {
    let runs: BTreeSet<String> = files
        .iter()
        .filter_map(|f| f.path.strip_prefix("hardware/"))
        .filter_map(|p| {
            p.strip_suffix(".klog")
                .or_else(|| p.strip_suffix(".json"))
                .map(str::to_string)
        })
        .collect();
    let derived = files.iter().any(|f| console_part(&f.path));
    if runs.is_empty() && !derived {
        let c = check(
            "hardware",
            Outcome::Pass,
            "no console run is added or changed",
            Vec::new(),
        );
        return found(c, Found::Hardware { runs: 0, faults: 0 });
    }
    let mut lines = Vec::new();
    let mut bad = 0;
    let mut apart = 0;
    for run in &runs {
        let (klog, record) = (
            head.join(format!("hardware/{run}.klog")),
            head.join(format!("hardware/{run}.json")),
        );
        match (klog.is_file(), record.is_file()) {
            (false, false) => {
                lines.push(format!("{run}: removed"));
                continue;
            }
            (true, false) => {
                bad += 1;
                lines.push(format!("{run}: a klog without its record ({run}.json)"));
                continue;
            }
            (false, true) => {
                bad += 1;
                lines.push(format!("{run}: a record without its klog ({run}.klog)"));
                continue;
            }
            (true, true) => {}
        }
        let record_text = std::fs::read_to_string(&record).unwrap_or_default();
        let doc: serde_json::Value = match serde_json::from_str(&record_text) {
            Ok(d) => d,
            Err(e) => {
                bad += 1;
                lines.push(format!("{run}.json: not JSON: {e}"));
                continue;
            }
        };
        if atlas_format::hardware::holds_user_id(&record_text) {
            bad += 1;
            lines.push(format!(
                "{run}.json holds a user id unmasked: the cut writes it as {} (decision-14)",
                atlas_format::hardware::USER_TOKEN
            ));
        }
        let text = std::fs::read_to_string(&klog).unwrap_or_default();
        let masked = atlas_measure::hardware::mask_user_ids(
            &text,
            &atlas_measure::hardware::user_id_tags(&doc),
        );
        if masked != text {
            bad += 1;
            let first = text
                .lines()
                .zip(masked.lines())
                .position(|(a, b)| a != b)
                .map_or(0, |i| i + 1);
            lines.push(format!(
                "{run}.klog holds a user id unmasked (line {first}): the cut masks it as {} \
                 (decision-14, docs/klog-cut.md)",
                atlas_format::hardware::USER_TOKEN
            ));
        } else {
            lines.push(format!("{run}.klog: no user id unmasked"));
        }
        if masked == text {
            // atl-107.119: whether two lines are of one thing is for who reviews the run to read.
            let shown = atlas_measure::hardware::numbers_shown(&doc, &text);
            let shown = shown.unwrap_or_else(|e| vec![format!("its numbers do not read: {e}")]);
            lines.extend(shown.iter().map(|line| format!("{run}: {line}")));
        }
        let raw = doc["raw_capture"]["file"].as_str();
        lines.push(if raw.is_none() && doc.get("mark").is_some() {
            format!(
                "{run}: the record names no raw capture: the klog is the program's own lines as \
                 its author cut them, and nothing holds them to what the console printed"
            )
        } else {
            format!(
                "{run}: {} is the owner's capture, not public and not in the pull request: the \
                 klog is held to the cut's rule, not to the capture",
                raw.unwrap_or("its raw capture")
            )
        });
        let context = doc["context"].as_array().into_iter().flatten();
        let context: Vec<&str> = context.filter_map(|t| t.as_str()).collect();
        if doc.get("values").is_some() && !context.is_empty() {
            lines.push(format!(
                "{run}: no number is read from the lines of {}",
                context.join(", ")
            ));
        }
        let corroboration = doc["corroboration"].as_array().into_iter().flatten();
        let files: BTreeSet<&str> = corroboration
            .filter_map(|c| c["source"]["image"].as_str())
            .collect();
        if !files.is_empty() {
            let files: Vec<&str> = files.into_iter().collect();
            lines.push(format!(
                "{run}: values are known from {}, the owner's module files, which are not public \
                 either: their form is held here, and the files by ingest-klog --raw",
                files.join(", ")
            ));
        }
    }
    // measured/<platform>/hardware is what ingest-klog gives the head's runs, byte for byte.
    let measured = head.join("measured");
    let given = crate::commands::klog::given(
        &head.join("hardware"),
        &head.join("external/ps4libdoc"),
        &measured,
    );
    match given {
        Err(e) => {
            bad += 1;
            lines.push(format!("ingest-klog refuses the runs: {e}"));
        }
        Ok(given) => {
            // atl-107.119: who accepts a run has to see what its record does not count, and what
            // it leaves out before what it does not read.
            let mut all = Vec::new();
            for g in &given {
                let doc: serde_json::Value = serde_json::from_str(&g.text).unwrap_or_default();
                all.extend(atlas_format::hardware::values::not_counted(&doc));
            }
            // A PS5's run lies under hardware/ps5/, and its files name it by its id alone.
            let ids: BTreeSet<&str> = runs
                .iter()
                .map(|r| r.rsplit('/').next().unwrap_or(r))
                .collect();
            all.retain(|(run, _)| ids.contains(run.as_str()));
            all.sort_by_key(|(_, line)| !line.starts_with("the record leaves out"));
            apart += all.len();
            lines.extend(all.iter().map(|(run, line)| format!("{run}: {line}")));
            let mut there = BTreeSet::new();
            for under in crate::commands::klog::hardware_dirs(&measured) {
                for f in std::fs::read_dir(measured.join(&under))
                    .into_iter()
                    .flatten()
                    .flatten()
                {
                    let name = f.file_name().to_string_lossy().into_owned();
                    if name.ends_with(".json") {
                        there.insert(format!("{under}/{name}"));
                    }
                }
            }
            for g in &given {
                let rel = &g.rel;
                there.remove(rel);
                for f in &g.faults {
                    bad += 1;
                    lines.push(format!("measured/{rel}: {f}"));
                }
                let now = std::fs::read_to_string(measured.join(rel)).ok();
                match now {
                    Some(t) if t == g.text => {}
                    Some(_) => {
                        bad += 1;
                        lines.push(format!(
                            "measured/{rel}: not what ingest-klog gives the runs"
                        ));
                    }
                    None => {
                        bad += 1;
                        lines.push(format!("measured/{rel}: missing; ingest-klog gives it"));
                    }
                }
            }
            for stale in there {
                bad += 1;
                lines.push(format!("measured/{stale}: no run gives it"));
            }
        }
    }
    let facts = Found::Hardware {
        runs: runs.len(),
        faults: bad,
    };
    if bad > 0 {
        let c = check(
            "hardware",
            Outcome::Fail,
            format!("{bad} problem(s) with the console's runs"),
            lines,
        );
        return found(c, facts);
    }
    let c = check(
        "hardware",
        Outcome::Pass,
        format!(
            "{} run(s) added or changed, masked, and measured/hardware what ingest-klog gives{}",
            runs.len(),
            match apart {
                0 => String::new(),
                n => format!("; {n} thing(s) that a run does not count are named below"),
            }
        ),
        lines,
    );
    found(c, facts)
}

/// ATL-72: a check made on PS4 and again on another platform the review touches, as one: the
/// worse outcome, each platform's words, its lines under its platform, and the facts summed.
pub(crate) fn merged(first: ReviewCheck, other: ReviewCheck, platform: &str) -> ReviewCheck {
    let worse = |a: Outcome, b: Outcome| match (a, b) {
        (Outcome::Fail, _) | (_, Outcome::Fail) => Outcome::Fail,
        (Outcome::CannotVerify, _) | (_, Outcome::CannotVerify) => Outcome::CannotVerify,
        _ => Outcome::Pass,
    };
    let p = platform.to_uppercase();
    let found = match (first.found, other.found) {
        (
            Some(Found::Conflicts {
                mut new,
                gone,
                unreadable,
                mut not_verified,
            }),
            Some(Found::Conflicts {
                new: n2,
                gone: g2,
                unreadable: u2,
                not_verified: v2,
            }),
        ) => {
            new.extend(n2);
            not_verified.extend(v2);
            Some(Found::Conflicts {
                new,
                gone: gone + g2,
                unreadable: unreadable + u2,
                not_verified,
            })
        }
        (
            Some(Found::Generated {
                changed,
                added,
                mut gone,
                mut refused,
            }),
            Some(Found::Generated {
                changed: c2,
                added: a2,
                gone: o2,
                refused: r2,
            }),
        ) => {
            gone.extend(o2);
            refused.extend(r2.into_iter().map(|l| format!("{platform}/{l}")));
            Some(Found::Generated {
                changed: changed + c2,
                added: added + a2,
                gone,
                refused,
            })
        }
        (a, b) => a.or(b),
    };
    let mut lines = first.lines;
    lines.extend(other.lines.into_iter().map(|l| format!("{p}: {l}")));
    ReviewCheck {
        check: first.check,
        outcome: worse(first.outcome, other.outcome),
        said: format!("{}; {p}: {}", first.said, other.said),
        lines,
        found,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a person read and the tool did not verify is said of the side that brings it, and is no
    /// contradiction.
    #[test]
    fn a_reading_not_verified_is_said_and_is_no_conflict() {
        let side = |said: &[&str]| Checked {
            not_verified: said.iter().map(|s| s.to_string()).collect(),
            ..Checked::none("no output is asked for")
        };
        let of = |base: &[&str], head: &[&str]| {
            let c = contradictions(&side(base), &side(head), &BTreeSet::new(), &[]);
            assert_eq!(c.outcome, Outcome::Pass);
            let Some(Found::Conflicts { not_verified, .. }) = c.found else {
                panic!("{:?}", c.found)
            };
            (not_verified, c.lines)
        };
        let (new, lines) = of(&["A"], &["A", "B"]);
        assert_eq!(new, ["B"]);
        assert!(lines.contains(&"B".to_string()) && !lines.contains(&"A".to_string()));
        assert_eq!(of(&["A"], &["A"]).0, Vec::<String>::new());
    }

    #[test]
    fn a_fault_s_library_is_the_whole_name_of_its_file() {
        let of = |file: &str| super::library_of(file);
        let is = |library: &str| Some(library.to_string());
        assert_eq!(is("libSceInvented"), of("names/libSceInvented.yaml"));
        assert_eq!(
            is("libSceInvented.native"),
            of("names/ps5/libSceInvented.native.yaml")
        );
        assert_eq!(
            is("libSceInvented.native"),
            of("annotations/ps5/13.60/libSceInvented.native.yaml")
        );
        // The control: a set is of no library.
        assert_eq!(None, of("sets/invented.list"));
    }

    #[test]
    fn measured_s_console_part_is_told_from_the_rest() {
        assert!(console_part("measured/ps4/hardware/libX.json"));
        assert!(console_part(
            "measured/ps4/firmware/9.00/hardware/libX.json"
        ));
        // Control: a library's own file, and another firmware's, are measured/'s static part.
        assert!(!console_part("measured/ps4/libX/core.json"));
        assert!(!console_part("measured/ps4/firmware/9.00/libX/core.json"));
        assert!(!console_part("measured/hardware/libX.json"));
        assert!(!console_part("hardware/run.klog"));
    }

    #[test]
    fn a_link_or_a_submodule_fails_the_files_check() {
        let f = |status: &str| ChangedFile {
            status: status.into(),
            path: "names/x.yaml".into(),
        };
        assert_eq!(files(&[f("M")], &[]).outcome, Outcome::Pass);
        // Control: the same file as a symbolic link fails.
        assert_eq!(
            files(&[f("M (a symbolic link)")], &[]).outcome,
            Outcome::Fail
        );
        assert_eq!(
            files(&[f("M")], &["x: a submodule".into()]).outcome,
            Outcome::Fail
        );
    }

    /// Who accepts a run sees what its record leaves out and what it does not read, and the check
    /// passes with it (atl-107.119), for a run on either platform (atl-107.120). The run is invented.
    /// The controls count everything, and hold the PS5's run to a file that lies elsewhere.
    #[test]
    fn what_a_run_does_not_count_is_named_and_is_no_failure() {
        for platform in ["ps4", "ps5"] {
            a_run_says_what_it_does_not_count(platform);
        }
    }

    fn a_run_says_what_it_does_not_count(platform: &str) {
        let ps5 = platform == "ps5";
        let below = if ps5 { "ps5/" } else { "" };
        let run = "2026-02-01-synth-lamps";
        let moved = std::cell::Cell::new(false);
        let said = |broken: &str, left: bool| {
            let head = atlas_testkit::temp::TempDir::new().expect("fixture directory");
            let hardware = head.join("hardware");
            let runs = hardware.join(below);
            std::fs::create_dir_all(&runs).unwrap();
            let core = head.join("measured/ps5/libScePad/core.json");
            std::fs::create_dir_all(core.parent().unwrap()).unwrap();
            let exports = serde_json::json!({
                "image": {"platform": "ps5", "firmware": "13.60",
                          "source_path": "/system/common/lib/libScePad.sprx"},
                "functions": {"YndgXqQVV7c": {}}});
            std::fs::write(core, exports.to_string()).unwrap();
            std::fs::create_dir_all(head.join("external")).unwrap();
            std::os::unix::fs::symlink(
                atlas_testkit::synthetic("hardware/ps4libdoc"),
                head.join("external/ps4libdoc"),
            )
            .unwrap();
            let mut log = "stamp    commit aaaaaaa   package synth-lamps   title SYNT00002\n\
                stamp    firmware 11.008.001 (0x11008001), rc 0x00000000\n\
                synth.note  done\n"
                .to_string();
            if ps5 {
                log = log.replace("11.008.001 (0x11008001)", "13.590.001 (0x13590001)");
            }
            for (round, who, state) in [
                ("round 1, ", "RED", "1"),
                ("round 1, ", "GREEN", "0"),
                ("round 2, ", "RED", "1"),
                ("round 1, ", "BROKEN", broken),
                ("round 3, ", "RED", "4"),
            ] {
                if left || round != "round 3, " {
                    log +=
                        &format!("synth.lamps  {round}asked for {who}: state 0x0000000{state}\n");
                }
            }
            let mut record = serde_json::json!({
                "schema": "orbatlas-hw-run/1", "run": run, "log": format!("{run}.klog"),
                "firmware": "11.00", "title": "SYNT00002", "package": "synth-lamps.pkg",
                "harness": {"repository": "none", "branch": "none", "commit": "aaaaaaa",
                            "source": "none: written for the tests"},
                "custody": "Invented for the tests.", "raw_capture": null, "mark": "synth.",
                "control": {"repeats": ["red"], "why": "the red lamp was asked for twice"},
                "targets": {}, "void": {}, "context": ["note"], "corroboration": [],
                "values": {"lamps": {
                    "function": "scePadReadState", "library": "libScePad", "arg": 1,
                    "module": "/system/common/lib/libScePad.sprx", "task": "atl-107.119",
                    "offset": 8, "bytes": 4, "way": "returned", "word": "state",
                    "lines": {"tag": "lamps", "begin": ["round 1, ", "round 2, "]},
                    "person": {"after": "asked for", "until": ":"},
                    "seen": {"RED": {"tag": "red", "did": "turned the red lamp on"},
                             "GREEN": {"tag": "green", "did": "turned the green lamp on"},
                             "BROKEN": {"tag": "broken", "did": "turned the broken lamp on"}}}},
            });
            if ps5 {
                record["platform"] = "ps5".into();
                record["firmware"] = "13.60".into();
            }
            if left {
                record["values"]["lamps"]["left_out"] =
                    serde_json::json!({"BROKEN": "the red lamp came on instead"});
                record["unread"] =
                    serde_json::json!({"lamps": {"round 3, ": "the lamps were moved"}});
            }
            std::fs::write(runs.join(format!("{run}.klog")), log).unwrap();
            std::fs::write(runs.join(format!("{run}.json")), record.to_string()).unwrap();
            let measured = head.join("measured");
            let external = head.join("external/ps4libdoc");
            for g in crate::commands::klog::given(&hardware, &external, &measured).unwrap() {
                assert_eq!(g.rel, format!("{platform}/hardware/libScePad.json"));
                let rel = match moved.get() {
                    true => g.rel.replace("ps5/", "ps4/"),
                    false => g.rel,
                };
                let at = measured.join(&rel);
                std::fs::create_dir_all(at.parent().unwrap()).unwrap();
                std::fs::write(at, g.text).unwrap();
            }
            let file = ChangedFile {
                path: format!("hardware/{below}{run}.klog"),
                status: "A".into(),
            };
            super::hardware(&[file], &head)
        };
        let check = said("1", true);
        assert_eq!(check.outcome, Outcome::Pass, "{check:?}");
        assert!(
            check.said.contains("2 thing(s) that a run does not count"),
            "{check:?}"
        );
        let lines = check.lines.join("\n");
        for want in [
            "leaves out broken (\"BROKEN\") of libScePad:YndgXqQVV7c:arg1 +0x8, which gave 0x1: \
             the red lamp came on instead",
            "lamps of libScePad:YndgXqQVV7c:arg1 +0x8 does not read line 8, which gave 0x4: \
             the lamps were moved",
            "no number is read from the lines of note",
            &format!(
                "red of lamps +0x8: 0x1, did: turned the red lamp on. It rests on:\n\
                 {below}{run}:   line 4: \"round 1, asked for RED: state 0x00000001\"\n\
                 {below}{run}:   line 6: \"round 2, asked for RED: state 0x00000001\"\n"
            ),
            "line 8 of lamps is read by no group and has state 0x4: \
             \"round 3, asked for RED: state 0x00000004\"",
        ] {
            assert!(lines.contains(want), "{lines}");
        }
        let all = said("2", false);
        assert_eq!(all.outcome, Outcome::Pass, "{all:?}");
        assert!(!all.said.contains("does not count"), "{all:?}");
        assert!(!all.lines.join("\n").contains("leaves out"), "{all:?}");
        moved.set(true);
        let elsewhere = said("2", false);
        assert_eq!(
            elsewhere.outcome,
            if ps5 { Outcome::Fail } else { Outcome::Pass }
        );
        let lines = elsewhere.lines.join("\n");
        assert_eq!(
            lines.contains("measured/ps5/hardware/libScePad.json: missing"),
            ps5
        );
        assert_eq!(
            lines.contains("measured/ps4/hardware/libScePad.json: no run gives it"),
            ps5
        );
    }
}
