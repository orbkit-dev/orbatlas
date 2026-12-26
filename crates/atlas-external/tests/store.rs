//! ATL-5.4's first criterion: external/ generated here from the same pins is byte for byte the
//! reference's committed external/ (atlas_testkit::reference: orbdata, ATL-9.6), and every name kept
//! there hashes to its NID (ps4-abi decision-8). Each check has its control.
//!
//! decision-22: the reference is orbdata at its HEAD, and a check that HEAD's files reproduce from
//! the pinned inputs goes red after a change of the code that writes them until orbdata is
//! regenerated; so these run with the store tests (`cargo xtask store-tests`, beside `measure --all
//! --check` and the measuring digest), though they read no store, and `cargo xtask test` stays green
//! meanwhile.

mod support;

use std::collections::{BTreeMap, BTreeSet};

use atlas_external::{freebsd_carry, ps4libdoc};
use serde_json::Value;

/// Every file under `dir` at the reference commit, by its path under `dir`, as text.
fn committed(dir: &str) -> BTreeMap<String, String> {
    atlas_testkit::reference::under(dir)
        .into_iter()
        .map(|(p, b)| (p, String::from_utf8(b).expect("UTF-8")))
        .collect()
}

/// Where `generated` and `committed` differ, in words: a file only one has, or one they hold
/// differently.
fn differences(
    generated: &BTreeMap<String, String>,
    committed: &BTreeMap<String, String>,
) -> Vec<String> {
    let mut out = Vec::new();
    for (name, text) in generated {
        match committed.get(name) {
            None => out.push(format!("{name}: generated, not committed")),
            Some(c) if c != text => out.push(format!("{name}: not byte for byte")),
            Some(_) => {}
        }
    }
    for name in committed.keys().filter(|n| !generated.contains_key(*n)) {
        out.push(format!("{name}: committed, not generated"));
    }
    out
}

/// Every name of the transposed ps4libdoc `files` that does not hash to the NID it is kept under,
/// with how many were checked: the module tables' rows and the known names.
fn unhashed(files: &BTreeMap<String, String>) -> (Vec<String>, usize) {
    let mut bad = Vec::new();
    let mut checked = 0;
    for (name, text) in files.iter().filter(|(n, _)| n.ends_with(".json")) {
        let doc: Value = serde_json::from_str(text).unwrap_or_else(|e| panic!("{name}: {e}"));
        for lib in doc["libraries"].as_array().into_iter().flatten() {
            for row in lib["symbols"].as_array().into_iter().flatten() {
                if let (Some(id), Some(n)) = (row[0].as_str(), row[2].as_str()) {
                    checked += 1;
                    if atlas_shared::nid(n) != id {
                        bad.push(format!("{name}: {n} under {id}"));
                    }
                }
            }
        }
        for (id, n) in doc["names"].as_object().into_iter().flatten() {
            checked += 1;
            if n.as_str().map(atlas_shared::nid).as_deref() != Some(id.as_str()) {
                bad.push(format!("{name}: {n} under {id}"));
            }
        }
    }
    (bad, checked)
}

fn plant_edit(files: &BTreeMap<String, String>, name: &str) -> BTreeMap<String, String> {
    let mut planted = files.clone();
    let text = planted.get_mut(name).expect("the file to plant in");
    text.push(' ');
    planted
}

/// The controls of [`differences`], on the real files: a planted edit, a file taken away and a file
/// added are each reported, and only that.
fn controls(generated: &BTreeMap<String, String>, committed: &BTreeMap<String, String>, at: &str) {
    assert_eq!(
        differences(&plant_edit(generated, at), committed),
        vec![format!("{at}: not byte for byte")]
    );
    let mut fewer = generated.clone();
    fewer.remove(at);
    assert_eq!(
        differences(&fewer, committed),
        vec![format!("{at}: committed, not generated")]
    );
    let mut more = generated.clone();
    more.insert("planted.json".into(), String::new());
    assert_eq!(
        differences(&more, committed),
        vec!["planted.json: generated, not committed".to_string()]
    );
}

