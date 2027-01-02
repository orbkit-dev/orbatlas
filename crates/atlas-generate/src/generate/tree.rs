// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A tree: every header of every library, read from `names/` and `measured/` (and its roots).

use super::*;

/// The names files in `names` (and those edited, ATL-17), as library names, sorted.
pub fn libraries<'n>(names: impl Into<NamesDir<'n>>) -> Vec<String> {
    names.into().libraries()
}

/// The libraries measured in `measured_dir`, a platform's root, by their directories there
/// (decision-26), sorted: with a names file or without, each may have declarations from its
/// measurement alone (ps4-abi decision-14).
pub fn measured_libraries(measured_dir: &std::path::Path) -> Vec<String> {
    atlas_format::layout::libraries(measured_dir)
}

/// How a header and a refusal name `library`'s measurement in its root: its directory, `<lib>/`.
pub fn library_file(library: &str) -> String {
    format!("{library}/")
}

/// The last component of `dir`, then `file`: how a header names its inputs, the same on every
/// machine. Another platform's directory (`measured/ps5`, `names/ps5`) is named with the one it is
/// in, so PS5's inputs are never cited as PS4's (decision-20).
pub(super) fn shown(dir: &std::path::Path, file: &str) -> String {
    match crate::roots::shown_dir(dir) {
        Some(d) => format!("{d}/{file}"),
        None => file.to_string(),
    }
}

/// How a header names `file` in `dir`, as [`generate_with`] passes it to [`header_text`].
pub fn input_path(dir: &std::path::Path, file: &str) -> String {
    shown(dir, file)
}

/// How the header for `library` names its names file in `names`, which need not exist (an edited
/// one exists, ATL-17).
pub fn names_input<'n>(names: impl Into<NamesDir<'n>>, library: &str) -> String {
    let names = names.into();
    let file = format!("{library}.yaml");
    if names.has(library) {
        shown(names.dir, &file)
    } else {
        format!(
            "{} (none: nothing in this library is named by hand)",
            shown(names.dir, &file)
        )
    }
}

/// Every header for `wanted`, plus `types.h`, as file name → text. Nothing is written.
pub fn generate<'n>(
    names_dir: impl Into<NamesDir<'n>>,
    measured_dir: &std::path::Path,
    wanted: &[String],
    headers: &dyn names::HeaderMembers,
) -> Result<BTreeMap<String, String>, Refused> {
    generate_with(names_dir, measured_dir, None, None, headers, wanted)
}

/// `library`'s image measurement, its files in `<measured_dir>/<library>/` assembled
/// (decision-26): nothing laid over it but what the code was read doing through each argument
/// ([`atlas_choices::reach`]) and what an empty globals file says ([`empty_scan`]).
pub fn image_for(measured_dir: &std::path::Path, library: &str) -> Result<Value, Refused> {
    let measured_file = library_file(library);
    let mut doc = atlas_choices::reach::read(measured_dir, library).map_err(Refused)?;
    empty_scan(measured_dir, library, &mut doc);
    // A record that does not read as its model generates nothing, rather than reading as an empty
    // record that establishes nothing (ATL-7.5).
    let unreadable = atlas_format::measured::unreadable(&doc);
    if !unreadable.is_empty() {
        let detail: Vec<String> = unreadable
            .iter()
            .map(|(at, why)| format!("  {at}: {why}"))
            .collect();
        return refuse(format!(
            "{}: a record does not read as its model:\n{}",
            shown(measured_dir, &measured_file),
            detail.join("\n")
        ));
    }
    Ok(doc)
}

/// The `globals` record of a scan that found no access, put into `doc` where `library`'s file is one.
///
/// The ingest scans every image it measures, and writes no `globals` key where the scan recorded no
/// access to the image's writable data (atlas-measure's `globals::record`). The file is written all
/// the same, with the digest of the code that made it, so that digest is what tells a scan that
/// found nothing from a document no code measured ([`atlas_format::layout::unmeasured`]). An image
/// beside the library's own has no record here: its view drops this one (atlas-app).
fn empty_scan(measured_dir: &std::path::Path, library: &str, doc: &mut Value) {
    use atlas_format::layout;
    if !doc["globals"].is_null() {
        return;
    }
    let file = layout::file(&layout::library_dir(measured_dir, library), "globals");
    let scanned =
        layout::recorded_digest(&file).is_some_and(|d| d != layout::unmeasured("globals"));
    if scanned {
        doc["globals"] = serde_json::json!({
            "addresses": [], "method": EMPTY_SCAN,
            // Not known, which an absent key would read as none.
            "not_established": {"undecoded": null}
        });
    }
}

