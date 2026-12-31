// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Every output over a whole data directory, as `ps4-abi generate`, `manuals`, `libc-report`,
//! `site` and `external-freebsd-man` made it: each file by its path, nothing written. Where each goes, and whether a stale file
//! beside it is removed or reported, is the caller's (atlas-app). decision-20: the headers and the
//! manual pages are a tree per platform ([`trees`], [`manual_trees`]), the site one for both.

use std::collections::BTreeMap;
use std::path::Path;

use crate::names_dir::NamesDir;
use crate::platform::Target;
use crate::reader::Paths;
use crate::roots::Root;

/// The platform's roots under `paths.measured`, oldest first, and the newest's directory.
fn roots(paths: &Paths) -> Result<(Vec<Root>, std::path::PathBuf), String> {
    let roots = crate::roots::of_root(&paths.measured)?;
    let newest = roots
        .last()
        .map_or_else(|| paths.measured.clone(), |r| r.dir.clone());
    Ok((roots, newest))
}

/// `include/`: each platform's tree that `paths` (PS4's trees, [`Paths::targets`]) holds anything
/// of, as [`headers`] writes it, by its path under include/ (`orbis/libkernel.h`,
/// `prospero/libkernel.h`), PS4's first, and the headers that choose between them, `orbabi/`
/// ([`crate::common`]). Refused where one tree is, naming its platform.
pub fn trees(
    paths: &Paths,
    pinned: &crate::Pinned,
    rows: &[atlas_format::firmware::Row],
) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::from([("UNLICENSE".into(), crate::UNLICENSE.into())]);
    let mut read = Vec::new();
    for target in paths.targets() {
        let on = paths.on(target);
        let of = |e: String| format!("{} ({}): {e}", target.os, target.tree);
        let written = headers(&on, pinned, rows).map_err(of)?;
        let newest = roots(&on)?.1;
        read.push(crate::common::Tree::read(target, &newest, &written).map_err(of)?);
        out.extend(
            written
                .into_iter()
                .map(|(name, text)| (target.header(&name), text)),
        );
    }
    let docs = atlas_external::freebsd_doc::Docs::load(&pinned.trees, &paths.freebsd_man)?;
    let notices = crate::generate::header_notices(&docs, &out)?;
    out.retain(|name, _| !name.ends_with("/LICENSE-FreeBSD"));
    out.insert("LICENSE-FreeBSD".into(), notices.render());
    let stamp = crate::generate::Stamp::of(NamesDir::from(&paths.names));
    out.extend(crate::common::files(&read, &stamp)?);
    Ok(out)
}

/// What every tree holds beside its libraries' headers, which no names file changes:
/// `availability.json` of every export the newest of `roots` measures (ps4-abi decision-29 §4)
/// and `kernel_error.h` (decision-17; decision-20: PS5's names none), by file name. The platform is
/// the roots'.
pub fn tree_files(
    roots: &[Root],
    external: &Path,
    pinned: &crate::Pinned,
    rows: &[atlas_format::firmware::Row],
) -> Result<BTreeMap<String, String>, String> {
    let newest = roots.last().ok_or("no root to read")?;
    let target = Target::of_dir(&newest.dir);
    let doc = crate::availability::availability(
        roots,
        &crate::generate::measured_libraries(&newest.dir),
        Some(external),
        rows,
        target.platform,
    )?;
    Ok(BTreeMap::from([
        (
            crate::availability::FILE.to_string(),
            crate::availability::render(&doc),
        ),
        (
            crate::kernel_error::FILE.to_string(),
            crate::kernel_error::of_target(target, &pinned.trees)?,
        ),
    ]))
}

/// One platform's tree (`include/orbis`, `include/prospero`, the platform `paths.measured` is of):
/// a header for every library names/ names or the newest root measures, their names headers,
/// `types.h`, `kernel_error.h` (decision-17) and the availability of every measured export (ps4-abi
/// decision-29 §4), by file name. `rows` is the firmware table ([`atlas_format::firmware::ROWS`]).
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
    written.extend(tree_files(&roots, &paths.external, pinned, rows)?);
    written.extend(kernel_files(&roots, NamesDir::from(&paths.names))?);
    Ok(written)
}

/// What every tree holds of the kernel interfaces its measured libraries use (ATL-88):
/// `kernel-interfaces.json`, `kernel-syscalls.csv` and `kernel-ioctls.csv` of the newest of
/// `roots`, each function named as `names` (the platform's names/) names it, by file name. A root
/// with no library file writes them with empty lists.
pub fn kernel_files(roots: &[Root], names: NamesDir) -> Result<BTreeMap<String, String>, String> {
    crate::kernel_summary::named_files(crate::kernel_summary::of_roots(roots)?, names)
}

