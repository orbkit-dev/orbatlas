//! Which variable of the current C a saved `variable:` reason is of (atl-107.77). The decompiler
//! numbers its variables again whenever the C changes, so a reason goes by the fingerprint saved
//! with it and never by its name alone. This is the one place that pairs the two: every reader of
//! such a reason asks it.
//!
//! The reasons of a function are grouped by fingerprint, and so are the open variables of its C. A
//! group of one size on both sides is paired in the order of the numbers. Any other group is stale
//! as a whole: which of its variables came or went is not known, so none of its reasons applies.
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use atlas_api::ReadingOpenStatus as Status;
use atlas_format::conventions::address;
use serde_json::Value;

use super::reading_open::Fingerprint;

pub(crate) const VARIABLE: &str = "variable:";

/// The order of the decompiler's numbers: `uVar9` before `uVar10`, digits compared as numbers.
fn by_number(a: &str, b: &str) -> Ordering {
    /// The leading run of digits, or of anything else, and the rest.
    fn run(s: &str) -> (bool, &str, &str) {
        let digits = s.starts_with(|c: char| c.is_ascii_digit());
        let end = s
            .find(|c: char| c.is_ascii_digit() != digits)
            .unwrap_or(s.len());
        (digits, &s[..end], &s[end..])
    }
    let (mut x, mut y) = (a, b);
    while !x.is_empty() && !y.is_empty() {
        let ((x_digits, p, rest_x), (y_digits, q, rest_y)) = (run(x), run(y));
        let order = if x_digits && y_digits {
            let (p, q) = (p.trim_start_matches('0'), q.trim_start_matches('0'));
            p.len().cmp(&q.len()).then_with(|| p.cmp(q))
        } else {
            p.cmp(q)
        };
        if order.is_ne() {
            return order;
        }
        (x, y) = (rest_x, rest_y);
    }
    // `0x8` and `0x08` are two names: the order is total.
    x.len().cmp(&y.len()).then_with(|| a.cmp(b))
}

/// The keys of `before` and `after` paired within each fingerprint both have equally often, in the
/// order of their numbers. A group of another size gives no pair.
fn pairs<'a>(
    before: impl IntoIterator<Item = (&'a str, Fingerprint)>,
    after: impl IntoIterator<Item = (&'a str, Fingerprint)>,
) -> Vec<(&'a str, &'a str)> {
    let mut groups = BTreeMap::<Fingerprint, [Vec<&str>; 2]>::new();
    for (key, print) in before {
        groups.entry(print).or_default()[0].push(key);
    }
    for (key, print) in after {
        groups.entry(print).or_default()[1].push(key);
    }
    let mut out = Vec::new();
    for [mut before, mut after] in groups.into_values() {
        if before.len() == after.len() {
            before.sort_by(|a, b| by_number(a, b));
            after.sort_by(|a, b| by_number(a, b));
            out.extend(before.into_iter().zip(after));
        }
    }
    out
}

/// Which variable reasons of a file `before` and of the same file `after` are one reason, by their
/// places (atl-107.77): a review has no C, so the two files are paired as a file and its C are. A
/// reason kept as it was is itself. The others of a group are paired in order where they are equally
/// many; where they are not, one kept but for its name is the same reason renamed, and the rest are
/// left to their keys.
pub(crate) fn same_reasons(before: &[Value], after: &[Value]) -> Vec<(usize, usize)> {
    type Groups<'v> = BTreeMap<(u64, Fingerprint), [Vec<(&'v str, usize)>; 2]>;
    let mut groups = Groups::new();
    for (side, entries) in [before, after].into_iter().enumerate() {
        for (i, e) in entries.iter().enumerate() {
            let function = e["function"].as_str().and_then(address);
            let key = e["item"].as_str().filter(|k| k.starts_with(VARIABLE));
            let print = Fingerprint::read(&e["fingerprint"]).filter(Fingerprint::tells);
            if let (Some(function), Some(key), Some(print)) = (function, key, print) {
                groups.entry((function, print)).or_default()[side].push((key, i));
            }
        }
    }
    let but_for_its_name = |i: usize, j: usize| {
        let (mut old, mut new) = (before[i].clone(), after[j].clone());
        old["item"] = Value::Null;
        new["item"] = Value::Null;
        old == new
    };
    let mut out = Vec::new();
    for [mut old, mut new] in groups.into_values() {
        for side in [&mut old, &mut new] {
            side.sort_by(|a, b| by_number(a.0, b.0));
        }
        for named_too in [true, false] {
            // What nobody touched is out of the way first.
            if !named_too && old.len() == new.len() {
                out.extend(old.iter().zip(&new).map(|(a, b)| (a.1, b.1)));
                break;
            }
            old.retain(|(key, i)| {
                let same = new
                    .iter()
                    .position(|(k, j)| (!named_too || k == key) && but_for_its_name(*i, *j));
                if let Some(at) = same {
                    out.push((*i, new.remove(at).1));
                }
                same.is_none()
            });
        }
    }
    out
}

