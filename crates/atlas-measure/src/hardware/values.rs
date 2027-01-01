// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Numbers a program printed beside what a person at the console did or saw (atl-107.119): the
//! record's `values` says which lines, after which words the number and the person's part stand, and
//! what the person's part is in the record's own words. What a number shows is atlas-format's
//! ([`atlas_format::hardware::values`]).

use atlas_format::hardware::values::{judge, Observation, Person, Unread, Way};

use super::sources::{after_each, following, number};
use super::*;

const GROUP_KEYS: &[&str] = &[
    "function", "library", "module", "arg", "task", "offset", "bytes", "way", "word", "lines",
    "person", "seen", "left_out",
];
const LINES_KEYS: &[&str] = &["tag", "begin"];
const PERSON_KEYS: &[&str] = &["after", "until"];
const SEEN_KEYS: &[&str] = &["tag", "did", "saw"];

pub(super) const METHOD: &str = "console, a person's part: the program printed the number of one \
    field beside what it asked the person at the console to do, or what the person answered that \
    they saw. Every line the record's words choose is read, and the numbers are compared \
    over every group and run of the field. unread is the lines with the field's word that none of \
    them reads, and why";
pub(super) const ASSUMES: &str = "the number is the program's: read from what the call wrote, or \
    set before the call, as its author says. What the number means is the person's: that they did \
    what was asked, or saw what they answered";

/// The tags whose lines the record's `values` read.
pub(super) fn tags(doc: &Value) -> BTreeSet<&str> {
    let groups = doc["values"].as_object().into_iter().flatten();
    groups
        .filter_map(|(_, g)| g["lines"]["tag"].as_str())
        .collect()
}

/// What the record's `values` read, by the group's name.
#[derive(Default)]
pub(super) struct Read {
    pub groups: BTreeMap<String, Vec<Observation>>,
    /// What each group does not read of the lines that have its word.
    pub unread: BTreeMap<String, Vec<Unread>>,
}

/// The lines of a tag that the groups read, by number, and which do.
type Covered<'r> = BTreeMap<usize, BTreeSet<&'r str>>;

pub(super) fn read(doc: &Value, by_tag: &BTreeMap<&str, Vec<&Line>>) -> Result<Read, String> {
    let mut out = Read::default();
    let Some(groups) = doc.get("values") else {
        return match doc.get("unread") {
            Some(_) => Err("unread is of a record with values".into()),
            None => Ok(out),
        };
    };
    let groups = groups
        .as_object()
        .ok_or("values is group → what it reads")?;
    let mut tags: BTreeSet<String> = BTreeSet::new();
    let mut covered: BTreeMap<&str, Covered<'_>> = BTreeMap::new();
    for (name, g) in groups {
        let (list, lines) = group(doc, name, g, by_tag).map_err(|e| format!("values.{name}{e}"))?;
        for o in &list {
            if !tags.insert(o.tag.clone()) || doc["targets"].get(&o.tag).is_some() {
                return Err(format!("values.{name}: the tag {} is another's too", o.tag));
            }
        }
        let of_tag = covered.entry(g["lines"]["tag"].as_str().unwrap_or(""));
        let of_tag = of_tag.or_default();
        for number in lines {
            of_tag.entry(number).or_default().insert(name.as_str());
        }
        out.groups.insert(name.clone(), list);
    }
    let listed = listed(doc, by_tag, &covered)?;
    for name in groups.keys() {
        let unread = not_read(doc, name, groups, by_tag, &covered, &listed);
        if !unread.is_empty() {
            out.unread.insert(name.clone(), unread);
        }
    }
    Ok(out)
}

