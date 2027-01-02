// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Sources (ps4-abi decision-18): what backs each name and type, a person's prose for the manual page
//! (ps4-abi decision-33, decision-40) and the provenance every entry carries.

use super::*;

/// The kinds of clean source ps4-abi decision-18 lists, each with the keys it requires. The list is closed:
/// a kind is added by a decision, never by writing it here.
pub const SOURCE_KINDS: &[(&str, &[&str])] = &[
    ("measurement", &["fact"]),
    ("sony-string", &["image", "at", "text"]),
    ("freebsd", &["commit", "at"]),
    ("console-run", &["run"]),
    ("call-site", &["image", "at"]),
    ("argument-flow", &["chain"]),
    ("reading", &["image", "at"]),
    // Owner, 2026-12-02 (atl-107): hosted models may read code; keep their provenance.
    ("model-reading", &["model", "image", "at", "insn"]),
    // Owner, 2026-12-30 (atl-107.94): a model may cite a console's run for the type of a field, and
    // 2027-01-01 (atl-107.119) for the number of a constant.
    (MODEL_RUN, &["model", "run", "tag"]),
    // decision-25: a name in Sony's image, an error code's, read from an enum named ErrorCode of
    // the shell's assemblies in the person's store (atlas_choices::error_codes): the assembly as the
    // store files it below the firmware's directory, its platform and firmware, the value and the
    // enum.
    (
        SONY_NAME,
        &["image", "platform", "firmware", "value", "enum"],
    ),
    // decision-25 amended 2027-01-01: the name of a value of a set, by a constant in a file of the
    // system (names/constant_names.rs).
    (
        SONY_CONSTANT,
        &[
            "image", "platform", "firmware", "type", "field", "value", "integer",
        ],
    ),
];
/// decision-25: the kind of source that names an error code by Sony's image. It backs an error's
/// `name` alone, or a reading names a code absent from Sony's table (decision-25 amended).
pub const SONY_NAME: &str = "sony-name";
/// The kinds of source that a model may take a name by, which then names the model.
const TAKEN_KINDS: &[&str] = &[SONY_NAME, SONY_CONSTANT];
/// The kind of source by which a model gives a field's type from a value a console's run is known
/// to have returned there: the model, the run and the tag of the observation. It backs a field's
/// `type`, only where the value shows the field ([`crate::begins::Begins::shown_by`]), and the
/// number of a set's value, only where the observation shows it ([`crate::run_numbers`]).
pub const MODEL_RUN: &str = "model-run";
/// Whether `source` rests on a console's run, which is of one platform (atl-107.120).
pub fn cites_a_run(source: &Value) -> bool {
    source["kind"] == "console-run" || source["kind"] == MODEL_RUN
}
/// The kinds of source a `doc` may cite (ps4-abi decision-24): a console run is the one expected. Never a
/// measurement, which shows no behaviour a sentence could describe.
pub const DOC_KINDS: &[&str] = &[
    "console-run",
    "reading",
    "model-reading",
    "freebsd",
    "sony-string",
];
/// The parts of an entry that are a person's prose, each backed by a source of [`DOC_KINDS`]: the
/// `doc` (ps4-abi decision-24), the manual page's `returns_doc` and `errors` (ps4-abi decision-33), and a person's
/// match of a FreeBSD page, `freebsd_page` (ps4-abi decision-40).
pub const PROSE_PARTS: &[&str] = &["doc", "returns_doc", "errors", "freebsd_page", "reason"];
pub(super) const SOURCE_KEYS: &[&str] = &[
    "for", "key", "kind", "fact", "corpus", "image", "at", "text", "commit", "run", "chain",
    "note", "platform", "firmware", "value", "enum", "flow", "model", "insn", "tag", "type",
    "field", "integer",
];
/// ATL-84: the kinds of source that may name a caller corpus, `corpus`, beside their image: a line
/// read, or a call site, in a title's or Sony's application. Its id is the store's
/// (`<store>/<platform>/callers/<id>`), its image a path below the corpus's root.
pub const CORPUS_KINDS: &[&str] = &["reading", "call-site"];

/// Each source on `entry` in full for local evidence: what it backs, its kind, and where
/// to look (ps4-abi decision-18). A person's `freebsd_page` is among them: it chooses the header's `.Nd`
/// block (ps4-abi decision-40's amendment).
pub fn describe_sources(entry: &Value) -> Vec<String> {
    entry["sources"]
        .as_array()
        .into_iter()
        .flatten()
        .map(describe_source)
        .collect()
}

/// Each source as published text, without a model's instruction quotation.
pub fn describe_published_sources(entry: &Value) -> Vec<String> {
    entry["sources"]
        .as_array()
        .into_iter()
        .flatten()
        .map(describe_published_source)
        .collect()
}

/// One source in full for local evidence, including a model's instruction quotation.
pub fn describe_source(s: &Value) -> String {
    source_description(s, false)
}

/// One source for headers, manuals and the site (decision-34): model, image and address remain,
/// while the instruction quotation stays in the data and local evidence only. It is written in a
/// header's comment, which none of its text ends.
pub fn describe_published_source(s: &Value) -> String {
    source_description(s, true).replace("*/", "* /")
}

