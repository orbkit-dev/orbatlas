//! Source check for fixture roots: use the unique directory owner instead of a PID temp path.
use std::path::{Path, PathBuf};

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

fn block_end(code: &str, start: usize) -> usize {
    let mut depth = 0;
    for (offset, byte) in code.as_bytes()[start..].iter().enumerate() {
        match byte {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return start + offset + 1;
                }
            }
            _ => {}
        }
    }
    panic!("unclosed source block");
}

fn violations(path: &Path, source: &str) -> Vec<usize> {
    // The owner itself atomically reserves a fresh name, with a counter and a collision retry.
    if path == Path::new("crates/atlas-testkit/src/temp.rs") {
        return Vec::new();
    }
    if DEFERRED_PID_FIXTURES
        .iter()
        .any(|(file, _task)| path == Path::new(file))
    {
        return Vec::new();
    }
    let code = code(source);
    let fixture_file = path.components().any(|part| part.as_os_str() == "tests")
        || path
            .to_string_lossy()
            .starts_with("crates/atlas-testkit/src/");
    let offsets: Vec<_> = code
        .bytes()
        .enumerate()
        .filter_map(|(at, byte)| (!byte.is_ascii_whitespace()).then_some(at))
        .collect();
    let compact =
        String::from_utf8(offsets.iter().map(|at| code.as_bytes()[*at]).collect()).unwrap();
    let test_blocks: Vec<_> = ["#[cfg(test)]", "#[test]"]
        .into_iter()
        .flat_map(|attribute| compact.match_indices(attribute))
        .filter_map(|(at, _)| {
            let at = offsets[at];
            let start = at + code[at..].find('{')?;
            Some((at, block_end(&code, start)))
        })
        .collect();
    code.match_indices("fn ")
        .filter_map(|(at, _)| {
            let start = at + code[at..].find('{')?;
            let end = block_end(&code, start);
            let test = fixture_file || test_blocks.iter().any(|(a, b)| *a <= at && at < *b);
            let body: String = code[start..end].split_whitespace().collect();
            (test && body.contains("temp_dir()") && body.contains("process::id()"))
                .then(|| source[..at].bytes().filter(|b| *b == b'\n').count() + 1)
        })
        .collect()
}

fn scan(root: &Path, relative: &Path) -> Vec<(PathBuf, usize)> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(root.join(relative)).expect("source directory") {
        let entry = entry.expect("source entry");
        let path = relative.join(entry.file_name());
        if entry.file_type().expect("source type").is_dir() {
            found.extend(scan(root, &path));
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            let source = std::fs::read_to_string(entry.path()).expect("Rust source");
            found.extend(
                violations(&path, &source)
                    .into_iter()
                    .map(|line| (path.clone(), line)),
            );
        }
    }
    found.sort();
    found
}

#[test]
fn fixtures_use_unique_directories_with_a_planted_pid_path_control() {
    let root = crate::tools::root();
    let mut found = scan(&root, Path::new("crates"));
    found.extend(scan(&root, Path::new("xtask")));
    assert!(
        found.is_empty(),
        "PID temporary fixtures must use TempDir: {found:?}"
    );

    let plant = atlas_testkit::temp::TempDir::new().unwrap();
    std::fs::create_dir(plant.join("tests")).unwrap();
    let broken = r#"fn fixture() -> std::path::PathBuf {
        let tmp = std::env::temp_dir();
        tmp.join(format!("atlas-planted-{}", std::process::id()))
    }"#;
    std::fs::write(plant.join("tests/planted.rs"), broken).unwrap();
    assert_eq!(
        scan(&plant, Path::new("tests")),
        vec![(PathBuf::from("tests/planted.rs"), 1)]
    );
    // The same check reaches source test modules, and leaves production paths out of scope.
    let path = Path::new("crates/example/src/lib.rs");
    assert!(violations(path, broken).is_empty());
    assert_eq!(
        violations(path, &format!("#[cfg(test)] mod tests {{\n{broken}\n}}")),
        vec![2]
    );
    assert_eq!(
        violations(path, &format!("#[cfg( test )]\n{broken}")),
        vec![2]
    );
    assert_eq!(violations(path, &format!("#[test]\n{broken}")), vec![2]);
    let repaired = r#"fn fixture() -> atlas_testkit::temp::TempDir {
        atlas_testkit::temp::TempDir::new().unwrap()
    }"#;
    std::fs::write(plant.join("tests/planted.rs"), repaired).unwrap();
    assert!(scan(&plant, Path::new("tests")).is_empty());
}

#[test]
fn measuring_fixture_exceptions_are_exact_files_with_unlisted_file_controls() {
    let plant = atlas_testkit::temp::TempDir::new().unwrap();
    let broken = r#"#[cfg(test)]
mod tests {
    fn fixture() -> std::path::PathBuf {
        std::env::temp_dir().join(format!("atlas-planted-{}", std::process::id()))
    }
}"#;
    for (file, task) in DEFERRED_PID_FIXTURES {
        assert_eq!(*task, "atl-108.12");
        let path = Path::new(file);
        std::fs::create_dir_all(plant.join(path.parent().unwrap())).unwrap();
        std::fs::write(plant.join(path), broken).unwrap();
        assert!(violations(path, broken).is_empty());
        // The identical fixture in a sibling file is not deferred by the directory's exception.
        let control = path.with_file_name("unlisted.rs");
        std::fs::write(plant.join(&control), broken).unwrap();
        assert_eq!(violations(&control, broken), vec![3]);
    }
    assert_eq!(
        scan(&plant, Path::new("crates")),
        vec![
            (PathBuf::from("crates/atlas-external/src/unlisted.rs"), 3),
            (PathBuf::from("crates/atlas-shared/src/unlisted.rs"), 3),
        ]
    );
}
