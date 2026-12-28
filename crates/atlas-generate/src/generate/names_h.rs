// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `<lib>.names.h`: every measured export with a known name, as its NID (ps4-abi decision-8).

use super::*;
use atlas_external::known::List;

/// Where a library's part of a system image's header or names.h begins (ps4-abi ABI-154).
pub(super) const SECTION: &str = "/* === ";

/// `text` as the file `name`, a system image's header or names.h; where another library began it,
/// `text`'s includes and its section added to that file, before its closing lines (ps4-abi ABI-154).
pub fn put(out: &mut BTreeMap<String, String>, name: String, text: String) -> Result<(), Refused> {
    let Some(existing) = out.get(&name) else {
        out.insert(name, text);
        return Ok(());
    };
    let tail = |t: &str| {
        if name.ends_with(".names.h") {
            t.rfind("\n#endif /* ").map(|i| i + 1)
        } else {
            t.rfind("#ifdef __cplusplus\n}")
        }
    };
    let (Some(start), Some(end), Some(at)) = (text.find(SECTION), tail(&text), tail(existing))
    else {
        return refuse(format!("{name}: no section to add another library's to"));
    };
    let mut merged = existing[..at].to_string();
    merged.push_str(&text[start..end]);
    merged.push_str(&existing[at..]);
    // Each include the new part needs, after the file's own: of its own tree (decision-20).
    let trees: Vec<String> = crate::platform::TARGETS
        .iter()
        .map(|t| format!("#include <{}/", t.tree))
        .collect();
    let ours = |l: &str| trees.iter().find(|t| l.starts_with(t.as_str()));
    for (include, tree) in text.lines().filter_map(|l| Some((l, ours(l)?))) {
        if !merged.lines().any(|l| l == include) {
            if let Some(last) = merged.rfind(tree.as_str()) {
                let eol = merged[last..]
                    .find('\n')
                    .map_or(merged.len(), |i| last + i + 1);
                merged.insert_str(eol, &format!("{include}\n"));
            }
        }
    }
    out.insert(name, merged);
    Ok(())
}

