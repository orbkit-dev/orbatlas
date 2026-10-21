//! The palette's content (board `Palette`, ATL-55.11), made from atlas-api's answers for the
//! [`crate::blocks::CommandPalette`] block. Nothing typed: what can be done right here (the step
//! card's own button and Skip, Undo, Save), Show and Go to. Typed: the functions of the queue's
//! scope whose name or NID holds it (each with where it stands and what is left of it), the
//! FreeBSD pages matched for them, and the commands whose title holds it. An address typed
//! (`fn_27d0`, `0x27d0`, ATL-103) offers first the function of the library's image it lies in,
//! read as a call followed is, or says it lies in none. What a row runs is a [`Run`], which the
//! shell applies.

use atlas_api::{Atlas, FunctionId, ListQuery, PageId, Refusal};

use crate::blocks::{PaletteRow, PaletteSection};
use crate::shell::{self, COMMANDS};
use crate::theme::Ink;

/// What a row of the palette runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Run {
    Command(&'static str),
    /// A function opened: worked on, or (Ctrl+Enter) read without leaving the step.
    Function(FunctionId),
    /// A FreeBSD page, read in the evidence's place.
    Page(PageId, FunctionId),
    /// ATL-103: a function opened by its address, read as a call followed is: the step stays.
    Follow(FunctionId),
    /// A row that runs nothing: an address in no function, said in the row.
    Nothing,
}

/// The step card's state, as the palette offers its buttons.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Here {
    /// The function worked on, and the step shown, in words.
    pub function: Option<String>,
    pub step: Option<String>,
    /// The card's primary button's words, and whether it can be pressed.
    pub primary: Option<(String, bool)>,
    /// Whether the card offers Skip.
    pub skip: bool,
}

/// What the palette is made from this frame.
pub struct PaletteIn<'a> {
    pub atlas: &'a dyn Atlas,
    /// The library looked at, and the set the queue is narrowed to.
    pub library: Option<&'a str>,
    pub set: Option<&'a str>,
    pub here: &'a Here,
    /// A command's key, in the platform's words.
    pub key: &'a dyn Fn(&str) -> Option<String>,
    /// Whether a command can run now.
    pub enabled: &'a dyn Fn(&str) -> bool,
    /// Whether it lists the functions with a note (`go.notes`) in place of what it finds.
    pub notes: bool,
}

/// One row, owned for the frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub title: String,
    pub under: Option<String>,
    pub tag: Option<(String, Ink)>,
    pub hint: Option<String>,
    pub enabled: bool,
    pub run: Run,
}

/// One section, owned for the frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub heading: String,
    pub rows: Vec<Row>,
    pub inline: bool,
    pub empty: Option<String>,
}

/// The palette's content: its sections and what it says under them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Content {
    pub sections: Vec<Section>,
    pub footer: String,
}

/// The footers (board `Palette`).
pub const FOOTER_EMPTY: &str = "↑ ↓ to move · Enter to run · Esc to close";
pub const FOOTER_FOUND: &str = "Enter opens it · Ctrl+Enter opens it without leaving your step";
/// The headings (board `Palette`).
pub const HERE: &str = "Here";
pub const SHOW: &str = "Show";
pub const GO_TO: &str = "Go to";
pub const FUNCTIONS: &str = "Functions";
pub const PAGES: &str = "FreeBSD pages";
pub const COMMANDS_HEADING: &str = "Commands";
/// How many functions found are listed, and how many of them have their page looked for.
pub const FOUND: usize = 6;
pub const PAGES_OF: usize = 4;

/// `none match "mmap"`.
pub fn none_match(q: &str) -> String {
    format!("none match \"{}\"", q.trim())
}

/// `Here: sceTinyTakesPath, step "argument 1"`.
pub fn here_heading(here: &Here) -> String {
    match (&here.function, &here.step) {
        (Some(f), Some(s)) => format!("{HERE}: {f}, step \"{s}\""),
        (Some(f), None) => format!("{HERE}: {f}"),
        _ => HERE.to_string(),
    }
}

fn command_row(input: &PaletteIn<'_>, id: &'static str) -> Option<Row> {
    let c = shell::command(id)?;
    Some(Row {
        title: c.title.to_string(),
        under: None,
        tag: None,
        hint: (input.key)(id),
        enabled: (input.enabled)(id),
        run: Run::Command(id),
    })
}

fn section(heading: impl Into<String>, rows: Vec<Row>) -> Section {
    Section {
        heading: heading.into(),
        rows,
        inline: false,
        empty: None,
    }
}

