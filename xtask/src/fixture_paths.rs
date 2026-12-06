//! Source check for fixture roots: use the unique directory owner instead of a PID temp path.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use syn::spanned::Spanned;
use syn::visit::{self, Visit};

// Owner, 2026-12-06: these test fixtures are hashed as measuring sources. Migrate them
// once atl-108.12 makes the measuring digest skip cfg(test) code; keep pins.toml unchanged.
const DEFERRED_PID_FIXTURES: &[(&str, &str)] = &[
    ("crates/atlas-shared/src/lib.rs", "atl-108.12"),
    ("crates/atlas-external/src/constants.rs", "atl-108.12"),
];

/// Rust code with comments and literals blanked, preserving offsets and line numbers. In
/// particular, the control's source literal must not itself count as a fixture in this file.
fn code(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut out = bytes.to_vec();
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        if bytes[i..].starts_with(b"//") {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
        } else if bytes[i..].starts_with(b"/*") {
            i += 2;
            let mut depth = 1;
            while i < bytes.len() && depth > 0 {
                if bytes[i..].starts_with(b"/*") {
                    depth += 1;
                    i += 2;
                } else if bytes[i..].starts_with(b"*/") {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
        } else if bytes[i] == b'r'
            && bytes[i + 1..].iter().take_while(|b| **b == b'#').count() + i + 1 < bytes.len()
            && bytes[i + 1..].iter().find(|b| **b != b'#') == Some(&b'"')
        {
            let hashes = bytes[i + 1..].iter().take_while(|b| **b == b'#').count();
            i += hashes + 2;
            while i < bytes.len() {
                if bytes[i] == b'"'
                    && bytes.get(i + 1..i + 1 + hashes)
                        == Some(&bytes[start + 1..start + 1 + hashes])
                {
                    i += hashes + 1;
                    break;
                }
                i += 1;
            }
        } else if bytes[i] == b'"'
            || (bytes[i] == b'\''
                && (bytes.get(i + 2) == Some(&b'\'')
                    || (bytes.get(i + 1) == Some(&b'\\') && bytes.get(i + 3) == Some(&b'\''))))
        {
            let quote = bytes[i];
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(bytes.len());
                } else if bytes[i] == quote {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
        } else {
            i += 1;
            continue;
        }
        for byte in &mut out[start..i] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
    }
    String::from_utf8(out).expect("blanking whole literals preserves UTF-8")
}

fn test_only(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|attr| {
        attr.path().is_ident("cfg")
            && attr
                .parse_args::<syn::Path>()
                .is_ok_and(|path| path.is_ident("test"))
    })
}

fn module_path(attrs: &[syn::Attribute]) -> Option<PathBuf> {
    attrs.iter().find_map(|attr| {
        if attr.path().is_ident("path") {
            if let syn::Meta::NameValue(value) = &attr.meta {
                if let syn::Expr::Lit(value) = &value.value {
                    if let syn::Lit::Str(value) = &value.lit {
                        return Some(PathBuf::from(value.value()));
                    }
                }
            }
        }
        None
    })
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Finding {
    path: PathBuf,
    line: usize,
    problem: String,
}

#[derive(Default)]
struct ModuleTree {
    // A file included by both production and test roots is production. Its own cfg(test)
    // regions are still checked. In particular, build.rs remains production when a test uses it.
    files: BTreeMap<PathBuf, bool>,
    visited: BTreeSet<(PathBuf, PathBuf, bool)>,
}

impl ModuleTree {
    fn file(&mut self, path: &Path, directory: &Path, test: bool) {
        let path = path
            .canonicalize()
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let directory = directory.to_path_buf();
        let source = std::fs::read_to_string(&path).expect("Rust source");
        let syntax = syn::parse_file(&source).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let test = test || test_only(&syntax.attrs);
        self.files
            .entry(path.clone())
            .and_modify(|previous| *previous &= test)
            .or_insert(test);
        if self.visited.insert((path.clone(), directory.clone(), test)) {
            Modules {
                tree: self,
                path: &path,
                directory,
                inline: false,
                test,
            }
            .visit_file(&syntax);
        }
    }
}

struct Modules<'a> {
    tree: &'a mut ModuleTree,
    path: &'a Path,
    directory: PathBuf,
    inline: bool,
    test: bool,
}