fn source_description(s: &Value, published: bool) -> String {
    let parts: Vec<&str> = s["for"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let kind = s["kind"].as_str().unwrap_or("?");
    let keys = SOURCE_KINDS
        .iter()
        .find(|(k, _)| *k == kind)
        .map_or(&[][..], |(_, keys)| *keys);
    let detail: Vec<String> = keys
        .iter()
        .filter(|&&key| !(published && kind == "model-reading" && key == "insn"))
        .filter_map(|k| s[*k].as_str())
        .map(str::to_string)
        .collect();
    // A binding says which layout it binds (ps4-abi decision-22).
    let of = s["key"]
        .as_str()
        .map_or_else(String::new, |k| format!(" of {k}"));
    // ATL-84: a line read in a caller corpus says which corpus its image is of.
    let corpus = s["corpus"]
        .as_str()
        .map_or_else(String::new, |c| format!(" in corpus {c}"));
    // decision-25 amended 2026-12-31: which model took a name of Sony's image.
    let taken = s["model"]
        .as_str()
        .filter(|_| TAKEN_KINDS.contains(&kind))
        .map_or_else(String::new, |m| format!(" taken by {m}"));
    let ours = kind == SONY_CONSTANT && s["field"].as_str().is_some_and(spelled_by_us);
    let ours = if ours { ", spelling ours" } else { "" };
    // atl-107.119: a run prints a number, and what it is the number of is the person's word.
    let meant = match kind == MODEL_RUN && parts.contains(&"value") {
        true => ", the number from the run and its meaning from a person at the console",
        false => "",
    };
    format!(
        "{}{of}: {kind} {}{corpus}{ours}{taken}{meant}",
        parts.join(" and "),
        detail.join(" ")
    )
}

/// The prefix a typed image takes in a caller corpus: `corpus:<id>/<image>`, as the code view
/// names a corpus image (ATL-84).
const CORPUS_PREFIX: &str = "corpus:";

/// `corpus:<id>/<image>` read as the corpus and the image, where `typed` is one.
pub fn corpus_image(typed: &str) -> Option<(&str, &str)> {
    let (corpus, image) = typed.strip_prefix(CORPUS_PREFIX)?.split_once('/')?;
    (!corpus.is_empty() && !image.is_empty()).then_some((corpus, image))
}

/// A source as a person types it, backing `parts`: the kind, then its keys in [`SOURCE_KINDS`]'
/// order, the last taking the rest of the line (`sony-string libc.sprx 0x1f20 open failed: %s`).
pub fn parse_source(parts: &[&str], text: &str) -> Result<Value, String> {
    let text = text.trim();
    let (kind, mut rest) = text.split_once(' ').unwrap_or((text, ""));
    let kinds: Vec<&str> = SOURCE_KINDS.iter().map(|(k, _)| *k).collect();
    let Some((kind, keys)) = SOURCE_KINDS.iter().find(|(k, _)| *k == kind) else {
        return Err(format!(
            "{kind:?} is not a kind of clean source; one of {}",
            kinds.join(", ")
        ));
    };
    let mut out = Map::new();
    out.insert("for".into(), Value::from(parts.to_vec()));
    out.insert("kind".into(), Value::from(*kind));
    for (i, key) in keys.iter().enumerate() {
        rest = rest.trim_start();
        let value = if i + 1 == keys.len() {
            std::mem::take(&mut rest)
        } else {
            let (word, tail) = rest.split_once(' ').unwrap_or((rest, ""));
            rest = tail;
            word
        };
        if value.trim().is_empty() {
            return Err(format!("a {kind} source is: {kind} {}", keys.join(" ")));
        }
        // ATL-84: an image of a caller corpus is typed `corpus:<id>/<image>`.
        if let Some((corpus, image)) = (*key == "image" && CORPUS_KINDS.contains(kind))
            .then(|| corpus_image(value.trim()))
            .flatten()
        {
            out.insert("corpus".into(), Value::from(corpus));
            out.insert("image".into(), Value::from(image));
            continue;
        }
        out.insert((*key).into(), Value::from(value.trim()));
    }
    Ok(Value::Object(out))
}

/// Whether `entry` is a field named by its offset alone: `field<offset>`, or `unmeasured<offset>`
/// over filler.
pub(super) fn is_mechanical(entry: &Map<String, Value>) -> bool {
    let (Some(offset), Some(name)) = (
        entry.get("offset").and_then(Value::as_u64),
        entry.get("name").and_then(Value::as_str),
    ) else {
        return false;
    };
    is_mechanical_name(name, offset)
}

/// Whether `name` is the one a field at `offset` gets from its offset alone, `field8`,
/// `unmeasured8`, or padding's `pad_8` (the offset in hex, decision-18): the measurement's, not a
/// person's choice.
pub fn is_mechanical_name(name: &str, offset: u64) -> bool {
    name == format!("field{offset}")
        || name == format!("unmeasured{offset}")
        || name == format!("pad_{offset:x}")
}

/// ps4-abi decision-21's refusal: a named field where no access began.
pub const FIELD_NOT_AT_AN_ACCESS_START: &str = "field-not-at-an-access-start";

/// Why a field at `offset` is refused where no access began there (ps4-abi decision-21).
pub fn not_at_an_access_start(offset: u64) -> String {
    format!(
        "no access began at byte {offset}. A named field begins where an access began, and a store \
         of zero wider than 8 bytes, or of one repeated byte wider than each field it overlaps, is \
         a clear, not a boundary (decision-21)"
    )
}

/// The spans `[start, end)` of `fields`, a names/ entry's; one whose type `sizes` does not know is
/// left out, and refused where the entry is checked.
pub fn field_spans(fields: &[Value], sizes: &impl TypeSizes) -> Vec<(u64, u64)> {
    fields
        .iter()
        .filter_map(|f| {
            let offset = f["offset"].as_u64()?;
            let size = type_size(f["type"].as_str()?, sizes)?;
            Some((offset, offset.checked_add(size)?))
        })
        .collect()
}

/// Whether `access` is a clear among `fields`, the spans of the structure's fields
/// ([`field_spans`], filler among them): the evidence of an extent, which begins no field and
/// crosses none (ps4-abi decision-21). A store of zero wider than 8 bytes is one, whatever it lies
/// over; so is a store of one repeated byte that is wider than each field it overlaps
/// (atl-107.84; owner, 2026-12-29), for names/ and annotations/ alike. It clears whole fields: one
/// that begins or ends inside a field is none.
pub fn is_clear(access: &Access, fields: &[(u64, u64)]) -> bool {
    if access.is_wide_clear() {
        return true;
    }
    let repeated =
        access.zero == Some(Some(true)) || access.rest.get("fill").is_some_and(Value::is_u64);
    let Ok(start) = u64::try_from(access.offset) else {
        return false;
    };
    let (width, end) = (access.width, start.saturating_add(access.width));
    let mut over = fields
        .iter()
        .filter(|(s, e)| *s < end && start < *e)
        .peekable();
    access.access == "write"
        && repeated
        && over.peek().is_some()
        && over.all(|(s, e)| width > e - s && start <= *s && *e <= end)
}

/// The offset and width of `access` where it crosses a boundary of the field `[start, end)`: it
/// overlaps the field and does not lie inside it. A clear among `fields` crosses none
/// ([`is_clear`]).
pub fn crosses_field(
    (start, end): (u64, u64),
    access: &Access,
    fields: &[(u64, u64)],
) -> Option<(u64, u64)> {
    let (o, w) = (u64::try_from(access.offset).ok()?, access.width);
    let overlaps = o < end && start < o.saturating_add(w);
    let inside = start <= o && o.saturating_add(w) <= end;
    (overlaps && !inside && !is_clear(access, fields)).then_some((o, w))
}

/// Whether a field may begin where `access` does (ps4-abi decision-21): not at a clear among
/// `fields` ([`is_clear`]), nor at a piece of a copy read in the code ([`crate::reach::is_piece`]).
pub fn begins_field(access: &Access, fields: &[(u64, u64)]) -> bool {
    !is_clear(access, fields) && !access.rest.contains_key(crate::reach::PIECE)
}

/// Every offset of `accesses`, a measured layout's, where an access began, with the first access
/// that began there: the offsets a field may begin at ([`begins_field`]).
pub fn access_starts<'a>(accesses: &'a [Access], fields: &[(u64, u64)]) -> Vec<(u64, &'a Access)> {
    let mut out: Vec<(u64, &Access)> = Vec::new();
    for access in accesses {
        if let Some(offset) = u64::try_from(access.offset)
            .ok()
            .filter(|_| begins_field(access, fields))
        {
            if !out.iter().any(|(o, _)| *o == offset) {
                out.push((offset, access));
            }
        }
    }
    out
}

