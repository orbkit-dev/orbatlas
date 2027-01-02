// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The console's user id, masked in the cut (ps4-abi ABI-167, docs/klog-cut.md).

use super::*;

use atlas_format::hardware::mask_text;
/// What a user id the harness printed is written as in a cut klog (decision-14).
pub use atlas_format::hardware::USER_TOKEN;

/// The call whose buffer is a list of int32 login user ids, -1 where no user is logged in.
pub const LOGIN_USER_LIST: &str = "sceUserServiceGetLoginUserIdList";

/// The tags of a run's record whose target is [`LOGIN_USER_LIST`]: the dumps the second rule of
/// [`mask_user_ids`] reads as user ids.
pub fn user_id_tags(record: &Value) -> BTreeSet<String> {
    record["targets"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, t)| t["function"] == LOGIN_USER_LIST)
        .map(|(tag, _)| tag.clone())
        .collect()
}

/// `klog` with every user id the harness printed replaced by [`USER_TOKEN`], by the rules of
/// docs/klog-cut.md (decision-14) and nothing else:
///
/// 1. the text rules of [`mask_text`]: the number right after the words `user id ` (scePadInit's
///    line), and the hex digits after `userId = `. A negative number (-1, no user) is not one, and
///    neither is any other number on the line (a handle, an rc).
/// 2. in a dump row (`<4 hex digits>: <bytes>`) of a tag in `list_tags`, each int32 at an offset
///    that is a multiple of 4, inside the extent the tag's last `wrote [first, end)` line states (the
///    whole row where none was stated), and neither `ff ff ff ff` (-1) nor a fill (`aa aa aa aa`,
///    `55 55 55 55`): the four bytes are replaced by the token.
///
/// Every other byte of the klog is kept, so a klog already masked is its own mask.
pub fn mask_user_ids(klog: &str, list_tags: &BTreeSet<String>) -> String {
    let mut out = String::with_capacity(klog.len());
    let mut extents: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    for line in klog.split_inclusive('\n') {
        let mut line = mask_text(line);
        if let Some((tag, data)) = harness_line(&line)
            .and_then(|body| body.split_once(' '))
            .map(|(t, d)| (t.to_string(), d.to_string()))
        {
            if let Some(extent) = stated_extent(&data) {
                extents.insert(tag.clone(), extent);
            } else if list_tags.contains(&tag) {
                let head = line.len() - data.len();
                if let Some(masked) = mask_row(&data, extents.get(&tag).copied()) {
                    line = format!("{}{masked}", &line[..head]);
                }
            }
        }
        out.push_str(&line);
    }
    out
}

