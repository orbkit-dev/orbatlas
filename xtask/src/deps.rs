//! The dependency rules of docs/architecture.md, held over `cargo metadata`, and the fences
//! deny.toml gives cargo-deny, held equal to [`FENCES`] (ATL-3).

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
    "atlas-format",
];
const ABOVE_DOMAIN: &[&str] = &[
    "atlas-app",
    "atlas-api",
    "atlas-ui",
    "atlas-fake",
    "atlas-cli",
    "orbatlas",
];

/// Who may depend directly on each fenced crate: deny.toml's `[bans] deny` wrappers, the same
/// lists. They change only with a decision (CLAUDE.md).
pub const FENCES: &[(&str, &[&str])] = &[
    // decision-33: only the CLI sends model prompts.
    ("ureq", &["atlas-cli"]),
    // decision-32: the app alone demangles names for display.
    ("cpp_demangle", &["atlas-app"]),
    // decision-6: and xtask, whose `record` asks it over tiny.c; amended (ATL-7.1): and itself, a
    // dev-dependency that turns on its `tiny` for its own tests.
    (
        "atlas-app",
        &["atlas-cli", "orbatlas", "xtask", "atlas-app"],
    ),
    // decision-2 amended: pins.toml and the cache, which the tests locate their inputs by.
    ("atlas-project", &["atlas-app", "atlas-testkit"]),
    ("atlas-measure", &["atlas-app"]),
    (
        "atlas-choices",
        &["atlas-app", "atlas-decomp", "atlas-generate"],
    ),
    ("atlas-decomp", &["atlas-app"]),
    ("atlas-generate", &["atlas-app"]),
    (
        "atlas-external",
        &[
            "atlas-app",
            // decision-4: FreeBSD's syscall table and ps4libdoc's names, which the ingest reads.
            "atlas-measure",
            "atlas-choices",
            "atlas-decomp",
            "atlas-generate",
        ],
    ),
    // decision-5: the images the code view and the cross-references read.
    (
        "atlas-image",
        &["atlas-app", "atlas-decomp", "atlas-measure"],
    ),
    ("atlas-probe", &["atlas-image", "atlas-measure"]),
    // decision-2: the test support, a dev-dependency of these (xtask's bootstrap excepted);
    // decision-16: atlas-project's left out, no edge of the graph used it.
    // decision-2 amended for ATL-107.9: CLI tests use tiny and the unique temp/git helpers.
    (
        "atlas-testkit",
        &[
            "xtask",
            "atlas-app",
            "atlas-cli",
            "atlas-measure",
            "atlas-choices",
            "atlas-decomp",
            "atlas-generate",
            "atlas-external",
            "atlas-image",
            "atlas-format",
        ],
    ),
    // decision-12: the ELF builder and the pinned llvm-objdump, with no platform knowledge, a
    // dev-dependency of these.
    (
        "atlas-elftest",
        &[
            "atlas-probe",
            "atlas-testkit",
            "atlas-image",
            "atlas-measure",
        ],
    ),
    // decision-8: measured/'s and hardware's format and the validator, below every crate that reads
    // or writes it.
    (
        "atlas-format",
        &[
            "atlas-measure",
            "atlas-choices",
            "atlas-generate",
            "atlas-decomp",
            "atlas-app",
        ],
    ),
    // decision-3: the logic shared across layers, below the API; never atlas-probe's. Amended
    // (ATL-7.10): and atlas-project, for the platforms.
    (
        "atlas-shared",
        &[
            "atlas-format",
            "atlas-project",
            "atlas-testkit",
            "atlas-app",
            "atlas-measure",
            "atlas-choices",
            "atlas-decomp",
            "atlas-generate",
            "atlas-external",
            "atlas-image",
        ],
    ),
    // egui and eframe outside atlas-ui and orbatlas, and the egui crates between them;
    // decision-16: egui_dock left, and the allowances no edge of the graph used.
    (
        "egui",
        &[
            "atlas-ui",
            "orbatlas",
            "eframe",
            "egui-winit",
            "egui_extras",
            "egui_glow",
            "egui_kittest",
        ],
    ),
    ("eframe", &["atlas-ui"]),
    ("egui_extras", &["atlas-ui"]),
    ("egui_kittest", &["atlas-ui"]),
    ("egui-winit", &["eframe"]),
    ("egui_glow", &["eframe"]),
    ("egui-wgpu", &["egui_kittest"]),
];

/// deny.toml's `[bans] deny` as (crate, wrappers), in its order.
pub fn deny_fences(deny_toml: &str) -> Result<Vec<(String, Vec<String>)>, String> {
    let value: toml::Table = deny_toml.parse().map_err(|e| format!("deny.toml: {e}"))?;
    let entries = value
        .get("bans")
        .and_then(|b| b.get("deny"))
        .and_then(|d| d.as_array())
        .ok_or("deny.toml has no [bans] deny")?;
    let mut fences = Vec::new();
    for e in entries {
        let name = e
            .get("crate")
            .and_then(|c| c.as_str())
            .ok_or("a deny.toml ban names no crate")?;
        let wrappers = e
            .get("wrappers")
            .and_then(|w| w.as_array())
            .ok_or_else(|| format!("deny.toml's ban of {name} has no wrappers"))?
            .iter()
            .map(|w| w.as_str().map(str::to_string))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| format!("deny.toml's ban of {name}: a wrapper is not a name"))?;
        fences.push((name.to_string(), wrappers));
    }
    Ok(fences)
}