/// The reason of each line no group reads, by number, from the record's `unread`, a tag → what its
/// lines begin with → why. Every line of a tag that is read has to be one or the other, so that none is
/// passed over in silence.
fn listed(
    doc: &Value,
    by_tag: &BTreeMap<&str, Vec<&Line>>,
    covered: &BTreeMap<&str, Covered<'_>>,
) -> Result<BTreeMap<usize, String>, String> {
    let empty = Map::new();
    let unread = match doc.get("unread") {
        None => &empty,
        Some(u) => u
            .as_object()
            .ok_or("unread is a tag → what its lines begin with → why")?,
    };
    if let Some(tag) = unread.keys().find(|t| !covered.contains_key(t.as_str())) {
        return Err(format!("unread.{tag}: no group of values reads that tag"));
    }
    let mut out = BTreeMap::new();
    for (tag, read) in covered {
        let begins = match unread.get(*tag) {
            None => &empty,
            Some(b) => b
                .as_object()
                .ok_or_else(|| format!("unread.{tag} is what its lines begin with → why"))?,
        };
        let mut used = BTreeSet::new();
        for line in by_tag.get(tag).into_iter().flatten() {
            if read.contains_key(&line.number) {
                continue;
            }
            let Entry::Text(said) = &line.entry else {
                return Err(format!(
                    "line {}: a line of {tag} that is no text, which no group of values reads",
                    line.number
                ));
            };
            let begin = begins.iter().find(|(b, _)| said.starts_with(b.as_str()));
            let Some((begin, why)) = begin.filter(|(b, _)| !b.trim().is_empty()) else {
                return Err(format!(
                    "line {}: no group of values reads this line of {tag}, and unread.{tag} does \
                     not say why",
                    line.number
                ));
            };
            let why = strings(why, &format!("unread.{tag}"))?.to_string();
            used.insert(begin);
            out.insert(line.number, why);
        }
        if let Some(begin) = begins.keys().find(|b| !used.contains(b)) {
            return Err(format!(
                "unread.{tag}: no line that is left begins with {begin:?}"
            ));
        }
    }
    Ok(out)
}

/// The lines with the word of the group `name` that neither it nor another group of its field
/// reads by that word, by why and by the numbers they have. The whole line is searched: what the
/// record says that it begins with hides no word.
fn not_read(
    doc: &Value,
    name: &str,
    groups: &Map<String, Value>,
    by_tag: &BTreeMap<&str, Vec<&Line>>,
    covered: &BTreeMap<&str, Covered<'_>>,
    listed: &BTreeMap<usize, String>,
) -> Vec<Unread> {
    let g = &groups[name];
    let field = |g: &Value| ["library", "function", "arg", "offset", "word"].map(|k| g[k].clone());
    let (tag, word) = (
        g["lines"]["tag"].as_str().unwrap_or(""),
        g["word"].as_str().unwrap_or(""),
    );
    let mut out: Vec<Unread> = Vec::new();
    for line in by_tag.get(tag).into_iter().flatten() {
        let Entry::Text(said) = &line.entry else {
            continue;
        };
        let why = match (covered[tag].get(&line.number), listed.get(&line.number)) {
            (Some(by), _) if by.iter().any(|n| field(&groups[*n]) == field(g)) => continue,
            (Some(by), _) => {
                let by: Vec<&str> = by.iter().copied().collect();
                format!("read for {}", by.join(", "))
            }
            (None, Some(why)) => why.clone(),
            (None, None) => continue, // `listed` refused it.
        };
        let said = after_each(said, word);
        if said.is_empty() {
            continue;
        }
        let mut values: Vec<String> = Vec::new();
        for value in said.into_iter().filter_map(number) {
            let value = format!("{value:#x}");
            if !values.contains(&value) {
                values.push(value);
            }
        }
        let same = |u: &Unread| u.why == why && u.values == values;
        let at = out.iter().position(same).unwrap_or_else(|| {
            out.push(Unread {
                run: id_of(doc),
                group: name.to_string(),
                offset: g["offset"].as_u64().unwrap_or(0),
                log_lines: Vec::new(),
                values,
                why,
            });
            out.len() - 1
        });
        out[at].log_lines.push(line.number as u64);
    }
    out
}

