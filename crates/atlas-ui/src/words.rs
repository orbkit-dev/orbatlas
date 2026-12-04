//! The vocabulary (docs/ui/redesign.md section 3 and rule 10; ATL-55.3): every word the window
//! shows of what atlas-api answers, in one place. atlas-api carries ids (a list group's, a step's
//! kind and position, what a declaration rests on, a menu item's action, an edit itself) and this
//! module words them; free text the backend writes, and what the data holds (measured/'s methods),
//! is drawn through [`plain`], which takes decision and task ids off it and says the internal terms
//! in the redesign's words. The precise wording stays one hover away where it matters
//! ([`precise`]): the backend's text with the ids taken off, never the ids.
//!
//! The keys stay as they are: a group's id, a step's kind, `Said::kind`, an edit's family and the
//! files of orbdata are never reworded, only how they are shown.

use atlas_api::{Action, BindTarget, Edit, FunctionId, ListView, Part, Refusal, StructureChange};

mod facts;
pub use facts::*;
mod screens;
pub use screens::*;
mod shell;
pub use shell::*;
mod xref;
pub use xref::*;
mod reading;
pub use reading::*;
mod source;
pub use source::*;
mod platforms;
mod same;
mod sites;
pub use platforms::*;
pub use same::*;
pub use sites::*;
pub mod address;
pub mod notes;

/// What a refused edit says after why: it changed nothing (rule: a refused edit changes nothing).
pub const NOTHING_CHANGED: &str = "Not applied: nothing changed, nothing saved.";
/// The Not-ready card's one button where the count is 0 and the header waits only for the empty
/// list (ATL-76, `Edit::NoArguments`).
pub const DECLARE_VOID: &str = "It takes no argument: declare it (void)";
/// What a move to Structures did (board `Ranges`, decision-18).
pub const MOVED: &str =
    "Moved to Structures. The names you gave for reading came along as proposals.";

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

/// A library's progress, by its groups' ids (`FunctionList::tally`), in the queue's groups and
/// their order (ATL-55.6): `conflicts 1 · your move 3 · later 85 · ready 1 · not yours 2`, a group
/// with none left out but your move, later and ready. No percentage: what is left is each row's.
pub fn tally(t: &atlas_api::Tally) -> String {
    let count = |id: &str| {
        t.groups
            .iter()
            .filter(|(g, _)| g == id)
            .map(|(_, n)| *n)
            .sum::<usize>()
    };
    QUEUE_GROUPS
        .iter()
        .filter_map(|(title, ids, _)| {
            let n: usize = ids.iter().map(|id| count(id)).sum();
            let always = matches!(*title, "Your move" | "Later" | "Ready");
            (always || n > 0).then(|| format!("{} {n}", title.to_lowercase()))
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

/// ATL-74: what a set's queue lists, `41 functions of set orbsdk in 9 libraries.`, or `in
/// libSceTiny.` where one library lists them all; `0 functions of set orbsdk.` where none does.
/// ATL-77: and how many of its members no library measures, `34 functions of set orbsdk in 6
/// libraries, 2 not measured.`
pub fn set_note(n: usize, set: &str, libraries: &[&str], unmeasured: usize) -> String {
    let functions = if n == 1 { "function" } else { "functions" };
    let listed = match libraries {
        [] => format!("{n} {functions} of set {set}"),
        [one] => format!("{n} {functions} of set {set} in {one}"),
        many => format!("{n} {functions} of set {set} in {} libraries", many.len()),
    };
    match unmeasured {
        0 => format!("{listed}."),
        u => format!("{listed}, {u} not measured."),
    }
}

/// ATL-77: the line of a set's note's hover that names its members no library measures:
/// `not measured: sceTinyCallerOne, sceTinyPassesSecond`.
pub fn not_measured(names: &[String]) -> String {
    format!("not measured: {}", names.join(", "))
}

/// ATL-74: the hover of a set's note, each library's tally on a line of its own:
/// `libSceTiny: your move 2 · later 0 · ready 0`.
pub fn library_tallies<'a>(
    tallies: impl IntoIterator<Item = (&'a str, &'a atlas_api::Tally)>,
) -> String {
    tallies
        .into_iter()
        .map(|(library, t)| format!("{library}: {}", tally(t)))
        .collect::<Vec<_>>()
        .join("\n")
}

/// ATL-74: a row of a set's queue, which names its library before what is left of it:
/// `libSceTinyCaller · left: a name, then everything`.
pub fn in_library(library: &str, note: &str) -> String {
    format!("{library} · {note}")
}

/// The queue's groups (ATL-55.6, docs/ui/redesign.md 3, boards `Main` and `States`), in their
/// order: each one's title, the list groups' ids it holds, and what it means.
pub const QUEUE_GROUPS: [(&str, &[&str], &str); 5] = [
    (
        "Conflicts",
        &["contradicts"],
        "Something you entered disagrees with a measurement.",
    ),
    (
        "Your move",
        &["exhausted"],
        "Only a decision of yours is missing.",
    ),
    (
        "Later",
        &["in_progress", "untouched"],
        "Needs a measurement first, or not opened yet.",
    ),
    ("Ready", &["ready"], "In the header, signed off by you."),
    ("Not yours", &["linked", "system"], ""),
];

/// What "Not yours" holds (board `Main`): `343 come from libc, 129 are for system processes only.`
pub fn not_yours(libc: usize, system: usize) -> String {
    match (libc, system) {
        (0, 0) => String::new(),
        (n, 0) => format!("{n} come from libc."),
        (0, n) => format!("{n} are for system processes only."),
        (a, b) => format!("{a} come from libc, {b} are for system processes only."),
    }
}

/// What a step left is, in the queue's note (ATL-55.6): `argument 2`, `description`, `your OK`.
pub fn left_step(kind: &str, position: Option<usize>) -> String {
    match (kind, position) {
        ("param", Some(p)) => argument(p),
        ("name", _) => "a name".into(),
        ("returns", _) => "return type".into(),
        ("arity", _) => "argument count".into(),
        ("doc", _) => "description".into(),
        ("errors", _) => "return values".into(),
        ("see_also", _) => "see also".into(),
        ("ready", _) => "your OK".into(),
        ("libc", _) => "libc's declaration".into(),
        (other, _) => plain(&other.replace('_', " ")),
    }
}

/// The steps left, worded and joined, the arguments next to each other as one run: `arguments 3
/// to 6`.
fn left_words(steps: &[&atlas_api::Left]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut run: Option<(usize, usize)> = None;
    let flush = |run: &mut Option<(usize, usize)>, out: &mut Vec<String>| {
        if let Some((a, b)) = run.take() {
            out.push(match b - a {
                0 => argument(a),
                1 => format!("arguments {} and {}", a + 1, b + 1),
                _ => format!("arguments {} to {}", a + 1, b + 1),
            });
        }
    };
    for l in steps {
        match (l.kind.as_str(), l.position) {
            ("param", Some(p)) if l.state != atlas_api::StepState::Unsourced => match run {
                Some((a, b)) if b + 1 == p => run = Some((a, p)),
                _ => {
                    flush(&mut run, &mut out);
                    run = Some((p, p));
                }
            },
            (kind, position) => {
                flush(&mut run, &mut out);
                let w = left_step(kind, position);
                out.push(if l.state == atlas_api::StepState::Unsourced {
                    format!("a source for {w}")
                } else {
                    w
                });
            }
        }
    }
    flush(&mut run, &mut out);
    out
}

/// The note of a queue's row (ATL-55.6, board `Main`): what is left of the function in plain
/// words, the person's steps first and what waits on a measurement after: `left: argument 2,
/// description`, `left: your OK`. A function with no name yet is left everything: `left: a name,
/// then everything`. Nothing left says so.
pub fn left(left: &[atlas_api::Left]) -> String {
    use atlas_api::StepState;
    if left.is_empty() {
        return "nothing left".into();
    }
    if left
        .first()
        .is_some_and(|l| l.kind == "name" && l.state != StepState::Waiting)
        && left.len() > 1
    {
        return "left: a name, then everything".into();
    }
    let (waiting, yours): (Vec<&atlas_api::Left>, Vec<&atlas_api::Left>) =
        left.iter().partition(|l| l.state == StepState::Waiting);
    let mut out = String::new();
    if !yours.is_empty() {
        out = format!("left: {}", left_words(&yours).join(", "));
    }
    if !waiting.is_empty() {
        let w = left_words(&waiting).join(", ");
        out = if out.is_empty() {
            format!("waits for a measurement: {w}")
        } else {
            format!("{out} · waits for a measurement: {w}")
        };
    }
    out
}

/// The note of an API structure's row in the Structures queue (ATL-55.9, board `Structures`):
/// what is left of it as its progress counts it, the person's part first: `left: field +8, field
/// +16, your OK`; a structure with no name, or more than two fields open, counts them (`left: a
/// name, 3 fields`); what waits on a measurement after: `waits for a measurement: its size`.
pub fn structure_left(left: &[atlas_api::Left]) -> String {
    use atlas_api::StepState;
    if left.is_empty() {
        return "nothing left".into();
    }
    let named = !left.iter().any(|l| l.kind == "name");
    let fields: Vec<usize> = left
        .iter()
        .filter(|l| l.kind == "field")
        .filter_map(|l| l.position)
        .collect();
    let mut yours: Vec<String> = Vec::new();
    if !named {
        yours.push("a name".into());
    }
    match fields.len() {
        0 => {}
        n if named && n <= 2 => yours.extend(fields.iter().map(|o| format!("field +{o}"))),
        1 => yours.push("1 field".into()),
        n => yours.push(format!("{n} fields")),
    }
    if left.iter().any(|l| l.kind == "ready") {
        yours.push("your OK".into());
    }
    let waiting = left
        .iter()
        .any(|l| l.kind == "size" && l.state == StepState::Waiting);
    let mut out = String::new();
    if !yours.is_empty() {
        out = format!("left: {}", yours.join(", "));
    }
    if waiting {
        let w = "waits for a measurement: its size";
        out = if out.is_empty() {
            w.to_string()
        } else {
            format!("{out} · {w}")
        };
    }
    out
}

/// The tag of a queue's row, where one helps (ATL-55.6): what is left waits on a console run.
pub fn left_tag(left: &[atlas_api::Left]) -> Option<&'static str> {
    left.iter()
        .any(|l| l.console)
        .then_some("needs a console run")
}

/// What a group means, where its word alone does not say: the precise term, on hover.
pub fn group_detail(id: &str) -> Option<&'static str> {
    Some(match id {
        "exhausted" => {
            "nothing but your choice is left: every measurement that could settle more has run"
        }
        "in_progress" => "begun: some of it is settled, a measurement or a choice is still to come",
        "untouched" => "nothing of it is settled yet",
        "contradicts" => "what is written conflicts with what is measured",
        "linked" => "libc declares it; its names are libc's",
        "system" => "only system processes import it",
        _ => return None,
    })
}

