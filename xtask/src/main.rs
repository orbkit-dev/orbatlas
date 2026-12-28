//! Repository tasks: the dependency rules checked, fake answers recorded from atlas-app.
//!
//! `cargo xtask check-deps` holds the workspace to docs/architecture.md's rules;
//! `cargo xtask record-spike` records ATL-1's answers from atlas-app over the reference data and the
//! owner's store (spike.rs, the owner's own recording, ATL-6);
//! `cargo xtask record` makes atlas-fake's committed recording from atlas-app over tiny.c (record.rs);
//! `cargo xtask setup` installs the pinned prek, cargo-deny and cargo-nextest and the hooks,
//! `cargo xtask deny` runs cargo-deny's bans and licences (tools.rs, ATL-3) and `cargo xtask test` every test,
//! by the pinned cargo-nextest (tools.rs, ATL-26);
//! `cargo xtask bootstrap [--verify]` fetches and verifies every input pins.toml pins (bootstrap.rs,
//! ATL-5.1);
//! `cargo xtask store-tests` runs the tests that read the owner's store (store_tests.rs, ATL-5.11);
//! `cargo xtask screenshots` draws the user's guide's images again (screenshots.rs, ATL-33);
//! `cargo xtask icon` renders OrbKit's logo to the PNGs (icon.rs, ATL-50).

