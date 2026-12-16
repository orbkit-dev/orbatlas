use super::*;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

const KEY: &str = "synthetic-cache-parent";

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = crate::tools::root().join(format!(
            "target/tmp/ci-mtimes-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&root).unwrap();
        let f = Self(root);
        f.git(&["init", "-q"]);
        f.put(".gitignore", "/target\nCargo.lock\n**/runs\n");
        f.put("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"source\", \"consumer\", \"dependent\", \"watch\"]\n");
        for name in ["source", "consumer", "dependent", "watch"] {
            f.put(&format!("{name}/Cargo.toml"), &format!(
                "[package]\nname = \"mtime-{name}\"\nversion = \"0.0.0\"\nedition = \"2024\"\n{}",
                if name == "dependent" { "[dependencies]\nmtime-source = { path = \"../source\" }\n" } else { "" }
            ));
            f.put(
                &format!("{name}/src/lib.rs"),
                if name == "dependent" {
                    "pub fn value() -> u32 { mtime_source::value() }\n"
                } else {
                    "pub fn value() -> u32 { 1 }\n"
                },
            );
        }
        // The review regression: an integration test embeds another package's input without
        // a Cargo dependency on that package. These are synthetic inputs, not recordings.
        f.put("source/tests/recorded/tiny.json", "{\"synthetic\":1}\n");
        f.put("source/notes.txt", "unrelated to any Cargo unit\n");
        f.put("consumer/tests/validate.rs", "#[test] fn embedded() { assert!(include_str!(\"../../source/tests/recorded/tiny.json\").contains(\"synthetic\")); }\n");
        f.put(
            "watch/build.rs",
            r#"fn main() {
    println!("cargo::rerun-if-changed=src");
    let runs = std::fs::read_to_string("runs").unwrap_or_default();
    std::fs::write("runs", format!("{runs}run\n")).unwrap();
}
"#,
        );
        f.commit("parent");
        f
    }

    fn put(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn git(&self, args: &[&str]) -> String {
        String::from_utf8(output(&self.0, args).unwrap())
            .unwrap()
            .trim()
            .into()
    }

    fn commit(&self, name: &str) -> String {
        self.git(&["add", "."]);
        let tree = self.git(&["write-tree"]);
        let mut cmd = git::git();
        cmd.current_dir(&self.0)
            .args(["commit-tree", &tree, "-m", name]);
        if let Ok(parent) = head(&self.0) {
            cmd.args(["-p", &parent]);
        }
        // Every fixture commit predates cached build products, including child commits.
        cmd.env("GIT_AUTHOR_NAME", "CI fixture")
            .env("GIT_COMMITTER_NAME", "CI fixture")
            .env("GIT_AUTHOR_EMAIL", "ci@example.invalid")
            .env("GIT_COMMITTER_EMAIL", "ci@example.invalid")
            .env("GIT_AUTHOR_DATE", "2001-01-01T00:00:00Z")
            .env("GIT_COMMITTER_DATE", "2001-01-01T00:00:00Z");
        let out = cmd.output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let oid = String::from_utf8(out.stdout).unwrap().trim().to_owned();
        self.git(&["update-ref", "HEAD", &oid]);
        oid
    }

    fn build(&self) -> BTreeMap<String, Vec<bool>> {
        let mut cmd = crate::tools::command(crate::tools::cargo());
        let out = cmd
            .current_dir(&self.0)
            .args([
                "test",
                "--workspace",
                "--no-run",
                "--offline",
                "--message-format=json",
            ])
            .env("CARGO_TARGET_DIR", self.0.join("target"))
            .env("CARGO_INCREMENTAL", "0")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let mut artifacts = BTreeMap::<String, Vec<bool>>::new();
        for line in out.stdout.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
            let item: serde_json::Value = serde_json::from_slice(line).unwrap();
            if item["reason"] == "compiler-artifact" && item["target"]["kind"][0] != "custom-build"
            {
                artifacts
                    .entry(item["target"]["name"].as_str().unwrap().into())
                    .or_default()
                    .push(item["fresh"].as_bool().unwrap());
            }
        }
        assert_eq!(artifacts.len(), 5, "{artifacts:?}");
        artifacts
    }

    fn cache(&self) {
        self.build();
        record(&self.0, KEY).unwrap();
    }

    fn fresh_checkout(&self) {
        let mut dirs = BTreeSet::new();
        for path in paths(&output(&self.0, &["ls-files", "-z"]).unwrap()).unwrap() {
            timestamp(&self.0.join(&path), SystemTime::now()).unwrap();
            ancestors(&path, &mut dirs);
        }
        for path in dirs {
            timestamp(&self.0.join(path), SystemTime::now()).unwrap();
        }
    }

    fn modified(&self, path: &str) -> SystemTime {
        fs::symlink_metadata(self.0.join(path))
            .unwrap()
            .modified()
            .unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn assert_fresh(artifacts: &BTreeMap<String, Vec<bool>>, name: &str, expected: bool) {
    assert!(
        artifacts[name].iter().all(|fresh| *fresh == expected),
        "{name}: {artifacts:?}"
    );
}

#[test]
fn ancestor_keys_choose_main_over_unrelated_branch_and_missing_ancestor_builds_cold() {
    let f = Fixture::new();
    let ancestor = head(&f.0).unwrap();
    let prefix = "libs-v1-Linux-X64-synthetic-deps-";
    let ancestor_key = format!("{prefix}{ancestor}");
    f.build();
    record(&f.0, &ancestor_key).unwrap();
    let provenance = fs::read(f.0.join(STATE)).unwrap();
    f.put("source/notes.txt", "old branch tip\n");
    let unrelated = f.commit("before rebase");
    f.git(&["update-ref", "HEAD", &ancestor]);
    f.git(&["read-tree", "--reset", "-u", "HEAD"]);
    f.put("source/notes.txt", "rebased branch\n");
    let current = f.commit("after rebase");
    let primary = format!("{prefix}{current}");
    let candidates = restore_keys(&f.0, prefix).unwrap();
    assert_eq!(candidates, format!("{ancestor_key}\n"));
    // Fixture cache service: branch scope is searched before main, with ordered prefix
    // matching within each scope, just like actions/cache. Only the chosen payload is read.
    let unrelated_key = format!("{prefix}{unrelated}");
    let mut caches = vec![
        ("branch", unrelated_key.clone()),
        ("main", ancestor_key.clone()),
        ("main", format!("libs-v1-Linux-X64-other-deps-{current}")),
    ];
    let lookup = |caches: &[(&str, String)], restore: &str| {
        for scope in ["branch", "main"] {
            for candidate in std::iter::once(primary.as_str()).chain(restore.lines()) {
                if let Some((_, key)) = caches
                    .iter()
                    .find(|(s, key)| *s == scope && key.starts_with(candidate))
                {
                    return Some(key.clone());
                }
            }
        }
        None
    };
    assert_eq!(lookup(&caches, &candidates), Some(ancestor_key.clone()));
    fs::write(f.0.join(STATE), provenance).unwrap();
    f.fresh_checkout();
    restore(&f.0, &lookup(&caches, &candidates).unwrap()).unwrap();
    assert!(f.build().values().flatten().all(|fresh| *fresh));
    // Control: the former dependency-only prefix picks the unrelated own-branch cache.
    assert_eq!(lookup(&caches, prefix), Some(unrelated_key));
    // Control: without main's ancestor cache there is no match, even though the branch's
    // unrelated cache still exists. No payload is extracted; a cold Cargo build succeeds.
    caches.retain(|(_, key)| key != &ancestor_key);
    assert_eq!(lookup(&caches, &candidates), None);
    fs::remove_dir_all(f.0.join("target")).unwrap();
    f.fresh_checkout();
    let before = f.modified("source/src/lib.rs");
    restore(&f.0, "").unwrap();
    assert_eq!(f.modified("source/src/lib.rs"), before);
    assert!(f.build().values().flatten().all(|fresh| !*fresh));
    // An exact primary hit remains preferred over an ancestor in the same scope.
    caches.push(("main", ancestor_key));
    caches.push(("main", primary.clone()));
    assert_eq!(lookup(&caches, &candidates), Some(primary));
}

#[test]
fn restore_keys_are_bounded_nearest_first_first_parent_and_empty_at_root() {
    let f = Fixture::new();
    let prefix = "libs-v1-Linux-X64-synthetic-deps-";
    assert_eq!(restore_keys(&f.0, prefix).unwrap(), "");
    let root = head(&f.0).unwrap();
    f.put("source/notes.txt", "side branch\n");
    f.git(&["add", "."]);
    let side_tree = f.git(&["write-tree"]);
    // A newer second parent must appear near HEAD in an unfiltered walk, even though
    // the synthetic first-parent commits all predate cached outputs.
    let side = f.git(&[
        "-c",
        "user.name=CI fixture",
        "-c",
        "user.email=ci@example.invalid",
        "commit-tree",
        &side_tree,
        "-p",
        &root,
        "-m",
        "recent second parent",
    ]);
    f.git(&["update-ref", "HEAD", &root]);
    f.git(&["read-tree", "--reset", "-u", "HEAD"]);
    let mut history = vec![root];
    for i in 0..11 {
        f.put("source/notes.txt", &format!("first parent {i}\n"));
        history.push(f.commit(&format!("first parent {i}")));
    }
    let tree = f.git(&["write-tree"]);
    let merge = f.git(&[
        "-c",
        "user.name=CI fixture",
        "-c",
        "user.email=ci@example.invalid",
        "commit-tree",
        &tree,
        "-p",
        history.last().unwrap(),
        "-p",
        &side,
        "-m",
        "merge",
    ]);
    f.git(&["update-ref", "HEAD", &merge]);
    let keys = restore_keys(&f.0, prefix).unwrap();
    let expected: String = history
        .iter()
        .rev()
        .take(9)
        .map(|sha| format!("{prefix}{sha}\n"))
        .collect();
    assert_eq!(keys, expected);
    // Controls: root is beyond the bound, the merge itself is the primary key, and the
    // second parent is an ancestor but outside the first-parent chain. None is offered.
    for excluded in [&history[0], &merge, &side] {
        assert!(!keys.contains(excluded));
    }
    // Control: removing first-parent filtering admits the merged side branch.
    assert!(f
        .git(&["rev-list", "--skip=1", "--max-count=9", "HEAD"])
        .lines()
        .any(|sha| sha == side));
    assert!(restore_keys(&f.0, "").is_err());
    assert!(restore_keys(&f.0, "injected\nkey").is_err());
}

#[test]
fn same_commit_reuses_every_unit_and_touch_rebuilds_consumers() {
    let f = Fixture::new();
    f.cache();
    f.fresh_checkout();
    let output_time = f.modified("target/debug");
    restore(&f.0, KEY).unwrap();
    assert_eq!(f.modified("target/debug"), output_time);
    let fresh = f.build();
    assert!(fresh.values().flatten().all(|fresh| *fresh), "{fresh:?}");
    // Control: touching a consumed file without restoration rebuilds it and its dependent.
    timestamp(&f.0.join("source/src/lib.rs"), SystemTime::now()).unwrap();
    let rebuilt = f.build();
    assert_fresh(&rebuilt, "mtime_source", false);
    assert_fresh(&rebuilt, "mtime_dependent", false);
    assert_fresh(&rebuilt, "mtime_consumer", true);
    assert_fresh(&rebuilt, "validate", true);
    assert_fresh(&rebuilt, "mtime_watch", true);
    // No fingerprints were removed; a repeated restoration remains warm.
    restore(&f.0, KEY).unwrap();
    assert!(f.build().values().flatten().all(|fresh| *fresh));
}

#[test]
fn embedded_cross_package_input_rebuilds_its_test_but_unrelated_file_does_not() {
    let f = Fixture::new();
    f.cache();
    // Control: another file in the same source package is not consumed by any unit.
    f.put("source/notes.txt", "changed unrelated file\n");
    f.commit("unrelated child");
    f.fresh_checkout();
    restore(&f.0, KEY).unwrap();
    assert!(f.build().values().flatten().all(|fresh| *fresh));
    record(&f.0, KEY).unwrap();
    f.put("source/tests/recorded/tiny.json", "{\"synthetic\":2}\n");
    f.commit("embedded input child");
    f.fresh_checkout();
    restore(&f.0, KEY).unwrap();
    let rebuilt = f.build();
    assert_fresh(&rebuilt, "validate", false);
    for name in [
        "mtime_source",
        "mtime_dependent",
        "mtime_consumer",
        "mtime_watch",
    ] {
        assert_fresh(&rebuilt, name, true);
    }
    assert_eq!(f.modified("consumer/tests/validate.rs"), old());
    assert!(f.modified("source/tests/recorded/tiny.json") > old());
}

#[test]
fn directory_watcher_stays_warm_but_added_deleted_and_renamed_paths_rerun_it() {
    let f = Fixture::new();
    f.cache();
    fs::create_dir_all(f.0.join("watch/src/empty checkout directory")).unwrap();
    let runs = || {
        fs::read_to_string(f.0.join("watch/runs"))
            .unwrap()
            .lines()
            .count()
    };
    let original = runs();
    f.fresh_checkout();
    restore(&f.0, KEY).unwrap();
    assert_eq!(f.modified("watch/src"), old());
    assert_eq!(f.modified("watch/src/empty checkout directory"), old());
    assert!(f.build().values().flatten().all(|fresh| *fresh));
    assert_eq!(runs(), original);
    // Control: without directory restoration, a fresh directory mtime reruns the script.
    timestamp(&f.0.join("watch/src"), SystemTime::now()).unwrap();
    f.build();
    assert_eq!(runs(), original + 1);
    record(&f.0, KEY).unwrap();
    // A Git child with an added watched file must also rerun it, although commit time is old.
    for (index, operation) in ["add", "replace-directory", "rename", "delete"]
        .iter()
        .enumerate()
    {
        match *operation {
            "add" => f.put("watch/src/new dir/new.txt", "synthetic\n"),
            "replace-directory" => {
                fs::remove_dir_all(f.0.join("watch/src/new dir")).unwrap();
                f.put("watch/src/new dir", "synthetic replacement\n");
            }
            "rename" => {
                fs::rename(
                    f.0.join("watch/src/new dir"),
                    f.0.join("watch/src/moved.txt"),
                )
                .unwrap();
            }
            "delete" => fs::remove_file(f.0.join("watch/src/moved.txt")).unwrap(),
            _ => unreachable!(),
        }
        f.commit(operation);
        f.fresh_checkout();
        restore(&f.0, KEY).unwrap();
        assert!(f.modified("watch/src") > old());
        f.build();
        assert_eq!(runs(), original + 2 + index, "{operation}");
        record(&f.0, KEY).unwrap();
        // After saving this child, the extra empty checkout directory must also stay warm.
        f.fresh_checkout();
        restore(&f.0, KEY).unwrap();
        assert!(f.build().values().flatten().all(|fresh| *fresh));
        assert_eq!(runs(), original + 2 + index, "warm after {operation}");
    }
}

#[test]
fn unknown_missing_unrelated_or_wrong_key_provenance_leaves_mtimes_alone() {
    let f = Fixture::new();
    let parent = head(&f.0).unwrap();
    f.put("source/notes.txt", "child\n");
    let child = f.commit("child");
    f.git(&["update-ref", "HEAD", &parent]);
    f.git(&["read-tree", "--reset", "-u", "HEAD"]);
    let tree = f.git(&["write-tree"]);
    let state_path = f.0.join(STATE);
    fs::create_dir_all(state_path.parent().unwrap()).unwrap();
    let valid = format!("{VERSION}\n{KEY}\n{parent}\n");
    for state in [
        None,
        Some("unknown format\n".into()),
        Some(format!("{VERSION}\n{KEY}\n{}\n", "0".repeat(40))),
        Some(format!("{VERSION}\n{KEY}\n{tree}\n")), // Known object, not a commit.
        Some(format!("{VERSION}\n{KEY}\n{child}\n")), // Known commit outside HEAD history.
        Some(format!("{VERSION}\nother-key\n{parent}\n")),
    ] {
        if let Some(state) = state {
            fs::write(&state_path, state).unwrap();
        } else if state_path.exists() {
            fs::remove_file(&state_path).unwrap();
        }
        f.fresh_checkout();
        let before: Vec<_> = ["source/src/lib.rs", "source/src", ""]
            .map(|p| f.modified(p))
            .into();
        let provenance = fs::read(&state_path).ok();
        restore(&f.0, KEY).unwrap();
        assert_eq!(
            before,
            ["source/src/lib.rs", "source/src", ""].map(|p| f.modified(p))
        );
        assert_eq!(provenance, fs::read(&state_path).ok());
    }
    // Control: identical checkout, trusted commit/key; restoration must change the mtimes.
    fs::write(&state_path, valid).unwrap();
    restore(&f.0, KEY).unwrap();
    assert_eq!(f.modified("source/src/lib.rs"), old());
    assert_eq!(f.modified("source/src"), old());
    assert_eq!(f.modified(""), old());
    // Dirty tracked sources are never backdated, and provenance cannot be recorded for them.
    f.put("source/src/lib.rs", "pub fn value() -> u32 { 2 }\n");
    assert!(restore(&f.0, KEY).unwrap_err().contains("clean tracked"));
    assert!(record(&f.0, KEY).unwrap_err().contains("clean tracked"));
}
