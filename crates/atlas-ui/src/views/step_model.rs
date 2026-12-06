//! ATL-55.4: what the step card, the step list and the result panel draw of a function, made from
//! atlas-api's answers: which step is next, what blocks ready, each step's question and row, the
//! result's lines with what changed marked and the C++ spelling folded, and an after-preview's
//! lines. Pure functions of plain data, so each rule is tested apart from egui.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use atlas_api::{DiffKind, DiffLine, FunctionId, Origin, Step, StepState, Steps};

use crate::atoms::Mark;
use crate::blocks::prose::{page_blocks, Block};
use crate::blocks::{Prose, RowState};
use crate::theme::SourceKind;

/// A step of a function by what it settles, as the viewer's own state keeps it (a skip): its kind
/// and an argument's position. Steps are asked again after every edit; their kind and position
/// stay.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct StepKey {
    pub function: FunctionId,
    pub kind: String,
    pub position: Option<usize>,
}

impl StepKey {
    pub fn of(function: &FunctionId, s: &Step) -> StepKey {
        StepKey {
            function: function.clone(),
            kind: s.kind.clone(),
            position: s.position,
        }
    }
}

/// The steps a viewer skipped for now (docs/ui/redesign.md 11.8: the viewer's own state, kept
/// beside the app's settings, never in orbdata).
pub type Skipped = BTreeSet<StepKey>;

/// Whether a step is part of the prototype: a skipped one blocks ready, because the header would
/// say less than the function takes; a skipped description, errors or see also does not
/// (docs/ui/redesign.md 6).
pub fn prototype(kind: &str) -> bool {
    matches!(kind, "name" | "returns" | "arity" | "param")
}

/// Whether a step is still to do.
pub fn open(s: &Step) -> bool {
    s.state != StepState::Done
}

fn skipped_in(steps: &Steps, skipped: &Skipped, s: &Step) -> bool {
    skipped.contains(&StepKey::of(&steps.function, s))
}

/// The one next step (rule 3): the current step where it is open and not skipped; else the first
/// open step neither skipped nor ready; else ready while it is not done; `None` once everything is
/// done.
pub fn next_step(steps: &Steps, skipped: &Skipped) -> Option<usize> {
    atlas_api::words::next_step(steps, |s| skipped_in(steps, skipped, s))
}

/// The step shown: the one the person jumped to, else the next.
pub fn shown_step(steps: &Steps, jumped: Option<usize>, skipped: &Skipped) -> Option<usize> {
    match jumped {
        Some(i) if i < steps.steps.len() => Some(i),
        _ => next_step(steps, skipped),
    }
}

/// What blocks ready (docs/ui/redesign.md 6): the first part of the prototype skipped. A skipped
/// description, errors or see also blocks nothing.
pub fn ready_blocked_by(steps: &Steps, skipped: &Skipped) -> Option<usize> {
    steps
        .steps
        .iter()
        .position(|s| prototype(&s.kind) && open(s) && skipped_in(steps, skipped, s))
}

/// What refuses ready (ATL-61, docs/ui/redesign.md 12.2): what the header would write less of than
/// the entry says, as the ready step's reason carries it.
pub fn writes_less(steps: &Steps) -> Option<&atlas_api::WritesLess> {
    steps.steps.iter().find_map(|s| match &s.reason {
        atlas_api::Reason::NotReady {
            writes_less: Some(w),
            ..
        } if s.kind == "ready" && open(s) => Some(w),
        _ => None,
    })
}

/// The step that settles what the header waits on, the fix beside a refused ready: the step of
/// the first element the list waits on (the argument count, an argument's type, the name), else
/// the first part of the prototype still open, else the first argument left out.
pub fn settles(steps: &Steps, w: &atlas_api::WritesLess) -> Option<usize> {
    use atlas_api::{Element, LeftOut};
    let waits: &[Element] = match &w.left_out {
        Some(LeftOut::Arguments { until }) => until,
        Some(LeftOut::Undeclared { needs }) => needs,
        _ => &[],
    };
    let at = |kind: &str, position: Option<usize>| {
        steps
            .steps
            .iter()
            .position(|s| s.kind == kind && s.position == position && open(s))
    };
    waits
        .iter()
        .find_map(|e| match e {
            Element::MostArguments
            | Element::ExactCount
            | Element::MostFloat
            | Element::MostStack
            | Element::Variadic => at("arity", None),
            Element::Argument { position, .. } => at("param", Some(*position)),
            Element::Name => at("name", None),
            _ => None,
        })
        .or_else(|| {
            steps
                .steps
                .iter()
                .position(|s| prototype(&s.kind) && open(s))
        })
        .or_else(|| w.arguments.iter().find_map(|(p, _)| at("param", Some(*p))))
}