mod bootstrap;
mod ci;
mod deps;
mod icon;
mod record;
mod screenshots;
mod spike;
mod store_tests;
mod tools;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("check-deps") => deps::run(),
        Some("record-spike") => spike::run(&args[1..]),
        Some("record") => record::run(&args[1..]),
        Some("bootstrap") => bootstrap::run(&args[1..]),
        Some("store-tests") => store_tests::run(&args[1..]),
        Some("screenshots") => screenshots::run(&args[1..]),
        Some("icon") => icon::run(&args[1..]),
        Some("setup") => tools::setup(),
        Some("deny") => tools::deny(&tools::root().join("Cargo.toml")),
        Some("test") => tools::test(&args[1..]),
        Some("ci") => ci::run(&args[1..]),
        _ => Err(
            "usage: cargo xtask check-deps | setup | deny | test [<nextest's arguments>] \
             | bootstrap [--verify] \
             | ci <archive|list|run|doc-list|docs|compare|results|reference|linux-deps> \
             | record-spike | record [--check] [--review] [--review-model-snapshot] \
             | store-tests | screenshots | icon [--check]"
                .into(),
        ),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("xtask: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod fixture_paths;

#[cfg(test)]
mod building_docs {
    use crate::tools;

    const DISPATCH: &str = include_str!("main.rs");
    const CLI: &str = include_str!("../../crates/atlas-cli/src/main.rs");
    const DESKTOP: &str = include_str!("../../crates/orbatlas/src/main.rs");

    fn commands(doc: &str) -> Vec<String> {
        let mut result = Vec::new();
        let mut shell = false;
        let mut fenced = false;
        let mut prose = String::new();
        for line in doc.lines() {
            if line.starts_with("```") {
                shell = !fenced && line == "```sh";
                fenced = !fenced;
            } else if shell {
                result.push(line.split('#').next().unwrap().trim().to_owned());
            } else if !fenced {
                prose.push_str(line);
                prose.push('\n');
            }
        }
        // Inline code can wrap across lines in Markdown.
        for code in prose.split('`').skip(1).step_by(2) {
            let normalized = code.split_whitespace().collect::<Vec<_>>().join(" ");
            if normalized.starts_with("cargo ") || normalized.contains(" cargo ") {
                result.push(normalized);
            }
        }
        if let Some(section) = doc.split("## atlas-cli\n").nth(1) {
            let section = section.split("\n## ").next().unwrap();
            for (index, part) in section.split('`').enumerate() {
                if index % 2 == 0 {
                    continue;
                }
                let name = part.split_whitespace().next().unwrap_or("");
                let bullet = section.contains(&format!("- `{part}`"));
                if bullet || CLI.contains(&format!("name: \"{name}\"")) {
                    result.push(format!("atlas-cli {part}"));
                }
            }
        }
        result
    }

    fn cli_valid(args: &[&str], source: &str) -> bool {
        let Some((name, rest)) = args.split_first() else {
            return true;
        };
        source.contains(&format!("name: \"{name}\""))
            && rest.iter().all(|arg| {
                let arg = arg.trim_matches(['[', ']']);
                !arg.starts_with('-') || source.contains(&format!("\"{arg}\""))
            })
    }

    fn command_valid(command: &str, dispatch: &str, manifests: &[toml::Value]) -> bool {
        let words: Vec<_> = command.split_whitespace().collect();
        let Some(start) = words.iter().position(|word| *word == "cargo") else {
            return match words.as_slice() {
                ["atlas-cli", args @ ..] => cli_valid(args, CLI),
                ["cd", "<orbdata>" | "orbatlas"] => true,
                ["git", "clone", url] => [
                    "https://github.com/orbkit-dev/orbatlas",
                    "https://github.com/orbkit-dev/orbdata",
                ]
                .contains(url),
                _ => false,
            };
        };
        if words[..start].iter().any(|word| !word.contains('='))
            || words.iter().any(|word| matches!(*word, "|" | ";" | "&&"))
        {
            return false;
        }
        let args = &words[start + 1..];
        match args {
            ["xtask", task] => dispatch.contains(&format!("Some(\"{task}\") =>")),
            ["nextest", "run"] | ["test", "--workspace"] => true,
            [verb @ ("build" | "run"), rest @ ..] => {
                let mut packages = Vec::new();
                let mut example = None;
                let mut app_args = &[][..];
                let mut it = rest.iter();
                while let Some(arg) = it.next() {
                    match *arg {
                        "--release" => (),
                        "-p" => {
                            let Some(name) = it.next() else { return false };
                            let Some(manifest) = manifests
                                .iter()
                                .find(|m| m["package"]["name"].as_str() == Some(*name))
                            else {
                                return false;
                            };
                            packages.push(manifest);
                        }
                        "--manifest-path" => {
                            if it.next() != Some(&"<orbatlas>/Cargo.toml") {
                                return false;
                            }
                        }
                        "--example" => example = it.next().copied(),
                        "--" => {
                            app_args = it.as_slice();
                            break;
                        }
                        _ => return false,
                    }
                }
                if packages.is_empty() {
                    return false;
                }
                if *verb == "build" {
                    return example.is_none() && app_args.is_empty();
                }
                if packages.len() != 1 {
                    return false;
                }
                let package = packages[0]["package"]["name"].as_str().unwrap();
                if let Some(example) = example {
                    return app_args.is_empty()
                        && tools::root()
                            .join(format!("crates/{package}/examples/{example}.rs"))
                            .is_file();
                }
                match (package, app_args) {
                    ("atlas-cli", ["<command>"]) => true,
                    ("atlas-cli", ["store", subcommand, rest @ ..]) => {
                        CLI.contains(&format!("\"{subcommand}\" =>"))
                            && rest.iter().all(|arg| {
                                !arg.starts_with('-') || CLI.contains(&format!("\"{arg}\""))
                            })
                    }
                    ("orbatlas", args) => args.iter().all(|arg| {
                        !arg.starts_with('-') || DESKTOP.contains(&format!("\"{arg}\" =>"))
                    }),
                    _ => false,
                }
            }
            _ => false,
        }
    }

    #[test]
    fn source_build_commands_match_dispatch_and_packages() {
        let dispatch = DISPATCH.split("#[cfg(test)]").next().unwrap();
        let manifests: Vec<toml::Value> = [
            include_str!("../../crates/orbatlas/Cargo.toml"),
            include_str!("../../crates/atlas-cli/Cargo.toml"),
            include_str!("../../crates/atlas-ui/Cargo.toml"),
        ]
        .iter()
        .map(|text| toml::from_str(text).unwrap())
        .collect();
        for doc in [
            include_str!("../../README.md"),
            include_str!("../../docs/guide/installing.md"),
            include_str!("../../docs/cli.md"),
            include_str!("../../docs/development.md"),
        ] {
            let commands = commands(doc);
            assert!(!commands.is_empty());
            for command in commands {
                assert!(command_valid(&command, dispatch, &manifests), "{command}");
                if command.contains("cargo ") {
                    assert!(!command_valid(
                        &command.replace("cargo ", "cargo missing "),
                        dispatch,
                        &manifests
                    ));
                }
            }
            for command in ["setup", "bootstrap"] {
                assert!(!command_valid(
                    &format!("cargo xtask {command}"),
                    &dispatch.replace(&format!("Some(\"{command}\") =>"), ""),
                    &manifests
                ));
            }
            assert!(!command_valid(
                "cargo build --release -p orbatlas -p atlas-cli",
                dispatch,
                &manifests[..1]
            ));
        }
        for command in [
            "cargo run --release -p atlas-cli -- store list | verify | path",
            "cargo run -p atlas-cli -- store missing",
            "cargo run -p atlas-ui --example missing",
            "cargo run -p orbatlas -- --missing",
            "cargo run -p missing",
            "git clone https://github.com/orbkit-dev/missing",
            "cd missing",
        ] {
            assert!(!command_valid(command, dispatch, &manifests), "{command}");
        }
        assert!(cli_valid(&["measure", "--all"], CLI));
        assert!(!cli_valid(
            &["measure", "--all"],
            &CLI.replace("name: \"measure\"", "")
        ));
        assert!(!cli_valid(&["measure", "--missing"], CLI));
        let synthetic = "```sh\ncargo xtask missing\n```\n`cargo xtask\nmissing`\n\
                         `ORBATLAS_STORE=<store> cargo xtask missing`";
        assert_eq!(commands(synthetic).len(), 3);
        assert!(commands(synthetic)
            .iter()
            .all(|command| !command_valid(command, dispatch, &manifests)));
    }
}