/// A variable of the current C its reading lists.
pub(super) struct Current {
    /// Whether it still needs a choice.
    pub open: bool,
    pub print: Fingerprint,
}

/// One saved reason of a variable.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Saved {
    /// Its key in the file.
    key: String,
    /// The key of the variable it is of, or why that is not known.
    of: Result<String, Status>,
}

/// The saved variable reasons of one function and what each is of.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Variables(Vec<Saved>);

impl Variables {
    /// `entries`' reasons of `function` paired with `current`, the variables its C has now. A
    /// settled variable takes no reason, so it counts only where it has kept one of its own.
    /// A fingerprint that tells nothing is no evidence of a variable of another name: such a reason
    /// is of the variable that has its name, where the C tells nothing of that one either.
    pub(super) fn paired(
        entries: &[Value],
        function: u64,
        current: &BTreeMap<String, Current>,
    ) -> Variables {
        let saved: Vec<(&str, Option<Fingerprint>)> = entries
            .iter()
            .filter(|e| e["function"].as_str().and_then(address) == Some(function))
            .filter(|e| e["reason"].is_string())
            .filter_map(|e| {
                let key = e["item"].as_str().filter(|k| k.starts_with(VARIABLE))?;
                Some((key, Fingerprint::read(&e["fingerprint"])))
            })
            .collect();
        let of: BTreeMap<&str, &str> = pairs(
            saved
                .iter()
                .filter_map(|(key, print)| Some((*key, print.clone()?)))
                .filter(|(_, print)| print.tells()),
            current
                .iter()
                .filter(|(_, v)| v.print.tells())
                .filter(|(key, v)| {
                    let own = |(k, print): &(&str, _)| k == key && *print == Some(v.print.clone());
                    v.open || saved.iter().any(own)
                })
                .map(|(key, v)| (key.as_str(), v.print.clone())),
        )
        .into_iter()
        .collect();
        Variables(
            saved
                .iter()
                .map(|(key, print)| Saved {
                    key: key.to_string(),
                    of: match (of.get(key), current.get(*key)) {
                        (Some(now), _) => Ok(now.to_string()),
                        (None, Some(v)) if !v.print.tells() && print.as_ref() == Some(&v.print) => {
                            Ok(key.to_string())
                        }
                        _ if !current.contains_key(*key) => Err(Status::Orphan),
                        _ if print.is_none() => Err(Status::Unverified),
                        _ => Err(Status::Moved),
                    },
                })
                .collect(),
        )
    }

    /// The key of the variable the reason saved under `key` is of, or why that is not known;
    /// nothing where no reason is saved under it.
    pub(super) fn of(&self, key: &str) -> Option<&Result<String, Status>> {
        self.0.iter().find(|s| s.key == key).map(|s| &s.of)
    }

    /// Whether the reading shows a reason, applied or stale, under `key`.
    pub(super) fn shows(&self, key: &str) -> bool {
        self.0
            .iter()
            .any(|s| s.of.as_ref().map_or(&s.key, |now| now) == key)
    }

    /// Whether the reason saved under `key` has to be removed before a new one is given for it.
    pub(super) fn is_stale(&self, key: &str) -> bool {
        matches!(self.of(key), Some(Err(Status::Moved | Status::Orphan)))
    }

    /// Whether `key` is still the file's name of the reason of another variable, whose own name a
    /// stale reason holds.
    pub(super) fn is_held(&self, key: &str) -> bool {
        matches!(self.of(key), Some(Ok(now)) if now != key)
    }