impl<'ast> Visit<'ast> for Modules<'_> {
    fn visit_item_mod(&mut self, module: &'ast syn::ItemMod) {
        let test = self.test || test_only(&module.attrs);
        let name = module.ident.to_string();
        // A path on an external declaration is relative to the containing file. Inside an
        // inline module it is relative to that module's directory, including non-mod.rs stems.
        let base = if self.inline {
            self.directory.as_path()
        } else {
            self.path.parent().unwrap()
        };
        let explicit = module_path(&module.attrs).map(|path| base.join(path));
        if let Some((_, items)) = &module.content {
            let directory = explicit.unwrap_or_else(|| self.directory.join(name));
            let mut child = Modules {
                tree: self.tree,
                path: self.path,
                directory,
                inline: true,
                test,
            };
            for item in items {
                child.visit_item(item);
            }
        } else {
            let (path, directory) = if let Some(path) = explicit {
                // #[path] gives the loaded module ownership of the file's parent directory.
                let directory = path.parent().unwrap().to_path_buf();
                (path, directory)
            } else {
                let directory = self.directory.join(name);
                let flat = directory.with_extension("rs");
                let nested = directory.join("mod.rs");
                assert_ne!(
                    flat.is_file(),
                    nested.is_file(),
                    "{}:{}: expected one module file: {} or {}",
                    self.path.display(),
                    module.ident.span().start().line,
                    flat.display(),
                    nested.display()
                );
                (if flat.is_file() { flat } else { nested }, directory)
            };
            self.tree.file(&path, &directory, test);
        }
    }
}

struct Fixtures<'a> {
    source: &'a str,
    test: bool,
    lines: Vec<usize>,
}

impl Fixtures<'_> {
    fn function(&mut self, attrs: &[syn::Attribute], block: &syn::Block, line: usize) {
        if !(self.test || test_only(attrs) || attrs.iter().any(|a| a.path().is_ident("test"))) {
            return;
        }
        let offset = |at: proc_macro2::LineColumn| {
            self.source
                .split_inclusive('\n')
                .take(at.line - 1)
                .map(str::len)
                .sum::<usize>()
                + at.column
        };
        let span = block.span();
        let body: String = code(&self.source[offset(span.start())..offset(span.end())])
            .split_whitespace()
            .collect();
        if body.contains("temp_dir()") && body.contains("process::id()") {
            self.lines.push(line);
        }
    }
}

impl<'ast> Visit<'ast> for Fixtures<'_> {
    fn visit_item_mod(&mut self, module: &'ast syn::ItemMod) {
        let previous = self.test;
        self.test |= test_only(&module.attrs);
        visit::visit_item_mod(self, module);
        self.test = previous;
    }

    fn visit_item_fn(&mut self, function: &'ast syn::ItemFn) {
        self.function(
            &function.attrs,
            &function.block,
            function.sig.fn_token.span.start().line,
        );
        visit::visit_item_fn(self, function);
    }

    fn visit_impl_item_fn(&mut self, function: &'ast syn::ImplItemFn) {
        self.function(
            &function.attrs,
            &function.block,
            function.sig.fn_token.span.start().line,
        );
        visit::visit_impl_item_fn(self, function);
    }
}

fn violations(path: &Path, source: &str, test: bool) -> Vec<usize> {
    // The owner atomically reserves a fresh name, with a counter and a collision retry.
    if path == Path::new("crates/atlas-testkit/src/temp.rs")
        || DEFERRED_PID_FIXTURES
            .iter()
            .any(|(file, _task)| path == Path::new(file))
    {
        return Vec::new();
    }
    let syntax = syn::parse_file(source).expect("Rust fixture source");
    let mut fixtures = Fixtures {
        source,
        // atlas-testkit deliberately exposes its helpers as a library, for integration tests.
        test: test || path.starts_with("crates/atlas-testkit/src") || test_only(&syntax.attrs),
        lines: Vec::new(),
    };
    fixtures.visit_file(&syntax);
    fixtures.lines
}