#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn external_ps4libdoc_is_the_references_byte_for_byte_and_every_kept_name_hashes_to_its_nid() {
    let generated = ps4libdoc::transpose(&support::ps4libdoc()).expect("transposes");
    let committed = committed("external/ps4libdoc");
    assert_eq!(
        generated.keys().collect::<BTreeSet<_>>(),
        committed.keys().collect::<BTreeSet<_>>(),
        "the file sets differ"
    );
    assert_eq!(differences(&generated, &committed), Vec::<String>::new());
    controls(
        &generated,
        &committed,
        "system/common/lib/libkernel.sprx.json",
    );

    // ps4-abi decision-8, over what is committed rather than trusted from the tool.
    let (bad, checked) = unhashed(&committed);
    assert_eq!(bad, Vec::<String>::new());
    assert!(checked > 10_000, "{checked} names checked");
    // The control: one name planted under another's NID is caught.
    let lib = "system/common/lib/libkernel.sprx.json";
    let stat = atlas_shared::nid("sceKernelStat");
    let mut planted = committed.clone();
    let text = planted.get_mut(lib).expect("libkernel");
    let row = format!("\"{stat}\",\"1.05-9.00\",\"sceKernelStat\"");
    assert!(text.contains(&row), "{row}");
    *text = text.replacen(
        &row,
        &format!("\"{stat}\",\"1.05-9.00\",\"sceKernelStab\""),
        1,
    );
    let (bad, _) = unhashed(&planted);
    assert_eq!(bad, vec![format!("{lib}: sceKernelStab under {stat}")]);
}

/// The constant families the sets of names/ take, `(tree, header, prefix)`, from each set's `from:`
/// line (a names file is in its writer's form: one JSON object per line). An entry's `from:`, the
/// platform it was taken from (`from: "ps4"`, decision-20), is a string and names no family.
fn families(names: &BTreeMap<String, String>) -> BTreeSet<(String, String, String)> {
    names
        .values()
        .flat_map(|t| t.lines())
        .filter_map(|l| l.trim_start().strip_prefix("from: "))
        .map(|j| serde_json::from_str::<Value>(j).unwrap_or_else(|e| panic!("{j}: {e}")))
        .filter(|v| !v.is_string())
        .map(|v| {
            let part = |k: &str| v[k].as_str().expect(k).to_string();
            (part("tree"), part("header"), part("prefix"))
        })
        .collect()
}

/// Every carry names/ makes, entry by entry (a names file is in its writer's form: an entry from its
/// `- function:` line, a carry one JSON object per line).
fn carries(names: &BTreeMap<String, String>) -> Vec<Vec<Value>> {
    let mut out: Vec<Vec<Value>> = Vec::new();
    for text in names.values() {
        for line in text.lines() {
            if line.starts_with("- ") {
                out.push(Vec::new());
            }
            let Some(j) = line.trim_start().strip_prefix("- ") else {
                continue;
            };
            if j.starts_with("{\"section\"") {
                let v: Value = serde_json::from_str(j).unwrap_or_else(|e| panic!("{j}: {e}"));
                out.last_mut().expect("a carry is an entry's").push(v);
            }
        }
    }
    out.retain(|c| !c.is_empty());
    out
}

