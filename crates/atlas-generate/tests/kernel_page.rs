// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-88 stage 1 (K1d): the site's page of kernel interfaces over hand-written summaries
//! (invented NIDs, names and numbers): a section per platform, the comparison where there are two,
//! a function linked to its page where the site has one, every text escaped, the same twice; each
//! check with its control.

use std::collections::BTreeMap;

use atlas_generate::kernel_summary::{summary, Summary};
use atlas_generate::platform::{ORBIS, PROSPERO};
use atlas_generate::site::kernel_page::{page, Platform};
use serde_json::{json, Value};

const A: &str = "AAAAAAAAAAA";
const B: &str = "BBBBBBBBBBB";

/// A summary of `platform` whose function A reaches each of `nrs` and uses each of `commands`,
/// named `name` where one is given.
fn of(platform: &str, nrs: &[u64], commands: &[&str], name: Option<&str>) -> Summary {
    let syscalls: Vec<_> = nrs.iter().map(|n| json!({ "nr": n })).collect();
    let fields: Vec<_> = commands
        .iter()
        .map(|c| json!({"position": 1, "offset": 0, "bits": 32, "command": c}))
        .collect();
    let files = [(
        "libSceTiny".to_string(),
        json!({"functions": {A: {"syscalls": syscalls, "ioctl_fields": {"fields": fields}},
                             B: {"syscall_stub": {"nr": 601}}}}),
    )];
    let names = name
        .map(|n| BTreeMap::from([(A.to_string(), n.to_string())]))
        .unwrap_or_default();
    summary(platform, "7.00", &files, &[], &names)
}

fn render(summaries: &[&Summary], pages: &BTreeMap<(String, String), (String, String)>) -> String {
    let platforms: Vec<Platform> = summaries
        .iter()
        .map(|s| Platform {
            target: if s.platform == "ps4" { ORBIS } else { PROSPERO },
            summary: s,
            pages,
        })
        .collect();
    page(&platforms, "").unwrap_or_else(|e| panic!("{e}"))
}

/// The text of the `<h3>` whose id is `id` up to the next heading.
fn under<'p>(page: &'p str, id: &str) -> &'p str {
    let at = page
        .find(&format!("id=\"{id}\""))
        .unwrap_or_else(|| panic!("no {id}"));
    let rest = &page[at..];
    let end = rest[1..].find("<h3").map_or(rest.len(), |e| e + 1);
    &rest[..end]
}

#[test]
fn each_platform_has_its_section() {
    let (ps4, ps5) = (
        of("ps4", &[54], &["0xc0084401"], None),
        of("ps5", &[54], &[], None),
    );
    let none = BTreeMap::new();
    let both = render(&[&ps4, &ps5], &none);
    assert!(
        both.contains("<section class=\"platform\" id=\"ps4\">"),
        "{both}"
    );
    assert!(both.contains("<section class=\"platform\" id=\"ps5\">"));
    assert!(
        both.find("id=\"ps4\"") < both.find("id=\"ps5\""),
        "PS4's first"
    );
    assert!(both.contains("id=\"ps4-nr-54\"") && both.contains("id=\"ps5-nr-54\""));
    assert!(both.contains("id=\"ps4-ioctl-0xc0084401\""));
    assert!(both.contains("href=\"include/orbis/kernel-interfaces.json\""));
    assert!(both.contains("href=\"include/prospero/kernel-ioctls.csv\""));
    assert!(both.contains("id=\"compared\""));
    // Control: one summary, no comparison.
    let one = render(&[&ps5], &none);
    assert!(one.contains("id=\"ps5\"") && !one.contains("id=\"ps4\""));
    assert!(!one.contains("id=\"compared\""));
}

#[test]
fn a_number_on_both_is_listed_once_under_on_both() {
    let (ps4, ps5) = (
        of("ps4", &[54, 677], &["0xc0084401"], None),
        of("ps5", &[54, 701], &["0xc0084401", "0x8004ae21"], None),
    );
    let p = render(&[&ps4, &ps5], &BTreeMap::new());
    let both = under(&p, "numbers-on-both");
    assert_eq!(both.matches(">54<").count(), 1, "{both}");
    assert!(both.contains(">601<"), "the stub on both");
    assert!(!both.contains(">677<") && !both.contains(">701<"));
    // Control: a number on one side only lands under only-on.
    assert!(under(&p, "numbers-only-ps4").contains(">677<"));
    assert!(under(&p, "numbers-only-ps5").contains(">701<"));
    assert!(!under(&p, "numbers-only-ps5").contains(">54<"));
    assert!(under(&p, "commands-on-both").contains(">0xc0084401<"));
    assert!(under(&p, "commands-only-ps5").contains(">0x8004ae21<"));
    assert!(under(&p, "commands-only-ps4").contains("none"));
}

