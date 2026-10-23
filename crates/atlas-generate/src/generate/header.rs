// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A library's header, `<orbis/<lib>.h>`: its banner, structures, tags and declarations.

use super::*;

/// What a library's headers are written from: its measurement and names, how the header cites
/// them, every export's known name, a person's or FreeBSD's docs (ps4-abi decision-24), and the pinned
/// headers a field's source is held to.
#[derive(Clone, Copy)]
pub struct Header<'a> {
    pub library: &'a str,
    pub measured: &'a Value,
    pub names_doc: &'a Map<String, Value>,
    /// How the header names its names file, relative to the repository root.
    pub names_path: &'a str,
    /// How the header names its measurement.
    pub measured_path: &'a str,
    pub known: &'a BTreeMap<String, String>,
    pub docs: Option<&'a atlas_external::freebsd_doc::Docs>,
    pub headers: &'a dyn names::HeaderMembers,
    /// What the header says it was generated from ([`Stamp::of`]).
    pub stamp: &'a Stamp,
}

/// The header for `library`. `names_path` and `measured_path` are how the header names its inputs,
/// relative to the repository root.
pub fn header_text(
    library: &str,
    measured: &Value,
    names_doc: &Map<String, Value>,
    names_path: &str,
    measured_path: &str,
    known: &BTreeMap<String, String>,
    headers: &dyn names::HeaderMembers,
) -> Result<String, Refused> {
    header_text_with(&Header {
        library,
        measured,
        names_doc,
        names_path,
        measured_path,
        known,
        docs: None,
        headers,
        stamp: &NO_STAMP,
    })
}

/// As [`header_text`], with a `/** */` block above each declaration something describes, from
/// `docs` — FreeBSD's pinned trees and external/freebsd-man — or a person's doc (ps4-abi decision-24).
pub fn header_text_with(h: &Header) -> Result<String, Refused> {
    header_and_alone(h, &contradictions(h)?).map(|(text, _)| text)
}

/// That a header's names contradict nothing of its measurement ([`contradictions`]): what every
/// header of a library is written after, held once for them all (ATL-56.1).
pub struct Checked(());

/// The check every header of `h`'s library is refused by: its names against its measurement and
/// the pinned headers (`names::check_all`), run once.
pub fn contradictions(h: &Header) -> Result<Checked, Refused> {
    contradictions_over(h, None)
}

/// As [`contradictions`], over `read`, what the check reads of `h`'s measurement whatever the
/// names say, read once (`Versions::of` the measurement alone; ATL-38's, ATL-56.1): the same
/// faults as `names::check_all`, without the measurement read again for every check.
pub fn contradictions_over(
    h: &Header,
    read: Option<&atlas_choices::scopes::Versions>,
) -> Result<Checked, Refused> {
    let faults = match read {
        None => names::check_all(h.names_doc, Some(h.measured), None, &[], h.headers),
        Some(read) => {
            atlas_choices::scopes::report_versions_over(
                h.names_doc,
                Some(h.measured),
                None,
                &[],
                &[],
                read,
                h.headers,
                &names::NotAssessed,
            )
            .faults
        }
    };
    if !faults.is_empty() {
        let detail: Vec<String> = faults
            .iter()
            .map(|f| format!("  {}: {}: {}", f.at, f.code, f.message))
            .collect();
        return refuse(format!(
            "{} contradicts {}:\n{}",
            h.names_path,
            h.measured_path,
            detail.join("\n")
        ));
    }
    Ok(Checked(()))
}

