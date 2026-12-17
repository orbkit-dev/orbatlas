// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Two texts compared line by line (ATL-51): the headers, the manual pages and the C before and
//! after a pull request, as the lines that differ with a few around them.

use atlas_api::{DiffKind, DiffLine};

/// At most 262,144 usize cells (2 MiB on 64-bit hosts), after trimming common ends.
const C_CELLS: usize = 262_144;
type Alignment = Vec<(Option<usize>, Option<usize>)>;
pub(crate) const C_ALIGNMENT_FALLBACK: &str = atlas_api::words::REVIEW_ALIGNMENT_FALLBACK;

/// The one bounded C alignment used by firmware comparisons and review.
pub(crate) fn c_rows(before: &[String], after: &[String]) -> Vec<atlas_api::ComparedLine> {
    c_alignment(before, after).0
}

pub(crate) fn c_alignment(
    before: &[String],
    after: &[String],
) -> (Vec<atlas_api::ComparedLine>, bool) {
    c_alignment_with(before, after, C_CELLS, atlas_decomp::compare::align)
}

fn c_alignment_with(
    before: &[String],
    after: &[String],
    budget: usize,
    align: impl FnOnce(&[String], &[String]) -> Alignment,
) -> (Vec<atlas_api::ComparedLine>, bool) {
    let row = |i: Option<usize>, j: Option<usize>| atlas_api::ComparedLine {
        here: i.map(|i| before[i].clone()),
        there: j.map(|j| after[j].clone()),
        differs: i.is_none() || j.is_none(),
    };
    // Avoid even normalization for identical bodies.
    if before == after {
        return (
            (0..before.len()).map(|i| row(Some(i), Some(i))).collect(),
            false,
        );
    }
    let normalized = |lines: &[String]| {
        lines
            .iter()
            .map(|l| atlas_decomp::compare::normalized_c(l))
            .collect::<Vec<_>>()
    };
    let (b, a) = (normalized(before), normalized(after));
    let prefix = b.iter().zip(&a).take_while(|(b, a)| b == a).count();
    let suffix = b[prefix..]
        .iter()
        .rev()
        .zip(a[prefix..].iter().rev())
        .take_while(|(b, a)| b == a)
        .count();
    let (b_end, a_end) = (b.len() - suffix, a.len() - suffix);
    let (b_mid, a_mid) = (&b[prefix..b_end], &a[prefix..a_end]);
    let fallback = !b_mid.is_empty()
        && !a_mid.is_empty()
        && (b_mid.len() + 1).saturating_mul(a_mid.len() + 1) > budget;
    let mut rows: Vec<_> = (0..prefix).map(|i| row(Some(i), Some(i))).collect();
    // Empty and oversized middles need only linear space and work. No LCS table is allocated.
    if b_mid.is_empty() || a_mid.is_empty() || fallback {
        rows.extend((prefix..b_end).map(|i| row(Some(i), None)));
        rows.extend((prefix..a_end).map(|j| row(None, Some(j))));
    } else {
        rows.extend(
            align(b_mid, a_mid)
                .into_iter()
                .map(|(i, j)| row(i.map(|i| i + prefix), j.map(|j| j + prefix))),
        );
    }
    rows.extend((0..suffix).map(|i| row(Some(b_end + i), Some(a_end + i))));
    (rows, fallback)
}

/// The aligned C in the unified result view. It shares the comparison's alignment, rather than
/// computing another C diff. Identical functions have no unified change.
pub(crate) fn c_diff(rows: &[atlas_api::ComparedLine]) -> Vec<DiffLine> {
    let mut out = Vec::new();
    let mut added = Vec::new();
    let mut changed = false;
    for row in rows {
        match (&row.here, &row.there) {
            (Some(before), Some(after)) if before == after => {
                out.append(&mut added);
                out.push(DiffLine {
                    kind: DiffKind::Same,
                    text: before.clone(),
                });
            }
            (before, after) => {
                changed = true;
                if let Some(text) = before {
                    out.push(DiffLine {
                        kind: DiffKind::Removed,
                        text: text.clone(),
                    });
                }
                if let Some(text) = after {
                    added.push(DiffLine {
                        kind: DiffKind::Added,
                        text: text.clone(),
                    });
                }
            }
        }
    }
    // Alignment can visit the after side first. A unified change still reads before -> after.
    out.append(&mut added);
    if changed {
        out
    } else {
        Vec::new()
    }
}