#[test]
fn a_named_function_links_to_its_page() {
    let s = of("ps5", &[54], &[], Some("sceTinyIoctl"));
    let pages = BTreeMap::from([(
        ("libSceTiny".to_string(), A.to_string()),
        (
            "libSceTiny/sceTinyIoctl.html".to_string(),
            "sceTinyIoctl".to_string(),
        ),
    )]);
    let p = render(&[&s], &pages);
    assert!(
        p.contains("<a href=\"libSceTiny/sceTinyIoctl.html\">sceTinyIoctl</a>"),
        "{p}"
    );
    // Control: a function with no page shows its NID, no link.
    assert!(p.contains(&format!("<code>{B}</code>")));
    assert!(!p.contains(&format!("<code>{A}</code>")));
    // Named without a page: the name alone.
    let p = render(&[&s], &BTreeMap::new());
    assert!(p.contains("sceTinyIoctl") && !p.contains("sceTinyIoctl.html"));
    // Not named by names/ but declared on the site (from its measurement alone): its page, under
    // the name it is declared by there.
    let p = render(&[&of("ps5", &[54], &[], None)], &pages);
    assert!(p.contains("<a href=\"libSceTiny/sceTinyIoctl.html\">sceTinyIoctl</a>"));
}

#[test]
fn text_is_escaped() {
    let s = of("ps5", &[54], &[], Some("a<b&c"));
    let p = render(&[&s], &BTreeMap::new());
    assert!(p.contains("a&lt;b&amp;c"), "{p}");
    // Control: the raw text is nowhere.
    assert!(!p.contains("a<b&c"));
}

#[test]
fn the_page_is_the_same_twice() {
    let (ps4, ps5) = (
        of("ps4", &[54, 20], &["0xc0084401"], Some("sceTinyIoctl")),
        of("ps5", &[54], &[], None),
    );
    let none = BTreeMap::new();
    assert_eq!(render(&[&ps4, &ps5], &none), render(&[&ps4, &ps5], &none));
}

/// The leak filter reads eight two-digit hex tokens in a row as instruction bytes: a list of
/// numbers is joined so that it never reads as one.
#[test]
fn a_list_of_small_numbers_is_no_leak() {
    let nrs: Vec<u64> = (10..40).collect();
    let (ps4, ps5) = (of("ps4", &nrs, &[], None), of("ps5", &nrs, &[], None));
    let p = render(&[&ps4, &ps5], &BTreeMap::new());
    let files = BTreeMap::from([("kernel-interfaces.html".to_string(), p.into_bytes())]);
    let found = atlas_generate::site::leaks(&files, &Default::default());
    assert!(
        found.is_empty(),
        "{:?}",
        found.iter().map(|l| &l.excerpt).collect::<Vec<_>>()
    );
    // Control: the same numbers joined by spaces alone read as bytes.
    let spaced: Vec<String> = nrs.iter().map(u64::to_string).collect();
    let files = BTreeMap::from([("x.html".to_string(), spaced.join(" ").into_bytes())]);
    assert!(!atlas_generate::site::leaks(&files, &Default::default()).is_empty());
}

