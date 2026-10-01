// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Every output over a whole data directory, as `ps4-abi generate`, `manuals`, `libc-report`,
//! `site` and `external-freebsd-man` made it: each file by its path, nothing written. Where each goes, and whether a stale file
//! beside it is removed or reported, is the caller's (atlas-app).

use std::collections::BTreeMap;
use std::path::Path;

use crate::reader::Paths;
use crate::roots::Root;

/// The platform's roots under `paths.measured`, oldest first, and the newest's directory.
fn roots(paths: &Paths) -> Result<(Vec<Root>, std::path::PathBuf), String> {
    let roots = crate::roots::of_platform(&paths.measured, atlas_format::conventions::REFERENCE)?;
    let newest = roots
        .last()
        .map_or_else(|| paths.measured.clone(), |r| r.dir.clone());
    Ok((roots, newest))
}

/// `include/orbis`: a header for every library names/ names or the newest root measures, their
/// names headers, `types.h` and the availability of every measured export (ps4-abi decision-29 §4), by file
/// name. `rows` is the firmware table ([`atlas_format::firmware::ROWS`]).
pub fn headers(
    paths: &Paths,
    pinned: &crate::Pinned,
    rows: &[atlas_format::firmware::Row],
) -> Result<BTreeMap<String, String>, String> {
    let (roots, newest) = roots(paths)?;
    let mut wanted: std::collections::BTreeSet<String> = crate::generate::libraries(&paths.names)
        .into_iter()
        .collect();
    wanted.extend(crate::generate::measured_libraries(&newest));
    let wanted: Vec<String> = wanted.into_iter().collect();
    if wanted.is_empty() {
        return Err(format!(
            "nothing measured in {} and no names file in {}",
            paths.measured.display(),
            paths.names.display()
        ));
    }
    // ps4-abi decision-24: FreeBSD's descriptions, from every pinned tree and external/freebsd-man. ⚠
    // Missing either is a failure, never a header quietly generated without them.
    let docs = atlas_external::freebsd_doc::Docs::load(&pinned.trees, &paths.freebsd_man)?;
    let mut written = crate::generate::generate_roots(
        &paths.names,
        &roots,
        Some(&paths.external),
        Some(&docs),
        pinned.headers(),
        &wanted,
    )
    .map_err(|e| e.0)?;
    let doc = crate::availability::availability(
        &roots,
        &crate::generate::measured_libraries(&newest),
        Some(&paths.external),
        rows,
        atlas_format::conventions::DEFAULT_PLATFORM,
    )?;
    written.insert(
        crate::availability::FILE.to_string(),
        crate::availability::render(&doc),
    );
    Ok(written)
}

/// `man/`: a manual page for every declared function, and the notices of what they carry, by path
/// under `man/`, each page linted by the pinned mandoc (ps4-abi decision-33). The second part is every
/// message the lint gave: a page with one is not clean.
pub fn manuals(
    paths: &Paths,
    pinned: &crate::Pinned,
) -> Result<(BTreeMap<String, String>, Vec<String>), String> {
    let (roots, newest) = roots(paths)?;
    let all = crate::manuals::libraries(&paths.names, &newest);
    let docs = atlas_external::freebsd_doc::Docs::load(&pinned.trees, &paths.freebsd_man)?;
    let pages = crate::manuals::manuals(
        &paths.names,
        &roots,
        &paths.external,
        &docs,
        pinned.headers(),
        &all,
        &all,
    )
    .map_err(|e| e.0)?;
    let declared =
        crate::manuals::declared(&paths.names, &roots, &paths.external, &all).map_err(|e| e.0)?;
    let known = |name: &str, section: &str| {
        (section == atlas_choices::see_also::SECTION && declared.contains_key(name))
            || docs.has_page(name, section)
    };
    let messages = crate::manuals::lint(pinned.mandoc(), &pages, &known)?;
    Ok((pages, messages))
}

/// `external/freebsd-man`, by path under it (ps4-abi decision-24, -40, -41): FreeBSD's one-line
/// descriptions from every pinned tree, the sections names/ carries from a page and the pages a person
/// matched, and the constant families names/' sets take.
pub fn freebsd_man(
    paths: &Paths,
    pinned: &crate::Pinned,
) -> Result<BTreeMap<String, String>, String> {
    let (roots, newest) = roots(paths)?;
    let libraries = crate::manuals::libraries(&paths.names, &newest);
    let mut families = std::collections::BTreeSet::new();
    for library in crate::generate::libraries(&paths.names) {
        let doc = crate::progress::names_of(&paths.names, &library)?;
        for set in doc
            .get("constants")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(from) = set.get("from") {
                let part = |k: &str| from[k].as_str().unwrap_or("").to_string();
                families.insert((part("tree"), part("header"), part("prefix")));
            }
        }
    }
    let wanted = |docs: &atlas_external::freebsd_doc::Docs| {
        crate::manuals::carried_pages(&paths.names, &roots, &paths.external, docs, &libraries)
            .map_err(|r| r.0)
    };
    atlas_external::freebsd_carry::transpose(&pinned.trees, &pinned.bin, &wanted, &families)
}

/// `include/libc-report.md` (ps4-abi decision-17).
pub fn libc_report(paths: &Paths, pinned: &crate::Pinned) -> Result<String, String> {
    crate::libc_report::current(&paths.measured, &paths.external, pinned)
}

/// The public site, by path (ps4-abi decision-34), from `paths` (whose `include` holds the headers it
/// offers). ⚠ Refused, naming each, where a file would carry what the site may not publish: a path
/// of this host (its home, `stores`, the directory it runs in, its scratch directory) or FreeBSD's
/// prose beyond what a manual page carries under its notice.
pub fn site(
    paths: &Paths,
    pinned: &crate::Pinned,
    stores: &[&Path],
) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let site = crate::reader::site(paths, pinned)?;
    let forbidden = crate::site::Forbidden::load(&site, stores)?;
    crate::site::build(&site, pinned.mandoc(), Some(&forbidden))
}