/// The `[first, end)` of a `wrote [first, end)` line.
pub(super) fn stated_extent(data: &str) -> Option<(u64, u64)> {
    let (_, rest) = data.split_once("wrote [")?;
    let (range, _) = rest.split_once(')')?;
    let (a, b) = range.split_once(", ")?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

/// Rule 2 of [`mask_user_ids`] over one line's data, or `None` when it is not a dump row.
pub(super) fn mask_row(data: &str, extent: Option<(u64, u64)>) -> Option<String> {
    let lead = data.len() - data.trim_start().len();
    let (offset, rest) = data[lead..].split_once(": ")?;
    if offset.len() != 4 || !offset.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let base = u64::from_str_radix(offset, 16).ok()?;
    // Each byte of the row: where it is in `data`, its offset in the buffer, and its value. A group
    // already masked stands for four bytes.
    let mut bytes: Vec<(usize, u64, u8)> = Vec::new();
    let (mut at, mut index) = (lead + offset.len() + 2, base);
    for word in rest.trim_end_matches(['\n', '\r']).split(' ') {
        if word.len() == 2 {
            bytes.push((at, index, hex8(word)?));
            index += 1;
        } else if word == USER_TOKEN {
            index += 4;
        } else if !word.is_empty() {
            return None;
        }
        at += word.len() + 1;
    }
    let mut out = String::new();
    let mut copied = 0;
    let mut i = 0;
    while i + 4 <= bytes.len() {
        let group = &bytes[i..i + 4];
        let (from, first) = (group[0].0, group[0].1);
        let whole = first % 4 == 0 && group[3].1 == first + 3;
        if !whole {
            i += 1;
            continue;
        }
        let values = [group[0].2, group[1].2, group[2].2, group[3].2];
        let inside = extent.is_none_or(|(a, b)| first >= a && first + 4 <= b);
        let empty = [[0xff; 4], [FILL_A; 4], [0x55; 4]].contains(&values);
        if inside && !empty {
            out.push_str(&data[copied..from]);
            out.push_str(USER_TOKEN);
            copied = group[3].0 + 2;
        }
        i += 4;
    }
    out.push_str(&data[copied..]);
    Some(out)
}

/// A run's klog as the cut makes it from a raw capture: [`extract`], [`extract_marked`] where the
/// record has a mark of its own, or [`extract_untagged`] for a run on a PS5, then [`mask_user_ids`] with the list tags of the run's record.
pub fn cut(raw: &str, first: usize, last: usize, record: &Value) -> String {
    let lines = match record["mark"].as_str() {
        mark if record["platform"] == "ps5" => extract_untagged(raw, first, last, mark),
        None => extract(raw, first, last),
        Some(mark) => extract_marked(raw, first, last, mark),
    };
    mask_user_ids(&lines, &user_id_tags(record))
}

/// The lines `first..=last` (1-based) of a raw capture that a program whose tags begin with `mark`
/// printed, and its stamp, as it printed them (atl-107.119). Two things are dropped, both in front of
/// the program's own text: the time the recorder wrote, and the klog's tag `<118>`. Nothing after
/// them is. A line that has the mark behind anything else is kept whole, so a klog that leaves it
/// out is not this cut, and one that keeps it does not parse.
pub fn extract_marked(raw: &str, first: usize, last: usize, mark: &str) -> String {
    let own = format!("{KLOG_TAG}{mark}");
    let mut out = String::new();
    for (i, line) in raw.lines().enumerate() {
        if !(first..=last).contains(&(i + 1)) || !(line.contains(&own) || line.contains(STAMP)) {
            continue;
        }
        let printed = after_time(line)
            .and_then(|l| l.strip_prefix(KLOG_TAG))
            .filter(|l| l.starts_with(mark) || l.starts_with("stamp "));
        out.push_str(printed.unwrap_or(line));
        out.push('\n');
    }
    out
}

/// The lines `first..=last` (1-based) of a PS5's raw capture that carry the harness's mark, or the
/// program's own `mark`, as the program printed them (atl-107.120). A PS5's log puts no tag before a program's line, so a line is
/// the program's where it begins with the mark, a run's marker or the stamp, after the time the
/// recorder wrote, and that time is what is dropped. Every other line is left out, whatever it holds
/// further on: on a PS5 the tag `<118>` stands before the lines of other processes, and those are
/// private.
pub fn extract_untagged(raw: &str, first: usize, last: usize, mark: Option<&str>) -> String {
    let mut out = String::new();
    for (i, line) in raw.lines().enumerate() {
        if !(first..=last).contains(&(i + 1)) {
            continue;
        }
        let printed = after_time(line).unwrap_or(line);
        let own = match mark {
            Some(mark) => vec![mark, "stamp "],
            None => vec![UNTAGGED_MARK, "run.", "stamp "],
        };
        if own.iter().any(|m| printed.starts_with(m)) {
            out.push_str(printed);
            out.push('\n');
        }
    }
    out
}

/// `line` after the recorder's time and its one space: `08:00:01` or `08:00:01.000`.
fn after_time(line: &str) -> Option<&str> {
    let (time, rest) = line.split_once(' ')?;
    let shape: String = time
        .chars()
        .map(|c| if c.is_ascii_digit() { '0' } else { c })
        .collect();
    ["00:00:00", "00:00:00.000"]
        .contains(&shape.as_str())
        .then_some(rest)
}

/// The lines `first..=last` (1-based) of a raw capture that carry the harness's mark: what a run's
/// klog is, by definition, and what `--raw` checks it against.
pub fn extract(raw: &str, first: usize, last: usize) -> String {
    let mut out = String::new();
    for line in raw
        .lines()
        .enumerate()
        .filter(|(i, _)| (first..=last).contains(&(i + 1)))
        .map(|(_, l)| l)
        .filter(|l| l.contains(MARK) || l.contains(STAMP) || l.contains(RUN_MARK))
    {
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// Whether `nonce` is one a build could have drawn (ps4-abi's `run::fresh_nonce`): sixteen
/// lower-case hex digits.
pub fn is_nonce(nonce: &str) -> bool {
    nonce.len() == 16
        && nonce
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