/// The parts of `entry` a source must back, by what the entry is: every name and type in it.
/// Parts of this entry that require evidence, shared with reading completeness.
pub fn parts_to_source(what: &str, entry: &Map<String, Value>) -> Vec<&'static str> {
    let has = |k: &str| entry.contains_key(k);
    match what {
        // A measured function's name is backed by its hash (ps4-abi decision-8); an unmeasured one's is not.
        "function" => [
            ("returns", has("returns")),
            (
                "function",
                entry.get("unmeasured") == Some(&Value::Bool(true)),
            ),
            ("doc", has("doc")),
            ("returns_doc", has("returns_doc")),
            // decision-25: an error whose own sources back its code is tied to the function by them;
            // the list needs the entry's source only for an error that has none of its own.
            ("errors", has("errors") && !errors_backed_each(entry)),
            ("freebsd_page", has("freebsd_page")),
        ]
        .into_iter()
        .filter_map(|(p, needed)| needed.then_some(p))
        .collect(),
        "reading-open" => vec!["reason"],
        "structure" => vec!["structure"],
        "arity" => vec!["arity"],
        // decision-25: an error's name, by Sony's image.
        "error" => [("name", has("name"))]
            .into_iter()
            .filter_map(|(p, needed)| needed.then_some(p))
            .collect(),
        "param" | "label" => [
            ("name", has("name")),
            ("type", has("type")),
            ("doc", has("doc")),
        ]
        .into_iter()
        .filter_map(|(p, needed)| needed.then_some(p))
        .collect(),
        _ => [("name", has("name")), ("type", has("type"))]
            .into_iter()
            .filter_map(|(p, needed)| needed.then_some(p))
            .collect(),
    }
}

/// The parts of `entry` (`name`, `type`, `returns`, ...) a source on it backs, as [`check`] counts
/// them: a part missing here is one [`check`] reports as `missing-source` where the part is required.
pub fn backed_parts(what: &str, entry: &Value) -> BTreeSet<String> {
    match entry.as_object() {
        Some(entry) => check_entry_sources(&mut Faults::default(), "", what, entry),
        None => BTreeSet::new(),
    }
}