/// The most cells the longest common subsequence is computed over; two texts that differ in more
/// are shown as the one replaced by the other.
const CELLS: usize = 4_000_000;

/// Each line of `before` and `after`, in order: kept, removed or added.
fn ops<'t>(before: &[&'t str], after: &[&'t str]) -> Vec<(DiffKind, &'t str)> {
    let prefix = before.iter().zip(after).take_while(|(a, b)| a == b).count();
    let suffix = before[prefix..]
        .iter()
        .rev()
        .zip(after[prefix..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let (b, a) = (
        &before[prefix..before.len() - suffix],
        &after[prefix..after.len() - suffix],
    );
    let mut out: Vec<(DiffKind, &str)> = before[..prefix]
        .iter()
        .map(|l| (DiffKind::Same, *l))
        .collect();
    if b.len().saturating_mul(a.len()) > CELLS {
        out.extend(b.iter().map(|l| (DiffKind::Removed, *l)));
        out.extend(a.iter().map(|l| (DiffKind::Added, *l)));
    } else {
        // lcs[i][j]: the longest common subsequence of b[i..] and a[j..].
        let w = a.len() + 1;
        let mut lcs = vec![0u32; (b.len() + 1) * w];
        for i in (0..b.len()).rev() {
            for j in (0..a.len()).rev() {
                lcs[i * w + j] = if b[i] == a[j] {
                    lcs[(i + 1) * w + j + 1] + 1
                } else {
                    lcs[(i + 1) * w + j].max(lcs[i * w + j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < b.len() || j < a.len() {
            if i < b.len() && j < a.len() && b[i] == a[j] {
                out.push((DiffKind::Same, b[i]));
                i += 1;
                j += 1;
            } else if i < b.len() && (j == a.len() || lcs[(i + 1) * w + j] >= lcs[i * w + j + 1]) {
                out.push((DiffKind::Removed, b[i]));
                i += 1;
            } else {
                out.push((DiffKind::Added, a[j]));
                j += 1;
            }
        }
    }
    out.extend(
        before[before.len() - suffix..]
            .iter()
            .map(|l| (DiffKind::Same, *l)),
    );
    out
}

/// What differs between `before` and `after`: each line removed or added, `context` lines kept
/// around each, and the lines between said as skipped. Empty where they are the same.
pub(crate) fn diff(before: &str, after: &str, context: usize) -> Vec<DiffLine> {
    let (b, a): (Vec<&str>, Vec<&str>) = (before.lines().collect(), after.lines().collect());
    let ops = ops(&b, &a);
    let changed: Vec<usize> = ops
        .iter()
        .enumerate()
        .filter(|(_, (k, _))| *k != DiffKind::Same)
        .map(|(i, _)| i)
        .collect();
    if changed.is_empty() {
        return Vec::new();
    }
    let near = |i: usize| {
        changed
            .iter()
            .any(|c| i + context >= *c && i <= c + context)
    };
    let mut out = Vec::new();
    let mut skipped = 0usize;
    for (i, (kind, text)) in ops.iter().enumerate() {
        if *kind == DiffKind::Same && !near(i) {
            skipped += 1;
            continue;
        }
        if skipped > 0 {
            out.push(skip(skipped));
            skipped = 0;
        }
        out.push(DiffLine {
            kind: *kind,
            text: text.to_string(),
        });
    }
    if skipped > 0 {
        out.push(skip(skipped));
    }
    out
}

fn skip(n: usize) -> DiffLine {
    DiffLine {
        kind: DiffKind::Skipped,
        text: format!("{n} line(s) the same"),
    }
}

/// How many lines a difference adds and removes.
pub(crate) fn counted(lines: &[DiffLine]) -> (usize, usize) {
    let n = |k| lines.iter().filter(|l| l.kind == k).count();
    (n(DiffKind::Added), n(DiffKind::Removed))
}

/// The hunks of `lines` (each run between two skips) that mention `word`; every hunk where none
/// does.
pub(crate) fn mentioning(lines: Vec<DiffLine>, word: &str) -> Vec<DiffLine> {
    let mut hunks: Vec<Vec<DiffLine>> = vec![Vec::new()];
    for l in lines {
        if l.kind == DiffKind::Skipped {
            hunks.push(vec![l]);
            hunks.push(Vec::new());
        } else if let Some(h) = hunks.last_mut() {
            h.push(l);
        }
    }
    let says = |h: &Vec<DiffLine>| {
        h.iter()
            .any(|l| l.kind != DiffKind::Skipped && l.text.contains(word))
    };
    if word.is_empty() || !hunks.iter().any(says) {
        return hunks.into_iter().flatten().collect();
    }
    let mut out = Vec::new();
    for h in hunks.into_iter().filter(|h| !h.is_empty()) {
        if h[0].kind == DiffKind::Skipped {
            if out
                .last()
                .is_none_or(|l: &DiffLine| l.kind != DiffKind::Skipped)
            {
                out.push(DiffLine {
                    kind: DiffKind::Skipped,
                    text: "lines left out".into(),
                });
            }
        } else if says(&h) {
            out.extend(h);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unified(lines: &[DiffLine]) -> Vec<String> {
        lines.iter().map(DiffLine::unified).collect()
    }

    #[test]
    fn large_c_alignment_is_bounded_with_identical_trimmed_and_uncapped_controls() {
        let before: Vec<_> = (0..10_000)
            .map(|i| format!("sample_value += {i};"))
            .collect();
        let start = std::time::Instant::now();
        let never = |_: &[String], _: &[String]| -> Alignment {
            panic!("identical or oversized bodies must not allocate an LCS table")
        };
        let (same, fallback) = c_alignment_with(&before, &before, C_CELLS, never);
        assert!(!fallback);
        assert_eq!(same.len(), 10_000);
        assert!(same.iter().all(|r| r.here == r.there && !r.differs));
        let bounded = |a: &[String], b: &[String]| {
            assert!(
                (a.len() + 1) * (b.len() + 1) <= C_CELLS,
                "LCS exceeded its memory budget"
            );
            atlas_decomp::compare::align(a, b)
        };
        let mut after = before.clone();
        after[5_000] = "sample_value = 42;".into();
        let (trimmed, fallback) = c_alignment_with(&before, &after, C_CELLS, bounded);
        assert!(!fallback);
        assert_eq!(trimmed.iter().filter(|r| r.differs).count(), 2);
        let after: Vec<_> = (0..10_000)
            .map(|i| format!("other_value -= {i};"))
            .collect();
        let (replaced, fallback) = c_alignment_with(&before, &after, C_CELLS, never);
        assert!(fallback);
        assert_eq!(replaced.len(), 20_000);
        assert_eq!(
            replaced
                .iter()
                .filter_map(|r| r.here.as_ref())
                .collect::<Vec<_>>(),
            before.iter().collect::<Vec<_>>()
        );
        assert_eq!(
            replaced
                .iter()
                .filter_map(|r| r.there.as_ref())
                .collect::<Vec<_>>(),
            after.iter().collect::<Vec<_>>()
        );
        assert!(
            start.elapsed() < std::time::Duration::from_secs(2),
            "synthetic 10,000-line answers must finish promptly"
        );
        // Removing the cap is caught before allocating a large table. 600 lines suffice for
        // the control; never ask an uncontrolled algorithm to allocate the 10,000-line table.
        assert!(std::panic::catch_unwind(|| {
            c_alignment_with(&before[..600], &after[..600], usize::MAX, bounded)
        })
        .is_err());
        // Exercise the production wrapper too. Without its budget, this small control
        // computes a harmless 601 x 601 table and fails the fallback assertion.
        let (production, fallback) = c_alignment(&before[..600], &after[..600]);
        assert!(fallback);
        assert_eq!(production.len(), 1_200);
        // A genuine small edit still uses the normal aligner.
        let (small, fallback) = c_alignment(&before[..3], &after[..3]);
        assert!(!fallback);
        assert_eq!(small.len(), 6);
    }

    #[test]
    fn c_alignment_keeps_original_text_and_matches_generated_addresses() {
        let before = vec!["FUN_000010();".into(), "return 1;".into()];
        let after = vec![
            "FUN_000020();".into(),
            "int count = 2;".into(),
            "return 1;".into(),
        ];
        let rows = c_rows(&before, &after);
        assert_eq!(rows[0].here.as_deref(), Some("FUN_000010();"));
        assert_eq!(rows[0].there.as_deref(), Some("FUN_000020();"));
        assert!(
            !rows[0].differs,
            "generated addresses align as code_comparison aligns them"
        );
        assert!(rows.iter().any(|r| r.here.is_none()
            && r.there.as_deref() == Some("int count = 2;")
            && r.differs));
        assert!(c_diff(&rows)
            .iter()
            .any(|l| l.kind == DiffKind::Removed && l.text == before[0]));
        // Control: an unchanged function has aligned context but no unified change.
        assert!(c_rows(&before, &before).iter().all(|l| !l.differs));
        assert!(c_diff(&c_rows(&before, &before)).is_empty());
    }

    #[test]
    fn unified_c_shows_before_then_after_in_each_changed_block() {
        let before = vec![
            "int before(void)".into(),
            "{".into(),
            "  return 1;".into(),
            "}".into(),
        ];
        let after = vec![
            "int after(void)".into(),
            "{".into(),
            "  return 2;".into(),
            "}".into(),
        ];
        let lines = c_diff(&c_rows(&before, &after));
        let expected = vec![
            "-int before(void)",
            "+int after(void)",
            " {",
            "-  return 1;",
            "+  return 2;",
            " }",
        ];
        assert_eq!(unified(&lines), expected);
        // Control: the former added-first display is rejected by the same order check.
        let mut reversed = lines.clone();
        reversed.swap(0, 1);
        assert_ne!(unified(&reversed), expected);
        // One-sided changes keep their direction and order.
        assert_eq!(
            unified(&c_diff(&c_rows(&[], &after))),
            after.iter().map(|l| format!("+{l}")).collect::<Vec<_>>()
        );
        assert_eq!(
            unified(&c_diff(&c_rows(&before, &[]))),
            before.iter().map(|l| format!("-{l}")).collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_difference_is_its_lines_with_context_and_the_rest_skipped() {
        let before = "a\nb\nc\nd\ne\nf\ng\n";
        let after = "a\nb\nc\nD\ne\nf\ng\nh\n";
        assert_eq!(
            unified(&diff(before, after, 1)),
            vec![
                "@@ 2 line(s) the same",
                " c",
                "-d",
                "+D",
                " e",
                "@@ 1 line(s) the same",
                " g",
                "+h"
            ]
        );
        assert_eq!(counted(&diff(before, after, 1)), (2, 1));
        // Control: the same text is no difference.
        assert!(diff(before, before, 3).is_empty());
    }

    #[test]
    fn the_hunks_mentioning_a_name_are_kept() {
        let before = "int f(void);\nx\nx\nx\nx\nx\nx\nint g(void);\n";
        let after = "int f(int a);\nx\nx\nx\nx\nx\nx\nint g(int b);\n";
        let kept = unified(&mentioning(diff(before, after, 1), "g("));
        assert!(kept.contains(&"+int g(int b);".to_string()), "{kept:?}");
        assert!(!kept.iter().any(|l| l.contains("f(")), "{kept:?}");
        // Control: a name no hunk mentions keeps them all.
        let all = unified(&mentioning(diff(before, after, 1), "h("));
        assert!(all.iter().any(|l| l.contains("f(")), "{all:?}");
    }
}