fn source_files(directory: &Path, files: &mut BTreeSet<PathBuf>) {
    for entry in std::fs::read_dir(directory).expect("source directory") {
        let entry = entry.expect("source entry");
        let path = entry.path();
        if entry.file_type().expect("source type").is_dir() {
            if !matches!(entry.file_name().to_str(), Some("target" | ".git")) {
                source_files(&path, files);
            }
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            files.insert(path.canonicalize().expect("source path"));
        }
    }
}

fn scan(root: &Path) -> Vec<Finding> {
    let root = root.canonicalize().expect("workspace root");
    // Cargo supplies every workspace member and target, including explicit paths, src/bin/,
    // tests/, benches/, examples/ and build.rs. Do not mistake every file in src/ for a root.
    let output = std::process::Command::new(crate::tools::cargo())
        .args([
            "metadata",
            "--offline",
            "--no-deps",
            "--format-version",
            "1",
        ])
        .arg("--manifest-path")
        .arg(root.join("Cargo.toml"))
        .output()
        .expect("cargo metadata");
    assert!(
        output.status.success(),
        "cargo metadata: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let metadata: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let mut tree = ModuleTree::default();
    let mut files = BTreeSet::new();
    for package in metadata["packages"].as_array().unwrap() {
        if !metadata["workspace_members"]
            .as_array()
            .unwrap()
            .contains(&package["id"])
        {
            continue;
        }
        let manifest = Path::new(package["manifest_path"].as_str().unwrap());
        source_files(manifest.parent().unwrap(), &mut files);
        for target in package["targets"].as_array().unwrap() {
            let path = Path::new(target["src_path"].as_str().unwrap());
            let test = target["kind"]
                .as_array()
                .unwrap()
                .iter()
                .any(|kind| kind == "test" || kind == "bench");
            tree.file(path, path.parent().unwrap(), test);
        }
    }
    // rustc entry points are roots too, declared once in workspace metadata. They remain
    // production roots whose cfg(test) regions and test-only modules must still be checked.
    if let Some(roots) = metadata["metadata"].get("standalone-rust-roots") {
        for entry in roots.as_array().expect("standalone-rust-roots array") {
            let path = root.join(entry.as_str().expect("standalone Rust root path"));
            source_files(path.parent().unwrap(), &mut files);
            tree.file(&path, path.parent().unwrap(), false);
        }
    }
    // A standalone root can also import modules outside every Cargo package directory.
    files.extend(tree.files.keys().cloned());
    let mut found = Vec::new();
    for path in files {
        let relative = path.strip_prefix(&root).expect("source in workspace");
        let Some(test) = tree.files.get(&path) else {
            found.push(Finding {
                path: relative.to_path_buf(),
                line: 1,
                problem: "Rust source is unreachable from any crate root".into(),
            });
            continue;
        };
        let source = std::fs::read_to_string(&path).expect("Rust source");
        found.extend(
            violations(relative, &source, *test)
                .into_iter()
                .map(|line| Finding {
                    path: relative.to_path_buf(),
                    line,
                    problem: "PID temporary fixtures must use TempDir".into(),
                }),
        );
    }
    found.sort();
    found
}

const BROKEN: &str = r#"fn fixture() -> std::path::PathBuf {
    let tmp = std::env::temp_dir();
    tmp.join(format!("atlas-planted-{}", std::process::id()))
}"#;
const REPAIRED: &str = r#"fn fixture() -> atlas_testkit::temp::TempDir {
    atlas_testkit::temp::TempDir::new().unwrap()
}"#;

fn plant(root: &Path, path: &str, source: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, source).unwrap();
}

fn planted_crate() -> atlas_testkit::temp::TempDir {
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    plant(
        &root,
        "Cargo.toml",
        "[package]\nname = 'planted'\nversion = '0.0.0'\nedition = '2021'\n[workspace]\n",
    );
    plant(&root, "src/lib.rs", "");
    root
}