/// Whether a reading of the assembly ([`READING_KINDS`]) on `entry` backs `part`: a source of that
/// kind whose own fields are whole.
pub fn read_in_the_code(entry: &Value, part: &str) -> bool {
    entry["sources"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .filter(|s| {
            s.get("for")
                .and_then(Value::as_array)
                .is_some_and(|parts| parts.iter().any(|p| p == part))
        })
        .any(|s| {
            let mut faults = Faults::default();
            check_source_fields(&mut faults, "", s).is_some_and(|k| READING_KINDS.contains(&k))
                && faults.0.is_empty()
        })
}

/// The fields common to every source, independent of the entry or part it backs.
pub(crate) fn check_source_fields(
    f: &mut Faults,
    at: &str,
    source: &Map<String, Value>,
) -> Option<&'static str> {
    f.unknown_keys(at, source, SOURCE_KEYS, "a source");
    let kind = source.get("kind").and_then(Value::as_str).unwrap_or("");
    let Some((source_kind, required)) = SOURCE_KINDS.iter().find(|(k, _)| *k == kind) else {
        let kinds: Vec<&str> = SOURCE_KINDS.iter().map(|(k, _)| *k).collect();
        f.add(
            at,
            "bad-source",
            format!(
                "{kind:?} is not a kind of clean source; decision-18 lists {}",
                kinds.join(", ")
            ),
        );
        return None;
    };
    for key in *required {
        if source
            .get(*key)
            .and_then(Value::as_str)
            .is_none_or(|v| v.trim().is_empty())
        {
            f.add(at, "bad-source", format!("a {kind} source names its {key}"));
        }
    }
    if let Some(address) = source.get("at").and_then(Value::as_str) {
        let hex = address.strip_prefix("0x").unwrap_or("");
        if kind != "freebsd" && (hex.is_empty() || !hex.chars().all(|c| c.is_ascii_hexdigit())) {
            f.add(
                at,
                "bad-source",
                format!("{address:?} is not an address: 0x followed by hex digits"),
            );
        }
    }
    // decision-25 amended 2026-12-31: a name of Sony's image that a model took says which.
    if let Some(model) = source.get("model") {
        if TAKEN_KINDS.contains(&kind) && model.as_str().is_none_or(|m| m.trim().is_empty()) {
            f.add(
                at,
                "bad-source",
                format!("{model} is no model's id: a {kind} source names the model that took the name, or has no model where a person did"),
            );
        } else if !required.contains(&"model") && !TAKEN_KINDS.contains(&kind) {
            f.add(
                at,
                "bad-source",
                format!("a {kind} source names no model: a model's own is a model-reading"),
            );
        }
    }
    // ATL-84: a reading or a call site in a caller corpus names the corpus, by the store's id.
    // Whether the store holds it, its image and the address is `check`'s, which reads the
    // store (atlas-app's `corpus_source`).
    if let Some(corpus) = source.get("corpus") {
        if !CORPUS_KINDS.contains(&kind) {
            f.add(
                at,
                "bad-source",
                format!(
                    "a {kind} source names no corpus: only {} is read in a caller corpus",
                    CORPUS_KINDS.join(" or ")
                ),
            );
        } else if !corpus.as_str().is_some_and(is_corpus_id) {
            f.add(
                at,
                "bad-source",
                format!("{corpus} is no corpus: the store's id of one, cusa-05952 or npxs"),
            );
        } else if source
            .get("image")
            .and_then(Value::as_str)
            .is_some_and(|i| !is_image_below_corpus(i))
        {
            f.add(
                at,
                "bad-source",
                "a corpus's image is its path below the corpus's root: eboot.bin, \
                 sce_module/libc.prx",
            );
        }
    }
    if let Some(commit) = source.get("commit").and_then(Value::as_str) {
        if commit.len() < 12 || !commit.chars().all(|c| c.is_ascii_hexdigit()) {
            f.add(
                at,
                "bad-source",
                format!("{commit:?} is not a commit: at least 12 hex digits"),
            );
        }
    }
    Some(*source_kind)
}