/// The palette's content for `query`.
pub fn content(input: &PaletteIn<'_>, query: &str) -> Content {
    let q = query.trim();
    if input.notes {
        return noted(input, q);
    }
    if q.is_empty() {
        return Content {
            sections: nothing_typed(input),
            footer: FOOTER_EMPTY.into(),
        };
    }
    let mut sections = Vec::new();
    if let Some(row) = address(input, q) {
        sections.push(section(crate::words::address::HEADING, vec![row]));
    }
    let found = functions(input, q);
    if !found.is_empty() {
        let pages = pages(input, &found);
        sections.push(section(FUNCTIONS, found));
        if !pages.is_empty() {
            sections.push(section(PAGES, pages));
        }
    }
    let commands: Vec<Row> = shell::found(q)
        .into_iter()
        .filter_map(|c| command_row(input, c.id))
        .collect();
    let mut commands = section(COMMANDS_HEADING, commands);
    commands.empty = Some(none_match(q));
    sections.push(commands);
    Content {
        sections,
        footer: FOOTER_FOUND.into(),
    }
}

fn nothing_typed(input: &PaletteIn<'_>) -> Vec<Section> {
    let here = input.here;
    let mut rows = Vec::new();
    if let Some((words, on)) = &here.primary {
        rows.push(Row {
            title: words.clone(),
            under: None,
            tag: None,
            hint: Some("Enter".into()),
            enabled: *on,
            run: Run::Command("step.accept"),
        });
    }
    if here.skip {
        rows.extend(command_row(input, "step.skip"));
    }
    rows.extend(command_row(input, "edit.undo"));
    rows.extend(command_row(input, "file.save"));
    let show: Vec<Row> = [
        "view.both",
        "view.manual",
        "view.freebsd",
        "code.compiler",
        "view.queue",
    ]
    .into_iter()
    .filter_map(|id| command_row(input, id))
    .collect();
    let go = section(
        GO_TO,
        ["go.next-function", "go.notes"]
            .into_iter()
            .filter_map(|id| command_row(input, id))
            .collect(),
    );
    let inline = |ids: &[&'static str]| Section {
        heading: String::new(),
        rows: ids.iter().filter_map(|id| command_row(input, id)).collect(),
        inline: true,
        empty: None,
    };
    vec![
        section(here_heading(here), rows),
        section(SHOW, show),
        go,
        inline(&[
            "view.structures",
            "view.constants",
            "view.module_state",
            "view.project",
        ]),
        inline(&["view.header-file", "file.review"]),
    ]
}

/// The functions with a person's note in every library of the platform (`go.notes`), ready ones
/// included, in the order `Atlas::notes` answers them: each its name, its library and the note's
/// first line, whether it is ready, Enter opening it. What is typed narrows them by name or note.
fn noted(input: &PaletteIn<'_>, q: &str) -> Content {
    use crate::words::notes as w;
    let rev = input.atlas.revision();
    let all = input.atlas.notes(rev, None).unwrap_or_default();
    let q = q.to_lowercase();
    let rows: Vec<Row> = all
        .iter()
        .filter(|n| {
            q.is_empty() || n.name.to_lowercase().contains(&q) || n.note.to_lowercase().contains(&q)
        })
        .map(|n| Row {
            title: n.name.clone(),
            under: Some(w::under(&n.function.library, n.first_line())),
            tag: Some(if n.ready {
                (w::READY.to_string(), Ink::Green)
            } else {
                (w::NOT_READY.to_string(), Ink::Muted)
            }),
            hint: None,
            enabled: true,
            run: Run::Function(n.function.clone()),
        })
        .collect();
    let mut s = section(w::LIST, rows);
    s.empty = Some(if q.is_empty() {
        w::NO_NOTES.to_string()
    } else {
        none_match(&q)
    });
    Content {
        sections: vec![s],
        footer: w::FOOTER.into(),
    }
}

/// ATL-103: the row of the address `q` names (`fn_27d0`, `0x27d0`), in the library looked at on
/// the session's platform: the function of its image the address lies in, opened as a call
/// followed is, with where it starts; or, where it lies in none, a row that says why and runs
/// nothing. `None` where `q` names no address or no library is looked at.
fn address(input: &PaletteIn<'_>, q: &str) -> Option<Row> {
    use crate::words::address as w;
    let address = w::typed(q)?;
    let library = input.library?;
    let rev = input.atlas.revision();
    let row = |title: String, under: Option<String>, run: Run| Row {
        title,
        under,
        tag: None,
        hint: None,
        enabled: run != Run::Nothing,
        run,
    };
    Some(match input.atlas.function_at(rev, library, address) {
        Ok(f) => {
            let platform = input
                .atlas
                .project(rev)
                .map(|p| crate::words::platform_words(&p.platform))
                .unwrap_or_default();
            let under = if f.start == address {
                w::starts(&platform, f.start, f.end)
            } else {
                w::inside(&platform, address, f.start)
            };
            row(
                w::open(&f.name, library),
                Some(under),
                Run::Follow(f.function),
            )
        }
        Err(Refusal::Loading) => row(w::looking(address, library), None, Run::Nothing),
        Err(r) => row(
            w::none(address, library),
            Some(crate::words::plain(&refusal_why(&r))),
            Run::Nothing,
        ),
    })
}