/// `man/`: each platform's tree that `paths` holds anything of ([`Paths::targets`]), as
/// [`manuals`] writes it, by path under `man/` (`orbis/man3/<name>.3`, `prospero/man3/<name>.3`),
/// and every message the lint gave on any of them.
pub fn manual_trees(
    paths: &Paths,
    pinned: &crate::Pinned,
) -> Result<(BTreeMap<String, String>, Vec<String>), String> {
    let (mut pages, mut messages) = (
        BTreeMap::from([("UNLICENSE".into(), crate::UNLICENSE.into())]),
        Vec::new(),
    );
    let mut notices = atlas_external::freebsd_notice::Notices::default();
    for target in paths.targets() {
        let ManualOutput {
            pages: p,
            messages: m,
            notices: n,
        } = manual_output(&paths.on(target), pinned)
            .map_err(|e| format!("{} ({}): {e}", target.os, target.tree))?;
        notices.extend(&n);
        pages.extend(p);
        messages.extend(m);
    }
    pages.insert("LICENSE-FreeBSD".into(), notices.render());
    Ok((pages, messages))
}

/// One platform's `man/<tree>/`: a manual page for every declared function, and the notices of what they carry, by path
/// under `man/`, each page linted by the pinned mandoc (ps4-abi decision-33). The second part is every
/// message the lint gave: a page with one is not clean.
pub fn manuals(
    paths: &Paths,
    pinned: &crate::Pinned,
) -> Result<(BTreeMap<String, String>, Vec<String>), String> {
    let ManualOutput {
        pages, messages, ..
    } = manual_output(paths, pinned)?;
    Ok((pages, messages))
}

struct ManualOutput {
    pages: BTreeMap<String, String>,
    messages: Vec<String>,
    notices: atlas_external::freebsd_notice::Notices,
}

fn manual_output(paths: &Paths, pinned: &crate::Pinned) -> Result<ManualOutput, String> {
    let (roots, newest) = roots(paths)?;
    let all = crate::manuals::libraries(&paths.names, &newest);
    let docs = atlas_external::freebsd_doc::Docs::load(&pinned.trees, &paths.freebsd_man)?;
    let set = crate::manuals::manual_set(
        &paths.names,
        &roots,
        &paths.external,
        &docs,
        pinned.headers(),
        &all,
        &all,
    )
    .map_err(|e| e.0)?;
    let notices = crate::manuals::notices(&docs, &set)?;
    let mut pages: BTreeMap<String, String> = set
        .into_iter()
        .map(|m| (crate::manuals::file(m.target, &m.name), m.text))
        .collect();
    pages.insert("LICENSE-FreeBSD".into(), notices.render());
    let declared =
        crate::manuals::declared(&paths.names, &roots, &paths.external, &all).map_err(|e| e.0)?;
    let known = |name: &str, section: &str| {
        (section == atlas_choices::see_also::SECTION && declared.contains_key(name))
            || docs.has_page(name, section)
    };
    let messages = crate::manuals::lint(pinned.mandoc(), &pages, &known)?;
    Ok(ManualOutput {
        pages,
        messages,
        notices,
    })
}

/// `external/freebsd-man`, by path under it (ps4-abi decision-24, -40, -41): FreeBSD's one-line
/// descriptions from every pinned tree, the sections names/ carries from a page and the pages a person
/// matched, and the constant families names/' sets take.
pub fn freebsd_man(
    paths: &Paths,
    pinned: &crate::Pinned,
) -> Result<BTreeMap<String, String>, String> {
    freebsd_man_of(NamesDir::from(&paths.names), paths, pinned)
}

/// [`freebsd_man`] over `names` (names/, with a session's edits read in place of its files, ATL-36)
/// in place of `paths.names`: what `atlas-cli external-freebsd-man` writes once they are saved. Its
/// three parts (ATL-53), each of which a session keeps by what it reads: the [`Base`] of the pinned
/// trees, [`freebsd_carried`] and the families' constants, [`freebsd_families`].
///
/// [`Base`]: atlas_external::freebsd_carry::Base
pub fn freebsd_man_of(
    names: NamesDir,
    paths: &Paths,
    pinned: &crate::Pinned,
) -> Result<BTreeMap<String, String>, String> {
    let families = freebsd_families(names)?;
    let base = atlas_external::freebsd_carry::Base::of(&pinned.trees)?;
    let carried = freebsd_carried(names, paths, &base.docs)?;
    let constants = atlas_external::constants::transpose(&pinned.trees, &pinned.bin, &families)?;
    Ok(atlas_external::freebsd_carry::joined(
        &base.files,
        &carried,
        &constants,
    ))
}

/// A constant family, `(tree, header, prefix)`, as a set's `from:` names it.
pub type Family = (String, String, String);

