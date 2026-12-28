// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The public site (ps4-abi decision-34, ABI-135): [`crate::reader`]'s data rendered into static pages by
//! the templates in `site/`, and every file held to what may be published before it is given out.
//! docs/site.md, docs/guide/publishing-the-site.md.
//!
//! ⚠ Rendering computes no fact: every number, word and link target is a field of the reader's
//! structs, which the local workbench serves too (ps4-abi ABI-136), so its reader draws the same pages. And
//! nothing leaves [`build`] that [`leaks`] finds Sony's code, a host's path, a raw capture or
//! FreeBSD's prose in.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use crate::reader::{self, FunctionPage, LibraryPage, Site};
use crate::type_pages::{self, TypePage};

pub mod kernel_page;

const FRAME: &str = include_str!("site/frame.html");
const INDEX_HEAD: &str = include_str!("site/index_head.html");
const INDEX_LIBRARIES: &str = include_str!("site/index_libraries.html");
const INDEX_DOWNLOADS: &str = include_str!("site/index_downloads.html");
const LIBRARY: &str = include_str!("site/library.html");
const FUNCTION: &str = include_str!("site/function.html");
const CHANGELOG: &str = include_str!("site/changelog.html");
const LIBC: &str = include_str!("site/libc.html");
const TYPE: &str = include_str!("site/type.html");
const TYPES: &str = include_str!("site/types.html");
/// The stylesheet, served at [`STYLE`].
pub const STYLE_CSS: &str = include_str!("site/style.css");
/// The search box's script, served at [`SCRIPT`].
pub const SEARCH_JS: &str = include_str!("site/search.js");
pub const STYLE: &str = "assets/style.css";
pub const SCRIPT: &str = "assets/search.js";
/// OrbKit's logo (the repository's assets/README.md, ATL-50): the header's mark and the favicon,
/// served at [`LOGO`].
pub const LOGO_SVG: &[u8] = include_bytes!("../../../assets/orbkit-logo.svg");
/// The favicon for a browser that takes no SVG, 32 pixels square, served at [`FAVICON`].
pub const FAVICON_PNG: &[u8] = include_bytes!("../../../assets/orbkit-32.png");
pub const LOGO: &str = "assets/orbkit-logo.svg";
pub const FAVICON: &str = "assets/orbkit-32.png";

// --- templates ------------------------------------------------------------------------------------