    /// Give every followed reason its variable's name, and say which were given one: the old key
    /// and the new. A name that a stale reason holds is not free, nor is then the name of the
    /// reason that waits for it.
    pub(super) fn rename(&mut self) -> Vec<(String, String)> {
        let mut moving: BTreeSet<usize> = (0..self.0.len())
            .filter(|i| matches!(&self.0[*i].of, Ok(now) if *now != self.0[*i].key))
            .collect();
        while let Some(held) = moving.iter().copied().find(|i| {
            let mut stay = (0..self.0.len()).filter(|j| !moving.contains(j));
            stay.any(|j| self.0[*i].of.as_ref() == Ok(&self.0[j].key))
        }) {
            moving.remove(&held);
        }
        let mut out = Vec::new();
        for i in moving {
            let saved = &mut self.0[i];
            let now = saved.of.clone().expect("a followed reason");
            out.push((std::mem::replace(&mut saved.key, now.clone()), now));
        }
        out
    }

    /// The file's keys of the entries that go when a new reason is written for the variable `key`:
    /// the one under that name and the variable's own, which can wait under an older one.
    pub(super) fn replaced(&self, key: &str) -> Vec<String> {
        let goes = |s: &&Saved| match &s.of {
            Ok(now) => now == key,
            Err(_) => s.key == key,
        };
        let keys = self.0.iter().filter(goes).map(|s| s.key.clone());
        keys.collect()
    }

    /// The file's key of the entry that a removal under `key` takes away: the stale one shown there,
    /// else the variable's own. Never one that is another variable's, whatever its name.
    pub(super) fn removed(&self, key: &str) -> Option<String> {
        let mut keys = self.replaced(key);
        let stale = keys.iter().position(|k| matches!(self.of(k), Some(Err(_))));
        (!keys.is_empty()).then(|| keys.swap_remove(stale.unwrap_or(0)))
    }

    /// The entry under `key` in the file is gone.
    pub(super) fn drop_entry(&mut self, key: &str) {
        self.0.retain(|s| s.key != key);
    }

