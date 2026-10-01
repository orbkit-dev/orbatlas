//! ATL-5.4's first criterion: external/ generated here from the same pins is byte for byte ps4-abi's
//! committed external/ at the reference commit (atlas_testkit::reference; b2e04c4, whose data is
//! f6c51e4's, the commit orbatlas's pins were carried from) as decision-11 renames it
//! (atlas_testkit::rename), and every name kept there hashes to its NID (ps4-abi decision-8). Each
//! check has its control.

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

/// [`committed`], every file as orbatlas writes it: decision-11's rename, and nothing else.
fn renamed(dir: &str) -> BTreeMap<String, String> {
    committed(dir)
        .into_iter()
        .map(|(p, t)| (p, atlas_testkit::rename::renamed_output(&t)))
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
fn external_ps4libdoc_is_ps4_abis_byte_for_byte_and_every_kept_name_hashes_to_its_nid() {
    let generated = ps4libdoc::transpose(&support::ps4libdoc()).expect("transposes");
    let committed = renamed("external/ps4libdoc");
    // The control on the rename: ps4-abi's files as they are differ, in every file.
    let theirs = self::committed("external/ps4libdoc");
    assert_eq!(differences(&generated, &theirs).len(), generated.len());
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

/// At the reference commit names/ carries no section, matches no page and takes no constant family, so the
/// transposition's input from names/ (ATL-5.6's to read) is empty, and external/freebsd-man is the
/// descriptions alone.
#[test]
fn external_freebsd_man_is_ps4_abis_byte_for_byte() {
    let names = committed("names");
    assert!(!names.is_empty(), "names/");
    for key in ["carry:", "freebsd_page:", "constants:"] {
        let with: Vec<&String> = names
            .iter()
            .filter(|(_, t)| t.contains(key))
            .map(|(p, _)| p)
            .collect();
        assert!(with.is_empty(), "names/ has {key}: {with:?}");
    }
    let generated = freebsd_carry::transpose(
        &atlas_testkit::pins::trees::<atlas_external::Tree>(),
        &support::bin(),
        &|_| Ok(freebsd_carry::Wanted::default()),
        &BTreeSet::new(),
    )
    .expect("every pinned tree is fetched");
    let committed = renamed("external/freebsd-man");
    assert_ne!(
        differences(&generated, &self::committed("external/freebsd-man")),
        Vec::<String>::new(),
        "the control: ps4-abi's README names ps4-abi"
    );
    assert_eq!(
        generated.keys().collect::<BTreeSet<_>>(),
        committed.keys().collect::<BTreeSet<_>>(),
        "the file sets differ"
    );
    assert_eq!(differences(&generated, &committed), Vec::<String>::new());
    controls(&generated, &committed, "descriptions.tsv");
}