/// What an empty globals file says, and what it cannot.
const EMPTY_SCAN: &str = "the globals scan of the image recorded no access to its writable data \
    (ABI-152). Its file then names no instruction the scan could not decode, so an access after one \
    is not excluded";

/// `library`'s measurement as its header is generated from: the image's, with every caller corpus
/// (ps4-abi decision-10) and a console's measurements (ps4-abi decision-9) laid over it, or refused where they
/// disagree.
pub fn measured_for(measured_dir: &std::path::Path, library: &str) -> Result<Value, Refused> {
    let measured_file = library_file(library);
    let measured = image_for(measured_dir, library)?;
    // decision-20: a root holds one platform's measurements; an image of another is in the wrong
    // root, and its header would be written into the other's tree.
    let (of, here) = (
        crate::platform::Target::of(&measured),
        crate::platform::Target::of_dir(measured_dir),
    );
    if of != here {
        return refuse(format!(
            "{}: the image is {}'s, and this root holds {}'s (decision-20)",
            shown(measured_dir, &measured_file),
            of.os,
            here.os
        ));
    }
    // Every caller corpus beyond the system modules, beside the image's (ps4-abi decision-10): a
    // disagreement generates nothing, and a ceiling the image's file lacks comes from the
    // strongest corpus that has one, which its comment names.
    let corpora = crate::inputs::read_corpora(measured_dir, library).map_err(Refused)?;
    let found: Vec<(String, String)> = corpora
        .iter()
        .flat_map(|c| atlas_choices::measured::corpus_contradictions(&measured, c))
        .map(|(at, _, why)| (at, why))
        .collect();
    if !found.is_empty() {
        let detail: Vec<String> = found
            .iter()
            .map(|(k, why)| format!("  {k}: {why}"))
            .collect();
        return refuse(format!(
            "{} contradicts its caller corpora:\n{}",
            shown(measured_dir, &measured_file),
            detail.join("\n")
        ));
    }
    let measured = atlas_choices::measured::corpus_overlay(&measured, &corpora);
    // A console's measurements of this library, beside the image's (ps4-abi decision-9). Where the two
    // disagree nothing is generated; where they agree the console's exact size is used.
    let hardware_file = format!("hardware/{library}.json");
    match std::fs::read_to_string(measured_dir.join(&hardware_file)) {
        Ok(text) => {
            let hardware: Value = serde_json::from_str(&text)
                .or_else(|e| refuse(format!("{}: {e}", shown(measured_dir, &hardware_file))))?;
            let found = atlas_choices::measured::hardware_contradictions(&measured, &hardware);
            if !found.is_empty() {
                let detail: Vec<String> = found
                    .iter()
                    .map(|(k, code, why)| format!("  {k}: {why} ({code})"))
                    .collect();
                return refuse(format!(
                    "{} contradicts {}:\n{}",
                    shown(measured_dir, &hardware_file),
                    shown(measured_dir, &measured_file),
                    detail.join("\n")
                ));
            }
            Ok(atlas_choices::measured::hardware_overlay(
                Some(&measured),
                Some(&hardware),
            ))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(measured),
        Err(e) => refuse(format!("{}: {e}", shown(measured_dir, &hardware_file))),
    }
}

/// As [`generate`], and with `external` — `external/ps4libdoc` — also `<lib>.names.h` per library:
/// every measured function whose name is known, as a NID and nothing more (ps4-abi decision-8). With `docs`,
/// a `/** */` block above each declaration something describes (ps4-abi decision-24).
pub fn generate_with<'n>(
    names_dir: impl Into<NamesDir<'n>>,
    measured_dir: &std::path::Path,
    external: Option<&std::path::Path>,
    docs: Option<&atlas_external::freebsd_doc::Docs>,
    headers: &dyn names::HeaderMembers,
    wanted: &[String],
) -> Result<BTreeMap<String, String>, Refused> {
    let mut out = BTreeMap::new();
    out.insert(
        TYPES_FILE.to_string(),
        types_h(crate::platform::Target::of_dir(measured_dir)),
    );
    let names = names_dir.into();
    let stamp = Stamp::of(names);
    let tree = Tree {
        names,
        external,
        docs,
        headers,
        stamp: &stamp,
    };
    for library in wanted {
        let measured = measured_for(measured_dir, library)?;
        let shown_measured = shown(measured_dir, &library_file(library));
        generate_library(&mut out, &tree, library, &measured, &shown_measured, &[])?;
    }
    with_notices(out, docs)
}

