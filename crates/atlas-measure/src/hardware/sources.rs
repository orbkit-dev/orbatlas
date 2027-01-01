// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What a run's record says was known of a dump without reading it (atl-107.94), each value held to
//! the place it was known from: a line of the console's log, a line the program printed before the
//! call, another call's dump, or a module's file. What a value shows is atlas-format's
//! ([`atlas_format::hardware::known`]).

use atlas_format::hardware::known::{integer, text, Kind as Is, KnownValue};
use atlas_format::hardware::written;

use super::module_file::{image_source, Reads};
use super::*;

/// The keys of each form of a corroboration's source, the one that names the form first.
const SOURCES: &[(&str, &[&str])] = &[
    ("raw_line", &["raw_line", "text"]),
    ("harness", &["harness"]),
    ("klog_line", &["klog_line", "words", "minus"]),
    ("dump", &["dump", "offset", "width", "minus"]),
    ("image", &["image", "sha256", "reads"]),
];

/// A run as its known values are held to it.
pub(super) struct Told<'a> {
    pub doc: &'a Value,
    pub log_text: &'a str,
    pub by_tag: &'a BTreeMap<&'a str, Vec<&'a Line>>,
    pub control_passed: bool,
}

/// Every value the record says was known, each beside the observation whose dump holds it. A run
/// whose control failed has no dump to hold one, and yields none.
pub(super) fn corroborate(run: &Told, observed: &mut [Observed]) -> Result<(), String> {
    let claimed = run.doc["corroboration"]
        .as_array()
        .ok_or_else(|| "corroboration is a list".to_string())?;
    if !run.control_passed {
        return Ok(());
    }
    for (i, c) in claimed.iter().enumerate() {
        let here = format!("corroboration[{i}]");
        one(run, c, observed, &here).map_err(|e| format!("{here}{e}"))?;
    }
    let expected = match run.doc.get("expected") {
        None => return Ok(()),
        Some(list) => list.as_array().ok_or("expected is a list")?,
    };
    for (i, e) in expected.iter().enumerate() {
        let here = format!("expected[{i}]");
        expected::word(run, e, observed, &here).map_err(|e| format!("{here}{e}"))?;
    }
    Ok(())
}

/// One corroboration: the value in the dump where it is claimed to be, and in what it was known
/// from.
fn one(run: &Told, c: &Value, observed: &mut [Observed], here: &str) -> Result<(), String> {
    let cm = c.as_object().ok_or(" is an object")?;
    unknown_keys(cm, CORROBORATION_KEYS, here)?;
    for key in ["reads_as", "matches"] {
        strings(&c[key], key).map_err(|e| format!(": {e}"))?;
    }
    let tag = strings(&c["tag"], "tag").map_err(|e| format!(": {e}"))?;
    let offset = c["offset"].as_u64().ok_or(".offset is a number")?;
    // decision-14: a masked user id is equal only to a masked user id.
    let want = c["bytes"]
        .as_str()
        .and_then(parse_dump)
        .filter(|b| !b.is_empty())
        .ok_or_else(|| format!(".bytes is hex bytes, {USER_TOKEN} for a masked user id"))?;
    let at = two_fill(observed, tag).map_err(|e| format!(": {e}"))?;
    let start = usize::try_from(offset).unwrap_or(usize::MAX);
    if dump_of(&observed[at]).get(start..start.saturating_add(want.len())) != Some(&want) {
        return Err(format!(
            ": the dump of {tag} does not hold {} at {offset}",
            dump_string(&want)
        ));
    }
    let source = c["source"]
        .as_object()
        .filter(|s| !s.is_empty())
        .ok_or(".source says where the matching value comes from")?;
    let form = SOURCES.iter().find(|(name, _)| source.contains_key(*name));
    let Some((form, keys)) = form else {
        let forms: Vec<&str> = SOURCES.iter().map(|(name, _)| *name).collect();
        return Err(format!(".source is one of {}", forms.join(", ")));
    };
    unknown_keys(source, keys, "source").map_err(|e| format!(": {e}"))?;
    let known = match want.iter().copied().collect::<Option<Vec<u8>>>() {
        // Masked in the dump and in the quote, so nobody can know it from this.
        None if *form == "raw_line" => {
            let quote = strings(&c["source"]["text"], "source.text");
            if !quote.map_err(|e| format!(": {e}"))?.contains(USER_TOKEN) {
                return Err(format!(": the line quoted has no {USER_TOKEN}"));
            }
            None
        }
        None => None,
        // What the calls did not both write shows nothing: the match is kept for a reader.
        Some(_) if written(&observed[at].value).is_none() => None,
        Some(bytes) => told(run, observed, at, &c["source"], form, &bytes)
            .map_err(|e| format!(": {e}"))?
            .map(|(kind, source)| KnownValue {
                run: id_of(run.doc),
                tag: tag.into(),
                kind,
                bytes: hex_string(&bytes),
                reads_as: c["reads_as"].as_str().unwrap_or("").into(),
                source,
            }),
    };
    observed[at].known.extend(known.map(|k| (offset, k)));
    let mut entry = c.clone();
    entry["run"] = json!(id_of(run.doc));
    if let Some(list) = observed[at].value["corroboration"].as_array_mut() {
        list.push(entry);
    } else {
        observed[at].value["corroboration"] = json!([entry]);
    }
    Ok(())
}