/// ATL-88 stage 2: where the summary read images' kernel records, each number's row names the
/// images that reach it, how, through which NID and of which image. The control: a summary with no
/// kernel record has no such column.
#[test]
fn a_number_lists_the_images_that_reach_it() {
    let kernel = |image: &str, stubs: Value, imports: Value| {
        json!({"image": image, "stubs": {"found": stubs}, "stub_calls": {"functions": [], "not_read": []},
               "imports": {"found": imports}})
    };
    let files = [
        (
            "libkernel".to_string(),
            json!({"image": {"name": "libkernel.sprx"}, "functions": {},
                   "kernel": kernel("libkernel.sprx", json!([{"address": "0x10", "nids": [B], "nr": 54}]), json!([]))}),
        ),
        (
            "libSceTiny".to_string(),
            json!({"image": {"name": "libSceTiny.sprx"}, "functions": {},
                   "kernel": kernel("libSceTiny.sprx", json!([]), json!([{"nid": B, "call": 1, "tail": 0, "indirect": 0, "ref": 0}]))}),
        ),
    ];
    let s = summary("ps5", "7.00", &files, &[], &BTreeMap::new());
    let page = render(&[&s], &BTreeMap::new());
    assert!(page.contains("<th>in images</th>"), "{page}");
    assert!(page.contains("2 images' kernel records"), "{page}");
    let row = &page[page.find("id=\"ps5-nr-54\"").expect("the row")..];
    let row = &row[..row.find("</tr>").expect("its end")];
    assert!(
        row.contains(&format!(
            "libSceTiny.sprx <span class=\"faint\">import_stub</span> <code>{B}</code> <span class=\"faint\">of libkernel.sprx</span>"
        )),
        "{row}"
    );
    assert!(
        row.contains("libkernel.sprx <span class=\"faint\">stub</span>"),
        "{row}"
    );
    // The control.
    let page = render(&[&of("ps5", &[54], &[], None)], &BTreeMap::new());
    assert!(!page.contains("in images"), "{page}");
}

// --- ATL-88 stage 3 (K3k): the stage 3 tables of the page --------------------------------------

/// A summary of `platform` over one image's kernel record that opens each of `paths`, gives an
/// ioctl on the first's fd, names a sysctl and a semaphore, and refuses one site.
fn stage_3(platform: &str, paths: &[&str], sysctl: &str) -> Summary {
    let callee = |name: &str| json!({"name": name, "nid": atlas_shared::nid(name)});
    let string_at = |p: u64, t: &str| {
        json!({"position": p, "reading": "string",
               "values": [{"string": t, "address": "0x8000", "paths": 1}], "not_established": []})
    };
    let mut found: Vec<Value> = paths
        .iter()
        .enumerate()
        .map(|(i, p)| {
            json!({"at": format!("{:#x}", 0x2010 + i), "class": "call", "function": "0x2000",
                   "nids": [A], "callee": callee("open"), "paths": 1,
                   "arguments": [string_at(0, p)]})
        })
        .collect();
    found.push(json!({"at": "0x2100", "class": "call", "function": "0x2000", "nids": [A],
        "callee": callee("ioctl"), "paths": 1, "arguments": [
            {"position": 0, "reading": "from-call",
             "values": [{"from_call": {"at": "0x2010", "nid": atlas_shared::nid("open")}, "paths": 1}],
             "not_established": []},
            {"position": 1, "reading": "ioctl-command",
             "values": [{"value": "0xc0084401", "bits": 32, "paths": 1}], "not_established": []}]}));
    found.push(
        json!({"at": "0x2200", "class": "call", "function": "0x2000", "nids": [A],
        "callee": callee("sysctlbyname"), "paths": 1, "arguments": [string_at(0, sysctl)]}),
    );
    found.push(
        json!({"at": "0x2300", "class": "call", "function": "0x2000", "nids": [A],
        "callee": callee("sem_open"), "paths": 1, "arguments": [string_at(0, "/tinysem")]}),
    );
    let record = json!({
        "image": "libSceTiny.sprx", "sha256": "0".repeat(64),
        "stubs": {"found": []}, "stub_calls": {"functions": [], "not_read": []},
        "imports": {"found": []},
        "calls": {"found": found, "not_read": [
            {"at": "0x4100", "function": "0x4000", "nids": [A], "callee": callee("open"),
             "reason": "too-many-states", "limit": 512}]},
        "syscalls": {"found": [], "not_read": [
            {"at": "0x5010", "function": "0x5000", "reason": "indirect-jump", "about": "0x5008"}]},
        "strings": {"prefixes": ["/dev/"], "found": [
            {"address": "0x8040", "text": "/dev/tinyheld", "refs": []}]},
    });
    summary(platform, "7.00", &[], &[record], &BTreeMap::new())
}