fn pid_finding(path: &str, line: usize) -> Finding {
    Finding {
        path: PathBuf::from(path),
        line,
        problem: "PID temporary fixtures must use TempDir".into(),
    }
}

#[test]
fn fixtures_use_unique_directories_with_a_planted_pid_path_control() {
    let found = scan(&crate::tools::root());
    assert!(found.is_empty(), "fixture source check: {found:#?}");

    let root = planted_crate();
    plant(&root, "tests/planted.rs", BROKEN);
    assert_eq!(scan(&root), vec![pid_finding("tests/planted.rs", 1)]);
    plant(&root, "tests/planted.rs", REPAIRED);
    assert!(scan(&root).is_empty());

    // A standalone test function is checked, while the same production function is out of scope.
    let path = Path::new("src/lib.rs");
    assert!(violations(path, BROKEN, false).is_empty());
    assert_eq!(
        violations(path, &format!("#[cfg( test )]\n{BROKEN}"), false),
        vec![2]
    );
    assert_eq!(
        violations(path, &format!("#[test]\n{BROKEN}"), false),
        vec![2]
    );
}

#[test]
fn parent_declared_test_helpers_are_checked_with_a_production_module_control() {
    let root = planted_crate();
    plant(&root, "src/lib.rs", "mod commands;");
    plant(&root, "src/commands.rs", "mod review;");
    let parent = "src/commands/review/mod.rs";
    let helper = "src/commands/review/ownership_tests.rs";
    plant(&root, parent, "#[cfg(test)] mod ownership_tests;");
    plant(&root, helper, BROKEN);
    assert_eq!(scan(&root), vec![pid_finding(helper, 1)]);

    // Review's regression: only its parent's declaration tells the compiler this is test code.
    plant(&root, parent, "mod ownership_tests;");
    assert!(scan(&root).is_empty());
    plant(&root, parent, "#[cfg(test)] mod ownership_tests;");
    plant(&root, helper, REPAIRED);
    assert!(scan(&root).is_empty());
}

#[test]
fn path_modules_inherit_test_context_with_production_and_repaired_controls() {
    let root = planted_crate();
    let declaration = r#"#[path = "fixtures/renamed.rs"] mod helper;"#;
    plant(&root, "src/lib.rs", &format!("#[cfg(test)]\n{declaration}"));
    plant(&root, "src/fixtures/renamed.rs", "mod child;");
    // A #[path] module owns its file's parent, rather than a directory named `renamed`.
    let helper = "src/fixtures/child.rs";
    plant(&root, helper, BROKEN);
    assert_eq!(scan(&root), vec![pid_finding(helper, 1)]);
    plant(&root, "src/lib.rs", declaration);
    assert!(scan(&root).is_empty());
    plant(&root, "src/lib.rs", &format!("#[cfg(test)]\n{declaration}"));
    plant(&root, helper, REPAIRED);
    assert!(scan(&root).is_empty());
}

#[test]
fn nested_test_modules_propagate_context_with_a_production_control() {
    let root = planted_crate();
    plant(&root, "src/lib.rs", "mod outer;");
    let nested = r#"mod middle {
        #[cfg(test)] mod inner {
            #[path = "renamed.rs"] mod helper;
        }
    }"#;
    plant(&root, "src/outer.rs", nested);
    let helper = "src/outer/middle/inner/renamed.rs";
    plant(&root, helper, BROKEN);
    assert_eq!(scan(&root), vec![pid_finding(helper, 1)]);
    plant(&root, "src/outer.rs", &nested.replace("#[cfg(test)]", ""));
    assert!(scan(&root).is_empty());

    // Inline helpers inherit the same enclosing context, without leaking it to sibling modules.
    plant(
        &root,
        "src/outer.rs",
        &format!("{nested}\n#[cfg(test)] mod tests {{ mod nested {{\n{BROKEN}\n}} }}\nmod production {{\n{BROKEN}\n}}"),
    );
    assert_eq!(
        scan(&root),
        vec![pid_finding(helper, 1), pid_finding("src/outer.rs", 7)]
    );
}

