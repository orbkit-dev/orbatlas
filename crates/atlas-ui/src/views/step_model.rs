//! ATL-55.4: what the step card, the step list and the result panel draw of a function, made from
//! atlas-api's answers: which step is next, what blocks ready, each step's question and row, the
//! result's lines with what changed marked and the C++ spelling folded, and an after-preview's
//! lines. Pure functions of plain data, so each rule is tested apart from egui.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use atlas_api::{DiffKind, DiffLine, FunctionId, Origin, Step, StepState, Steps};

use crate::atoms::Mark;
use crate::blocks::RowState;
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
    let candidate = |s: &Step| open(s) && !skipped_in(steps, skipped, s);
    if let Some(c) = steps.current.filter(|c| {
        steps
            .steps
            .get(*c)
            .is_some_and(|s| candidate(s) && s.kind != "ready")
    }) {
        return Some(c);
    }
    steps
        .steps
        .iter()
        .position(|s| candidate(s) && s.kind != "ready")
        .or_else(|| {
            steps
                .steps
                .iter()
                .position(|s| s.kind == "ready" && open(s))
        })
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
    }
}

/// A step's label as the step list says it, capitalised: `Argument 2`, `See also`.
pub fn row_label(s: &Step) -> String {
    let words = crate::words::step(s);
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => words,
    }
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

/// Where a step stands in the list, the step now shown apart.
pub fn row_state(s: &Step, skipped: bool, now: bool) -> RowState {
    if now {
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
    match state {
        // ATL-55.12b: the value held, as board Main's rows say it; the backend's text only where
        // it says no value.
        RowState::Done => s.held.as_ref().map_or_else(
            || crate::words::plain(&s.text),
            |h| crate::words::held(&s.kind, h),
        ),
        RowState::Now => "now".into(),
        RowState::Skipped => "skipped by you · go to it".into(),
        RowState::Waiting => "waiting for a measurement".into(),
        RowState::Unsourced => "written, no source yet: a save refuses it".into(),
        RowState::Todo => "not yet".into(),
    }
}

/// The C++ spelling's three lines, folded into one (docs/ui/redesign.md 11.1): the result shows
/// the C declaration; what is folded says how many lines and that all of them are in the file.
const CXX: &str = "#ifdef __cplusplus";

/// Which lines of `now` are not in `before`: the longest common subsequence of the two, the rest
/// of `now` marked.
fn added(before: &[String], now: &[String]) -> Vec<bool> {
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
    let mut out = vec![true; m];
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if before[i] == now[j] {
            out[j] = false;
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
pub fn sections_of(kind: &str) -> &'static [&'static str] {
    match kind {
        "doc" => &["NAME", "DESCRIPTION"],
        "errors" => &["RETURN VALUES", "ERRORS"],
        "see_also" => &["SEE ALSO"],
        _ => &[],
    }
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

/// A manual page's lines, rendered to Markdown by the pinned mandoc, as the Manual view shows
/// their text, set in as mandoc sets it in ([`crate::blocks::prose::shown_line`]: no markup, links
/// as their text, a tag's text and a display set in, a list's mark): what the result and the
/// after-preview draw of a page. A fold's words are the panel's own and stay.
pub fn shown_as_page(lines: &mut [(Mark, String)]) {
    for (mark, text) in lines.iter_mut() {
        if *mark != Mark::Folded {
            *text = page_line(text);
        }
    }
}

/// One line of a rendered page as the page shown line by line shows it.
pub fn page_line(markdown: &str) -> String {
    crate::blocks::prose::shown_line(markdown)
}

/// Whether a step's material is the manual page (docs/ui/redesign.md 11.4): the documentation
/// steps show it as their result, the prototype steps the header.
pub fn documentation(kind: &str) -> bool {
    matches!(kind, "doc" | "errors" | "see_also")
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let shown = result_lines(&page, None, None, Some(sections_of("doc")));
        assert_eq!(shown.len(), 5, "{shown:?}");
        assert_eq!(shown[4].0, Mark::Folded);
        assert!(shown[4].1.starts_with("4 line(s) folded"));
        let mut before = page.clone();
        before[7] = "Another page.".into();
        let marked = result_lines(&page, Some(&before), None, Some(sections_of("doc")));
        assert!(marked.contains(&(Mark::Changed, "No page is referenced.".to_string())));
        assert_eq!(result_lines(&page, None, None, None).len(), page.len());
    }

    /// A rendered page's lines are drawn as the Manual view shows their text: the heading's words,
    /// no Markdown, a link as its text; a fold's words stay. The control: the Markdown itself is
    /// not what is drawn.
    #[test]
    fn a_page_s_lines_are_drawn_as_the_manual_view_shows_them() {
        let mut lines = vec![
            (Mark::Plain, "# NAME".to_string()),
            (
                Mark::Changed,
                "**sceTinyTakesPath** - not described".to_string(),
            ),
            (Mark::Plain, "[open(2)](man:open.2)".to_string()),
            (Mark::Plain, "*int32\\_t*  ".to_string()),
            (
                Mark::Folded,
                "4 line(s) folded, all of them in the page".to_string(),
            ),
        ];
        let markdown = lines.clone();
        shown_as_page(&mut lines);
        let text: Vec<&str> = lines.iter().map(|(_, t)| t.as_str()).collect();
        assert_eq!(
            text,
            [
                "NAME",
                "sceTinyTakesPath - not described",
                "open(2)",
                "int32_t",
                "4 line(s) folded, all of them in the page"
            ]
        );
        assert_eq!(lines[1].0, Mark::Changed, "the marks stay");
        assert_ne!(lines, markdown);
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