/// The source kind an origin is drawn as.
pub fn kind_of(o: Origin) -> SourceKind {
    match o {
        Origin::Measured => SourceKind::Measured,
        Origin::Freebsd => SourceKind::Freebsd,
        Origin::Person => SourceKind::You,
        Origin::Model => SourceKind::Model,
    }
}

/// A step's label as the step list says it, capitalised: `Argument 2`, `See also`.
pub fn row_label(s: &Step) -> String {
    atlas_api::words::step_row_label(s)
}

/// The question a step asks, in plain words (rule 3).
pub fn question(s: &Step) -> String {
    match (s.kind.as_str(), s.position) {
        ("name", _) => "What is this function called?".into(),
        ("returns", _) => "What does it return?".into(),
        ("arity", _) => "How many arguments does it take?".into(),
        ("param", Some(p)) => format!("What is {}?", crate::words::argument(p)),
        ("doc", _) => "What does it do?".into(),
        ("errors", _) => "What does it return, and when does it fail?".into(),
        ("see_also", _) => "Which pages belong next to it?".into(),
        ("ready", _) => "Is it ready?".into(),
        ("libc", _) => "libc declares it".into(),
        _ => format!("{}?", row_label(s)),
    }
}

/// Where a step stands in the list, the step now shown apart: a done step stays done when it is
/// shown, its value held, never the step to do now.
pub fn row_state(s: &Step, skipped: bool, now: bool) -> RowState {
    if now && s.state != StepState::Done {
        return RowState::Now;
    }
    match s.state {
        StepState::Done => RowState::Done,
        _ if skipped => RowState::Skipped,
        StepState::Waiting => RowState::Waiting,
        StepState::Unsourced => RowState::Unsourced,
        StepState::Current | StepState::Todo => RowState::Todo,
    }
}

/// What a row says the step holds: its text done, and where it stands otherwise.
pub fn row_value(s: &Step, state: RowState) -> String {
    let state = match state {
        RowState::Done => StepState::Done,
        RowState::Now => StepState::Current,
        RowState::Skipped => return atlas_api::words::SKIPPED_STEP.into(),
        RowState::Waiting => StepState::Waiting,
        RowState::Unsourced => StepState::Unsourced,
        RowState::Todo => StepState::Todo,
    };
    atlas_api::words::step_row_value(s, state)
}

/// The C++ spelling's three lines, folded into one (docs/ui/redesign.md 11.1): the result shows
/// the C declaration; what is folded says how many lines and that all of them are in the file.
const CXX: &str = "#ifdef __cplusplus";

