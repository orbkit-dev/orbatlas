//! Child tools in tests must not inherit the enclosing Cargo, nextest or Git invocation's
//! configuration. Set a fixture's intentional overrides on the returned command afterwards.

use std::ffi::{OsStr, OsString};
use std::process::Command;

/// Replace the environment, retaining ordinary host settings but clearing tool configuration.
/// Accepting the environment explicitly lets controls plant settings without mutating this
/// process's environment (other tests may be running alongside it).
pub fn without_tool_env(cmd: &mut Command, env: impl IntoIterator<Item = (OsString, OsString)>) {
    crate::git::without_git_env(
        cmd,
        env.into_iter().filter(|(key, _)| {
            let key = key.to_string_lossy();
            !["NEXTEST_", "CARGO_", "RUST"]
                .iter()
                .any(|prefix| key.starts_with(prefix))
                && !matches!(key.as_ref(), "CARGO" | "NEXTEST")
        }),
    );
}

/// A tool command with no inherited Cargo, nextest, compiler or Git configuration.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    let mut cmd = Command::new(program);
    without_tool_env(&mut cmd, std::env::vars_os());
    // An empty override also disables wrappers configured in the host's .cargo/config.toml.
    // Fixtures compile locally, without consulting or writing a shared compiler cache.
    cmd.env("RUSTC_WRAPPER", "")
        .env("RUSTC_WORKSPACE_WRAPPER", "");
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn child_tools_clear_configuration_but_keep_host_settings_and_explicit_overrides() {
        let keys = [
            "NEXTEST_PROFILE",
            "NEXTEST",
            "NEXTEST_FUTURE_SETTING",
            "CARGO_TARGET_DIR",
            "CARGO_HOME",
            "CARGO_ENCODED_RUSTFLAGS",
            "CARGO_BUILD_TARGET",
            "CARGO_FUTURE_SETTING",
            "CARGO",
            "RUSTC",
            "RUSTDOC",
            "RUSTFLAGS",
            "RUSTDOCFLAGS",
            "RUSTC_WRAPPER",
            "RUSTC_WORKSPACE_WRAPPER",
            "RUSTDOC_FUTURE_SETTING",
            "RUSTUP_TOOLCHAIN",
            "RUST_TARGET_PATH",
            "RUST_RECURSION_COUNT",
            "RUST_TEST_THREADS",
            "GIT_DIR",
            "GIT_CONFIG_COUNT",
            "GIT_FUTURE_SETTING",
        ];
        let env: Vec<_> = keys
            .iter()
            .copied()
            .chain(["PATH", "HOME", "TMPDIR"])
            .map(|key| (OsString::from(key), OsString::from("synthetic")))
            .collect();
        let read = |cmd: &mut Command| {
            let out = cmd.output().unwrap();
            assert!(out.status.success());
            String::from_utf8(out.stdout)
                .unwrap()
                .lines()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        let mut clean = Command::new("/usr/bin/env");
        without_tool_env(&mut clean, env.clone());
        let actual = read(&mut clean);
        for key in keys {
            assert!(
                !actual
                    .iter()
                    .any(|line| line.starts_with(&format!("{key}="))),
                "{key}"
            );
        }
        for key in ["PATH", "HOME", "TMPDIR"] {
            assert!(actual.contains(&format!("{key}=synthetic")));
        }
        // Control: the identical environment without clearing exposes every planted setting.
        let inherited = read(Command::new("/usr/bin/env").env_clear().envs(env));
        for key in keys {
            assert!(inherited.contains(&format!("{key}=synthetic")));
        }
        clean.env("CARGO_TARGET_DIR", "fixture-target");
        assert!(read(&mut clean).contains(&"CARGO_TARGET_DIR=fixture-target".into()));
    }
}
