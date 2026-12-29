//! Function-step and reading vocabulary shared by the GUI and MCP.
//! These functions word API answers; they make no progress or completeness decisions.
use crate::{Held, Reading, ReadingItem, Step, StepState, Steps};

mod model_run;
mod plain;
pub use model_run::{model_run, review_model_run};
pub use plain::{layout_key, layout_keys, layout_row, plain, precise};

/// The function manual's sections, in page order, and the documentation step that fills each.
/// Sections made from the name or prototype have no documentation step of their own.
/// This is also the definition of which function steps are documentation.
pub fn manual_sections() -> &'static [(&'static str, Option<&'static str>)] {
    &[
        ("NAME", None),
        ("SYNOPSIS", None),
        ("DESCRIPTION", Some("doc")),
        ("RETURN VALUES", Some("errors")),
        ("ERRORS", Some("errors")),
        ("SEE ALSO", Some("see_also")),
    ]
}

/// Whether a function step fills documentation in the manual.
pub fn documentation(kind: &str) -> bool {
    manual_sections().iter().any(|(_, by)| *by == Some(kind))
}

/// A list group, by its id: `ready`, `exhausted`, `in_progress`, `untouched`, `contradicts`,
/// `linked`, `system`, and the internal view's `named` and `unnamed`.
pub fn group(id: &str) -> String {
    match id {
        "ready" => "ready".into(),
        "exhausted" => "your move".into(),
        "in_progress" | "untouched" => "later".into(),
        "linked" => "not yours: libc declares it".into(),
        "system" => "not yours: system processes only".into(),
        "contradicts" => "conflicts".into(),
        "named" => "not exported, named".into(),
        "unnamed" => "not exported, no name yet".into(),
        other => plain(&other.replace('_', " ")),
    }
}

/// An argument by its index, counted from 0 in atlas-api: `argument 1` for 0.
pub fn argument(index: usize) -> String {
    format!("argument {}", index + 1)
}

/// A step's label, by its kind and position: an argument's is `argument N`.
pub fn step_label(kind: &str, position: Option<usize>, label: &str) -> String {
    match (kind, position) {
        ("param", Some(p)) => argument(p),
        ("arity", _) => "argument count".into(),
        ("see_also", _) => "see also".into(),
        ("doc", _) => "description".into(),
        _ => plain(label),
    }
}

/// A step's label, as its row, its form and its evidence say it.
pub fn step(s: &crate::Step) -> String {
    step_label(&s.kind, s.position, &s.label)
}

/// A page of a tree as a person names it: `lib/libc/sys/rename.2` is `rename(2)`; a page named
/// so already, or a file that is no page, as it is.
pub fn page(path: &str) -> String {
    let (path, line) = match path.rsplit_once(':') {
        Some((p, l)) if l.chars().all(|c| c.is_ascii_digit()) && !l.is_empty() => (p, Some(l)),
        _ => (path, None),
    };
    let file = path.rsplit('/').next().unwrap_or(path);
    if let Some((name, section)) = file.rsplit_once('.') {
        if section.len() == 1 && section.chars().all(|c| c.is_ascii_digit()) {
            return format!("{name}({section})");
        }
    }
    match line {
        Some(l) => format!("{file}, line {l}"),
        None => file.to_string(),
    }
}

/// A variadic function's arguments: `2, then a variable list`.
pub fn variadic(fixed: u64) -> String {
    format!("{fixed}, then a variable list")
}

/// What a step holds, as its row in the step list says it (board `Main`): `sceKernelRename`,
/// `int`, `2`, `const char *from`, `rename(2), 4 paragraphs`, `3 pages`, `yes`.
pub fn held(kind: &str, h: &Held) -> String {
    match h {
        Held::Name { name, .. } => name.clone(),
        Held::Type { ty } => ty.clone(),
        Held::Count { count: n, .. } => n.to_string(),
        Held::Variadic { fixed } => variadic(*fixed),
        Held::Param { name, ty } => match (ty, name) {
            (Some(t), Some(n)) => crate::declared(t, n),
            (Some(t), None) => format!("{t}, no name yet"),
            (None, Some(n)) => format!("{n}, no type yet"),
            (None, None) => String::new(),
        },
        Held::Text { text } => {
            let first = text.lines().next().unwrap_or_default();
            if first.chars().count() > 40 {
                let cut: String = first.chars().take(39).collect();
                format!("{}…", cut.trim_end())
            } else {
                first.to_string()
            }
        }
        Held::Pulled {
            page: p,
            paragraphs,
            by_entry,
            ..
        } => {
            let n = if *by_entry {
                count(*paragraphs as u64, "entry", "entries")
            } else {
                count(*paragraphs as u64, "paragraph", "paragraphs")
            };
            match p {
                Some(p) => format!("{}, {n}", page(p)),
                None => format!("FreeBSD's page, {n}"),
            }
        }
        Held::Listed { items } if kind == "see_also" => count(items.len() as u64, "page", "pages"),
        Held::Listed { items } => items.join(", "),
        Held::Ready => "yes".into(),
        Held::Libc { prototype } => prototype.clone(),
    }
}

/// `n` and its noun, singular or plural.
fn count(n: u64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The default step to show, allowing the GUI to supply its own skipped steps.
pub fn next_step(steps: &Steps, skipped: impl Fn(&Step) -> bool) -> Option<usize> {
    let candidate = |s: &Step| s.state != StepState::Done && !skipped(s);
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
                .position(|s| s.kind == "ready" && s.state != StepState::Done)
        })
}

/// The capitalised label drawn in the GUI's step list.
pub fn step_row_label(s: &Step) -> String {
    let words = step(s);
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => words,
    }
}

pub const SKIPPED_STEP: &str = "skipped by you · go to it";