/// Every source on one entry checked against [`SOURCE_KINDS`], and every name and type in the entry
/// backed by one (ps4-abi decision-18). Returns the parts its sources back.
pub(super) fn check_entry_sources(
    f: &mut Faults,
    at: &str,
    what: &str,
    entry: &Map<String, Value>,
) -> BTreeSet<String> {
    let mut backed: BTreeSet<String> = BTreeSet::new();
    let sources = match entry.get("sources") {
        None => &[][..],
        Some(Value::Array(list)) => list.as_slice(),
        Some(_) => {
            f.add(
                format!("{at}.sources"),
                "bad-source",
                "sources is a list of {\"for\": [...], \"kind\": ...}",
            );
            &[][..]
        }
    };
    for (i, source) in sources.iter().enumerate() {
        let here = format!("{at}.sources[{i}]");
        let Some(source) = source.as_object() else {
            f.add(&here, "bad-source", "a source is a JSON object");
            continue;
        };
        let Some(kind) = check_source_fields(f, &here, source) else {
            continue;
        };
        let parts: Vec<&str> = match source.get("for") {
            Some(Value::Array(list)) => list.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        };
        if parts.is_empty() {
            f.add(
                &here,
                "bad-source",
                "a source says what it backs: \"for\": [\"name\"], [\"type\"], ...",
            );
        }
        // ps4-abi decision-22: a source that binds a layout names the key it binds, and only such a source
        // names a key.
        let binds = parts.contains(&"binding");
        let key = source.get("key").and_then(Value::as_str);
        if binds
            && (what != "structure"
                || key.is_none_or(|k| !keys_of(entry.get("measured")).contains(&k)))
        {
            f.add(
                &here,
                "bad-source",
                "a binding source is on a structure and names, as `key`, a key its `measured` binds",
            );
        } else if !binds && source.contains_key("key") {
            f.add(
                &here,
                "bad-source",
                "only a source that backs a `binding` names a `key`",
            );
        }
        // decision-25: a name in Sony's image says its platform and its value as a number.
        if kind == SONY_NAME {
            let platform = source.get("platform").and_then(Value::as_str);
            if platform.is_some_and(|p| !atlas_shared::platforms::PLATFORMS.contains(&p)) {
                f.add(
                    &here,
                    "bad-source",
                    format!(
                        "a sony-name source's platform is one of {}",
                        atlas_shared::platforms::PLATFORMS.join(", ")
                    ),
                );
            }
            if source
                .get("value")
                .and_then(Value::as_str)
                .is_some_and(|v| error_value(v).is_none())
            {
                f.add(
                    &here,
                    "bad-source",
                    "a sony-name source's value is the code, 0x followed by 8 hex digits at most",
                );
            }
        }
        for part in parts {
            // decision-25 amended: an error code's name cites Sony's image or a reading, and a Sony
            // source backs nothing else; an error's own source of its code is a reading, a run, a
            // FreeBSD line or a Sony string, as the list's is.
            let why = match (what, part) {
                _ if kind == SONY_NAME && (what, part) != ("error", "name") => Some(
                    "a sony-name source backs an error code's name alone (decision-25)".to_string(),
                ),
                // A set's values are checked apart (constant_sets), so none of these is one.
                _ if kind == SONY_CONSTANT => Some(format!(
                    "a {SONY_CONSTANT} source backs the name of a value of a constant set alone"
                )),
                ("error", "name") if kind != SONY_NAME && !READING_KINDS.contains(&kind) => Some(format!(
                    "a {kind} source backs no error code's name: it is backed by a name in Sony's \
                     image, {SONY_NAME}, or a reading where its table has no code (decision-25 amended)"
                )),
                ("error", "code") if !DOC_KINDS.contains(&kind) => Some(format!(
                    "a {kind} source backs no error's code: it cites one of {} (decision-25)",
                    DOC_KINDS.join(", ")
                )),
                ("error", "name" | "code") => None,
                ("error", _) => Some(format!(
                    "an error's own source backs its name or its code, not {part}"
                )),
                _ => None,
            };
            if let Some(why) = why {
                f.add(&here, "bad-source", why);
                continue;
            }
            if kind == MODEL_RUN && (what, part) != ("field", "type") {
                f.add(
                    &here,
                    "bad-source",
                    format!(
                        "a {MODEL_RUN} source backs the type of a structure's field alone, not \
                         the {part} of a {what}: a value a run returned shows where a field \
                         begins and how wide it may be, and gives no name and no words"
                    ),
                );
                continue;
            }
            // atl-107.95: a structure's size by a length the library hands on is somebody's reading
            // of the instruction that sets it.
            if part == crate::reach::SIZE && (what != "structure" || !READING_KINDS.contains(&kind))
            {
                f.add(
                    &here,
                    "bad-source",
                    format!(
                        "a {kind} source backs no size of a {what}: the size of a structure is \
                         measured, or it is a length the library hands on with the pointer, and \
                         then its source is one of {}, at the instruction that sets the length",
                        READING_KINDS.join(", ")
                    ),
                );
                continue;
            }
            // ps4-abi decision-24: a doc says what a function does, which no measurement shows; it cites a
            // run, a reading, a FreeBSD page or a Sony string.
            // ps4-abi decision-33: so does what a manual page says of the return value and the errors.
            if PROSE_PARTS.contains(&part) && !DOC_KINDS.contains(&kind) {
                f.add(
                    &here,
                    "bad-source",
                    format!(
                        "a {kind} source backs no {part}: a {part} cites one of {} (decision-24, \
                         decision-33)",
                        DOC_KINDS.join(", ")
                    ),
                );
                continue;
            }
            // ps4-abi decision-39: a chosen arity cites a FreeBSD line, a run or a reading, and only the
            // arity's own sources back it.
            if part == "arity" && (what != "arity" || !ARITY_KINDS.contains(&kind)) {
                f.add(
                    &here,
                    "bad-source",
                    if what == "arity" {
                        format!(
                            "a {kind} source backs no arity: a chosen arity cites one of {} \
                             (decision-39)",
                            ARITY_KINDS.join(", ")
                        )
                    } else {
                        "an arity is backed by the sources inside `arity`, never by the entry's \
                         (decision-39)"
                            .to_string()
                    },
                );
                continue;
            }
            // ⚠ A measurement gives a width, a class, an extent; never a name, except a field's
            // mechanical one, which is its measured offset and claims nothing else. Nor a binding:
            // two layouts that do not contradict each other may still be two structures.
            if kind == "measurement" && part == "binding" {
                f.add(
                    &here,
                    "bad-source",
                    "a measurement binds no layout: a layout that agrees with the fields is a \
                     filter, not evidence that it is this structure (decision-22)",
                );
                continue;
            }
            if kind == "measurement"
                && matches!(part, "name" | "function" | "structure")
                && !(part == "name" && is_mechanical(entry))
            {
                f.add(
                    &here,
                    "bad-source",
                    format!(
                        "a measurement backs no {part}: nothing measured gives a name. A name \
                         cites an address, a run or a commit, or writes out a chain: one of {}",
                        SOURCE_KINDS
                            .iter()
                            .map(|(k, _)| *k)
                            .filter(|k| *k != "measurement")
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                );
                continue;
            }
            backed.insert(part.to_string());
        }
    }
    for part in parts_to_source(what, entry) {
        if !backed.contains(part) {
            f.add(
                format!("{at}.sources"),
                "missing-source",
                format!(
                    "no source backs the {part}: every name and type carries a clean source \
                     (decision-18)"
                ),
            );
        }
    }
    backed
}

/// A `doc` is text, and nothing more can be checked of it (ps4-abi decision-24): one line of it, which ends no
/// C comment. Its source is [`check_entry_sources`]'.
pub(crate) fn check_doc(f: &mut Faults, at: &str, entry: &Map<String, Value>) {
    let Some(doc) = entry.get("doc") else {
        return;
    };
    let why = match doc.as_str() {
        None => "a doc is a string",
        Some(s) if s.trim().is_empty() => "a doc says something: an empty one is no doc",
        Some(s) if s.chars().any(char::is_control) => "a doc is one line of text",
        Some(s) if s.contains("*/") => {
            "a doc cannot hold `*/`, which would end the header's comment"
        }
        Some(_) => return,
    };
    f.add(format!("{at}.doc"), "bad-doc", why);
}

/// Why `text` is no line of prose, or `None`: a string, not empty, one line.
pub(super) fn prose_fault(text: &Value) -> Option<&'static str> {
    match text.as_str() {
        None => Some("a string"),
        Some(s) if s.trim().is_empty() => Some("not empty"),
        Some(s) if s.chars().any(char::is_control) => Some("one line of text"),
        Some(_) => None,
    }
}

