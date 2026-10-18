// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The page [`reader::KERNEL_INTERFACES`] (ATL-88 stage 1): each platform's kernel summary, its
//! syscall numbers and its ioctl commands with the functions that reach them, its three files to
//! download, and, where there are two platforms, the numbers and the commands on both and on one
//! only. Every text through [`esc`].
//!
//! ⚠ A list of numbers is joined by ` · `, never by spaces alone: eight two-digit numbers in a row
//! read as instruction bytes to the leak filter ([`super::leaks`]).

use std::collections::{BTreeMap, BTreeSet};

use super::{esc, fill, link};
use crate::kernel_summary::{FunctionRef, ImageHow, ImageReach, NotReadSite, SiteRef, Summary};
use crate::reader;

const KERNEL: &str = include_str!("kernel.html");

/// One platform as the page shows it: its target, its summary, and the page of each function the
/// site has one for and the name it is declared under there, by (library, NID).
pub struct Platform<'a> {
    pub target: crate::platform::Target,
    pub summary: &'a Summary,
    pub pages: &'a BTreeMap<(String, String), (String, String)>,
}

/// The anchor of number `nr` in `platform`'s section: `ps5-nr-54`.
pub fn nr_anchor(platform: &str, nr: u64) -> String {
    format!("{platform}-nr-{nr}")
}

/// The anchor of `command` in `platform`'s section: `ps5-ioctl-0xc0084401`.
pub fn ioctl_anchor(platform: &str, command: &str) -> String {
    format!("{platform}-ioctl-{command}")
}

/// A function's cell: linked to its page where the site has one, under the name it is declared by
/// there (names/' or, declared from its measurement alone, ps4libdoc's); else its name alone where
/// names/ names it; else its NID in `<code>`.
fn function(root: &str, p: &Platform, f: &FunctionRef) -> String {
    let lib = esc(&f.library);
    match (&f.name, p.pages.get(&(f.library.clone(), f.nid.clone()))) {
        (_, Some((url, declared))) => format!(
            "{} <span class=\"faint\">{lib}</span>",
            link(root, url, declared)
        ),
        (Some(name), None) => format!("{} <span class=\"faint\">{lib}</span>", esc(name)),
        (None, _) => format!(
            "<code>{}</code> <span class=\"faint\">{lib}</span>",
            esc(&f.nid)
        ),
    }
}

/// An image's cell (ATL-88 stage 2): the image and how it reaches the number, the NID it reaches it
/// through and the image exporting that stub, and a conflict said.
fn image(r: &ImageReach) -> String {
    let mut out = format!(
        "{} <span class=\"faint\">{}</span>",
        esc(&r.image),
        esc(r.how.word())
    );
    match (&r.via, &r.from, r.how) {
        (Some(via), Some(from), ImageHow::ImportStub) => out.push_str(&format!(
            " <code>{}</code> <span class=\"faint\">of {}</span>",
            esc(via),
            esc(from)
        )),
        (Some(via), _, _) => out.push_str(&format!(" <code>{}</code>", esc(via))),
        _ => {}
    }
    if r.conflict {
        out.push_str(" <span class=\"faint\">· stubbed with another number too</span>");
    }
    out
}