/// `s` safe as HTML text or as an attribute's value.
pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// `template` with each `{{key}}` replaced by its value in `values`, in one pass, so a value is
/// never read as a template. A key `values` lacks is an error: a page with a hole in it.
pub fn fill(template: &str, values: &[(&str, &str)]) -> Result<String, String> {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(at) = rest.find("{{") {
        out.push_str(&rest[..at]);
        let after = &rest[at + 2..];
        let end = after
            .find("}}")
            .ok_or_else(|| format!("an unclosed {{{{ in a template: {}", &rest[at..]))?;
        let key = &after[..end];
        let value = values
            .iter()
            .find(|(k, _)| *k == key)
            .ok_or_else(|| format!("a template asks for {key}, which nothing gives"))?;
        out.push_str(value.1);
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    Ok(out)
}

/// The way from a page at `path` back to the site's root: `../` per directory.
pub fn root_of(path: &str) -> String {
    "../".repeat(path.matches('/').count())
}

/// The class that colours a group: `g-in-progress`.
fn group_class(group: &str) -> String {
    format!("g-{}", group.replace(' ', "-"))
}

fn percent(p: f64) -> String {
    format!("{p:.0}")
}

fn link(root: &str, url: &str, text: &str) -> String {
    format!("<a href=\"{}{}\">{}</a>", esc(root), esc(url), esc(text))
}

fn dot(group: Option<&str>) -> String {
    match group {
        Some(g) => format!("<i class=\"dot {}\"></i>", group_class(g)),
        None => "<i class=\"dot\"></i>".into(),
    }
}

fn button(root: &str, url: &str, text: &str) -> String {
    format!(
        "<a class=\"button\" href=\"{}{}\" download>↓ {}</a>",
        esc(root),
        esc(url),
        esc(text)
    )
}

/// A page in the frame.
struct Page {
    path: String,
    title: String,
    library: Option<String>,
    current: Option<String>,
    main: String,
    aside: String,
    downloads: String,
}

fn kilobytes(bytes: usize) -> String {
    format!("{:.1} KB", bytes as f64 / 1000.0)
}

/// The one archive button in the top bar.
fn archive_link(root: &str, a: &reader::Archive) -> String {
    button(root, &a.url, "Download headers")
}

/// Single files, with each library's headers together and the shared files in their own groups.
fn download_groups(site: &Site, root: &str) -> String {
    let mut groups: [BTreeMap<String, Vec<&reader::Download>>; 3] = Default::default();
    for d in &site.index.downloads {
        let name = d.url.rsplit('/').next().unwrap_or(&d.name);
        let (group, row) = if name.starts_with("kernel-") {
            (1, name)
        } else if name == "types.h"
            || name == "kernel_error.h"
            || name.ends_with(".unprefixed.h")
            || !name.ends_with(".h")
        {
            (2, name)
        } else {
            (
                0,
                name.strip_suffix(".names.h")
                    .or_else(|| name.strip_suffix(".h"))
                    .unwrap_or(name),
            )
        };
        groups[group].entry(row.to_string()).or_default().push(d);
    }
    let mut out = String::new();
    for (title, rows) in ["Headers", "Kernel", "Other"].into_iter().zip(groups) {
        out.push_str(&format!("<h3>{title}</h3><ul class=\"plain\">\n"));
        for files in rows.values() {
            out.push_str("<li>");
            for (i, d) in files.iter().enumerate() {
                if i != 0 {
                    out.push_str(" · ");
                }
                let name = d.url.rsplit('/').next().unwrap_or(&d.name);
                out.push_str(&format!(
                    "{} <span class=\"faint\">{}</span>",
                    link(root, &d.url, name),
                    kilobytes(d.bytes)
                ));
            }
            out.push_str("</li>\n");
        }
        out.push_str("</ul>\n");
    }
    out
}

fn single_downloads(sites: &[Site], root: &str) -> String {
    let mut out = String::from("<details class=\"single-files\"><summary>Single files</summary>\n<div class=\"download-tabs\">\n");
    for (i, site) in sites.iter().enumerate() {
        if sites.len() > 1 {
            out.push_str(&format!("<input type=\"radio\" name=\"download-platform\" id=\"download-{}\"{}><label for=\"download-{}\">{}</label>\n", site.target().platform, if i == 0 { " checked" } else { "" }, site.target().platform, site.target().os));
        }
        out.push_str(&format!(
            "<section class=\"download-panel\">{}</section>\n",
            download_groups(site, root)
        ));
    }
    out.push_str("</div></details>\n");
    out
}

/// `p` in the frame of a site of `sites`, PS4's first: each platform's side bar, its libraries and
/// the pages of the one shown, under its platform's name where there are two (decision-20).
fn framed(sites: &[Site], p: Page) -> Result<String, String> {
    let site = sites
        .first()
        .ok_or("no platform's site to frame a page in")?;
    let root = root_of(&p.path);
    let nav = match sites {
        [one] => nav(one, &root, p.library.as_deref(), p.current.as_deref(), None),
        _ => sites
            .iter()
            .map(|s| {
                nav(
                    s,
                    &root,
                    p.library.as_deref(),
                    p.current.as_deref(),
                    Some(s.target().os),
                )
            })
            .collect(),
    };
    let archive = site
        .index
        .archive
        .as_ref()
        .map(|a| archive_link(&root, a))
        .unwrap_or_default();
    let ps5rs = match sites.iter().any(|s| s.ps5rs) {
        true => " and <a href=\"https://github.com/claimore22/ps5rs\">ps5rs</a>",
        false => "",
    };
    fill(
        FRAME,
        &[
            ("root", &root),
            ("title", &esc(&p.title)),
            ("nav", &nav),
            (
                "main",
                &format!(
                    "{}<div class=\"page-downloads\">{}</div>",
                    p.main, p.downloads
                ),
            ),
            ("aside", &p.aside),
            ("archive", &archive),
            ("ps5rs", ps5rs),
        ],
    )
}

/// The side bar: every library, and the pages of the one shown; each head after `platform`, where
/// the site is of two (decision-20).
fn nav(
    site: &Site,
    root: &str,
    library: Option<&str>,
    current: Option<&str>,
    platform: Option<&str>,
) -> String {
    let of = |head: &str| match platform {
        Some(p) => format!("{} · {head}", esc(p)),
        None => head.to_string(),
    };
    let mut out = format!("<div class=\"head\">{}</div>\n<ul>\n", of("Libraries"));
    for l in &site.index.libraries {
        let here = if library == Some(l.library.as_str()) && current.is_none() {
            " class=\"here\""
        } else {
            ""
        };
        out.push_str(&format!(
            "<li><a{here} href=\"{}{}\">{}<span class=\"n\">{}</span><span class=\"faint\">{}%</span></a></li>\n",
            esc(root),
            esc(&l.url),
            dot(None),
            esc(&l.library),
            percent(l.mean_percent)
        ));
    }
    out.push_str("</ul>\n");
    if !site.types.is_empty() {
        out.push_str(&format!(
            "<div class=\"head\">{}</div>\n<ul>\n<li><a{} href=\"{}{}\">every type<span class=\"n\"></span><span class=\"faint\">{}</span></a></li>\n</ul>\n",
            of("Types"),
            if current == Some(type_pages::INDEX) { " class=\"here\"" } else { "" },
            esc(root),
            esc(type_pages::INDEX),
            site.types.len()
        ));
    }
    if let Some(page) = library.and_then(|l| site.libraries.iter().find(|p| p.summary.library == l))
    {
        out.push_str(&format!(
            "<div class=\"head\">{}</div>\n<ul class=\"functions\">\n",
            of(&format!("{} · manual pages", esc(&page.summary.library)))
        ));
        for f in &page.pages {
            let here = if current == Some(f.name.as_str()) {
                " class=\"here\""
            } else {
                ""
            };
            out.push_str(&format!(
                "<li><a{here} href=\"{}{}\">{}<span class=\"n\">{}</span></a></li>\n",
                esc(root),
                esc(&f.url),
                dot(f.group.as_deref()),
                esc(&f.name)
            ));
        }
        if page.pages.is_empty() {
            out.push_str("<li><span class=\"faint\" style=\"padding: 0 20px\">none declared yet</span></li>\n");
        }
        out.push_str("</ul>\n");
    }
    out
}

fn counts(groups: &[reader::GroupCount]) -> String {
    groups
        .iter()
        .map(|g| {
            format!(
                "<span>{}{} {}</span>",
                dot(Some(&g.group)),
                esc(&g.group),
                g.count
            )
        })
        .collect::<Vec<_>>()
        .join("")
}

fn bar(p: f64) -> String {
    format!(
        "<div class=\"bar\"><i style=\"width: {}%\"></i></div>",
        percent(p)
    )
}

/// The state of a row: how much is known of it, as a badge (ATL-34).
fn known_state(known: crate::progress::Known) -> String {
    format!(
        "<span class=\"known {}\">{}</span>",
        known.class(),
        esc(known.word())
    )
}

/// A library's rows as a table: each its state's badge (`known`, the functions'), its progress
/// group's dot, and its progress.
fn rows_table(root: &str, rows: &[reader::RowView], known: bool) -> String {
    if rows.is_empty() {
        return "<p class=\"faint\">none</p>\n".into();
    }
    let mut out = String::from("<div class=\"table-wrap\"><table class=\"rows\">\n<thead><tr><th>entry</th><th>state</th><th>group</th><th>established</th><th></th><th>next</th></tr></thead>\n<tbody>\n");
    for r in rows {
        let name = match &r.url {
            Some(url) => link(root, url, &r.name),
            None => esc(&r.name),
        };
        let state = if known {
            known_state(r.known)
        } else {
            esc(&r.kind)
        };
        out.push_str(&format!(
            "<tr id=\"{}\"><td class=\"name\">{}</td><td>{}</td><td><span class=\"counts\"><span>{}{}</span></span></td><td class=\"num\">{}%</td><td class=\"num\">{}/{}</td><td class=\"next\">{}</td></tr>\n",
            esc(&r.key),
            name,
            state,
            dot(Some(&r.group)),
            esc(&r.group),
            percent(r.percent),
            r.established,
            r.applicable,
            esc(&r.next)
        ));
    }
    out.push_str("</tbody>\n</table></div>\n");
    out
}

// --- the pages ------------------------------------------------------------------------------------

/// The front page of `sites`, PS4's first (decision-20): what the site is, each platform's libraries
/// (under its name where there are two), and the downloads of every tree with the one archive.
fn index(sites: &[Site]) -> Result<Page, String> {
    let root = root_of(reader::INDEX);
    let first = sites.first().ok_or("no platform's site")?;
    let targets: Vec<crate::platform::Target> = sites.iter().map(Site::target).collect();
    let consoles = targets
        .iter()
        .map(|t| format!("{}'s", t.os))
        .collect::<Vec<_>>()
        .join(" and ");
    let mut main = fill(INDEX_HEAD, &[("consoles", &consoles)])?;
    for site in sites {
        let libraries = index_libraries(site, &root)?;
        main.push_str(&match sites {
            [_] => libraries,
            _ => section(site, &libraries),
        });
    }
    let archive = first
        .index
        .archive
        .as_ref()
        .ok_or("no archive of the headers")?;
    let downloads = single_downloads(sites, &root);
    main.push_str(&fill(
        INDEX_DOWNLOADS,
        &[
            ("root", &root),
            ("downloads", &downloads),
            ("archive_url", &esc(&archive.url)),
            ("archive_size", &kilobytes(archive.bytes)),
            ("archive_sha256", &esc(&archive.sha256)),
            (
                "archive_short_sha256",
                &esc(archive.sha256.get(..12).unwrap_or(&archive.sha256)),
            ),
            (
                "platforms",
                &targets
                    .iter()
                    .map(|t| t.os)
                    .collect::<Vec<_>>()
                    .join(" and "),
            ),
            ("tree", targets[0].tree),
        ],
    )?);
    Ok(Page {
        path: reader::INDEX.to_string(),
        title: "libraries".to_string(),
        library: None,
        current: None,
        main,
        aside: String::new(),
        downloads: String::new(),
    })
}

/// One platform's part of the front page: what it declares and its libraries' table.
fn index_libraries(site: &Site, root: &str) -> Result<String, String> {
    let i = &site.index;
    let mut rows = String::new();
    for l in &i.libraries {
        let headers: Vec<String> = l
            .headers
            .iter()
            .map(|h| link(root, &h.url, &h.name))
            .collect();
        rows.push_str(&format!(
            "<tr id=\"{}\"><td class=\"name library\">{}<div class=\"faint\">{}</div></td><td>{}<div class=\"faint\">firmware {}</div></td><td class=\"num\">{}%{}</td><td><div class=\"counts\">{}</div></td><td class=\"num\">{}</td><td>{}</td></tr>\n",
            esc(&l.library),
            link(root, &l.url, &l.library),
            if l.named { "names file" } else { "measured only" },
            esc(&l.module),
            esc(&l.firmware),
            percent(l.mean_percent),
            bar(l.mean_percent),
            counts(&l.groups),
            l.pages,
            headers.join("<br>")
        ));
    }
    fill(
        INDEX_LIBRARIES,
        &[
            ("root", root),
            ("platform", &esc(&i.platform)),
            ("declared", &esc(&i.declared)),
            ("firmwares", &esc(&i.firmwares.join(", "))),
            ("kernel", &kernel_chip(site, root)),
            ("rows", &rows),
        ],
    )
}

/// The chip linking `site`'s platform's section of [`reader::KERNEL_INTERFACES`], none where the
/// site has no kernel summary.
fn kernel_chip(site: &Site, root: &str) -> String {
    match &site.kernel {
        Some(k) => format!(
            "<a class=\"chip\" href=\"{}{}#{}\">kernel interfaces</a>",
            esc(root),
            esc(reader::KERNEL_INTERFACES),
            esc(&k.platform)
        ),
        None => String::new(),
    }
}

/// `body` as `site`'s platform's section of a page of both (decision-20): under its name and the
/// firmware its headers declare.
fn section(site: &Site, body: &str) -> String {
    let t = site.target();
    format!(
        "<section class=\"platform\" id=\"{}\">\n<h2 class=\"platform\">{} · firmware {}</h2>\n{body}</section>\n",
        t.platform,
        t.os,
        esc(&site.index.declared)
    )
}

fn library(l: &LibraryPage) -> Result<Page, String> {
    let s = &l.summary;
    let path = reader::library_url(&s.library);
    let root = root_of(&path);
    let mut groups = String::new();
    groups.push_str(&format!(
        "<h2 id=\"functions\">Functions ({})</h2>\n",
        l.functions.len()
    ));
    groups.push_str(&rows_table(&root, &l.functions, true));
    if !l.structures.is_empty() {
        groups.push_str(&format!(
            "<h2 id=\"structures\">Structures ({})</h2>\n",
            l.structures.len()
        ));
        groups.push_str(&rows_table(&root, &l.structures, false));
    }
    let roots = if l.roots.is_empty() {
        String::new()
    } else {
        format!("<p class=\"lede\">roots: {}</p>", esc(&l.roots.join("; ")))
    };
    let main = fill(
        LIBRARY,
        &[
            ("root", &root),
            ("library", &esc(&s.library)),
            ("module", &esc(&s.module)),
            ("firmware", &esc(&s.firmware)),
            ("sha256", &esc(&s.sha256)),
            (
                "sha256_short",
                &esc(s.sha256.get(..12).unwrap_or(&s.sha256)),
            ),
            (
                "names",
                if s.named {
                    "names file"
                } else {
                    "no names file: measured only"
                },
            ),
            ("entries", &s.entries.to_string()),
            ("mean", &percent(s.mean_percent)),
            ("counts", &counts(&s.groups)),
            ("roots", &roots),
            ("groups", &groups),
        ],
    )?;
    let downloads: String = s
        .headers
        .iter()
        .map(|h| button(&root, &h.url, &h.name))
        .collect();
    Ok(Page {
        path: path.to_string(),
        title: s.library.to_string(),
        library: Some(s.library.to_string()),
        current: None,
        main,
        aside: String::new(),
        downloads,
    })
}

/// Where [`manual_html`] has mandoc point an `.In`, `%I` the header, for it to resolve.
const IN_HREF: &str = "in:%I";

/// The manual page as mandoc renders it, each cross reference pointed where `f.xrefs` says. A
/// reference nothing resolves is an error rather than a dead link. The function's own header
/// (`.In`) links to the header the site offers; any other, such as one a carried FreeBSD section
/// includes (`sys/stat.h`), is a header the site does not offer and is shown unlinked.
fn manual_html(f: &FunctionPage, mandoc: &Path, root: &str) -> Result<String, String> {
    let mut html =
        crate::manuals::html(mandoc, crate::manuals::without_evidence(&f.manual), IN_HREF)?;
    html = resolve_includes(&html, &f.header, &format!("{root}{}", f.header_url));
    for x in &f.xrefs {
        let from = format!(
            "href=\"{}\"",
            crate::manuals::XR_HREF
                .replace("%N", &x.name)
                .replace("%S", &x.section)
        );
        let to = if x.ours {
            format!("{root}{}", x.url)
        } else {
            x.url.clone()
        };
        html = html.replace(&from, &format!("href=\"{}\"", esc(&to)));
    }
    if let Some(at) = html.find("href=\"xr:") {
        let rest = &html[at..];
        return Err(format!(
            "{}: a cross reference nothing resolves: {}",
            f.url,
            &rest[..rest.find('>').unwrap_or(rest.len())]
        ));
    }
    Ok(html)
}

/// `html` with each `.In` mandoc pointed at [`IN_HREF`] resolved: `header` linked to `url`, any
/// other header's link taken away, its name kept.
fn resolve_includes(html: &str, header: &str, url: &str) -> String {
    let prefix = format!("href=\"{}", IN_HREF.replace("%I", ""));
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find(&prefix) {
        let Some(open) = rest[..at].rfind("<a ") else {
            break;
        };
        let after = &rest[at + prefix.len()..];
        let (Some(quote), Some(close)) = (after.find('"'), after.find("</a>")) else {
            break;
        };
        let target = &after[..quote];
        let Some(gt) = after[quote..].find('>') else {
            break;
        };
        let text = &after[quote + gt + 1..close];
        out.push_str(&rest[..open]);
        if target == esc(header) {
            out.push_str(&rest[open..at]);
            out.push_str(&format!("href=\"{}\"", esc(url)));
            out.push_str(&after[quote + 1..close + 4]);
        } else {
            out.push_str(text);
        }
        rest = &after[close + 4..];
    }
    out.push_str(rest);
    out
}

/// `html`, a manual page as mandoc renders it, with each of `types` linked to its page where its
/// SYNOPSIS or text spells it as a type: inside a return type (`Ft`), a parameter (`Fa`, its name
/// left as it is) or a variable type (`Vt`).
fn linked_types(html: &str, types: &[type_pages::TypeLink], root: &str) -> String {
    if types.is_empty() {
        return html.to_string();
    }
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find("<var class=\"") {
        let class = &rest[at + 12..];
        let is_type = ["Ft\"", "Fa\"", "Vt\""]
            .iter()
            .any(|c| class.starts_with(c));
        let (Some(open), Some(close)) = (rest[at..].find('>'), rest[at..].find("</var>")) else {
            break;
        };
        let (open, close) = (at + open + 1, at + close);
        out.push_str(&rest[..open]);
        let inner = &rest[open..close];
        if is_type && close > open {
            out.push_str(&link_words(inner, types, root, class.starts_with("Fa\"")));
        } else {
            out.push_str(inner);
        }
        rest = &rest[close..];
    }
    out.push_str(rest);
    out
}

/// `text` with each word that names one of `types` a link to its page; a parameter's last word,
/// its name, is never one.
fn link_words(text: &str, types: &[type_pages::TypeLink], root: &str, parameter: bool) -> String {
    let ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut words: Vec<(usize, usize)> = Vec::new();
    let mut start = None;
    for (i, c) in text
        .char_indices()
        .chain(std::iter::once((text.len(), ' ')))
    {
        match (start, ident(c)) {
            (None, true) => start = Some(i),
            (Some(s), false) => {
                words.push((s, i));
                start = None;
            }
            _ => {}
        }
    }
    if parameter && words.len() > 1 {
        words.pop();
    }
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (s, e) in words {
        if let Some(ty) = types.iter().find(|t| t.name == text[s..e]) {
            out.push_str(&text[at..s]);
            out.push_str(&format!(
                "<a class=\"type\" href=\"{}{}\">{}</a>",
                esc(root),
                esc(&ty.url),
                &text[s..e]
            ));
            at = e;
        }
    }
    out.push_str(&text[at..]);
    out
}

/// A type's page (ATL-35): what describes it and where that comes from, its layout, a typedef's
/// chain or an enum's values, a names/ structure's asserts and evidence, and what uses it.
fn type_page(site: &Site, ty: &TypePage) -> Result<Page, String> {
    let root = root_of(&ty.url);
    let type_link = |l: &Option<type_pages::TypeLink>, text: &str| match l {
        Some(l) => link(&root, &l.url, text),
        None => esc(text),
    };
    let mut chips = vec![format!("<span class=\"chip\">{}</span>", esc(&ty.kind))];
    if let Some(size) = ty.size {
        chips.push(format!("<span class=\"chip\">{size} bytes</span>"));
    }
    chips.push(format!(
        "<span class=\"chip{}\">{}</span>",
        if ty.measured { " measured" } else { "" },
        esc(&ty.source_word)
    ));
    let mut body = String::new();
    if !ty.fields.is_empty() {
        body.push_str("<h2 id=\"fields\">Fields</h2>\n<div class=\"table-wrap\"><table class=\"rows\">\n<thead><tr><th>offset</th><th>size</th><th>type</th><th>field</th></tr></thead>\n<tbody>\n");
        for f in &ty.fields {
            body.push_str(&format!(
                "<tr id=\"{}\"><td class=\"num\">{}</td><td class=\"num\">{}</td><td><code>{}</code></td><td class=\"name\"><code>{}</code></td></tr>\n",
                esc(&f.name),
                f.offset,
                f.size,
                type_link(&f.link, &f.ty),
                esc(&f.name)
            ));
        }
        body.push_str("</tbody>\n</table></div>\n");
    }
    if !ty.chain.is_empty() {
        body.push_str("<h2 id=\"chain\">Typedef</h2>\n<ul class=\"plain\">\n");
        for s in &ty.chain {
            body.push_str(&format!(
                "<li><code>{}</code> is <code>{}</code></li>\n",
                esc(&s.name),
                type_link(&s.link, &s.to)
            ));
        }
        body.push_str("</ul>\n");
    }
    if !ty.values.is_empty() {
        body.push_str("<h2 id=\"values\">Values</h2>\n<div class=\"table-wrap\"><table class=\"rows\">\n<thead><tr><th>name</th><th>value</th></tr></thead>\n<tbody>\n");
        for (name, value) in &ty.values {
            body.push_str(&format!(
                "<tr><td class=\"name\"><code>{}</code></td><td class=\"num\">{value}</td></tr>\n",
                esc(name)
            ));
        }
        body.push_str("</tbody>\n</table></div>\n");
    }
    if let Some(why) = &ty.why {
        body.push_str(&format!("<p class=\"note\">No layout: {}</p>\n", esc(why)));
    }
    if !ty.asserts.is_empty() {
        body.push_str("<h2 id=\"asserts\">Asserts</h2>\n<p class=\"dim\">What the header asserts of it, each a measurement the compiler holds the declaration to.</p>\n<pre class=\"asserts\">");
        body.push_str(&esc(&ty.asserts.join("\n")));
        body.push_str("</pre>\n");
    }
    if !ty.evidence.is_empty() {
        body.push_str(&format!(
            "<details class=\"evidence\" id=\"{}\" open>\n<summary>Evidence</summary>\n<p class=\"dim\">Where each fact of it came from: the image, the firmware, the method and the task. Its definition in the header links here.</p>\n<ul>\n{}\n</ul>\n</details>\n",
            site.target().evidence_id(),
            ty.evidence
                .iter()
                .map(|s| format!("<li>{}</li>", esc(s)))
                .collect::<Vec<_>>()
                .join("\n")
        ));
    }
    let used: Vec<String> = ty
        .used_by
        .iter()
        .map(|u| format!("<li>{}</li>", link(&root, &u.url, &u.what)))
        .collect();
    let aside = format!(
        "<aside class=\"aside\">\n<div class=\"card\"><div class=\"head\">Used by</div>{}</div>\n</aside>",
        if used.is_empty() {
            "<div class=\"dim\">nothing declared</div>".to_string()
        } else {
            format!("<ul class=\"plain\">{}</ul>", used.join(""))
        }
    );
    let main = fill(
        TYPE,
        &[
            ("root", &root),
            ("title", &esc(&ty.title)),
            ("chips", &chips.join("")),
            ("source", &esc(&ty.source)),
            ("body", &body),
        ],
    )?;
    Ok(Page {
        path: ty.url.to_string(),
        title: ty.title.to_string(),
        library: None,
        current: None,
        main,
        aside,
        downloads: String::new(),
    })
}

/// The index of every type's page (ATL-35).
fn types_index(site: &Site) -> Result<Page, String> {
    let root = root_of(type_pages::INDEX);
    let mut rows = String::new();
    for ty in &site.types {
        rows.push_str(&format!(
            "<tr id=\"{}\"><td class=\"name\">{}</td><td>{}</td><td class=\"num\">{}</td><td>{}</td><td class=\"num\">{}</td></tr>\n",
            esc(&ty.name),
            link(&root, &ty.url, &ty.title),
            esc(&ty.kind),
            ty.size.map_or_else(String::new, |s| s.to_string()),
            esc(&ty.source_word),
            ty.used_by.len()
        ));
    }
    let main = fill(
        TYPES,
        &[
            ("root", &root),
            ("count", &site.types.len().to_string()),
            ("rows", &rows),
        ],
    )?;
    Ok(Page {
        path: type_pages::INDEX.to_string(),
        title: "types".to_string(),
        library: None,
        current: Some(type_pages::INDEX.to_string()),
        main,
        aside: String::new(),
        downloads: String::new(),
    })
}

/// The evidence behind a function's facts, a list item each, from the reader's data rather than the
/// manual page, which states only the facts (ps4-abi ABI-141).
fn evidence(f: &FunctionPage) -> String {
    f.evidence
        .iter()
        .map(|s| format!("<li>{}</li>", esc(s)))
        .collect::<Vec<_>>()
        .join("\n")
}

fn function(site: &Site, f: &FunctionPage, mandoc: &Path) -> Result<Page, String> {
    let root = root_of(&f.url);
    let mut chips = Vec::new();
    if let Some(p) = &f.progress {
        chips.push(format!(
            "<span class=\"chip {}\">{}% established · {}</span>",
            group_class(&p.group),
            percent(p.percent),
            esc(&p.group)
        ));
    }
    chips.push(format!("<span class=\"chip\">NID {}</span>", esc(&f.nid)));
    chips.push(format!(
        "<a class=\"chip\" href=\"{}{}\">#include &lt;{}&gt;</a>",
        esc(&root),
        esc(&f.header_url),
        esc(&f.header)
    ));
    if let Some(a) = &f.availability {
        if let Some(since) = &a.exists_since {
            chips.push(format!(
                "<span class=\"chip\">measured since firmware {}</span>",
                esc(since)
            ));
        }
    }
    let main = fill(
        FUNCTION,
        &[
            ("root", &root),
            ("library", &esc(&f.library)),
            ("name", &esc(&f.name)),
            ("chips", &chips.join("")),
            (
                "manual",
                &linked_types(&manual_html(f, mandoc, &root)?, &f.types, &root),
            ),
            ("header", &esc(&f.header)),
            ("evidence", &evidence(f)),
            ("manual_path", &esc(&f.manual_url)),
            ("evidence_id", &site.target().evidence_id()),
        ],
    )?;

    let mut aside = String::from("<aside class=\"aside\">\n");
    match &f.progress {
        Some(p) => {
            aside.push_str(&format!(
                "<div class=\"card\"><div class=\"head\">Established</div><div><span class=\"big\">{}%</span> <span class=\"dim\">{} of {}</span></div>{}<div>{}{}</div><div class=\"dim\">written by a person: {} of {}</div>",
                percent(p.percent),
                p.established,
                p.applicable,
                bar(p.percent),
                dot(Some(&p.group)),
                esc(&p.group),
                p.person_established,
                p.person_applicable
            ));
            if p.faults.is_empty() {
                aside.push_str("<div class=\"dim\">✓ no contradiction</div>");
            } else {
                aside.push_str("<ul>");
                for fault in &p.faults {
                    aside.push_str(&format!("<li>{}</li>", esc(fault)));
                }
                aside.push_str("</ul>");
            }
            aside.push_str("</div>\n");
            if !p.open.is_empty() {
                aside.push_str("<div class=\"card\"><div class=\"head\">Still open</div><ul>");
                for o in &p.open {
                    aside.push_str(&format!(
                        "<li><span{}>{}</span> <span class=\"dim\">— {}</span></li>",
                        if o.person { " class=\"faint\"" } else { "" },
                        esc(&o.what),
                        esc(&o.methods)
                    ));
                }
                aside.push_str("</ul></div>\n");
            }
            if !p.not_applicable.is_empty() {
                aside.push_str("<div class=\"card\"><div class=\"head\">Not applicable</div><ul>");
                for n in &p.not_applicable {
                    aside.push_str(&format!("<li>{}</li>", esc(n)));
                }
                aside.push_str("</ul></div>\n");
            }
        }
        None => aside.push_str(
            "<div class=\"card\"><div class=\"head\">Established</div><div class=\"dim\">not measured</div></div>\n",
        ),
    }
    if let Some(a) = &f.availability {
        let row = |k: &str, v: &Option<String>| {
            format!(
                "<dt>{}</dt><dd>{}</dd>",
                esc(k),
                esc(v.as_deref().unwrap_or("not known"))
            )
        };
        aside.push_str(&format!(
            "<div class=\"card\"><div class=\"head\">Availability</div><dl class=\"facts\">{}{}{}<dt>SDK gates</dt><dd>{}</dd>{}</dl></div>\n",
            row("exists since", &a.exists_since),
            row("as declared since", &a.as_declared_since),
            row("minimum SDK", &a.sdk_since),
            a.gates,
            row(
                // decision-20: ps4libdoc's dumps are PS4's, and date nothing of another platform.
                if site.target().is_reference() {
                    "ps4libdoc"
                } else {
                    "ps4libdoc's PS4 dumps"
                },
                &a.ps4libdoc
            )
        ));
    }
    aside.push_str(&kernel_card(site, f, &root));
    if !f.types.is_empty() {
        aside.push_str("<div class=\"card\"><div class=\"head\">Types</div><ul class=\"plain\">");
        for ty in &f.types {
            aside.push_str(&format!("<li>{}</li>", link(&root, &ty.url, &ty.name)));
        }
        aside.push_str("</ul></div>\n");
    }
    aside.push_str(&format!(
        "<div class=\"card\"><div class=\"head\">Download</div><ul class=\"plain\"><li>{}</li><li>{}</li></ul></div>\n</aside>",
        link(&root, &f.header_url, &f.header),
        link(&root, &f.manual_url, &format!("{}.3", f.name))
    ));
    let downloads = format!(
        "{}{}",
        button(
            &root,
            &f.header_url,
            f.header.rsplit('/').next().unwrap_or(&f.header)
        ),
        button(&root, &f.manual_url, &format!("{}.3", f.name))
    );
    Ok(Page {
        path: f.url.to_string(),
        title: f.name.to_string(),
        library: Some(f.library.to_string()),
        current: Some(f.name.to_string()),
        main,
        aside,
        downloads,
    })
}

/// What the kernel summary lists of `f`'s function on `site`'s platform, as a card of links to its
/// rows on [`reader::KERNEL_INTERFACES`]: each number it reaches, how, and each command it uses.
/// None where it lists nothing of it.
fn kernel_card(site: &Site, f: &FunctionPage, root: &str) -> String {
    let Some(k) = &site.kernel else {
        return String::new();
    };
    let (numbers, commands) = k.of_function(&f.library, &f.nid);
    if numbers.is_empty() && commands.is_empty() {
        return String::new();
    }
    let at = |anchor: String, text: String| {
        format!(
            "<li><a href=\"{}{}#{}\">{}</a></li>",
            esc(root),
            esc(reader::KERNEL_INTERFACES),
            esc(&anchor),
            esc(&text)
        )
    };
    let mut out = String::from(
        "<div class=\"card\"><div class=\"head\">Kernel interfaces</div><ul class=\"plain\">",
    );
    for (nr, how) in numbers {
        let how: Vec<&str> = how.iter().map(|h| h.word()).collect();
        out.push_str(&at(
            kernel_page::nr_anchor(&k.platform, nr),
            format!("nr {nr} · {}", how.join(", ")),
        ));
    }
    for c in commands {
        out.push_str(&at(
            kernel_page::ioctl_anchor(&k.platform, &c),
            format!("ioctl {c}"),
        ));
    }
    out.push_str("</ul></div>\n");
    out
}

/// The page [`reader::KERNEL_INTERFACES`] of `sites`, each platform's whose site has a kernel
/// summary, PS4's first.
fn kernel(sites: &[Site]) -> Result<Page, String> {
    let root = root_of(reader::KERNEL_INTERFACES);
    let pages: Vec<BTreeMap<(String, String), (String, String)>> = sites
        .iter()
        .map(|s| {
            s.functions
                .iter()
                .map(|f| {
                    (
                        (f.library.clone(), f.nid.clone()),
                        (f.url.clone(), f.name.clone()),
                    )
                })
                .collect()
        })
        .collect();
    let platforms: Vec<kernel_page::Platform> = sites
        .iter()
        .zip(&pages)
        .filter_map(|(s, pages)| {
            s.kernel.as_ref().map(|summary| kernel_page::Platform {
                target: s.target(),
                summary,
                pages,
            })
        })
        .collect();
    Ok(Page {
        path: reader::KERNEL_INTERFACES.to_string(),
        title: "kernel interfaces".to_string(),
        library: None,
        current: None,
        main: kernel_page::page(&platforms, &root)?,
        aside: String::new(),
        downloads: String::new(),
    })
}

fn changes_table(root: &str, rows: &[(&str, &reader::FunctionChanges)]) -> String {
    let mut out = String::from("<div class=\"table-wrap\"><table class=\"rows\">\n<thead><tr><th>library</th><th>function</th><th>version</th><th>what differs</th></tr></thead>\n<tbody>\n");
    for (library, f) in rows {
        let name = match &f.url {
            Some(url) => link(root, url, &f.name),
            None => esc(&f.name),
        };
        for c in &f.changes {
            out.push_str(&format!(
                "<tr><td>{}</td><td class=\"name\">{}</td><td>{}</td><td class=\"next\">{}</td></tr>\n",
                esc(library),
                name,
                esc(&c.version),
                esc(&c.what)
            ));
        }
    }
    out.push_str("</tbody>\n</table></div>\n");
    out
}

fn changelog(site: &Site) -> Result<Page, String> {
    let root = root_of(reader::CHANGELOG);
    let c = &site.changelog;
    let of = |pick: &dyn Fn(&reader::LibraryChanges) -> &Vec<reader::FunctionChanges>| {
        c.libraries
            .iter()
            .flat_map(|l| pick(l).iter().map(move |f| (l.library.as_str(), f)))
            .collect::<Vec<_>>()
    };
    let firmwares = of(&|l| &l.firmwares);
    let firmwares = if !c.comparable() {
        format!(
            "<p class=\"note\">Only firmware {} is measured: there is nothing to compare between firmwares.</p>",
            esc(&c.firmwares.join(", "))
        )
    } else if firmwares.is_empty() {
        format!(
            "<p class=\"note\">Firmwares {} are measured, and no fact both measured differs.</p>",
            esc(&c.firmwares.join(", "))
        )
    } else {
        changes_table(&root, &firmwares)
    };
    let arms = of(&|l| &l.arms);
    let arms = if arms.is_empty() {
        "<p class=\"note\">No gated function's arms differ in a fact both measured.</p>".to_string()
    } else {
        changes_table(&root, &arms)
    };
    let main = fill(
        CHANGELOG,
        &[
            ("root", &root),
            ("declared", &esc(&c.declared)),
            ("firmwares", &firmwares),
            ("arms", &arms),
        ],
    )?;
    Ok(Page {
        path: reader::CHANGELOG.to_string(),
        title: "changelog".to_string(),
        library: None,
        current: None,
        main,
        aside: String::new(),
        downloads: String::new(),
    })
}

/// `s` as HTML text, each `` `span` `` of it as code: the libc report's lines as its Markdown writes
/// them.
fn inline(s: &str) -> String {
    s.split('`')
        .enumerate()
        .map(|(i, part)| {
            if i % 2 == 1 {
                format!("<code>{}</code>", esc(part))
            } else {
                esc(part)
            }
        })
        .collect()
}

/// The libc report ([`reader::LIBC_REPORT`]): what `include/libc-report.md` says, each export at its
/// anchor, which a row linked by libc links to (ps4-abi ABI-145).
fn libc_report(site: &Site) -> Result<Page, String> {
    let root = root_of(reader::LIBC_REPORT);
    let r = &site.libc;
    let mut preamble = String::new();
    for p in r.preamble() {
        preamble.push_str(&format!("<p class=\"lede\">{}</p>\n", inline(&p)));
    }
    let d = r.differences();
    let list = |lines: &[String], none: &str| {
        let mut out = String::from("<ul class=\"plain\">\n");
        if lines.is_empty() {
            out.push_str(&format!("<li>{}</li>\n", esc(none)));
        }
        for l in lines {
            out.push_str(&format!("<li>{}</li>\n", inline(l)));
        }
        out + "</ul>\n"
    };
    let mut sections = format!(
        "<h2 id=\"differences\">{}</h2>\n<p class=\"lede\">{}</p>\n{}<p class=\"lede\">{}</p>\n{}",
        esc(crate::libc_report::DIFFERENCES),
        inline(&d.lede),
        list(&d.places, crate::libc_report::NO_PLACE),
        inline(crate::libc_report::PROTOTYPES),
        list(&d.prototypes, "None.")
    );
    for s in &r.sections {
        sections.push_str(&format!(
            "<h2 id=\"{}\">{}</h2>\n<p class=\"lede\">{}</p>\n",
            esc(&s.library),
            link(&root, &reader::library_url(&s.library), &s.library),
            inline(&s.lede)
        ));
        for e in &s.exports {
            sections.push_str(&format!(
                "<h3 id=\"{}\"><code>{}</code></h3>\n<ul class=\"plain\">\n<li>NID <code>{}</code>; measured: {}</li>\n",
                esc(&crate::libc_report::anchor(&s.library, &e.name)),
                esc(&e.name),
                esc(&e.nid),
                inline(&e.measured)
            ));
            for v in &e.trees {
                sections.push_str(&format!(
                    "<li>{}: {}",
                    esc(&v.tree),
                    inline(&crate::libc_report::tree_text(v))
                ));
                if !v.wrong.is_empty() {
                    sections.push_str("<ul>");
                    for w in &v.wrong {
                        sections.push_str(&format!("<li>{}</li>", inline(w)));
                    }
                    sections.push_str("</ul>");
                }
                sections.push_str("</li>\n");
            }
            if let Some(a) = &e.against {
                let lines = crate::libc_report::against_lines(a);
                let (head, under) = lines
                    .split_first()
                    .map_or((None, &[][..]), |(h, u)| (Some(h), u));
                if let Some((_, h)) = head {
                    sections.push_str(&format!("<li>{}", inline(h)));
                    if !under.is_empty() {
                        sections.push_str("<ul>");
                        for (_, l) in under {
                            sections.push_str(&format!("<li>{}</li>", inline(l)));
                        }
                        sections.push_str("</ul>");
                    }
                    sections.push_str("</li>\n");
                }
            }
            sections.push_str("</ul>\n");
        }
    }
    let main = fill(
        LIBC,
        &[
            ("root", &root),
            ("preamble", &preamble),
            ("sections", &sections),
        ],
    )?;
    Ok(Page {
        path: reader::LIBC_REPORT.to_string(),
        title: "libc report".to_string(),
        library: None,
        current: None,
        main,
        aside: String::new(),
        downloads: String::new(),
    })
}

/// Every path the site of `sites` renders a page at, but its downloads, each once: the index, each
/// library's page and each function's (of either platform), the types, the changelog, the libc
/// report, the search index and the assets.
fn rendered_paths(sites: &[Site]) -> Vec<String> {
    let mut out = vec![
        reader::INDEX.to_string(),
        "UNLICENSE".into(),
        "LICENSE-FreeBSD".into(),
        "man/LICENSE-FreeBSD".into(),
    ];
    for site in sites {
        out.extend(
            site.libraries
                .iter()
                .map(|l| reader::library_url(&l.summary.library)),
        );
    }
    for site in sites {
        out.extend(site.functions.iter().map(|f| f.url.clone()));
    }
    if sites.iter().any(|s| !s.types.is_empty()) {
        out.push(type_pages::INDEX.to_string());
    }
    for site in sites {
        out.extend(site.types.iter().map(|t| t.url.clone()));
    }
    if sites.iter().any(|s| s.kernel.is_some()) {
        out.push(reader::KERNEL_INTERFACES.to_string());
    }
    out.extend(
        [
            reader::CHANGELOG,
            reader::LIBC_REPORT,
            reader::SEARCH,
            STYLE,
            SCRIPT,
            LOGO,
            FAVICON,
        ]
        .map(String::from),
    );
    let mut seen = std::collections::BTreeSet::new();
    out.retain(|p| seen.insert(p.clone()));
    out
}

/// One platform's page at `path` of a kind a page of both platforms has a section of each in
/// (decision-20): a library's, a function's (whether side by side), the types' index and a type's.
fn platform_page(site: &Site, mandoc: &Path, path: &str) -> Option<Result<(Page, bool), String>> {
    let stacked = |r: Result<Page, String>| Some(r.map(|p| (p, false)));
    if let Some(l) = site
        .libraries
        .iter()
        .find(|l| reader::library_url(&l.summary.library) == path)
    {
        return stacked(library(l));
    }
    if let Some(f) = site.functions.iter().find(|f| f.url == path) {
        return Some(function(site, f, mandoc).map(|p| (p, true)));
    }
    if path == type_pages::INDEX && !site.types.is_empty() {
        return stacked(types_index(site));
    }
    if let Some(ty) = site.types.iter().find(|t| t.url == path) {
        return stacked(type_page(site, ty));
    }
    None
}

/// A page's crumbs and title, and the rest of it: every page's template opens with its crumbs and
/// its `<h1>`.
fn split_head(main: &str) -> (&str, &str) {
    const END: &str = "</h1>\n";
    match main.find(END) {
        Some(at) => main.split_at(at + END.len()),
        None => ("", main),
    }
}

/// The page of `sites` at one path from each platform's page there, `pages` in `sites`' order
/// (decision-20): the page itself where the site is of one platform; else its crumbs and title once,
/// then a section of each platform's page, its cards in it, side by side where `side_by_side` (a
/// function's) and one under the other otherwise.
fn joined(
    sites: &[Site],
    mut pages: Vec<(&Site, Page)>,
    side_by_side: bool,
) -> Result<Page, String> {
    if sites.len() == 1 && pages.len() == 1 {
        return pages.pop().map(|(_, p)| p).ok_or_else(|| "no page".into());
    }
    let Some((_, first)) = pages.first() else {
        return Err("no platform's page to join".into());
    };
    let mut main = split_head(&first.main).0.to_string();
    main.push_str(match side_by_side {
        true => "<div class=\"platforms side-by-side\">\n",
        false => "<div class=\"platforms\">\n",
    });
    for (site, p) in &pages {
        let body = split_head(&p.main).1;
        main.push_str(&section(site, &format!("{body}{}", p.aside)));
    }
    main.push_str("</div>\n");
    // Each platform's buttons after its name: both offer a header of the same file name.
    let downloads = pages
        .iter()
        .filter(|(_, p)| !p.downloads.is_empty())
        .map(|(s, p)| {
            format!(
                "<span class=\"faint\">{}</span>{}",
                s.target().os,
                p.downloads
            )
        })
        .collect();
    let (_, first) = pages.swap_remove(0);
    Ok(Page {
        main,
        aside: String::new(),
        downloads,
        ..first
    })
}

/// The file at `path` of the site of `sites`, PS4's first, as [`render_all`] renders it, or `None`
/// where it has none (ATL-17: one page rendered, the preview's). decision-20: one page per
/// function, with a section per platform where the NID is on both; the libc report is the first
/// platform's, as include/libc-report.md is.
pub fn page_of(sites: &[Site], mandoc: &Path, path: &str) -> Option<Result<Vec<u8>, String>> {
    let first = sites.first()?;
    let text =
        |r: Result<Page, String>| Some(r.and_then(|p| framed(sites, p)).map(String::into_bytes));
    match path {
        "UNLICENSE" => return Some(Ok(crate::UNLICENSE.as_bytes().to_vec())),
        "LICENSE-FreeBSD" | "man/LICENSE-FreeBSD" => {
            let mut notices = atlas_external::freebsd_notice::Notices::default();
            for site in sites {
                notices.extend(&site.notices);
            }
            return Some(Ok(notices.render().into_bytes()));
        }
        reader::INDEX => return text(index(sites)),
        reader::CHANGELOG => {
            let pages: Result<Vec<(&Site, Page)>, String> =
                sites.iter().map(|s| Ok((s, changelog(s)?))).collect();
            return text(pages.and_then(|p| joined(sites, p, false)));
        }
        reader::LIBC_REPORT => {
            return text(libc_report(first).and_then(|p| joined(sites, vec![(first, p)], false)))
        }
        reader::KERNEL_INTERFACES if sites.iter().any(|s| s.kernel.is_some()) => {
            return text(kernel(sites))
        }
        reader::SEARCH => {
            let mut search: Vec<&reader::SearchEntry> =
                sites.iter().flat_map(|s| &s.search).collect();
            if sites.len() > 1 {
                search.sort_by(|a, b| {
                    (&a.name, &a.library, &a.key).cmp(&(&b.name, &b.library, &b.key))
                });
                search.dedup();
            }
            return Some(
                serde_json::to_string(&search)
                    .map(|s| (s + "\n").into_bytes())
                    .map_err(|e| e.to_string()),
            );
        }
        STYLE => return Some(Ok(STYLE_CSS.as_bytes().to_vec())),
        SCRIPT => return Some(Ok(SEARCH_JS.as_bytes().to_vec())),
        LOGO => return Some(Ok(LOGO_SVG.to_vec())),
        FAVICON => return Some(Ok(FAVICON_PNG.to_vec())),
        _ => {}
    }
    let mut pages = Vec::new();
    let mut side_by_side = false;
    for site in sites {
        match platform_page(site, mandoc, path) {
            Some(Ok((p, beside))) => {
                side_by_side |= beside;
                pages.push((site, p));
            }
            Some(Err(e)) => return Some(Err(e)),
            None => {}
        }
    }
    if pages.is_empty() {
        return sites
            .iter()
            .find_map(|s| s.downloads.get(path))
            .map(|b| Ok(b.clone()));
    }
    text(joined(sites, pages, side_by_side))
}

/// The file of one platform's site at `path`, as [`render`] renders it ([`page_of`] of it alone).
pub fn page(site: &Site, mandoc: &Path, path: &str) -> Option<Result<Vec<u8>, String>> {
    page_of(std::slice::from_ref(site), mandoc, path)
}

/// Every file of the site of `sites`, PS4's first (decision-20), by its path under the output
/// directory, rendered with the pinned `mandoc`: every page once, each platform's downloads, a file
/// two platforms offer (the archive) the same bytes or refused. ⚠ Unfiltered: [`build_all`] is what
/// gives files out.
pub fn render_all(sites: &[Site], mandoc: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut out: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for path in rendered_paths(sites) {
        if let Some(bytes) = page_of(sites, mandoc, &path) {
            out.insert(path, bytes?);
        }
    }
    let pages: std::collections::BTreeSet<String> = out.keys().cloned().collect();
    for site in sites {
        for (url, bytes) in &site.downloads {
            match out.insert(url.clone(), bytes.clone()) {
                Some(_) if pages.contains(url) => return Err(format!("{url}: written twice")),
                Some(other) if other != *bytes => {
                    return Err(format!("{url}: two platforms offer it otherwise"))
                }
                _ => {}
            }
        }
    }
    Ok(out)
}

/// Every file of one platform's site ([`render_all`] of it alone).
pub fn render(site: &Site, mandoc: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    render_all(std::slice::from_ref(site), mandoc)
}

/// Every file of one platform's site, held to `forbidden` ([`build_all`] of it alone).
pub fn build(
    site: &Site,
    mandoc: &Path,
    forbidden: Option<&Forbidden>,
) -> Result<BTreeMap<String, Vec<u8>>, String> {
    build_all(std::slice::from_ref(site), mandoc, forbidden)
}

/// Every file of the site of `sites`, each held to [`leaks`] against `forbidden`: refused, naming
/// each leak, where one is found. `None` builds without the filter, which only a test's control
/// does.
pub fn build_all(
    sites: &[Site],
    mandoc: &Path,
    forbidden: Option<&Forbidden>,
) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let files = render_all(sites, mandoc)?;
    if let Some(forbidden) = forbidden {
        let found = leaks(&files, forbidden);
        if !found.is_empty() {
            let lines: Vec<String> = found
                .iter()
                .map(|l| format!("  {}: {}: {}", l.path, l.kind, l.excerpt))
                .collect();
            return Err(format!(
                "the site would publish what decision-34 keeps out:\n{}",
                lines.join("\n")
            ));
        }
    }
    Ok(files)
}