/// Whether `code` can name an error: an identifier (`EINVAL`, `SCE_KERNEL_ERROR_EINVAL`) or a hex
/// value (`0x80020016`).
pub fn is_error_code(code: &str) -> bool {
    let identifier = code.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && code.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let hex = code
        .strip_prefix("0x")
        .is_some_and(|h| !h.is_empty() && h.chars().all(|c| c.is_ascii_hexdigit()));
    identifier || hex
}

/// ps4-abi decision-33: a function's manual fields as far as the file alone can check them. `returns_doc` is a
/// line of prose; `errors` a list of `{code, text}`, each code once; `see_also` a list of
/// `name(section)`, each once. Whether a `see_also` names a declared function or a FreeBSD page in a
/// pinned tree is `ps4-abi check`'s, which reads those ([`crate::see_also::see_also_faults`]).
pub(super) fn check_manual(f: &mut Faults, at: &str, entry: &Map<String, Value>) {
    check_carry(f, at, entry);
    if let Some(why) = entry.get("returns_doc").and_then(prose_fault) {
        f.add(
            format!("{at}.returns_doc"),
            "bad-doc",
            format!("a returns_doc is {why}"),
        );
    }
    if let Some(errors) = entry.get("errors") {
        let Some(list) = errors.as_array().filter(|l| !l.is_empty()) else {
            f.add(
                format!("{at}.errors"),
                "bad-doc",
                "errors is a list of {\"code\": ..., \"text\": ...}, not empty",
            );
            return;
        };
        let mut seen = BTreeSet::new();
        for (i, e) in list.iter().enumerate() {
            let here = format!("{at}.errors[{i}]");
            let Some(e) = e.as_object() else {
                f.add(&here, "bad-doc", "an error is a JSON object");
                continue;
            };
            f.unknown_keys(&here, e, ERROR_KEYS, "an error");
            match e.get("code").and_then(Value::as_str) {
                Some(code) if is_error_code(code) => {
                    if !seen.insert(code.to_string()) {
                        f.add(&here, "bad-doc", format!("{code} is listed twice"));
                    }
                }
                _ => f.add(
                    &here,
                    "bad-doc",
                    "an error's code is an identifier (EINVAL) or a hex value (0x80020016)",
                ),
            }
            // decision-25: a code named by Sony's image may stand without a text of its own.
            let named = e.contains_key("name");
            if !named || e.contains_key("text") {
                if let Some(why) = prose_fault(e.get("text").unwrap_or(&Value::Null)) {
                    f.add(&here, "bad-doc", format!("an error's text is {why}"));
                }
            }
            check_error_name(f, &here, e);
        }
    }
    if let Some(see) = entry.get("see_also") {
        let Some(list) = see.as_array().filter(|l| !l.is_empty()) else {
            f.add(
                format!("{at}.see_also"),
                "bad-see-also",
                "see_also is a list of \"name(section)\", not empty",
            );
            return;
        };
        let mut seen = BTreeSet::new();
        for (i, s) in list.iter().enumerate() {
            let here = format!("{at}.see_also[{i}]");
            match s.as_str().and_then(atlas_external::page_ref) {
                Some(_) => {
                    if !seen.insert(s.as_str().unwrap_or_default()) {
                        f.add(&here, "bad-see-also", format!("{s} is listed twice"));
                    }
                }
                None => f.add(
                    &here,
                    "bad-see-also",
                    format!("{s} is not \"name(section)\": sceKernelNanosleep(3), nanosleep(2)"),
                ),
            }
        }
    }
}