/// Every constant family names/' sets take (their `from:` lines): what the transposition of the
/// constants reads of names/, and all it reads.
pub fn freebsd_families(names: NamesDir) -> Result<std::collections::BTreeSet<Family>, String> {
    let mut families = std::collections::BTreeSet::new();
    for library in crate::generate::libraries(names) {
        let doc = crate::progress::names_of(names, &library)?;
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
    Ok(families)
}

/// The files of the sections names/ carries from FreeBSD's pages and of the pages a person matched,
/// transposed from the trees of `docs` ([`atlas_external::freebsd_carry::Base`]'s).
pub fn freebsd_carried(
    names: NamesDir,
    paths: &Paths,
    docs: &atlas_external::freebsd_doc::Docs,
) -> Result<BTreeMap<String, String>, String> {
    let (roots, newest) = roots(paths)?;
    let libraries = crate::manuals::libraries(names, &newest);
    let wanted = crate::manuals::carried_pages(names, &roots, &paths.external, docs, &libraries)
        .map_err(|r| r.0)?;
    atlas_external::freebsd_carry::wanted_files(docs, &wanted)
}

/// What of `names` [`freebsd_carried`] reads, as one hash (ATL-36, ATL-53): in each library that
/// carries or matches a FreeBSD page, every entry of each function one of whose entries does, by
/// its name, its `when`, its `freebsd_page` and its `carry`. Nothing else of names/ is read: a
/// page is matched from the function's name, its measurement and ps4libdoc's names, an entry's
/// version from its `when` and the measurement, and the paragraphs from the pinned tree. The
/// measurement, ps4libdoc and the trees are not names/: what keeps the part keeps them too.
pub fn freebsd_carry_key(names: NamesDir) -> Result<u64, String> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for library in names.libraries() {
        let doc = crate::progress::names_of(names, &library)?;
        if !atlas_choices::carry::has_carry(&doc) {
            continue;
        }
        library.hash(&mut h);
        let functions = doc
            .get("functions")
            .and_then(serde_json::Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let read =
            |e: &serde_json::Value| e.get("freebsd_page").is_some() || e.get("carry").is_some();
        let carrying: std::collections::BTreeSet<String> = functions
            .iter()
            .filter(|e| read(e))
            .map(|e| e["function"].to_string())
            .collect();
        for e in functions
            .iter()
            .filter(|e| carrying.contains(&e["function"].to_string()))
        {
            for field in ["function", "when", "freebsd_page", "carry"] {
                e.get(field).map(ToString::to_string).hash(&mut h);
            }
        }
    }
    Ok(h.finish())
}

/// `include/libc-report.md` (ps4-abi decision-17).
pub fn libc_report(paths: &Paths, pinned: &crate::Pinned) -> Result<String, String> {
    let ps4 = paths.on(crate::platform::ORBIS);
    crate::libc_report::current(&ps4.measured, &paths.external, pinned)
}

/// The public site, by path (ps4-abi decision-34), from `paths` (PS4's trees; `include` holds the
/// headers it offers): one site of every platform they hold (decision-20, [`crate::reader::sites`]). ⚠ Refused, naming each, where a file would carry what the site may not publish: a path
/// of this host (its home, `stores`, the directory it runs in, its scratch directory) or FreeBSD's
/// prose beyond what a manual page carries under its notice.
pub fn site(
    paths: &Paths,
    pinned: &crate::Pinned,
    stores: &[&Path],
) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let sites = crate::reader::sites(paths, pinned)?;
    let forbidden = crate::site::Forbidden::load_all(&sites, stores)?;
    crate::site::build_all(&sites, pinned.mandoc(), Some(&forbidden))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(doc: serde_json::Value) -> String {
        atlas_choices::names::write(doc.as_object().expect("an object"), "")
    }

    /// libA's names: `function`, matched to stat(2) where `carry`, beside `other` and its doc.
    fn library(function: &str, carry: bool, other: &str, doc: &str) -> String {
        let mut entry = serde_json::json!({"function": function});
        if carry {
            entry["freebsd_page"] = "stat(2)".into();
        }
        let other = serde_json::json!({"function": other, "doc": doc});
        text(serde_json::json!({
            "schema": atlas_choices::names::SCHEMA, "library": "libA", "functions": [entry, other],
        }))
    }

    /// The key moves with what the transposition reads of names/ (ATL-53): a page matched, and the
    /// name of a function that matches one; the controls, a rename or a doc of a function that
    /// matches nothing, leave it, in a library that carries and in one that does not.
    #[test]
    fn the_key_moves_only_with_what_the_transposition_reads() {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        std::fs::create_dir_all(&dir).expect("a directory");
        let key = |text: String| {
            let edited: crate::names_dir::Edited = [("libA".to_string(), text)].into();
            freebsd_carry_key(NamesDir::with(&dir, &edited)).unwrap_or_else(|e| panic!("{e}"))
        };
        let plain = key(library("sceA", false, "sceB", "one"));
        assert_eq!(
            key(library("sceRenamed", false, "sceB", "one")),
            plain,
            "control: a rename alone"
        );
        let carrying = key(library("sceA", true, "sceB", "one"));
        assert_ne!(carrying, plain, "a page matched");
        assert_ne!(
            key(library("sceRenamed", true, "sceB", "one")),
            carrying,
            "a rename of the function that matches"
        );
        assert_eq!(
            key(library("sceA", true, "sceOther", "two")),
            carrying,
            "control: a rename and a doc of another function, where it carries"
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}