/// The two-fill observation of `tag`.
fn two_fill(observed: &[Observed], tag: &str) -> Result<usize, String> {
    observed
        .iter()
        .position(|o| o.kind == Kind::Structure && o.value["tag"] == tag)
        .ok_or_else(|| format!("no two-fill observation tagged {tag}"))
}

pub(super) fn dump_of(o: &Observed) -> Vec<Option<u8>> {
    let dump = o.value["first_fill_dump"].as_str().and_then(parse_dump);
    dump.unwrap_or_default()
}

/// What `bytes` are where `source`, of the `form` named, says so: their kind and the source as a
/// reader sees it. `None` for what only the program's author says (`harness`), which is shown and
/// shows nothing.
fn told(
    run: &Told,
    observed: &[Observed],
    at: usize,
    source: &Value,
    form: &str,
    bytes: &[u8],
) -> Result<Option<(Is, Value)>, String> {
    let as_number = Some(bytes.len())
        .filter(|n| [1, 2, 4, 8].contains(n))
        .and(integer(bytes));
    let mut shown = source.clone();
    let kind = match form {
        "raw_line" => {
            source["raw_line"].as_u64().ok_or("raw_line is a number")?;
            let quote = said(strings(&source["text"], "source.text")?);
            if is_a_result(quote) {
                return Err(RESULT.into());
            }
            if text(bytes).is_some_and(|t| holds_word(quote, t)) {
                Is::Text
            } else if as_number.is_some_and(|n| numbers(quote).any(|q| q == n)) {
                Is::Integer
            } else {
                return Err(format!(
                    "the line quoted does not hold the value {}",
                    hex_string(bytes)
                ));
            }
        }
        "klog_line" => {
            let n = source["klog_line"]
                .as_u64()
                .ok_or("klog_line is a number")?;
            let line = (n as usize)
                .checked_sub(1)
                .and_then(|i| run.log_text.lines().nth(i))
                .ok_or_else(|| format!("the klog has no line {n}"))?;
            let words = strings(&source["words"], "source.words")?;
            let heard = said(line);
            if is_a_result(heard) {
                return Err(format!("line {n}: {RESULT}"));
            }
            let after = following(heard, words)?
                .ok_or_else(|| format!("line {n} does not say {words:?} and a value"))?;
            let minus = match source.get("minus") {
                None => 0,
                Some(words) => {
                    let words = strings(words, "source.minus")?;
                    following(heard, words)?
                        .and_then(number)
                        .ok_or_else(|| format!("line {n} does not say {words:?} and a number"))?
                }
            };
            shown["text"] = json!(line);
            let tag = observed[at].value["tag"].as_str().unwrap_or("");
            let last = run.by_tag.get(tag).and_then(|l| l.last());
            // Such a line may repeat the dump, so a reader is told.
            if last.is_some_and(|l| (l.number as u64) < n) {
                shown["after_the_call"] = json!(true);
            }
            let same = |v: u64| as_number.is_some_and(|b| v.checked_sub(minus) == Some(b));
            if number(after).is_some_and(same) {
                Is::Integer
            } else if minus == 0 && text(bytes) == Some(phrase(after)) {
                Is::Text
            } else {
                return Err(format!(
                    "line {n} says {:?} after {words:?}, and the value is {}",
                    phrase(after),
                    hex_string(bytes)
                ));
            }
        }
        "dump" => {
            let tag = strings(&source["dump"], "source.dump")?;
            let other = &observed[two_fill(observed, tag)?];
            if other.from["function"] == observed[at].from["function"] {
                return Err(format!(
                    "the dump of {tag} is of the same function, which would vouch for itself"
                ));
            }
            if written(&other.value).is_none() {
                return Err(format!(
                    "the calls of {tag} did not both write the same bytes"
                ));
            }
            let width = match source.get("width") {
                None => bytes.len(),
                Some(w) => w.as_u64().ok_or("source.width is a number")? as usize,
            };
            let dump = dump_of(other);
            let read = |from: &Value| -> Result<Vec<u8>, String> {
                let from = from.as_u64().ok_or("source.offset is a number")? as usize;
                dump.get(from..from.saturating_add(width))
                    .and_then(|b| b.iter().copied().collect())
                    .ok_or_else(|| format!("the dump of {tag} has no {width} bytes at {from}"))
            };
            let there = read(&source["offset"])?;
            let holds = match source.get("minus") {
                None if width == bytes.len() => there == bytes,
                minus => {
                    let less = minus.map_or(Ok(vec![0]), read)?;
                    let difference = integer(&there)
                        .zip(integer(&less))
                        .and_then(|(a, b)| a.checked_sub(b));
                    difference.is_some() && difference == as_number
                }
            };
            if !holds {
                return Err(format!(
                    "the dump of {tag} does not give {}",
                    hex_string(bytes)
                ));
            }
            match as_number {
                Some(_) => Is::Integer,
                None => Is::Bytes,
            }
        }
        "image" => {
            let image = image_source(source)?;
            // What the name alone says is held to it here; the file is `verify_images`'.
            match image.reads {
                Reads::FileName if text(bytes) == Some(image.name()) => Is::Text,
                Reads::FileName => {
                    return Err(format!("the file's name is {:?}", image.name()));
                }
                Reads::SegmentSize(_) | Reads::SegmentCount if as_number.is_some() => Is::Integer,
                Reads::SegmentSize(_) | Reads::SegmentCount => {
                    return Err("an integer has 1, 2, 4 or 8 bytes".into())
                }
                Reads::DynamicData => Is::Bytes,
            }
        }
        _ => {
            strings(&source["harness"], "source.harness")?;
            return Ok(None);
        }
    };
    Ok(Some((kind, shown)))
}

