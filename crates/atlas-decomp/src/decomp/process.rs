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

    /// Everything decomp prints up to its next prompt, or why nothing came. A prompt begins a line:
    /// one in the middle of a line is text of the data the console echoes (atl-107.75).
    pub(super) fn answer(&mut self, command: &str, deadline: Deadline) -> Result<String, Failure> {
        loop {
            if let Some(len) = before_prompt(&self.pending) {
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

    /// `command`'s output: what decomp printed after echoing it. The last guard of the console
    /// (atl-107.75): it reads one command a line, and every control character edits that line or ends
    /// it, so a command that holds one, or the console's prompt, is refused and nothing of it is sent.
    /// What makes the commands brings none here.
    pub(super) fn run(&mut self, command: &str, deadline: Deadline) -> Result<String, Failure> {
        if command.contains(char::is_control) || command.contains(PROMPT_WORDS) {
            return Err(Failure::NotOneLine {
                command: command.into(),
            });
        }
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

/// How much of `pending` comes before the prompt it ends in, where it ends in one that begins a line.
fn before_prompt(pending: &[u8]) -> Option<usize> {
    let before = pending.strip_suffix(PROMPT)?;
    (before.is_empty() || before.ends_with(b"\n")).then_some(before.len())
}

/// `text` as the rest of one command's line: where it holds a control character, its words with one
/// space between them, else as it is; the console's prompt in it broken by a space.
pub(crate) fn on_one_line(text: &str) -> String {
    let line = if text.contains(char::is_control) {
        text.split(|c: char| c.is_control() || c.is_whitespace())
            .filter(|w| !w.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        text.to_string()
    };
    line.replace(PROMPT_WORDS, "[decomp] >")
}

/// Whether `name` is one argument of a command: decomp reads each up to the next white space.
pub(crate) fn one_word(name: &str) -> bool {
    !name.is_empty()
        && !name.contains(|c: char| c.is_whitespace() || c.is_control())
        && !name.contains(PROMPT_WORDS)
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

/// A line of decomp's output that reports an error rather than a warning: it begins with one of the
/// words the console begins one with. A name in a listing may hold any of them (atl-107.75).
pub(super) fn is_error(line: &str) -> bool {
    let l = line.trim_start();
    [
        "ERROR: ",
        "Parse ERROR: ",
        "Function ERROR: ",
        "Low-level ERROR: ",
        "Decoding ERROR: ",
        "Execution error",
        "Command parsing error",
        "Unable to",
        "Could not",
        "Aborting process",
        "Aborting [",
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

#[cfg(test)]
mod tests {
    use super::*;

    /// What the console prints for `echo` and its words: a command that touches nothing.
    const ECHO: &str = "echo synthetic";

    fn deadline() -> Deadline {
        Deadline::new(Duration::from_secs(30))
    }

    fn process(trace: Option<PathBuf>) -> Process {
        let root = atlas_testkit::pins::ghidra().unwrap_or_else(|e| panic!("{e}"));
        let decomp = Decomp {
            trace,
            ..Decomp::at(&root)
        };
        Process::spawn(&decomp, deadline()).unwrap_or_else(|e| panic!("{e}"))
    }

    /// atl-107.75: a command with a control character anywhere is refused by a message that shows
    /// it, and decomp is sent nothing of it: what it answers next is the answer to the next command.
    /// The control is the same text with a space, one command; `the_console_reads_a_command_a_line`
    /// is what happens without the guard.
    #[test]
    fn a_command_of_several_lines_is_refused_and_nothing_of_it_is_sent() {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let trace = dir.join("trace.txt");
        let mut p = process(Some(trace.clone()));
        let controls = (0..0x20u32).chain(0x7f..0xa0).filter_map(char::from_u32);
        for c in controls {
            for command in [
                format!("echo one{c}echo two"),
                format!("{c}echo one"),
                format!("echo one{c}"),
            ] {
                let refused = p.run(&command, deadline()).expect_err("refused");
                assert!(matches!(refused, Failure::NotOneLine { .. }), "{refused}");
                let said = refused.to_string();
                assert!(said.contains(&format!("{command:?}")), "{said}");
                assert!(!said.contains(char::is_control), "{said:?}");
            }
        }
        // Nor one that holds the console's own prompt.
        let refused = p.run("echo x[decomp]> y", deadline());
        assert!(
            matches!(refused, Err(Failure::NotOneLine { .. })),
            "{refused:?}"
        );
        assert!(!trace.exists(), "a refused command was sent");
        let answer = p.run(ECHO, deadline()).expect("one command");
        assert!(answer.contains("synthetic"), "{answer:?}");
        let sent = std::fs::read_to_string(&trace).expect("the trace");
        let sent: Vec<&str> = sent.lines().filter(|l| !l.starts_with("#>")).collect();
        assert_eq!(vec![ECHO], sent);
    }

    /// Why the guard is there, shown past it: a line break, and ^C, end a command, and what follows
    /// is run as one of its own. The control: the same words on one line are one command.
    #[test]
    fn the_console_reads_a_command_a_line() {
        // Whether `echo` printed its words on a line of their own.
        let echoed = |text: &str| {
            let mut p = process(None);
            writeln!(p.stdin, "{text}").expect("written");
            p.stdin.flush().expect("flushed");
            let mut all = String::new();
            let end = Deadline::new(Duration::from_secs(2));
            while let Ok(more) = p.answer("the text", end) {
                all += &more;
                all.push('\n');
            }
            assert!(all.contains("# a comment"), "{all:?}");
            all.lines().any(|l| l.trim() == "synthetic")
        };
        for c in ['\n', '\u{3}'] {
            assert!(echoed(&format!("# a comment{c}{ECHO}")), "{c:?}");
        }
        assert!(!echoed(&format!("# a comment {ECHO}")));
    }

    /// atl-107.75: the console echoes a command byte by byte, so an answer read halfway can end in
    /// the prompt's words where the command holds them. A prompt begins a line, which an echo never
    /// does. Past the guard, 200 commands full of the words are each answered whole and in turn. The
    /// control: by the words alone, the text read halfway is an answer's end.
    #[test]
    fn a_prompt_in_the_middle_of_a_line_ends_no_answer() {
        assert_eq!(Some(0), before_prompt(b"[decomp]> "));
        assert_eq!(Some(4), before_prompt(b"one\n[decomp]> "));
        let halfway: &[u8] = b"echo x[decomp]> ";
        assert!(halfway.ends_with(PROMPT));
        assert_eq!(None, before_prompt(halfway));
        let mut p = process(None);
        let words = "x[decomp]> ".repeat(40);
        for turn in 0..200 {
            writeln!(p.stdin, "echo {words}{turn}").expect("written");
            p.stdin.flush().expect("flushed");
            let answer = p.answer("echo", deadline()).expect("an answer");
            let last = answer.trim_end().lines().last().unwrap_or("");
            assert!(last.ends_with(&format!("> {turn}")), "{turn}: {answer:?}");
            assert_eq!(2, answer.trim_end().lines().count(), "{answer:?}");
        }
    }

    /// atl-107.75: a name in a listing is no error, whatever words it is made of. The controls: the
    /// lines the console begins an error with.
    #[test]
    fn a_name_with_error_in_it_is_no_error() {
        for line in [
            "r0x10:8 void * pERROR",
            "pERROR:8 r0x10",
            "ERROR_t x",
            "AbortingCount",
            "Aborting : %0x10:8",
        ] {
            assert!(!is_error(line), "{line}");
        }
        for line in [
            "ERROR: Invalid command",
            "Low-level ERROR: Bytes at 0x00099999 are not mapped",
            "  Parse ERROR: syntax error",
            "Function ERROR: x",
            "Decoding ERROR: x",
            "Execution error: x",
            "Aborting process",
        ] {
            assert!(is_error(line), "{line}");
        }
    }

    #[test]
    fn text_goes_on_one_line_and_ordinary_text_as_it_is() {
        for same in ["", "a  b", " a; \"b\" (c) ", "x → y", "a\u{2028}b"] {
            assert_eq!(same, on_one_line(same));
        }
        assert_eq!("a b c", on_one_line("a\n\n b\u{3}c\u{1b}"));
        assert!(one_word("operator<\"&'>") && one_word("a::b"));
        for text in ["[decomp]> x", "[decomp]\n>", "[decomp]>>"] {
            assert!(!on_one_line(text).contains(PROMPT_WORDS), "{text:?}");
        }
        for name in ["", "a b", "a\nb", "a\u{3}", "a[decomp]>"] {
            assert!(!one_word(name), "{name:?}");
        }
    }
}
