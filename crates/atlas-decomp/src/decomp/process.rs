// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A running decomp process: its pipes, its deadline, and an answer told from an error.

use atlas_external::program::Program;

use super::*;

/// A running decomp: its stdin, and its stdout and stderr read by threads.
pub(super) struct Process {
    pub(super) child: Child,
    pub(super) stdin: ChildStdin,
    pub(super) out: Receiver<Vec<u8>>,
    pub(super) pending: Vec<u8>,
    pub(super) stderr: Arc<Mutex<Vec<u8>>>,
    /// [`Decomp::trace`].
    pub(super) trace: Option<PathBuf>,
}

impl Process {
    pub(super) fn spawn(decomp: &Decomp, deadline: Deadline) -> Result<Process, Failure> {
        let mut child = Command::new(&decomp.binary)
            .env("SLEIGHHOME", &decomp.sleighhome)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .started()
            .map_err(|e| Failure::Start(format!("{}: {e}", decomp.binary.display())))?;
        let (Some(stdin), Some(mut stdout), Some(mut err)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Failure::Start("no pipes to decomp".into()));
        };
        let (tx, out) = mpsc::channel();
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 1 << 16];
            while let Ok(n) = stdout.read(&mut buf) {
                if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
        let stderr = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&stderr);
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 4096];
            while let Ok(n) = err.read(&mut buf) {
                if n == 0 {
                    break;
                }
                if let Ok(mut s) = sink.lock() {
                    s.extend_from_slice(&buf[..n]);
                }
            }
        });
        let mut p = Process {
            child,
            stdin,
            out,
            pending: Vec::new(),
            stderr,
            trace: decomp.trace.clone(),
        };
        p.answer("(start)", deadline)?;
        Ok(p)
    }

    /// Everything decomp prints up to its next prompt, or why nothing came.
    pub(super) fn answer(&mut self, command: &str, deadline: Deadline) -> Result<String, Failure> {
        loop {
            if self.pending.ends_with(PROMPT) {
                let len = self.pending.len() - PROMPT.len();
                let text = String::from_utf8_lossy(&self.pending[..len]).into_owned();
                self.pending.clear();
                return Ok(text);
            }
            let left = deadline.at.saturating_duration_since(Instant::now());
            match self.out.recv_timeout(left) {
                Ok(chunk) => self.pending.extend_from_slice(&chunk),
                Err(RecvTimeoutError::Timeout) => {
                    let _ = self.child.kill();
                    let _ = self.child.wait();
                    return Err(Failure::Timeout {
                        command: command.into(),
                        after: deadline.budget,
                    });
                }
                Err(RecvTimeoutError::Disconnected) => return Err(self.died(command)),
            }
        }
    }

    /// The process is gone or going: its status, once it has one.
    pub(super) fn died(&mut self, command: &str) -> Failure {
        let until = Instant::now() + Duration::from_secs(1);
        let status = loop {
            match self.child.try_wait() {
                Ok(Some(s)) => break describe(s),
                Ok(None) if Instant::now() < until => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Ok(None) => {
                    let _ = self.child.kill();
                    break self
                        .child
                        .wait()
                        .map(describe)
                        .unwrap_or_else(|e| e.to_string());
                }
                Err(e) => break e.to_string(),
            }
        };
        // The stderr thread may still be draining what the process left.
        std::thread::sleep(Duration::from_millis(10));
        let stderr = self
            .stderr
            .lock()
            .map(|s| String::from_utf8_lossy(&s).into_owned())
            .unwrap_or_default();
        Failure::Died {
            command: command.into(),
            status,
            stderr,
        }
    }

    /// `command`'s output: what decomp printed after echoing it.
    pub(super) fn run(&mut self, command: &str, deadline: Deadline) -> Result<String, Failure> {
        if writeln!(self.stdin, "{command}")
            .and_then(|()| self.stdin.flush())
            .is_err()
        {
            return Err(self.died(command));
        }
        let text = self.answer(command, deadline)?;
        // A debug aid (ps4-abi ABI-155): every command and its answer, to replay decomp by hand.
        if let Some(path) = &self.trace {
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
            {
                let _ = writeln!(f, "{command}");
                let _ = writeln!(f, "#> {}", text.replace('\n', "\n#> "));
            }
        }
        Ok(match text.split_once('\n') {
            Some((echo, rest)) if echo.trim_end() == command.trim_end() => rest.to_string(),
            _ => text,
        })
    }

    pub(super) fn pid(&self) -> u32 {
        self.child.id()
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// When a step must be answered by, and the budget it was given.
#[derive(Clone, Copy)]
pub(super) struct Deadline {
    pub(super) at: Instant,
    pub(super) budget: Duration,
}

impl Deadline {
    pub(super) fn new(budget: Duration) -> Deadline {
        Deadline {
            at: Instant::now() + budget,
            budget,
        }
    }
}

pub(super) fn describe(s: std::process::ExitStatus) -> String {
    use std::os::unix::process::ExitStatusExt;
    match (s.code(), s.signal()) {
        (Some(c), _) => format!("exit status {c}"),
        (None, Some(sig)) => format!("signal {sig}"),
        _ => s.to_string(),
    }
}

/// A line of decomp's output that reports an error rather than a warning.
pub(super) fn is_error(line: &str) -> bool {
    let l = line.trim_start();
    l.contains("ERROR")
        || [
            "Execution error",
            "Command parsing error",
            "Unable to",
            "Could not",
            "Aborting",
        ]
        .iter()
        .any(|p| l.starts_with(p))
}

pub(super) fn check(command: &str, output: String) -> Result<String, Failure> {
    if output.lines().any(is_error) {
        Err(Failure::Refused {
            command: command.into(),
            output,
        })
    } else {
        Ok(output)
    }
}