/// One platform's section: its counts, its downloads, its numbers' table and its commands'.
fn section(root: &str, p: &Platform) -> String {
    let s = p.summary;
    let platform = s.platform.as_str();
    let mut out = format!(
        "<section class=\"platform\" id=\"{}\">\n<h2 class=\"platform\">{} · firmware {}</h2>\n",
        esc(platform),
        esc(p.target.os),
        esc(&s.firmware)
    );
    let scanned = s
        .images_scanned
        .map_or_else(String::new, |n| format!(", {n} images' kernel records"));
    out.push_str(&format!(
        "<p class=\"lede\">{} library files read{scanned}: {} syscall numbers, {} ioctl commands.</p>\n<ul class=\"plain\">\n",
        s.libraries.len(),
        s.syscalls.len(),
        s.ioctls.len()
    ));
    for file in [
        crate::kernel_summary::JSON_FILE,
        crate::kernel_summary::SYSCALLS_CSV,
        crate::kernel_summary::IOCTLS_CSV,
        crate::kernel_summary::DEVICES_CSV,
        crate::kernel_summary::SYSCTLS_CSV,
        crate::kernel_summary::NOT_READ_CSV,
    ] {
        let url = reader::header_url(&p.target.header(file));
        out.push_str(&format!("<li>{}</li>\n", link(root, &url, &url)));
    }
    out.push_str("</ul>\n");
    out.push_str(&format!("<h3>{} · numbers</h3>\n", esc(p.target.os)));
    if s.syscalls.is_empty() {
        out.push_str("<p class=\"faint\">none</p>\n");
    } else {
        let with_images = s.images_scanned.is_some();
        out.push_str(if with_images {
            "<div class=\"table-wrap\"><table class=\"rows\">\n<thead><tr><th>nr</th><th>reached by</th><th>how</th><th>in images</th></tr></thead>\n<tbody>\n"
        } else {
            "<div class=\"table-wrap\"><table class=\"rows\">\n<thead><tr><th>nr</th><th>reached by</th><th>how</th></tr></thead>\n<tbody>\n"
        });
        for r in &s.syscalls {
            let (by, how): (Vec<String>, Vec<String>) = r
                .reached_by
                .iter()
                .map(|x| {
                    let how: Vec<&str> = x.how.iter().map(|h| h.word()).collect();
                    (function(root, p, &x.function), esc(&how.join(", ")))
                })
                .unzip();
            let images = if with_images {
                let cells: Vec<String> = r.images.iter().map(image).collect();
                format!("<td class=\"name\">{}</td>", cells.join("<br>"))
            } else {
                String::new()
            };
            out.push_str(&format!(
                "<tr id=\"{}\"><td class=\"num\">{}</td><td class=\"name\">{}</td><td>{}</td>{images}</tr>\n",
                esc(&nr_anchor(platform, r.nr)),
                r.nr,
                by.join("<br>"),
                how.join("<br>")
            ));
        }
        out.push_str("</tbody>\n</table></div>\n");
    }
    out.push_str(&format!("<h3>{} · ioctl commands</h3>\n", esc(p.target.os)));
    if s.ioctls.is_empty() {
        out.push_str("<p class=\"faint\">none</p>\n");
    } else {
        let with_images = s.images_scanned.is_some();
        out.push_str(if with_images {
            "<div class=\"table-wrap\"><table class=\"rows\">\n<thead><tr><th>command</th><th>direction</th><th>size</th><th>group</th><th>number</th><th>used by</th><th>argument, offset, bits</th><th>fd opened from</th><th>given in images</th></tr></thead>\n<tbody>\n"
        } else {
            "<div class=\"table-wrap\"><table class=\"rows\">\n<thead><tr><th>command</th><th>direction</th><th>size</th><th>group</th><th>number</th><th>used by</th><th>argument, offset, bits</th></tr></thead>\n<tbody>\n"
        });
        for r in &s.ioctls {
            let group = match r.group_char {
                Some(c) => format!("{} '{}'", r.group, c),
                None => r.group.clone(),
            };
            let (by, at): (Vec<String>, Vec<String>) = r
                .uses
                .iter()
                .map(|u| {
                    let bits = u
                        .bits
                        .map_or_else(|| "bits not known".into(), |b| format!("{b} bits"));
                    (
                        function(root, p, &u.function),
                        esc(&format!(
                            "argument {}, offset {}, {bits}",
                            u.position, u.offset
                        )),
                    )
                })
                .unzip();
            let images = if with_images {
                let paths: Vec<String> = r
                    .devices
                    .iter()
                    .map(|d| format!("<code>{}</code>", esc(d)))
                    .collect();
                let sites: Vec<String> = r.images.iter().map(site_ref).collect();
                format!(
                    "<td class=\"name\">{}</td><td class=\"name\">{}</td>",
                    paths.join("<br>"),
                    sites.join("<br>")
                )
            } else {
                String::new()
            };
            out.push_str(&format!(
                "<tr id=\"{}\"><td class=\"name\"><code>{}</code></td><td>{}</td><td class=\"num\">{}</td><td>{}</td><td class=\"num\">{}</td><td class=\"name\">{}</td><td>{}</td>{images}</tr>\n",
                esc(&ioctl_anchor(platform, &r.command)),
                esc(&r.command),
                esc(&r.direction),
                r.size,
                esc(&group),
                r.number,
                by.join("<br>"),
                at.join("<br>")
            ));
        }
        out.push_str("</tbody>\n</table></div>\n");
    }
    if s.images_scanned.is_some() {
        out.push_str(&stage_3(p));
    }
    out.push_str("</section>\n");
    out
}