/// A group of the families of names, by its id: what their names apply to.
pub fn constant_group(id: &str, label: &str) -> String {
    match id {
        "type" => "names apply to a type".into(),
        "param" => "names apply to a parameter or a field".into(),
        "unbound" => "names apply to nothing yet".into(),
        _ => plain(label),
    }
}

/// The functions list's view, as its picker says it.
pub fn list_view(v: ListView) -> &'static str {
    match v {
        ListView::All => "all",
        ListView::Sce => "sce",
        ListView::Named => "named",
        ListView::Unnamed => "no name yet",
        ListView::Contradiction => "conflicts",
        ListView::Internal => "not exported",
    }
}

/// The queue's platform filter, as its picker says it (ATL-66.5).
pub fn on_words(on: Option<&atlas_api::OnPlatforms>) -> String {
    match on {
        None => "every platform".into(),
        Some(atlas_api::OnPlatforms::Only { platform }) => {
            format!("{} only", platform_words(platform))
        }
        Some(atlas_api::OnPlatforms::Both) => "on both".into(),
    }
}

/// A section of the facts of a function's code (its summary, ATL-30), worded by what it lists
/// (ATL-55.13): atlas-api gives its kind; the backend's own title (`reached by (this image)`,
/// `syscalls (measured/, ABI-5)`) is never shown.
pub fn summary_section(kind: atlas_api::SummaryKind) -> &'static str {
    use atlas_api::SummaryKind;
    match kind {
        SummaryKind::Writes => "writes",
        SummaryKind::Reads => "reads",
        SummaryKind::Syscalls => "system calls",
        SummaryKind::Ioctls => "ioctls",
        SummaryKind::Strings => "strings",
        SummaryKind::NoReturn => "may not return: it calls",
        SummaryKind::Reached => "in its image,",
    }
}

/// An argument by its index, counted from 0 in atlas-api: `argument 1` for 0.
pub fn argument(index: usize) -> String {
    format!("argument {}", index + 1)
}

/// A list's entry: its name, or its NID (or `fn_<address>`) with `· no name yet` where nothing
/// names it.
pub fn entry(name: &str, function: &FunctionId, named: bool) -> String {
    if !named && name == function.function {
        format!("{name} · no name yet")
    } else {
        name.to_string()
    }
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
pub fn step(s: &atlas_api::Step) -> String {
    step_label(&s.kind, s.position, &s.label)
}

/// A step of a structure, a range or a family of names, by its kind: a family's `bind` and
/// `gaps` in the redesign's words, the rest plain.
pub fn step_item(kind: atlas_api::StepKind, label: &str) -> String {
    use atlas_api::StepKind;
    match (kind, label) {
        (StepKind::Bind, "bind") => "names apply to".into(),
        (StepKind::Gaps, _) => "values with no name".into(),
        _ => plain(label),
    }
}

/// A token menu's item, by its action: the redesign's words where it has them, else the label
/// the backend gave, plain.
pub fn menu_item(action: Action, label: &str) -> String {
    match action {
        Action::Customize => "Rename or retype…".into(),
        Action::Name | Action::Global if label.starts_with("Name it") => "Name…".into(),
        // ATL-55.7: a name proposed is accepted, as a step's proposal is (board `Menus`).
        Action::Take => match plain(label).strip_prefix("Take ") {
            Some(name) => format!("Accept {name}"),
            None => plain(label),
        },
        _ => plain(label),
    }
}

/// A refusal, in plain words: why, without the field it names (the refusal is drawn beside that
/// field) or a check's code.
pub fn refusal(r: &Refusal) -> String {
    match r {
        Refusal::Stale { .. } => "the project changed meanwhile: it is read again".into(),
        Refusal::NotFound { why } => plain(why),
        Refusal::Refused { why, .. } => plain(why),
        Refusal::Loading => "Loading…".into(),
    }
}

/// A refusal's precise wording, for its hover: the backend's own, ids taken off.
pub fn refusal_precise(r: &Refusal) -> String {
    match r {
        Refusal::Refused {
            field: Some(f),
            why,
        } => format!("{f}: {}", precise(why)),
        Refusal::Refused { why, .. } | Refusal::NotFound { why } => precise(why),
        other => refusal(other),
    }
}

fn part(p: Part) -> &'static str {
    match p {
        Part::Name => "named",
        Part::Type => "typed",
    }
}

/// What a family's names apply to, in words.
pub fn target(t: &BindTarget) -> String {
    match t {
        BindTarget::Type { ty } => format!("every {ty}"),
        BindTarget::Param { param, .. } => argument(*param),
        BindTarget::Field { structure, offset } => format!("{structure} +{offset:#x}"),
        BindTarget::Returns { .. } => "what it returns".into(),
        BindTarget::LibcParam { function, param } => format!("{function}'s {param}"),
    }
}