/// Where deny.toml and [`FENCES`] differ, in words.
pub fn fence_differences(deny_toml: &str) -> Result<Vec<String>, String> {
    let deny = deny_fences(deny_toml)?;
    let mut diff = Vec::new();
    for (name, wrappers) in FENCES {
        let mut ours: Vec<&str> = wrappers.to_vec();
        ours.sort_unstable();
        match deny.iter().find(|(n, _)| n == name) {
            None => diff.push(format!("deny.toml does not ban {name}")),
            Some((_, theirs)) => {
                let mut theirs: Vec<&str> = theirs.iter().map(String::as_str).collect();
                theirs.sort_unstable();
                if theirs != ours {
                    diff.push(format!(
                        "{name}: deny.toml allows {theirs:?}, check-deps allows {ours:?}"
                    ));
                }
            }
        }
    }
    for (name, _) in &deny {
        if !FENCES.iter().any(|(n, _)| n == name) {
            diff.push(format!("deny.toml bans {name}, check-deps does not"));
        }
    }
    Ok(diff)
}

pub fn run() -> Result<(), String> {
    let deny_path = crate::tools::root().join("deny.toml");
    let deny =
        std::fs::read_to_string(&deny_path).map_err(|e| format!("{}: {e}", deny_path.display()))?;
    let diff = fence_differences(&deny)?;
    if !diff.is_empty() {
        return Err(format!(
            "check-deps: deny.toml and FENCES differ:\n  {}",
            diff.join("\n  ")
        ));
    }
    crate::tools::layout().map_err(|e| format!("check-deps: {e}"))?;
    crate::tools::hooks_installed().map_err(|e| format!("check-deps: {e}"))?;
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
    /// A crate of the workspace, not a fenced one from outside.
    ours: bool,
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
            if ours.contains(&to) || FENCES.iter().any(|(n, _)| *n == to) {
                edges.push(Edge {
                    from,
                    to,
                    kind: d["kind"].as_str().unwrap_or("normal"),
                    ours: ours.contains(&to),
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
            _ if !e.ours => None,
            // Rule 1. Its tests run over atlas-fake, the recorded answers, as a dev-dependency.
            "atlas-ui" if e.to == "atlas-api" => None,
            "atlas-ui" if e.to == "atlas-fake" && e.kind == "dev" => None,
            "atlas-ui" => Some("atlas-ui depends on atlas-api and nothing else of ours"),
            // Rule 2.
            "atlas-api" => Some("atlas-api depends on nothing of ours"),
            // Rule 4. decision-12: but atlas-elftest for its tests, which holds no platform knowledge.
            "atlas-probe" if e.to == "atlas-elftest" && e.kind == "dev" => None,
            "atlas-probe" => Some("atlas-probe depends on nothing of ours"),
            // decision-12: the platform-free test support holds nothing of ours.
            "atlas-elftest" => Some("atlas-elftest depends on nothing of ours"),
            // The project, the store and the pins sit below every other crate (ATL-5.2), on
            // atlas-shared alone (decision-3 amended, ATL-7.10: the platforms, one list).
            "atlas-project" if e.to == "atlas-shared" && e.kind == "normal" => None,
            "atlas-project" => Some("atlas-project depends on atlas-shared alone of ours"),
            // decision-2: the test support holds nothing of ours, and is only ever a
            // dev-dependency, but of xtask, whose bootstrap fills the paths it names.
            // decision-3: but atlas-shared, the one copy of the NID and sha256.
            "atlas-testkit" if e.to == "atlas-shared" && e.kind == "normal" => None,
            // decision-2 amended: and atlas-project, where pins.toml and the cache are read.
            "atlas-testkit" if e.to == "atlas-project" && e.kind == "normal" => None,
            // decision-12: and atlas-elftest for its tests, which hold its llvm-objdump to `pins`.
            "atlas-testkit" if e.to == "atlas-elftest" && e.kind == "dev" => None,
            "atlas-testkit" => Some("atlas-testkit depends on nothing of ours"),
            "atlas-shared" => Some("atlas-shared depends on nothing of ours"),
            // decision-8: the format sits on atlas-shared alone, and its tests on atlas-testkit.
            "atlas-format" if e.to == "atlas-shared" && e.kind == "normal" => None,
            "atlas-format" if e.to == "atlas-testkit" && e.kind == "dev" => None,
            "atlas-format" => Some("atlas-format depends on atlas-shared alone of ours"),
            // decision-6 amended: a crate on itself only turns its own features on, for its tests.
            from if from == e.to && e.kind != "dev" => {
                Some("a crate depends on itself only as a dev-dependency")
            }
            from if e.to == "atlas-testkit" && e.kind != "dev" && from != "xtask" => {
                Some("atlas-testkit is a dev-dependency only")
            }
            _ if e.to == "atlas-elftest" && e.kind != "dev" => {
                Some("atlas-elftest is a dev-dependency only")
            }
            from if DOMAIN.contains(&from) && ABOVE_DOMAIN.contains(&e.to) => {
                Some("a domain crate never depends on atlas-app, atlas-api or a front end")
            }
            _ => None,
        };
        if let Some(why) = why {
            broken.push(format!("{} -> {} ({}): {why}", e.from, e.to, e.kind));
        }
        if let Some((_, wrappers)) = FENCES.iter().find(|(n, _)| *n == e.to) {
            if !wrappers.contains(&e.from) {
                broken.push(format!(
                    "{} -> {} ({}): only {} may depend on {}",
                    e.from,
                    e.to,
                    e.kind,
                    wrappers.join(", "),
                    e.to
                ));
            }
        }
    }
    broken.extend(tiny_holders(metadata));
    broken
}

/// decision-6 amended: atlas-app's `tiny` (the synthetic project of tiny.c) is turned on by
/// xtask's `record` and atlas-app's own tests; ATL-107.9 explicitly requires CLI tests over tiny.
/// The CLI's normal dependency still cannot turn it on.
fn tiny_holders(metadata: &Value) -> Vec<String> {
    let mut broken = Vec::new();
    for p in metadata["packages"].as_array().into_iter().flatten() {
        let from = p["name"].as_str().unwrap_or("");
        for d in p["dependencies"].as_array().into_iter().flatten() {
            let kind = d["kind"].as_str().unwrap_or("normal");
            let tiny = d["features"]
                .as_array()
                .is_some_and(|f| f.iter().any(|f| f == "tiny"));
            let allowed =
                from == "xtask" || (matches!(from, "atlas-app" | "atlas-cli") && kind == "dev");
            if d["name"] == "atlas-app" && tiny && !allowed {
                broken.push(format!(
                    "{from} -> atlas-app ({kind}): only xtask, atlas-app's tests and atlas-cli's tests turn on \
                     atlas-app's tiny"
                ));
            }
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

    /// decision-33: the blocking HTTP client belongs to the CLI alone, including tests.
    #[test]
    fn ureq_is_allowed_only_in_atlas_cli_with_controls() {
        assert_eq!(
            violations(&with_edge(workspace(), "atlas-cli", "ureq", Value::Null)),
            Vec::<String>::new()
        );
        for from in DOMAIN
            .iter()
            .chain(ABOVE_DOMAIN)
            .chain(["xtask"].iter())
            .filter(|from| **from != "atlas-cli")
        {
            for kind in [Value::Null, json!("dev")] {
                let broken = violations(&with_edge(workspace(), from, "ureq", kind));
                assert!(
                    broken
                        .iter()
                        .any(|b| b.ends_with("only atlas-cli may depend on ureq")),
                    "{from}: {broken:?}"
                );
            }
        }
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
            vec![
                "atlas-ui -> atlas-app (normal): atlas-ui depends on atlas-api and nothing else of ours",
                "atlas-ui -> atlas-app (normal): only atlas-cli, orbatlas, xtask, atlas-app may depend on atlas-app",
            ]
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
            vec![
                "atlas-api -> atlas-probe (dev): atlas-api depends on nothing of ours",
                "atlas-api -> atlas-probe (dev): only atlas-image, atlas-measure may depend on atlas-probe",
            ]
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
        assert_eq!(broken.len(), 2, "{broken:?}");
    }

    /// decision-3 amended (ATL-7.10): atlas-project holds atlas-shared, for the one list of
    /// platforms, and nothing else of ours; the workspace keeps the rules with that edge. The
    /// controls: the same edge from another crate atlas-shared's fence does not list (atlas-ui), and
    /// a dev edge of atlas-project's on it, are refused.
    #[test]
    fn atlas_project_sits_on_atlas_shared_alone() {
        let metadata = workspace();
        let ours: Vec<(&str, &str)> = edges(&metadata)
            .iter()
            .filter(|e| e.ours && e.from == "atlas-project")
            .map(|e| (e.to, e.kind))
            .collect();
        assert_eq!(ours, vec![("atlas-shared", "normal")]);
        assert_eq!(violations(&metadata), Vec::<String>::new());
        let broken = violations(&with_edge(
            workspace(),
            "atlas-ui",
            "atlas-shared",
            Value::Null,
        ));
        assert!(
            broken
                .iter()
                .any(|b| b.contains("may depend on atlas-shared")),
            "{broken:?}"
        );
        let broken = violations(&with_edge(
            workspace(),
            "atlas-project",
            "atlas-shared",
            json!("dev"),
        ));
        assert_eq!(
            broken,
            vec!["atlas-project -> atlas-shared (dev): atlas-project depends on atlas-shared alone of ours"]
        );
    }

    #[test]
    fn control_atlas_project_on_another_domain_crate_is_refused() {
        let broken = violations(&with_edge(
            workspace(),
            "atlas-project",
            "atlas-external",
            json!("dev"),
        ));
        assert_eq!(
            broken,
            vec![
                "atlas-project -> atlas-external (dev): atlas-project depends on atlas-shared alone of ours",
                "atlas-project -> atlas-external (dev): only atlas-app, atlas-measure, atlas-choices, atlas-decomp, atlas-generate may depend on atlas-external",
            ]
        );
    }

    #[test]
    fn control_egui_outside_the_front_end_is_refused() {
        let broken = violations(&with_edge(workspace(), "atlas-api", "egui", Value::Null));
        assert_eq!(
            broken,
            vec![format!(
                "atlas-api -> egui (normal): only {} may depend on egui",
                FENCES
                    .iter()
                    .find(|(n, _)| *n == "egui")
                    .unwrap()
                    .1
                    .join(", ")
            )]
        );
    }

    #[test]
    fn control_a_domain_crate_outside_its_fence_is_refused() {
        // atlas-cli may hold atlas-app, not a domain crate past it.
        let broken = violations(&with_edge(
            workspace(),
            "atlas-cli",
            "atlas-probe",
            Value::Null,
        ));
        assert_eq!(
            broken,
            vec!["atlas-cli -> atlas-probe (normal): only atlas-image, atlas-measure may depend on atlas-probe"]
        );
    }

    /// ATL-5.5: atlas-image holds atlas-probe, atlas-shared (decision-3), and atlas-testkit and
    /// atlas-elftest (decision-12) for its tests, and nothing else of ours: it is where the platform lives, below everything that reads an image.
    #[test]
    fn atlas_image_holds_atlas_probe_and_its_tests_atlas_testkit() {
        let metadata = workspace();
        let mut ours: Vec<(&str, &str)> = edges(&metadata)
            .into_iter()
            .filter(|e| e.ours && e.from == "atlas-image")
            .map(|e| (e.to, e.kind))
            .collect();
        ours.sort();
        assert_eq!(
            ours,
            vec![
                ("atlas-elftest", "dev"),
                ("atlas-probe", "normal"),
                ("atlas-shared", "normal"),
                ("atlas-testkit", "dev")
            ]
        );
    }

    /// The control: atlas-image on any other domain crate breaks a fence.
    #[test]
    fn control_atlas_image_on_another_domain_crate_is_refused() {
        for to in DOMAIN
            .iter()
            .filter(|d| !matches!(**d, "atlas-image" | "atlas-probe"))
        {
            let broken = violations(&with_edge(workspace(), "atlas-image", to, Value::Null));
            assert!(
                broken
                    .iter()
                    .any(|b| b.starts_with(&format!("atlas-image -> {to} (normal): only "))),
                "{to}: {broken:?}"
            );
        }
    }

    /// ATL-5.6: atlas-choices holds atlas-external and atlas-shared, and atlas-testkit for its tests,
    /// and nothing else of ours: what a person chose is held to measured/ as it is written, never
    /// through the crate that writes it.
    #[test]
    fn atlas_choices_holds_atlas_external_atlas_shared_and_its_tests_atlas_testkit() {
        let metadata = workspace();
        let mut ours: Vec<(&str, &str)> = edges(&metadata)
            .into_iter()
            .filter(|e| e.ours && e.from == "atlas-choices")
            .map(|e| (e.to, e.kind))
            .collect();
        ours.sort();
        assert_eq!(
            ours,
            vec![
                ("atlas-external", "normal"),
                ("atlas-format", "normal"),
                ("atlas-shared", "normal"),
                ("atlas-testkit", "dev")
            ]
        );
    }

    /// The control: atlas-choices on any other domain crate breaks a fence, for its tests too.
    #[test]
    fn control_atlas_choices_on_another_domain_crate_is_refused() {
        for to in DOMAIN
            .iter()
            .filter(|d| !matches!(**d, "atlas-choices" | "atlas-external" | "atlas-format"))
        {
            for kind in [Value::Null, json!("dev")] {
                let broken = violations(&with_edge(workspace(), "atlas-choices", to, kind.clone()));
                assert!(
                    broken
                        .iter()
                        .any(|b| b.starts_with(&format!("atlas-choices -> {to} ("))
                            && b.contains(": only ")),
                    "{to} {kind}: {broken:?}"
                );
            }
        }
    }

    /// ATL-5.8: atlas-decomp holds atlas-image, atlas-choices, atlas-external, atlas-shared and
    /// atlas-format (decision-8), and atlas-testkit for its tests, and nothing else of ours: what
    /// the generator declares reaches it through a trait atlas-app implements, never through
    /// atlas-generate.
    #[test]
    fn atlas_decomp_holds_the_image_the_choices_the_external_and_the_shared() {
        let metadata = workspace();
        let mut ours: Vec<(&str, &str)> = edges(&metadata)
            .into_iter()
            .filter(|e| e.ours && e.from == "atlas-decomp")
            .map(|e| (e.to, e.kind))
            .collect();
        ours.sort();
        assert_eq!(
            ours,
            vec![
                ("atlas-choices", "normal"),
                ("atlas-external", "normal"),
                ("atlas-format", "normal"),
                ("atlas-image", "normal"),
                ("atlas-shared", "normal"),
                ("atlas-testkit", "dev")
            ]
        );
    }

    /// The control: atlas-decomp on any other domain crate breaks a fence, for its tests too.
    #[test]
    fn control_atlas_decomp_on_another_domain_crate_is_refused() {
        for to in DOMAIN.iter().filter(|d| {
            !matches!(
                **d,
                "atlas-decomp"
                    | "atlas-image"
                    | "atlas-choices"
                    | "atlas-external"
                    | "atlas-format"
            )
        }) {
            for kind in [Value::Null, json!("dev")] {
                let broken = violations(&with_edge(workspace(), "atlas-decomp", to, kind.clone()));
                assert!(
                    broken
                        .iter()
                        .any(|b| b.starts_with(&format!("atlas-decomp -> {to} ("))
                            && b.contains(": only ")),
                    "{to} {kind}: {broken:?}"
                );
            }
        }
    }

    /// ATL-5.9: atlas-generate holds atlas-choices, atlas-external and atlas-shared, and
    /// atlas-testkit for its tests, and nothing else of ours: the headers are generated from
    /// measured/ as it is written, never through the crate that measures, and every pinned tool
    /// reaches it as a parameter.
    #[test]
    fn atlas_generate_holds_the_choices_the_external_and_the_shared() {
        let metadata = workspace();
        let mut ours: Vec<(&str, &str)> = edges(&metadata)
            .into_iter()
            .filter(|e| e.ours && e.from == "atlas-generate")
            .map(|e| (e.to, e.kind))
            .collect();
        ours.sort();
        assert_eq!(
            ours,
            vec![
                ("atlas-choices", "normal"),
                ("atlas-external", "normal"),
                ("atlas-format", "normal"),
                ("atlas-shared", "normal"),
                ("atlas-testkit", "dev")
            ]
        );
    }

    /// The control: atlas-generate on any other domain crate breaks a fence, for its tests too.
    #[test]
    fn control_atlas_generate_on_another_domain_crate_is_refused() {
        for to in DOMAIN.iter().filter(|d| {
            !matches!(
                **d,
                "atlas-generate" | "atlas-choices" | "atlas-external" | "atlas-format"
            )
        }) {
            for kind in [Value::Null, json!("dev")] {
                let broken =
                    violations(&with_edge(workspace(), "atlas-generate", to, kind.clone()));
                assert!(
                    broken
                        .iter()
                        .any(|b| b.starts_with(&format!("atlas-generate -> {to} ("))
                            && b.contains(": only ")),
                    "{to} {kind}: {broken:?}"
                );
            }
        }
    }

    /// ATL-5.7: atlas-measure holds atlas-probe and atlas-image (the running and the images),
    /// atlas-external (decision-4) and atlas-shared (decision-3), and atlas-testkit and atlas-elftest
    /// (decision-12) for its tests, and nothing else of ours: it writes measured/, never through what a person chose.
    #[test]
    fn atlas_measure_holds_the_probe_the_images_external_and_shared() {
        let metadata = workspace();
        let mut ours: Vec<(&str, &str)> = edges(&metadata)
            .into_iter()
            .filter(|e| e.ours && e.from == "atlas-measure")
            .map(|e| (e.to, e.kind))
            .collect();
        ours.sort();
        assert_eq!(
            ours,
            vec![
                ("atlas-elftest", "dev"),
                ("atlas-external", "normal"),
                ("atlas-format", "normal"),
                ("atlas-image", "normal"),
                ("atlas-probe", "normal"),
                ("atlas-shared", "normal"),
                ("atlas-testkit", "dev")
            ]
        );
    }

    /// The control: atlas-measure on any other domain crate breaks a fence, for its tests too.
    #[test]
    fn control_atlas_measure_on_another_domain_crate_is_refused() {
        for to in DOMAIN.iter().filter(|d| {
            !matches!(
                **d,
                "atlas-measure" | "atlas-external" | "atlas-image" | "atlas-probe" | "atlas-format"
            )
        }) {
            for kind in [Value::Null, json!("dev")] {
                let broken = violations(&with_edge(workspace(), "atlas-measure", to, kind.clone()));
                assert!(
                    broken
                        .iter()
                        .any(|b| b.starts_with(&format!("atlas-measure -> {to} ("))
                            && b.contains(": only ")),
                    "{to} {kind}: {broken:?}"
                );
            }
        }
    }

    /// decision-3: atlas-shared below every crate that holds it, and atlas-testkit on it.
    #[test]
    fn atlas_shared_is_allowed_where_its_fence_says() {
        for from in ["atlas-testkit", "atlas-external", "atlas-app"] {
            let broken = violations(&with_edge(workspace(), from, "atlas-shared", Value::Null));
            assert_eq!(broken, Vec::<String>::new(), "{from}");
        }
    }

    /// The controls: atlas-probe, which holds no platform knowledge, the front end and atlas-api on
    /// it, and it on anything of ours.
    #[test]
    fn control_atlas_shared_in_atlas_probe_or_above_the_api_is_refused() {
        let broken = violations(&with_edge(
            workspace(),
            "atlas-probe",
            "atlas-shared",
            Value::Null,
        ));
        assert_eq!(
            broken,
            vec![
                "atlas-probe -> atlas-shared (normal): atlas-probe depends on nothing of ours",
                "atlas-probe -> atlas-shared (normal): only atlas-format, atlas-project, atlas-testkit, atlas-app, atlas-measure, atlas-choices, atlas-decomp, atlas-generate, atlas-external, atlas-image may depend on atlas-shared",
            ]
        );
        for from in ["atlas-ui", "atlas-api", "atlas-cli", "atlas-fake"] {
            let broken = violations(&with_edge(workspace(), from, "atlas-shared", Value::Null));
            assert!(
                broken
                    .iter()
                    .any(|b| b.contains("may depend on atlas-shared")),
                "{from}: {broken:?}"
            );
        }
        let broken = violations(&with_edge(
            workspace(),
            "atlas-shared",
            "atlas-probe",
            Value::Null,
        ));
        assert_eq!(broken.len(), 2, "{broken:?}");
        assert!(broken[0].ends_with("atlas-shared depends on nothing of ours"));
    }

    /// ATL-5.10: atlas-app holds every domain crate but atlas-probe, atlas-image among them
    /// (decision-5), and atlas-shared. The controls: a front end or atlas-cli on atlas-image is
    /// refused.
    #[test]
    fn atlas_app_holds_the_domain_and_atlas_image_and_nothing_above_it_does() {
        let metadata = workspace();
        let app: Vec<&str> = metadata["packages"]
            .as_array()
            .expect("packages")
            .iter()
            .find(|p| p["name"] == "atlas-app")
            .expect("atlas-app")["dependencies"]
            .as_array()
            .expect("dependencies")
            .iter()
            .filter(|d| d["kind"].is_null())
            .filter_map(|d| d["name"].as_str())
            .collect();
        for domain in DOMAIN.iter().filter(|d| **d != "atlas-probe") {
            assert!(app.contains(domain), "{domain}: {app:?}");
        }
        assert!(app.contains(&"atlas-shared"), "{app:?}");
        for from in ["atlas-cli", "orbatlas", "atlas-ui"] {
            let broken = violations(&with_edge(workspace(), from, "atlas-image", Value::Null));
            assert!(
                broken.iter().any(|b| b.ends_with(
                    "only atlas-app, atlas-decomp, atlas-measure may depend on atlas-image"
                )),
                "{from}: {broken:?}"
            );
        }
    }

    /// decision-6: xtask holds atlas-app, whose `record` asks it over tiny.c. The control: a
    /// domain crate or atlas-fake on atlas-app is refused.
    #[test]
    fn xtask_holds_atlas_app_and_the_recorder_alone_of_the_tools_does() {
        let metadata = workspace();
        let xtask: Vec<&str> = metadata["packages"]
            .as_array()
            .expect("packages")
            .iter()
            .find(|p| p["name"] == "xtask")
            .expect("xtask")["dependencies"]
            .as_array()
            .expect("dependencies")
            .iter()
            .filter(|d| d["kind"].is_null())
            .filter_map(|d| d["name"].as_str())
            .collect();
        assert!(xtask.contains(&"atlas-app"), "{xtask:?}");
        assert_eq!(violations(&metadata), Vec::<String>::new());
        for from in ["atlas-fake", "atlas-measure"] {
            let broken = violations(&with_edge(workspace(), from, "atlas-app", Value::Null));
            assert!(
                broken.iter().any(|b| b.ends_with(
                    "only atlas-cli, orbatlas, xtask, atlas-app may depend on atlas-app"
                )),
                "{from}: {broken:?}"
            );
        }
    }

    /// decision-6 amended: atlas-app's `tiny` is turned on by xtask and by atlas-app's own
    /// dev-dependency on itself, and by atlas-cli's tests (the explicit ATL-107.9 fixture).
    /// Controls: a normal CLI dependency is refused, as is atlas-app on itself normally.
    #[test]
    fn only_xtask_and_app_or_cli_tests_turn_on_tiny() {
        let metadata = workspace();
        let holders: Vec<(String, String)> = metadata["packages"]
            .as_array()
            .expect("packages")
            .iter()
            .flat_map(|p| {
                let from = p["name"].as_str().unwrap_or("").to_string();
                p["dependencies"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|d| d["name"] == "atlas-app")
                    .filter(|d| {
                        d["features"]
                            .as_array()
                            .is_some_and(|f| f.contains(&json!("tiny")))
                    })
                    .map(move |d| {
                        (
                            from.clone(),
                            d["kind"].as_str().unwrap_or("normal").to_string(),
                        )
                    })
            })
            .collect();
        assert_eq!(
            holders,
            [
                ("atlas-app".to_string(), "dev".to_string()),
                ("atlas-cli".to_string(), "dev".to_string()),
                ("xtask".to_string(), "normal".to_string())
            ]
        );
        assert_eq!(violations(&metadata), Vec::<String>::new());
        let mut planted = workspace();
        let cli = planted["packages"]
            .as_array_mut()
            .expect("packages")
            .iter_mut()
            .find(|p| p["name"] == "atlas-cli")
            .expect("atlas-cli");
        cli["dependencies"]
            .as_array_mut()
            .expect("dependencies")
            .iter_mut()
            .find(|d| d["name"] == "atlas-app" && d["kind"].is_null())
            .expect("atlas-cli holds atlas-app")["features"] = json!(["tiny"]);
        assert_eq!(
            violations(&planted),
            vec!["atlas-cli -> atlas-app (normal): only xtask, atlas-app's tests and atlas-cli's tests turn on atlas-app's tiny".to_string()]
        );
        let broken = violations(&with_edge(
            workspace(),
            "atlas-app",
            "atlas-app",
            Value::Null,
        ));
        assert!(
            broken
                .iter()
                .any(|b| b.ends_with("a crate depends on itself only as a dev-dependency")),
            "{broken:?}"
        );
    }

    /// decision-2 amended: atlas-testkit holds atlas-project, where pins.toml and the cache are
    /// read. The controls: atlas-testkit on another domain crate is refused, and so is a front end
    /// on atlas-project.
    #[test]
    fn atlas_testkit_holds_atlas_project_and_no_other_domain_crate() {
        assert_eq!(violations(&workspace()), Vec::<String>::new());
        let broken = violations(&with_edge(
            workspace(),
            "atlas-testkit",
            "atlas-measure",
            Value::Null,
        ));
        assert_eq!(
            broken,
            vec![
                "atlas-testkit -> atlas-measure (normal): atlas-testkit depends on nothing of ours",
                "atlas-testkit -> atlas-measure (normal): only atlas-app may depend on atlas-measure",
            ]
        );
        let broken = violations(&with_edge(
            workspace(),
            "atlas-ui",
            "atlas-project",
            Value::Null,
        ));
        assert!(
            broken
                .iter()
                .any(|b| b.ends_with("only atlas-app, atlas-testkit may depend on atlas-project")),
            "{broken:?}"
        );
    }

    /// decision-8: atlas-format holds atlas-shared, and atlas-testkit for its tests, and nothing
    /// else of ours; atlas-measure, atlas-choices, atlas-generate, atlas-decomp and atlas-app hold
    /// it.
    #[test]
    fn atlas_format_sits_on_atlas_shared_below_its_readers_and_its_writer() {
        let metadata = workspace();
        let edges = edges(&metadata);
        let mut ours: Vec<(&str, &str)> = edges
            .iter()
            .filter(|e| e.ours && e.from == "atlas-format")
            .map(|e| (e.to, e.kind))
            .collect();
        ours.sort();
        assert_eq!(
            ours,
            vec![("atlas-shared", "normal"), ("atlas-testkit", "dev")]
        );
        let mut holders: Vec<&str> = edges
            .iter()
            .filter(|e| e.to == "atlas-format" && e.kind == "normal")
            .map(|e| e.from)
            .collect();
        holders.sort();
        assert_eq!(
            holders,
            [
                "atlas-app",
                "atlas-choices",
                "atlas-decomp",
                "atlas-generate",
                "atlas-measure"
            ]
        );
        let broken = violations(&with_edge(
            workspace(),
            "atlas-decomp",
            "atlas-format",
            Value::Null,
        ));
        assert_eq!(broken, Vec::<String>::new());
    }

    /// The controls: atlas-format on another crate of ours, and atlas-probe, atlas-image,
    /// atlas-external, atlas-testkit or a front end on atlas-format, are refused.
    #[test]
    fn control_atlas_format_above_its_readers_or_on_the_domain_is_refused() {
        for to in DOMAIN
            .iter()
            .chain(ABOVE_DOMAIN)
            .filter(|d| **d != "atlas-format")
        {
            let broken = violations(&with_edge(workspace(), "atlas-format", to, Value::Null));
            assert!(
                broken
                    .iter()
                    .any(|b| b.ends_with("atlas-format depends on atlas-shared alone of ours")),
                "{to}: {broken:?}"
            );
        }
        for from in [
            "atlas-probe",
            "atlas-image",
            "atlas-external",
            "atlas-project",
            "atlas-testkit",
            "atlas-ui",
            "atlas-api",
            "atlas-cli",
        ] {
            let broken = violations(&with_edge(workspace(), from, "atlas-format", Value::Null));
            assert!(
                broken.iter().any(|b| b.ends_with(
                    "only atlas-measure, atlas-choices, atlas-generate, atlas-decomp, atlas-app may depend on atlas-format"
                )),
                "{from}: {broken:?}"
            );
        }
    }

    fn deny_toml() -> String {
        std::fs::read_to_string(crate::tools::root().join("deny.toml")).expect("deny.toml")
    }

    /// decision-2: a domain crate may hold atlas-testkit for its tests.
    #[test]
    fn atlas_testkit_as_a_dev_dependency_is_allowed() {
        let broken = violations(&with_edge(
            workspace(),
            "atlas-image",
            "atlas-testkit",
            json!("dev"),
        ));
        assert_eq!(broken, Vec::<String>::new());
    }

    #[test]
    fn cli_testkit_is_dev_only_with_normal_dependency_control() {
        let metadata = workspace();
        assert!(violations(&metadata).is_empty());
        let broken = violations(&with_edge(
            metadata,
            "atlas-cli",
            "atlas-testkit",
            Value::Null,
        ));
        assert_eq!(
            broken,
            ["atlas-cli -> atlas-testkit (normal): atlas-testkit is a dev-dependency only"]
        );
    }

    #[test]
    fn control_atlas_testkit_outside_the_tests_is_refused() {
        let broken = violations(&with_edge(
            workspace(),
            "atlas-image",
            "atlas-testkit",
            Value::Null,
        ));
        assert_eq!(
            broken,
            vec!["atlas-image -> atlas-testkit (normal): atlas-testkit is a dev-dependency only"]
        );
    }

    #[test]
    fn control_atlas_testkit_in_atlas_probe_or_the_front_end_is_refused() {
        for from in ["atlas-probe", "atlas-ui", "atlas-api"] {
            let broken = violations(&with_edge(workspace(), from, "atlas-testkit", json!("dev")));
            assert!(
                broken.iter().any(|b| b.contains("only xtask, atlas-app")),
                "{from}: {broken:?}"
            );
        }
    }

    #[test]
    fn control_atlas_testkit_on_anything_of_ours_is_refused() {
        let broken = violations(&with_edge(
            workspace(),
            "atlas-testkit",
            "atlas-api",
            Value::Null,
        ));
        assert_eq!(
            broken,
            vec!["atlas-testkit -> atlas-api (normal): atlas-testkit depends on nothing of ours"]
        );
    }

    /// decision-12: atlas-probe, atlas-testkit, atlas-image and atlas-measure hold atlas-elftest for
    /// their tests.
    #[test]
    fn atlas_elftest_is_a_dev_dependency_of_its_fence() {
        let metadata = workspace();
        let held: Vec<&str> = edges(&metadata)
            .into_iter()
            .filter(|e| e.to == "atlas-elftest")
            .map(|e| {
                assert_eq!(e.kind, "dev", "{}", e.from);
                e.from
            })
            .collect();
        assert_eq!(
            held.iter()
                .copied()
                .collect::<std::collections::BTreeSet<_>>(),
            [
                "atlas-image",
                "atlas-measure",
                "atlas-probe",
                "atlas-testkit"
            ]
            .into()
        );
        assert_eq!(violations(&metadata), Vec::<String>::new());
    }

    /// The controls: atlas-elftest outside the tests, outside its fence, or on a crate of ours is
    /// refused, and atlas-probe on anything else of ours still is.
    #[test]
    fn control_atlas_elftest_outside_its_fence_or_the_tests_is_refused() {
        let broken = violations(&with_edge(
            workspace(),
            "atlas-probe",
            "atlas-elftest",
            Value::Null,
        ));
        assert_eq!(
            broken,
            vec!["atlas-probe -> atlas-elftest (normal): atlas-probe depends on nothing of ours"]
        );
        let broken = violations(&with_edge(
            workspace(),
            "atlas-testkit",
            "atlas-elftest",
            Value::Null,
        ));
        assert_eq!(
            broken,
            vec![
                "atlas-testkit -> atlas-elftest (normal): atlas-testkit depends on nothing of ours"
            ]
        );
        let broken = violations(&with_edge(
            workspace(),
            "atlas-image",
            "atlas-elftest",
            Value::Null,
        ));
        assert_eq!(
            broken,
            vec!["atlas-image -> atlas-elftest (normal): atlas-elftest is a dev-dependency only"]
        );
        let broken = violations(&with_edge(
            workspace(),
            "atlas-ui",
            "atlas-elftest",
            json!("dev"),
        ));
        assert!(
            broken.iter().any(|b| b.ends_with(
                "only atlas-probe, atlas-testkit, atlas-image, atlas-measure may depend on atlas-elftest"
            )),
            "{broken:?}"
        );
        let broken = violations(&with_edge(
            workspace(),
            "atlas-elftest",
            "atlas-shared",
            Value::Null,
        ));
        assert!(
            broken.contains(
                &"atlas-elftest -> atlas-shared (normal): atlas-elftest depends on nothing of ours"
                    .to_string()
            ),
            "{broken:?}"
        );
        let broken = violations(&with_edge(
            workspace(),
            "atlas-probe",
            "atlas-testkit",
            json!("dev"),
        ));
        assert!(
            broken.contains(
                &"atlas-probe -> atlas-testkit (dev): atlas-probe depends on nothing of ours"
                    .to_string()
            ),
            "{broken:?}"
        );
    }

    #[test]
    fn deny_toml_and_check_deps_fence_the_same_crates() {
        assert_eq!(fence_differences(&deny_toml()), Ok(vec![]));
    }

    #[test]
    fn control_a_wrapper_added_to_deny_toml_alone_is_found() {
        let planted = deny_toml().replace(
            r#"{ crate = "atlas-app", wrappers = ["atlas-cli", "orbatlas", "xtask", "atlas-app"] }"#,
            r#"{ crate = "atlas-app", wrappers = ["atlas-cli", "orbatlas", "xtask", "atlas-app", "atlas-ui"] }"#,
        );
        assert_ne!(planted, deny_toml(), "the plant took");
        assert_eq!(
            fence_differences(&planted),
            Ok(vec![r#"atlas-app: deny.toml allows ["atlas-app", "atlas-cli", "atlas-ui", "orbatlas", "xtask"], check-deps allows ["atlas-app", "atlas-cli", "orbatlas", "xtask"]"#.to_string()])
        );
    }

    #[test]
    fn control_a_ban_missing_from_deny_toml_is_found() {
        let planted: String = deny_toml()
            .lines()
            .filter(|l| !l.contains(r#"crate = "atlas-probe""#))
            .map(|l| format!("{l}\n"))
            .collect();
        assert_eq!(
            fence_differences(&planted),
            Ok(vec!["deny.toml does not ban atlas-probe".to_string()])
        );
    }
}