// --- what never leaves ----------------------------------------------------------------------------

/// What may not reach the site beyond what [`leaks`] knows by its shape: the host's own paths, and
/// every run of [`SHINGLE`] words of each FreeBSD page the site references (ps4-abi decision-34 §4, §5).
#[derive(Debug, Clone, Default)]
pub struct Forbidden {
    pub host: Vec<String>,
    pub freebsd: HashSet<Vec<String>>,
    /// The strings the kernel summary publishes because they were read from console images
    /// (device paths, sysctl names, the names of named objects): held to paths that identify this
    /// host alone, never to generic roots, since a console's `/tmp/` is the console's even when
    /// this host's scratch root is also `/tmp` (decision-29 point 1).
    pub console: Vec<String>,
}

/// How many words of a FreeBSD page in a row make a copy of its text.
pub const SHINGLE: usize = 8;

/// The words of `text` as [`leaks`] compares them: lowercase, letters and digits only.
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// This host's paths: the caller's (its home and the project's store, wherever it is configured),
/// the directory it runs in and its scratch directory. A generic root such as Linux's `/tmp`
/// cannot identify this host; [`host_path`] applies the console exemption to such roots.
pub fn host_paths(stores: &[&std::path::Path]) -> Vec<String> {
    let mut out = Vec::new();
    for store in stores {
        out.push(store.display().to_string());
    }
    if let Ok(dir) = std::env::current_dir() {
        out.push(dir.display().to_string());
    }
    out.push(std::env::temp_dir().display().to_string());
    out.retain(|p| p.trim_end_matches('/').len() > 1);
    out.sort();
    out.dedup();
    out
}

