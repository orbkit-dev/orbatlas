// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A tree: every header of every library, read from `names/` and `measured/` (and its roots).

use super::*;

/// The names files in `names` (and those edited, ATL-17), as library names, sorted.
pub fn libraries<'n>(names: impl Into<NamesDir<'n>>) -> Vec<String> {
    names.into().libraries()
}

/// The libraries measured in `measured_dir`, by their files there, sorted: with a names file or
/// without, each may have declarations from its measurement alone (ps4-abi decision-14).
pub fn measured_libraries(measured_dir: &std::path::Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(measured_dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_file())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.strip_suffix(".json").map(str::to_string)
        })
        .collect();
    out.sort();
    out
}

/// The last component of `dir`, then `file`: how a header names its inputs, the same on every
/// machine.
pub(super) fn shown(dir: &std::path::Path, file: &str) -> String {
    match dir.file_name() {
        Some(last) => format!("{}/{file}", last.to_string_lossy()),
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

/// `library`'s image measurement, `<measured_dir>/<library>.json`, as read: nothing laid over it.
pub fn image_for(measured_dir: &std::path::Path, library: &str) -> Result<Value, Refused> {
    let measured_file = format!("{library}.json");
    let measured_text =
        std::fs::read_to_string(measured_dir.join(&measured_file)).or_else(|e| {
            refuse(format!(
                "{}: {e}",
                measured_dir.join(&measured_file).display()
            ))
        })?;
    let doc: Value = serde_json::from_str(&measured_text)
        .or_else(|e| refuse(format!("{}: {e}", shown(measured_dir, &measured_file))))?;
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

/// `library`'s measurement as its header is generated from: the image's, with every caller corpus
/// (ps4-abi decision-10) and a console's measurements (ps4-abi decision-9) laid over it, or refused where they
/// disagree.
pub fn measured_for(measured_dir: &std::path::Path, library: &str) -> Result<Value, Refused> {
    let measured_file = format!("{library}.json");
    let measured = image_for(measured_dir, library)?;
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
    let hardware_file = format!("hardware/{measured_file}");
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
    out.insert(TYPES_FILE.to_string(), TYPES_H.to_string());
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
        let shown_measured = shown(measured_dir, &format!("{library}.json"));
        generate_library(&mut out, &tree, library, &measured, &shown_measured, &[])?;
    }
    Ok(out)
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
                shown: shown(&newest.dir, &format!("{library}.json")),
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
                atlas_external::ps4libdoc::known_names_of(library, &measured, external)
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
    out.insert(TYPES_FILE.to_string(), TYPES_H.to_string());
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
    Ok(out)
}

/// One library's names as a header is generated from them: its names file resolved to the declared
/// version, every export's known name by NID (ps4libdoc), and how the header cites the file.
#[derive(Debug, Clone)]
pub struct Named {
    pub names_doc: Map<String, Value>,
    /// Whether `names/<lib>.yaml` exists: a library nobody named has an empty document.
    pub has_names: bool,
    pub known: BTreeMap<String, String>,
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
    let known: BTreeMap<String, String> = match external {
        Some(external) => atlas_external::ps4libdoc::known_names_of(library, measured, external)
            .map_err(Refused)?
            .into_iter()
            .map(|(nid, k)| (nid, k.name))
            .collect(),
        None => BTreeMap::new(),
    };
    Ok(Named {
        names_doc,
        has_names: names_dir.has(library),
        known,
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
        shown: names_shown,
    } = named(names_dir, library, measured, older, external)?;
    let h = Header {
        library,
        measured,
        names_doc: &names_doc,
        names_path: &names_shown,
        measured_path: shown_measured,
        known: &known,
        docs,
        headers,
        stamp,
    };
    let (header, alone) = header_and_alone(&h)?;
    if has_names || alone > 0 {
        out.insert(format!("{library}.h"), header);
    }
    // ps4-abi decision-19: the runs a declaration without the sce prefix cites are hardware/'s, beside
    // names/ at the repository root.
    let hardware = names_dir
        .dir
        .parent()
        .map_or_else(|| "hardware".into(), |p| p.join("hardware"));
    // Only a run whose record is of a run schema: what `ingest-klog` holds to its raw capture.
    let recorded = atlas_format::runs::run_ids(&hardware);
    let runs: Vec<atlas_format::runs::RunCall> = atlas_format::runs::run_calls(&hardware)
        .into_iter()
        .filter(|c| recorded.contains(&c.run))
        .collect();
    if let Some(text) = unprefixed_header_text(&h, &runs)? {
        out.insert(format!("{library}.{UNPREFIXED}.h"), text);
    }
    // ps4-abi ABI-154: what only a system image exports, in that image's own header.
    for image in system_images(measured) {
        let stem = crate::roots::stem(image);
        let base_header = out.contains_key(&format!("{library}.h"));
        if let Some(text) = system_header_text(&h, image, base_header)? {
            put(out, format!("{stem}.h"), text)?;
        }
        if let Some(external) = external {
            if let Some(text) = names_header(
                library,
                measured,
                external,
                shown_measured,
                HeaderOf::System(image),
                stamp,
            )? {
                put(out, format!("{stem}.names.h"), text)?;
            }
        }
    }
    if let Some(external) = external {
        if let Some(text) = names_header(
            library,
            measured,
            external,
            shown_measured,
            HeaderOf::Base,
            stamp,
        )? {
            out.insert(format!("{library}.names.h"), text);
        }
    }
    Ok(())
}