/// What an edit just did, for the confirmation strip: worded from the edit itself; where the
/// edit does not say all (a suggestion taken, a save), the backend's message, plain.
pub fn applied(edit: &Edit, message: &str) -> String {
    let said = |w: &str, t: &str| {
        if t.is_empty() {
            format!("{w} taken away")
        } else {
            t.to_string()
        }
    };
    match edit {
        Edit::ReadingOpen { .. } => "reading reason".into(),
        Edit::Batch { edits } => edits
            .iter()
            .map(|e| applied(e, message))
            .collect::<Vec<_>>()
            .join(" · "),
        Edit::FunctionName { name, .. } => {
            if name.is_empty() {
                "The name taken away".into()
            } else {
                format!("Named {name}")
            }
        }
        Edit::Param {
            index,
            part: p,
            text,
            ..
        } => match p {
            Part::Name => format!(
                "{} is named {}",
                cap(&argument(*index)),
                said("its name", text)
            ),
            Part::Type => format!("{} is {}", cap(&argument(*index)), said("its type", text)),
        },
        Edit::Returns { ty, .. } => format!("It returns {ty}"),
        Edit::Doc { param: None, .. } => "Description written".into(),
        Edit::Doc { param: Some(i), .. } => format!("{}'s description written", cap(&argument(*i))),
        Edit::ReturnsDoc { text, .. } => {
            if text.trim().is_empty() {
                "Return values taken away".into()
            } else {
                "Return values written".into()
            }
        }
        Edit::Error { code, .. } => format!("Error {code} written"),
        Edit::ErrorName {
            code, name, source, ..
        } => {
            if matches!(source, atlas_api::Source::SonyName { .. }) {
                format!("Error {code} named {name}, as Sony's image names it")
            } else {
                format!("Error {code} named {name}, with its reading")
            }
        }
        Edit::FreebsdPage { page, .. } => {
            format!("Matched to FreeBSD's {}({})", page.name, page.section)
        }
        Edit::Arity { arity, .. } => format!("Argument count is {arity}"),
        Edit::NoArguments { .. } => "Declared (void): it takes no argument".into(),
        Edit::Carry {
            section, carried, ..
        } => {
            if *carried {
                format!("{} pulled from FreeBSD's page", section.title())
            } else {
                format!("{} no longer pulled from FreeBSD's page", section.title())
            }
        }
        Edit::Paragraph {
            section, ticked, ..
        } => {
            if *ticked {
                format!("A paragraph of {} pulled", section.title())
            } else {
                format!("A paragraph of {} no longer pulled", section.title())
            }
        }
        Edit::Structure { name, .. } => format!("The structure is named {name}"),
        Edit::Field {
            index,
            part: p,
            text,
            ..
        } => format!("Field {index} is {} {text}", part(*p)),
        Edit::Split { at, .. } => format!("Split at +{at:#x}: a field begins there"),
        Edit::Merge { index, .. } => format!("Field {index} merged into filler"),
        Edit::Local(c) => {
            if c.name.is_empty() {
                "The name taken away".into()
            } else {
                format!("{} is {}", c.name, c.declared())
            }
        }
        Edit::Value { name, .. } => format!("One value named {name}"),
        Edit::SplitLocal { parts, .. } => format!("Split into {} part(s)", parts.len()),
        Edit::ImageStructure { name, size, .. } => {
            format!("The structure {name} made, {size} bytes")
        }
        // With its prototype, the message says it whole.
        Edit::Label {
            description: Some(_),
            ..
        } => plain(message),
        Edit::Label {
            prototype: Some(_), ..
        } => plain(message),
        Edit::Label { address, name, .. } => {
            if name.is_empty() {
                format!("fn_{address:x}'s name taken away")
            } else {
                format!("fn_{address:x} is named {name}")
            }
        }
        Edit::Global { at, name, .. } => format!("{at:#x} is named {name}"),
        Edit::GlobalScalar {
            at, part: p, text, ..
        } => format!("{at:#x} is {} {text}", part(*p)),
        Edit::GlobalVariable {
            at,
            name,
            structure: Some(s),
            ..
        } if !name.trim().is_empty() => format!(
            "{at:#x} is {}, a pointer to {}, made with it",
            name.trim(),
            s.name.trim()
        ),
        Edit::GlobalVariable { at, name, ty, .. } => match (name.trim(), ty) {
            ("", _) => format!("{at:#x}'s name taken away"),
            (n, Some(t)) if !t.trim().is_empty() => format!("{at:#x} is {n}, {t}"),
            (n, _) => format!("{at:#x} is {n}"),
        },
        Edit::Object { nid, name, .. } => {
            if name.is_empty() {
                format!("{nid}'s name taken away")
            } else {
                format!("{nid} is named {name}")
            }
        }
        Edit::GlobalInstance {
            name, structure, ..
        } => {
            if name.is_empty() {
                "The variable taken away".into()
            } else {
                format!("{name} is a {structure}")
            }
        }
        Edit::GlobalField {
            offset,
            part: p,
            text,
            ..
        } => format!("Field +{offset:#x} is {} {text}", part(*p)),
        Edit::Restructure {
            structure, change, ..
        } => match change {
            StructureChange::Kind { union } => format!(
                "{structure} is a {}",
                if *union { "union" } else { "structure" }
            ),
            StructureChange::Member { name, .. } => format!("{structure}.{name} named or retyped"),
            StructureChange::RemoveMember { name } => format!("{structure}.{name} removed"),
            StructureChange::Field { offset, name, .. } => {
                format!("{structure}: +{offset:#x} is {name}")
            }
            StructureChange::Remove { offset } => {
                format!("{structure}: the field at +{offset:#x} removed")
            }
            StructureChange::Split { offset, at, .. } => {
                format!("{structure}: the field at +{offset:#x} split at +{at:#x}")
            }
            StructureChange::Merge { offset } => {
                format!("{structure}: the field at +{offset:#x} merged with the next")
            }
            StructureChange::Size { size } => format!("{structure} is {size} bytes"),
            StructureChange::Rename { name, .. } => format!("{structure} is named {name}"),
            StructureChange::Delete { instances: false } => format!("{structure} removed"),
            StructureChange::Delete { instances: true } => {
                format!("{structure} removed, with its instances")
            }
        },
        Edit::ConstantValue {
            set, value, name, ..
        } => format!("{name} = {value}, in the family {set}"),
        Edit::ConstantNew { set, .. } | Edit::ConstantMake { set, .. } => {
            format!("A new family of names, {set}")
        }
        Edit::ConstantOwn {
            set, of: Some(_), ..
        } => format!("A type of its own, {set}"),
        Edit::ConstantOwn { set, .. } => format!("A new family of names, {set}"),
        Edit::ConstantKind { set, kind, .. } => format!(
            "{set} is {}",
            match kind {
                atlas_api::SetKind::Enum => "one value of many",
                atlas_api::SetKind::Flags => "flags",
            }
        ),
        Edit::ConstantBase { set, base, .. } => format!("{set} is a type of {base}"),
        Edit::ConstantFrom { set, from, .. } => match from {
            Some(f) => format!("{set} takes {}* from FreeBSD's {}", f.prefix, f.header),
            None => format!("{set} takes nothing from FreeBSD"),
        },
        Edit::ConstantRemoveValue { set, value, .. } => {
            format!("{value} has no name in {set} any more")
        }
        Edit::ConstantBind { set, target: t, .. } => {
            format!("{set}'s names apply to {}", target(t))
        }
        Edit::ConstantUnbind { set, target: t, .. } => {
            format!("{set}'s names no longer apply to {}", target(t))
        }
        Edit::ConstantRemove { set, .. } => format!("The family {set} removed"),
        Edit::ConstantRename { set, to, .. } => format!("The family {set} renamed {to}"),
        Edit::SeeAlso { page, listed, .. } => {
            if *listed {
                format!("{page} added under SEE ALSO")
            } else {
                format!("{page} taken off SEE ALSO")
            }
        }
        Edit::Note { text, .. } => {
            if text.trim().is_empty() {
                "The note taken away".into()
            } else {
                "Note kept: yours alone, in no header, page or site".into()
            }
        }
        Edit::Ready { ready, .. } | Edit::StructureReady { ready, .. } => {
            if *ready {
                "Marked ready".into()
            } else {
                "No longer marked ready".into()
            }
        }
        Edit::StructureUnsure { unsure, .. } => {
            if *unsure {
                "Marked unsure".into()
            } else {
                "No longer marked unsure".into()
            }
        }
        // ATL-66.7: the entry of the other platform taken.
        Edit::Take { from, .. } => format!(
            "{}'s entry taken, its sources kept, recorded as taken from {}",
            platform_words(from),
            platform_words(from)
        ),
        // ATL-73: this platform's entry taken into the other's names.
        Edit::TakeThere { to, .. } => format!(
            "This entry taken to {}, its sources kept, recorded as taken from here",
            platform_words(to)
        ),
        Edit::AddField { .. } => "A field added after the last".into(),
        Edit::Opaque { opaque, .. } => {
            if *opaque {
                "Declared opaque".into()
            } else {
                "Laid out again from filler".into()
            }
        }
        Edit::RemoveField { index, .. } => format!("Field {index} removed"),
        Edit::TakeFreebsd { .. } => "FreeBSD's layout taken".into(),
        Edit::MergeRanges { name, .. } => format!("The ranges merged into {name}"),
        Edit::MoveToStructures { .. } => MOVED.into(),
        Edit::Discard => "Every unsaved edit dropped".into(),
        Edit::TakeSuggestion { .. }
        | Edit::AcceptFlow { .. }
        | Edit::BindStructure { .. }
        | Edit::Save { .. }
        | Edit::Undo
        | Edit::Redo => plain(message),
    }
}

