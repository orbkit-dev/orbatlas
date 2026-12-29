// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! atl-107.76: a jump table decomp read past its end, and what it is told of it.
//!
//! decomp sizes a table by the compare that guards it, which it must match with the index. Its rule
//! `subzext` writes an index `movzx eax, bl` after a shift as a mask of the shifted register, while
//! the byte compared stays a byte of the register before the shift, and the two are no longer seen to
//! be one value: the table is read to 256 entries, the next function's among them, cut at the first
//! that leads nowhere. ⚠ decomp's warning over such a cut, or over a switch variable it found none
//! of, says nothing wrong of the cases: only what the reading holds does ([`Tables::wrong`]), and a
//! function whose reading holds nothing wrong is sent nothing. One that does, or that decomp refuses
//! because such a table leads to bytes the image does not have, is tried:
//!
//! 1. without that rule, for this function alone: decomp then ends the table by the compare;
//! 2. where that leaves something wrong, or takes something of the function away, with the entries
//!    the instructions give its tables ([`crate::tables`]), or, where no table is read there, with the
//!    jump as a call; a table of other functions is a call through it from the start.
//!
//! The one that shows most of the function stands, of two alike the one that leaves the least wrong,
//! and the first reading where neither leaves less wrong than it. A table is told only so that each of
//! its values keeps its case ([`told`]). The C says what is not certain of it, and what of the function
//! it does not show.

use super::*;
use crate::tables::{End, Table};

/// What a function's reading is told of its jumps.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Fix {
    /// Read without decomp's rule `subzext`.
    pub(super) rule: bool,
    /// Per jump, the command that says where it leads.
    pub(super) jumps: BTreeMap<u64, String>,
    /// What the C says of it.
    pub(super) said: Vec<String>,
    /// Whether a table was told with a case it does not have ([`told`]).
    pub(super) more: bool,
}

impl Fix {
    /// Whether decomp is told anything.
    pub(super) fn tells(&self) -> bool {
        self.rule || !self.jumps.is_empty()
    }

    /// Nothing told: the first reading stands, with `wrong` in it by the jumps `blamed`.
    pub(super) fn kept(tables: &Tables, wrong: &Wrong, blamed: &[(u64, Option<Table>)]) -> Fix {
        let read_on = blamed.iter().filter_map(|(at, t)| Some((*at, t.as_ref()?)));
        // A table told entry by entry that left it no better is not why.
        let untold = read_on.filter(|(_, t)| told(t).is_none_or(|to| to.len() > t.targets.len()));
        let mut said: Vec<String> = untold
            .filter(|(_, t)| tables.runs_on(t, wrong))
            .map(|(at, t)| over_read(at, t))
            .collect();
        if said.is_empty() {
            said.extend(wrong.foreign.first().map(|first| {
                format!(
                    "this C shows code from outside the function, the first at {first:#x}: what decomp \
                     was told of its jumps left it no better"
                )
            }));
        }
        Fix {
            said,
            ..Fix::default()
        }
    }

    /// Each of `jumps` told where it leads, but a table decomp would not keep every entry of.
    fn entries(jumps: &[(u64, Option<Table>)]) -> Fix {
        let mut out = Fix::default();
        for (at, table) in jumps {
            let (command, said) = match table {
                Some(t) if t.calls => (as_call(*at), None),
                Some(t) => match told(t) {
                    Some(to) => {
                        out.more |= to.len() > t.targets.len();
                        let (command, said) = ended(*at, t, &to);
                        (command, Some(said))
                    }
                    None => {
                        out.said.push(over_read(*at, t));
                        continue;
                    }
                },
                None => (as_call(*at), Some(unknown(*at))),
            };
            out.jumps.insert(*at, command);
            out.said.extend(said);
        }
        out
    }
}

/// The addresses decomp is told for the table `t`, so that each entry keeps its case. It follows the
/// table only until it has met each address it was told of, and what the last entries lead to may be
/// met before them: their values would then go wherever its `default` goes, or out of the `switch`. It
/// is told one address more then, which the words after the table hold first ([`Table::after`]): the
/// one case that is not the table's. `None` where there is none, or where an address repeats so often
/// that decomp gives up.
fn told(t: &Table) -> Option<Vec<u64>> {
    let mut to = t.targets.clone();
    let distinct: BTreeSet<&u64> = t.targets.iter().collect();
    let (last, before) = t.targets.split_last()?;
    if before.contains(last) {
        to.push(t.after?.1);
    }
    (to.len() <= distinct.len() + REPEATED).then_some(to)
}

/// How many more entries than addresses decomp follows a told table for (`trialNorm`).
const REPEATED: usize = 100;

/// `RuleSubZext` off or on in both readings decomp makes: the one that sizes the tables, and the
/// one that gives the C. The current action is the C's again after either.
pub(super) fn rule(on: bool) -> [String; 4] {
    let toggle = format!(
        "option togglerule subzext {}",
        if on { "on" } else { "off" }
    );
    [
        "option setaction jumptable".into(),
        toggle.clone(),
        "option setaction decompile".into(),
        toggle,
    ]
}