#[test]
fn unreachable_source_is_reported_with_a_reachable_control() {
    let root = planted_crate();
    // No PID fixture needed: even harmless unreachable Rust must be reported.
    plant(&root, "src/orphan.rs", "fn harmless() {}");
    assert_eq!(
        scan(&root),
        vec![Finding {
            path: PathBuf::from("src/orphan.rs"),
            line: 1,
            problem: "Rust source is unreachable from any crate root".into(),
        }]
    );
    plant(&root, "src/lib.rs", "mod orphan;");
    assert!(scan(&root).is_empty());
}

#[test]
fn standalone_roots_are_walked_with_undeclared_and_orphan_controls() {
    let root = planted_crate();
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    plant(
        &root,
        "Cargo.toml",
        &format!("{manifest}\n[workspace.metadata]\nstandalone-rust-roots = ['tools/worker.rs']\n"),
    );
    let worker = "tools/worker.rs";
    let helper = "tools/helper.rs";
    plant(
        &root,
        worker,
        &format!("#[cfg(test)] mod helper;\n#[test]\n{BROKEN}"),
    );
    plant(&root, helper, BROKEN);
    assert_eq!(
        scan(&root),
        vec![pid_finding(helper, 1), pid_finding(worker, 3)]
    );
    // Repairing both the root's fixture and its test module clears the PID findings.
    plant(
        &root,
        worker,
        &format!("#[cfg(test)] mod helper;\n#[test]\n{REPAIRED}"),
    );
    plant(&root, helper, REPAIRED);
    assert!(scan(&root).is_empty());

    let unreachable = |path: &str| Finding {
        path: PathBuf::from(path),
        line: 1,
        problem: "Rust source is unreachable from any crate root".into(),
    };
    // Declaring a root does not exempt other files in its directory from reachability.
    let orphan = "tools/orphan.rs";
    plant(&root, orphan, "fn harmless() {}");
    assert_eq!(scan(&root), vec![unreachable(orphan)]);
    // Removing only the declaration makes the standalone root and its helper unreachable.
    plant(&root, "Cargo.toml", &manifest);
    assert_eq!(
        scan(&root),
        vec![
            unreachable(helper),
            unreachable(orphan),
            unreachable(worker)
        ]
    );
}

#[test]
fn cargo_roots_classify_tests_and_benches_with_production_root_controls() {
    let root = planted_crate();
    for path in [
        "src/lib.rs",
        "src/main.rs",
        "src/bin/worker.rs",
        "src/bin/nested/main.rs",
        "tests/check.rs",
        "benches/bench.rs",
        "examples/demo.rs",
        "build.rs",
    ] {
        plant(&root, path, BROKEN);
    }
    assert_eq!(
        scan(&root),
        vec![
            pid_finding("benches/bench.rs", 1),
            pid_finding("tests/check.rs", 1),
        ]
    );
    // Removing the PID helpers from the test roots clears the check; production stays in scope
    // only for reachability, including build.rs also imported by the integration test.
    plant(&root, "benches/bench.rs", REPAIRED);
    plant(
        &root,
        "tests/check.rs",
        &format!("#[path = \"../build.rs\"] mod build;\n{REPAIRED}"),
    );
    assert!(scan(&root).is_empty());
}

#[test]
fn measuring_fixture_exceptions_are_exact_files_with_unlisted_file_controls() {
    let broken = format!("#[cfg(test)]\nmod tests {{\n{BROKEN}\n}}");
    for (file, task) in DEFERRED_PID_FIXTURES {
        assert_eq!(*task, "atl-108.12");
        let path = Path::new(file);
        assert!(violations(path, &broken, false).is_empty());
        // The identical fixture in a sibling file is not deferred by the directory's exception.
        let control = path.with_file_name("unlisted.rs");
        assert_eq!(violations(&control, &broken, false), vec![3]);
    }
}