/// ps4-abi decision-40: `freebsd_page` and `carry` as far as the file alone can check them. `freebsd_page` is
/// `name(section)` or `none`; `carry` a list of the sections [`atlas_external::freebsd_carry::SECTIONS`], each
/// once. Whether the page exists, what is matched and what the measurement contradicts is
/// [`atlas_external::freebsd_carry::faults`]'.
pub(super) fn check_carry(f: &mut Faults, at: &str, entry: &Map<String, Value>) {
    if let Some(page) = entry.get("freebsd_page") {
        let ok = page.as_str().is_some_and(|p| {
            p == atlas_external::freebsd_carry::NONE || atlas_external::page_ref(p).is_some()
        });
        if !ok {
            f.add(
                format!("{at}.freebsd_page"),
                "bad-freebsd-page",
                format!("{page} is neither \"name(section)\", unlink(2), nor \"none\""),
            );
        }
    }
    let Some(carry) = entry.get("carry") else {
        return;
    };
    let sections = atlas_external::freebsd_carry::SECTIONS.join(", ");
    let Some(list) = carry.as_array().filter(|l| !l.is_empty()) else {
        f.add(
            format!("{at}.carry"),
            "bad-carry",
            format!(
                "carry is a list of {{\"section\": ..., \"paragraphs\": [...]}}, a section one of \
                 {sections}, not empty"
            ),
        );
        return;
    };
    let mut seen = BTreeSet::new();
    for (i, c) in list.iter().enumerate() {
        let here = format!("{at}.carry[{i}]");
        let Some(c) = c.as_object() else {
            f.add(&here, "bad-carry", "a carried section is a JSON object");
            continue;
        };
        f.unknown_keys(&here, c, CARRY_KEYS, "a carried section");
        match c
            .get("section")
            .and_then(Value::as_str)
            .filter(|s| atlas_external::freebsd_carry::SECTIONS.contains(s))
        {
            Some(s) if !seen.insert(s) => f.add(&here, "bad-carry", format!("{s} is listed twice")),
            Some(_) => {}
            None => f.add(
                &here,
                "bad-carry",
                format!("a carried section is one of {sections}"),
            ),
        }
        let list = |k: &str| -> (Vec<&str>, usize) {
            let all = c.get(k).and_then(Value::as_array);
            (
                all.into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .collect(),
                all.map_or(0, Vec::len),
            )
        };
        // orbatlas decision-17: an errno-wrapper's ERRORS, entry by entry, in place of paragraphs.
        if c.contains_key("errors") {
            let (keys, count) = list("errors");
            let shaped = keys
                .iter()
                .all(|k| atlas_external::freebsd_carry::is_error_key(k));
            let once = keys.iter().collect::<BTreeSet<_>>().len() == keys.len();
            let errors = c.get("section").and_then(Value::as_str) == Some("ERRORS");
            if keys.is_empty() || keys.len() != count || !shaped || !once || !errors {
                f.add(
                    &here,
                    "bad-carry",
                    "errors is ERRORS' list of the chosen entries, each an error as the page names \
                     it (EINVAL, the second EINVAL EINVAL#2), each once, not empty",
                );
            }
            if c.contains_key("paragraphs") {
                f.add(
                    &here,
                    "bad-carry",
                    "a carried section chooses paragraphs or errors, not both",
                );
            }
            continue;
        }
        let (ids, count) = list("paragraphs");
        let shaped = ids
            .iter()
            .all(|p| atlas_external::freebsd_carry::is_paragraph_id(p));
        let once = ids.iter().collect::<BTreeSet<_>>().len() == ids.len();
        if ids.is_empty() || ids.len() != count || !shaped || !once {
            f.add(
                &here,
                "bad-carry",
                "paragraphs is a list of the chosen paragraphs' ids, 8 hex digits each, each once, \
                 not empty",
            );
        }
    }
}

/// ps4-abi decision-18 over the whole file: every function, parameter, structure and field.
pub(super) fn check_provenance(f: &mut Faults, names: &Map<String, Value>) {
    for entry in items(names, "functions")
        .iter()
        .filter_map(Value::as_object)
    {
        let name = entry.get("function").and_then(Value::as_str).unwrap_or("?");
        let at = format!("functions.{name}");
        check_entry_sources(f, &at, "function", entry);
        if let Some(arity) = entry.get("arity").and_then(Value::as_object) {
            check_entry_sources(f, &format!("{at}.arity"), "arity", arity);
        }
        check_doc(f, &at, entry);
        check_manual(f, &at, entry);
        for (i, p) in items(entry, "params").iter().enumerate() {
            if let Some(p) = p.as_object() {
                let at = format!("{at}.params[{i}]");
                check_entry_sources(f, &at, "param", p);
                check_doc(f, &at, p);
                if p.contains_key("doc") && !p.contains_key("name") {
                    f.add(
                        format!("{at}.doc"),
                        "bad-doc",
                        "a parameter's doc describes a named parameter: `@param` needs its name",
                    );
                }
            }
        }
    }
    for entry in items(names, "structures")
        .iter()
        .filter_map(Value::as_object)
    {
        let name = entry
            .get("structure")
            .and_then(Value::as_str)
            .unwrap_or("?");
        let at = format!("structures.{name}");
        check_entry_sources(f, &at, "structure", entry);
        // ps4-abi decision-22: every key after the first is bound by a source of its own.
        for key in unbacked_bindings(entry) {
            f.add(
                format!("{at}.sources"),
                "missing-source",
                format!(
                    "no source binds {key} to {name}: binding a second layout to a structure \
                     is a choice, and needs a source (decision-22, decision-18)"
                ),
            );
        }
        for (i, field) in items(entry, "fields").iter().enumerate() {
            if let Some(field) = field.as_object() {
                check_entry_sources(f, &format!("{at}.fields[{i}]"), "field", field);
            }
        }
    }
}

