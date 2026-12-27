// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The one way a program is started (atl-107.65). macOS has no call that makes a pipe which a child
//! does not inherit: std makes it and marks it after. A program that another thread starts between
//! the two keeps the pipe's ends as long as it runs, and what waits for the pipe to end waits as
//! long: the review's checks waited for ever for a `clang` that had ended, its output held by a
//! decomp. So one program of the process starts at a time, whichever thread starts it. A test holds
//! the application's crates to it.

use std::io;
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::Mutex;

/// `std::process::Command`'s spawn, output and status, one program started at a time.
pub trait Program {
    /// Started, its pipes as the command names them.
    fn started(&mut self) -> io::Result<Child>;
    /// What it answers and how it ends, given no input.
    fn answered(&mut self) -> io::Result<Output>;
    /// How it ends, its input and output this process's unless the command names others.
    fn ended(&mut self) -> io::Result<ExitStatus>;
}

impl Program for Command {
    fn started(&mut self) -> io::Result<Child> {
        static STARTING: Mutex<()> = Mutex::new(());
        let _starting = STARTING.lock().unwrap_or_else(|e| e.into_inner());
        self.spawn()
    }

    fn answered(&mut self) -> io::Result<Output> {
        self.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .started()?
            .wait_with_output()
    }

    fn ended(&mut self) -> io::Result<ExitStatus> {
        self.started()?.wait()
    }
}
