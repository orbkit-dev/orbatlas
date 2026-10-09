//! The manual view and FreeBSD's page view (ATL-2.7): a page as the pinned mandoc renders it to
//! Markdown, through egui_commonmark; its `man:` links lead to other pages in the view, with the
//! way back. Each follows the function selected to its page. A blockquote is drawn here rather
//! than by egui_commonmark, which draws a link inside one in the quote's weak colour: its lines are
//! given to egui_commonmark unquoted, inside a quote's frame, so a link there is a link's colour.
//! The text is selectable across paragraphs and copied as it is shown.

use egui::{RichText, Ui};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};

use atlas_api::{Atlas, FunctionId, ManualPage, PageId, Refusal, Revision};

use crate::theme::Theme;
use crate::Selection;

/// Which of a function's pages a view follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageKind {
    /// Its manual page, written from names/.
    Manual,
    /// The FreeBSD page matched for it.
    Freebsd,
}

pub struct ManualView {
    pub page: PageId,
    pub kind: PageKind,
    back: Vec<PageId>,
    shown: Option<(Revision, PageId, Result<ManualPage, Refusal>)>,
    links: Vec<String>,
    cache: CommonMarkCache,
    /// The function whose page was last gone to.
    followed: Option<FunctionId>,
    /// The function selected has no page of this kind: what the view says.
    none: Option<String>,
    /// Blockquotes drawn by the view (on), or by egui_commonmark (a test's control).
    pub own_quotes: bool,
    /// The function recorded as followed before its pages answer, Loading dropped (a test's
    /// control: ATL-19's bug). Off, it is recorded only once they answer.
    pub record_first: bool,
}

/// A run of a page's Markdown: prose, or the lines of a blockquote unquoted.
#[derive(Debug, PartialEq, Eq)]
pub enum Block {
    Prose(String),
    Quote(String),
}

/// A page's Markdown cut into prose and blockquotes, a code fence kept whole.
pub fn blocks(markdown: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut prose = String::new();
    let mut quote = String::new();
    let mut fence = false;
    for line in markdown.lines() {
        if line.trim_start().starts_with("```") {
            fence = !fence;
        }
        let quoted = !fence && line.starts_with('>');
        if quoted {
            if !prose.is_empty() {
                out.push(Block::Prose(std::mem::take(&mut prose)));
            }
            let body = line[1..].strip_prefix(' ').unwrap_or(&line[1..]);
            quote.push_str(body);
            quote.push('\n');
        } else {
            if !quote.is_empty() {
                out.push(Block::Quote(std::mem::take(&mut quote)));
            }
            prose.push_str(line);
            prose.push('\n');
        }
    }
    if !quote.is_empty() {
        out.push(Block::Quote(quote));
    }
    if !prose.is_empty() {
        out.push(Block::Prose(prose));
    }
    out
}

/// A page's Markdown as the text it shows: no markup, links as their text, entities decoded.
pub fn plain_text(markdown: &str) -> String {
    let mut out = String::new();
    for line in markdown.lines() {
        let mut l = line.trim_end().to_string();
        while let Some(rest) = l.strip_prefix('>') {
            l = rest.strip_prefix(' ').unwrap_or(rest).to_string();
        }
        let l = l.trim_start_matches('#').trim_start().to_string();
        // [text](target) -> text
        let mut s = String::new();
        let mut rest = l.as_str();
        while let Some(open) = rest.find('[') {
            let Some(close) = rest[open..].find("](").map(|c| open + c) else {
                break;
            };
            let Some(end) = rest[close..].find(')').map(|e| close + e) else {
                break;
            };
            s.push_str(&rest[..open]);
            s.push_str(&rest[open + 1..close]);
            rest = &rest[end + 1..];
        }
        s.push_str(rest);
        let s = s
            .replace("**", "")
            .replace('`', "")
            .replace("\\*", "\u{0}")
            .replace('*', "")
            .replace('\u{0}', "*")
            .replace("&#160;", " ")
            .replace("&#45;", "-")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&")
            .replace('\\', "");
        out.push_str(&s);
        out.push('\n');
    }
    out
}

impl ManualView {
    pub fn new(page: PageId) -> ManualView {
        ManualView::of(PageKind::Manual, page)
    }

