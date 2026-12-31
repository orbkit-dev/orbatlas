// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Labels (ps4-abi ABI-76): names for addresses the image does not export.

use super::*;

/// An address as a names file or a measured file writes it: `0x` and hex digits. atlas-format's
/// one reader, under the name the checker's callers know it by.
pub use atlas_format::conventions::address as parse_address;

/// What [`report_plain`] finds in `names` by the rules that read no more of `measured` than where its
/// exports are: every label left in names/, every object, every type that spells `wchar_t` (ATL-43),
/// every source, doc and manual field (ps4-abi decision-18, -24, -33), and every text no generated
/// file may publish ([`crate::published`]). The same functions check runs, cheap enough to run at
/// every edit, which is what abi-session holds an edit to at the moment it is made (ps4-abi
/// decision-35).
pub fn document_faults(names: &Map<String, Value>, measured: &Value) -> Vec<Fault> {
    let mut faults = document_faults_but_texts(names, measured);
    faults.extend(crate::published::faults(names));
    faults
}

/// [`document_faults`] of `before` and of `after`, as an edit compares them: the texts only of the
/// entries it changed (atl-107.97), since a text alike in both has the same faults in both.
pub fn document_faults_changed(
    before: &Map<String, Value>,
    after: &Map<String, Value>,
    measured: &Value,
) -> (Vec<Fault>, Vec<Fault>) {
    let (had, now) = crate::published::faults_changed(before, after);
    let with = |names, texts| {
        let mut faults = document_faults_but_texts(names, measured);
        faults.extend(texts);
        faults
    };
    (with(before, had), with(after, now))
}

fn document_faults_but_texts(names: &Map<String, Value>, _measured: &Value) -> Vec<Fault> {
    let mut f = Faults::default();
    f.0.extend(crate::structure_id::check(names));
    check_labels(&mut f, names);
    check_objects(&mut f, names);
    check_wide_chars(&mut f, names);
    check_provenance(&mut f, names);
    f.0
}

/// A label names an unexported function for a person reading the code: it lives in annotations/,
/// with the image its address holds for (ps4-abi decision-38, ABI-153), and names/ holds none.
pub(super) fn check_labels(f: &mut Faults, names: &Map<String, Value>) {
    for (i, _) in items(names, "labels").iter().enumerate() {
        f.add(
            format!("labels[{i}]"),
            "label-in-names",
            "an unexported function's name lives in annotations/<platform>/<firmware>/<library>.yaml, \
             keyed to the image its address holds for (decision-38): move it there",
        );
    }
}

/// Every source on `entry` held to ps4-abi decision-18's rules, as names/ holds its own, and every name
/// and type in it backed by one: what annotations/ reuses for its entries (ps4-abi decision-38). `what` is
/// the kind of entry, which decides the parts a source must back (`label`, `local`, `field`,
/// `structure`).
pub fn source_faults(at: &str, what: &str, entry: &Map<String, Value>) -> Vec<Fault> {
    let mut f = Faults::default();
    check_entry_sources(&mut f, at, what, entry);
    // A run is laid over the layouts of names/ alone, so nothing here can hold a model's claim to it.
    if what == "field" {
        no_run_backs_it(&mut f, at, entry);
    }
    f.0
}

/// ⚠ A field that nothing holds to what a run is known to have returned takes no [`MODEL_RUN`]
/// source: the run it names might not exist.
fn no_run_backs_it(f: &mut Faults, at: &str, field: &Map<String, Value>) {
    let sources = field.get("sources").and_then(Value::as_array);
    for (i, source) in sources.into_iter().flatten().enumerate() {
        if source["kind"] == MODEL_RUN {
            f.add(
                format!("{at}.sources[{i}]"),
                "bad-source",
                format!(
                    "a {MODEL_RUN} source backs the type of a field of names/ alone, which is held \
                     to the values known of the run: no run is laid over a structure of an image's \
                     own"
                ),
            );
        }
    }
}