/// Which of `before` and of `now` are in the longest common subsequence of the two: the pairs
/// kept, by their places, in order.
pub(crate) fn common<T: PartialEq>(before: &[T], now: &[T]) -> Vec<(usize, usize)> {
    let (n, m) = (before.len(), now.len());
    let w = m + 1;
    let mut lcs = vec![0u32; (n + 1) * w];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[i * w + j] = if before[i] == now[j] {
                lcs[(i + 1) * w + j + 1] + 1
            } else {
                lcs[(i + 1) * w + j].max(lcs[i * w + j + 1])
            };
        }
    }
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if before[i] == now[j] {
            out.push((i, j));
            i += 1;
            j += 1;
        } else if lcs[(i + 1) * w + j] >= lcs[i * w + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// Which lines of `now` are not in `before`: the longest common subsequence of the two, the rest
/// of `now` marked.
fn added(before: &[String], now: &[String]) -> Vec<bool> {
    let mut out = vec![true; now.len()];
    for (_, j) in common(before, now) {
        out[j] = false;
    }
    out
}

/// Which lines of the result now an after-preview takes away, by their place: its lines, every
/// one kept, the same and the removed ones being the result's in order.
fn taken(preview: &[DiffLine], len: usize) -> Vec<bool> {
    let mut out = vec![false; len];
    let mut at = 0;
    for l in preview {
        match l.kind {
            DiffKind::Same => at += 1,
            DiffKind::Removed => {
                if let Some(x) = out.get_mut(at) {
                    *x = true;
                }
                at += 1;
            }
            DiffKind::Added | DiffKind::Skipped => {}
        }
    }
    out
}

/// The result's lines, marked: a line the last step put in is changed (the result `before` it
/// lacks it), one the step now asked takes away will change, and the C++ branch folded. Where
/// `focus` names sections of a manual page (its rendered headings, `# NAME`), the lines outside
/// them are folded too,
/// those marked kept, each fold saying how many lines and that all of them are in the page.
pub fn result_lines(
    lines: &[String],
    before: Option<&[String]>,
    preview: Option<&[DiffLine]>,
    focus: Option<&[&str]>,
) -> Vec<(Mark, String)> {
    let changed = before.map_or_else(|| vec![false; lines.len()], |b| added(b, lines));
    let will = preview.map_or_else(|| vec![false; lines.len()], |p| taken(p, lines.len()));
    let mark = |k: usize| {
        if will[k] {
            Mark::WillChange
        } else if changed[k] {
            Mark::Changed
        } else {
            Mark::Plain
        }
    };
    // Where focused, the lines of the sections named and those marked are kept.
    let mut kept = vec![focus.is_none(); lines.len()];
    if let Some(sections) = focus {
        let mut inside = false;
        for (k, l) in lines.iter().enumerate() {
            if let Some(title) = l.strip_prefix("# ") {
                inside = sections.iter().any(|s| title.trim() == *s);
            }
            kept[k] = inside || mark(k) != Mark::Plain;
        }
    }
    let mut out = Vec::new();
    let mut folded = 0usize;
    let flush = |out: &mut Vec<(Mark, String)>, folded: &mut usize| {
        if *folded > 0 {
            out.push((
                Mark::Folded,
                format!("{folded} line(s) folded, all of them in the page"),
            ));
            *folded = 0;
        }
    };
    let mut k = 0;
    while k < lines.len() {
        if !kept[k] {
            folded += 1;
            k += 1;
            continue;
        }
        flush(&mut out, &mut folded);
        let line = &lines[k];
        if line == CXX && lines.get(k + 2).is_some_and(|l| l == "#else") {
            let cxx = lines.get(k + 1).cloned().unwrap_or_default();
            out.push((
                Mark::Folded,
                format!("C++: {cxx} · 3 lines folded, all of them in the file"),
            ));
            k += 3;
            continue;
        }
        out.push((mark(k), line.clone()));
        k += 1;
    }
    flush(&mut out, &mut folded);
    out
}

/// The sections of the manual page a documentation step writes (its headings), which the result
/// shows unfolded.
pub fn sections_of(kind: &str) -> Vec<&'static str> {
    atlas_api::words::manual_sections()
        .iter()
        // NAME's summary is shown with the description, though it has no form of its own.
        .filter(|(title, by)| *by == Some(kind) || (*title == "NAME" && kind == "doc"))
        .map(|(title, _)| *title)
        .collect()
}

/// An after-preview's lines as the card shows them: what is taken away and put in, the lines
/// around them left out, at most `limit`, the rest said as folded.
pub fn preview_lines(lines: &[DiffLine], limit: usize) -> (Vec<(Mark, String)>, Option<String>) {
    let changed: Vec<(Mark, String)> = lines
        .iter()
        .filter_map(|l| match l.kind {
            DiffKind::Removed => Some((Mark::Removed, l.text.clone())),
            DiffKind::Added => Some((Mark::Added, l.text.clone())),
            _ => None,
        })
        .collect();
    if changed.len() <= limit {
        return (changed, None);
    }
    let more = changed.len() - limit;
    (
        changed.into_iter().take(limit).collect(),
        Some(format!(
            "{more} more line(s) folded here, all of them in the result"
        )),
    )
}

/// What the after-preview says where the edit would leave no manual page written, before why.
pub const PAGE_GONE: &str = "The manual page would not be written";
/// What the after-preview says where what a step changes cannot be worked out (ATL-55.13: the
/// tool's word for it, "after-preview", is not the person's).
pub const NOT_SHOWN: &str = "What this step changes cannot be shown";

/// A block of a page as the result or the after-preview draws it, with its mark; a fold's words
/// are a [`Prose::Para`] of one line, marked [`Mark::Folded`].
pub type PageRow = (Mark, Prose);

/// What a difference of two pages' blocks makes of each: kept, taken away, put in, or changed
/// in place (a block of the same kind at the same place whose text changed), by their places.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BlockOp {
    Same(usize, usize),
    Removed(usize),
    Added(usize),
    Changed(usize, usize),
}

