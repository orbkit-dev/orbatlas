//! ATL-5.4's first criterion: external/ generated here from the same pins is byte for byte ps4-abi's
//! committed external/ at f6c51e4, the commit orbatlas's pins were carried from, and every name kept
//! there hashes to its NID (decision-8). The committed files are read with `git cat-file` from the
//! ps4-abi checkout at `$ORBATLAS_PS4_ABI` (default `$HOME/src/orbis-ports/ps4-abi`), every GIT_*
//! variable cleared. Each check has its control.

mod support;

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};

use atlas_external::{freebsd_carry, ps4libdoc};
use serde_json::Value;

/// The ps4-abi commit whose external/ this is held to.
const COMMIT: &str = "f6c51e4";

fn ps4_abi() -> PathBuf {
    let dir = std::env::var_os("ORBATLAS_PS4_ABI").map_or_else(
        || PathBuf::from(std::env::var("HOME").expect("HOME")).join("src/orbis-ports/ps4-abi"),
        PathBuf::from,
    );
    assert!(
        dir.join(".git").exists(),
        "{}: no ps4-abi checkout; clone ps4-abi there or set ORBATLAS_PS4_ABI to one holding \
         {COMMIT}",
        dir.display()
    );
    dir
}

fn git() -> Command {
    let mut c = Command::new("git");
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("GIT_") {
            c.env_remove(&key);
        }
    }
    c.arg("-C").arg(ps4_abi());
    c
}

fn git_out(args: &[&str]) -> String {
    let out = git().args(args).output().expect("git runs");
    assert!(
        out.status.success(),
        "git {}: {} (does the ps4-abi checkout hold {COMMIT}?)",
        args.join(" "),
        String::from_utf8_lossy(&out.stderr).trim()
    );
    String::from_utf8(out.stdout).expect("UTF-8")
}

/// Every file under `dir` at [`COMMIT`], by its path under `dir`.
fn committed(dir: &str) -> BTreeMap<String, String> {
    let listed = git_out(&["ls-tree", "-r", "--name-only", COMMIT, "--", dir]);
    let paths: Vec<&str> = listed.lines().collect();
    assert!(!paths.is_empty(), "{dir} at {COMMIT} holds nothing");
    let mut child = git()
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("git cat-file");
    let mut stdin = child.stdin.take().expect("stdin");
    let input: String = paths.iter().map(|p| format!("{COMMIT}:{p}\n")).collect();
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let mut reader = BufReader::new(child.stdout.take().expect("stdout"));
    let mut out = BTreeMap::new();
    for p in &paths {
        let mut header = String::new();
        reader.read_line(&mut header).expect("a header");
        let size: usize = header
            .split_whitespace()
            .nth(2)
            .and_then(|s| s.parse().ok())
            .unwrap_or_else(|| panic!("{p}: {header}"));
        let mut body = vec![0u8; size + 1];
        reader.read_exact(&mut body).expect("the blob");
        body.pop();
        let key = p.strip_prefix(&format!("{dir}/")).expect("under dir");
        out.insert(key.to_string(), String::from_utf8(body).expect("UTF-8"));
    }
    writer.join().expect("writer").expect("written");
    assert!(child.wait().expect("git exits").success());
    out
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

    // decision-8, over what is committed rather than trusted from the tool.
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

/// At f6c51e4 names/ carries no section, matches no page and takes no constant family, so the
/// transposition's input from names/ (ATL-5.6's to read) is empty, and external/freebsd-man is the
/// descriptions alone.
#[test]
fn external_freebsd_man_is_ps4_abis_byte_for_byte() {
    for key in ["carry:", "freebsd_page:", "constants:"] {
        let out = git()
            .args(["grep", "-c", key, COMMIT, "--", "names/"])
            .output()
            .expect("git grep");
        assert!(
            out.stdout.is_empty(),
            "names/ at {COMMIT} has {key}: {}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
    let generated = freebsd_carry::transpose(
        &support::trees(),
        &support::bin(),
        &|_| Ok(freebsd_carry::Wanted::default()),
        &BTreeSet::new(),
    )
    .expect("every pinned tree is fetched");
    let committed = committed("external/freebsd-man");
    assert_eq!(
        generated.keys().collect::<BTreeSet<_>>(),
        committed.keys().collect::<BTreeSet<_>>(),
        "the file sets differ"
    );
    assert_eq!(differences(&generated, &committed), Vec::<String>::new());
    controls(&generated, &committed, "descriptions.tsv");
}
