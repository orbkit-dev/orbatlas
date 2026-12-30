// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The lines `<tag>: expected: …` a program prints before its calls: a word of them read for every
//! call of one function (atl-107.94).

use atlas_format::hardware::known::{integer, text, Kind as Is, KnownValue};
use atlas_format::hardware::written;

use super::sources::{dump_of, following, number, phrase, Told};
use super::*;

const EXPECTED_KEYS: &[&str] = &[
    "function", "arg", "word", "plus", "offset", "bytes", "text", "except",
];

/// One word of the lines `<tag>: expected: …` the program prints before its calls: read for every
/// observation of the function the run holds valid, so that none is chosen for agreeing. A line
/// without the word expects nothing, and its observation says so; one that has it and does not
/// agree refuses the record, unless the record leaves the tag out and says why.
pub(super) fn word(
    run: &Told,
    e: &Value,
    observed: &mut [Observed],
    here: &str,
) -> Result<(), String> {
    let map = e.as_object().ok_or(" is an object")?;
    unknown_keys(map, EXPECTED_KEYS, here)?;
    let of = |e: String| format!(": {e}");
    let function = strings(&e["function"], "function").map_err(of)?;
    let word = strings(&e["word"], "word").map_err(of)?;
    let arg = e["arg"].as_u64().ok_or(".arg is a number")?;
    let offset = e["offset"].as_u64().ok_or(".offset is a number")?;
    let width = match (e.get("bytes").map(Value::as_u64), e.get("text")) {
        (Some(Some(w)), None) if [1, 2, 4, 8].contains(&w) => Some(w as usize),
        (None, Some(Value::Bool(true))) => None,
        _ => return Err(" has bytes (1, 2, 4 or 8), or text: true".into()),
    };
    let plus = match e.get("plus") {
        None => None,
        Some(_) if width.is_none() => return Err(".plus is of a number".into()),
        Some(p) => Some(strings(p, "plus").map_err(of)?),
    };
    let no_tags = Map::new();
    let except = match e.get("except") {
        None => &no_tags,
        Some(m) => m.as_object().ok_or(".except is tag → why")?,
    };
    let mut left_out: BTreeSet<&str> = except.keys().map(String::as_str).collect();
    let mut agreed = 0;
    for o in observed.iter_mut() {
        let one = o.kind == Kind::Structure
            && o.from["function"] == function
            && o.from["arg"].as_u64() == Some(arg)
            && written(&o.value).is_some();
        let tag = o.value["tag"].as_str().unwrap_or("").to_string();
        let Some(line) = one.then(|| expected_line(run, &tag)).transpose()?.flatten() else {
            continue;
        };
        let read = stated(line, word, plus, width);
        let Some(read) = read.map_err(|e| format!(": {tag}: {e}"))? else {
            let word = match plus {
                Some(plus) => format!("{word} + {plus}"),
                None => word.to_string(),
            };
            push(&mut o.value["expected_not_said"], json!(word));
            continue;
        };
        let held = read.and_then(|(kind, bytes)| {
            let want: Vec<Option<u8>> = bytes.iter().map(|b| Some(*b)).collect();
            let at = usize::try_from(offset).unwrap_or(usize::MAX);
            let there = dump_of(o)
                .get(at..at.saturating_add(want.len()))
                .is_some_and(|d| d == want);
            there
                .then_some((kind, bytes))
                .ok_or(format!("the dump does not hold it at {offset}"))
        });
        match (held, except.get(&tag)) {
            (Ok(_), Some(_)) => {
                return Err(format!(
                    ".except leaves out {tag}, whose line agrees with its dump"
                ))
            }
            (Err(_), Some(why)) => {
                left_out.remove(tag.as_str());
                let why = strings(why, "except").map_err(of)?;
                let entry =
                    json!({"word": word, "offset": offset, "why": why, "text": quoted(run, line)});
                push(&mut o.value["expected_left_out"], entry);
            }
            (Err(e), None) => {
                return Err(format!(
                    ": {tag}: line {} says {word:?}, and {e}. Leave the tag out only with a \
                     reason (except)",
                    line.number
                ))
            }
            (Ok((kind, bytes)), None) => {
                agreed += 1;
                let mut source = json!({
                    "expected": word, "klog_line": line.number, "text": quoted(run, line),
                });
                if let Some(plus) = plus {
                    source["plus"] = json!(plus);
                }
                let reads_as = match text(&bytes).filter(|_| kind == Is::Text) {
                    Some(t) => format!("{t:?}"),
                    None => format!("{:#x}", integer(&bytes).unwrap_or(0)),
                };
                let known = KnownValue {
                    run: id_of(run.doc),
                    tag,
                    kind,
                    bytes: hex_string(&bytes),
                    reads_as,
                    source,
                };
                o.known.push((offset, known));
            }
        }
    }
    if let Some(tag) = left_out.first() {
        return Err(format!(
            ".except leaves out {tag}, no valid observation of {function} whose line says {word:?}"
        ));
    }
    if agreed == 0 {
        return Err(format!(": no line expects {word:?} of {function}"));
    }
    Ok(())
}

