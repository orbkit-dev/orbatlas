// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What ghidra_image.rs and store.rs share: the pinned decomp run over an image written as Ghidra's
//! XML, and that XML read back.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use atlas_image::ghidra_image::BinaryImage;
use atlas_image::image::Naming;
use atlas_image::sce::SceImage;

/// The pinned Ghidra build: `bin/decomp` and `sleighhome/`.
pub fn ghidra() -> PathBuf {
    atlas_testkit::pins::ghidra().unwrap_or_else(|e| panic!("{e}"))
}

pub fn scratch(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("atlas-image-ghidra-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// The name of every function export of `raw`, one per address, as the XML names it: the name of
/// one of the NIDs exported there, else the first of them.
pub fn exports(raw: &[u8], naming: &Naming) -> Vec<String> {
    let sce = SceImage::parse(raw).expect("an SCE image");
    let mut at: BTreeMap<u64, Vec<&str>> = BTreeMap::new();
    for e in sce.exports.iter().filter(|e| e.is_function) {
        at.entry(e.address).or_default().push(&e.nid);
    }
    at.into_values()
        .map(|mut nids| {
            nids.sort();
            nids.iter()
                .find_map(|n| naming.names.get(*n).cloned())
                .unwrap_or(nids[0].to_string())
        })
        .collect()
}

/// decomp over `xml`, running `commands` after the load; its whole output.
pub fn decomp(g: &Path, xml: &Path, commands: &str) -> String {
    let mut child = Command::new(g.join("bin/decomp"))
        .env("SLEIGHHOME", g.join("sleighhome"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("decomp runs");
    let script = format!("load file {}\n{commands}quit\n", xml.display());
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(script.as_bytes())
        .expect("the script");
    let out = child.wait_with_output().expect("decomp exits");
    assert!(out.status.success(), "decomp: {out:?}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

pub fn write(dir: &Path, name: &str, image: &BinaryImage) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, &image.xml).expect("the XML");
    path
}

/// Each function's C, by name, when every one decompiled without an error; else what went wrong.
pub fn decompile_all(
    g: &Path,
    xml: &Path,
    prelude: &str,
    names: &[String],
) -> Result<BTreeMap<String, String>, String> {
    let mut commands = String::from(prelude);
    for n in names {
        commands.push_str(&format!("lo fu {n}\ndecompile\nprint C\n"));
    }
    let out = decomp(g, xml, &commands);
    if !out.contains("successfully loaded") {
        return Err(format!("not loaded:\n{out}"));
    }
    if let Some(line) = out
        .lines()
        // tiny exports __error (ps4-abi ABI-130): its name is no error.
        .find(|l| {
            l.to_ascii_lowercase()
                .replace("__error", "")
                .contains("error")
                || l.contains("Unable")
        })
    {
        return Err(format!("{line}\n{out}"));
    }
    let mut c = BTreeMap::new();
    for part in out.split("[decomp]> lo fu ").skip(1) {
        let name = part.lines().next().unwrap_or("").trim().to_string();
        let Some(text) = part.split("[decomp]> print C").nth(1) else {
            return Err(format!("{name}: nothing printed\n{out}"));
        };
        if !part.contains("Decompilation complete") || !text.contains(&format!("{name}(")) {
            return Err(format!("{name}: not decompiled\n{part}"));
        }
        c.insert(name, text.trim().to_string());
    }
    if c.len() != names.len() {
        return Err(format!("{} of {} decompiled\n{out}", c.len(), names.len()));
    }
    Ok(c)
}

/// The XML's chunks, read back: address and bytes.
pub fn chunks(xml: &str) -> Vec<(u64, Vec<u8>)> {
    xml.split("<bytechunk ")
        .skip(1)
        .map(|chunk| {
            let start = chunk
                .split("offset=\"0x")
                .nth(1)
                .and_then(|s| s.split('"').next())
                .expect("an offset");
            let hex: Vec<u8> = chunk
                .split_once('>')
                .expect("a chunk")
                .1
                .split('<')
                .next()
                .expect("its bytes")
                .bytes()
                .filter(u8::is_ascii_hexdigit)
                .collect();
            let bytes = hex
                .chunks(2)
                .map(|d| u8::from_str_radix(std::str::from_utf8(d).expect("hex"), 16).expect("hex"))
                .collect();
            (u64::from_str_radix(start, 16).expect("hex"), bytes)
        })
        .collect()
}

/// The little-endian word at `address` in the first chunk holding it.
pub fn word(chunks: &[(u64, Vec<u8>)], address: u64) -> Option<u64> {
    chunks.iter().find_map(|(start, bytes)| {
        let at = usize::try_from(address.checked_sub(*start)?).ok()?;
        Some(u64::from_le_bytes(bytes.get(at..at + 8)?.try_into().ok()?))
    })
}