/// The anchor of device `path` in `platform`'s section: `ps5-device-/dev/x`, a byte of the path
/// other than a letter, a digit, `/`, `.`, `-` or `_` written `~` and two hex digits, so the anchor
/// is one in a URL as it is.
pub fn device_anchor(platform: &str, path: &str) -> String {
    let mut out = format!("{platform}-device-");
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || b"/.-_".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("~{b:02x}"));
        }
    }
    out
}

/// A function of an image (ATL-88 stage 3): its name where names/ names it, else its first NID,
/// else its start; and the image.
fn site_ref(f: &SiteRef) -> String {
    let what = match (&f.name, f.nids.first()) {
        (Some(n), _) => esc(n),
        (None, Some(nid)) => format!("<code>{}</code>", esc(nid)),
        (None, None) => format!("<code>{}</code>", esc(&f.function)),
    };
    format!("{what} <span class=\"faint\">{}</span>", esc(&f.image))
}

/// A table of `head` and `rows` (each a row's cells, already escaped), or `none`.
fn table(head: &[&str], rows: Vec<(Option<String>, Vec<String>)>) -> String {
    if rows.is_empty() {
        return "<p class=\"faint\">none</p>\n".into();
    }
    let mut out = String::from("<div class=\"table-wrap\"><table class=\"rows\">\n<thead><tr>");
    for h in head {
        out.push_str(&format!("<th>{}</th>", esc(h)));
    }
    out.push_str("</tr></thead>\n<tbody>\n");
    for (id, cells) in rows {
        let id = id.map_or_else(String::new, |i| format!(" id=\"{}\"", esc(&i)));
        out.push_str(&format!("<tr{id}>"));
        for c in cells {
            out.push_str(&format!("<td class=\"name\">{c}</td>"));
        }
        out.push_str("</tr>\n");
    }
    out.push_str("</tbody>\n</table></div>\n");
    out
}

/// The sites not read (ATL-97), one row each: the image, the function holding the site (its name,
/// else its first NID, else its start; `no function`), the site, the callee (`inline syscall` for a
/// syscall) and the reason with what it is about or its limit. `os` is escaped.
fn not_read_sites(os: &str, sites: &[NotReadSite]) -> String {
    let mut out = format!("<h3>{os} · sites not read ({})</h3>\n", sites.len());
    let rows = sites
        .iter()
        .map(|r| {
            let function = match (&r.name, r.nids.first(), &r.function) {
                (Some(n), _, _) => esc(n),
                (None, Some(nid), _) => format!("<code>{}</code>", esc(nid)),
                (None, None, Some(f)) => format!("<code>{}</code>", esc(f)),
                (None, None, None) => "<span class=\"faint\">no function</span>".to_string(),
            };
            let callee = match &r.callee {
                Some(c) => esc(&c.name),
                None => "<span class=\"faint\">inline syscall</span>".to_string(),
            };
            let mut reason = esc(&r.reason);
            if let Some(a) = &r.about {
                reason.push_str(&format!(
                    " <span class=\"faint\">at</span> <code>{}</code>",
                    esc(a)
                ));
            }
            if let Some(l) = r.limit {
                reason.push_str(&format!(" <span class=\"faint\">limit {l}</span>"));
            }
            (
                None,
                vec![
                    esc(&r.image),
                    function,
                    format!("<code>{}</code>", esc(&r.at)),
                    callee,
                    reason,
                ],
            )
        })
        .collect();
    out.push_str(&table(
        &["image", "function", "site", "callee", "reason"],
        rows,
    ));
    out
}