#[test]
fn a_platform_lists_its_devices_sysctls_and_named_objects() {
    let s = stage_3("ps5", &["/dev/tinydev0"], "kern.tinyname");
    let p = render(&[&s], &BTreeMap::new());
    for heading in [
        "devices",
        "sysctl MIBs",
        "sysctl names",
        "mmap and mprotect",
        "named objects",
        "not read",
    ] {
        assert!(
            p.contains(&format!("<h3>PS5 · {heading}</h3>")),
            "{heading}: {p}"
        );
    }
    assert!(p.contains("id=\"ps5-device-/dev/tinydev0\""), "{p}");
    assert!(p.contains("<code>/dev/tinyheld</code></td><td class=\"name\">not seen opened"));
    assert!(p.contains("<code>kern.tinyname</code>"));
    assert!(p.contains("<code>/tinysem</code>"));
    assert!(p.contains("too-many-states 1"));
    // Each site not read, listed (ATL-97): its image, function, site, callee and reason.
    assert!(p.contains("<h3>PS5 · sites not read (2)</h3>"), "{p}");
    let list = &p[p.find("sites not read (2)").unwrap()..];
    assert!(list.contains("<td class=\"name\">libSceTiny.sprx</td><td class=\"name\"><code>AAAAAAAAAAA</code></td><td class=\"name\"><code>0x4100</code></td><td class=\"name\">open</td><td class=\"name\">too-many-states <span class=\"faint\">limit 512</span></td>"), "{list}");
    assert!(list.contains("<code>0x5000</code></td><td class=\"name\"><code>0x5010</code></td><td class=\"name\"><span class=\"faint\">inline syscall</span></td><td class=\"name\">indirect-jump <span class=\"faint\">at</span> <code>0x5008</code>"), "{list}");
    // The ioctl's fd was opened from the first path.
    let row = &p[p.find("id=\"ps5-ioctl-0xc0084401\"").expect("the command")..];
    let row = &row[..row.find("</tr>").expect("its row")];
    assert!(row.contains("<code>/dev/tinydev0</code>"), "{row}");
    // The control: a summary that read no kernel record has none of these tables.
    let stage_1 = of("ps5", &[54], &["0xc0084401"], None);
    let p = render(&[&stage_1], &BTreeMap::new());
    assert!(!p.contains("· devices</h3>") && !p.contains("fd opened from"));
}

#[test]
fn the_downloads_hold_the_six_files() {
    let p = render(&[&of("ps5", &[54], &[], None)], &BTreeMap::new());
    for f in [
        "kernel-interfaces.json",
        "kernel-syscalls.csv",
        "kernel-ioctls.csv",
        "kernel-devices.csv",
        "kernel-sysctls.csv",
        "kernel-not-read.csv",
    ] {
        assert!(p.contains(&format!("href=\"include/prospero/{f}\"")), "{f}");
    }
    // The control: another tree's file is not linked.
    assert!(!p.contains("include/orbis/"));
}

#[test]
fn a_device_on_both_is_listed_under_on_both() {
    let ps4 = stage_3("ps4", &["/dev/tinyboth", "/dev/tinyfour"], "kern.tinyboth");
    let ps5 = stage_3("ps5", &["/dev/tinyboth", "/dev/tinyfive"], "kern.tinyfive");
    let p = render(&[&ps4, &ps5], &BTreeMap::new());
    let both = under(&p, "devices-on-both");
    assert!(both.contains(">/dev/tinyboth<"), "{both}");
    assert!(both.contains("#ps4-device-/dev/tinyboth"), "{both}");
    assert!(!both.contains("tinyfour") && !both.contains("tinyfive"));
    // The control: a path on one side lands under only-on, and a string no call opens is in
    // neither.
    assert!(under(&p, "devices-only-ps4").contains(">/dev/tinyfour<"));
    assert!(under(&p, "devices-only-ps5").contains(">/dev/tinyfive<"));
    assert!(!under(&p, "devices-on-both").contains("tinyheld"));
    assert!(under(&p, "sysctls-only-ps5").contains("kern.tinyfive"));
    assert!(under(&p, "sysctls-on-both").contains("none"));
    assert!(under(&p, "named-on-both").contains("/tinysem"));
}

#[test]
fn a_device_anchor_is_one_in_a_url() {
    use atlas_generate::site::kernel_page::device_anchor;
    assert_eq!(
        device_anchor("ps5", "/dev/tiny_0.x-y"),
        "ps5-device-/dev/tiny_0.x-y"
    );
    // The control: a byte a URL would read otherwise is written as hex.
    assert_eq!(
        device_anchor("ps5", "/dev/tiny%d #"),
        "ps5-device-/dev/tiny~25d~20~23"
    );
}
