//! The code view's Call sites (ATL-84): every call site of the function worked on, beside C,
//! Assembly, Both and Manual page in the material's head. Its list is atlas-api's `call_sites`,
//! asked only while the tab is shown (never at the function's opening), read from the
//! cross-reference index and the measurement with nothing decompiled. It says how many sites each
//! source holds before it lists them, in the queue's groups (its own image, the other libraries,
//! each caller corpus), each site with what the measurement records there, found by a search, and
//! drawn only as far as the rows in view. A click on a site asks for that one caller's code: the
//! code view shows it at the call, as a call followed is ([`super::code::CodeView::open_at`]).

use atlas_api::{Atlas, CallSites, FunctionId, Refusal};
use egui::{RichText, Ui};

use crate::blocks::queue::{Queue, QueueAction, QueueGroup, QueueRow, RowTone};
use crate::theme::Tokens;
use crate::words;

/// The tab's own state: what is searched for.
#[derive(Default)]
pub struct SitesView {
    pub search: String,
}

/// A site's key in the queue: its group and its place there.
fn key(group: usize, site: usize) -> String {
    format!("{group}:{site}")
}

fn place(key: &str) -> Option<(usize, usize)> {
    let (g, s) = key.split_once(':')?;
    Some((g.parse().ok()?, s.parse().ok()?))
}

/// The queue's groups of `sites`, narrowed by `search`: each source with its count (every site of
/// it, before the search narrows its rows) and its note.
pub fn groups(sites: &CallSites, search: &str) -> Vec<QueueGroup> {
    sites
        .groups
        .iter()
        .enumerate()
        .map(|(g, group)| QueueGroup {
            key: format!("source-{g}"),
            title: words::site_source(&group.source),
            count: group.sites.len(),
            note: words::group_note(group),
            tone: RowTone::Plain,
            rows: group
                .sites
                .iter()
                .enumerate()
                .filter(|(_, s)| words::site_matches(s, search))
                .map(|(i, s)| QueueRow {
                    key: key(g, i),
                    title: words::site_caller(s),
                    side: Some(words::site_at(s)),
                    note: words::site_note(s),
                    tag: None,
                    selected: false,
                    hover: None,
                    remark: None,
                })
                .collect(),
            folded: false,
            apart: false,
        })
        .collect()
}

impl SitesView {
    /// The list of `function`'s call sites; the caller asked for, and the address of its call.
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        atlas: &dyn Atlas,
        function: Option<&FunctionId>,
    ) -> Option<(FunctionId, u64)> {
        let t = Tokens::of(ui.ctx());
        let Some(function) = function else {
            super::quiet(ui, "choose a function");
            return None;
        };
        let answer = atlas.call_sites(atlas.revision(), function);
        let sites = match answer {
            Ok(s) => s,
            Err(Refusal::Loading) => {
                super::quiet(ui, words::SITES_READING);
                return None;
            }
            Err(r) => {
                super::unread(ui, &r);
                return None;
            }
        };
        let groups = groups(&sites, &self.search);
        let mut action = None;
        egui::ScrollArea::vertical()
            .id_salt("call-sites")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(words::sites_summary(&sites))
                            .font(t.font(t.text.body))
                            .color(t.colour.fg),
                    )
                    .wrap(),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(words::SITES_HINT_ROW)
                            .font(t.font(t.text.small))
                            .color(t.colour.muted),
                    )
                    .wrap(),
                );
                let empty = (!self.search.trim().is_empty()).then_some(words::SITES_NONE_FOUND);
                action = Queue::new("call-sites", &groups)
                    .search(words::SITES_SEARCH, &self.search)
                    .hint(words::SITES_HINT)
                    .empty(empty)
                    .rows_in_view()
                    .show(ui);
                if !sites.problems.is_empty() {
                    let all: Vec<String> = sites.problems.iter().map(|p| words::plain(p)).collect();
                    ui.add(
                        egui::Label::new(
                            RichText::new(words::sites_unread(sites.problems.len()))
                                .font(t.font(t.text.small))
                                .color(t.colour.muted),
                        )
                        .wrap(),
                    )
                    .on_hover_text(all.join("\n"));
                }
            });
        match action? {
            QueueAction::Search(s) => {
                self.search = s;
                None
            }
            QueueAction::Open(k) => {
                let (g, i) = place(&k)?;
                let site = sites.groups.get(g)?.sites.get(i)?;
                Some((site.opens.clone()?, site.at))
            }
            _ => None,
        }
    }
}