/// What the group `name` saw, and the lines it read.
fn group(
    doc: &Value,
    name: &str,
    g: &Value,
    by_tag: &BTreeMap<&str, Vec<&Line>>,
) -> Result<(Vec<Observation>, Vec<usize>), String> {
    let of = |e: String| format!(": {e}");
    let object = |v: &Value, keys: &[&str], what: &str| {
        let map = v.as_object().ok_or(format!("{what} is an object"))?;
        unknown_keys(map, keys, what)?;
        Ok::<_, String>(map.clone())
    };
    object(g, GROUP_KEYS, "a group").map_err(of)?;
    object(&g["lines"], LINES_KEYS, "lines").map_err(of)?;
    object(&g["person"], PERSON_KEYS, "person").map_err(of)?;
    let text = |v: &Value, what: &str| strings(v, what).map(str::to_string).map_err(of);
    let word = text(&g["word"], "word")?;
    let after = text(&g["person"]["after"], "person.after")?;
    let until = match g["person"].get("until") {
        None => None,
        Some(u) => Some(text(u, "person.until")?),
    };
    let offset = g["offset"].as_u64().ok_or(".offset is a number")?;
    let width = g["bytes"].as_u64().filter(|w| [1, 2, 4, 8].contains(w));
    let width = width.ok_or(".bytes is 1, 2, 4 or 8")?;
    let way = match g["way"].as_str() {
        Some("returned") => Way::Returned,
        Some("given") => Way::Given,
        _ => return Err(".way is \"returned\" or \"given\"".into()),
    };
    let tag = text(&g["lines"]["tag"], "lines.tag")?;
    let begin = g["lines"]["begin"].as_array().filter(|l| !l.is_empty());
    let begin = begin.ok_or(".lines.begin lists what the lines begin with")?;
    let begin: Vec<String> = begin
        .iter()
        .map(|b| text(b, "lines.begin"))
        .collect::<Result<_, _>>()?;

    // The person's part as the log has it → the numbers beside it, and where.
    let mut heard: BTreeMap<String, (Vec<String>, Vec<u64>)> = BTreeMap::new();
    let mut used = BTreeSet::new();
    let mut read = Vec::new();
    for line in by_tag.get(tag.as_str()).into_iter().flatten() {
        let Entry::Text(said) = &line.entry else {
            continue;
        };
        let Some(start) = begin.iter().find(|b| said.starts_with(b.as_str())) else {
            continue;
        };
        used.insert(start);
        read.push(line.number);
        let on = |e: String| format!(": line {}: {e}", line.number);
        // What a line begins with names the group, so its words are of no field.
        let rest = &said[start.len()..];
        let part = following(rest, &after).map_err(on)?;
        let part = part.map(|p| {
            until
                .as_ref()
                .map_or(p, |u| p.split(u.as_str()).next().unwrap_or(p))
        });
        let part = part.map(str::trim).filter(|p| !p.is_empty());
        let part =
            part.ok_or_else(|| on(format!("nothing of the person's stands after {after:?}")))?;
        let (values, lines) = heard.entry(part.to_string()).or_default();
        lines.push(line.number as u64);
        // A line that says something else of this has no number, and that is kept.
        if let Some(said) = following(rest, &word).map_err(on)? {
            let n = number(said).filter(|n| width == 8 || n >> (width * 8) == 0);
            let n = n.ok_or_else(|| on(format!("no number of {width} byte(s) after {word:?}")))?;
            let n = format!("{n:#x}");
            if !values.contains(&n) {
                values.push(n);
            }
        }
    }
    if let Some(unused) = begin.iter().find(|b| !used.contains(b)) {
        return Err(format!(": no line of {tag} begins with {unused:?}"));
    }

    let no_entries = Map::new();
    let seen = g["seen"]
        .as_object()
        .ok_or(".seen is the person's part → {tag, did or saw}")?;
    let left_out = match g.get("left_out") {
        None => &no_entries,
        Some(l) => l
            .as_object()
            .ok_or(".left_out is the person's part → why")?,
    };
    if let Some(part) = seen
        .keys()
        .chain(left_out.keys())
        .find(|p| !heard.contains_key(*p))
    {
        return Err(format!(": no line has {part:?} as the person's part"));
    }
    let mut out = Vec::new();
    for (part, (values, log_lines)) in heard {
        let Some(s) = seen.get(&part) else {
            return Err(format!(
                ": line {} has {part:?} as the person's part, and the record does not say what it \
                 is: give it in seen",
                log_lines[0]
            ));
        };
        let here = format!("seen.{part:?}");
        object(s, SEEN_KEYS, &here).map_err(of)?;
        let person = match (s.get("did"), s.get("saw")) {
            (Some(did), None) => Person::Did(text(did, "did")?),
            (None, Some(saw)) => Person::Saw(text(saw, "saw")?),
            _ => {
                return Err(format!(
                    ": {here} says what the person did, or what they saw"
                ))
            }
        };
        let why = left_out.get(&part).map(|w| text(w, "left_out"));
        out.push(Observation {
            run: id_of(doc),
            tag: text(&s["tag"], "tag")?,
            group: name.to_string(),
            offset,
            bytes: width,
            way,
            word: word.clone(),
            person,
            heard: part,
            values,
            log_lines,
            left_out: why.transpose()?,
            why_not: None,
        });
    }
    Ok((out, read))
}