/// A function's flow with something told: what is wrong of it, what it no longer has, and what was
/// told.
struct Tried {
    wrong: Wrong,
    lost: BTreeSet<u64>,
    fix: Fix,
}

impl Tried {
    /// How bad it is, the lowest best. What is lost of a function whose tables are all read is where
    /// some of their values lead: they would go elsewhere in the C, which is worse than a case too many.
    /// With a jump `unread` it may be no more than what the jump, shown as a call, leads to.
    fn rank(&self, unread: bool) -> (usize, usize) {
        match unread {
            true => (self.wrong.count, self.lost.len()),
            false => (self.lost.len(), self.wrong.count),
        }
    }
}

impl Session {
    /// Settles what the function at `address` named `name`, whose reading holds `seen` and something
    /// wrong, is told of its jumps, once: `None` where decomp refused it. The process is `dirty` where
    /// it was told what does not stand, or could not be asked.
    pub(super) fn settle(
        &mut self,
        tables: &Tables,
        address: u64,
        name: &str,
        seen: Option<&BTreeSet<u64>>,
        budget: Duration,
    ) {
        let fix = self.best(tables, address, name, seen, budget);
        self.dirty |= fix.is_err();
        self.fixes.insert(address, fix.unwrap_or_default());
    }

    fn best(
        &mut self,
        tables: &Tables,
        address: u64,
        name: &str,
        read: Option<&BTreeSet<u64>>,
        budget: Duration,
    ) -> Result<Fix, Failure> {
        // What decomp simplified away is in the flow alone, and so is all of a function it refused after
        // its flow.
        let flow = self.flow(name, None, budget)?.map(|f| f.ops);
        let read = read.or(flow.as_ref());
        let mut seen = read.cloned().unwrap_or_default();
        seen.extend(flow.iter().flatten());
        let wrong = tables.wrong(address, &seen);
        let mut jumps = tables.jumps(address, &seen).to_vec();
        jumps.retain(|(at, _)| read.is_none() || seen.contains(at));
        let blamed = tables.blamed(&jumps, &wrong);
        // Its whole flow shows nothing wrong, or no jump of it is why.
        if jumps.is_empty() || (read.is_some() && blamed.is_empty()) {
            return Ok(Fix::default());
        }
        let mut tries = Vec::new();
        if read.is_none()
            || !blamed
                .iter()
                .all(|(_, t)| t.as_ref().is_some_and(|t| t.calls))
        {
            tries.push(Fix {
                rule: true,
                ..Fix::default()
            });
        }
        let entries = Fix::entries(&blamed);
        if entries.tells() {
            tries.push(entries);
        }
        let unread = blamed.iter().any(|(_, t)| t.is_none());
        let mut best: Option<Tried> = None;
        let mut told = false;
        for fix in tries {
            told |= !fix.jumps.is_empty();
            let Some(flow) = self.flow(name, Some(&fix), budget)? else {
                continue;
            };
            let now = Tried {
                wrong: tables.wrong(address, &flow.ops),
                lost: tables.lost(address, &seen, &flow.ops),
                fix,
            };
            let better = now.wrong.is_empty() || now.wrong.less_than(&wrong);
            if better
                && best
                    .as_ref()
                    .is_none_or(|b| now.rank(unread) < b.rank(unread))
            {
                let done = now.rank(unread) == (0, 0);
                best = Some(now);
                if done {
                    break;
                }
            }
        }
        // decomp keeps the entries it was given as long as it keeps the function.
        self.dirty |= told && best.as_ref().is_none_or(|b| b.fix.jumps.is_empty());
        Ok(match best {
            Some(mut best) => {
                if let Some(first) = best.lost.first() {
                    best.fix.said.push(format!(
                        "this C does not show {} instructions of the function itself, the first at \
                         {first:#x}, that decomp showed when it read the table past its end",
                        best.lost.len()
                    ));
                }
                best.fix
            }
            None if read.is_some() => Fix::kept(tables, &wrong, &blamed),
            None => Fix::default(),
        })
    }
}

/// The jump at `at` as a call, after which the function returns.
fn as_call(at: u64) -> String {
    format!("override flow r{at:#x} callreturn")
}

/// What the C says of a jump no table is read for.
fn unknown(at: u64) -> String {
    format!(
        "where the jump at {at:#x} leads is not known: decomp took for its cases what is not the \
         function's, so none is shown and the jump is shown as a call"
    )
}

/// What the C says of a table decomp read too far where the first reading stands.
fn over_read(at: u64, t: &Table) -> String {
    let n = t.targets.len();
    format!(
        "the table of the jump at {at:#x} has no more than {n} entries of the function: the cases from {n} \
         on are read from what follows it, and are none of the function's"
    )
}