    /// A reason for the variable `key` was written under its name.
    pub(super) fn given(&mut self, key: &str) {
        self.0.push(Saved {
            key: key.into(),
            of: Ok(key.into()),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A reason of the function at 0x10 for `name`, saved with the fingerprint `at`, if with any.
    fn reason(name: &str, at: Option<u64>, text: &str) -> Value {
        let mut entry = json!({"function":"0x10","item":format!("{VARIABLE}{name}"),"reason":text});
        if let Some(at) = at {
            entry["fingerprint"] = print(at).value();
        }
        entry
    }

    fn print(at: u64) -> Fingerprint {
        Fingerprint::read(&json!({"type":"int","first_use":format!("{at:#x}")})).unwrap()
    }

    fn c(variables: &[(&str, u64)]) -> BTreeMap<String, Current> {
        let one = |(name, at): &(&str, u64)| {
            let print = print(*at);
            (format!("{VARIABLE}{name}"), Current { open: true, print })
        };
        variables.iter().map(one).collect()
    }

    /// Each reason's name in the file and what it is of, in the file's order.
    fn of(entries: &[Value], current: &BTreeMap<String, Current>) -> Vec<Result<String, Status>> {
        let found = Variables::paired(entries, 0x10, current);
        let bare = |s: &Saved| {
            s.of.clone()
                .map(|k| k.trim_start_matches(VARIABLE).to_string())
        };
        found.0.iter().map(bare).collect()
    }

    fn at(name: &str) -> Result<String, Status> {
        Ok(name.into())
    }

    const MOVED: Result<String, Status> = Err(Status::Moved);
    const ORPHAN: Result<String, Status> = Err(Status::Orphan);

    #[test]
    fn a_group_shifted_by_one_is_followed_and_never_lands_on_its_neighbour() {
        let saved = [
            reason("uVar8", Some(0x20), "first"),
            reason("uVar9", Some(0x20), "second"),
            reason("uVar10", Some(0x20), "third"),
            reason("iVar1", Some(0x30), "alone"),
        ];
        let same = c(&[
            ("uVar8", 0x20),
            ("uVar9", 0x20),
            ("uVar10", 0x20),
            ("iVar1", 0x30),
        ]);
        assert_eq!(
            of(&saved, &same),
            [at("uVar8"), at("uVar9"), at("uVar10"), at("iVar1")]
        );
        // Two of the names now name a neighbour of the same type and first use.
        let shifted = c(&[
            ("uVar9", 0x20),
            ("uVar10", 0x20),
            ("uVar11", 0x20),
            ("iVar2", 0x30),
        ]);
        assert_eq!(
            of(&saved, &shifted),
            [at("uVar9"), at("uVar10"), at("uVar11"), at("iVar2")]
        );
        // Control: by name and fingerprint alone, two of them land there and nothing says so.
        let by_name = |e: &&Value| {
            let there = shifted.get(e["item"].as_str().unwrap());
            there.is_some_and(|v| Some(v.print.clone()) == Fingerprint::read(&e["fingerprint"]))
        };
        assert_eq!(saved.iter().filter(by_name).count(), 2);
        // Control: another function's reasons are none of this one's, nor count in its groups.
        let mut other = saved.to_vec();
        other[0]["function"] = json!("0x11");
        assert_eq!(of(&other, &shifted), [MOVED, MOVED, at("iVar2")]);
    }

    #[test]
    fn a_group_that_lost_or_gained_a_member_is_stale_as_a_whole() {
        let saved = [
            reason("uVar1", Some(0x20), "first"),
            reason("uVar2", Some(0x20), "second"),
            reason("uVar5", Some(0x30), "alone"),
        ];
        let lost = c(&[("uVar1", 0x20), ("uVar5", 0x30)]);
        assert_eq!(of(&saved, &lost), [MOVED, ORPHAN, at("uVar5")]);
        let gained = c(&[
            ("uVar1", 0x20),
            ("uVar2", 0x20),
            ("uVar3", 0x20),
            ("uVar4", 0x30),
        ]);
        assert_eq!(of(&saved, &gained), [MOVED, MOVED, at("uVar4")]);
        // A settled variable takes no reason, so it is none of the group unless it kept its own.
        let mut settled = gained;
        settled.get_mut("variable:uVar3").unwrap().open = false;
        assert_eq!(
            of(&saved, &settled),
            [at("uVar1"), at("uVar2"), at("uVar4")]
        );
        settled.get_mut("variable:uVar2").unwrap().open = false;
        assert_eq!(
            of(&saved, &settled),
            [at("uVar1"), at("uVar2"), at("uVar4")]
        );
    }

    #[test]
    fn a_missing_fingerprint_is_followed_nowhere() {
        let saved = [
            reason("uVar1", None, "legacy"),
            reason("uVar2", None, "legacy"),
            reason("uVar3", Some(0x20), "bound"),
        ];
        let now = c(&[("uVar2", 0x20)]);
        assert_eq!(
            of(&saved, &now),
            [ORPHAN, Err(Status::Unverified), at("uVar2")]
        );
        // Control: with the fingerprint the first is one of the group, which is then too large.
        let mut bound = saved.clone();
        bound[0]["fingerprint"] = print(0x20).value();
        assert_eq!(of(&bound, &now), [ORPHAN, Err(Status::Unverified), ORPHAN]);
    }

    /// The names of a chain are all given at once; a name that a stale reason holds is given once
    /// that reason is gone, and until then nothing that waits for it moves.
    #[test]
    fn an_old_key_that_names_another_variable_now_waits_for_the_stale_reason_there() {
        let key = |name: &str| format!("{VARIABLE}{name}");
        let saved = [
            reason("uVar1", Some(0x20), "first"),
            reason("uVar2", Some(0x30), "second"),
            reason("uVar3", Some(0x40), "gone"),
            reason("iVar1", Some(0x50), "apart"),
        ];
        let now = c(&[
            ("uVar1", 0x10),
            ("uVar2", 0x20),
            ("uVar3", 0x30),
            ("iVar2", 0x50),
        ]);
        assert_eq!(
            of(&saved, &now),
            [at("uVar2"), at("uVar3"), MOVED, at("iVar2")]
        );
        let mut variables = Variables::paired(&saved, 0x10, &now);
        assert_eq!(variables.rename(), [(key("iVar1"), key("iVar2"))]);
        assert!(variables.is_held(&key("uVar1")) && variables.is_held(&key("uVar2")));
        assert!(variables.is_stale(&key("uVar3")) && !variables.is_held(&key("uVar3")));
        assert!(!variables.shows(&key("uVar1")) && variables.shows(&key("uVar2")));
        // A removal under a name takes what the reading shows there: here the stale reason, and
        // never the one that waits for that name or that only has it in the file.
        assert_eq!(variables.removed(&key("uVar3")), Some(key("uVar3")));
        assert_eq!(variables.removed(&key("uVar2")), Some(key("uVar1")));
        assert_eq!(variables.removed(&key("uVar1")), None);
        variables.drop_entry(&key("uVar3"));
        assert_eq!(
            variables.rename(),
            [(key("uVar1"), key("uVar2")), (key("uVar2"), key("uVar3"))]
        );
        assert!(!variables.is_held(&key("uVar1")) && !variables.shows(&key("uVar1")));
        // Control: nothing is left to rename.
        assert!(variables.rename().is_empty());
        assert_eq!(variables.removed(&key("uVar3")), Some(key("uVar3")));
    }

    /// A reason with no fingerprint has the name of a variable whose own reason waits under an
    /// older one: both go when a new one is written, and a removal takes the first alone.
    #[test]
    fn a_new_reason_replaces_the_one_under_its_name_and_the_variables_own() {
        let key = |name: &str| format!("{VARIABLE}{name}");
        let saved = [
            reason("uVar1", None, "legacy"),
            reason("uVar9", Some(0x20), "own"),
            reason("uVar2", Some(0x30), "apart"),
        ];
        let now = c(&[("uVar1", 0x20), ("uVar2", 0x30)]);
        let variables = Variables::paired(&saved, 0x10, &now);
        assert_eq!(
            of(&saved, &now),
            [Err(Status::Unverified), at("uVar1"), at("uVar2")]
        );
        assert_eq!(
            variables.replaced(&key("uVar1")),
            [key("uVar1"), key("uVar9")]
        );
        assert_eq!(variables.removed(&key("uVar1")), Some(key("uVar1")));
        assert_eq!(variables.replaced(&key("uVar2")), [key("uVar2")]);
    }

    /// A fingerprint that tells nothing leads to no other name, and is out of every group.
    /// Control: with a first use the same reasons are followed.
    #[test]
    fn an_empty_fingerprint_is_followed_nowhere() {
        let empty = |name: &str| {
            let mut entry = reason(name, None, "empty");
            entry["fingerprint"] = json!({});
            entry
        };
        let saved = [empty("stack0x10"), empty("stack0x20")];
        let mut now = c(&[("stack0x20", 0), ("stack0x40", 0)]);
        for variable in now.values_mut() {
            variable.print = Fingerprint::default();
        }
        assert_eq!(of(&saved, &now), [ORPHAN, at("stack0x20")]);
        now.get_mut("variable:stack0x20").unwrap().print = print(0x20);
        assert_eq!(of(&saved, &now), [ORPHAN, MOVED]);
        assert!(same_reasons(&saved[..1], &[empty("stack0x40")]).is_empty());
        let saved = ["stack0x10", "stack0x20"].map(|name| reason(name, Some(0x20), "used"));
        let now = c(&[("stack0x20", 0x20), ("stack0x40", 0x20)]);
        assert_eq!(of(&saved, &now), [at("stack0x20"), at("stack0x40")]);
    }

    #[test]
    fn numbers_are_compared_as_numbers_in_one_total_order() {
        let sorted = [
            "extraout_var",
            "extraout_var_00",
            "param_2",
            "param_10",
            "uVar1",
            "uVar02",
            "uVar2",
            "uVar10",
        ];
        for (i, a) in sorted.iter().enumerate() {
            for (j, b) in sorted.iter().enumerate() {
                assert_eq!(by_number(a, b), i.cmp(&j), "{a} {b}");
            }
        }
    }

    /// Two files say which reasons are one: by the groups where they are equal, by the reason
    /// itself where they are not. Controls: another text, another fingerprint, none at all.
    #[test]
    fn two_files_pair_the_reasons_that_are_one() {
        let before = [
            reason("uVar1", Some(0x20), "first"),
            reason("uVar2", Some(0x20), "second"),
        ];
        let after = [
            reason("uVar3", Some(0x20), "second, edited"),
            reason("uVar2", Some(0x20), "first"),
        ];
        assert_eq!(same_reasons(&before, &after), [(0, 1), (1, 0)]);
        // One gone, one new, and the one that nobody touched between them is itself.
        let kept = [
            reason("uVar2", Some(0x20), "second"),
            reason("uVar3", Some(0x20), "third"),
        ];
        assert_eq!(same_reasons(&before, &kept), [(1, 0), (0, 1)]);
        // The first is gone and the second has its name.
        let one = [reason("uVar1", Some(0x20), "second")];
        assert_eq!(same_reasons(&before, &one), [(1, 0)]);
        // Kept under its own name before anything is called renamed.
        let twice = [
            reason("uVar1", Some(0x20), "same"),
            reason("uVar2", Some(0x20), "same"),
        ];
        assert_eq!(same_reasons(&twice, &twice[1..]), [(1, 0)]);
        for other in [
            reason("uVar1", Some(0x20), "third"),
            reason("uVar1", Some(0x30), "second"),
            reason("uVar1", None, "second"),
        ] {
            assert!(same_reasons(&before, &[other]).is_empty());
        }
    }
}