/// A step row's value. `Current` is the row currently shown by the viewer.
pub fn step_row_value(s: &Step, state: StepState) -> String {
    match state {
        StepState::Done => s
            .held
            .as_ref()
            .map_or_else(|| plain(&s.text), |h| held(&s.kind, h)),
        StepState::Current => "now".into(),
        StepState::Todo => "not yet".into(),
        StepState::Waiting => "waiting for a measurement".into(),
        StepState::Unsourced => "written, no source yet: a save refuses it".into(),
    }
}

pub fn reading_title(reading: &Reading) -> String {
    format!("Reading · {} open", reading.open())
}

pub fn reading_label(item: &ReadingItem) -> String {
    format!(
        "{} · {}",
        item.label,
        if item.settled() { "settled" } else { "open" }
    )
}

pub fn reading_needs(item: &ReadingItem) -> Option<String> {
    if item.stale.is_some() {
        return Some("Needs re-reading in the current C".into());
    }
    (!item.settled()).then(|| {
        format!(
            "Needs {}",
            item.needs
                .iter()
                .map(|n| n.words())
                .collect::<Vec<_>>()
                .join(", ")
        )
    })
}

/// Stable key for leaving a form step open through Edit::ReadingOpen. Reading keys and
/// step keys share one annotations record, while each keeps its own open state.
pub fn step_key(step: &Step) -> String {
    step_key_of(&step.kind, step.position)
}

/// [`step_key`] of the step of `kind` at `position`.
pub fn step_key_of(kind: &str, position: Option<usize>) -> String {
    match position {
        Some(position) => format!("step:{kind}:{position}"),
        None => format!("step:{kind}"),
    }
}

/// The label of what a reading key names, for a key no item of the function has any more.
pub fn gone_label(key: &str) -> String {
    let (kind, name) = key.split_once(':').unwrap_or(("", key));
    match kind {
        "function" => format!("fn_{}", name.trim_start_matches("0x")),
        "global" => format!("global {name}"),
        "step" => {
            let (step, position) = match name.split_once(':') {
                Some((step, position)) => (step, position.parse().ok()),
                None => (name, None),
            };
            step_label(step, position, step)
        }
        _ => name.into(),
    }
}

pub fn left_open(reason: &str) -> String {
    format!("Left open: {reason}")
}

pub fn reading_reason(item: &ReadingItem) -> Option<String> {
    if let Some(stale) = &item.stale {
        Some(format!(
            "Stale reason ({}): {}",
            stale.status.words(),
            stale.reason
        ))
    } else if item.settled() {
        None
    } else {
        item.left_open.as_ref().map(|reason| left_open(reason))
    }
}

/// A copied choice whose evidence needs a reading in the destination image.
pub fn taken_part(holder: &str, part: &str) -> String {
    let part = match part {
        "returns" => "return type",
        "returns_doc" => "return description",
        "doc" => "description",
        "freebsd_page" => "manual page match",
        "arity" => "argument count",
        "structure" => "structure name",
        "function" => "name",
        other => other,
    };
    format!("{holder} · {part}")
}

/// An offer whose reading on the platform `on` was not checked (atl-107.68): `of` is the platform
/// whose entry it takes, the one to mark ready.
pub fn take_not_checked(of: &str, on: &str) -> String {
    format!(
        "What is left to read on {on} has not been checked yet: it is checked once {of}'s entry is \
         marked ready, and when it is taken."
    )
}

/// A take tried on the platform `on`, where the function's C could not be read (atl-107.68).
pub fn take_unread(on: &str) -> String {
    format!(
        "The function's C could not be read on {on}, so what it leaves to read there is not known."
    )
}

/// Shared by the platform offer and the result of taking it: `of`'s entry taken to the platform
/// `on`, both as the reader names them.
pub fn take_reading(reading: &crate::TakeReading, of: &str, on: &str) -> String {
    use crate::TakeReading;
    match reading {
        TakeReading::NotChecked => take_not_checked(of, on),
        TakeReading::Checked { open } => taken_open(open),
        TakeReading::Unread { open } if open.is_empty() => take_unread(on),
        TakeReading::Unread { open } => format!("{} {}", taken_open(open), take_unread(on)),
    }
}

/// What a take was found to leave to read; nothing where that is nothing.
fn taken_open(items: &[ReadingItem]) -> String {
    if items.is_empty() {
        return String::new();
    }
    format!(
        "Left open: {}. Needs a reading in this platform's image.",
        items
            .iter()
            .map(|i| i.label.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    )
}

/// Why a mark was refused where the pull request's head could not be asked (atl-107.65).
pub fn mark_not_recorded(why: &str) -> String {
    format!(
        "Nothing was recorded: the pull request's head now could not be asked ({why}). Try again."
    )
}

/// What stands for an answer of a review that orbatlas failed to make: asked again, it is made
/// again (atl-107.65).
pub const REVIEW_READ_FAILED: &str = "reading it failed: orbatlas's own error";

/// Large changed middles use a bounded replacement display, retaining both complete texts.
pub const REVIEW_ALIGNMENT_FALLBACK: &str =
    "Large C change: the changed middle is shown as a replacement; common ends are retained.";

#[cfg(test)]
mod tests {
    use super::*;

    /// atl-107.71: a step's row writes the name inside a function pointer. The controls: a plain
    /// pointer and a value, which have it beside the type.
    #[test]
    fn a_held_parameter_is_written_as_c_declares_it() {
        for (ty, said) in [
            ("void *(*)(void *)", "void *(*start)(void *)"),
            ("const char *", "const char *start"),
            ("int32_t", "int32_t start"),
        ] {
            let h = Held::Param {
                name: Some("start".into()),
                ty: Some(ty.into()),
            };
            assert_eq!(said, held("param", &h));
        }
    }
}