/// One library's measurement as a header is generated from it: laid over (corpora, a console's runs,
/// the older roots' versions), how the header cites it, and each older root's measurement.
#[derive(Debug, Clone)]
pub struct Measured {
    pub library: String,
    pub measured: Value,
    pub shown: String,
    pub older: Vec<(String, Value)>,
}

/// The measurement of each library of `wanted` over a platform's `roots`, oldest first, as
/// [`generate_roots`] generates from it (ps4-abi decision-29 §3).
pub fn measured_roots(
    roots: &[crate::roots::Root],
    external: Option<&std::path::Path>,
    wanted: &[String],
) -> Result<Vec<Measured>, Refused> {
    let Some(newest) = roots.last() else {
        return refuse("no root to generate from".to_string());
    };
    let mut out = Vec::new();
    for library in wanted {
        if roots.len() == 1 {
            out.push(Measured {
                library: library.clone(),
                measured: measured_for(&newest.dir, library)?,
                shown: shown(&newest.dir, &library_file(library)),
                older: Vec::new(),
            });
            continue;
        }
        let mut measured = crate::roots::measured_in(newest, library)
            .map_err(Refused)?
            .ok_or_else(|| {
                Refused(format!(
                    "{}: the newest root does not measure {library}, and a header declares the \
                     newest measured firmware (decision-29 §3)",
                    newest.file(library)
                ))
            })?;
        let older = crate::roots::older_measured(roots, library).map_err(Refused)?;
        let ranges: Option<BTreeMap<String, Option<String>>> = match external {
            Some(external) => Some(
                atlas_external::known::known_names_of(library, &measured, external)
                    .map_err(Refused)?
                    .into_iter()
                    .map(|(nid, k)| (nid, k.firmware))
                    .collect(),
            ),
            None => None,
        };
        crate::roots::overlay_versions(&mut measured, &newest.firmware, &older, ranges.as_ref());
        out.push(Measured {
            library: library.clone(),
            measured,
            shown: newest.file(library),
            older,
        });
    }
    Ok(out)
}

/// As [`generate_with`], over a platform's `roots`, oldest first (ps4-abi decision-29 §3): each header
/// declares the newest root's facts, and an older root narrows nothing. It records, on each
/// declaration, an export an older root lacks (`available since`) and each fact an older root
/// measured otherwise. One root is exactly [`generate_with`] over it.
pub fn generate_roots<'n>(
    names_dir: impl Into<NamesDir<'n>>,
    roots: &[crate::roots::Root],
    external: Option<&std::path::Path>,
    docs: Option<&atlas_external::freebsd_doc::Docs>,
    headers: &dyn names::HeaderMembers,
    wanted: &[String],
) -> Result<BTreeMap<String, String>, Refused> {
    let Some(newest) = roots.last() else {
        return refuse("no root to generate from".to_string());
    };
    if roots.len() == 1 {
        return generate_with(names_dir, &newest.dir, external, docs, headers, wanted);
    }
    let mut out = BTreeMap::new();
    out.insert(
        TYPES_FILE.to_string(),
        types_h(crate::platform::Target::of_dir(&newest.dir)),
    );
    let names = names_dir.into();
    let stamp = Stamp::of(names);
    let tree = Tree {
        names,
        external,
        docs,
        headers,
        stamp: &stamp,
    };
    for m in measured_roots(roots, external, wanted)? {
        generate_library(&mut out, &tree, &m.library, &m.measured, &m.shown, &m.older)?;
    }
    with_notices(out, docs)
}

/// One library's headers, `types.h` beside them, as [`generate_roots`] writes them for it alone,
/// from its measurement `m` ([`measured_roots`]) and names `n` ([`named`]) read already from
/// `names_dir` and `external` (ATL-56.1: a names edit reads no measurement again). Nothing is
/// written.
pub fn generate_read<'n>(
    names_dir: impl Into<NamesDir<'n>>,
    external: Option<&std::path::Path>,
    docs: Option<&atlas_external::freebsd_doc::Docs>,
    headers: &dyn names::HeaderMembers,
    m: &Measured,
    n: &Named,
) -> Result<BTreeMap<String, String>, Refused> {
    let mut out = BTreeMap::new();
    out.insert(
        TYPES_FILE.to_string(),
        types_h(crate::platform::Target::of(&m.measured)),
    );
    let names = names_dir.into();
    let stamp = Stamp::of(names);
    let tree = Tree {
        names,
        external,
        docs,
        headers,
        stamp: &stamp,
    };
    generate_named(&mut out, &tree, &m.library, &m.measured, &m.shown, n)?;
    with_notices(out, docs)
}