/// The command that gives the jump at `at` the addresses `to` for the table `t` ([`told`]), and what
/// the C says of it.
fn ended(at: u64, t: &Table, to: &[u64]) -> (String, String) {
    let entries: Vec<String> = to.iter().map(|t| format!("r{t:#x}")).collect();
    let command = format!("override jumptable r{at:#x} table {}", entries.join(" "));
    let n = t.targets.len();
    let mut said = match t.end {
        End::Compare(by) => format!(
            "the jump at {at:#x} has {n} cases, by the compare at {by:#x}, and decomp was \
             given them"
        ),
        End::Mask(by) => format!(
            "the index of the jump at {at:#x} is lower than {n} after {by:#x}, and decomp was given the \
             {n} entries up to there, which all lead into the function; its table may be shorter"
        ),
        End::Extent => format!(
            "where the table of the jump at {at:#x} ends is not known: the {n} entries before the \
             first that leaves the function, before the next table or as far as decomp reads one are \
             shown, and the last of them may not be its own"
        ),
    };
    if let (true, Some((i, to))) = (to.len() > n, t.after) {
        said.push_str(&format!(
            "; its cases from {n} to {i} are none of the table's: decomp keeps the last entries only with \
             the word at {i}, which leads to {to:#x}"
        ));
    }
    (command, said)
}

/// Tells the function the command `load` loaded last, at `address`, what `fix` says of its jumps,
/// its flow followed anew. decomp keeps it as long as it keeps the function: a jump it was told of
/// already is refused, which leaves it as it was told and no function loaded.
pub(super) fn tell_jumps(
    p: &mut Process,
    load: &str,
    address: u64,
    fix: &Fix,
    deadline: Deadline,
) -> Result<(), Failure> {
    if fix.jumps.is_empty() {
        return Ok(());
    }
    kept_symbols(p, address, deadline)?;
    for command in fix.jumps.values() {
        let out = p.run(command, deadline)?;
        if out.contains("existing jumptable") {
            check(load, p.run(load, deadline)?)?;
        } else {
            check(command, out)?;
        }
    }
    Ok(())
}

/// `text` as a comment line above the C.
pub(super) fn head(text: String) -> [Token; 2] {
    let token = |kind, text| Token {
        kind,
        text,
        varref: None,
        op: None,
        address: None,
        field: None,
        taken: None,
    };
    [
        token(TokenKind::Comment, text),
        token(TokenKind::Break, "\n".into()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(end: End, targets: &[u64], after: Option<(usize, u64)>) -> Table {
        Table {
            at: 0x900,
            width: 4,
            end,
            targets: targets.to_vec(),
            beyond: Vec::new(),
            after,
            calls: false,
        }
    }

    /// A case too many is better than an entry that is gone, but not where a jump is not read.
    #[test]
    fn an_entry_gone_is_worse_than_a_case_too_many() {
        let tried = |count, lost: &[u64]| Tried {
            wrong: Wrong {
                count,
                ..Wrong::default()
            },
            lost: lost.iter().copied().collect(),
            fix: Fix::default(),
        };
        let (more, gone) = (tried(9, &[]), tried(0, &[0x110]));
        assert!(more.rank(false) < gone.rank(false));
        assert!(gone.rank(true) < more.rank(true));
    }

    /// What the C says of a table names what its end rests on, and the case it does not have where decomp
    /// is told one more to keep the last entries. The controls: none more where the last entry is
    /// new, and no command where there is none to tell.
    #[test]
    fn a_told_table_keeps_its_last_entries_and_says_what_ends_it() {
        let one = |t: Table| Fix::entries(&[(0x100, Some(t))]);
        let compare = End::Compare(0x80);
        let fix = one(table(compare, &[0x110, 0x120, 0x110], Some((4, 0x700))));
        assert_eq!(
            "override jumptable r0x100 table r0x110 r0x120 r0x110 r0x700",
            fix.jumps[&0x100]
        );
        let said = &fix.said[0];
        assert!(said.contains("3 cases, by the compare at 0x80"), "{said}");
        assert!(said.contains("from 3 to 4") && fix.more, "{said}");
        let fix = one(table(
            End::Mask(0x84),
            &[0x110, 0x110, 0x120],
            Some((3, 0x700)),
        ));
        assert_eq!(
            "override jumptable r0x100 table r0x110 r0x110 r0x120",
            fix.jumps[&0x100]
        );
        let said = &fix.said[0];
        assert!(
            said.contains("0x84") && said.contains("may be shorter"),
            "{said}"
        );
        assert!(!said.contains("none of the table's") && !fix.more, "{said}");
        let mut often = vec![0x110; 102];
        often.push(0x120);
        for t in [
            table(compare, &[0x110, 0x110], None),
            table(compare, &often, None),
        ] {
            let n = t.targets.len();
            let fix = one(t);
            assert!(!fix.tells(), "{fix:?}");
            let said = &fix.said[0];
            assert!(said.contains(&format!("the cases from {n} on")), "{said}");
        }
        let fix = Fix::entries(&[(0x100, None)]);
        assert_eq!("override flow r0x100 callreturn", fix.jumps[&0x100]);
        assert!(fix.said[0].contains("is not known"), "{fix:?}");
    }
}
