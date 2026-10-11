//! Prose (ATL-55.8 follow-up): a manual page's text with the structure the pinned mandoc gives
//! it, drawn as mandoc's own rendering lays it out. mandoc's Markdown (`-T markdown`) is read back
//! into blocks: paragraphs (`.Pp`), the lines of one held apart by a hard break (`.In`, `.Ft` and
//! `.Fn` of SYNOPSIS), displays (`.Bd -literal`, `.Dl`, `.Bl -column`: lines set in by a tab),
//! list items (`.Bl -bullet`, `-dash`, `-enum`) and tagged entries (`.Bl -tag`: the tag's line,
//! then its text set in, as a blockquote). The tag is drawn bright, as the boards draw a name, its
//! text set in under it; nothing is joined into the paragraph before it. A whole page is read as
//! its blocks in order ([`page_blocks`]), which the result and the after-preview draw each with
//! its mark ([`marked`]). It takes plain data and returns nothing.

use egui::{RichText, Ui};

use crate::atoms::{DiffLine, Mark};
use crate::theme::Tokens;

/// One block of a page's text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Prose {
    /// A paragraph: its lines, each wrapped; more than one where a hard break holds them apart.
    Para(Vec<String>),
    /// A display, its lines as they are written (spaces kept, never joined).
    Pre(Vec<String>),
    /// A list item: its mark (`•`, `–`, `1.`) and what it holds.
    Item { mark: String, body: Vec<Prose> },
    /// A tagged entry: the tag's line, and its text set in under it.
    Tag { tag: String, body: Vec<Prose> },
    /// Text set in with no tag above it (`.Bd -offset indent`).
    Indent(Vec<Prose>),
    /// A section's title, where several sections are read as one text.
    Heading(String),
}

impl Prose {
    /// Its words, as one line of plain text: what a search or a proposal quotes of it.
    pub fn words(&self) -> String {
        match self {
            Prose::Para(l) | Prose::Pre(l) => l.join(" "),
            Prose::Item { mark, body } => format!("{mark} {}", words(body)),
            Prose::Tag { tag, body } => format!("{tag} {}", words(body)),
            Prose::Indent(body) => words(body),
            Prose::Heading(h) => h.clone(),
        }
    }
}

/// The words of `blocks`, one line.
pub fn words(blocks: &[Prose]) -> String {
    blocks
        .iter()
        .map(Prose::words)
        .collect::<Vec<_>>()
        .join(" ")
}

/// A line of mandoc's Markdown as the text it shows: no markup, links as their text, entities
/// decoded. The line's structure (a quote, a heading, a list's mark) is the caller's.
pub fn inline(line: &str) -> String {
    let mut s = String::new();
    let mut rest = line;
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
    s.replace("**", "")
        .replace('`', "")
        .replace("\\*", "\u{0}")
        .replace('*', "")
        .replace('\u{0}', "*")
        .replace("&#160;", " ")
        .replace("&#45;", "-")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
        .replace('\\', "")
}

/// A heading's words (`# NAME`, `## Subsection`).
fn heading(l: &str) -> Option<String> {
    let rest = l.trim_start_matches('#');
    (rest.len() < l.len() && rest.starts_with(' ')).then(|| inline(rest.trim()))
}

fn blank(l: &str) -> bool {
    l.trim().is_empty()
}

fn quoted(l: &str) -> bool {
    l.starts_with('>')
}

fn unquote(l: &str) -> &str {
    let rest = &l[1..];
    rest.strip_prefix(' ').unwrap_or(rest)
}

/// A list item's line: how deep it is (its leading tabs), its mark as mandoc's terminal output
/// draws it, and its text.
fn item(l: &str) -> Option<(usize, String, &str)> {
    let depth = l.len() - l.trim_start_matches('\t').len();
    let rest = &l[depth..];
    let (mark, text) = rest.split_once('\t')?;
    let mark = match mark {
        "*" => "•".to_string(),
        "-" => "–".to_string(),
        m if m.len() > 1
            && m.ends_with('.')
            && m[..m.len() - 1].bytes().all(|b| b.is_ascii_digit()) =>
        {
            m.to_string()
        }
        _ => return None,
    };
    Some((depth, mark, text))
}

/// A paragraph's lines, one per hard break (a line ending in two spaces), the rest joined.
fn para(lines: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    let mut now: Vec<String> = Vec::new();
    for l in lines {
        let text = inline(l.trim());
        if !text.is_empty() {
            now.push(text);
        }
        if l.ends_with("  ") && !now.is_empty() {
            out.push(now.join(" "));
            now.clear();
        }
    }
    if !now.is_empty() {
        out.push(now.join(" "));
    }
    out
}