impl Forbidden {
    /// `host`'s paths, and FreeBSD's `texts`, each a page rendered to plain text.
    pub fn new(host: Vec<String>, texts: &[String]) -> Forbidden {
        let mut freebsd = HashSet::new();
        for text in texts {
            let w = words(text);
            for run in w.windows(SHINGLE) {
                freebsd.insert(run.to_vec());
            }
        }
        Forbidden {
            host,
            freebsd,
            console: Vec::new(),
        }
    }

    /// What `site` may not publish: [`host_paths`], and the text of every FreeBSD page it references,
    /// rendered by [`atlas_external::mdoc`].
    pub fn load(site: &Site, stores: &[&std::path::Path]) -> Result<Forbidden, String> {
        Forbidden::load_all(std::slice::from_ref(site), stores)
    }

    /// What the site of `sites` may not publish: [`Self::load`] over every platform's.
    pub fn load_all(sites: &[Site], stores: &[&std::path::Path]) -> Result<Forbidden, String> {
        let mut texts = Vec::new();
        let pages: std::collections::BTreeSet<&std::path::PathBuf> =
            sites.iter().flat_map(|s| &s.freebsd_pages).collect();
        for path in pages {
            let text =
                std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
            texts.push(
                atlas_external::mdoc::render(&prose(&text))
                    .text(80)
                    .join("\n"),
            );
        }
        let mut forbidden = Forbidden::new(host_paths(stores), &texts);
        for site in sites {
            forbidden.allow(&site.carried);
            if let Some(k) = &site.kernel {
                forbidden.console.extend(k.console_strings());
            }
        }
        forbidden.console.sort();
        forbidden.console.dedup();
        Ok(forbidden)
    }