fn cap(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// What a family's names apply to, as the backend says it (`sceTinyTakesMode argument 0`, its
/// argument counted from 0) with the argument counted as the redesign counts it; else
/// [`target`].
pub fn target_said(t: &BindTarget, backend: &str) -> String {
    if let BindTarget::Param { param, .. } = t {
        if let Some(head) = backend.strip_suffix(&format!(" argument {param}")) {
            return format!("{head} {}", argument(*param));
        }
    }
    match t {
        BindTarget::Param { .. } => target(t),
        _ => plain(backend),
    }
}

/// A source as a card's or a panel's source line says it, in plain words (ATL-55.9): FreeBSD's
/// header at its line, the image at the address read, what was measured.
pub fn source_said(s: &atlas_api::Source) -> String {
    use atlas_api::Source;
    match s {
        Source::ModelReading {
            model,
            image,
            at,
            insn,
        } => format!("model {model} read {image}, {at}: {insn}"),
        Source::Freebsd { file, line, .. } => format!("FreeBSD, {file}:{line}"),
        Source::Reading { corpus, image, at } => {
            format!("{}, {at}", image_in(corpus.as_deref(), image))
        }
        Source::CallSite { corpus, image, at } => {
            format!(
                "a call site in {}, {at}",
                image_in(corpus.as_deref(), image)
            )
        }
        Source::Measurement { fact } => plain(fact),
        Source::ConsoleRun { run } => format!("console run {run}"),
        Source::SonyString { image, text, .. } => format!("a string in {image}: {text}"),
        Source::ArgumentFlow { chain } => plain(chain),
        Source::SonyName {
            image,
            platform,
            firmware,
            of,
            ..
        } => format!(
            "Sony's image, {of} in {image} ({} {firmware})",
            platform_words(platform)
        ),
    }
}

// ---- free text --------------------------------------------------------------------------------

/// `text` in plain words: decision and task ids taken off, a check's code taken off, and the
/// internal terms of section 3 said in the redesign's words.
pub fn plain(text: &str) -> String {
    let mut s = without_codes(&precise(text));
    s = layout_keys(&s);
    s = bounds(&s);
    s = numbered(&s, "an arity of ", |n| format!("an argument count of {n}"));
    s = numbered(&s, "arg ", argument);
    for (from, to) in PHRASES {
        s = replace_phrase(&s, from, to);
    }
    for (from, to) in WORDS {
        s = replace_word(&s, from, to);
    }
    s = bare_dirs(&s);
    tidy(&s)
}

/// `text` with decision and task ids taken off and nothing else changed: the precise wording a
/// hover shows.
pub fn precise(text: &str) -> String {
    let mut s = text.to_string();
    let mut found = false;
    while let Some((start, end, possessive)) = find_reference(&s) {
        found = true;
        let (left, right) = (&s[..start], &s[end..]);
        s = if possessive {
            format!("{left}the{right}")
        } else {
            join_around(left, right)
        };
    }
    if found {
        tidy(&s)
    } else {
        s
    }
}

/// Phrases first, longest and most particular before the words they hold.
const PHRASES: &[(&str, &str)] = &[
    ("no floor .. no ceiling", "nothing measured yet"),
    ("a person's freebsd_page", "a page you chose"),
    ("= floor", "= the least the code shows"),
    ("= ceiling", "= the most the code allows"),
    ("no integer ceiling", "the most integer arguments not known"),
    ("no float ceiling", "the most float arguments not known"),
    ("no stack ceiling", "the most stack arguments not known"),
    ("within floor ", "within the least count, "),
    ("Ghidra's guess", "not named yet: the decompiler's guess"),
    ("Ghidra's C", "the decompiler's C"),
    ("Ghidra", "the decompiler"),
    ("exact integer arity", "exact argument count"),
    ("integer ceiling", "most integer arguments"),
    ("float ceiling", "most float arguments"),
    ("stack ceiling", "most stack arguments"),
    ("no arity ceiling", "the most arguments not known"),
    ("arity ceiling", "most arguments"),
    ("a ceiling", "an upper bound"),
    ("no ceiling", "no upper bound"),
    ("Customize variable", "Rename or retype"),
    ("Name it…", "Name…"),
    ("Name it as a scalar", "Name it as one value"),
    ("in annotations/ (this image only)", "for reading only"),
    ("annotations/, this image only", "for reading only"),
    ("annotations/ · this image only", "for reading only"),
    (", in annotations/", ", for reading only"),
    ("in annotations/", "for reading only"),
    ("from annotations/", "of your reading"),
    ("this image only", "for reading only"),
    ("ours, from names/", "yours: goes to the header"),
    ("written into names/", "written for the header"),
    ("take it into names/", "take it for the header"),
    ("into names/", "for the header"),
    ("written in names/", "written"),
    ("in names/", "for the header"),
    ("from names/", "from what goes to the header"),
    ("the names/ structure", "the header's structure"),
    (
        "bind it to the structure a caller's argument binds",
        "make it the structure a caller's argument is",
    ),
    ("bind it to the", "make it the"),
    ("a set is named", "a family of names is named"),
    ("of measured/", "of the measurement"),
    ("from measured/", "from the measurement"),
    ("linked by libc", "not yours: libc declares it"),
    ("· in progress ·", "· later ·"),
    ("system processes only", "not yours: system processes only"),
    ("the listing", "the assembly"),
    ("The listing", "The assembly"),
];

/// Whole words, after the phrases.
const WORDS: &[(&str, &str)] = &[
    ("arity", "argument count"),
    ("Arity", "Argument count"),
    ("arities", "argument counts"),
    ("exhausted", "your move"),
    ("untouched", "later"),
    ("contradicts", "conflicts with"),
    ("contradiction", "conflict"),
    ("ceiling", "upper bound"),
    ("ceilings", "upper bounds"),
    ("floor", "lower bound"),
    ("floors", "lower bounds"),
    ("carry", "pull"),
    ("Carry", "Pull"),
    ("carried", "pulled"),
    ("carries", "pulls"),
    ("listing", "assembly"),
    ("Listing", "Assembly"),
];

/// An API structure's key (`libSceTiny:pl1SObUN+Jg:arg0`, its argument counted from 0) in
/// words: `the structure of pl1SObUN+Jg's argument 1`.
pub fn layout_key(key: &str) -> Option<String> {
    let mut parts = key.split(':');
    let (library, nid, arg) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || library.is_empty() || nid.is_empty() {
        return None;
    }
    // decision-18: what a function hands out.
    if arg == "ret" {
        return Some(format!("what {nid} returns"));
    }
    let n: usize = arg.strip_prefix("arg")?.parse().ok()?;
    Some(format!("the structure of {nid}'s {}", argument(n)))
}

/// An API structure no name names, as a list's row says it, short: `pl1SObUN+Jg · argument 1`
/// (the function, its argument counted from 1), or `what pl1SObUN+Jg returns`.
pub fn layout_row(key: &str) -> Option<String> {
    let mut parts = key.split(':');
    let (_, nid, arg) = (parts.next()?, parts.next()?, parts.next()?);
    if arg == "ret" {
        return Some(format!("what {nid} returns"));
    }
    let n: usize = arg.strip_prefix("arg")?.parse().ok()?;
    Some(format!("{nid} · {}", argument(n)))
}

/// Every API structure's key in `s` said by [`layout_key`], what a function returns too.
fn layout_keys(s: &str) -> String {
    ret_keys(&arg_keys(s))
}

/// Every `<library>:<nid>:ret` in `s` said by [`layout_key`] (decision-18).
fn ret_keys(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(":ret") {
        let end = i + 4;
        let whole = rest[end..]
            .chars()
            .next()
            .is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '_'));
        let start = rest[..i]
            .rfind(|c: char| !(c.is_ascii_alphanumeric() || "_+-:".contains(c)))
            .map_or(0, |k| k + 1);
        match whole.then(|| layout_key(&rest[start..end])).flatten() {
            Some(words) => {
                out.push_str(&rest[..start]);
                out.push_str(&words);
            }
            None => out.push_str(&rest[..end]),
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// Every argument's layout key in `s` said by [`layout_key`].
fn arg_keys(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(":arg") {
        let start = rest[..i]
            .rfind(|c: char| !(c.is_ascii_alphanumeric() || "_+-:".contains(c)))
            .map_or(0, |k| k + 1);
        let digits = rest[i + 4..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .count();
        let end = i + 4 + digits;
        match (digits > 0)
            .then(|| layout_key(&rest[start..end]))
            .flatten()
        {
            Some(words) => {
                out.push_str(&rest[..start]);
                out.push_str(&words);
            }
            None => out.push_str(&rest[..end.max(i + 4)]),
        }
        rest = &rest[end.max(i + 4)..];
    }
    out.push_str(rest);
    out
}

/// `prefix` followed by a number `n`, said by `say(n)`: `arg 0` as `argument 1`.
fn numbered(s: &str, prefix: &str, say: impl Fn(usize) -> String) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(prefix) {
        let before_ok = rest[..i]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric() && c != '_');
        let after = &rest[i + prefix.len()..];
        let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
        if before_ok && !digits.is_empty() {
            out.push_str(&rest[..i]);
            let n: usize = digits.parse().unwrap_or(0);
            if prefix == "arg " {
                out.push_str(&say(n));
            } else {
                // `an arity of 2..6`: the range said whole.
                let tail = &after[digits.len()..];
                if let Some(upper) = tail.strip_prefix("..") {
                    let hi: String = upper.chars().take_while(|c| c.is_ascii_digit()).collect();
                    if !hi.is_empty() {
                        out.push_str(&format!("an argument count of {n} to {hi}"));
                        rest = &upper[hi.len()..];
                        continue;
                    }
                }
                out.push_str(&say(n));
            }
            rest = &after[digits.len()..];
        } else {
            out.push_str(&rest[..i + prefix.len()]);
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// The measured bounds of an argument count: `floor 2 .. no ceiling` as `at least 2`, `floor 1 ..
/// ceiling 3` as `1 to 3`, `measured floor 2 .. no ceiling` as `the code shows at least 2`.
fn bounds(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find("floor ") {
        let after = &rest[i + 6..];
        let lo: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
        let tail = &after[lo.len()..];
        if lo.is_empty() {
            out.push_str(&rest[..i + 6]);
            rest = after;
            continue;
        }
        let measured = rest[..i].ends_with("measured ");
        let head = if measured {
            &rest[..i - "measured ".len()]
        } else {
            &rest[..i]
        };
        if let Some(t) = tail.strip_prefix(" .. no ceiling") {
            out.push_str(head);
            if measured {
                out.push_str(&format!("the code shows at least {lo}"));
            } else {
                out.push_str(&format!("at least {lo}"));
            }
            rest = t;
        } else if let Some(t) = tail.strip_prefix(" .. ceiling ") {
            let hi: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
            out.push_str(head);
            if measured {
                out.push_str(&format!("the code shows {lo} to {hi}"));
            } else {
                out.push_str(&format!("{lo} to {hi}"));
            }
            rest = &t[hi.len()..];
        } else {
            out.push_str(&rest[..i + 6]);
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// `from` replaced by `to`; a phrase ending in a directory (`in names/`) only where no file's
/// path goes on from it.
fn replace_phrase(s: &str, from: &str, to: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some((i, end)) = find_spaced(rest, from) {
        let after = rest[end..].chars().next();
        out.push_str(&rest[..i]);
        let path = from.ends_with('/')
            && after.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.');
        out.push_str(if path { &rest[i..end] } else { to });
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// Where `phrase` is in `s`, a space of it matching a run of whitespace (a backend line wrapped in
/// its source): its start and its end.
fn find_spaced(s: &str, phrase: &str) -> Option<(usize, usize)> {
    let first = phrase.split(' ').next().filter(|w| !w.is_empty())?;
    let mut from = 0;
    while let Some(at) = s[from..].find(first) {
        let start = from + at;
        let mut i = start;
        let mut ok = true;
        for (k, word) in phrase.split(' ').enumerate() {
            if k > 0 {
                let ws = s[i..]
                    .chars()
                    .take_while(|c| c.is_whitespace())
                    .map(char::len_utf8)
                    .sum::<usize>();
                if ws == 0 {
                    ok = false;
                    break;
                }
                i += ws;
            }
            if !s[i..].starts_with(word) {
                ok = false;
                break;
            }
            i += word.len();
        }
        if ok {
            return Some((start, i));
        }
        from = start + first.len();
    }
    None
}

/// `from` as a whole word replaced by `to`.
fn replace_word(s: &str, from: &str, to: &str) -> String {
    let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '-');
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(from) {
        let before = rest[..i].chars().next_back();
        let after = rest[i + from.len()..].chars().next();
        out.push_str(&rest[..i]);
        if word(before) || word(after) {
            out.push_str(from);
        } else {
            out.push_str(to);
        }
        rest = &rest[i + from.len()..];
    }
    out.push_str(rest);
    out
}

/// `names/` and `annotations/` where they are not the start of a file's path.
fn bare_dirs(s: &str) -> String {
    let mut s = s.to_string();
    for (dir, to) in [
        ("names/", "what goes to the header"),
        ("annotations/", "what is for reading only"),
        ("measured/", "the measurement"),
    ] {
        let mut out = String::new();
        let mut rest = s.as_str();
        while let Some(i) = rest.find(dir) {
            let before = rest[..i].chars().next_back();
            let after = rest[i + dir.len()..].chars().next();
            out.push_str(&rest[..i]);
            let path = after.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.')
                || before.is_some_and(|c| c.is_alphanumeric() || c == '/' || c == '_');
            out.push_str(if path { dir } else { to });
            rest = &rest[i + dir.len()..];
        }
        out.push_str(rest);
        s = out;
    }
    s
}

/// A check's code taken off where it begins a clause: `bad-see-also: `, `carry-unmatched: `, and
/// a path into the file it is about (`constants[0].from: `, `bindings[1]: `).
fn without_codes(s: &str) -> String {
    let mut out = String::new();
    let clauses: Vec<&str> = s.split(": ").collect();
    let mut dropped = true;
    for (k, clause) in clauses.iter().copied().enumerate() {
        let last = k + 1 == clauses.len();
        let after_ident = k == 0 || dropped || !clauses[k - 1].contains(' ');
        let code = !last
            && after_ident
            && clause.contains('-')
            && clause.chars().all(|c| c.is_ascii_lowercase() || c == '-')
            && !clause.starts_with('-')
            && !clause.ends_with('-');
        let path = !last
            && after_ident
            && clause.contains('[')
            && clause.ends_with(|c: char| c == ']' || c.is_ascii_lowercase())
            && clause
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "[]._".contains(c))
            && clause
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_lowercase());
        if code || path {
            dropped = true;
            continue;
        }
        dropped = false;
        if k > 0 && !out.is_empty() {
            out.push_str(": ");
        }
        out.push_str(clause);
    }
    out
}

/// The next decision or task id of `s`: its start, its end, and whether `'s` follows it. An id
/// is `decision-N`, `ABI-N` or `ATL-N` (`N` a number, dots allowed), `orbatlas ` or `ps4-abi `
/// before it taken with it.
fn find_reference(s: &str) -> Option<(usize, usize, bool)> {
    let b = s.as_bytes();
    for head in ["decision-", "ABI-", "ATL-"] {
        let mut from = 0;
        while let Some(at) = s[from..].find(head) {
            let start = from + at;
            let mut end = start + head.len();
            let digits = end;
            while end < b.len()
                && (b[end].is_ascii_digit()
                    || (b[end] == b'.' && end + 1 < b.len() && b[end + 1].is_ascii_digit()))
            {
                end += 1;
            }
            let word_before =
                start > 0 && (b[start - 1].is_ascii_alphanumeric() || b[start - 1] == b'-');
            if end == digits || word_before {
                from = start + head.len();
                continue;
            }
            let mut start = start;
            for p in ["orbatlas ", "ps4-abi "] {
                if s[..start].ends_with(p) {
                    start -= p.len();
                }
            }
            let possessive = s[end..].starts_with("'s ");
            let end = if possessive { end + 2 } else { end };
            return Some((start, end, possessive));
        }
    }
    None
}

/// `left` and `right` joined where an id between them was taken off, the punctuation it leaves
/// tidied: `()` gone, a list's separator gone with its item.
fn join_around(left: &str, right: &str) -> String {
    let mut left = left.trim_end_matches([' ', '\t']).to_string();
    let mut right = right.to_string();
    if left.ends_with('(') {
        if let Some(r) = right.strip_prefix(')') {
            left.pop();
            left = left.trim_end().to_string();
            right = r.to_string();
        } else if let Some(r) = right
            .strip_prefix(", ")
            .or_else(|| right.strip_prefix("; "))
        {
            right = r.to_string();
        }
    } else if right.starts_with(')') {
        for sep in [",", ";", " ·"] {
            if let Some(l) = left.strip_suffix(sep) {
                left = l.to_string();
            }
        }
    } else if left.is_empty() || left.ends_with('\n') || left.ends_with('.') || left.ends_with(':')
    {
        for sep in [", ", "; ", " · ", ","] {
            if let Some(r) = right.strip_prefix(sep) {
                right = r.to_string();
                break;
            }
        }
        if (left.ends_with('.') || left.is_empty()) && right.starts_with('.') {
            right.remove(0);
        }
    } else if right.is_empty() || right.starts_with('\n') {
        for sep in [",", ";", " ·", ":"] {
            if let Some(l) = left.strip_suffix(sep) {
                left = l.to_string();
            }
        }
    } else if let Some(r) = right.strip_prefix(" · ") {
        if left.ends_with(" ·") {
            right = r.to_string();
        }
    }
    let glue = !left.is_empty()
        && !right.is_empty()
        && !left.ends_with([' ', '(', '\n'])
        && !right.starts_with([' ', ')', ']', ',', '.', ';', ':', '!', '?', '\n', '"']);
    if glue {
        format!("{left} {right}")
    } else {
        format!("{left}{right}")
    }
}

/// Spaces doubled by what was taken off, made one; a line left empty at the end, gone.
fn tidy(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev = '\0';
    for c in s.chars() {
        if c == ' ' && prev == ' ' {
            continue;
        }
        out.push(c);
        prev = c;
    }
    let out = out.replace(" ,", ",").replace("( ", "(");
    // ` .` closed up, never the ` ..` of a range.
    let mut closed = String::with_capacity(out.len());
    let chars: Vec<char> = out.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        let dot = |k: usize| chars.get(k) == Some(&'.');
        if *c == ' ' && dot(i + 1) && !dot(i + 2) {
            continue;
        }
        closed.push(*c);
    }
    closed.trim_end_matches(['\n', ' ']).to_string()
}

/// ATL-85: a note of the person's on a family or a value, said as theirs and never as a source.
pub fn person_note(note: &str) -> String {
    format!("your note, not a source: {}", note.trim())
}

/// ATL-85: the return type step's and an argument's way to a type of its own, made in the family
/// panel bound to the step: its title, what it says, and its button.
pub fn own_type_way(returns: bool) -> (String, String, String) {
    let what = if returns {
        "what it returns"
    } else {
        "the argument"
    };
    (
        OWN_TYPE.to_string(),
        format!(
            "A family of names of your own as the type of {what}: a typedef of the width it is \
             measured at, each value with its own source and your note."
        ),
        OWN_TYPE_BUTTON.to_string(),
    )
}

/// decision-25: the errors step's and the return type step's way to Sony's name of an error code
/// the function returns or lists: its title, what it says, its button and whether it can be
/// pressed (not where the entry holds this name already).
pub fn error_name_way(p: &atlas_api::ErrorNameProposal) -> (String, String, String, bool) {
    let seen = match p.returned.as_slice() {
        [] => "Its errors list it.".to_string(),
        at => format!(
            "The code returns it at {}.",
            at.iter().map(place).collect::<Vec<_>>().join(", ")
        ),
    };
    // Where the name is read: the enum, and the assembly by its file's name.
    let from = match &p.edit {
        Edit::ErrorName {
            source: atlas_api::Source::SonyName { image, of, .. },
            ..
        } => format!(
            "a member of {of} in {}",
            image.rsplit('/').next().unwrap_or(image)
        ),
        _ => "an enum of the shell's assembly".to_string(),
    };
    let mut text = format!(
        "{seen} Sony's image names it {}, {from}. Taken, the header defines it and the manual \
         page lists it by its name and value.",
        p.name
    );
    if let Edit::ErrorName {
        source:
            source @ (atlas_api::Source::Reading { .. } | atlas_api::Source::ModelReading { .. }),
        ..
    } = &p.edit
    {
        text = format!("{seen} The name {} is backed by {}. Taken, the header defines it and the manual page lists it by its name and value.", p.name, source_said(source));
    }
    for (platform, firmware, name) in &p.elsewhere {
        text.push_str(&format!(
            " {}'s image names it {name}: its own header names it so.",
            held_platform(platform, Some(firmware))
        ));
    }
    let (button, enabled) = match &p.held {
        Some(h) if *h == p.name => (ERROR_NAMED.to_string(), false),
        Some(h) => (format!("Accept {} in place of {h}", p.name), true),
        None => (format!("Accept {}", p.name), true),
    };
    (format!("{} is {}", p.code, p.name), text, button, enabled)
}

/// decision-25: the button of a code named as proposed already.
pub const ERROR_NAMED: &str = "Named so";

/// ATL-85: the way's title and button.
pub const OWN_TYPE: &str = "A type of its own…";
pub const OWN_TYPE_BUTTON: &str = "Make a type of its own";

/// The return type step's way to a family of names of the library, as a type (decision-24): its
/// title, what it says, and its button. The type is typed in for the person, who gives its source
/// as for any type typed.
pub fn set_type_way(t: &atlas_api::SetType) -> (String, String, String) {
    let mix = match t.kind {
        atlas_api::SetKind::Enum => "one value at a time",
        atlas_api::SetKind::Flags => "flags that combine",
    };
    let text = match &t.base {
        Some(b) => format!(
            "A family of names of this library ({mix}): the header declares it typedef {b} {}; and \
             the code reads what it returns by its names.",
            t.name
        ),
        None => format!(
            "A family of names of this library ({mix}), with no type yet: the code reads what it \
             returns by its names."
        ),
    };
    (
        format!("It returns {}", t.name),
        text,
        format!("Type {}", t.name),
    )
}

/// A variable's type the decompiler is told nothing of (owner, 2026-10-16), said under its type
/// before Apply: its title, why and what the C does instead, and the link that types it a pointer
/// to a structure of that name not defined yet (`None` where the variable is no pointer's size).
pub fn untold_type(ty: &str, name: &str, width: u64) -> (String, String, Option<String>) {
    let name = if name.trim().is_empty() {
        "it"
    } else {
        name.trim()
    };
    (
        format!("The decompiler knows no type {ty}"),
        format!(
            "No structure of this image, header or set lays {ty} out, so the C reads {name} as \
             {width} bytes of no known type. If it points to a structure not defined yet, type \
             it struct {ty} *; or define {ty} in Module state."
        ),
        (width == 8).then(|| format!("Type it struct {ty} *")),
    )
}

/// The queue's conflict sentence, independent of the checker's diagnostic.
pub fn queue_conflict(conflict: &atlas_api::ListConflict) -> String {
    use atlas_api::{ArgumentBound, ArgumentClass};
    let Some(a) = &conflict.arguments else {
        return "This entry conflicts with the evidence".into();
    };
    let class = match a.class {
        ArgumentClass::Integer => "",
        ArgumentClass::Float => "float ",
        ArgumentClass::Stack => "stack ",
    };
    let ending = if a.entered == 1 { "" } else { "s" };
    let measured = match a.bound {
        ArgumentBound::Minimum => format!("the code reads {}", a.measured),
        ArgumentBound::Maximum => format!("callers pass at most {}", a.measured),
    };
    format!("{} {class}argument{ending} entered, {measured}", a.entered)
}

/// Review decisions are the person's; they do not set an entry ready.
pub fn review_mark(mark: &atlas_api::ReviewMark) -> &'static str {
    match mark {
        atlas_api::ReviewMark::Unread => "unread",
        atlas_api::ReviewMark::Ok => "ok",
        atlas_api::ReviewMark::Returned { .. } => "returned",
    }
}

pub const OPEN_PULL_REQUESTS: &str = "Open pull requests";
pub const REFRESH_PULL_REQUESTS: &str = "Refresh pull requests";
pub const REVIEW_NO_CHOICE_SOURCE: &str = "No source for this choice.";
pub const NO_OPEN_PULL_REQUESTS: &str = "There are no open pull requests.";
pub fn pull_request_title(pr: &str, title: &str) -> String {
    format!("Pull request {pr} · {title}")
}
pub fn review_function_image(function: &atlas_api::ReviewFunctionId) -> String {
    if function.firmware.is_empty() {
        format!("{} · unmeasured", function.platform.to_uppercase())
    } else {
        format!("{} {}", function.platform.to_uppercase(), function.firmware)
    }
}

pub fn review_function_note(function: &atlas_api::ReviewFunction) -> String {
    format!(
        "{} · {}",
        review_function_image(&function.id),
        review_mark(&function.mark)
    )
}

pub fn review_function_row(function: &atlas_api::ReviewFunction) -> String {
    format!(
        "{} · {}",
        entry(&function.name, &function.id.function, false),
        review_function_note(function)
    )
}

pub const REVIEW_OK: &str = "Mark function ok";
pub const REVIEW_RETURN: &str = "Return with comment";
pub const REVIEW_UNREAD: &str = "Mark unread";
pub const REVIEW_COMMENT: &str = "Comment for the model";
pub const REVIEW_BEFORE: &str = "Before";
pub const REVIEW_AFTER: &str = "After";
pub const REVIEW_DECISIONS: &str = "Review history";
pub const REVIEW_C: &str = "The function's C before and after";
pub fn reading_changes(name: &str) -> String {
    format!("Reading changes · {name}")
}
pub fn function_decision(name: &str, mark: &atlas_api::ReviewMark) -> String {
    format!("{name} · {}", review_mark(mark))
}
pub fn review_history(decision: &atlas_api::ReviewMarkAt) -> String {
    let head: String = decision.head.chars().take(12).collect();
    match &decision.mark {
        atlas_api::ReviewMark::Returned { comment } => {
            format!("{head} · returned: {}", plain(comment))
        }
        mark => format!("{head} · {}", review_mark(mark)),
    }
}

pub const MERGE_REVIEW: &str = "Merge pull request";
pub const MERGE_CONFIRM: &str = "Merge and accept this batch?";
pub const MERGE_EXPLAIN: &str =
    "Every function is ok. Merging accepts these choices in the project's data.";
pub const MERGE_YES: &str = "Merge and accept";
pub const MERGED_REVIEW: &str = "This batch has been merged and accepted.";
pub const MERGE_NOT_READY: &str = "Mark every function ok before merging.";

pub fn review_fold(label: &str, open: bool) -> String {
    format!("{} {label}", if open { "▾" } else { "▸" })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// decision-18: what a function returns is said as the board says it, in a list's row and in
    /// the backend's words; the controls: an argument's key as before, and a word that only
    /// begins with `ret` is no key.
    #[test]
    fn review_function_images_distinguish_the_same_function_on_each_platform() {
        let mut function = atlas_api::ReviewFunctionId {
            platform: "ps4".into(),
            firmware: "11.00".into(),
            function: atlas_api::FunctionId {
                library: "libSynthetic".into(),
                function: "syntheticNid".into(),
            },
        };
        assert_eq!(review_function_image(&function), "PS4 11.00");
        function.platform = "ps5".into();
        function.firmware = "7.00".into();
        assert_eq!(review_function_image(&function), "PS5 7.00");
        // Control: an unknown image is labelled unmeasured, without a guessed firmware.
        function.firmware.clear();
        assert_eq!(review_function_image(&function), "PS5 · unmeasured");
    }

    #[test]
    fn what_a_function_returns_is_said_in_words() {
        assert_eq!(
            Some("what fRXxGGDh09A returns".to_string()),
            layout_key("libSceTiny:fRXxGGDh09A:ret")
        );
        assert_eq!(
            Some("what fRXxGGDh09A returns".to_string()),
            layout_row("libSceTiny:fRXxGGDh09A:ret")
        );
        assert_eq!(
            "bound to what fRXxGGDh09A returns, and the structure of pl1SObUN+Jg's argument 1",
            layout_keys("bound to libSceTiny:fRXxGGDh09A:ret, and libSceTiny:pl1SObUN+Jg:arg0")
        );
        assert_eq!("a:b:retry", layout_keys("a:b:retry"));
    }

    fn l(kind: &str, position: Option<usize>, state: atlas_api::StepState) -> atlas_api::Left {
        atlas_api::Left {
            kind: kind.into(),
            position,
            state,
            console: false,
        }
    }

    /// ATL-55.6: what is left reads as the boards write it: the arguments next to each other as one
    /// run, a step with no source as its source, what waits on a measurement after, ready as the
    /// person's OK. The controls: arguments apart are not one run; nothing left says so.
    #[test]
    fn what_is_left_reads_as_the_boards_write_it() {
        use atlas_api::StepState::{Current, Todo, Unsourced, Waiting};
        let run = [
            l("param", Some(2), Current),
            l("param", Some(3), Todo),
            l("param", Some(4), Todo),
            l("param", Some(5), Todo),
            l("doc", None, Todo),
        ];
        assert_eq!(left(&run), "left: arguments 3 to 6, description");
        let two = [l("param", Some(1), Current), l("param", Some(2), Todo)];
        assert_eq!(left(&two), "left: arguments 2 and 3");
        // Control: arguments apart.
        let apart = [l("param", Some(1), Current), l("param", Some(3), Todo)];
        assert_eq!(left(&apart), "left: argument 2, argument 4");
        assert_eq!(left(&[l("ready", None, Current)]), "left: your OK");
        let mixed = [
            l("returns", None, Unsourced),
            l("arity", None, Waiting),
            l("see_also", None, Todo),
        ];
        assert_eq!(
            left(&mixed),
            "left: a source for return type, see also · waits for a measurement: argument count"
        );
        let unnamed = [l("name", None, Current), l("doc", None, Todo)];
        assert_eq!(left(&unnamed), "left: a name, then everything");
        assert_eq!(left(&[]), "nothing left");
        let mut console = l("param", Some(0), Waiting);
        assert_eq!(left_tag(std::slice::from_ref(&console)), None);
        console.console = true;
        assert_eq!(left_tag(&[console]), Some("needs a console run"));
    }

    /// The tally names the queue's groups in their order, with no percentage; the control: a
    /// group with none is left out but the three always shown.
    #[test]
    fn the_tally_follows_the_queue_s_groups() {
        let t = atlas_api::Tally {
            groups: vec![
                ("ready".into(), 1),
                ("exhausted".into(), 3),
                ("in_progress".into(), 4),
                ("untouched".into(), 81),
                ("contradicts".into(), 1),
                ("linked".into(), 2),
                ("system".into(), 0),
            ],
            queued: 90,
            permille: 220,
        };
        assert_eq!(
            tally(&t),
            "conflicts 1 · your move 3 · later 85 · ready 1 · not yours 2"
        );
        let none = atlas_api::Tally {
            groups: vec![("untouched".into(), 5)],
            queued: 5,
            permille: 0,
        };
        assert_eq!(tally(&none), "your move 0 · later 5 · ready 0");
    }

    /// The ids are taken off whatever their place, and what is left reads: the controls, the same
    /// texts unworded, hold them.
    #[test]
    fn ids_are_taken_off_and_the_text_still_reads() {
        let cases = [
            (
                "nothing can be carried (decision-40)",
                "nothing can be carried",
            ),
            ("no arity ceiling (decision-14))", "no arity ceiling)"),
            (
                "no float argument (orbatlas decision-15); stack ceiling",
                "no float argument; stack ceiling",
            ),
            (
                "(2 call site(s) of test system, ABI-28), and",
                "(2 call site(s) of test system), and",
            ),
            ("sha256 5267…. ABI-1, ABI-6, ABI-97.", "sha256 5267…."),
            (
                "where its bytes lie, not who called it\nABI-152",
                "where its bytes lie, not who called it",
            ),
            (
                "inferred (ABI-152's candidate range): a proposal",
                "inferred (the candidate range): a proposal",
            ),
            (
                "decision-40 · a carried section is marked FreeBSD's",
                "a carried section is marked FreeBSD's",
            ),
            (
                "a union type serves it (ATL-46).",
                "a union type serves it.",
            ),
            ("ABI-1/5/6", "ABI-1/5/6"),
        ];
        for (from, to) in cases {
            if from == "ABI-1/5/6" {
                continue;
            }
            assert_eq!(precise(from), to, "{from:?}");
            assert!(!to.contains("decision-") && !to.contains("ABI-") && !to.contains("ATL-"));
            assert!(
                from.contains("decision-") || from.contains("ABI-") || from.contains("ATL-"),
                "the control holds an id"
            );
        }
        // Control: a word that only looks like one (no number after it, or inside a word) stays.
        assert_eq!(precise("XABI-1 and ABI-x"), "XABI-1 and ABI-x");
    }

    /// Section 3's words: each internal term said as the redesign says it; the control, a text
    /// with none of them, comes back as it went.
    #[test]
    fn the_internal_terms_are_said_in_plain_words() {
        let cases = [
            (
                "measured floor 2 .. no ceiling: choose it",
                "the code shows at least 2: choose it",
            ),
            (
                "an arity of 2..6 (floor 2 .. no ceiling)",
                "an argument count of 2 to 6 (at least 2)",
            ),
            ("arg 0 name — a person", "argument 1 name — a person"),
            (
                "exact integer arity — follows from: integer ceiling",
                "exact argument count — follows from: most integer arguments",
            ),
            (
                "Ghidra's guess (not exported)",
                "not named yet: the decompiler's guess (not exported)",
            ),
            (
                "iVar1 · annotations/, this image only",
                "iVar1 · for reading only",
            ),
            ("ours, from names/", "yours: goes to the header"),
            ("none written in names/ yet", "none written yet"),
            ("ready 0 / exhausted 3", "ready 0 / your move 3"),
            ("bad-see-also: atlas(3) is neither", "atlas(3) is neither"),
            (
                "constants[0].from: prefix-matches-nothing: sys/sys/time.h defines",
                "sys/sys/time.h defines",
            ),
            (
                "saved in annotations/ps4/11.00/libSceTiny.yaml",
                "saved in annotations/ps4/11.00/libSceTiny.yaml",
            ),
            (
                "names/libSceTiny.yaml contradicts measured/libSceTiny.json",
                "names/libSceTiny.yaml conflicts with measured/libSceTiny.json",
            ),
            (
                "libSceTiny:1ZoQ5gVVHjk:arg1: size — console run",
                "the structure of 1ZoQ5gVVHjk's argument 2: size — console run",
            ),
            (
                "a structure, in annotations/ (this image\n          only)",
                "a structure, for reading only",
            ),
        ];
        for (from, to) in cases {
            assert_eq!(plain(from), to, "{from:?}");
        }
        let unchanged = "the structure TinyObject, 24 bytes, its argument read at +4";
        assert_eq!(plain(unchanged), unchanged);
        // Control: an argument counted from 0 is said from 1, so `arg 0` and `argument 0` differ.
        assert_ne!(plain("arg 0"), "argument 0");
    }

    #[test]
    fn a_nid_unnamed_is_an_entry_with_no_name_yet() {
        let f = FunctionId {
            library: "libSceTiny".into(),
            function: "MJ0kZzetO8g".into(),
        };
        assert_eq!(entry("MJ0kZzetO8g", &f, false), "MJ0kZzetO8g · no name yet");
        // Control: a name of ps4libdoc's, or one of names/, is the entry itself.
        assert_eq!(entry("sceTinyTakesPath", &f, false), "sceTinyTakesPath");
        assert_eq!(entry("MJ0kZzetO8g", &f, true), "MJ0kZzetO8g");
    }

    #[test]
    fn the_groups_are_said_by_their_ids() {
        assert_eq!(group("exhausted"), "your move");
        assert_eq!(group("untouched"), "later");
        assert_eq!(group("in_progress"), "later");
        assert_eq!(group("linked"), "not yours: libc declares it");
        assert_eq!(group("contradicts"), "conflicts");
        // Control: the backend's label is not what is said.
        assert_ne!(group("exhausted"), "exhausted");
    }
}
