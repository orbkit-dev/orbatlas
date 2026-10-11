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
/// line (a names file is in its writer's form: one JSON object per line).
fn families(names: &BTreeMap<String, String>) -> BTreeSet<(String, String, String)> {
    names
        .values()
        .flat_map(|t| t.lines())
        .filter_map(|l| l.trim_start().strip_prefix("from: "))
        .map(|j| {
            let v: Value = serde_json::from_str(j).unwrap_or_else(|e| panic!("{j}: {e}"));
            let part = |k: &str| v[k].as_str().expect(k).to_string();
            (part("tree"), part("header"), part("prefix"))
        })
        .collect()
}

/// Every paragraph id names/ carries, by section, from each `carry:` line.
fn carried_ids(names: &BTreeMap<String, String>) -> BTreeSet<(String, String)> {
    names
        .values()
        .flat_map(|t| t.lines())
        .filter_map(|l| l.trim_start().strip_prefix("- "))
        .filter(|j| j.starts_with("{\"section\""))
        .flat_map(|j| {
            let v: Value = serde_json::from_str(j).unwrap_or_else(|e| panic!("{j}: {e}"));
            let section = v["section"].as_str().expect("a section").to_string();
            v["paragraphs"]
                .as_array()
                .expect("paragraphs")
                .iter()
                .map(|p| (section.clone(), p.as_str().expect("an id").to_string()))
                .collect::<Vec<_>>()
        })
        .collect()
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
/// the committed file holds, which are those names/ carries. Which page a carry is from is matched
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
    assert_eq!(carried_ids(&names), held, "the paragraphs carried");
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
    // Each file names/ asks for is held: the committed ones the transposition does not write
    // when what names/ asks for of them is taken away.
    for file in committed
        .keys()
        .filter(|f| !f.ends_with(".md") && f.as_str() != "descriptions.tsv")
    {
        let mut less = wanted.clone();
        less.sections.remove(file);
        let mut families = families(&names);
        families.retain(|(_, h, p)| !file.ends_with(&format!("/{h}/{p}.tsv")));
        let generated = freebsd_carry::transpose(
            &atlas_testkit::pins::trees::<atlas_external::Tree>(),
            &support::bin(),
            &|_| Ok(less.clone()),
            &families,
        )
        .expect("transposes");
        assert_eq!(
            differences(&generated, &committed),
            vec![format!("{file}: committed, not generated")]
        );
    }
}
