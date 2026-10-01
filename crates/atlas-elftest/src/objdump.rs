// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `llvm-objdump` as the independent disassembler: `LLVM_OBJDUMP`, or the one of the LLVM
//! pins.toml pins, where `cargo xtask bootstrap` puts it. This crate depends on nothing of ours
//! (decision-12), so pins.toml's `[llvm] version` is read here, and atlas-testkit's tests hold
//! [`pinned`] to its `pins::llvm_bin`, the layout bootstrap fills (tests/probe_objdump.rs there).
//! ⚠ Its absence fails the test: a comparison that quietly does not run is never checked.

use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug)]
pub struct Line {
    pub address: u64,
    pub bytes: Vec<u8>,
    pub mnemonic: String,
}

/// The llvm-objdump of the LLVM `pins` (pins.toml's text) pins, under `home`, whether or not it is
/// there: `<home>/.cache/ps4-abi-llvm/<version>/<host>/bin/llvm-objdump`.
pub fn pinned(pins: &str, home: &Path) -> Result<PathBuf, String> {
    let mut in_llvm = false;
    let mut version = None;
    for line in pins.lines().map(str::trim) {
        if line.starts_with('[') {
            in_llvm = line == "[llvm]";
        } else if in_llvm && line.starts_with("version") {
            version = line.split('"').nth(1).map(str::to_string);
        }
    }
    let version = version.ok_or("pins.toml has no [llvm] version")?;
    let host = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => "macos-arm64",
        ("linux", "x86_64") => "linux-x64",
        ("linux", "aarch64") => "linux-arm64",
        _ => return Err("no LLVM is pinned for this host".into()),
    };
    Ok(home
        .join(".cache/ps4-abi-llvm")
        .join(version)
        .join(host)
        .join("bin/llvm-objdump"))
}

/// `LLVM_OBJDUMP` when set, else [`pinned`] under `$HOME`, and it must be a file. Never one from
/// `PATH` or a package manager: a disassembler of another version is another comparison.
pub fn find() -> Result<PathBuf, String> {
    let tool = match std::env::var_os("LLVM_OBJDUMP") {
        Some(p) => PathBuf::from(p),
        None => {
            let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../pins.toml");
            let pins =
                std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let home = std::env::var_os("HOME").ok_or("HOME is not set")?;
            pinned(&pins, Path::new(&home))?
        }
    };
    located(tool)
}

/// `tool` when it is a file, else the error that fails the test.
pub fn located(tool: PathBuf) -> Result<PathBuf, String> {
    if tool.is_file() {
        Ok(tool)
    } else {
        Err(format!(
            "no {}: run `cargo xtask bootstrap`, or set LLVM_OBJDUMP",
            tool.display()
        ))
    }
}

/// `elf`'s listing from `start` to `stop` by [`find`]'s llvm-objdump. ⚠ A missing tool panics: the
/// test fails, never skips.
pub fn disassemble(elf: &[u8], start: u64, stop: u64) -> Vec<Line> {
    let tool = find().unwrap_or_else(|e| panic!("llvm-objdump: {e}"));
    let dir = std::env::temp_dir();
    // One file per call: tests run in parallel threads of one process.
    static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let call = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = dir.join(format!(
        "atlas-elftest-objdump-{}-{call}-{start:x}.elf",
        std::process::id()
    ));
    std::fs::write(&path, elf).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let out = Command::new(tool)
        .arg("-d")
        .arg("--x86-asm-syntax=intel")
        .arg(format!("--start-address={start:#x}"))
        .arg(format!("--stop-address={stop:#x}"))
        .arg(&path)
        .output()
        .unwrap_or_else(|e| panic!("llvm-objdump: {e}"));
    std::fs::remove_file(&path).ok();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    parse(&String::from_utf8_lossy(&out.stdout))
}

/// `  401000: 55      push    rbp` (bytes, then the mnemonic after a tab)
fn parse(text: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    for raw in text.lines() {
        let Some((addr, rest)) = raw.trim_start().split_once(':') else {
            continue;
        };
        let Ok(address) = u64::from_str_radix(addr.trim(), 16) else {
            continue;
        };
        let mut bytes = Vec::new();
        let mut words = rest.split_whitespace().peekable();
        while let Some(w) = words.peek() {
            match (w.len(), u8::from_str_radix(w, 16)) {
                (2, Ok(b)) => {
                    bytes.push(b);
                    words.next();
                }
                _ => break,
            }
        }
        let mnemonic = words
            .find(|w| !matches!(*w, "rep" | "repe" | "repne" | "lock" | "notrack" | "bnd"))
            .unwrap_or("")
            .to_string();
        if !bytes.is_empty() {
            lines.push(Line {
                address,
                bytes,
                mnemonic,
            });
        }
    }
    lines
}
