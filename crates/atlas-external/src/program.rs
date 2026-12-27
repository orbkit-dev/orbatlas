// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The one way a program is started (atl-107.65). macOS has no call that makes a pipe which a child
//! does not inherit: std makes it and marks it after. A program that another thread starts between
//! the two keeps the pipe's ends as long as it runs, and what waits for the pipe to end waits as
//! long: the review's checks waited for ever for a `clang` that had ended, its output held by a
//! decomp. So one program of the process starts at a time, whichever thread starts it. A test holds
//! the application's crates to it.

use std::io::{self, Read};
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};

/// `std::process::Command`'s spawn, output and status, one program started at a time.
pub trait Program {
    /// Started, its pipes as the command names them.
    fn started(&mut self) -> io::Result<Child>;
    /// What it answers and how it ends, given no input.
    fn answered(&mut self) -> io::Result<Output>;
    /// [`Program::answered`], or [`io::ErrorKind::TimedOut`] and the program killed where it has not
    /// ended after `limit`.
    fn answered_within(&mut self, limit: Duration) -> io::Result<Output>;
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

    fn answered_within(&mut self, limit: Duration) -> io::Result<Output> {
        type Bytes = mpsc::Receiver<io::Result<Vec<u8>>>;
        fn read(from: Option<impl Read + Send + 'static>) -> Bytes {
            let (to, all) = mpsc::channel();
            std::thread::spawn(move || {
                let mut bytes = Vec::new();
                let done = from.map_or(Ok(0), |mut f| f.read_to_end(&mut bytes));
                let _ = to.send(done.map(|_| bytes));
            });
            all
        }
        let end = Instant::now() + limit;
        let mut child = self
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .started()?;
        let (out, err) = (read(child.stdout.take()), read(child.stderr.take()));
        let left = || end.saturating_duration_since(Instant::now());
        let answer = || {
            let stdout = out.recv_timeout(left()).ok()?;
            Some((stdout, err.recv_timeout(left()).ok()?))
        };
        // Its output has ended, so it is ending.
        let answer = answer();
        let status = loop {
            match child.try_wait()? {
                Some(status) => break Some(status),
                None if answer.is_none() || left().is_zero() => break None,
                None => std::thread::sleep(Duration::from_millis(1)),
            }
        };
        match (answer, status) {
            (Some((stdout, stderr)), Some(status)) => Ok(Output {
                status,
                stdout: stdout?,
                stderr: stderr?,
            }),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!("no answer after {} s", limit.as_secs()),
                ))
            }
        }
    }

    fn ended(&mut self) -> io::Result<ExitStatus> {
        self.started()?.wait()
    }
}
