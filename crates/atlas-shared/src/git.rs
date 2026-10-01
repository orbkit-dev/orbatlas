// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! git run without the GIT_* variables of the environment it was started in: a hook's GIT_DIR or
//! GIT_INDEX_FILE must never aim it at another repository than the one it names (ATL-4). The one
//! copy for the application, xtask, atlas-external's ps4libdoc clone and every crate's tests
//! (through atlas-testkit).

use std::ffi::OsString;
use std::process::Command;

/// `cmd` given `env` without every GIT_* variable in it.
pub fn without_git_env(cmd: &mut Command, env: impl IntoIterator<Item = (OsString, OsString)>) {
    cmd.env_clear();
    for (k, v) in env {
        if !k.to_string_lossy().starts_with("GIT_") {
            cmd.env(k, v);
        }
    }
}

/// `git`, without any GIT_* variable of this process.
pub fn git() -> Command {
    let mut c = Command::new("git");
    without_git_env(&mut c, std::env::vars_os());
    c
}