/// ps4libdoc's names of one library's exports, by NID, with the dumps that list each: read once
/// and shared (ATL-56.1).
pub type Exports = std::sync::Arc<BTreeMap<String, atlas_external::known::Known>>;

/// One library's names as a header is generated from them: its names file resolved to the declared
/// version, every export's known name by NID (ps4libdoc), and how the header cites the file.
#[derive(Debug, Clone)]
pub struct Named {
    pub names_doc: Map<String, Value>,
    /// Whether `names/<lib>.yaml` exists: a library nobody named has an empty document.
    pub has_names: bool,
    pub known: BTreeMap<String, String>,
    /// The same, with the ps4libdoc dumps that list each: what `<lib>.names.h` is written from.
    pub exports: Exports,
    pub shown: String,
}

/// `library`'s names in `names` over `measured` and the `older` roots' measurements, as
/// [`generate_library`] reads them, with every export's known name from `external`.
pub fn named<'n>(
    names: impl Into<NamesDir<'n>>,
    library: &str,
    measured: &Value,
    older: &[(String, Value)],
    external: Option<&std::path::Path>,
) -> Result<Named, Refused> {
    named_with(names, library, measured, older, |measured| match external {
        Some(external) => atlas_external::known::known_names_of(library, measured, external)
            .map(std::sync::Arc::new)
            .map_err(Refused),
        None => Ok(Exports::default()),
    })
}

/// As [`named`], with every export's known name as `exports` gives it once the names are read:
/// what [`named`] reads from external/ for `measured`, or, where it is read already, that
/// (ATL-56.1: a names edit reads no ps4libdoc dump again).
pub fn named_with<'n>(
    names: impl Into<NamesDir<'n>>,
    library: &str,
    measured: &Value,
    older: &[(String, Value)],
    exports: impl FnOnce(&Value) -> Result<Exports, Refused>,
) -> Result<Named, Refused> {
    let names_dir = names.into();
    let names_file = format!("{library}.yaml");
    // A library nobody named has an empty names file: its header holds what ps4-abi decision-14 lets
    // the measurement declare alone, or is not written.
    let names_doc = match names_dir
        .read(library, &shown(names_dir.dir, &names_file))
        .map_err(Refused)?
    {
        Some(doc) => doc,
        None => {
            let mut doc = Map::new();
            doc.insert("schema".into(), Value::String(names::SCHEMA.into()));
            doc.insert("library".into(), Value::String(library.to_string()));
            doc
        }
    };
    let firmware = atlas_choices::scopes::firmware_of(measured);
    let mut versions: Vec<(String, &Value)> = older.iter().map(|(f, d)| (f.clone(), d)).collect();
    versions.push((firmware.clone(), measured));
    let scope_faults = atlas_choices::scopes::scope_faults(&names_doc, &versions);
    if !scope_faults.is_empty() {
        let detail: Vec<String> = scope_faults
            .iter()
            .map(|f| format!("  {}: {}: {}", f.at, f.code, f.message))
            .collect();
        return refuse(format!(
            "{}: its versions do not fit the roots:\n{}",
            shown(names_dir.dir, &names_file),
            detail.join("\n")
        ));
    }
    let (names_doc, _) =
        atlas_choices::scopes::resolve_declared(&names_doc, &firmware, Some(measured));
    let exports = exports(measured)?;
    let known: BTreeMap<String, String> = exports
        .iter()
        .map(|(nid, k)| (nid.clone(), k.name.clone()))
        .collect();
    Ok(Named {
        names_doc,
        has_names: names_dir.has(library),
        known,
        exports,
        shown: names_input(names_dir, library),
    })
}

/// What every library's headers in a tree are generated with: `names/`, ps4libdoc's names
/// (`external/ps4libdoc`), the docs (ps4-abi decision-24) and the pinned headers.
#[derive(Clone, Copy)]
pub struct Tree<'a> {
    pub names: NamesDir<'a>,
    pub external: Option<&'a std::path::Path>,
    pub docs: Option<&'a atlas_external::freebsd_doc::Docs>,
    pub headers: &'a dyn names::HeaderMembers,
    /// What each header says it was generated from ([`Stamp::of`]).
    pub stamp: &'a Stamp,
}