/// The log's own lines behind a record's numbers, for who reviews the run (atl-107.119). The record
/// chooses by which words two things are one and which lines are read, and no rule knows what the
/// words mean. So each observation is shown with every line it rests on, then each line of the tags
/// that no group reads, and each line of any other tag that has a group's word. Nothing for a
/// record without `values`. `log` is the klog as it is published.
pub fn numbers_shown(doc: &Value, log: &str) -> Result<Vec<String>, String> {
    if doc.get("values").is_none() {
        return Ok(Vec::new());
    }
    let all = match doc["mark"].as_str() {
        Some(mark) => parse_marked(log, mark),
        None => parse(log),
    }?;
    let mut by_tag: BTreeMap<&str, Vec<&Line>> = BTreeMap::new();
    for line in &all {
        by_tag.entry(line.tag.as_str()).or_default().push(line);
    }
    let text = |line: &Line| match &line.entry {
        Entry::Text(said) => Some(format!("{said:?}")),
        _ => None,
    };
    let groups = doc["values"].as_object().into_iter().flatten();
    let groups: Vec<(&String, &Value)> = groups.collect();
    let mut out = Vec::new();
    let mut shown: BTreeSet<usize> = BTreeSet::new();
    for o in read(doc, &by_tag)?.groups.into_values().flatten() {
        let (said, part) = match &o.person {
            Person::Did(words) => ("did", words),
            Person::Saw(words) => ("saw", words),
        };
        let counted = match o.left_out {
            Some(_) => ", left out",
            None => "",
        };
        let gave = atlas_format::hardware::values::given(&o.values);
        out.push(format!(
            "{} of {} +{:#x}{counted}: {gave}, {said}: {part}. It rests on:",
            o.tag, o.group, o.offset
        ));
        for line in &all {
            if o.log_lines.contains(&(line.number as u64)) {
                shown.insert(line.number);
                let text = text(line).unwrap_or_default();
                out.push(format!("  line {}: {text}", line.number));
            }
        }
    }
    let tags = tags(doc);
    for line in all.iter().filter(|l| !shown.contains(&l.number)) {
        let (Entry::Text(said), Some(text)) = (&line.entry, text(line)) else {
            continue;
        };
        let mut has = Vec::new();
        for word in groups.iter().filter_map(|(_, g)| g["word"].as_str()) {
            for after in after_each(said, word) {
                let n = number(after).map_or("no number".into(), |n| format!("{n:#x}"));
                let n = format!("{word} {n}");
                if !has.contains(&n) {
                    has.push(n);
                }
            }
        }
        if !has.is_empty() || tags.contains(line.tag.as_str()) {
            let has = match has.as_slice() {
                [] => String::new(),
                has => format!(" and has {}", has.join(", ")),
            };
            out.push(format!(
                "line {} of {} is read by no group{has}: {text}",
                line.number, line.tag
            ));
        }
    }
    Ok(out)
}

/// The record of one argument's observations in its library's file, each judged by those of every
/// run.
pub(super) fn record(
    from: &Value,
    task: &str,
    list: &[&Observed],
    unread: Option<&Vec<&Value>>,
) -> Result<Value, String> {
    let read = list.iter().map(|o| serde_json::from_value(o.value.clone()));
    let mut seen: Vec<Observation> = read
        .collect::<Result<_, _>>()
        .map_err(|e| format!("an observation of values: {e}"))?;
    judge(&mut seen);
    let mut out = json!({
        "from": from,
        "task": task,
        "method": METHOD,
        "assumes": ASSUMES,
        "observations": seen,
    });
    if let Some(unread) = unread {
        out["unread"] = json!(unread);
    }
    Ok(out)
}

/// The control of a run that measures by a person's part alone: each observation its record names
/// was asked for again, and gave the same one number.
pub(super) fn control(
    control: &Value,
    seen: &BTreeMap<String, Vec<Observation>>,
) -> Result<Value, String> {
    let map = control.as_object().ok_or("control is an object")?;
    unknown_keys(map, &["repeats", "why"], "control")?;
    strings(&control["why"], "control.why")?;
    let named = control["repeats"].as_array().filter(|l| !l.is_empty());
    let named = named.ok_or("control.repeats lists observations that were asked for again")?;
    let mut observed = Vec::new();
    let mut passed = true;
    for tag in named {
        let tag = strings(tag, "control.repeats")?;
        let o = seen.values().flatten().find(|o| o.tag == tag);
        let o = o.ok_or_else(|| format!("control.repeats: no observation is tagged {tag}"))?;
        if o.left_out.is_some() {
            return Err(format!("control.repeats: the record leaves {tag} out"));
        }
        passed &= o.log_lines.len() > 1 && o.values.len() == 1;
        observed.push(format!(
            "{tag}: {} line(s), {}",
            o.log_lines.len(),
            o.values.join(" and ")
        ));
    }
    Ok(json!({
        "repeats": named,
        "why": control["why"],
        "observed": observed.join("; "),
        "passed": passed,
    }))
}
