// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The check: every contradiction between a names document and the measurements, and what
//! waits for a measurement.

use super::*;

/// One contradiction: where in the names document, a stable code, and a sentence.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Fault {
    /// Argument counts at the check's inputs, independent of its diagnostic.
    #[serde(skip)]
    pub arguments: Option<ArgumentConflict>,
    pub at: String,
    pub code: &'static str,
    pub message: String,
}

/// A parameter count outside a measured bound, in that bound's calling-convention class.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ArgumentConflict {
    pub class: &'static str,
    pub entered: u64,
    pub measured: u64,
    pub minimum: bool,
}

/// What a check found: its contradictions, and what waits for a measurement. The names check's and
/// the annotations check's, one collector.
#[derive(Default)]
pub(crate) struct Faults(pub(crate) Vec<Fault>, pub(crate) Vec<Fault>);

impl Faults {
    /// An entry waiting for a measurement, not a contradiction (ps4-abi ABI-97, option D).
    pub(crate) fn wait(
        &mut self,
        at: impl Into<String>,
        code: &'static str,
        message: impl Into<String>,
    ) {
        self.1.push(Fault {
            arguments: None,
            at: at.into(),
            code,
            message: message.into(),
        });
    }

    fn report(self) -> Report {
        Report {
            faults: self.0,
            pending: self.1,
            missing: Vec::new(),
            differs: Vec::new(),
        }
    }

    pub(crate) fn add(
        &mut self,
        at: impl Into<String>,
        code: &'static str,
        message: impl Into<String>,
    ) {
        self.0.push(Fault {
            arguments: None,
            at: at.into(),
            code,
            message: message.into(),
        });
    }

    pub(crate) fn unknown_keys(
        &mut self,
        at: &str,
        entry: &Map<String, Value>,
        known: &[&str],
        what: &str,
    ) {
        for key in entry.keys().filter(|k| !known.contains(&k.as_str())) {
            self.add(
                format!("{at}.{key}"),
                "unknown-key",
                format!("{what} has no key {key:?}"),
            );
        }
    }
}

pub(crate) fn items<'v>(doc: &'v Map<String, Value>, key: &str) -> &'v [Value] {
    doc.get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// Every contradiction between a names document and the measurements: the image's (`measured`), a
/// console's (`hardware`, ps4-abi decision-9) and every caller corpus beyond the system modules (`corpora`,
/// ps4-abi decision-10), with `headers` to look a `freebsd` header source up in. Empty means consistent.
/// Where two measurements of one thing disagree, that is reported and neither is chosen.
pub fn check_all(
    names: &Map<String, Value>,
    measured: Option<&Value>,
    hardware: Option<&Value>,
    corpora: &[Value],
    headers: &dyn HeaderMembers,
) -> Vec<Fault> {
    report_all(names, measured, hardware, corpora, headers, &NotAssessed).faults
}

/// What `ps4-abi check` says of a names document: its contradictions, and what waits for a
/// measurement (ps4-abi ABI-97, option D).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// Contradictions: a names document with any is refused.
    pub faults: Vec<Fault>,
    /// Entries waiting for exact arity: a fixed parameter list the measurement does not yet fix,
    /// one per missing bound. Not a failure: the generator declares such an entry `sceFoo()`.
    pub pending: Vec<Fault>,
    /// What an entry marked `ready: true` still misses (ps4-abi ABI-104), one per element, with the methods
    /// that could still establish it. Not a failure: marking ready is the person's call, except
    /// where the header declares the function with unspecified arguments, `ready-but-unspecified`,
    /// a fault (ATL-54).
    pub missing: Vec<Fault>,
    /// What an older firmware or an older SDK arm contradicts of an unscoped entry, and the declared
    /// version does not: `differs-in-older-version`, pending (ps4-abi decision-29 §2, ABI-117).
    pub differs: Vec<Fault>,
}