/// Whether `a` changed into `b` is one block changed rather than one taken away and another put
/// in: the same section, the same kind, and an entry the same tag or mark.
fn same_kind(a: &Block, b: &Block) -> bool {
    a.section == b.section
        && match (&a.prose, &b.prose) {
            (Prose::Tag { tag: x, .. }, Prose::Tag { tag: y, .. }) => x == y,
            (Prose::Item { mark: x, .. }, Prose::Item { mark: y, .. }) => x == y,
            (x, y) => std::mem::discriminant(x) == std::mem::discriminant(y),
        }
}

/// The difference of two pages' blocks, block by block: the longest common subsequence kept, and
/// between two kept blocks, each block put in paired, in order, with a block taken away of the
/// same kind, as one block changed.
fn block_diff(before: &[Block], after: &[Block]) -> Vec<BlockOp> {
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    let mut kept = common(before, after);
    kept.push((before.len(), after.len()));
    for (ki, kj) in kept {
        let gone: Vec<usize> = (i..ki).collect();
        let mut paired = vec![false; gone.len()];
        let mut from = 0;
        let mut put: Vec<BlockOp> = Vec::new();
        for (y, b) in after.iter().enumerate().take(kj).skip(j) {
            match (from..gone.len()).find(|&g| same_kind(&before[gone[g]], b)) {
                Some(g) => {
                    paired[g] = true;
                    from = g + 1;
                    put.push(BlockOp::Changed(gone[g], y));
                }
                None => put.push(BlockOp::Added(y)),
            }
        }
        out.extend(
            gone.iter()
                .zip(&paired)
                .filter(|(_, p)| !**p)
                .map(|(x, _)| BlockOp::Removed(*x)),
        );
        out.extend(put);
        if ki < before.len() {
            out.push(BlockOp::Same(ki, kj));
        }
        (i, j) = (ki + 1, kj + 1);
    }
    out
}

/// How many of each kind `blocks` are, as a fold says them: headings, paragraphs, entries (a
/// tagged entry, a list's item) and display lines.
fn tally<'a>(blocks: impl Iterator<Item = &'a Prose>) -> [usize; 4] {
    let mut n = [0; 4];
    for b in blocks {
        n[match b {
            Prose::Heading(_) => 0,
            Prose::Para(_) | Prose::Indent(_) => 1,
            Prose::Tag { .. } | Prose::Item { .. } => 2,
            Prose::Pre(_) => 3,
        }] += 1;
    }
    n
}

fn fold(words: String) -> PageRow {
    (Mark::Folded, Prose::Para(vec![words.into()]))
}

/// The page's blocks as the result shows them, as mandoc lays the page out ([`page_blocks`]),
/// marked block by block: one the last step put in or changed is changed (the page `before` it
/// lacks it), one the step now asked takes away or changes will change. Where `focus` names
/// sections (`NAME`), the blocks outside them are folded, those marked kept, each fold saying how
/// many of each kind and that all of them are in the page.
pub fn page_rows(
    page: &[String],
    before: Option<&[String]>,
    preview: Option<&[DiffLine]>,
    focus: Option<&[&str]>,
) -> Vec<PageRow> {
    let now = page_blocks(page);
    let mut changed = vec![before.is_some(); now.len()];
    if let Some(b) = before {
        for (_, j) in common(&page_blocks(b), &now) {
            changed[j] = false;
        }
    }
    let mut will = vec![false; now.len()];
    if let Some(p) = preview.filter(|p| !p.is_empty()) {
        let after = page_blocks(&preview_side(p, DiffKind::Added));
        for op in block_diff(&now, &after) {
            if let BlockOp::Removed(i) | BlockOp::Changed(i, _) = op {
                will[i] = true;
            }
        }
    }
    let mut out = Vec::new();
    let mut folded: Vec<&Prose> = Vec::new();
    let flush = |out: &mut Vec<PageRow>, folded: &mut Vec<&Prose>| {
        if !folded.is_empty() {
            out.push(fold(crate::words::page_folded(tally(folded.drain(..)))));
        }
    };
    for (k, b) in now.iter().enumerate() {
        let mark = if will[k] {
            Mark::WillChange
        } else if changed[k] {
            Mark::Changed
        } else {
            Mark::Plain
        };
        let inside = focus.is_none_or(|f| b.section.as_deref().is_some_and(|s| f.contains(&s)));
        if !inside && mark == Mark::Plain {
            folded.push(&b.prose);
            continue;
        }
        flush(&mut out, &mut folded);
        out.push((mark, b.prose.clone()));
    }
    flush(&mut out, &mut folded);
    out
}

/// One side of a difference of every line: before (the same and the removed) or after (the same
/// and the added).
fn preview_side(lines: &[DiffLine], side: DiffKind) -> Vec<String> {
    lines
        .iter()
        .filter(|l| l.kind == DiffKind::Same || l.kind == side)
        .map(|l| l.text.clone())
        .collect()
}

