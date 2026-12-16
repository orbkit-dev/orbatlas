//! GitHub status functions are valid only in `if:`, never in interpolated env/run/with values.
use std::fs;
use std::ops::Range;
use std::path::Path;

pub(crate) fn check(directory: &Path) -> Result<(), String> {
    for entry in fs::read_dir(directory).map_err(|e| format!("{}: {e}", directory.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.is_dir() {
            check(&path)?;
        } else if path
            .extension()
            .is_some_and(|ext| ext == "yml" || ext == "yaml")
        {
            let source = fs::read_to_string(&path).map_err(|e| e.to_string())?;
            status_contexts(&source).map_err(|e| format!("{}:{e}", path.display()))?;
        }
    }
    Ok(())
}

/// Recognize block `if:` scalars, including folded/literal and plain continuations.
/// All other expressions are checked conservatively, including flow mappings. Track scalar
/// indentation so shell text resembling an `if:` key cannot grant an exemption inside `run:`.
fn exempt_ranges(source: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut scalar = None;
    let mut offset = 0;
    for line in source.split_inclusive('\n') {
        let text = line.trim_start();
        let indent = line.len() - text.len();
        let in_scalar = scalar.is_some_and(|(level, _)| indent > level);
        let exempt = if in_scalar {
            scalar.unwrap().1
        } else if text.starts_with('#') || text.trim().is_empty() {
            true // YAML comments, unlike shell comments within a scalar, aren't evaluated.
        } else {
            scalar = None;
            let key_text = text.strip_prefix("- ").unwrap_or(text);
            let key_indent = indent + text.len() - key_text.len();
            if let Some((key, value)) = key_text.split_once(':') {
                let is_if = matches!(key, "if" | "'if'" | "\"if\"");
                if !value.trim().is_empty() && !value.trim_start().starts_with('#') {
                    scalar = Some((key_indent, is_if));
                }
                is_if
            } else {
                false
            }
        };
        if exempt {
            ranges.push(offset..offset + line.len());
        }
        offset += line.len();
    }
    ranges
}

/// Scan an expression, skipping GitHub single-quoted strings (escaped by doubling quotes).
/// The returned length includes the closing `}}`; a quoted `}}` cannot end an expression.
fn expression(text: &str) -> Result<(usize, Option<String>), String> {
    let bytes = text.as_bytes();
    let mut at = 0;
    let mut status = None;
    while at < bytes.len() {
        if bytes[at..].starts_with(b"}}") {
            return Ok((at + 2, status));
        }
        if bytes[at] == b'\'' {
            at += 1;
            while at < bytes.len() {
                if bytes[at] == b'\'' {
                    at += 1;
                    if bytes.get(at) != Some(&b'\'') {
                        break;
                    }
                }
                at += 1;
            }
        } else if bytes[at].is_ascii_alphabetic() || bytes[at] == b'_' {
            let start = at;
            while at < bytes.len() && (bytes[at].is_ascii_alphanumeric() || bytes[at] == b'_') {
                at += 1;
            }
            let token = text[start..at].to_ascii_lowercase();
            if matches!(
                token.as_str(),
                "success" | "failure" | "cancelled" | "always"
            ) && text[at..].trim_start().starts_with('(')
            {
                status = Some(token);
            }
        } else {
            at += 1;
        }
    }
    Err("unterminated GitHub expression".into())
}

fn status_contexts(source: &str) -> Result<(), String> {
    let exempt = exempt_ranges(source);
    let mut offset = 0;
    while let Some(start) = source[offset..].find("${{") {
        let start = offset + start;
        let line = source[..start].bytes().filter(|&b| b == b'\n').count() + 1;
        // A YAML comment can contain arbitrary prose rather than a complete expression.
        let line_start = source[..start].rfind('\n').map_or(0, |n| n + 1);
        if source[line_start..start].trim_start().starts_with('#')
            && exempt.iter().any(|range| range.contains(&start))
        {
            offset = source[start..]
                .find('\n')
                .map_or(source.len(), |n| start + n + 1);
            continue;
        }
        let (length, status) =
            expression(&source[start + 3..]).map_err(|e| format!("{line}: {e}"))?;
        if !exempt.iter().any(|range| range.contains(&start)) {
            if let Some(function) = status {
                return Err(format!(
                    "{line}: {function}() is allowed only in an if: key"
                ));
            }
        }
        offset = start + 3 + length;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_testkit::temp::TempDir;

    #[test]
    fn status_functions_require_if_keys_with_controls_for_other_scalars() {
        for function in ["success", "failure", "cancelled", "always"] {
            for allowed in [
                format!("- if: ${{{{ {function}() }}}}\n  run: echo ok\n"),
                format!("- id: phase\n  if: >-\n    ${{{{\n      {function} ()\n    }}}}\n"),
                format!("if: ${{{{ {function}() }}}}\n"),
            ] {
                status_contexts(&allowed).unwrap();
                // Control: moving the same expression out of `if:` must fail.
                assert!(status_contexts(&allowed.replace("if:", "run:")).is_err());
            }
            for forbidden in [
                format!("env:\n  OUTCOME: ${{{{ {function}() && 'failure' || 'success' }}}}\n"),
                format!("with:\n  value: >-\n    ${{{{\n      {function} ()\n    }}}}\n"),
                format!("- run: |\n    if: ${{{{ {function}() }}}}\n"),
                format!("- run: |\n    # ${{{{ {function}() }}}}\n"),
                format!("env: {{ OUTCOME: '${{{{ {function}() }}}}' }}\n"),
                format!("name: ${{{{ format('}}}}', {function}()) }}}}\n"),
                format!(
                    "run: ${{{{ github.sha }}}} ${{{{ {} () }}}}\n",
                    function.to_uppercase()
                ),
            ] {
                let error = status_contexts(&forbidden).unwrap_err();
                assert!(
                    error.contains(&format!("{function}() is allowed only")),
                    "{error}"
                );
            }
        }
        // Ordinary interpolation and quoted status-like text aren't function calls.
        status_contexts("env:\n  VALUE: ${{ format('it''s failure() }}', github.sha) }}\nrun: echo success()\n# ${{ failure()\n").unwrap();
        status_contexts("run: ${{ steps.failure.outputs.always }}\n").unwrap();
        assert!(status_contexts("run: ${{ failure()").is_err());
    }

    #[test]
    fn github_tree_rejects_new_nested_actions_and_workflows() {
        check(&crate::tools::root().join(".github")).unwrap();
        let dir = TempDir::new().unwrap();
        for relative in ["actions/new/action.yml", "workflows/new.yaml"] {
            let path = dir.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, "steps:\n  - if: ${{ always() }}\n    run: echo ok\n").unwrap();
            check(&dir).unwrap();
            // Control: a newly added file anywhere in the tree carries the original defect.
            fs::write(
                &path,
                "env:\n  OUTCOME: ${{ failure() && 'failure' || 'success' }}\n",
            )
            .unwrap();
            let error = check(&dir).unwrap_err();
            assert!(error.contains(relative), "{error}");
            assert!(error.contains(":2: failure()"), "{error}");
            fs::remove_file(path).unwrap();
        }
    }
}