/// As [`check_all`], with what is pending beside the contradictions, and what an entry marked ready
/// still misses as `readiness` assesses it. `names` is taken as it
/// applies to `measured`'s firmware, and every SDK arm of its gated functions is checked too
/// (ps4-abi decision-29 §2, [`crate::scopes::report_versions`] with no older root).
pub fn report_all(
    names: &Map<String, Value>,
    measured: Option<&Value>,
    hardware: Option<&Value>,
    corpora: &[Value],
    headers: &dyn HeaderMembers,
    readiness: &dyn Readiness,
) -> Report {
    crate::scopes::report_versions(names, measured, hardware, corpora, &[], headers, readiness)
}

/// The check of a names document whose entries are unscoped, as [`crate::scopes::resolve`] leaves
/// it, against one version's measurement: what [`report_all`] runs for each version.
pub fn report_plain(
    names: &Map<String, Value>,
    measured: Option<&Value>,
    hardware: Option<&Value>,
    corpora: &[Value],
    headers: &dyn HeaderMembers,
    readiness: &dyn Readiness,
) -> Report {
    let read = Measurements::of(measured, hardware, corpora);
    report_over(names, &read, hardware, corpora, headers, readiness)
}

/// What the check reads of the measurements whatever the names say (ATL-38): the records that do not
/// read as their model, where two measurements disagree, and the measurement with every corpus
/// and the console's laid over it. A session reads it once and checks every edit over it.
#[derive(Debug, Clone)]
pub struct Measurements {
    /// The records that do not read; where any does, nothing else is checked.
    unreadable: Vec<Fault>,
    /// Where a corpus or the console disagrees with the measurement.
    faults: Vec<Fault>,
    merged: Value,
}

impl Measurements {
    pub fn of(
        measured: Option<&Value>,
        hardware: Option<&Value>,
        corpora: &[Value],
    ) -> Measurements {
        let mut f = Faults::default();
        // A record that does not read as its model is reported, and the measurement is not
        // checked against: an ill-typed record would otherwise read as an empty one (ATL-7.5).
        let unreadable = measured
            .map(atlas_format::measured::unreadable)
            .unwrap_or_default();
        if !unreadable.is_empty() {
            for (at, why) in unreadable {
                f.add(
                    format!("measured.{at}"),
                    "unreadable-record",
                    format!("the measurement's record does not read as its model: {why}"),
                );
            }
            return Measurements {
                unreadable: f.0,
                faults: Vec::new(),
                merged: Value::Null,
            };
        }
        let with_corpora = measured.map(|m| {
            for corpus in corpora {
                for (at, code, why) in crate::measured::corpus_contradictions(m, corpus) {
                    f.add(at, code, format!("{why}. Neither is taken over the other"));
                }
            }
            crate::measured::corpus_overlay(m, corpora)
        });
        let measured = with_corpora.as_ref();
        if let (Some(m), Some(h)) = (measured, hardware) {
            for (key, code, why) in crate::measured::hardware_contradictions(m, h) {
                f.add(
                    format!("measured.{key}"),
                    code,
                    format!("{why}. Neither is taken over the other: re-measure, or fix the tool"),
                );
            }
        }
        for (key, why) in measured
            .map(crate::reach::contradictions)
            .unwrap_or_default()
        {
            f.add(
                format!("measured.{key}"),
                crate::reach::CONTRADICTION,
                format!("{why}. Neither is taken over the other: measure again, or fix the tool"),
            );
        }
        Measurements {
            unreadable: Vec::new(),
            faults: f.0,
            merged: crate::measured::hardware_overlay(measured, hardware),
        }
    }
}