/// What a refusal says, without the kind it is.
fn refusal_why(r: &Refusal) -> String {
    match r {
        Refusal::NotFound { why } | Refusal::Refused { why, .. } => why.clone(),
        other => other.to_string(),
    }
}

/// The functions of the queue's scope whose name or NID holds `q`, in the queue's order.
fn functions(input: &PaletteIn<'_>, q: &str) -> Vec<Row> {
    let Some(library) = input.library else {
        return Vec::new();
    };
    let rev = input.atlas.revision();
    let query = ListQuery {
        set: input.set.map(str::to_string),
        search: q.to_string(),
        ..ListQuery::of(library)
    };
    let Ok(list) = input.atlas.function_list(rev, &query) else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    for (_, ids, _) in crate::words::QUEUE_GROUPS {
        for g in list
            .groups
            .iter()
            .filter(|g| ids.contains(&g.group.as_str()))
        {
            for r in &g.rows {
                let left = crate::words::left(&r.left);
                let under = if left.is_empty() || g.group == "ready" {
                    r.function.library.clone()
                } else {
                    format!("{} · {left}", r.function.library)
                };
                rows.push(Row {
                    title: crate::words::entry(&r.name, &r.function, r.named),
                    under: Some(under),
                    tag: Some((crate::words::group(&g.group), group_ink(&g.group))),
                    hint: None,
                    enabled: true,
                    run: Run::Function(r.function.clone()),
                });
            }
        }
    }
    rows.truncate(FOUND);
    rows
}

/// The ink of a group's words: your move teal, ready green, conflicts red, the rest muted.
pub fn group_ink(group: &str) -> Ink {
    match group {
        "exhausted" => Ink::Teal,
        "ready" => Ink::Green,
        "contradicts" => Ink::Red,
        _ => Ink::Muted,
    }
}

/// The FreeBSD pages matched for the first functions found, each once.
fn pages(input: &PaletteIn<'_>, found: &[Row]) -> Vec<Row> {
    let rev = input.atlas.revision();
    let mut seen: Vec<PageId> = Vec::new();
    let mut rows = Vec::new();
    for r in found.iter().take(PAGES_OF) {
        let Run::Function(f) = &r.run else { continue };
        let Ok(pages) = input.atlas.pages_of(rev, f) else {
            continue;
        };
        let Some(page) = pages.freebsd else { continue };
        if seen.contains(&page) {
            continue;
        }
        seen.push(page.clone());
        rows.push(Row {
            title: format!("{}({})", page.name, page.section),
            under: None,
            tag: Some(("FreeBSD".into(), Ink::Muted)),
            hint: None,
            enabled: true,
            run: Run::Page(page, f.clone()),
        });
    }
    rows
}

impl Content {
    /// The sections as the block draws them, borrowed from these.
    pub fn block(&self) -> Vec<PaletteSection<'_>> {
        self.sections
            .iter()
            .map(|s| PaletteSection {
                heading: &s.heading,
                rows: s
                    .rows
                    .iter()
                    .map(|r| PaletteRow {
                        title: &r.title,
                        under: r.under.as_deref(),
                        tag: r.tag.as_ref().map(|(w, i)| (w.as_str(), *i)),
                        hint: r.hint.as_deref(),
                        enabled: r.enabled,
                    })
                    .collect(),
                inline: s.inline,
                empty: s.empty.as_deref(),
            })
            .collect()
    }

    /// What the row at (section, row) runs.
    pub fn run(&self, at: (usize, usize)) -> Option<Run> {
        self.sections
            .get(at.0)?
            .rows
            .get(at.1)
            .map(|r| r.run.clone())
    }

    /// Every command row's id, in order: what tests and the plain check read.
    pub fn commands(&self) -> Vec<&'static str> {
        self.sections
            .iter()
            .flat_map(|s| &s.rows)
            .filter_map(|r| match r.run {
                Run::Command(id) => Some(id),
                _ => None,
            })
            .collect()
    }
}

/// Every command the palette can find, by typing its title: none is reachable only by a key.
pub fn every_command_found() -> bool {
    COMMANDS
        .iter()
        .all(|c| shell::found(c.title).iter().any(|d| d.id == c.id))
}