const RESULT: &str = "a row of a dump, an extent and a fault are the result itself, which cannot \
                      vouch for itself: quote a line of text";

/// Whether `said`, a line without its time and level, or a part of one, is read as a call's result
/// ([`Entry`]) and is no text of the program.
fn is_a_result(said: &str) -> bool {
    let data = said
        .strip_prefix("sce.")
        .and_then(|s| Some(s.split_once(' ')?.1))
        .unwrap_or(said);
    let data = data.split(PROSE).next().unwrap_or("").trim();
    !matches!(log::entry(data), Ok(Entry::Text(_)))
}

/// What follows `words` in `line`, after a space, `=` or `:`, where it says them as whole words
/// once.
pub(super) fn following<'a>(line: &'a str, words: &str) -> Result<Option<&'a str>, String> {
    match after_each(line, words).as_slice() {
        [] => Ok(None),
        [one] => Ok(Some(*one)),
        _ => Err(format!("the line says {words:?} more than once")),
    }
}

/// What follows `words` in `line` each time it says them so.
pub(super) fn after_each<'a>(line: &'a str, words: &str) -> Vec<&'a str> {
    let whole = |at: usize| !line[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_');
    line.match_indices(words)
        .filter(|(at, _)| whole(*at))
        .filter_map(|(at, _)| line[at + words.len()..].strip_prefix([' ', '=', ':']))
        .map(str::trim_start)
        .collect()
}

/// The number a text begins with.
pub(super) fn number(said: &str) -> Option<u64> {
    let word = said
        .split(|c: char| c.is_whitespace() || ",;:)]".contains(c))
        .next()?;
    parsed(word)
}

fn parsed(word: &str) -> Option<u64> {
    match word.strip_prefix("0x") {
        Some(hex) => u64::from_str_radix(hex, 16).ok(),
        None => word.parse().ok(),
    }
}

/// The text up to the next comma or semicolon.
pub(super) fn phrase(said: &str) -> &str {
    said.split([',', ';']).next().unwrap_or("").trim()
}

/// What a line of the console's log says, without the time and the level it begins with, whose
/// numbers are of no value.
fn said(line: &str) -> &str {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let clock = |s: &str| s.contains(':') && s.split([':', '.']).all(digits);
    let line = line.trim_start();
    let line = match line.split_once(' ') {
        Some((time, rest)) if clock(time) => rest.trim_start(),
        _ => line,
    };
    match line.strip_prefix('<').and_then(|l| l.split_once('>')) {
        Some((level, rest)) if digits(level) => rest,
        _ => line,
    }
}

/// Every number `line` holds as a whole word.
pub(super) fn numbers(line: &str) -> impl Iterator<Item = u64> + '_ {
    line.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter_map(parsed)
}

fn holds_word(line: &str, word: &str) -> bool {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    line.match_indices(word)
        .any(|(at, _)| !line[..at].ends_with(part) && !line[at + word.len()..].starts_with(part))
}