/// Every paragraph id names/ carries, by section: a `paragraphs` carry's ids, and an errno-wrapper's
/// ERRORS entries (decision-17) by the paragraphs they are in on their page, as the transposition
/// keeps them. Which page an entry is matched to is the measurement's, above this crate; here an
/// entry's ERRORS are read on the one page of `wanted` that holds each of its entries' keys and
/// every paragraph its other carries name. An entry that fits no page, or more than one, is
/// reported.
fn carried_ids(
    names: &BTreeMap<String, String>,
    wanted: &freebsd_carry::Wanted,
    docs: &atlas_external::freebsd_doc::Docs,
) -> Result<BTreeSet<(String, String)>, String> {
    let pages: Vec<(String, freebsd_carry::Carried)> = wanted
        .sections
        .iter()
        .map(|(file, (m, _))| {
            let text = docs.page_text(m).unwrap_or_else(|e| panic!("{file}: {e}"));
            (file.clone(), freebsd_carry::of_page(&text))
        })
        .collect();
    let list = |c: &Value, k: &str| -> Vec<String> {
        c[k].as_array()
            .into_iter()
            .flatten()
            .map(|p| p.as_str().expect("a string").to_string())
            .collect()
    };
    let mut out = BTreeSet::new();
    for entry in carries(names) {
        let section = |c: &Value| c["section"].as_str().expect("a section").to_string();
        let ids: Vec<(String, String)> = entry
            .iter()
            .flat_map(|c| list(c, "paragraphs").into_iter().map(|p| (section(c), p)))
            .collect();
        out.extend(ids.iter().cloned());
        for c in entry.iter().filter(|c| c.get("errors").is_some()) {
            let keys = list(c, "errors");
            let fits: Vec<(&String, Vec<freebsd_carry::ErrorItem>)> = pages
                .iter()
                .filter(|(_, page)| ids.iter().all(|(s, id)| page.paragraph(s, id).is_some()))
                .map(|(file, page)| {
                    let items = freebsd_carry::error_items(
                        page.sections
                            .get(&section(c))
                            .map(Vec::as_slice)
                            .unwrap_or_default(),
                    );
                    (file, items)
                })
                .filter(|(_, items)| keys.iter().all(|k| items.iter().any(|i| &i.key == k)))
                .collect();
            let [(_, items)] = fits.as_slice() else {
                return Err(format!(
                    "{keys:?} of {}: on {} pages, {:?}",
                    section(c),
                    fits.len(),
                    fits.iter().map(|(f, _)| f).collect::<Vec<_>>()
                ));
            };
            out.extend(
                items
                    .iter()
                    .filter(|i| keys.contains(&i.key))
                    .map(|i| (section(c), i.paragraph.clone())),
            );
        }
    }
    Ok(out)
}

/// What the committed transposed sections hold, as the transposition's input: each file's page
/// (the tree by its directory, the page by the rest of its path) and the paragraphs it holds of
/// each section.
fn wanted_of(committed: &BTreeMap<String, String>) -> freebsd_carry::Wanted {
    let trees = atlas_testkit::pins::trees::<atlas_external::Tree>();
    let mut wanted = freebsd_carry::Wanted::default();
    for (file, text) in committed {
        let Some(rest) = file.strip_prefix(&format!("{}/", freebsd_carry::SUBDIR)) else {
            continue;
        };
        let (short, page) = rest.split_once('/').expect("<tree>/<page>");
        let tree = trees
            .iter()
            .find(|t| t.commit.starts_with(short))
            .unwrap_or_else(|| panic!("{file}: no pinned tree {short}"));
        let base = page.rsplit('/').next().expect("a file name");
        let (name, section) = base.rsplit_once('.').expect("<name>.<section>");
        let m = freebsd_carry::Match {
            name: name.into(),
            section: section.into(),
            page: page.into(),
            commit: tree.commit.clone(),
            label: tree.label(),
            by_person: false,
            how: String::new(),
        };
        assert_eq!(m.file(), *file);
        let sections = freebsd_carry::of_transposed(text)
            .sections
            .into_iter()
            .map(|(s, ps)| (s, ps.into_iter().map(|p| p.id).collect()))
            .collect();
        wanted.sections.insert(file.clone(), (m, sections));
    }
    wanted
}