/// Whether `id` can be a caller corpus's id as the store files it (`cusa-05952`, `npxs`): one
/// directory's name, of letters, digits, `-`, `_` and `.`.
pub fn is_corpus_id(id: &str) -> bool {
    !id.is_empty()
        && id != "."
        && id != ".."
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Whether `image` is a path below a corpus's root (`eboot.bin`, `NPXS20001/eboot.bin`): relative,
/// each part named, none `..`.
pub fn is_image_below_corpus(image: &str) -> bool {
    !image.starts_with('/')
        && image
            .split('/')
            .all(|p| !p.is_empty() && p != "." && p != "..")
}

/// ATL-84: `check`'s refusal of a source whose corpus the store does not hold.
pub const UNKNOWN_CORPUS: &str = "unknown-corpus";
/// ATL-84: of a source whose image is none of its corpus's images.
pub const IMAGE_NOT_IN_CORPUS: &str = "image-not-in-corpus";
/// ATL-84: of a source whose address lies in no code of its image (no executable segment).
pub const ADDRESS_NOT_IN_CODE: &str = "address-not-in-code";
/// ATL-84: what `check` says, pending, of a source in a corpus where it reads no store: not
/// verified, neither passed nor refused.
pub const CORPUS_NOT_VERIFIED: &str = "corpus-source-not-verified";

/// A source of a names or annotations file read in a caller corpus: where it is in the file (as
/// a fault about it is placed), its corpus, its image, and its address where it reads as one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorpusCited {
    pub at: String,
    pub corpus: String,
    pub image: String,
    pub address: Option<u64>,
}

/// Every source of `doc` (a names file, or an annotations file) of a [`CORPUS_KINDS`] kind that
/// names a corpus, in the file's order: what `check` holds to the store. Its place is said as the
/// check says a source's (`functions.sceFoo.sources[0]`, `functions.sceFoo.params[1].sources[0]`),
/// an entry of another section by its index.
pub fn corpus_sources(doc: &Map<String, Value>) -> Vec<CorpusCited> {
    fn walk(v: &Value, at: &str, out: &mut Vec<CorpusCited>) {
        let Some(map) = v.as_object() else {
            return;
        };
        for (key, x) in map {
            match x {
                Value::Array(list) if key == "sources" => {
                    for (j, s) in list.iter().enumerate() {
                        let kind = s["kind"].as_str().unwrap_or("");
                        let (Some(corpus), true) =
                            (s["corpus"].as_str(), CORPUS_KINDS.contains(&kind))
                        else {
                            continue;
                        };
                        out.push(CorpusCited {
                            at: format!("{at}.sources[{j}]"),
                            corpus: corpus.to_string(),
                            image: s["image"].as_str().unwrap_or("").to_string(),
                            address: s["at"]
                                .as_str()
                                .and_then(|a| a.strip_prefix("0x"))
                                .and_then(|h| u64::from_str_radix(h, 16).ok()),
                        });
                    }
                }
                Value::Array(list) => {
                    for (j, y) in list.iter().enumerate() {
                        walk(y, &format!("{at}.{key}[{j}]"), out);
                    }
                }
                Value::Object(_) => walk(x, &format!("{at}.{key}"), out),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    for (section, v) in doc {
        match v {
            Value::Array(list) => {
                let named = match section.as_str() {
                    "functions" => Some("function"),
                    "structures" => Some("structure"),
                    "objects" => Some("nid"),
                    _ => None,
                };
                for (i, e) in list.iter().enumerate() {
                    let at = match named.and_then(|k| e[k].as_str()) {
                        Some(n) => format!("{section}.{n}"),
                        None => format!("{section}[{i}]"),
                    };
                    walk(e, &at, &mut out);
                }
            }
            Value::Object(_) => walk(v, section, &mut out),
            _ => {}
        }
    }
    out
}

/// Additional measured layouts that still need their own binding evidence.
/// Shared by the checker and reading completeness.
pub fn unbacked_bindings(entry: &Map<String, Value>) -> Vec<String> {
    keys_of(entry.get("measured"))
        .into_iter()
        .skip(1)
        .filter(|key| {
            !items(entry, "sources").iter().any(|s| {
                s["key"] == **key
                    && s["kind"] != "measurement"
                    && s["for"]
                        .as_array()
                        .is_some_and(|p| p.iter().any(|p| p == "binding"))
            })
        })
        .map(str::to_string)
        .collect()
}