/// As [`report_plain`], over what was read of the measurements already: `read` is
/// [`Measurements::of`] the measurement, `hardware` and `corpora`.
pub fn report_over(
    names: &Map<String, Value>,
    read: &Measurements,
    hardware: Option<&Value>,
    corpora: &[Value],
    headers: &dyn HeaderMembers,
    readiness: &dyn Readiness,
) -> Report {
    let mut f = Faults::default();
    if !read.unreadable.is_empty() {
        f.0.clone_from(&read.unreadable);
        return f.report();
    }
    f.0.clone_from(&read.faults);
    let measured = &read.merged;
    let schema = names.get("schema");
    if !schema
        .and_then(Value::as_str)
        .is_some_and(|s| atlas_format::schema::accepts(s, SCHEMA))
    {
        f.add(
            "schema",
            "bad-schema-version",
            format!(
                "{} is not a version this tool knows ({SCHEMA})",
                schema.map_or_else(|| "nothing".into(), Value::to_string)
            ),
        );
        return f.report();
    }
    for key in names.keys().filter(|k| {
        !TOP_KEYS.contains(&k.as_str())
            && crate::entries::SourceEntryKind::section(k, false).is_none()
    }) {
        f.add(
            key.as_str(),
            "unknown-key",
            format!("a names file has no top-level key {key:?}"),
        );
    }
    if names.get("library") != measured.get("library") {
        f.add(
            "library",
            "wrong-library",
            format!(
                "this file names {} and the measurements are of {}",
                names.get("library").unwrap_or(&Value::Null),
                measured.get("library").unwrap_or(&Value::Null)
            ),
        );
    }
    if let Some(h) = hardware.filter(|h| names.get("library") != h.get("library")) {
        f.add(
            "library",
            "wrong-library",
            format!(
                "this file names {} and the console's measurements are of {}",
                names.get("library").unwrap_or(&Value::Null),
                h.get("library").unwrap_or(&Value::Null)
            ),
        );
    }
    let sizes = structure_sizes(names, measured);
    let misspelled = declarations::misspelled(names);
    f.0.extend(misspelled.iter().cloned());
    check_functions(&mut f, names, measured, &sizes);
    check_structures(&mut f, names, measured, headers);
    for (at, code, why) in crate::constant_sets::check(
        names,
        Some(measured),
        &FamiliesOf(headers),
        &|t| headers.declares_type(t),
        &|f| headers.libc_params(f),
        &|n| headers.freebsd_define(n),
    ) {
        f.add(at, code, why);
    }
    check_kernel_errors(&mut f, names, measured, headers);
    check_error_names(&mut f, names, headers);
    check_labels(&mut f, names);
    check_objects(&mut f, names);
    check_wide_chars(&mut f, names);
    if let Err(faults) = header_declarations(names, headers) {
        f.0.extend(faults.into_iter().filter(|x| !misspelled.contains(x)));
    }
    check_provenance(&mut f, names);
    let mut report = f.report();
    check_ready(&mut report, names, measured, corpora, hardware, readiness);
    report
}

/// What an entry is held to beside its own fields, for [`contradicts`]: a function by its NID, a
/// layout by its measured key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Function,
    Structure,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Function => "function",
            Kind::Structure => "structure",
        }
    }
}

/// Whether a fault at `at` is about the entry at `prefix`: the entry itself or one of its parts.
pub fn is_under(at: &str, prefix: &str) -> bool {
    at.strip_prefix(prefix)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '[', ':']))
}

/// The one rule of which faults contradict an entry (ps4-abi ABI-111), for check's `ready` and for the
/// progress groups alike: a fault about the names entry itself, at one of `prefixes`, or about what
/// the entry is held to, one of `subjects` — a corpus that disagrees with a function's measurement
/// (`callers/<id>.functions.<nid>`), or a console run with a layout's (`measured.<key>`).
pub fn contradicts(at: &str, prefixes: &[String], subjects: &[(Kind, &str)]) -> bool {
    prefixes.iter().any(|p| is_under(at, p))
        || subjects.iter().any(|(kind, key)| match kind {
            _ if key.is_empty() => false,
            Kind::Function => at
                .strip_prefix("callers/")
                .and_then(|rest| rest.split_once('.'))
                .is_some_and(|(_, rest)| is_under(rest, &format!("functions.{key}"))),
            Kind::Structure => is_under(at, &format!("measured.{key}")),
        })
}

/// What the check has read when it asks what a consistent entry marked ready still misses: the
/// names document, the measurement with every corpus and the console's run laid over it, the
/// corpora and the console's run themselves.
pub struct ReadyFacts<'a> {
    pub names: &'a Map<String, Value>,
    pub measured: &'a Value,
    pub corpora: &'a [Value],
    pub hardware: Option<&'a Value>,
}