/// external/freebsd-man at the reference commit is byte for byte what the transposition writes:
/// the descriptions of every pinned tree; each constant family the sets of names/ take, read by the
/// pinned clang; and each carried page's notice and paragraphs, from its tree, for the paragraphs
/// the committed file holds, which are those names/ carries (an errno-wrapper's ERRORS entries by
/// the paragraphs they are in, decision-17). Which page a carry is from is matched
/// by the measurement, above this crate: atlas-cli's `external-freebsd-man --check` over the
/// reference holds that (crates/atlas-cli/tests/commands.rs).
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn external_freebsd_man_is_the_references_byte_for_byte() {
    let names = committed("names");
    assert!(!names.is_empty(), "names/");
    let committed = committed("external/freebsd-man");
    let wanted = wanted_of(&committed);
    let held: BTreeSet<(String, String)> = wanted
        .sections
        .values()
        .flat_map(|(_, s)| {
            s.iter()
                .flat_map(|(n, ids)| ids.iter().map(|id| (n.clone(), id.clone())))
        })
        .collect();
    let trees = atlas_testkit::pins::trees::<atlas_external::Tree>();
    let docs = freebsd_carry::Base::of(&trees)
        .expect("every pinned tree is fetched")
        .docs;
    assert_eq!(
        carried_ids(&names, &wanted, &docs),
        Ok(held.clone()),
        "the paragraphs carried"
    );
    // Its controls: names/ without its ERRORS entries carries less than the files hold, and an
    // entry no page has is reported.
    let without: BTreeMap<String, String> = names
        .iter()
        .map(|(f, t)| {
            let kept: Vec<&str> = t.lines().filter(|l| !l.contains("\"errors\": [")).collect();
            (f.clone(), kept.join("\n"))
        })
        .collect();
    let fewer = carried_ids(&without, &wanted, &docs).expect("every carry on its page");
    assert!(fewer.is_subset(&held) && fewer != held, "{fewer:?}");
    let planted: BTreeMap<String, String> = names
        .iter()
        .map(|(f, t)| {
            let t = t.replacen("\"errors\": [", "\"errors\": [\"EPLANTED\", ", 1);
            (f.clone(), t)
        })
        .collect();
    assert!(
        carried_ids(&planted, &wanted, &docs).is_err_and(|e| e.contains("on 0 pages")),
        "an entry on no page"
    );
    let generated = freebsd_carry::transpose(
        &atlas_testkit::pins::trees::<atlas_external::Tree>(),
        &support::bin(),
        &|_| Ok(wanted.clone()),
        &families(&names),
    )
    .expect("every pinned tree is fetched");
    assert_eq!(
        generated.keys().collect::<BTreeSet<_>>(),
        committed.keys().collect::<BTreeSet<_>>(),
        "the file sets differ"
    );
    assert_eq!(differences(&generated, &committed), Vec::<String>::new());
    controls(&generated, &committed, "descriptions.tsv");
    // The files written whatever names/ asks for: the descriptions of every pinned tree, the
    // notices of the pages they are from, and what says how they were made.
    let own = freebsd_carry::transpose(
        &trees,
        &support::bin(),
        &|_| Ok(freebsd_carry::Wanted::default()),
        &BTreeSet::new(),
    )
    .expect("transposes");
    let own: Vec<&str> = own.keys().map(String::as_str).collect();
    assert_eq!(own, ["LICENSE-FreeBSD", "README.md", "descriptions.tsv"]);
    // Each file names/ asks for is held: the committed ones the transposition does not write
    // when what names/ asks for of them is taken away.
    let asked: Vec<&String> = committed
        .keys()
        .filter(|f| !own.contains(&f.as_str()))
        .collect();
    assert!(!asked.is_empty(), "names/ asks for no file");
    for file in asked {
        let mut less = wanted.clone();
        less.sections.remove(file);
        let mut families = families(&names);
        families.retain(|(_, h, p)| !file.ends_with(&format!("/{h}/{p}.tsv")));
        let generated =
            freebsd_carry::transpose(&trees, &support::bin(), &|_| Ok(less.clone()), &families)
                .expect("transposes");
        assert_eq!(
            differences(&generated, &committed),
            vec![format!("{file}: committed, not generated")]
        );
    }
}