    /// Every run of words of `carried`, sections a manual page carries from FreeBSD's page marked
    /// and under its notice (ps4-abi decision-40), taken off what may not be published: the rest of the
    /// page still may not.
    pub fn allow(&mut self, carried: &[String]) {
        for text in carried {
            let w = words(&atlas_external::mdoc::render(text).text(80).join("\n"));
            for run in w.windows(SHINGLE) {
                self.freebsd.remove(run);
            }
        }
    }
}

/// The sections of an mdoc page that hold its prose: all but NAME, LIBRARY, SYNOPSIS and SEE ALSO,
/// which hold names and prototypes a Sony page shares by being about the same call, not by copying.
pub fn prose(page: &str) -> String {
    let mut keep = true;
    let mut out = String::new();
    for line in page.lines() {
        if let Some(section) = line.strip_prefix(".Sh ") {
            let section = section.trim().trim_matches('"');
            keep = !matches!(section, "NAME" | "LIBRARY" | "SYNOPSIS" | "SEE ALSO");
        }
        if keep || line.starts_with(".Dd") || line.starts_with(".Dt") || line.starts_with(".Os") {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// One thing a file would publish that it may not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leak {
    pub path: String,
    pub kind: &'static str,
    pub excerpt: String,
}

pub const DISASSEMBLY: &str = "disassembly";
pub const GHIDRA_C: &str = "Ghidra's C";
pub const INSTRUCTION_BYTES: &str = "instruction bytes";
pub const HOST_PATH: &str = "a host path";
pub const RAW_KLOG: &str = "a raw console capture";
pub const FREEBSD_TEXT: &str = "FreeBSD's page text";
/// An archive [`crate::archive::read`] refuses: nothing it holds could be checked.
pub const UNREAD_ARCHIVE: &str = "an archive that does not unpack";

/// An HTML page's text as a reader sees it: tags taken out, character references read.
pub fn visible(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        out.push(' ');
        rest = rest[at..].find('>').map_or("", |e| &rest[at + e + 1..]);
    }
    out.push_str(rest);
    let mut text = String::with_capacity(out.len());
    let mut rest = out.as_str();
    while let Some(at) = rest.find('&') {
        text.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let end = after.find(';').filter(|e| *e <= 8);
        let decoded = end.and_then(|e| {
            let name = &after[..e];
            let c = match name {
                "lt" => Some('<'),
                "gt" => Some('>'),
                "amp" => Some('&'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                _ => name
                    .strip_prefix("#x")
                    .or_else(|| name.strip_prefix("#X"))
                    .and_then(|h| u32::from_str_radix(h, 16).ok())
                    .or_else(|| name.strip_prefix('#').and_then(|d| d.parse().ok()))
                    .and_then(char::from_u32),
            };
            c.map(|c| (c, e))
        });
        match decoded {
            Some((c, e)) => {
                text.push(c);
                rest = &after[e + 1..];
            }
            None => {
                text.push('&');
                rest = after;
            }
        }
    }
    text.push_str(rest);
    text
}

const MNEMONICS: &[&str] = &[
    "mov", "movzx", "movsx", "movsxd", "movabs", "lea", "push", "pop", "call", "jmp", "ret",
    "test", "cmp", "add", "sub", "xor", "and", "or", "not", "neg", "shl", "shr", "sar", "imul",
    "mul", "idiv", "div", "inc", "dec", "nop", "je", "jne", "jz", "jnz", "ja", "jae", "jb", "jbe",
    "jg", "jge", "jl", "jle", "js", "jns", "cmove", "cmovne", "cmovz", "cmovnz", "sete", "setne",
    "syscall", "leave", "cdqe", "cqo", "movaps", "movups", "vmovaps", "vmovups", "movdqa",
    "movdqu", "pxor", "xorps", "ud2", "int3", "endbr64", "hlt",
];
const BARE: &[&str] = &[
    "ret", "leave", "nop", "syscall", "ud2", "int3", "endbr64", "hlt", "cdqe", "cqo",
];
const REGISTERS: &[&str] = &[
    "rax", "rbx", "rcx", "rdx", "rsi", "rdi", "rbp", "rsp", "eax", "ebx", "ecx", "edx", "esi",
    "edi", "ebp", "esp", "ax", "bx", "cx", "dx", "si", "di", "al", "bl", "cl", "dl", "sil", "dil",
    "rip",
];

fn is_hex(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// A listing address (`0x149e0` or bare `149e0` with a digit), optionally quoted or colon-delimited.
fn is_address(token: &str) -> bool {
    // A semicolon separates prose clauses, not an address from its instruction. In particular,
    // an SDK gate's "in <function>; <branch> <bound>" is no listing address column.
    let t = token.trim_matches([
        ':', '(', ')', '[', ']', '{', '}', '"', '\'', '`', '“', '”', '‘', '’',
    ]);
    match t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        Some(h) => h.len() >= 3 && is_hex(h),
        None => t.len() >= 4 && is_hex(t) && t.chars().any(|c| c.is_ascii_digit()),
    }
}

fn is_register(token: &str) -> bool {
    let t = token.to_ascii_lowercase();
    REGISTERS.contains(&t.as_str())
        || (t.starts_with('r')
            && t[1..]
                .trim_end_matches(['d', 'w', 'b'])
                .parse::<u8>()
                .is_ok_and(|n| (8..=15).contains(&n)))
        || t.strip_prefix("xmm")
            .or_else(|| t.strip_prefix("ymm"))
            .or_else(|| t.strip_prefix("zmm"))
            .is_some_and(|n| n.parse::<u8>().is_ok())
}

fn operand_number(word: &str) -> bool {
    let word = word.trim_start_matches(['+', '-']);
    word.strip_prefix("0x")
        .or_else(|| word.strip_prefix("0X"))
        .is_some_and(is_hex)
        || (!word.is_empty() && word.chars().all(|c| c.is_ascii_digit()))
}

fn operand_space(chars: &mut std::iter::Peekable<impl Iterator<Item = char>>) {
    while chars.peek().is_some_and(|c| c.is_whitespace()) {
        chars.next();
    }
}

fn operand_word(chars: &mut std::iter::Peekable<impl Iterator<Item = char>>) -> String {
    let mut word = String::new();
    while chars
        .peek()
        .is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_')
    {
        word.push(chars.next().unwrap());
    }
    word
}

/// Punctuation can close a quoted listing or end a prose sentence, but cannot turn `100%`
/// into an operand. Commas are handled separately by the operand-list grammar.
fn operand_end(c: char) -> bool {
    c.is_whitespace()
        || [
            ',', ';', '.', ':', ')', ']', '}', '!', '?', '"', '\'', '`', '“', '”', '‘', '’', '…',
            '。',
        ]
        .contains(&c)
}

fn is_segment(word: &str) -> bool {
    matches!(
        word.to_ascii_lowercase().as_str(),
        "cs" | "ds" | "es" | "fs" | "gs" | "ss"
    )
}

fn is_memory_size(word: &str) -> bool {
    matches!(
        word.to_ascii_lowercase().as_str(),
        "qword" | "dword" | "word" | "byte" | "xmmword" | "ymmword" | "zmmword"
    )
}

/// Intel memory: an optional size/PTR and segment, then brackets or a segmented displacement.
/// Segment overrides may also occur inside brackets. Keep the existing size-only and `[` prefixes.
fn intel_memory(
    chars: &mut std::iter::Peekable<impl Iterator<Item = char>>,
    first: &str,
) -> Option<()> {
    let sized = is_memory_size(first);
    let mut word = first.to_owned();
    if sized {
        operand_space(chars);
        word = operand_word(chars);
        if word.eq_ignore_ascii_case("ptr") {
            operand_space(chars);
            word = operand_word(chars);
        }
    }
    operand_space(chars);
    let segmented = is_segment(&word) && chars.peek() == Some(&':');
    if segmented {
        chars.next();
        operand_space(chars);
        if matches!(chars.peek(), Some('+' | '-')) {
            chars.next();
        }
        word = operand_word(chars);
        // A segment qualifies an absolute displacement or memory symbol without brackets too.
        if !word.is_empty() {
            return Some(());
        }
    }
    word.is_empty().then_some(())?;
    if chars.peek() != Some(&'[') {
        return (sized && !segmented).then_some(());
    }
    chars.next();
    operand_space(chars);
    // A bare opening bracket was already recognized as a truncated memory operand.
    if chars.peek().is_none_or(|c| operand_end(*c)) {
        return Some(());
    }
    let mut first_term = true;
    loop {
        operand_space(chars);
        if matches!(chars.peek(), Some('+' | '-')) {
            chars.next();
            operand_space(chars);
        }
        let mut term = operand_word(chars);
        operand_space(chars);
        if first_term && is_segment(&term) && chars.peek() == Some(&':') {
            chars.next();
            operand_space(chars);
            if matches!(chars.peek(), Some('+' | '-')) {
                chars.next();
                operand_space(chars);
            }
            term = operand_word(chars);
            operand_space(chars);
        }
        first_term = false;
        // Inside brackets an identifier is a memory symbol, rather than a bare prose word.
        (!term.is_empty()).then_some(())?;
        if chars.peek() == Some(&'*') {
            chars.next();
            operand_space(chars);
            let factor = operand_word(chars);
            let scale = |word: &str| {
                word.strip_prefix("0x")
                    .or_else(|| word.strip_prefix("0X"))
                    .map_or_else(|| word.parse::<u8>(), |hex| u8::from_str_radix(hex, 16))
                    .is_ok_and(|n| matches!(n, 1 | 2 | 4 | 8))
            };
            ((is_register(&term) && scale(&factor)) || (scale(&term) && is_register(&factor)))
                .then_some(())?;
            operand_space(chars);
        }
        match chars.peek() {
            Some(']') => {
                chars.next();
                return Some(());
            }
            Some('+' | '-') => {}
            _ => return None,
        }
    }
}

struct ListingOperand {
    data: bool,
    explicit_att: bool,
    explicit_hex: bool,
}

/// Parse one operand and retain the evidence contributed by that operand alone.
/// Plain numbers alone cannot distinguish Intel immediates from AT&T absolute addresses.
fn listing_operand(
    chars: &mut std::iter::Peekable<impl Iterator<Item = char>>,
    att: bool,
) -> Option<ListingOperand> {
    operand_space(chars);
    let mut explicit_att = false;
    if att && chars.peek() == Some(&'*') {
        chars.next();
        explicit_att = true;
    }
    let sigil = match chars.peek() {
        Some('%' | '$') if att => chars.next(),
        _ => None,
    };
    explicit_att |= sigil.is_some();
    let sign = matches!(chars.peek(), Some('+' | '-'));
    if sign {
        chars.next();
    }
    let word = operand_word(chars);
    let register = !sign && is_register(&word);
    let number = operand_number(&word);
    let data = if sigil == Some('%') {
        register.then_some(true)?
    } else if sigil == Some('$') {
        number.then_some(false)?
    } else if !att && !sign && (word.is_empty() || is_memory_size(&word) || is_segment(&word)) {
        intel_memory(chars, &word)?;
        true
    } else if att && chars.peek() == Some(&'(') {
        explicit_att = true;
        chars.next();
        // disp(base,index,scale): the commas here belong to memory, not the operand list.
        for field in 0..3 {
            operand_space(chars);
            if field < 2 && chars.peek() == Some(&'%') {
                chars.next();
                is_register(&operand_word(chars)).then_some(())?;
            } else if field == 2 {
                matches!(operand_word(chars).as_str(), "1" | "2" | "4" | "8").then_some(())?;
            } else if field == 1 || chars.peek() != Some(&',') {
                return None;
            }
            operand_space(chars);
            match chars.next() {
                Some(')') => break,
                Some(',') if field < 2 => {}
                _ => return None,
            }
        }
        true
    } else if !att && register {
        true
    } else {
        number.then_some(att)?
    };
    chars
        .peek()
        .is_none_or(|c| operand_end(*c))
        .then_some(ListingOperand {
            data,
            explicit_att,
            explicit_hex: number && (word.starts_with("0x") || word.starts_with("0X")),
        })
}

/// Operands form a comma-separated list in one syntax. Prose or sentence punctuation ends
/// the candidate; only already parsed operands may establish that it was a listing.
fn is_operand_list(tokens: &[&str], mnemonic: &str, has_bytes: bool) -> bool {
    [false, true].into_iter().any(|att| {
        let mut chars = tokens
            .iter()
            .flat_map(|t| t.chars().chain(std::iter::once(' ')))
            .peekable();
        let mut has_data = false;
        let mut explicit_att = false;
        let mut explicit_hex = false;
        let mut count = 0;
        while let Some(operand) = listing_operand(&mut chars, att) {
            has_data |= operand.data;
            explicit_att |= operand.explicit_att;
            explicit_hex |= operand.explicit_hex;
            count += 1;
            operand_space(&mut chars);
            if chars.next() != Some(',') {
                break;
            }
        }
        // A decimal target alone also occurs in English ("At depth 1024 push 1 item").
        // Direct targets need explicit hex or stronger listing syntax/bytes.
        (has_data && (!att || explicit_att))
            || (count > 0
                && (explicit_hex || explicit_att || has_bytes)
                && (matches!(mnemonic, "call" | "push") || mnemonic.starts_with('j')))
    })
}

/// A listing's instruction line: an address, perhaps its bytes, a mnemonic and an operand.
fn disassembly(tokens: &[&str]) -> Option<String> {
    for i in 0..tokens.len() {
        if !is_address(tokens[i]) {
            continue;
        }
        let mut j = i + 1;
        while j < tokens.len() && tokens[j].len() == 2 && is_hex(tokens[j]) {
            j += 1;
        }
        let Some(m) = tokens.get(j).map(|m| {
            m.trim_matches(|c: char| !c.is_alphanumeric())
                .to_ascii_lowercase()
        }) else {
            continue;
        };
        if !MNEMONICS.contains(&m.as_str()) {
            continue;
        }
        if BARE.contains(&m.as_str()) || is_operand_list(&tokens[j + 1..], &m, j > i + 1) {
            return Some(tokens[i..(j + 2).min(tokens.len())].join(" "));
        }
    }
    None
}

/// Ghidra's names for what it could not name: `FUN_00101a20`, `uVar1`, `param_2`, `local_18`,
/// `undefined8`, `CONCAT44`, `unaff_RBX`, `in_RAX`.
pub fn ghidra(text: &str) -> Option<String> {
    let ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    for word in text.split(|c: char| !ident(c)).filter(|w| !w.is_empty()) {
        let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
        let hex = |s: &str| s.len() >= 2 && is_hex(s);
        let hit = ["FUN_", "DAT_", "LAB_", "PTR_", "SUB_"]
            .iter()
            .any(|p| word.strip_prefix(p).is_some_and(hex))
            || word.strip_prefix("param_").is_some_and(digits)
            || word
                .strip_prefix("local_")
                .is_some_and(|s| !s.is_empty() && is_hex(s))
            || word.find("Stack_").is_some_and(|at| {
                !word[..at].is_empty()
                    && word[..at].chars().all(|c| c.is_ascii_lowercase())
                    && !word[at + 6..].is_empty()
                    && is_hex(&word[at + 6..])
            })
            || word
                .strip_prefix("undefined")
                .is_some_and(|n| matches!(n, "1" | "2" | "4" | "8"))
            || ["CONCAT", "ZEXT", "SEXT"].iter().any(|p| {
                word.strip_prefix(p)
                    .is_some_and(|n| n.len() == 2 && digits(n))
            })
            || word.starts_with("unaff_")
            || word.starts_with("extraout_")
            || word.strip_prefix("in_").is_some_and(|r| {
                r.len() >= 2
                    && r.chars()
                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
            })
            || word.find("Var").is_some_and(|at| {
                let (head, n) = (&word[..at], &word[at + 3..]);
                let head_ok = head.char_indices().last().is_some_and(|(k, last)| {
                    let lower = &head[..k];
                    lower.chars().all(|c| c.is_ascii_lowercase())
                        && (last.is_ascii_lowercase()
                            || (last.is_ascii_uppercase() && !lower.is_empty()))
                });
                head_ok && digits(n)
            });
        if hit {
            return Some(word.to_string());
        }
    }
    None
}

/// Bytes as a dump prints them: eight or more two-digit hex tokens in a row, or `\x48\x89…`.
fn instruction_bytes(tokens: &[&str], text: &str) -> Option<String> {
    let mut run = 0;
    for (i, t) in tokens.iter().enumerate() {
        let t = t.trim_end_matches(',');
        let t = t.strip_prefix("0x").unwrap_or(t);
        if t.len() == 2 && is_hex(t) {
            run += 1;
            if run >= 8 {
                return Some(tokens[i + 1 - run..=i].join(" "));
            }
        } else {
            run = 0;
        }
    }
    let b = text.as_bytes();
    for at in 0..b.len() {
        if (0..4).all(|k| {
            let s = at + 4 * k;
            s + 3 < b.len()
                && b[s] == b'\\'
                && b[s + 1] == b'x'
                && b[s + 2].is_ascii_hexdigit()
                && b[s + 3].is_ascii_hexdigit()
        }) {
            return Some(text[at..at + 16].to_string());
        }
    }
    None
}

/// The paths any host may hold: a path under one of these is a host's.
const GENERIC_HOST: &[&str] = &[
    "/Users/",
    "/home/",
    "/private/var/",
    "/var/folders/",
    "/tmp/",
    "~/",
    "C:\\Users",
];

/// The first path of `text` under one of `needles`, to the next whitespace.
fn path_under(text: &str, needles: &[&str]) -> Option<String> {
    for needle in needles {
        if let Some(at) = text.find(needle) {
            let end = text[at..]
                .find(char::is_whitespace)
                .map_or(text.len(), |e| at + e);
            return Some(text[at..end].to_string());
        }
    }
    None
}

/// A path on some host, or on this one (`host`). The strings of `console`, read from console
/// images, are held only to paths that identify this host: a generic root shared with the console
/// cannot identify a host leak (decision-29 point 1). Every other text is held to all paths.
fn host_path(text: &str, host: &[String], console: &[String]) -> Option<String> {
    let (generic, own): (Vec<&str>, Vec<&str>) = host.iter().map(String::as_str).partition(|p| {
        // These roots belong to consoles too. Specific scratch directories below them, including
        // macOS's /var/folders/..., still identify the host and stay in `own`.
        matches!(p.trim_end_matches('/'), "/tmp" | "/var" | "/var/tmp")
    });
    if let Some(hit) = path_under(text, &own) {
        return Some(hit);
    }
    path_under(text, GENERIC_HOST).or_else(|| path_under(text, &generic))?;
    // Only where a generic needle hits: the text with every console string, as it is written
    // plainly, escaped for HTML and quoted for JSON, taken out.
    let mut masked = text.to_string();
    let mut forms: Vec<String> = console
        .iter()
        .flat_map(|c| {
            let json = serde_json::to_string(c).unwrap_or_default();
            [c.clone(), esc(c), json.trim_matches('"').to_string()]
        })
        .filter(|f| !f.is_empty())
        .collect();
    forms.sort_by_key(|f| std::cmp::Reverse(f.len()));
    for f in forms {
        if masked.contains(&f) {
            masked = masked.replace(&f, " ");
        }
    }
    path_under(&masked, GENERIC_HOST).or_else(|| path_under(&masked, &generic))
}

/// A line of a raw capture: `HH:MM:SS.mmm <priority>`, as the console's log prints each.
fn raw_klog(text: &str) -> Option<String> {
    let b = text.as_bytes();
    let d = |i: usize| b.get(i).is_some_and(u8::is_ascii_digit);
    let is = |i: usize, c: u8| b.get(i) == Some(&c);
    for at in 0..b.len() {
        if !(d(at) && d(at + 1) && is(at + 2, b':') && d(at + 3) && d(at + 4) && is(at + 5, b':'))
            || !(d(at + 6)
                && d(at + 7)
                && is(at + 8, b'.')
                && d(at + 9)
                && d(at + 10)
                && d(at + 11))
        {
            continue;
        }
        let mut i = at + 12;
        while b.get(i).is_some_and(|c| *c == b' ' || *c == b'\t') {
            i += 1;
        }
        if !is(i, b'<') || !d(i + 1) {
            continue;
        }
        let mut j = i + 1;
        while d(j) {
            j += 1;
        }
        if is(j, b'>') {
            let end = text[at..].find('\n').map_or(text.len(), |e| at + e);
            return Some(text[at..end].to_string());
        }
    }
    None
}

/// A run of [`SHINGLE`] words of a FreeBSD page `forbidden` holds.
fn freebsd_text(text: &str, forbidden: &Forbidden) -> Option<String> {
    if forbidden.freebsd.is_empty() {
        return None;
    }
    let w = words(text);
    w.windows(SHINGLE)
        .find(|run| forbidden.freebsd.contains(*run))
        .map(|run| run.join(" "))
}

/// Everything in `files` ps4-abi decision-34 keeps off the site, at most one of each kind per file: Sony's
/// code (a listing's lines, Ghidra's C, instruction bytes), a host's path, a raw capture's line, and
/// FreeBSD's prose. ⚠ The headers under `include/` are exempt from the last only: they carry
/// FreeBSD's one-line descriptions, under its licence and attributed (ps4-abi decision-24).
/// [`reader::ARCHIVE`] is held by what it holds, each file at `<archive>:<path>` by its own path's
/// rules; an archive that does not unpack is a leak, never a file passed unread (ATL-18).
pub fn leaks(files: &BTreeMap<String, Vec<u8>>, forbidden: &Forbidden) -> Vec<Leak> {
    let mut out = Vec::new();
    for (path, bytes) in files {
        if path != reader::ARCHIVE {
            leaks_of(path, path, bytes, forbidden, &mut out);
            continue;
        }
        match crate::archive::read(bytes) {
            Ok(held) => {
                for (member, b) in &held {
                    leaks_of(&format!("{path}:{member}"), member, b, forbidden, &mut out);
                }
            }
            Err(why) => out.push(Leak {
                path: path.clone(),
                kind: UNREAD_ARCHIVE,
                excerpt: why,
            }),
        }
    }
    out
}

/// The leaks of one file, `bytes`, reported at `shown` and judged by `path`'s rules.
fn leaks_of(shown: &str, path: &str, bytes: &[u8], forbidden: &Forbidden, out: &mut Vec<Leak>) {
    let raw = String::from_utf8_lossy(bytes);
    let mut texts = vec![raw.to_string()];
    if path.ends_with(".html") {
        texts.push(visible(&raw));
    }
    let mut found: BTreeMap<&'static str, String> = BTreeMap::new();
    for text in &texts {
        let tokens: Vec<&str> = text.split_whitespace().collect();
        let checks: [(&'static str, Option<String>); 6] = [
            (DISASSEMBLY, disassembly(&tokens)),
            (GHIDRA_C, ghidra(text)),
            (INSTRUCTION_BYTES, instruction_bytes(&tokens, text)),
            (
                HOST_PATH,
                host_path(text, &forbidden.host, &forbidden.console),
            ),
            (RAW_KLOG, raw_klog(text)),
            (
                FREEBSD_TEXT,
                (!path.starts_with("include/"))
                    .then(|| freebsd_text(text, forbidden))
                    .flatten(),
            ),
        ];
        for (kind, hit) in checks {
            if let Some(excerpt) = hit {
                found.entry(kind).or_insert(excerpt);
            }
        }
    }
    for (kind, excerpt) in found {
        let excerpt: String = excerpt.chars().take(120).collect();
        out.push(Leak {
            path: shown.to_string(),
            kind,
            excerpt,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shared_decompiler_name_recognizer_covers_variables_parameters_and_stack_slots() {
        for name in [
            "uVar3",
            "iVar1",
            "pSVar2",
            "param_2",
            "local_28",
            "local_8",
            "paxStack_100",
            "unaff_RBX",
            "in_R8",
            "extraout_RAX",
        ] {
            assert_eq!(ghidra(name).as_deref(), Some(name));
        }
        // Controls: chosen names and strings resembling a pattern without its numbered tail.
        for name in [
            "result",
            "path",
            "state",
            "param_count",
            "local_state",
            "iVar",
            "my_Var1",
        ] {
            assert_eq!(ghidra(name), None, "{name}");
        }
    }

    #[test]
    fn a_template_is_filled_once_and_a_hole_is_an_error() {
        assert_eq!(
            Ok("a {{b}} c".to_string()),
            fill("a {{x}} c", &[("x", "{{b}}")])
        );
        assert!(fill("a {{y}}", &[("x", "1")]).is_err());
        assert!(fill("a {{y", &[("y", "1")]).is_err());
    }

    /// mandoc's `.In`, as it renders it: the function's own header links to the site's copy, and a
    /// header the site does not offer (one a carried FreeBSD section includes) keeps its name and
    /// loses its link. The control: without the resolution both lead to `in:`, nowhere.
    #[test]
    fn the_functions_header_is_linked_and_another_header_is_not() {
        let html = "<code class=\"In\">#include\n    &lt;<a class=\"In\" href=\"in:orbis/libkernel.h\">orbis/libkernel.h</a>&gt;</code>\n<code class=\"In\">&lt;<a class=\"In\" href=\"in:sys/stat.h\">sys/stat.h</a>&gt;</code>";
        assert_eq!(
            "<code class=\"In\">#include\n    &lt;<a class=\"In\" href=\"../include/orbis/libkernel.h\">orbis/libkernel.h</a>&gt;</code>\n<code class=\"In\">&lt;sys/stat.h&gt;</code>",
            resolve_includes(html, "orbis/libkernel.h", "../include/orbis/libkernel.h")
        );
        assert_eq!(2, html.matches("href=\"in:").count(), "control");
    }

    #[test]
    fn the_way_back_to_the_root_is_one_step_per_directory() {
        assert_eq!("", root_of("index.html"));
        assert_eq!("../", root_of("libkernel/sceKernelUsleep.html"));
    }

    /// ps4-abi decision-40: a carried section may be published, and the rest of its page still may not.
    #[test]
    fn a_carried_section_is_allowed_and_the_rest_of_its_page_is_not() {
        let carried = "one two three four five six seven eight nine ten";
        let rest = "alpha beta gamma delta epsilon zeta eta theta iota";
        let page = format!(".Sh DESCRIPTION\n{carried}\n.Sh HISTORY\n{rest}\n");
        let rendered = atlas_external::mdoc::render(&page).text(80).join("\n");
        let mut forbidden = Forbidden::new(Vec::new(), &[rendered]);
        let found = |text: &str, f: &Forbidden| {
            let mut files = BTreeMap::new();
            files.insert("libkernel/x.html".to_string(), text.as_bytes().to_vec());
            leaks(&files, f).len()
        };
        assert_eq!(
            1,
            found(carried, &forbidden),
            "control: before it is allowed"
        );
        forbidden.allow(&[format!(".Sh DESCRIPTION\n{carried}\n")]);
        assert_eq!(0, found(carried, &forbidden));
        assert_eq!(1, found(rest, &forbidden));
    }

    /// The origin below a carried section is allowed with it: FreeBSD's page goes on with a
    /// paragraph that opens as the origin does ("The"), and the words across the two are FreeBSD's
    /// too. The control: allowed with the next heading after it, as when the origin came first,
    /// those words leak.
    #[test]
    fn a_carried_section_is_allowed_with_the_origin_below_it() {
        let carried = "one two three four five six seven eight nine ten";
        let page = format!(".Sh ERRORS\n{carried}\n.Pp\nThe rest goes on past it\n");
        let rendered = atlas_external::mdoc::render(&page).text(80).join("\n");
        let published = format!("{carried}\nThe paragraph above is FreeBSD's, from its page.");
        let found = |allowed: String| {
            let mut forbidden = Forbidden::new(Vec::new(), std::slice::from_ref(&rendered));
            forbidden.allow(&[allowed]);
            let mut files = BTreeMap::new();
            files.insert(
                "libkernel/x.html".to_string(),
                published.as_bytes().to_vec(),
            );
            leaks(&files, &forbidden).len()
        };
        let origin = "The paragraph above is FreeBSD's, from its page.";
        assert_eq!(0, found(format!(".Sh ERRORS\n{carried}\n.Pp\n{origin}\n")));
        assert_eq!(
            1,
            found(format!(".Sh ERRORS\n{carried}\n.Sh SEE ALSO\n")),
            "control: the heading after it"
        );
    }

    #[test]
    fn visible_text_has_no_tags_and_reads_references() {
        assert_eq!(
            " a  &lt;  — x &y ",
            visible("<p>a <i>&amp;lt;</i> &#x2014; x &y</p>")
        );
    }
}
