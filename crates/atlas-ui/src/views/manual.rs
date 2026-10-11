//! The manual view and FreeBSD's page view (ATL-2.7): a page as the pinned mandoc renders it to
//! Markdown, read back into [`Prose`] and drawn by it, as every manual page in the app is: in a
//! card section by section, as board `Errors` draws FreeBSD's page, each section's title as its
//! row and its text, with the structure mandoc gives it, under it. Its `man:` links lead to other
//! pages in the view, with the way back. Each follows the function selected to its page. The text
//! is selectable across paragraphs and sections (each line a selectable label of one layer) and
//! copied as it is shown.

use egui::{RichText, Ui};

use atlas_api::{Atlas, FunctionId, ManualPage, PageId, Refusal, Revision};

use crate::atoms::{Button, ButtonKind};
use crate::blocks::freebsd_page::COPY;
use crate::blocks::prose::{self, Prose};
use crate::theme::Tokens;

/// The way back to the page a link was followed from.
pub const BACK: &str = crate::blocks::code_view::BACK;
use crate::Selection;

/// Which of a function's pages a view follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageKind {
    /// Its manual page, written from names/.
    Manual,
    /// The FreeBSD page matched for it.
    Freebsd,
}

/// A page read into its sections: the title (`None` for the page's title line before the first)
/// and its blocks.
pub type Sections = Vec<(Option<String>, Vec<Prose>)>;

pub struct ManualView {
    pub page: PageId,
    pub kind: PageKind,
    back: Vec<PageId>,
    shown: Option<(Revision, PageId, Result<ManualPage, Refusal>)>,
    /// The page shown, read into its sections once each time it is answered.
    read: Sections,
    /// The function whose page was last gone to.
    followed: Option<FunctionId>,
    /// The function selected has no page of this kind: what the view says.
    none: Option<String>,
    /// Links drawn in the link colour and followed (on), or drawn as the text around them (a
    /// test's control).
    pub links: bool,
    /// The function recorded as followed before its pages answer, Loading dropped (a test's
    /// control: ATL-19's bug). Off, it is recorded only once they answer.
    pub record_first: bool,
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
        out.push_str(&prose::inline(&l));
        out.push('\n');
    }
    out
}

/// A page's Markdown read into its sections, as the material reads the function's page.
pub fn sections(markdown: &str) -> Sections {
    prose::cut(&[markdown.to_string()])
        .into_iter()
        .map(|(title, lines)| (title, prose::of_markdown(&lines)))
        .filter(|(title, blocks)| title.is_some() || !blocks.is_empty())
        .collect()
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
            read: Vec::new(),
            followed: None,
            none: None,
            links: true,
            record_first: false,
        }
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

    pub fn ui(&mut self, ui: &mut Ui, t: &Tokens, atlas: &dyn Atlas, sel: &Selection) {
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
            self.read = answer
                .as_ref()
                .map(|p| sections(&p.markdown))
                .unwrap_or_default();
            self.shown = Some((at, self.page.clone(), answer));
        }
        let mut copy = false;
        // ATL-55.13: the head as FreeBSD's page on demand draws it (board `Errors`): the way
        // back, the page's name, Copy the page, where it is read from.
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = t.space.gap;
            if !self.back.is_empty()
                && ui
                    .add(Button::new(BACK, ButtonKind::Secondary).small())
                    .clicked()
            {
                if let Some(p) = self.back.pop() {
                    self.page = p;
                }
            }
            ui.label(
                RichText::new(format!("{}({})", self.page.name, self.page.section))
                    .font(t.bold_in(ui.ctx(), t.text.body))
                    .color(t.colour.bright),
            );
            if let Some((_, _, Ok(p))) = &self.shown {
                copy = ui
                    .add(Button::new(COPY, ButtonKind::Secondary).small())
                    .clicked();
                // Truncated: a row wider than the tab would widen the page under it.
                ui.add(
                    egui::Label::new(
                        RichText::new(crate::words::plain(&p.from))
                            .font(t.font(t.text.small))
                            .color(t.colour.muted),
                    )
                    .truncate(),
                );
            }
        });
        if let Some(none) = &self.none {
            ui.label(
                RichText::new(none)
                    .font(t.font(t.text.small))
                    .color(t.colour.muted),
            );
        }
        ui.add_space(t.space.small);
        if copy {
            if let Some(text) = self.text() {
                ui.ctx().copy_text(text);
            }
        }
        let Some((_, _, answer)) = &self.shown else {
            return;
        };
        if let Err(r) = answer {
            crate::views::unread(ui, r);
            return;
        }
        let followed = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| page(ui, t, &self.read, self.links))
            .inner;
        if let Some(page) = followed.as_deref().and_then(PageId::from_link) {
            self.go(page);
        }
    }
}

/// A page's sections in a card, as board `Errors` draws FreeBSD's page with its sections open:
/// the page's title line muted, each section's title as its row (the code's letters), its text
/// under it as [`Prose`] draws it. The `man:` link clicked.
pub fn page(ui: &mut Ui, t: &Tokens, sections: &Sections, links: bool) -> Option<String> {
    let c = &t.colour;
    egui::Frame::new()
        .fill(c.bg)
        .stroke(egui::Stroke::new(1.0, c.line_strong))
        .corner_radius(f32::from(t.radius.card))
        .inner_margin(egui::Margin::same(t.space.card as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.0;
            let mut clicked = None;
            for (k, (title, blocks)) in sections.iter().enumerate() {
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(8, 5))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = t.space.card_gap;
                        if let Some(title) = title {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(title).font(t.font(t.text.code)).color(c.fg),
                                )
                                .wrap(),
                            );
                        }
                        let look = prose::Look {
                            size: t.text.small,
                            lead: false,
                            // The page's title line, before its first section, muted.
                            ink: (title.is_none() && k == 0).then_some(c.muted),
                            links,
                        };
                        clicked = prose::show(ui, t, blocks, look).or(clicked.take());
                    });
            }
            clicked
        })
        .inner
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn a_page_is_read_into_its_sections_its_links_kept() {
        let md = "X(2) - System Calls Manual\n\n# NAME\n\n**x** - do\n\n# SEE ALSO\n\n\
                  [chflags(2)](man:chflags.2),\n[close(2)](man:close.2)\n";
        let read = sections(md);
        let titles: Vec<Option<&str>> = read.iter().map(|(t, _)| t.as_deref()).collect();
        assert_eq!(titles, vec![None, Some("NAME"), Some("SEE ALSO")]);
        let Prose::Para(lines) = &read[2].1[0] else {
            panic!("SEE ALSO is a paragraph: {:?}", read[2].1);
        };
        assert_eq!(lines[0].text, "chflags(2), close(2)");
        let to: Vec<(&str, &str)> = lines[0]
            .links
            .iter()
            .map(|l| (&lines[0].text[l.at.clone()], l.to.as_str()))
            .collect();
        assert_eq!(
            to,
            vec![("chflags(2)", "man:chflags.2"), ("close(2)", "man:close.2")]
        );
        // Control: the same words with no link markup carry no link.
        let plain = sections("# SEE ALSO\n\nchflags(2), close(2)\n");
        let Prose::Para(lines) = &plain[0].1[0] else {
            panic!("a paragraph");
        };
        assert!(lines[0].links.is_empty());
    }
}