/// As [`header_text_with`], its names held to its measurement already, and how many functions it
/// declares from measurement alone.
pub(super) fn header_and_alone(h: &Header, _: &Checked) -> Result<(String, usize), Refused> {
    let Header {
        library,
        measured,
        names_doc,
        names_path,
        measured_path,
        known,
        docs,
        headers,
        stamp,
    } = *h;

    let target = crate::platform::Target::of(measured);
    let guard = format!("{}_{}_H", target.prefix, library.to_uppercase());
    let image = base_image(measured);
    let mut out: Vec<String> = banner(
        &target.header(&format!("{library}.h")),
        stamp,
        measured,
        &image,
        Some(names_path),
        library,
        &[],
    );
    // The licence goes inside the block, before its close, where a FreeBSD description is used.
    let licence_at = out.len() - 1;
    let mut freebsd_used = false;
    out.push(format!("#ifndef {guard}"));
    out.push(format!("#define {guard}"));
    out.extend(
        [
            String::new(),
            format!("#include <{}>", target.header(TYPES_FILE)),
            String::new(),
        ]
        .into_iter()
        .chain(["#ifdef __cplusplus", "extern \"C\" {", "#endif", ""].map(String::from)),
    );

    let by =
        |key: &'static str| move |a: &&Value, b: &&Value| a[key].as_str().cmp(&b[key].as_str());
    let mut structures: Vec<&Value> = names_doc
        .get("structures")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .collect();
    structures.sort_by(by("structure"));
    // decision-24: each set a typedef of its base, before what may spell it.
    out.extend(types_section(names_doc, names_path, &|t| {
        headers.declares_type(t)
    }));
    out.extend(structures_section(&structures, measured, names_path)?);
    out.extend(tags_section(names_doc, &structures));

    let mut functions: Vec<&Value> = names_doc
        .get("functions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .collect();
    functions.sort_by(by("function"));
    // ps4-abi decision-19: an entry without the sce prefix is declared in <lib>.unprefixed.h, never here.
    let (sony, unprefixed): (Vec<&Value>, Vec<&Value>) = functions
        .iter()
        .partition(|e| e["function"].as_str().is_some_and(names::is_sony_api));
    // ps4-abi ABI-154: a function only a system image exports is declared in that image's header.
    let sony: Vec<&Value> = sony
        .into_iter()
        .filter(|e| HeaderOf::of_entry(measured, e) == HeaderOf::Base)
        .collect();
    if !sony.is_empty() {
        out.push(
            "/* --- functions --------------------------------------------------------------- */"
                .into(),
        );
        out.push(String::new());
        let (body, used) = functions_body(
            &sony,
            names_doc,
            headers,
            measured,
            names_path,
            measured_path,
            known,
            docs,
        )?;
        freebsd_used |= used;
        out.extend(body);
    }
    if !unprefixed.is_empty() {
        out.extend(comment(&format!(
            "{} function(s) of {names_path} without the sce prefix are declared in \
             <{}>, each after a console run, and a port includes it explicitly (decision-19).",
            unprefixed.len(),
            target.header(&format!("{library}.{UNPREFIXED}.h"))
        )));
        out.push(String::new());
    }

    for (image, count) in system_only_counts(measured) {
        out.extend(comment(&format!(
            "{count} function(s) of {library} only {image} exports are not declared here: {}. \
             <{}> declares those with a name, and a program includes it only on purpose \
             (ABI-154).",
            crate::roots::system_only_text(image),
            crate::roots::system_header(target, image)
        )));
        out.push(String::new());
    }

    let (section, used, alone) =
        measured_section(measured, &functions, known, docs, HeaderOf::Base)?;
    freebsd_used |= used;
    out.extend(section);
    if freebsd_used {
        let mut licence = vec![" *".to_string()];
        licence.extend(wrap(atlas_external::freebsd_doc::LICENCE, 104, " * "));
        out.splice(licence_at..licence_at, licence);
    }

    // decision-19: the exported objects whose measured size is their type's, inside `extern "C"`.
    out.extend(objects_section(names_doc, measured, names_path));
    out.extend(["#ifdef __cplusplus", "}", "#endif", ""].map(String::from));
    // decision-19: the constants after the prototypes, outside `extern "C"`, which a FreeBSD header
    // included there would be inside of.
    out.extend(constants_section(
        names_doc,
        names_path,
        &names::FamiliesOf(headers),
    ));
    // decision-25: Sony's error codes its functions return, each by its name in Sony's image.
    out.extend(error_codes_section(&sony, names_path));
    out.push(format!("#endif /* {guard} */"));
    Ok((
        with_char16(&crate::ascii::plain(&(out.join("\n") + "\n"))),
        alone,
    ))
}

/// What C needs before a header spells `char16_t`, Sony's 16-bit wide character (ATL-43): C11's
/// `<uchar.h>`. C++11 has it as a keyword. Written only into a header that spells it, after its
/// `<orbis/types.h>`, so no other header changes.
pub(super) const CHAR16_INCLUDE: &str = "#ifndef __cplusplus\n#include <uchar.h>\n#endif\n";

/// `text`, a header, with [`CHAR16_INCLUDE`] after its tree's `types.h` (`<orbis/types.h>`, or
/// `<prospero/types.h>`) where it spells `char16_t` and has no `<uchar.h>` yet.
pub(super) fn with_char16(text: &str) -> String {
    let Some((at, types)) = crate::platform::TARGETS.iter().find_map(|t| {
        let types = format!("#include <{}>\n", t.header(TYPES_FILE));
        text.find(&types).map(|at| (at, types))
    }) else {
        return text.to_string();
    };
    let spells = text
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .any(|w| w == "char16_t");
    if spells && !text.contains("#include <uchar.h>") {
        let at = at + types.len();
        format!("{}{CHAR16_INCLUDE}{}", &text[..at], &text[at..])
    } else {
        text.to_string()
    }
}

/// A header's structures: their forward declarations, each definition with its evidence link, and
/// every `_Static_assert` after them.
pub(super) fn structures_section(
    structures: &[&Value],
    measured: &Value,
    names_path: &str,
) -> Result<Vec<String>, Refused> {
    let mut out = Vec::new();
    if !structures.is_empty() {
        out.push(
            "/* --- structures -------------------------------------------------------------- */"
                .into(),
        );
        out.push(String::new());
        out.push("/* Forward declarations first, so a field or a parameter may name any of these whatever the order below. */".into());
        for entry in structures {
            out.push(format!("struct {};", text(&entry["structure"])));
        }
        out.push(String::new());
        let mut asserts = Vec::new();
        for entry in structures {
            let (lines, entry_asserts) = structure_text(entry, measured, names_path)?;
            out.extend(lines);
            out.push(String::new());
            asserts.extend(entry_asserts);
        }
        if !asserts.is_empty() {
            out.push("/* The measurements, as assertions. ⚠ These are the whole reason a generated header is worth more".into());
            out.push(" * than a hand-written one: a wrong number stops the build at the line that names it. */".into());
            out.extend(asserts);
            out.push(String::new());
        }
    }
    Ok(out)
}

/// The struct tags a header's declarations name and do not define, declared at file scope.
pub(super) fn tags_section(names_doc: &Map<String, Value>, structures: &[&Value]) -> Vec<String> {
    // `struct stat *` in a parameter needs the tag declared at file scope, or the compiler scopes it
    // to the prototype and a consumer's own `struct stat` is a different type. A tag is declared,
    // never defined: its layout is the platform headers', not this file's.
    let declared: BTreeSet<&str> = structures
        .iter()
        .filter_map(|s| s["structure"].as_str())
        .collect();
    let mut tags = BTreeSet::new();
    let mut out = Vec::new();
    for entry in names_doc
        .get("functions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|e| e["function"].as_str().is_some_and(names::is_sony_api))
    {
        for param in entry["params"].as_array().into_iter().flatten() {
            let spelling = param["type"].as_str().unwrap_or("");
            let words: Vec<&str> = spelling
                .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .filter(|w| !w.is_empty())
                .collect();
            for pair in words.windows(2) {
                if pair[0] == "struct" && !declared.contains(pair[1]) {
                    tags.insert(pair[1].to_string());
                }
            }
        }
    }
    if !tags.is_empty() {
        out.push("/* Tags the declarations below name and this file does not define: their layouts belong to the".into());
        out.push(" * platform's own headers. Declared here so each names the same type a consumer's does. */".into());
        for tag in &tags {
            out.push(format!("struct {tag};"));
        }
        out.push(String::new());
    }
    out
}

/// The declarations of `entries`, each with its evidence link and its `/** */` block, with
/// -Wstrict-prototypes switched off around them where one has unspecified arguments. The flag says
/// whether a block of FreeBSD's is among them.
#[allow(clippy::too_many_arguments)]
pub(super) fn functions_body(
    entries: &[&Value],
    names_doc: &Map<String, Value>,
    headers: &dyn names::HeaderMembers,
    measured: &Value,
    names_path: &str,
    measured_path: &str,
    known: &BTreeMap<String, String>,
    docs: Option<&atlas_external::freebsd_doc::Docs>,
) -> Result<(Vec<String>, bool), Refused> {
    let library = header_library(names_doc, measured);
    let mut body = Vec::new();
    let mut freebsd_used = false;
    let sizes = names::structure_sizes(names_doc, measured);
    for entry in entries {
        let nid = atlas_shared::nid(entry["function"].as_str().unwrap_or(""));
        // What older roots show otherwise (ps4-abi decision-29 §3) is the evidence's, on the site.
        let (block, used) = named_block(
            entry,
            names_doc,
            headers,
            &nid,
            measured,
            &sizes,
            names_path,
            measured_path,
            &library,
            known,
            docs,
        )?;
        freebsd_used |= used;
        body.extend(block);
        body.push(String::new());
    }
    if !body.iter().any(|l| l.starts_with("#ifdef __cplusplus")) {
        return Ok((body, freebsd_used));
    }
    let mut out = comment(
        "⚠ -Wstrict-prototypes is switched off for this section, and the reason is the \
         point of the repository rather than a convenience: a declaration with unspecified \
         arguments is exactly what that warning finds, it is how a function nobody measured \
         is declared here, and the fix the compiler suggests — (void) — is a claim that \
         there are no arguments, which nothing measured either.",
    );
    out.extend(STRICT_PROTOTYPES_OFF.iter().map(|s| s.to_string()));
    out.push(String::new());
    out.extend(body);
    out.extend(STRICT_PROTOTYPES_BACK.iter().map(|s| s.to_string()));
    out.push(String::new());
    Ok((out, freebsd_used))
}