/// The innermost item at `depth` of `out`'s last block, where a nested item goes.
fn last_item(out: &mut [Prose], depth: usize) -> Option<&mut Vec<Prose>> {
    let Some(Prose::Item { body, .. }) = out.last_mut() else {
        return None;
    };
    if depth <= 1 {
        return Some(body);
    }
    // Deeper: inside the last item's own last item, when there is one.
    if matches!(body.last(), Some(Prose::Item { .. })) {
        return last_item(body, depth - 1);
    }
    Some(body)
}

/// A run of lines with no blank line in it, not quoted: items, a display or a paragraph.
fn chunk(out: &mut Vec<Prose>, lines: &[&str]) -> bool {
    if item(lines[0]).is_some() {
        let mut k = 0;
        while k < lines.len() {
            let (depth, mark, first) = item(lines[k]).unwrap_or((0, String::new(), lines[k]));
            let mut text = vec![first];
            k += 1;
            while k < lines.len() && item(lines[k]).is_none() {
                text.push(lines[k].trim_start_matches('\t'));
                k += 1;
            }
            let new = Prose::Item {
                mark,
                body: vec![Prose::Para(para(&text))],
            };
            match last_item(out, depth).filter(|_| depth > 0) {
                Some(body) => body.push(new),
                None => out.push(new),
            }
        }
        return false;
    }
    if lines.iter().all(|l| l.starts_with('\t')) {
        let shown: Vec<String> = lines.iter().map(|l| inline(&l[1..])).collect();
        out.push(Prose::Pre(shown));
        return false;
    }
    out.push(Prose::Para(para(lines)));
    lines.len() == 1
}

/// mandoc's Markdown of one section (the lines under its `# ` heading) as its blocks.
pub fn of_markdown(lines: &[&str]) -> Vec<Prose> {
    let mut out: Vec<Prose> = Vec::new();
    // Whether the last block is a paragraph of one line: a tag, when a quote follows it.
    let mut single = false;
    let mut i = 0;
    while i < lines.len() {
        if blank(lines[i]) {
            i += 1;
            continue;
        }
        if let Some(h) = heading(lines[i]) {
            out.push(Prose::Heading(h));
            single = false;
            i += 1;
            continue;
        }
        if quoted(lines[i]) {
            let mut inner: Vec<&str> = Vec::new();
            while i < lines.len() {
                if quoted(lines[i]) {
                    inner.push(unquote(lines[i]));
                    i += 1;
                } else if blank(lines[i])
                    && lines[i..]
                        .iter()
                        .find(|l| !blank(l))
                        .is_some_and(|l| quoted(l))
                {
                    inner.push("");
                    i += 1;
                } else {
                    break;
                }
            }
            let body = of_markdown(&inner);
            match out.pop() {
                Some(Prose::Para(p)) if single && p.len() == 1 => out.push(Prose::Tag {
                    tag: p.into_iter().next().unwrap_or_default(),
                    body,
                }),
                Some(last) => {
                    out.push(last);
                    out.push(Prose::Indent(body));
                }
                None => out.push(Prose::Indent(body)),
            }
            single = false;
            continue;
        }
        let start = i;
        while i < lines.len()
            && !blank(lines[i])
            && !quoted(lines[i])
            && heading(lines[i]).is_none()
        {
            i += 1;
        }
        single = chunk(&mut out, &lines[start..i]);
    }
    out
}

/// mandoc's Markdown of a whole page, given whole or line by line (an empty line a line, so a
/// paragraph ends where mandoc ends it), cut at its `# ` headings: each section's title (`None`
/// for what comes before the first, the page's title line) and its lines.
pub fn cut(page: &[String]) -> Vec<(Option<String>, Vec<&str>)> {
    let mut out: Vec<(Option<String>, Vec<&str>)> = vec![(None, Vec::new())];
    for raw in page.iter().flat_map(|l| l.split('\n')) {
        match raw.strip_prefix("# ") {
            Some(h) => out.push((Some(h.trim().to_string()), Vec::new())),
            None => {
                if let Some((_, lines)) = out.last_mut() {
                    lines.push(raw);
                }
            }
        }
    }
    out
}

/// One block of a whole page: the section it is in (`None` before the first heading) and the
/// block, a section's title being a [`Prose::Heading`] of its own section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub section: Option<String>,
    pub prose: Prose,
}

