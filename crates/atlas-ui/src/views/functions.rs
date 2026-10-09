//! The functions queue (board `Main`'s left column, ATL-55.6): a library's functions, or a set's
//! within it, in the queue's groups (conflicts, your move, later, ready, not yours), each row with
//! what is left of it, found by a search; drawn by the [`crate::blocks::Queue`] block from
//! atlas-api's list, worded by [`crate::words`].

use egui::{RichText, Ui};

use atlas_api::{Atlas, FunctionId, FunctionList, ListQuery, ListView, Refusal, Revision};

use crate::blocks::{Queue, QueueAction, QueueGroup, QueueRow, QueueScope, RowTone};
use crate::theme::Theme;
use crate::Selection;

/// The search's label (board `Main`), what tests find it by.
pub const SEARCH: &str = "Find a function or NID";
/// The scope's question.
pub const SCOPE: &str = "Show the functions of";
/// The views' picker's label.
pub const VIEW: &str = "view";

pub struct FunctionsView {
    /// The view, the set and the search asked for; the library is the selected function's.
    pub view: ListView,
    pub set: Option<String>,
    pub search: String,
    /// A library picked in the list's own picker, for the shell to open (ATL-14), as the project
    /// view's Open does.
    pub open: Option<String>,
    /// Why the library picked did not open: under the picker (ATL-55.3).
    pub refused: Option<String>,
    /// The sets the list last answered it can be narrowed to, kept while a list is refused.
    sets: Vec<String>,
    list: Option<(Revision, ListQuery, Result<FunctionList, Refusal>)>,
}

impl Default for FunctionsView {
    fn default() -> FunctionsView {
        FunctionsView {
            view: ListView::All,
            set: None,
            search: String::new(),
            open: None,
            refused: None,
            sets: Vec::new(),
            list: None,
        }
    }
}

/// The scope's choice of a set, and of a library.
pub fn set_choice(set: &str) -> String {
    format!("set: {set}")
}
pub fn library_choice(library: &str) -> String {
    format!("library: {library}")
}

/// What the scope's note says: how many it lists, of what.
pub fn scope_note(list: &FunctionList, set: Option<&str>) -> String {
    let n: usize = list.groups.iter().map(|g| g.rows.len()).sum();
    let functions = if n == 1 { "function" } else { "functions" };
    match set {
        Some(s) => format!("{n} {functions} of set {s} in {}.", list.library),
        None => format!("{n} exported {functions} of {}.", list.library),
    }
}