/// An after-preview of a page as the card shows it, block by block: a block taken away, put in,
/// or changed (shown as it would read), the blocks kept left out, at most `limit`, the rest said
/// as folded, how many of each kind.
pub fn preview_page(lines: &[DiffLine], limit: usize) -> (Vec<PageRow>, Option<String>) {
    let before = page_blocks(&preview_side(lines, DiffKind::Removed));
    let after = page_blocks(&preview_side(lines, DiffKind::Added));
    let rows: Vec<PageRow> = block_diff(&before, &after)
        .into_iter()
        .filter_map(|op| match op {
            BlockOp::Same(..) => None,
            BlockOp::Removed(i) => Some((Mark::Removed, before[i].prose.clone())),
            BlockOp::Added(j) => Some((Mark::Added, after[j].prose.clone())),
            BlockOp::Changed(_, j) => Some((Mark::Changed, after[j].prose.clone())),
        })
        .collect();
    if rows.len() <= limit {
        return (rows, None);
    }
    let more = crate::words::page_more(tally(rows[limit..].iter().map(|(_, b)| b)));
    (rows.into_iter().take(limit).collect(), Some(more))
}

/// Whether a step's material is the manual page (docs/ui/redesign.md 11.4): the documentation
/// steps show it as their result, the prototype steps the header.
pub fn documentation(kind: &str) -> bool {
    atlas_api::words::documentation(kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_sections_select_documentation_with_prototype_controls() {
        for (title, kind) in atlas_api::words::manual_sections() {
            if let Some(kind) = kind {
                assert!(documentation(kind), "{title}: {kind}");
                assert!(sections_of(kind).contains(title), "{title}: {kind}");
            }
        }
        assert_eq!(sections_of("doc"), ["NAME", "DESCRIPTION"]);
        assert_eq!(sections_of("errors"), ["RETURN VALUES", "ERRORS"]);
        assert_eq!(sections_of("see_also"), ["SEE ALSO"]);
        // Control: prototype and unknown steps neither select the manual nor unfold prose.
        for kind in ["name", "returns", "arity", "param", "ready", "invented"] {
            assert!(!documentation(kind), "{kind}");
            assert!(sections_of(kind).is_empty(), "{kind}");
        }
    }

    fn step(kind: &str, position: Option<usize>, state: StepState) -> Step {
        Step {
            label: kind.into(),
            text: String::new(),
            state,
            why: String::new(),
            reason: Default::default(),
            held: None,
            kind: kind.into(),
            position,
            form: true,
            open: vec![],
            notes: vec![],
            take: None,
            origin: None,
        }
    }

    fn f() -> FunctionId {
        FunctionId {
            library: "libSceTiny".into(),
            function: "y8KQ-PJxzxI".into(),
        }
    }

    /// sceTinyTakesBuffer's steps as board StepVariants has them: name and returns done, argument
    /// 1 done, argument 2 to do, the description to do, ready.
    fn buffer() -> Steps {
        Steps {
            function: f(),
            steps: vec![
                step("name", None, StepState::Done),
                step("returns", None, StepState::Done),
                step("param", Some(0), StepState::Done),
                step("param", Some(1), StepState::Current),
                step("doc", None, StepState::Todo),
                step("ready", None, StepState::Todo),
            ],
            done: 3,
            total: 6,
            name: "sceTinyTakesBuffer".into(),
            group: "in_progress".into(),
            percent: 50,
            current: Some(3),
        }
    }

    fn skip(s: &Steps, i: usize) -> StepKey {
        StepKey::of(&s.function, &s.steps[i])
    }

    /// The next step is the current one; skipped, the next open one; with every open one skipped,
    /// ready. The control: nothing skipped keeps the current.
    #[test]
    fn the_next_step_passes_over_what_is_skipped() {
        let s = buffer();
        assert_eq!(next_step(&s, &Skipped::new()), Some(3));
        let one: Skipped = [skip(&s, 3)].into();
        assert_eq!(next_step(&s, &one), Some(4));
        let both: Skipped = [skip(&s, 3), skip(&s, 4)].into();
        assert_eq!(
            next_step(&s, &both),
            Some(5),
            "ready, once nothing else is left"
        );
        let mut done = s.clone();
        for x in &mut done.steps {
            x.state = StepState::Done;
        }
        assert_eq!(next_step(&done, &Skipped::new()), None);
    }

    /// A skipped part of the prototype blocks ready; a skipped description does not
    /// (docs/ui/redesign.md 6). The controls: nothing skipped blocks nothing, and the same
    /// argument done blocks nothing either.
    #[test]
    fn a_skipped_part_of_the_prototype_blocks_ready_a_skipped_description_does_not() {
        let s = buffer();
        assert_eq!(ready_blocked_by(&s, &Skipped::new()), None);
        assert_eq!(ready_blocked_by(&s, &[skip(&s, 3)].into()), Some(3));
        assert_eq!(ready_blocked_by(&s, &[skip(&s, 4)].into()), None);
        let mut done = s.clone();
        done.steps[3].state = StepState::Done;
        assert_eq!(ready_blocked_by(&done, &[skip(&done, 3)].into()), None);
        for k in ["name", "returns", "arity", "param"] {
            assert!(prototype(k), "{k}");
        }
        for k in ["doc", "errors", "see_also", "ready"] {
            assert!(!prototype(k), "{k}");
        }
    }

    /// The C++ branch is folded into one line saying how many lines and that they are in the file;
    /// a line the last step put in is marked changed, one the step now asked takes away will
    /// change, each by its place, so a line repeated elsewhere is not marked. The control: with
    /// nothing before and no preview, every other line is plain.
    #[test]
    fn the_result_folds_the_cxx_branch_and_marks_what_changes() {
        let lines: Vec<String> = [
            "/* evidence: orbkit.dev/libSceTiny/sceTinyTakesMode.html#evidence */",
            "#ifdef __cplusplus",
            "int32_t sceTinyTakesMode(...);",
            "#else",
            "int32_t sceTinyTakesMode();",
            "#endif",
        ]
        .map(String::from)
        .into();
        let plain = result_lines(&lines, None, None, None);
        assert_eq!(plain.len(), 4);
        assert_eq!(plain[1].0, Mark::Folded);
        assert!(plain[1].1.contains("int32_t sceTinyTakesMode(...);"));
        assert!(plain[1]
            .1
            .contains("3 lines folded, all of them in the file"));
        assert!(plain
            .iter()
            .filter(|(m, _)| *m != Mark::Folded)
            .all(|(m, _)| *m == Mark::Plain));
        let before: Vec<String> = lines[..5].to_vec();
        let l = |kind, text: &str| DiffLine {
            kind,
            text: text.into(),
        };
        let preview: Vec<DiffLine> = lines
            .iter()
            .enumerate()
            .map(|(k, t)| match k {
                4 => l(DiffKind::Removed, t),
                _ => l(DiffKind::Same, t),
            })
            .chain([l(
                DiffKind::Added,
                "int32_t sceTinyTakesMode(int32_t mode);",
            )])
            .collect();
        let marked = result_lines(&lines, Some(&before), Some(&preview), None);
        assert_eq!(marked[2], (Mark::WillChange, lines[4].clone()));
        assert_eq!(marked[3], (Mark::Changed, "#endif".to_string()));
        assert_eq!(marked[0].0, Mark::Plain);
    }

    /// A manual page focused on a step's sections folds the rest, saying how much; a line marked
    /// outside them is kept. The control: unfocused, nothing is folded.
    #[test]
    fn a_manual_page_folds_what_the_step_does_not_write() {
        let page: Vec<String> = [
            "# NAME",
            "**sceTinyTakesPath** - not described",
            "# DESCRIPTION",
            "Not described.",
            "# RETURN VALUES",
            "The return value is 32 bits wide.",
            "# SEE ALSO",
            "No page is referenced.",
        ]
        .map(String::from)
        .into();
        let shown = result_lines(&page, None, None, Some(&sections_of("doc")));
        assert_eq!(shown.len(), 5, "{shown:?}");
        assert_eq!(shown[4].0, Mark::Folded);
        assert!(shown[4].1.starts_with("4 line(s) folded"));
        let mut before = page.clone();
        before[7] = "Another page.".into();
        let marked = result_lines(&page, Some(&before), None, Some(&sections_of("doc")));
        assert!(marked.contains(&(Mark::Changed, "No page is referenced.".to_string())));
        assert_eq!(result_lines(&page, None, None, None).len(), page.len());
    }

    fn md(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    /// A difference of every line, as atlas-app sends the after-preview's (`EditPreview::manual`):
    /// the lines common to both the same, the rest removed or added.
    fn line_diff(before: &[String], after: &[String]) -> Vec<DiffLine> {
        let l = |kind, text: &String| DiffLine {
            kind,
            text: text.clone(),
        };
        let mut out = Vec::new();
        let (mut i, mut j) = (0, 0);
        let mut kept = common(before, after);
        kept.push((before.len(), after.len()));
        for (ki, kj) in kept {
            out.extend(before[i..ki].iter().map(|t| l(DiffKind::Removed, t)));
            out.extend(after[j..kj].iter().map(|t| l(DiffKind::Added, t)));
            if ki < before.len() {
                out.push(l(DiffKind::Same, &before[ki]));
            }
            (i, j) = (ki + 1, kj + 1);
        }
        out
    }

    /// mandoc's Markdown of a page as the result gets it, line by line: each mdoc line a line.
    const PAGE: &str = "SCETINYERRNOWRAPPER(3) - Library Functions Manual\n\n# NAME\n\n\
        **sceTinyErrnoWrapper** - not described\n\n# DESCRIPTION\n\nThe\n**sceTinyErrnoWrapper**()\n\
        system call\nremoves the link named by\n*path*\nfrom its directory.\n\n\
        The paragraph above is FreeBSD's.\n\n# ERRORS\n\n\
        `ORBIS_KERNEL_ERROR_ENOENT` (0x80020002)\n\n> The named file does not exist.\n\n\
        `ORBIS_KERNEL_ERROR_EPERM` (0x80020001)\n\n> The named file is a directory.\n\n\
        # SEE ALSO\n\n[unlink(2)](man:unlink.2)\n\nPS4 - September 28, 2026\n";

    fn para(l: &str) -> Prose {
        Prose::Para(vec![l.into()])
    }

    /// The result shows a page as mandoc lays it out: a paragraph of several mdoc lines one block,
    /// its words joined, an ERRORS entry its tag above its text. The control: the page flattened
    /// back to its mdoc lines (each line a paragraph of its own) is no longer that paragraph, and
    /// the lines as the result drew them before were the paragraph cut in pieces.
    #[test]
    fn the_result_shows_a_page_reflowed_into_its_blocks() {
        let page = md(PAGE);
        let rows = page_rows(&page, None, None, None);
        let whole = para(
            "The sceTinyErrnoWrapper() system call removes the link named by path from its \
             directory.",
        );
        assert!(rows.contains(&(Mark::Plain, whole.clone())), "{rows:#?}");
        assert!(rows.contains(&(
            Mark::Plain,
            Prose::Tag {
                tag: "ORBIS_KERNEL_ERROR_ENOENT (0x80020002)".into(),
                body: vec![para("The named file does not exist.")],
            }
        )));
        assert!(rows.contains(&(Mark::Plain, Prose::Heading("DESCRIPTION".into()))));
        // Control: flattened to its mdoc lines, the paragraph is gone.
        let flat: Vec<String> = page
            .iter()
            .flat_map(|l| [l.clone(), String::new()])
            .collect();
        let flat_rows = page_rows(&flat, None, None, None);
        assert!(!flat_rows.contains(&(Mark::Plain, whole)));
        assert!(flat_rows.contains(&(Mark::Plain, para("system call"))));
        assert!(flat_rows.len() > rows.len());
        // Control: line by line, as the result drew a page before, the paragraph is six lines.
        assert!(result_lines(&page, None, None, None).len() > rows.len() + 6);
    }

    /// A paragraph whose text changed is one block changed, in the after-preview and in the
    /// result after the step; an entry put in is added, one taken away removed. The control: the
    /// same change line by line is several lines, and a paragraph unchanged is not marked.
    #[test]
    fn a_changed_paragraph_is_marked_as_one_block() {
        let before = md(PAGE);
        let after = md(&PAGE
            .replace("from its directory.", "from its directory, and frees it.")
            .replace(
                "`ORBIS_KERNEL_ERROR_EPERM` (0x80020001)\n\n> The named file is a directory.\n\n",
                "`ORBIS_KERNEL_ERROR_EACCES` (0x8002000d)\n\n> Search permission is denied.\n\n",
            ));
        let diff = line_diff(&before, &after);
        let (rows, folded) = preview_page(&diff, 8);
        assert_eq!(folded, None);
        assert_eq!(
            rows,
            vec![
                (
                    Mark::Changed,
                    para(
                        "The sceTinyErrnoWrapper() system call removes the link named by path \
                         from its directory, and frees it."
                    )
                ),
                (
                    Mark::Removed,
                    Prose::Tag {
                        tag: "ORBIS_KERNEL_ERROR_EPERM (0x80020001)".into(),
                        body: vec![para("The named file is a directory.")],
                    }
                ),
                (
                    Mark::Added,
                    Prose::Tag {
                        tag: "ORBIS_KERNEL_ERROR_EACCES (0x8002000d)".into(),
                        body: vec![para("Search permission is denied.")],
                    }
                ),
            ]
        );
        // Control: line by line the same change is more lines than blocks.
        let (lines, _) = preview_lines(&diff, 100);
        assert!(lines.len() > rows.len(), "{lines:?}");
        // The result: what the step now asked changes will change; once made, it is changed.
        let now = page_rows(&before, None, Some(&diff), None);
        let will: Vec<&Prose> = now
            .iter()
            .filter(|(m, _)| *m == Mark::WillChange)
            .map(|(_, b)| b)
            .collect();
        assert_eq!(will.len(), 2, "{will:?}");
        let made = page_rows(&after, Some(&before), None, None);
        let changed: Vec<&Prose> = made
            .iter()
            .filter(|(m, _)| *m == Mark::Changed)
            .map(|(_, b)| b)
            .collect();
        assert_eq!(changed.len(), 2, "{changed:?}");
        assert!(made.contains(&(Mark::Plain, para("The paragraph above is FreeBSD's."))));
    }

    /// A page focused on a step's sections folds the rest block by block, saying how many of each
    /// kind; a block marked outside them is kept. The control: unfocused, nothing is folded.
    #[test]
    fn a_manual_page_folds_by_block_what_the_step_does_not_write() {
        let page = md(PAGE);
        let rows = page_rows(&page, None, None, Some(&sections_of("doc")));
        let folds: Vec<String> = rows
            .iter()
            .filter(|(m, _)| *m == Mark::Folded)
            .map(|(_, b)| b.words())
            .collect();
        assert_eq!(
            folds,
            [
                "1 paragraph folded, all of them in the page",
                "2 headings, 2 paragraphs and 2 entries folded, all of them in the page"
            ]
        );
        let mut before = page.clone();
        let at = page.iter().position(|l| l.starts_with("[unlink")).unwrap();
        before[at] = "No page is referenced.".into();
        let marked = page_rows(&page, Some(&before), None, Some(&sections_of("doc")));
        // The link kept in the block: the reader follows it.
        let linked = Prose::Para(vec![crate::blocks::prose::line_of(
            "[unlink(2)](man:unlink.2)",
        )]);
        assert!(marked.contains(&(Mark::Changed, linked)));
        assert!(page_rows(&page, None, None, None)
            .iter()
            .all(|(m, _)| *m != Mark::Folded));
    }

    /// The after-preview shows at most its limit of blocks, the rest said as folded by kind. The
    /// control: within the limit nothing is folded.
    #[test]
    fn a_page_preview_folds_by_block_beyond_its_limit() {
        let before = md(PAGE);
        let entries: String = (0..10)
            .map(|k| format!("`E{k}` (0x8002000{k})\n\n> Error {k}.\n\n"))
            .collect();
        let after = md(&PAGE.replace("# SEE ALSO", &format!("{entries}# SEE ALSO")));
        let diff = line_diff(&before, &after);
        let (rows, folded) = preview_page(&diff, 8);
        assert_eq!(rows.len(), 8);
        assert_eq!(
            folded.as_deref(),
            Some("2 more entries folded here, all of them in the result")
        );
        assert_eq!(preview_page(&diff, 10).1, None);
        assert_eq!(
            crate::words::page_more([0, 1, 7, 0]),
            "8 more folded here, 1 paragraph and 7 entries, all of them in the result"
        );
    }

    /// The card shows what a preview removes and adds, no line around them, at most its limit and
    /// the rest said folded. The control: within the limit nothing is folded.
    #[test]
    fn a_preview_shows_what_it_changes_and_folds_the_rest() {
        let l = |kind, text: &str| DiffLine {
            kind,
            text: text.into(),
        };
        let lines = vec![
            l(DiffKind::Same, "/* evidence */"),
            l(DiffKind::Removed, "int32_t f();"),
            l(DiffKind::Added, "int32_t f(int a);"),
            l(DiffKind::Skipped, "3 line(s) the same"),
            l(DiffKind::Added, ".Sh RETURN VALUES"),
        ];
        let (shown, folded) = preview_lines(&lines, 2);
        assert_eq!(
            shown,
            vec![
                (Mark::Removed, "int32_t f();".to_string()),
                (Mark::Added, "int32_t f(int a);".to_string())
            ]
        );
        assert!(folded.is_some_and(|f| f.starts_with("1 more")));
        assert_eq!(preview_lines(&lines, 10).1, None);
    }
}
