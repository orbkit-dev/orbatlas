//! The functions queue (board `Main`'s left column, ATL-55.6): a library's functions, or a set's
//! from every library, each row naming its library (ATL-74), in the queue's groups (conflicts,
//! your move, later, ready, not yours), each row with what is left of it, found by a search;
//! drawn by the [`crate::blocks::Queue`] block from atlas-api's list, worded by
//! [`crate::words`].

use egui::{RichText, Ui};

use atlas_api::{Atlas, FunctionId, FunctionList, ListQuery, ListView, Refusal, Revision};

use crate::blocks::{Queue, QueueAction, QueueGroup, QueueRow, QueueScope, RowTone};
use crate::theme::Tokens;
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
    /// ATL-66.5: only the functions exported where this says, among the platforms held.
    pub on: Option<atlas_api::OnPlatforms>,
    /// ATL-66.5: Project asked for from the queue (a platform nothing of which is measured yet).
    pub to_project: bool,
    /// A library picked in the list's own picker, for the shell to open (ATL-14), as the project
    /// view's Open does.
    pub open: Option<String>,
    /// ATL-74: a row of a set's queue in another library clicked, for the shell to open that
    /// library at it, as `open` opens one at its first function.
    pub open_at: Option<FunctionId>,
    /// Why the library picked did not open: under the picker (ATL-55.3).
    pub refused: Option<String>,
    /// ATL-55.11, board `Firmware`: each function's short mark while another firmware is
    /// compared, set by the shell each frame.
    pub marks: Vec<(FunctionId, String)>,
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
            on: None,
            to_project: false,
            open: None,
            open_at: None,
            refused: None,
            marks: Vec::new(),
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
    let mut note = match set {
        Some(s) => crate::words::set_note(n, s, &listing(list), list.unmeasured.len()),
        None => format!("{n} exported {functions} of {}.", list.library),
    };
    for unavailable in &list.unavailable_images {
        note.push_str(&format!(
            "\n{} / {}: {}",
            unavailable.library, unavailable.image, unavailable.reason
        ));
    }
    note
}

/// The libraries of a set's list that list a function, in its order (ATL-74).
pub fn listing(list: &FunctionList) -> Vec<&str> {
    list.libraries
        .iter()
        .filter(|(_, t)| t.groups.iter().any(|(_, n)| *n > 0))
        .map(|(l, _)| l.as_str())
        .collect()
}

/// The hover of the scope's note: the library's tally, or in a set's list each library's
/// (ATL-74), and the members no library measures by name (ATL-77).
pub fn note_hover(list: &FunctionList, set: Option<&str>) -> String {
    match set {
        Some(_) => {
            let tallies = crate::words::library_tallies(
                list.libraries
                    .iter()
                    .filter(|(l, _)| listing(list).contains(&l.as_str()))
                    .map(|(l, t)| (l.as_str(), t)),
            );
            let unmeasured =
                (!list.unmeasured.is_empty()).then(|| crate::words::not_measured(&list.unmeasured));
            [Some(tallies).filter(|t| !t.is_empty()), unmeasured]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join("\n")
        }
        None => format!("{}: {}", list.library, crate::words::tally(&list.tally)),
    }
}

/// Each row of `groups` whose function has a person's note in `notes` marked, the note's first
/// line said on the mark's hover; a row whose function has none is left unmarked.
pub fn mark_notes(groups: &mut [QueueGroup], notes: &[atlas_api::FunctionNote]) {
    for row in groups.iter_mut().flat_map(|g| g.rows.iter_mut()) {
        row.remark = notes
            .iter()
            .find(|n| crate::function_key::of(&n.function, "/") == row.key)
            .map(|n| n.first_line().to_string());
    }
}

