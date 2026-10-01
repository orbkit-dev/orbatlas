// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The console's user id, masked in the cut (ps4-abi ABI-167, docs/klog-cut.md).

use super::*;

/// What a user id the harness printed is written as in a cut klog.
pub const USER_TOKEN: &str = "<user>";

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

/// `klog` with every user id the harness printed replaced by [`USER_TOKEN`], by two rules and
/// nothing else (docs/klog-cut.md):
///
/// 1. the decimal number right after the words `user id ` (scePadInit's line). A negative number
///    (-1, no user) is not one, and neither is any other number on the line (a handle, an rc).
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
        let mut line = mask_decimal(line);
        if let Some((tag, data)) = line
            .split_once(MARK)
            .and_then(|(_, body)| body.split_once(' '))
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

/// Rule 1 of [`mask_user_ids`] over one line.
pub(super) fn mask_decimal(line: &str) -> String {
    const WORDS: &str = "user id ";
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(i) = rest.find(WORDS) {
        let after = &rest[i + WORDS.len()..];
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        out.push_str(&rest[..i + WORDS.len()]);
        if digits > 0 {
            out.push_str(USER_TOKEN);
        }
        rest = &after[digits..];
    }
    out.push_str(rest);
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

/// A run's klog as the cut makes it from a raw capture: [`extract`], then [`mask_user_ids`] with the
/// list tags of the run's record.
pub fn cut(raw: &str, first: usize, last: usize, record: &Value) -> String {
    mask_user_ids(&extract(raw, first, last), &user_id_tags(record))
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

/// Lower-case hex, as the run records write it.
pub fn sha256(bytes: &[u8]) -> String {
    atlas_shared::sha256(bytes)
}