/// A whole page as its blocks, in order, as mandoc lays it out: each section's title, then its
/// paragraphs, entries and items, a display line by line (each line a block: what a difference
/// marks of a display). What the result and the after-preview draw of a page.
pub fn page_blocks(page: &[String]) -> Vec<Block> {
    let mut out = Vec::new();
    for (section, lines) in cut(page) {
        if let Some(h) = &section {
            out.push(Block {
                section: section.clone(),
                prose: Prose::Heading(h.clone()),
            });
        }
        for b in of_markdown(&lines) {
            match b {
                Prose::Pre(lines) => out.extend(lines.into_iter().map(|l| Block {
                    section: section.clone(),
                    prose: Prose::Pre(vec![l]),
                })),
                b => out.push(Block {
                    section: section.clone(),
                    prose: b,
                }),
            }
        }
    }
    out
}

/// Draws a page's blocks each with its mark, as a result or a difference draws its lines: a
/// block filled as its mark is, its sign (`- `, `+ `) before it, a removed or an added one in its
/// ink; a fold's words (`Mark::Folded`) muted, in italics. The lines of a display follow one
/// another with no space between them.
pub fn marked(ui: &mut Ui, t: &Tokens, rows: &[(Mark, &Prose)], size: f32) {
    let pad = t.space.line;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (k, (mark, b)) in rows.iter().enumerate() {
            if *mark == Mark::Folded {
                ui.add(DiffLine::new(*mark, &b.words()));
                continue;
            }
            let display = matches!(b, Prose::Pre(_))
                && k > 0
                && matches!(rows[k - 1], (m, Prose::Pre(_)) if m != Mark::Folded);
            if k > 0 && !display {
                ui.add_space(t.space.small);
            }
            let (fill, ink) = mark.colours(t);
            let ink = matches!(mark, Mark::Removed | Mark::Added).then_some(ink);
            egui::Frame::new()
                .fill(fill.unwrap_or(egui::Color32::TRANSPARENT))
                .inner_margin(egui::Margin::symmetric(pad.x as i8, pad.y as i8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let sign = mark.sign();
                        if !sign.is_empty() {
                            line(ui, t, sign, size, ink.unwrap_or(t.colour.soft), false);
                        }
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width());
                            show(
                                ui,
                                t,
                                std::slice::from_ref(*b),
                                Look {
                                    size,
                                    lead: false,
                                    ink,
                                },
                            )
                        });
                    });
                });
        }
    });
}

/// How a text is drawn: the size of its letters, and whether its last line is the declaration
/// (bright, as board `Main` draws SYNOPSIS).
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub size: f32,
    pub lead: bool,
    /// One ink for every line, where a mark gives it (a block removed red, one added green).
    pub ink: Option<egui::Color32>,
}

/// Draws `blocks`: a paragraph's lines one under another, a space between blocks, a tag bright
/// with its text set in under it, an item's mark beside its text.
pub fn show(ui: &mut Ui, t: &Tokens, blocks: &[Prose], look: Look) {
    let gap = t.space.small;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = t.space.tight;
        for (k, b) in blocks.iter().enumerate() {
            if k > 0 {
                ui.add_space(gap);
            }
            let lead = look.lead && k + 1 == blocks.len();
            block(ui, t, b, Look { lead, ..look });
        }
    });
}

fn line(ui: &mut Ui, t: &Tokens, text: &str, size: f32, colour: egui::Color32, wrap: bool) {
    let label = egui::Label::new(RichText::new(text).font(t.font(size)).color(colour));
    ui.add(if wrap { label.wrap() } else { label.extend() });
}