fn functions(list: &[SiteRef]) -> String {
    list.iter().map(site_ref).collect::<Vec<_>>().join("<br>")
}

/// A platform's stage 3 tables (ATL-88 stage 3): devices, sysctls, mmaps, named objects, and what
/// is not read.
fn stage_3(p: &Platform) -> String {
    let s = p.summary;
    let (platform, os) = (s.platform.as_str(), esc(p.target.os));
    let mut out = format!("<h3>{os} · devices</h3>\n");
    out.push_str(&table(
        &[
            "path",
            "opened",
            "by",
            "flags",
            "sites",
            "functions",
            "images",
        ],
        s.devices
            .iter()
            .map(|d| {
                (
                    Some(device_anchor(platform, &d.path)),
                    vec![
                        format!("<code>{}</code>", esc(&d.path)),
                        if d.opened {
                            "opened"
                        } else {
                            "not seen opened"
                        }
                        .into(),
                        esc(&d.via.join(", ")),
                        esc(&d.flags.join(" · ")),
                        d.sites.to_string(),
                        functions(&d.functions),
                        esc(&d.images.join(", ")),
                    ],
                )
            })
            .collect(),
    ));
    let (mibs, names) = s
        .sysctls
        .as_ref()
        .map_or((&[][..], &[][..]), |x| (&x.mibs[..], &x.names[..]));
    out.push_str(&format!("<h3>{os} · sysctl MIBs</h3>\n"));
    out.push_str(&table(
        &["MIB", "sites", "functions"],
        mibs.iter()
            .map(|r| {
                let mib: Vec<String> = r.mib.iter().map(u64::to_string).collect();
                (
                    None,
                    vec![
                        format!("<code>{}</code>", esc(&mib.join("."))),
                        r.sites.to_string(),
                        functions(&r.functions),
                    ],
                )
            })
            .collect(),
    ));
    out.push_str(&format!("<h3>{os} · sysctl names</h3>\n"));
    out.push_str(&table(
        &["name", "by", "sites", "functions"],
        names
            .iter()
            .map(|r| {
                (
                    None,
                    vec![
                        format!("<code>{}</code>", esc(&r.name)),
                        esc(&r.via.join(", ")),
                        r.sites.to_string(),
                        functions(&r.functions),
                    ],
                )
            })
            .collect(),
    ));
    out.push_str(&format!("<h3>{os} · mmap and mprotect</h3>\n"));
    let one = |v: &Option<String>| {
        v.as_ref().map_or_else(
            || "not one value".into(),
            |v| format!("<code>{}</code>", esc(v)),
        )
    };
    out.push_str(&table(
        &["function", "prot", "flags", "sites", "functions"],
        s.mmaps
            .iter()
            .map(|r| {
                (
                    None,
                    vec![
                        esc(&r.callee),
                        one(&r.prot),
                        if r.callee == "mmap" {
                            one(&r.flags)
                        } else {
                            String::new()
                        },
                        r.sites.to_string(),
                        functions(&r.functions),
                    ],
                )
            })
            .collect(),
    ));
    out.push_str(&format!("<h3>{os} · named objects</h3>\n"));
    out.push_str(&table(
        &["name", "given to", "argument", "sites", "functions"],
        s.named
            .iter()
            .map(|r| {
                let position = match r.declared {
                    Some(false) => format!("{} (parameters not declared)", r.position),
                    _ => r.position.to_string(),
                };
                (
                    None,
                    vec![
                        format!("<code>{}</code>", esc(&r.name)),
                        esc(&r.callee),
                        esc(&position),
                        r.sites.to_string(),
                        functions(&r.functions),
                    ],
                )
            })
            .collect(),
    ));
    out.push_str(&format!("<h3>{os} · not read</h3>\n"));
    match &s.not_read {
        None => out.push_str("<p class=\"faint\">none</p>\n"),
        Some(n) => {
            let counts = |m: &BTreeMap<String, u64>| {
                if m.is_empty() {
                    return "none".to_string();
                }
                m.iter()
                    .map(|(r, c)| format!("{} {c}", esc(r)))
                    .collect::<Vec<_>>()
                    .join(" · ")
            };
            out.push_str(&format!(
                "<ul class=\"plain\">\n<li>sites of watched calls not read: {}</li>\n<li>arguments not established: {}</li>\n<li>inline syscalls not read: {}</li>\n<li>syscall numbers not established: {}</li>\n</ul>\n",
                counts(&n.calls),
                counts(&n.positions),
                counts(&n.syscalls),
                counts(&n.numbers)
            ));
        }
    }
    out.push_str(&not_read_sites(&os, &s.not_read_sites));
    out
}

