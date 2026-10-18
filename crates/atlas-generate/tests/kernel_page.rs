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