/// `add` drawn set in by `by` points.
pub fn set_in(ui: &mut Ui, by: f32, add: impl FnOnce(&mut Ui)) -> egui::Rect {
    egui::Frame::new()
        .inner_margin(egui::Margin {
            left: by as i8,
            ..egui::Margin::ZERO
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .response
        .rect
}

fn block(ui: &mut Ui, t: &Tokens, b: &Prose, look: Look) {
    let c = &t.colour;
    // A tag's text, as mandoc sets it in (-width Er): three gaps.
    let tag_in = 3.0 * t.space.gap;
    match b {
        Prose::Para(lines) => {
            for (i, l) in lines.iter().enumerate() {
                let bright = look.lead && i + 1 == lines.len();
                line(
                    ui,
                    t,
                    l,
                    look.size,
                    look.ink.unwrap_or(if bright { c.bright } else { c.soft }),
                    true,
                );
            }
        }
        Prose::Pre(lines) => {
            for l in lines {
                line(ui, t, l, look.size, look.ink.unwrap_or(c.soft), false);
            }
        }
        Prose::Heading(h) => line(ui, t, h, look.size, look.ink.unwrap_or(c.bright), true),
        Prose::Tag { tag, body } => {
            line(ui, t, tag, look.size, look.ink.unwrap_or(c.bright), true);
            set_in(ui, tag_in, |ui| {
                show(
                    ui,
                    t,
                    body,
                    Look {
                        lead: false,
                        ..look
                    },
                )
            });
        }
        Prose::Indent(body) => {
            set_in(ui, tag_in, |ui| {
                show(
                    ui,
                    t,
                    body,
                    Look {
                        lead: false,
                        ..look
                    },
                )
            });
        }
        Prose::Item { mark, body } => {
            let width = 2.0 * t.space.gap + 8.0 * (mark.chars().count() as f32 - 1.0).max(0.0);
            let rect = set_in(ui, width, |ui| {
                show(
                    ui,
                    t,
                    body,
                    Look {
                        lead: false,
                        ..look
                    },
                )
            });
            ui.painter().text(
                rect.left_top(),
                egui::Align2::LEFT_TOP,
                mark,
                t.font(look.size),
                look.ink.unwrap_or(c.soft),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn para(l: &[&str]) -> Prose {
        Prose::Para(l.iter().map(|s| s.to_string()).collect())
    }

    /// mandoc 1.14.6's Markdown of `.Bl -tag`, two `.Pp` paragraphs, a display, SYNOPSIS and the
    /// lists, as `-T markdown` writes them.
    #[test]
    fn mandoc_s_structure_is_read_back() {
        let md = "`EINVAL` (0x80020016)\n\n> The x argument is negative.\n\n\
                  `EAGAIN` (0x80020023)\n\n> The module is busy.\n\n\
                  The 2 entries above are FreeBSD's.\n";
        let lines: Vec<&str> = md.lines().collect();
        assert_eq!(
            of_markdown(&lines),
            vec![
                Prose::Tag {
                    tag: "EINVAL (0x80020016)".into(),
                    body: vec![para(&["The x argument is negative."])],
                },
                Prose::Tag {
                    tag: "EAGAIN (0x80020023)".into(),
                    body: vec![para(&["The module is busy."])],
                },
                para(&["The 2 entries above are FreeBSD's."]),
            ]
        );
        let two = ["The", "**f**()", "call.", "", "The paragraph above."];
        assert_eq!(
            of_markdown(&two),
            vec![para(&["The f() call."]), para(&["The paragraph above."])]
        );
        let synopsis = [
            "**#include &lt;a.h>**  ",
            "**#include &lt;b.h>**",
            "",
            "*int*  ",
            "**f**(*char \\*path*);",
        ];
        assert_eq!(
            of_markdown(&synopsis),
            vec![
                para(&["#include <a.h>", "#include <b.h>"]),
                para(&["int", "f(char *path);"]),
            ]
        );
        let display = ["Say:", "", "\tint x = 1;", "\t  foo();"];
        assert_eq!(
            of_markdown(&display),
            vec![
                para(&["Say:"]),
                Prose::Pre(vec!["int x = 1;".into(), "  foo();".into()])
            ]
        );
        let lists = ["*\tone", "\tmore", "", "\t1.\tinner", "", "-\tdash"];
        assert_eq!(
            of_markdown(&lists),
            vec![
                Prose::Item {
                    mark: "•".into(),
                    body: vec![
                        para(&["one more"]),
                        Prose::Item {
                            mark: "1.".into(),
                            body: vec![para(&["inner"])]
                        }
                    ],
                },
                Prose::Item {
                    mark: "–".into(),
                    body: vec![para(&["dash"])]
                },
            ]
        );
        // A paragraph of several lines before a quote is no tag: the quote is set in alone.
        let offset = ["Long", "text.", "", "> set in"];
        assert_eq!(
            of_markdown(&offset),
            vec![
                para(&["Long text."]),
                Prose::Indent(vec![para(&["set in"])])
            ]
        );
    }

    /// The control: the same Markdown read as lines with the quotes and blank lines dropped (as
    /// the page was read before) is one paragraph, and the reading above tells it apart.
    #[test]
    fn a_flattened_list_is_not_the_list() {
        let md = ["`EINVAL`", "", "> bad.", "", "`EAGAIN`", "", "> busy."];
        let flat: Vec<&str> = md
            .iter()
            .filter(|l| !blank(l))
            .map(|l| l.trim_start_matches("> "))
            .collect();
        assert_eq!(
            of_markdown(&flat),
            vec![para(&["EINVAL bad. EAGAIN busy."])]
        );
        assert_ne!(of_markdown(&md), of_markdown(&flat));
    }
}
