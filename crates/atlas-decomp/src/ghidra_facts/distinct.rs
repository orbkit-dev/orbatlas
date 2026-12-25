// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A name of its own for each function with code (atl-107.56). decomp attaches a prototype, a
//! noreturn and a comment by name, and an image can export one NID twice, from two of its libraries
//! at two addresses: the same name on two functions, so neither could be told anything.

use super::*;

/// Where the function names/ and measured/ describe under each NID `image` exports at several
/// addresses is: the address of its measurement, from the first of `libraries` that has one there,
/// else the lowest, as [`Image::export_address`] answers.
pub(super) fn described_at(image: &Image, libraries: &[Library]) -> BTreeMap<String, u64> {
    let mut exported: BTreeMap<&str, Vec<u64>> = BTreeMap::new();
    for (at, nids) in image.exports() {
        for nid in nids {
            exported.entry(nid).or_default().push(*at);
        }
    }
    exported
        .into_iter()
        .filter(|(_, addresses)| addresses.len() > 1)
        .map(|(nid, addresses)| {
            let measured = libraries
                .iter()
                .filter_map(|l| hex(&l.measured["functions"][nid]["address"]))
                .find(|at| addresses.contains(at));
            (nid.to_string(), measured.unwrap_or(addresses[0]))
        })
        .collect()
}

/// The addresses of code in `image`: its exports and every other function start.
pub(super) fn code(image: &Image) -> BTreeSet<u64> {
    let exports = image.exports().keys().copied();
    exports.chain(image.unexported_starts()).collect()
}

/// Each name of `symbols` at several addresses of `code`, with them.
pub(super) fn shared_names(
    symbols: &BTreeMap<u64, String>,
    code: &BTreeSet<u64>,
) -> BTreeMap<String, Vec<u64>> {
    let mut at_code: BTreeMap<&str, Vec<u64>> = BTreeMap::new();
    for (at, name) in symbols {
        if code.contains(at) {
            at_code.entry(name).or_default().push(*at);
        }
    }
    at_code
        .into_iter()
        .filter(|(_, addresses)| addresses.len() > 1)
        .map(|(name, addresses)| (name.to_string(), addresses))
        .collect()
}

/// `image`'s symbols, an export named by the first of its NIDs that is not described at another
/// address (`described`, of [`described_at`]), as [`ghidra_image::symbols`] picks one of them all:
/// the name of another function would hide its own. One with no other NID keeps the name.
fn own_names(
    image: &Image,
    naming: &Naming,
    described: &BTreeMap<String, u64>,
) -> BTreeMap<u64, String> {
    let mut symbols = ghidra_image::symbols(image, naming);
    for (at, nids) in image.exports() {
        let here = |n: &&String| described.get(*n).is_none_or(|home| home == at);
        let own: Vec<&String> = nids.iter().filter(here).collect();
        if own.len() == nids.len() {
            continue;
        }
        let known = own.iter().find_map(|n| naming.name(n));
        if let Some(name) = known.or_else(|| own.first().map(|n| n.to_string())) {
            symbols.insert(*at, name);
        }
    }
    symbols
}

/// `written`'s symbols with a name of its own for each function of `image`. An export takes the name
/// of a NID described there ([`own_names`]). A name still at several functions is left to one of
/// them: the one names/ and measured/ describe, else the first export, else the first. Any other
/// is `<name>_<address>`. Every reader of the image's C takes `written` through this before
/// [`facts_annotated`] reads the names back from it.
pub fn distinct_names(
    image: &Image,
    naming: &Naming,
    libraries: &[Library],
    written: &mut BinaryImage,
) {
    let described = described_at(image, libraries);
    let was = ghidra_image::symbols(image, naming);
    let symbols = own_names(image, naming, &described);
    let mut renamed: BTreeMap<u64, String> = symbols
        .iter()
        .filter(|(at, name)| was.get(at) != Some(name))
        .map(|(at, name)| (*at, name.clone()))
        .collect();
    let shared = shared_names(&symbols, &code(image));
    let describes = |at: &u64| {
        let nids = image.exports().get(at);
        nids.is_some_and(|nids| nids.iter().any(|n| described.get(n) == Some(at)))
    };
    let mut taken: BTreeSet<String> = symbols.into_values().collect();
    for (name, addresses) in shared {
        let keeps = addresses
            .iter()
            .find(|at| describes(at))
            .or_else(|| addresses.iter().find(|a| image.exports().contains_key(a)))
            .unwrap_or(&addresses[0]);
        for at in addresses.iter().filter(|at| *at != keeps) {
            let mut own = format!("{name}_{at:x}");
            while !taken.insert(own.clone()) {
                own.push('_');
            }
            renamed.insert(*at, own);
        }
    }
    if !renamed.is_empty() {
        written.xml = crate::decomp::rename_symbols(&written.xml, &renamed);
    }
}

/// The names decomp knows `image`'s functions by, as `written` gives them.
pub(super) fn written_names(
    image: &Image,
    naming: &Naming,
    written: &BinaryImage,
) -> BTreeMap<u64, String> {
    let symbols = ghidra_image::symbols(image, naming);
    // Only an image with a shared name or a NID exported twice can have been written otherwise: no
    // other's XML is read for it.
    if described_at(image, &[]).is_empty() && shared_names(&symbols, &code(image)).is_empty() {
        symbols
    } else {
        crate::decomp::symbols(&written.xml)
    }
}