/// The queue's groups of `list` (ATL-55.6): conflicts first and only where there are any, your
/// move, later (in progress and untouched, one group), ready, and not yours where there are any;
/// the internal view's groups as they come. `selected` is the function worked on.
pub fn groups(list: &FunctionList, selected: Option<&FunctionId>) -> Vec<QueueGroup> {
    let row = |r: &atlas_api::ListRow| {
        let note = match (&r.conflict, r.callers) {
            (_, Some(n)) => format!("called from {n} places"),
            (Some(c), _) => crate::words::plain(c),
            (None, _) => crate::words::left(&r.left),
        };
        let mut hover = vec![r.function.function.clone()];
        hover.extend(r.tag.as_deref().map(crate::words::plain));
        QueueRow {
            key: format!("{}/{}", r.function.library, r.function.function),
            title: crate::words::entry(&r.name, &r.function, r.named),
            side: None,
            note,
            tag: crate::words::left_tag(&r.left).map(str::to_string),
            selected: selected == Some(&r.function),
            hover: Some(hover.join(" · ")),
        }
    };
    // Each group in the list's order; your move with the fewest steps left first (ATL-55.6),
    // the nearest to done leading, the list's order kept between equals.
    let rows_of = |ids: &[&str]| -> Vec<QueueRow> {
        let mut rows: Vec<&atlas_api::ListRow> = ids
            .iter()
            .flat_map(|id| list.groups.iter().filter(move |g| g.group == *id))
            .flat_map(|g| g.rows.iter())
            .collect();
        if ids == ["exhausted"] {
            rows.sort_by_key(|r| r.left.len());
        }
        rows.into_iter().map(row).collect()
    };
    let queue = list.groups.iter().all(|g| {
        crate::words::QUEUE_GROUPS
            .iter()
            .any(|(_, ids, _)| ids.contains(&g.group.as_str()))
    });
    if !queue {
        // The internal view (ATL-39): its own groups.
        return list
            .groups
            .iter()
            .map(|g| QueueGroup {
                key: g.group.clone(),
                title: crate::words::group(&g.group),
                count: g.rows.len(),
                note: crate::words::group_detail(&g.group)
                    .unwrap_or_default()
                    .into(),
                tone: RowTone::Plain,
                rows: g.rows.iter().map(row).collect(),
                folded: false,
                apart: false,
            })
            .collect();
    }
    let count = |id: &str| {
        list.groups
            .iter()
            .filter(|g| g.group == id)
            .map(|g| g.rows.len())
            .sum::<usize>()
    };
    crate::words::QUEUE_GROUPS
        .iter()
        .filter_map(|(title, ids, note)| {
            let rows = rows_of(ids);
            let (tone, folded, always) = match *title {
                "Conflicts" => (RowTone::Conflict, false, false),
                "Your move" => (RowTone::Move, false, true),
                "Ready" => (RowTone::Ready, true, true),
                "Later" => (RowTone::Plain, true, true),
                _ => (RowTone::Plain, true, false),
            };
            if rows.is_empty() && !always {
                return None;
            }
            let note = if *title == "Not yours" {
                crate::words::not_yours(count("linked"), count("system"))
            } else {
                note.to_string()
            };
            // The function worked on opens its group, folded or not.
            let apart = folded;
            let folded = folded && !rows.iter().any(|r| r.selected);
            Some(QueueGroup {
                key: ids.join("+"),
                title: title.to_string(),
                count: rows.len(),
                note,
                tone,
                rows,
                folded,
                apart,
            })
        })
        .collect()
}

impl FunctionsView {
    pub fn query(&self, library: &str) -> ListQuery {
        ListQuery {
            library: library.into(),
            view: self.view,
            set: self.set.clone(),
            search: self.search.trim().to_string(),
        }
    }

