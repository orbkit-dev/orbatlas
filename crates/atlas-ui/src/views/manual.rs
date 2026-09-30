//! The manual view: a page as the pinned mandoc renders it to Markdown, through egui_commonmark;
//! its `man:` links lead to other pages.

use egui::{RichText, Ui};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};

use atlas_api::{Atlas, ManualPage, PageId, Refusal, Revision};

use crate::theme::Theme;

pub struct ManualView {
    pub page: PageId,
    back: Vec<PageId>,
    shown: Option<(Revision, PageId, Result<ManualPage, Refusal>)>,
    links: Vec<String>,
    cache: CommonMarkCache,
}

impl ManualView {
    pub fn new(page: PageId) -> ManualView {
        ManualView {
            page,
            back: Vec::new(),
            shown: None,
            links: Vec::new(),
            cache: CommonMarkCache::default(),
        }
    }

    /// Every `man:` link of a page's Markdown: egui_commonmark reports a click only on a link it
    /// was told of before the page is drawn.
    pub fn links(markdown: &str) -> Vec<String> {
        let mut links: Vec<String> = markdown
            .match_indices("](man:")
            .filter_map(|(at, _)| {
                let rest = &markdown[at + 2..];
                rest.find(')').map(|end| rest[..end].to_string())
            })
            .collect();
        links.sort();
        links.dedup();
        links
    }

    pub fn go(&mut self, page: PageId) {
        if page != self.page {
            self.back.push(std::mem::replace(&mut self.page, page));
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, t: &Theme, atlas: &dyn Atlas) {
        let rev = atlas.revision();
        let fresh = matches!(&self.shown, Some((r, p, _)) if *r == rev && *p == self.page);
        if !fresh {
            let answer = atlas.manual(rev, &self.page);
            self.cache.link_hooks_clear();
            self.links = answer
                .as_ref()
                .map(|p| ManualView::links(&p.markdown))
                .unwrap_or_default();
            for l in &self.links {
                self.cache.add_link_hook(l.clone());
            }
            self.shown = Some((rev, self.page.clone(), answer));
        }
        ui.horizontal_wrapped(|ui| {
            if !self.back.is_empty() && ui.button("← back").clicked() {
                if let Some(p) = self.back.pop() {
                    self.page = p;
                }
            }
            ui.label(
                RichText::new(format!("{}({})", self.page.name, self.page.section)).color(t.bright),
            );
            if let Some((_, _, Ok(p))) = &self.shown {
                // Truncated: a row wider than the tab would widen the page under it.
                ui.add(
                    egui::Label::new(RichText::new(&p.from).size(t.small).color(t.dim)).truncate(),
                );
            }
        });
        ui.separator();
        let Some((_, _, answer)) = &self.shown else {
            return;
        };
        let markdown = match answer {
            Ok(p) => p.markdown.clone(),
            Err(r) => {
                ui.label(RichText::new(r.to_string()).color(t.red));
                return;
            }
        };
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                CommonMarkViewer::new().show(ui, &mut self.cache, &markdown);
            });
        let followed = self
            .links
            .iter()
            .find(|l| self.cache.get_link_hook(l) == Some(true))
            .and_then(|l| PageId::from_link(l));
        if let Some(page) = followed {
            self.go(page);
        }
    }
}
