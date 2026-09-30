//! The dependency rules of docs/architecture.md, held over `cargo metadata`.

use std::process::Command;

use serde_json::Value;

/// The workspace's crates by layer.
const DOMAIN: &[&str] = &[
    "atlas-project",
    "atlas-measure",
    "atlas-choices",
    "atlas-decomp",
    "atlas-generate",
    "atlas-external",
    "atlas-image",
    "atlas-probe",
];
const ABOVE_DOMAIN: &[&str] = &[
    "atlas-app",
    "atlas-api",
    "atlas-ui",
    "atlas-fake",
    "atlas-cli",
    "orbatlas",
];

pub fn run() -> Result<(), String> {
    let out = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "cargo metadata: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    let metadata: Value =
        serde_json::from_slice(&out.stdout).map_err(|e| format!("cargo metadata: {e}"))?;
    let broken = violations(&metadata);
    if broken.is_empty() {
        println!("check-deps: every rule holds");
        Ok(())
    } else {
        Err(format!("check-deps:\n  {}", broken.join("\n  ")))
    }
}

/// One declared dependency of a workspace crate on another.
struct Edge<'a> {
    from: &'a str,
    to: &'a str,
    /// `normal`, `dev` or `build`.
    kind: &'a str,
}

fn edges(metadata: &Value) -> Vec<Edge<'_>> {
    let packages = metadata["packages"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let ours: Vec<&str> = packages.iter().filter_map(|p| p["name"].as_str()).collect();
    let mut edges = Vec::new();
    for p in packages {
        let Some(from) = p["name"].as_str() else {
            continue;
        };
        for d in p["dependencies"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[])
        {
            let Some(to) = d["name"].as_str() else {
                continue;
            };
            if ours.contains(&to) {
                edges.push(Edge {
                    from,
                    to,
                    kind: d["kind"].as_str().unwrap_or("normal"),
                });
            }
        }
    }
    edges
}

/// Every edge that breaks a rule, in words.
pub fn violations(metadata: &Value) -> Vec<String> {
    let mut broken = Vec::new();
    for e in edges(metadata) {
        let why = match e.from {
            // Rule 1. Its tests run over atlas-fake, the recorded answers, as a dev-dependency.
            "atlas-ui" if e.to == "atlas-api" => None,
            "atlas-ui" if e.to == "atlas-fake" && e.kind == "dev" => None,
            "atlas-ui" => Some("atlas-ui depends on atlas-api and nothing else of ours"),
            // Rule 2.
            "atlas-api" => Some("atlas-api depends on nothing of ours"),
            // Rule 4.
            "atlas-probe" => Some("atlas-probe depends on nothing of ours"),
            from if DOMAIN.contains(&from) && ABOVE_DOMAIN.contains(&e.to) => {
                Some("a domain crate never depends on atlas-app, atlas-api or a front end")
            }
            _ => None,
        };
        if let Some(why) = why {
            broken.push(format!("{} -> {} ({}): {why}", e.from, e.to, e.kind));
        }
    }
    broken
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn workspace() -> Value {
        let out = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
            .args(["metadata", "--format-version", "1", "--no-deps"])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .expect("cargo metadata runs");
        assert!(out.status.success());
        serde_json::from_slice(&out.stdout).expect("cargo metadata is JSON")
    }

    /// The workspace's metadata with one more dependency declared.
    fn with_edge(mut metadata: Value, from: &str, to: &str, kind: Value) -> Value {
        let packages = metadata["packages"].as_array_mut().expect("packages");
        let p = packages
            .iter_mut()
            .find(|p| p["name"] == from)
            .expect("the crate is a member");
        p["dependencies"]
            .as_array_mut()
            .expect("dependencies")
            .push(json!({"name": to, "kind": kind}));
        metadata
    }

    #[test]
    fn the_workspace_keeps_every_rule() {
        assert_eq!(violations(&workspace()), Vec::<String>::new());
    }

    #[test]
    fn control_atlas_ui_on_atlas_app_is_refused() {
        let broken = violations(&with_edge(
            workspace(),
            "atlas-ui",
            "atlas-app",
            Value::Null,
        ));
        assert_eq!(
            broken,
            vec!["atlas-ui -> atlas-app (normal): atlas-ui depends on atlas-api and nothing else of ours"]
        );
    }

    #[test]
    fn control_atlas_ui_on_atlas_fake_outside_its_tests_is_refused() {
        let broken = violations(&with_edge(
            workspace(),
            "atlas-ui",
            "atlas-fake",
            Value::Null,
        ));
        assert_eq!(broken.len(), 1, "{broken:?}");
    }

    #[test]
    fn control_atlas_api_on_anything_of_ours_is_refused() {
        let broken = violations(&with_edge(
            workspace(),
            "atlas-api",
            "atlas-probe",
            json!("dev"),
        ));
        assert_eq!(
            broken,
            vec!["atlas-api -> atlas-probe (dev): atlas-api depends on nothing of ours"]
        );
    }

    #[test]
    fn control_a_domain_crate_on_atlas_app_is_refused() {
        let broken = violations(&with_edge(
            workspace(),
            "atlas-decomp",
            "atlas-app",
            Value::Null,
        ));
        assert_eq!(broken.len(), 1, "{broken:?}");
    }
}