/// `items`, each linked to its row in the section of `platform`, joined by ` · `; `none` where
/// there is none.
fn listed(root: &str, items: &[(String, String)]) -> String {
    if items.is_empty() {
        return "<p class=\"faint\">none</p>\n".into();
    }
    let links: Vec<String> = items
        .iter()
        .map(|(text, anchor)| {
            format!(
                "<a href=\"{}{}#{}\">{}</a>",
                esc(root),
                esc(reader::KERNEL_INTERFACES),
                esc(anchor),
                esc(text)
            )
        })
        .collect();
    format!("<p class=\"kernel-list\">{}</p>\n", links.join(" · "))
}

/// The comparison of two platforms: the numbers and the commands on both, and on each alone.
fn comparison(root: &str, a: &Platform, b: &Platform) -> String {
    let (sa, sb) = (a.summary, b.summary);
    let (na, nb) = (sa.numbers(), sb.numbers());
    let (ca, cb) = (sa.commands(), sb.commands());
    let numbers = |set: BTreeSet<u64>, platform: &str| -> Vec<(String, String)> {
        set.into_iter()
            .map(|n| (n.to_string(), nr_anchor(platform, n)))
            .collect()
    };
    let commands = |set: BTreeSet<String>, platform: &str| -> Vec<(String, String)> {
        set.into_iter()
            .map(|c| (c.clone(), ioctl_anchor(platform, &c)))
            .collect()
    };
    let (pa, pb) = (sa.platform.as_str(), sb.platform.as_str());
    let (oa, ob) = (esc(a.target.os), esc(b.target.os));
    let both_n: BTreeSet<u64> = na.intersection(&nb).copied().collect();
    let both_c: BTreeSet<String> = ca.intersection(&cb).cloned().collect();
    let mut out = String::from(
        "<section class=\"platform\" id=\"compared\">\n<h2 class=\"platform\">Compared</h2>\n",
    );
    out.push_str(&format!(
        "<h3 id=\"numbers-on-both\">Numbers on both ({})</h3>\n{}",
        both_n.len(),
        listed(root, &numbers(both_n.clone(), pa))
    ));
    let only_a: BTreeSet<u64> = na.difference(&nb).copied().collect();
    out.push_str(&format!(
        "<h3 id=\"numbers-only-{pa}\">Numbers only on {oa} ({})</h3>\n{}",
        only_a.len(),
        listed(root, &numbers(only_a, pa))
    ));
    let only_b: BTreeSet<u64> = nb.difference(&na).copied().collect();
    out.push_str(&format!(
        "<h3 id=\"numbers-only-{pb}\">Numbers only on {ob} ({})</h3>\n{}",
        only_b.len(),
        listed(root, &numbers(only_b, pb))
    ));
    out.push_str(&format!(
        "<h3 id=\"commands-on-both\">Commands on both ({})</h3>\n{}",
        both_c.len(),
        listed(root, &commands(both_c.clone(), pa))
    ));
    let only_a: BTreeSet<String> = ca.difference(&cb).cloned().collect();
    out.push_str(&format!(
        "<h3 id=\"commands-only-{pa}\">Commands only on {oa} ({})</h3>\n{}",
        only_a.len(),
        listed(root, &commands(only_a, pa))
    ));
    let only_b: BTreeSet<String> = cb.difference(&ca).cloned().collect();
    out.push_str(&format!(
        "<h3 id=\"commands-only-{pb}\">Commands only on {ob} ({})</h3>\n{}",
        only_b.len(),
        listed(root, &commands(only_b, pb))
    ));
    let both_stage_3 = sa.images_scanned.is_some() && sb.images_scanned.is_some();
    if both_stage_3 {
        let paths = |s: &Summary| -> BTreeSet<String> {
            s.devices
                .iter()
                .filter(|d| d.opened)
                .map(|d| d.path.clone())
                .collect()
        };
        let sysctls = |s: &Summary| -> BTreeSet<String> {
            s.sysctls
                .iter()
                .flat_map(|x| {
                    x.mibs
                        .iter()
                        .map(|r| {
                            r.mib
                                .iter()
                                .map(u64::to_string)
                                .collect::<Vec<_>>()
                                .join(".")
                        })
                        .chain(x.names.iter().map(|r| r.name.clone()))
                })
                .collect()
        };
        let named =
            |s: &Summary| -> BTreeSet<String> { s.named.iter().map(|r| r.name.clone()).collect() };
        let plain = |set: BTreeSet<String>| -> String {
            if set.is_empty() {
                return "<p class=\"faint\">none</p>\n".into();
            }
            let items: Vec<String> = set
                .iter()
                .map(|t| format!("<code>{}</code>", esc(t)))
                .collect();
            format!("<p class=\"kernel-list\">{}</p>\n", items.join(" · "))
        };
        let devices = |set: BTreeSet<String>, platform: &str| -> Vec<(String, String)> {
            set.into_iter()
                .map(|d| (d.clone(), device_anchor(platform, &d)))
                .collect()
        };
        for (what, id, ga, gb, linked) in [
            ("Devices opened", "devices", paths(sa), paths(sb), true),
            ("Sysctls", "sysctls", sysctls(sa), sysctls(sb), false),
            ("Named objects", "named", named(sa), named(sb), false),
        ] {
            let both: BTreeSet<String> = ga.intersection(&gb).cloned().collect();
            let only_a: BTreeSet<String> = ga.difference(&gb).cloned().collect();
            let only_b: BTreeSet<String> = gb.difference(&ga).cloned().collect();
            let show = |set: BTreeSet<String>, platform: &str| {
                if linked {
                    listed(root, &devices(set, platform))
                } else {
                    plain(set)
                }
            };
            out.push_str(&format!(
                "<h3 id=\"{id}-on-both\">{what} on both ({})</h3>\n{}",
                both.len(),
                show(both.clone(), pa)
            ));
            out.push_str(&format!(
                "<h3 id=\"{id}-only-{pa}\">{what} only on {oa} ({})</h3>\n{}",
                only_a.len(),
                show(only_a, pa)
            ));
            out.push_str(&format!(
                "<h3 id=\"{id}-only-{pb}\">{what} only on {ob} ({})</h3>\n{}",
                only_b.len(),
                show(only_b, pb)
            ));
        }
    }
    out.push_str("</section>\n");
    out
}

/// The page's main part over `platforms`, PS4's first: a section per platform, then, where there
/// are two, the comparison. `root` is the way back to the site's root.
pub fn page(platforms: &[Platform], root: &str) -> Result<String, String> {
    if platforms.is_empty() {
        return Err("no platform's kernel summary".into());
    }
    let mut sections: String = platforms.iter().map(|p| section(root, p)).collect();
    if let [a, b] = platforms {
        sections.push_str(&comparison(root, a, b));
    }
    fill(KERNEL, &[("root", root), ("sections", &sections)])
}