    /// The list asked for, read again when the query or the revision changed.
    pub fn list(&mut self, atlas: &dyn Atlas, library: &str) -> &Result<FunctionList, Refusal> {
        let q = self.query(library);
        let rev = atlas.revision();
        let fresh = matches!(&self.list, Some((r, lq, a)) if *r == rev && *lq == q && !crate::cache::loading(a));
        if !fresh {
            let (answer, at) = crate::cache::answered(rev, || atlas.function_list(rev, &q));
            self.list = Some((at, q, answer));
        }
        match &self.list {
            Some((_, _, l)) => l,
            None => unreachable!("the list was just read"),
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, t: &Theme, atlas: &dyn Atlas, sel: &mut Selection) {
        let launched = libraries_of(&atlas.functions());
        let Some(library) = sel
            .function
            .as_ref()
            .map(|f| f.library.clone())
            .or_else(|| launched.first().cloned())
        else {
            // The project still asked: no library is known yet.
            let words = if crate::cache::loading(&atlas.project(atlas.revision())) {
                "Loading…"
            } else {
                "no library"
            };
            ui.label(RichText::new(words).color(t.dim));
            return;
        };
        // The list first (ATL-31): asked before the project, it never waits behind it.
        let list = self.list(atlas, &library).clone();
        if let Ok(l) = &list {
            self.sets = l.sets.clone();
        }
        let sets = self.sets.clone();
        // Every library the project measures, and those the functions listed name.
        let mut libraries: Vec<String> = match atlas.project(atlas.revision()) {
            Ok(p) => p.libraries.into_iter().map(|l| l.library).collect(),
            Err(_) => Vec::new(),
        };
        for l in launched {
            if !libraries.contains(&l) {
                libraries.push(l);
            }
        }
        let mut choices = Vec::new();
        let mut menus = Vec::new();
        let mut menu_first = Vec::new();
        if let Some(first) = self.set.clone().or_else(|| sets.first().cloned()) {
            choices.push(set_choice(&first));
            menus.push(if sets.len() > 1 {
                sets.clone()
            } else {
                Vec::new()
            });
            menu_first.push(true);
        }
        choices.push(library_choice(&library));
        menus.push(if libraries.len() > 1 {
            libraries.clone()
        } else {
            Vec::new()
        });
        menu_first.push(false);
        let chosen = if self.set.is_some() {
            0
        } else {
            choices.len() - 1
        };
        let (note, hover) = match &list {
            Ok(l) => (
                scope_note(l, self.set.as_deref()),
                Some(format!("{}: {}", l.library, crate::words::tally(&l.tally))),
            ),
            Err(r) => (crate::words::refusal(r), None),
        };
        let scope = QueueScope {
            label: SCOPE.into(),
            choices,
            chosen,
            menus,
            menu_first,
            note,
            note_hover: hover,
        };
        let groups = match &list {
            Ok(l) => groups(l, sel.function.as_ref()),
            Err(_) => Vec::new(),
        };
        let search = self.search.clone();
        // The list still asked, the queue says so (ATL-55.8: the material no longer reads a page
        // of its own before a function is chosen).
        let loading = crate::cache::loading(&list).then(|| "Loading…".to_string());
        let empty = loading.or_else(|| {
            (!search.trim().is_empty()).then(|| {
                let within = match &self.set {
                    Some(s) => format!("set {s}"),
                    None => library.clone(),
                };
                format!("No function in {within} matches \"{}\".", search.trim())
            })
        });
        // ATL-39's views (sce, named, no name yet, conflicts, not exported): no place on the
        // board, kept under the search.
        let views: Vec<String> = ListView::ALL
            .iter()
            .map(|v| crate::words::list_view(*v).to_string())
            .collect();
        let chosen_view = ListView::ALL
            .iter()
            .position(|v| *v == self.view)
            .unwrap_or_default();
        let mut action = None;
        egui::ScrollArea::vertical()
            .id_salt("functions-queue")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                action = Queue::new("functions", &groups)
                    .scope(Some(&scope))
                    .search(SEARCH, &search)
                    .views(VIEW, &views, chosen_view)
                    .empty(empty.as_deref())
                    .show(ui);
                if let Some(why) = &self.refused {
                    crate::blocks::Refused::new(why).show(ui);
                }
            });
        match action {
            Some(QueueAction::Open(key)) => {
                if let Some((library, function)) = key.split_once('/') {
                    sel.function = Some(FunctionId {
                        library: library.into(),
                        function: function.into(),
                    });
                    sel.token = None;
                    sel.step = None;
                }
            }
            Some(QueueAction::Search(text)) => self.search = text,
            Some(QueueAction::View(i)) => self.view = ListView::ALL[i],
            Some(QueueAction::Scope(i)) => {
                self.set = if i + 1 == scope.choices.len() {
                    None
                } else {
                    sets.first().cloned()
                };
            }
            Some(QueueAction::ScopeItem { choice, item }) => {
                if choice + 1 == scope.choices.len() {
                    if let Some(l) = libraries.get(item).filter(|l| **l != library) {
                        // Another library picked: the shell opens it at its first function
                        // (ATL-14).
                        self.open = Some(l.clone());
                    }
                } else {
                    self.set = sets.get(item).cloned();
                }
            }
            None => {}
        }
    }
}

/// The libraries `functions` name, in their order, once each.
fn libraries_of(functions: &[(FunctionId, String)]) -> Vec<String> {
    let mut libraries: Vec<String> = Vec::new();
    for (f, _) in functions {
        if !libraries.contains(&f.library) {
            libraries.push(f.library.clone());
        }
    }
    libraries
}

/// The first function of `library` as its list shows it (ATL-14): what opening a library shows,
/// asked as every query is, so [`Refusal::Loading`] until it has answered; a library that lists
/// none is refused.
pub fn first_of(atlas: &dyn Atlas, library: &str) -> Result<FunctionId, Refusal> {
    let list = atlas.function_list(atlas.revision(), &ListQuery::of(library))?;
    list.groups
        .iter()
        .flat_map(|g| &g.rows)
        .map(|r| r.function.clone())
        .next()
        .ok_or_else(|| Refusal::NotFound {
            why: format!("{library} lists no function"),
        })
}