/// What a consistent entry marked `ready: true` still misses (ps4-abi ABI-104), each element as a line,
/// `<prefix><what>: <methods>`: the progress checklist's, which lives with the workbench above
/// this crate. Never a fault: marking ready is the person's call.
pub trait Readiness {
    fn missing(&self, facts: &ReadyFacts, section: &str, entry: &Value) -> Vec<String>;

    /// Why the header declares the function `entry` names with unspecified arguments, `sceFoo()`,
    /// by the generator's own verdict, or `None` where it declares a list (ATL-54). An entry marked
    /// ready that the header declares so is a fault: ready says the entry says what it can, and
    /// the header says nothing of its arguments. `None` where nothing is assessed.
    fn unspecified(&self, _facts: &ReadyFacts, _section: &str, _entry: &Value) -> Option<String> {
        None
    }
}

/// No checklist: nothing is reported missing. What [`check_all`] uses, whose faults do not depend
/// on it.
pub struct NotAssessed;

impl Readiness for NotAssessed {
    fn missing(&self, _: &ReadyFacts, _: &str, _: &Value) -> Vec<String> {
        Vec::new()
    }
}

/// `ready: true` (ps4-abi ABI-104): `true` or absent; refused on an entry any fault is about; and on a
/// consistent entry, every element it still misses, reported and not failed.
pub(super) fn check_ready(
    report: &mut Report,
    names: &Map<String, Value>,
    measured: &Value,
    corpora: &[Value],
    hardware: Option<&Value>,
    readiness: &dyn Readiness,
) {
    let facts = ReadyFacts {
        names,
        measured,
        corpora,
        hardware,
    };
    for (section, key) in [("functions", "function"), ("structures", "structure")] {
        for (i, entry) in items(names, section).iter().enumerate() {
            let Some(ready) = entry.get("ready") else {
                continue;
            };
            let name = entry[key].as_str().unwrap_or("?");
            let at = format!("{section}.{name}");
            if ready != &Value::Bool(true) {
                report.faults.push(Fault {
                    arguments: None,
                    at: format!("{at}.ready"),
                    code: "bad-ready",
                    message: format!(
                        "{ready} is not `true`: an entry not ready leaves the key out"
                    ),
                });
                continue;
            }
            let prefixes = [at.clone(), format!("{section}[{i}]")];
            let nid = entry["function"].as_str().map(nid);
            let subjects: Vec<(Kind, &str)> = if section == "functions" {
                nid.iter().map(|n| (Kind::Function, n.as_str())).collect()
            } else {
                bound_keys(entry)
                    .into_iter()
                    .map(|k| (Kind::Structure, k))
                    .collect()
            };
            let against: Vec<String> = report
                .faults
                .iter()
                .filter(|f| contradicts(&f.at, &prefixes, &subjects))
                .map(|f| format!("{}: {}", f.at, f.code))
                .collect();
            if !against.is_empty() {
                report.faults.push(Fault {
                    arguments: None,
                    at: format!("{at}.ready"),
                    code: "ready-with-a-contradiction",
                    message: format!(
                        "marked ready, and the entry contradicts the measurement ({}). Ready is a \
                         judgement on a consistent entry; fix the entry first",
                        against.join("; ")
                    ),
                });
                continue;
            }
            if let Some(why) = readiness.unspecified(&facts, section, entry) {
                report.faults.push(Fault {
                    arguments: None,
                    at: format!("{at}.ready"),
                    code: "ready-but-unspecified",
                    message: format!(
                        "marked ready, and the header declares {name} with unspecified arguments: \
                         {why}. Ready says the entry says what it can; settle the list or leave \
                         the mark out"
                    ),
                });
            }
            for message in readiness.missing(&facts, section, entry) {
                report.missing.push(Fault {
                    arguments: None,
                    at: format!("{at}.ready"),
                    code: "ready-but-missing",
                    message,
                });
            }
        }
    }
}