/// `<lib>.names.h`: every measured export with a known name in `known` (ps4libdoc's, else ps5rs's,
/// of `measured`'s exports), as `ORBIS_NID_<name>`, with the first ps4libdoc dump that lists it. ⚠ No prototype: nothing here knows a return type, and a guessed one
/// compiles (ps4-abi decision-8, option 2 of 2026-09-24). A function declared in `<lib>.h` says so. With
/// `part` a system image's (ps4-abi ABI-154), `<image stem>.names.h`: the exports only that image has, or
/// `None` where it has none.
pub(super) fn names_header(
    library: &str,
    measured: &Value,
    known: &BTreeMap<String, atlas_external::known::Known>,
    measured_path: &str,
    part: HeaderOf,
    stamp: &Stamp,
) -> Result<Option<String>, Refused> {
    let target = crate::platform::Target::of(measured);
    let (file, image, header) = match part {
        HeaderOf::Base => (
            library.to_string(),
            base_image(measured),
            part.header(target, library),
        ),
        HeaderOf::System(image) => (
            crate::roots::stem(image).to_string(),
            other_image(measured, image).image,
            part.header(target, library),
        ),
    };
    let guard = format!("{}_{}_NAMES_H", target.prefix, file.to_uppercase());
    let exports: Vec<&String> = measured["functions"]
        .as_object()
        .map(|m| {
            m.keys()
                .filter(|nid| HeaderOf::of(measured, nid) == part)
                .collect()
        })
        .unwrap_or_default();
    if exports.is_empty() && part != HeaderOf::Base {
        return Ok(None);
    }
    let identifier = |n: &str| {
        n.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    let named: Vec<(&str, &str, &atlas_external::known::Known)> = exports
        .iter()
        .filter_map(|nid| {
            known
                .get(nid.as_str())
                .map(|k| (k.name.as_str(), nid.as_str(), k))
        })
        .collect();
    let not_identifiers = named.iter().filter(|r| !identifier(r.0)).count();
    let mut rows: Vec<(&str, &str, &atlas_external::known::Known)> =
        named.into_iter().filter(|r| identifier(r.0)).collect();
    rows.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
    let mut out = opening(&target.header(&format!("{file}.names.h")), stamp, measured);
    out.push(" * Do not edit: regenerate with atlas-cli generate.".into());
    out.push(" *".into());
    if let HeaderOf::System(system) = part {
        out.extend(wrap(
            &format!(
                "⚠ SYSTEM PROCESSES ONLY: every export named here is one of {library}'s that only \
                 {system} exports. It resolves only in a process that loads {system} (a system \
                 process, or an app given root), never in an app's (ABI-154)."
            ),
            104,
            " * ",
        ));
        out.push(" *".into());
    }
    let whose = match part {
        HeaderOf::Base => format!("{library} exports"),
        HeaderOf::System(system) => format!("of {library} only {system} exports"),
    };
    out.extend([
        format!(
            " * The name of every function {whose} whose name is known: {} of the {} measured in",
            rows.len(),
            exports.len()
        ),
        format!(
            " * {measured_path} ({} from {}, firmware {}).",
            said(&image.name),
            said(&image.source_path),
            said(&image.firmware)
        ),
        " *".into(),
    ]);
    // atl-107.78: a file whose every name is ps5rs's credits that list alone.
    let ps5rs = rows
        .iter()
        .map(|(_, _, k)| &k.list)
        .find(|l| matches!(l, List::Ps5rs { .. }));
    let only_ps5rs = ps5rs.filter(|_| rows.iter().all(|(_, _, k)| k.list != List::Ps4libdoc));
    out.extend(match only_ps5rs {
        None => [
            " * Names from ps4libdoc (https://github.com/idc/ps4libdoc), transposed into external/ps4libdoc —",
            " * thank you, idc and its contributors. Every name here hashes to the NID beside it, which is how",
            " * it is checked against the image: the name is the export's own, not somebody's choice.",
        ]
        .map(String::from)
        .to_vec(),
        Some(list) => wrap(
            &format!(
                "Names from {} ({}), taken into external/ps5rs — thank you, claimore22 and its \
                 contributors; ps4libdoc gives none of them. Every name here hashes to the NID \
                 beside it, which is how it is checked against the image: the name is the export's \
                 own, not somebody's choice. No dump dates it.",
                list.said(),
                atlas_external::ps5rs::URL
            ),
            104,
            " * ",
        ),
    });
    out.extend([
        " *".into(),
        " * ⚠ No prototype. Nothing here knows a function's return type, and a guessed one compiles. A".into(),
        format!(" * function with a declaration has it in <{header}>; the rest are names and nothing more."),
        " *".into(),
    ]);
    // ps4libdoc's dumps are PS4's: on another platform they date nothing (decision-20, one NID
    // list), and each row says only which PS4 dumps list the name.
    out.extend(match target.is_reference() {
        _ if only_ps5rs.is_some() => Vec::new(),
        true => [
            " * \"since\" is the first of ps4libdoc's firmware dumps (1.05 to 9.00) that lists the export. The",
            " * dumps have gaps, so it bounds when the export appeared from above; it does not date it. \"not",
            " * in the dumps\" is an export ps4libdoc names but never lists for this module: newer than 9.00,",
            " * or not dumped.",
        ]
        .map(String::from)
        .to_vec(),
        false => wrap(
            &format!(
                "ps4libdoc's dumps are of PS4 firmwares (1.05 to 9.00): they name an export of {} by \
                 its NID, PS4's hash of the same name, and date nothing on {}. \"PS4 dumps\" lists \
                 the PS4 firmwares whose dump lists the name; \"in no PS4 dump\" is a name ps4libdoc \
                 knows that no PS4 dump lists for this module.",
                target.os, target.os
            ),
            104,
            " * ",
        ),
    });
    out.extend([
        format!(
            " * Known names that are not C identifiers, and so cannot be a macro's name: {not_identifiers}."
        ),
    ]);
    // atl-107.78: said only where some names of this file are ps5rs's.
    if let Some(list) = ps5rs.filter(|_| only_ps5rs.is_none()) {
        out.extend(wrap(
            &format!(
                "A name marked \"from ps5rs\" is one ps4libdoc does not give: {} ({}) gives it, \
                 taken into external/ps5rs — thank you, claimore22 and its contributors. It hashes \
                 to the NID beside it as the others do, and no dump dates it.",
                list.said(),
                atlas_external::ps5rs::URL
            ),
            104,
            " * ",
        ));
    }
    // ps4-abi ABI-149: the library's other images, measured beside this one.
    let others: BTreeMap<String, OtherImage> =
        model::read(&measured["other_images"]).unwrap_or_default();
    for (name, other) in others.iter().filter(|_| part == HeaderOf::Base) {
        let only_there = match other.role() {
            atlas_format::images::Role::System => format!(
                " What only it exports is named in <{}>, for system processes only.",
                crate::roots::system_header(target, name).replace(".h", ".names.h")
            ),
            atlas_format::images::Role::Variant => String::new(),
        };
        out.extend(wrap(
            &format!(
                "{name} (sha256 {}, {}) is another image of {library}, measured beside it and \
                 compared fact by fact: {}. A function it measured otherwise, or that only one \
                 image exports, says so beside its name; every other is the same in both.{only_there}",
                short(other.image.sha256.as_deref().unwrap_or("")),
                said(&other.image.source_path),
                other
                    .functions
                    .iter()
                    .flatten()
                    .map(|(k, n)| format!("{n} {}", k.replace('_', " ")))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            104,
            " * ",
        ));
    }
    out.extend([
        " */".into(),
        format!("#ifndef {guard}"),
        format!("#define {guard}"),
        String::new(),
    ]);
    if part != HeaderOf::Base {
        out.push(format!(
            "{SECTION}{library}: {} of its {} exports only this image has are named */",
            rows.len(),
            exports.len()
        ));
    }
    let width = rows.iter().map(|r| r.0.len()).max().unwrap_or(0);
    for (name, nid, k) in rows {
        let since = match (&k.firmware, target.is_reference()) {
            _ if k.list != List::Ps4libdoc => format!("from {}", k.list.name()),
            (Some(ranges), true) => {
                let first = ranges.split([',', '-']).next().unwrap_or(ranges);
                format!("since {first} ({ranges})")
            }
            (None, true) => "not in the dumps".to_string(),
            (Some(ranges), false) => format!("PS4 dumps {ranges}"),
            (None, false) => "in no PS4 dump".to_string(),
        };
        let mut others = String::new();
        for line in crate::roots::image_lines(&measured["functions"][nid]) {
            if !line.starts_with("the same in")
                && (part == HeaderOf::Base || !line.starts_with("only in"))
            {
                others.push_str("; ");
                others.push_str(&line);
            }
        }
        out.push(format!(
            "#define {}_NID_{name:<width$} \"{nid}\"  /* {since}{others} */",
            target.prefix
        ));
    }
    out.push(String::new());
    out.push(format!("#endif /* {guard} */"));
    Ok(Some(crate::ascii::plain(&(out.join("\n") + "\n"))))
}