    pub fn of(kind: PageKind, page: PageId) -> ManualView {
        ManualView {
            page,
            kind,
            back: Vec::new(),
            shown: None,
            links: Vec::new(),
            cache: CommonMarkCache::default(),
            followed: None,
            none: None,
            own_quotes: true,
            record_first: false,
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

    /// `page` asked for while `function` is selected (an evidence entry's, ATL-55.8): gone to,
    /// and the function counted as followed, so the view stays on it.
    pub fn asked(&mut self, page: PageId, function: Option<FunctionId>) {
        self.go(page);
        self.followed = function;
        self.none = None;
    }

    pub fn go(&mut self, page: PageId) {
        if page != self.page {
            self.back.push(std::mem::replace(&mut self.page, page));
        }
    }

    /// The page shown, as its text, where it was read.
    pub fn text(&self) -> Option<String> {
        match &self.shown {
            Some((_, _, Ok(p))) => Some(plain_text(&p.markdown)),
            _ => None,
        }
    }

    /// To the selected function's page, once each time the selection changes: the function is
    /// recorded as followed only once its pages have answered, and asked again while they are
    /// Loading (ATL-19).
    fn follow(&mut self, atlas: &dyn Atlas, sel: &Selection) {
        if sel.function == self.followed {
            return;
        }
        let Some(f) = &sel.function else {
            self.followed = None;
            self.none = None;
            return;
        };
        if self.record_first {
            self.followed = Some(f.clone());
        }
        let pages = atlas.pages_of(atlas.revision(), f);
        if crate::cache::loading(&pages) {
            return;
        }
        self.followed = Some(f.clone());
        self.none = None;
        let page = pages.ok().map(|p| match self.kind {
            PageKind::Manual => p.manual,
            PageKind::Freebsd => p.freebsd,
        });
        match page {
            Some(Some(p)) => self.go(p),
            Some(None) => {
                self.none = Some(match self.kind {
                    PageKind::Manual => "no manual page is written for this function yet".into(),
                    PageKind::Freebsd => "no FreeBSD page is matched for this function".into(),
                })
            }
            None => {}
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, t: &Theme, atlas: &dyn Atlas, sel: &Selection) {
        self.follow(atlas, sel);
        let rev = atlas.revision();
        let fresh = matches!(&self.shown, Some((r, p, a)) if *r == rev && *p == self.page && !crate::cache::loading(a));
        let (answer, at) = match fresh {
            true => (None, rev),
            false => {
                let (a, at) = crate::cache::answered(rev, || atlas.manual(rev, &self.page));
                (Some(a), at)
            }
        };
        // ATL-38: the page before the edit, while the new one is asked, is kept as it was.
        let kept = matches!(&self.shown, Some((r, p, a)) if *r == at && *p == self.page && !crate::cache::loading(a));
        if let Some(answer) = answer.filter(|_| !kept) {
            self.cache.link_hooks_clear();
            self.links = answer
                .as_ref()
                .map(|p| ManualView::links(&p.markdown))
                .unwrap_or_default();
            for l in &self.links {
                self.cache.add_link_hook(l.clone());
            }
            self.shown = Some((at, self.page.clone(), answer));
        }
        let mut copy = false;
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
                copy = ui.button("Copy the page").clicked();
                // Truncated: a row wider than the tab would widen the page under it.
                ui.add(
                    egui::Label::new(
                        RichText::new(crate::words::plain(&p.from))
                            .size(t.small)
                            .color(t.dim),
                    )
                    .truncate(),
                );
            }
        });
        if let Some(none) = &self.none {
            ui.label(RichText::new(none).size(t.small).color(t.dim));
        }
        ui.separator();
        if copy {
            if let Some(text) = self.text() {
                ui.ctx().copy_text(text);
            }
        }
        let Some((_, _, answer)) = &self.shown else {
            return;
        };
        let markdown = match answer {
            Ok(p) => p.markdown.clone(),
            Err(r) => {
                ui.label(RichText::new(crate::words::refusal(r)).color(t.red));
                return;
            }
        };
        let own = self.own_quotes;
        let cache = &mut self.cache;
        let links = &self.links;
        // Each show clears the hooks of the one before: a click is read after each block.
        let mut followed: Option<String> = None;
        let mut clicked = |cache: &CommonMarkCache| {
            if followed.is_none() {
                followed = links
                    .iter()
                    .find(|l| cache.get_link_hook(l) == Some(true))
                    .cloned();
            }
        };
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if !own {
                    CommonMarkViewer::new().show(ui, cache, &markdown);
                    clicked(cache);
                    return;
                }
                for (i, b) in blocks(&markdown).iter().enumerate() {
                    ui.push_id(i, |ui| match b {
                        Block::Prose(text) => {
                            CommonMarkViewer::new().show(ui, cache, text);
                            clicked(cache);
                        }
                        Block::Quote(text) => {
                            let r = egui::Frame::new()
                                .inner_margin(egui::Margin {
                                    left: 14,
                                    right: 0,
                                    top: 2,
                                    bottom: 2,
                                })
                                .show(ui, |ui| {
                                    CommonMarkViewer::new().show(ui, cache, text);
                                    clicked(cache);
                                })
                                .response
                                .rect;
                            ui.painter().vline(
                                r.left() + 4.0,
                                r.y_range(),
                                egui::Stroke::new(2.0, t.line_strong),
                            );
                        }
                    });
                }
            });
        if let Some(page) = followed.as_deref().and_then(PageId::from_link) {
            self.go(page);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blockquote_is_cut_out_unquoted_and_a_fence_is_kept_whole() {
        let md = "a\n> see [x(2)](man:x.2)\n> more\nb\n```\n> not a quote\n```\n";
        assert_eq!(
            blocks(md),
            vec![
                Block::Prose("a\n".into()),
                Block::Quote("see [x(2)](man:x.2)\nmore\n".into()),
                Block::Prose("b\n```\n> not a quote\n```\n".into()),
            ]
        );
        // Control: a page with no quote is one run of prose.
        assert_eq!(blocks("a\nb\n"), vec![Block::Prose("a\nb\n".into())]);
    }

    #[test]
    fn a_page_s_text_has_no_markup() {
        assert_eq!(
            plain_text(
                "# NAME\n**unlink** - remove\n> see [chflags(2)](man:chflags.2)\n\
                 *const char \\*path*\nC&#160;Library &lt;x>"
            ),
            "NAME\nunlink - remove\nsee chflags(2)\nconst char *path\nC Library <x>\n"
        );
        // Control: plain words stay as they are.
        assert_eq!(plain_text("plain words"), "plain words\n");
    }
}