/// One library's header, and its names header with `external`, from `measured` as read and laid
/// over, cited as `shown_measured`, into `out`. `older` is each older root's measurement: a `when`
/// variant is held to the roots (ps4-abi ABI-117), and the header declares the entry covering the newest
/// firmware and each function's newest SDK arm (ps4-abi decision-29 §3).
pub fn generate_library(
    out: &mut BTreeMap<String, String>,
    tree: &Tree,
    library: &str,
    measured: &Value,
    shown_measured: &str,
    older: &[(String, Value)],
) -> Result<(), Refused> {
    let named = named(tree.names, library, measured, older, tree.external)?;
    generate_named(out, tree, library, measured, shown_measured, &named)
}

/// As [`generate_library`], with `library`'s names read already: what [`named`] reads of them from
/// `tree`'s names/ and external/ over `measured` and the older roots (ATL-56.1: read once for the
/// headers, the pages and their refusal). Its names are held to its measurement once.
pub fn generate_named(
    out: &mut BTreeMap<String, String>,
    tree: &Tree,
    library: &str,
    measured: &Value,
    shown_measured: &str,
    named: &Named,
) -> Result<(), Refused> {
    generate_named_over(out, tree, library, measured, shown_measured, named, None)
}

/// As [`generate_named`], its names held to its measurement over `read`, what the check reads of
/// `measured` read once ([`contradictions_over`]).
pub fn generate_named_over(
    out: &mut BTreeMap<String, String>,
    tree: &Tree,
    library: &str,
    measured: &Value,
    shown_measured: &str,
    named: &Named,
    read: Option<&atlas_choices::scopes::Versions>,
) -> Result<(), Refused> {
    let Tree {
        names: names_dir,
        external,
        docs,
        headers,
        stamp,
    } = *tree;
    let Named {
        names_doc,
        has_names,
        known,
        exports,
        shown: names_shown,
    } = named;
    let h = Header {
        library,
        measured,
        names_doc,
        names_path: names_shown,
        measured_path: shown_measured,
        known,
        docs,
        headers,
        stamp,
    };
    let checked = contradictions_over(&h, read)?;
    let (header, alone) = header_and_alone(&h, &checked)?;
    if *has_names || alone > 0 {
        out.insert(format!("{library}.h"), header);
    }
    // ps4-abi decision-19: the runs a declaration without the sce prefix cites are hardware/'s, beside
    // names/ at the repository root; another platform's, hardware/<platform>/ (decision-29 §6b).
    let target = crate::platform::Target::of(measured);
    let root = match target.is_reference() {
        true => names_dir.dir.parent(),
        false => names_dir.dir.parent().and_then(std::path::Path::parent),
    };
    let hardware = root.map_or_else(|| "hardware".into(), |p| p.join("hardware"));
    // Only a run whose record is of a run schema: what `ingest-klog` holds to its raw capture.
    let recorded = atlas_format::runs::run_ids(&hardware, target.platform);
    let called = atlas_format::runs::run_calls(&hardware, target.platform);
    let runs: Vec<atlas_format::runs::RunCall> = called
        .into_iter()
        .filter(|c| recorded.contains(&c.run))
        .collect();
    if let Some(text) = unprefixed_header_text(&h, &runs, &checked)? {
        out.insert(format!("{library}.{UNPREFIXED}.h"), text);
    }
    // ps4-abi ABI-154: what only a system image exports, in that image's own header.
    for image in system_images(measured) {
        let stem = crate::roots::stem(image);
        let base_header = out.contains_key(&format!("{library}.h"));
        if let Some(text) = system_header_text(&h, image, base_header, &checked)? {
            put(out, format!("{stem}.h"), text)?;
        }
        if external.is_some() {
            if let Some(text) = names_header(
                library,
                measured,
                exports,
                shown_measured,
                HeaderOf::System(image),
                stamp,
            )? {
                put(out, format!("{stem}.names.h"), text)?;
            }
        }
    }
    if external.is_some() {
        if let Some(text) = names_header(
            library,
            measured,
            exports,
            shown_measured,
            HeaderOf::Base,
            stamp,
        )? {
            out.insert(format!("{library}.names.h"), text);
        }
    }
    Ok(())
}

fn with_notices(
    mut out: BTreeMap<String, String>,
    docs: Option<&atlas_external::freebsd_doc::Docs>,
) -> Result<BTreeMap<String, String>, Refused> {
    if let Some(docs) = docs {
        out.insert(
            "LICENSE-FreeBSD".into(),
            header_notices(docs, &out).map_err(Refused)?.render(),
        );
    }
    Ok(out)
}