/// `entry` at the end of `list`, which is made where there is none.
fn push(list: &mut Value, entry: Value) {
    match list.as_array_mut() {
        Some(list) => list.push(entry),
        None => *list = json!([entry]),
    }
}

/// The one line that says what is expected of `tag`'s call, printed before the call's own lines.
fn expected_line<'a>(run: &Told<'a>, tag: &str) -> Result<Option<&'a Line>, String> {
    let start = format!("{tag}: expected: ");
    let mut said = run
        .by_tag
        .values()
        .flatten()
        .filter(|l| matches!(&l.entry, Entry::Text(t) if t.trim_start().starts_with(&start)));
    let Some(line) = said.next() else {
        return Ok(None);
    };
    if let Some(second) = said.next() {
        return Err(format!(
            ": {tag}: lines {} and {} both say what is expected",
            line.number, second.number
        ));
    }
    let first = run.by_tag.get(tag).and_then(|l| l.first());
    if first.is_none_or(|f| f.number < line.number) {
        return Err(format!(
            ": {tag}: line {} says what is expected after the call's own lines, so the program may \
             have read it from the result",
            line.number
        ));
    }
    Ok(Some(line))
}

/// `line` as the klog has it.
fn quoted<'a>(run: &Told<'a>, line: &Line) -> &'a str {
    run.log_text.lines().nth(line.number - 1).unwrap_or("")
}

/// What `line` says of `word`: `None` where it does not say it with a value, else its bytes, or why
/// they cannot be read.
#[allow(clippy::type_complexity)]
fn stated(
    line: &Line,
    word: &str,
    plus: Option<&str>,
    width: Option<usize>,
) -> Result<Option<Result<(Is, Vec<u8>), String>>, String> {
    let Entry::Text(said) = &line.entry else {
        return Ok(None);
    };
    let Some(after) = following(said, word)? else {
        return Ok(None);
    };
    let Some(width) = width else {
        let bytes = [phrase(after).as_bytes(), &[0]].concat();
        return Ok(Some(Ok((Is::Text, bytes))));
    };
    let more = match plus {
        None => Some(0),
        Some(word) => match following(said, word)? {
            None => return Ok(None),
            Some(after) => number(after),
        },
    };
    let sum = number(after).zip(more).and_then(|(a, b)| a.checked_add(b));
    let bytes = sum.map(u64::to_le_bytes);
    Ok(Some(match bytes {
        Some(b) if b[width..].iter().all(|b| *b == 0) => Ok((Is::Integer, b[..width].to_vec())),
        _ => Err(format!(
            "{:?} is no number of {width} byte(s)",
            phrase(after)
        )),
    }))
}