/// The queue's groups of `list` (ATL-55.6): conflicts first and only where there are any, your
/// move, later (in progress and untouched, one group), ready, and not yours where there are any;
/// the internal view's groups as they come. `selected` is the function worked on.
pub fn groups(list: &FunctionList, selected: Option<&FunctionId>) -> Vec<QueueGroup> {
    // ATL-74: a set's list, from every library, each row naming its own.
    let of_set = !list.libraries.is_empty();
    let row = |r: &atlas_api::ListRow| {
        let note = match (&r.conflict, r.callers) {
            (_, Some(n)) => format!("called from {n} places"),
            (Some(c), _) => crate::words::queue_conflict(c),
            (None, _) => crate::words::left(&r.left),
        };
        let note = match &r.demangled {
            Some(d) => format!("{d} · {note}"),
            None => note,
        };
        let note = match &r.description {
            Some(d) => format!("{d} · {note}"),
            None => note,
        };
        let note = if of_set {
            crate::words::in_library(&r.function.library, &note)
        } else {
            note
        };
        let mut hover = vec![r.function.function.clone()];
        hover.extend(r.listed.as_ref().map(crate::words::by));
        hover.extend(r.tag.as_deref().map(crate::words::plain));
        if let Some(c) = &r.conflict {
            hover.push(format!("{}: {}", c.code, c.precise));
        }
        QueueRow {
            key: crate::function_key::of(&r.function, "/"),
            title: crate::words::entry(&r.name, &r.function, r.named),
            side: None,
            note,
            tag: crate::words::left_tag(&r.left).map(str::to_string),
            selected: selected == Some(&r.function),
            hover: Some(hover.join(" · ")),
            remark: None,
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
    /// The list asked for from `library`: its own, or the set's from every library, which names
    /// none so that one answer serves it from whichever library (ATL-74).
    pub fn query(&self, library: &str) -> ListQuery {
        ListQuery {
            library: if self.set.is_some() {
                String::new()
            } else {
                library.into()
            },
            view: self.view,
            set: self.set.clone(),
            search: self.search.trim().to_string(),
            on: self.on.clone(),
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

    pub fn ui(&mut self, ui: &mut Ui, _t: &Tokens, atlas: &dyn Atlas, sel: &mut Selection) {
        let launched = libraries_of(&atlas.functions());
        let Some(library) = sel
            .function
            .as_ref()
            .map(|f| f.library.clone())
            .or_else(|| launched.first().cloned())
        else {
            // The project still asked: no library is known yet.
            let project = atlas.project(atlas.revision());
            // ATL-66.5, board `States`: a platform the project holds that nothing is measured of
            // yet says so, and leads to Project, where its libraries of the store are.
            if let Some(p) = project.as_ref().ok().filter(|p| p.libraries.is_empty()) {
                use crate::blocks::{CardLook, CardPart, InfoCard};
                let title = crate::words::nothing_measured_on(&p.platform, p.firmware.as_deref());
                let body = crate::words::NOTHING_MEASURED_BODY;
                let out = InfoCard::new(CardLook::Plain)
                    .title(&title, false)
                    .part(CardPart::Text(body, crate::theme::Ink::Soft))
                    .primary(
                        crate::words::OPEN_PROJECT,
                        crate::atoms::ButtonKind::Primary,
                        None,
                    )
                    .label(&title)
                    .show(ui);
                if out.primary {
                    self.to_project = true;
                }
                return;
            }
            let words = if crate::cache::loading(&project) {
                "Loading…"
            } else {
                "no library"
            };
            crate::views::quiet(ui, words);
            return;
        };
        // The list first (ATL-31): asked before the project, it never waits behind it.
        let list = self.list(atlas, &library).clone();
        if let Ok(l) = &list {
            self.sets = l.sets.clone();
        }
        let sets = self.sets.clone();
        // Every library the project measures, and those the functions listed name.
        let project = atlas.project(atlas.revision());
        // ATL-66.5: the platforms the project holds, which the queue may be narrowed by.
        let held: Vec<String> = match &project {
            Ok(p) => p.platforms.iter().map(|h| h.platform.clone()).collect(),
            Err(_) => Vec::new(),
        };
        let mut libraries: Vec<String> = match project {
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
                Some(note_hover(l, self.set.as_deref())).filter(|h| !h.is_empty()),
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
        let mut groups = match &list {
            Ok(l) => groups(l, sel.function.as_ref()),
            Err(_) => Vec::new(),
        };
        // Board `Firmware`: a compared function carries its short mark.
        for row in groups.iter_mut().flat_map(|g| g.rows.iter_mut()) {
            if let Some((_, m)) = self
                .marks
                .iter()
                .find(|(f, _)| crate::function_key::of(f, "/") == row.key)
            {
                row.side = Some(m.clone());
            }
        }
        // A function with a person's note carries its mark (the library's notes, or the
        // project's in a set's scope).
        let of = self.set.is_none().then_some(library.as_str());
        if let Ok(notes) = atlas.notes(atlas.revision(), of) {
            mark_notes(&mut groups, &notes);
        }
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
        let ons = on_choices(&held);
        let platform_words: Vec<String> = ons
            .iter()
            .map(|o| crate::words::on_words(o.as_ref()))
            .collect();
        let chosen_on = ons.iter().position(|o| *o == self.on).unwrap_or_default();
        // ATL-55.11, board `States`: a queue that is empty says why and what to do next.
        let state = match &list {
            Ok(l) => self.state(atlas, l, &groups, &library),
            Err(_) => None,
        };
        match &state {
            Some(QueueState::NothingWaiting { .. }) => groups.retain(|g| g.key != "exhausted"),
            Some(QueueState::NoMatch { close, .. }) => {
                groups = if close.rows.is_empty() {
                    Vec::new()
                } else {
                    vec![close.clone()]
                }
            }
            _ => {}
        }
        let empty = match &state {
            Some(QueueState::NoMatch { .. }) => None,
            _ => empty.filter(|_| groups.iter().all(|g| g.rows.is_empty())),
        };
        let mut asked = None;
        let mut action = None;
        egui::ScrollArea::vertical()
            .id_salt("functions-queue")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut queue = Queue::new("functions", &groups)
                    .scope(Some(&scope))
                    .search(SEARCH, &search)
                    .views(VIEW, &views, chosen_view)
                    .empty(empty.as_deref());
                if ons.len() > 1 {
                    queue = queue.platforms(PLATFORMS, &platform_words, chosen_on);
                }
                if let Some(s) = &state {
                    let asked = &mut asked;
                    let set = self.set.as_deref();
                    let library = library.as_str();
                    queue = queue.between(move |ui| *asked = state_card(ui, s, set, library));
                }
                action = queue.show(ui);
                if let (Some(QueueState::NoMatch { .. }), Some(_)) = (&state, &self.set) {
                    let words = crate::words::search_all_of(&library);
                    if ui
                        .add(crate::atoms::Button::new(
                            &words,
                            crate::atoms::ButtonKind::Secondary,
                        ))
                        .clicked()
                    {
                        asked = Some(StateAsk::AllOfLibrary);
                    }
                }
                if let Some(why) = &self.refused {
                    crate::blocks::Refused::new(why).show(ui);
                }
            });
        match asked {
            Some(StateAsk::Open(key)) => action = Some(QueueAction::Open(key)),
            Some(StateAsk::Later) => {
                crate::blocks::queue::unfold(ui.ctx(), "functions", "in_progress+untouched")
            }
            Some(StateAsk::AllOfLibrary) => self.set = None,
            None => {}
        }
        match action {
            Some(QueueAction::Open(key)) => {
                let listed = list
                    .as_ref()
                    .ok()
                    .into_iter()
                    .flat_map(|list| &list.groups)
                    .flat_map(|g| &g.rows)
                    .map(|r| &r.function);
                let close = match &state {
                    Some(QueueState::NoMatch { functions, .. }) => functions.as_slice(),
                    _ => &[],
                };
                if let Some(f) = listed
                    .chain(close)
                    .find(|f| crate::function_key::of(f, "/") == key)
                    .cloned()
                {
                    if f.library == library {
                        sel.function = Some(f);
                        sel.token = None;
                        sel.step = None;
                    } else {
                        // ATL-74: a row of a set's queue in another library: the shell opens
                        // that library, as the library's menu does, at this function.
                        self.open_at = Some(f);
                    }
                }
            }
            Some(QueueAction::Search(text)) => self.search = text,
            Some(QueueAction::View(i)) => self.view = ListView::ALL[i],
            Some(QueueAction::Platforms(i)) => {
                if let Some(o) = ons.get(i) {
                    self.on = o.clone();
                }
            }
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

/// The platform filter's label (ATL-66.5).
pub const PLATFORMS: &str = "platforms";

/// What the queue may be narrowed to by where a function is exported, among the platforms the
/// project holds: every row first, each platform alone, then on every one; nothing to narrow
/// where it holds one.
fn on_choices(held: &[String]) -> Vec<Option<atlas_api::OnPlatforms>> {
    if held.len() < 2 {
        return vec![None];
    }
    let mut out = vec![None];
    out.extend(held.iter().map(|p| {
        Some(atlas_api::OnPlatforms::Only {
            platform: p.clone(),
        })
    }));
    out.push(Some(atlas_api::OnPlatforms::Both));
    out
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

/// ATL-55.11, board `States`: why the queue shows nothing to do, and the way on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueueState {
    /// No function of the library has a name yet: the first step of each is its name.
    NothingNamed {
        count: usize,
        first: Option<(String, String)>,
    },
    /// Nothing is the person's move, though functions are left for later.
    NothingWaiting { later: usize },
    /// A search that finds nothing, with the names close to it.
    NoMatch {
        close: QueueGroup,
        words: String,
        /// Identities from the unfiltered list that supplied the close matches.
        functions: Vec<FunctionId>,
    },
}

/// What a state card asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StateAsk {
    Open(String),
    Later,
    AllOfLibrary,
}

/// How many close matches a search that finds nothing offers.
pub const CLOSE: usize = 3;

impl FunctionsView {
    /// The state of the queue `list` shows, where it shows nothing to do.
    fn state(
        &self,
        atlas: &dyn Atlas,
        list: &FunctionList,
        groups: &[QueueGroup],
        library: &str,
    ) -> Option<QueueState> {
        let rows: Vec<&atlas_api::ListRow> = list.groups.iter().flat_map(|g| &g.rows).collect();
        let search = self.search.trim();
        if !search.is_empty() {
            if !rows.is_empty() {
                return None;
            }
            let all = ListQuery {
                search: String::new(),
                ..self.query(library)
            };
            let rev = atlas.revision();
            let (close, functions) = match atlas.function_list(rev, &all) {
                Ok(l) => {
                    let close = close_matches(&l, search);
                    let functions = l
                        .groups
                        .into_iter()
                        .flat_map(|g| g.rows)
                        .filter(|r| {
                            close
                                .iter()
                                .any(|c| c.key == crate::function_key::of(&r.function, "/"))
                        })
                        .map(|r| r.function)
                        .collect();
                    (close, functions)
                }
                Err(_) => (Vec::new(), Vec::new()),
            };
            let within = match &self.set {
                Some(s) => format!("set {s}"),
                None => library.to_string(),
            };
            return Some(QueueState::NoMatch {
                functions,
                words: format!("No function in {within} matches \"{search}\"."),
                close: QueueGroup {
                    key: "close".into(),
                    title: crate::words::CLOSE_MATCHES.into(),
                    count: close.len(),
                    note: String::new(),
                    tone: RowTone::Plain,
                    rows: close,
                    folded: false,
                    apart: false,
                },
            });
        }
        if self.view != ListView::All || rows.is_empty() {
            return None;
        }
        if rows.iter().all(|r| !r.named) {
            let first = groups
                .iter()
                .find(|g| g.key == "exhausted")
                .and_then(|g| g.rows.first())
                .or_else(|| groups.iter().flat_map(|g| &g.rows).next())
                .map(|r| (r.key.clone(), r.title.clone()));
            return Some(QueueState::NothingNamed {
                count: rows.len(),
                first,
            });
        }
        let moves = groups
            .iter()
            .find(|g| g.key == "exhausted")
            .map_or(0, |g| g.rows.len());
        let later = groups
            .iter()
            .find(|g| g.key == "in_progress+untouched")
            .map_or(0, |g| g.rows.len());
        (moves == 0 && later > 0).then_some(QueueState::NothingWaiting { later })
    }
}

/// The rows of `list` whose name is closest to `search`, a letter or two away: as the queue draws
/// them, each with its group.
pub fn close_matches(list: &FunctionList, search: &str) -> Vec<QueueRow> {
    let q = search.to_lowercase();
    let room = q.chars().count().div_ceil(3).max(1);
    let mut found: Vec<(usize, QueueRow)> = Vec::new();
    for g in &list.groups {
        for r in &g.rows {
            let d = distance_within(&q, &r.name.to_lowercase());
            if d <= room {
                found.push((
                    d,
                    QueueRow {
                        key: crate::function_key::of(&r.function, "/"),
                        title: crate::words::entry(&r.name, &r.function, r.named),
                        side: Some(crate::words::group(&g.group)),
                        note: String::new(),
                        tag: None,
                        selected: false,
                        hover: None,
                        remark: None,
                    },
                ));
            }
        }
    }
    found.sort_by_key(|(d, _)| *d);
    found.into_iter().take(CLOSE).map(|(_, r)| r).collect()
}

/// The fewest letters changed, added or taken away to make `q` a part of `name`.
fn distance_within(q: &str, name: &str) -> usize {
    let q: Vec<char> = q.chars().collect();
    let n: Vec<char> = name.chars().collect();
    // A row per letter of q; a part of name may start anywhere, so the first row costs nothing.
    let mut prev: Vec<usize> = vec![0; n.len() + 1];
    for (i, a) in q.iter().enumerate() {
        let mut row = vec![i + 1; n.len() + 1];
        for (j, b) in n.iter().enumerate() {
            let swap = prev[j] + usize::from(a != b);
            row[j + 1] = swap.min(prev[j + 1] + 1).min(row[j] + 1);
        }
        prev = row;
    }
    prev.into_iter().min().unwrap_or(q.len())
}

/// The card of the queue's state (board `States`), and what it asked.
fn state_card(
    ui: &mut Ui,
    state: &QueueState,
    set: Option<&str>,
    library: &str,
) -> Option<StateAsk> {
    use crate::atoms::ButtonKind;
    use crate::blocks::{CardLook, CardPart, InfoCard};
    use crate::theme::Ink;
    match state {
        QueueState::NothingNamed { count, first } => {
            let scope = match set {
                Some(s) => format!("set {s}"),
                None => library.to_string(),
            };
            let title = crate::words::nothing_named(&scope);
            let body = crate::words::nothing_named_body(*count);
            let start = first
                .as_ref()
                .map(|(_, entry)| crate::words::start_with(entry));
            let mut card = InfoCard::new(CardLook::Plain)
                .title(&title, false)
                .part(CardPart::Text(&body, Ink::Soft))
                .label(&title);
            if let Some(start) = &start {
                card = card.primary(
                    start,
                    ButtonKind::Primary,
                    Some(crate::words::START_WITH_WHY),
                );
            }
            let out = card.show(ui);
            out.primary
                .then(|| first.as_ref().map(|(k, _)| StateAsk::Open(k.clone())))
                .flatten()
        }
        QueueState::NothingWaiting { later } => {
            let scope = match set {
                Some(s) => format!("set {s}"),
                None => library.to_string(),
            };
            let title = crate::words::nothing_waiting(&scope);
            let body = crate::words::still_waiting(*later, set.is_some());
            let all = crate::words::work_on_all(library);
            let mut card = InfoCard::new(CardLook::Plain)
                .head(crate::words::QUEUE_GROUPS[1].0, Ink::Bright)
                .state("0", Ink::Bright)
                .title(&title, false)
                .part(CardPart::Text(&body, Ink::Soft))
                .primary(
                    crate::words::SEE_WHAT_EACH_NEEDS,
                    ButtonKind::Proposal,
                    None,
                )
                .label(&title);
            if set.is_some() {
                card = card.secondary(&all);
            }
            let out = card.show(ui);
            if out.primary {
                Some(StateAsk::Later)
            } else if out.secondary {
                Some(StateAsk::AllOfLibrary)
            } else {
                None
            }
        }
        QueueState::NoMatch { words, .. } => {
            let tk = crate::theme::Tokens::of(ui.ctx());
            ui.add(
                egui::Label::new(
                    RichText::new(words)
                        .font(tk.font(tk.text.body))
                        .color(tk.colour.fg),
                )
                .wrap(),
            );
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_keys_and_notes_distinguish_images_with_base_control() {
        use atlas_api::{Atlas, FunctionNote, ListQuery};
        let fake = atlas_fake::Fake::tiny();
        let mut list = fake
            .function_list(fake.revision(), &ListQuery::of("libSceTiny"))
            .unwrap();
        let mut row = list
            .groups
            .iter()
            .flat_map(|g| &g.rows)
            .next()
            .unwrap()
            .clone();
        let base = row.function.clone();
        row.function = FunctionId::in_image(&base.library, &base.function, "alternate.sprx");
        let alternate = row.function.clone();
        let group = list.groups.iter_mut().find(|g| !g.rows.is_empty()).unwrap();
        group.rows = vec![row.clone(), {
            row.function = base.clone();
            row
        }];
        list.groups
            .retain(|g| g.rows.iter().any(|r| r.function == alternate));
        let notes = [FunctionNote {
            platform: "ps4".into(),
            function: alternate.clone(),
            name: "synthetic".into(),
            ready: false,
            note: "Only in the alternate image.".into(),
        }];
        let mut groups = groups(&list, Some(&alternate));
        mark_notes(&mut groups, &notes);
        let rows: Vec<_> = groups.iter().flat_map(|g| &g.rows).collect();
        let chosen = rows.iter().find(|r| r.selected).unwrap();
        let control = rows.iter().find(|r| !r.selected).unwrap();
        assert_ne!(chosen.key, control.key);
        assert_eq!(chosen.remark.as_deref(), Some(notes[0].note.as_str()));
        assert_eq!(control.remark, None);
        assert_eq!(control.key, format!("{}/{}", base.library, base.function));
        let matches = close_matches(&list, &list.groups[0].rows[0].name);
        assert_eq!(matches.len(), 2);
        assert_ne!(matches[0].key, matches[1].key);
    }

    #[test]
    fn a_name_a_letter_or_two_away_is_close() {
        assert_eq!(distance_within("mmpa", "scekernelmmap"), 1);
        assert_eq!(distance_within("takes", "scetinytakespath"), 0);
        assert_eq!(distance_within("tkaes", "scetinytakespath"), 2);
        // Control: a name of other letters is far.
        assert!(distance_within("xyzw", "scetinytakespath") > 2);
    }
}
