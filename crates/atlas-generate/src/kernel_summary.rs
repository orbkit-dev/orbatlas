// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `include/<tree>/kernel-interfaces.json` and its two flat tables, `kernel-syscalls.csv` and
//! `kernel-ioctls.csv` (ATL-88 stage 1): what one platform's library files of measured/ already
//! hold of the kernel interfaces its system libraries use. Each syscall number with every measured
//! function that reaches it and how the file says so; each ioctl command decoded by
//! `sys/sys/ioccom.h` with every function whose run stored into its argument. An aggregation of
//! measured fields, nothing measured anew; numbers only, no claim of what a number or a command
//! does (decision-20: PS5 has no syscall table, and PS4's numbers are not known to be FreeBSD's).
//! A function's name is the one names/ gives its NID (measurement vs choice), nothing else.
//! docs/kernel-summary-schema.md is the specification.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The schema the JSON names, which a consumer refers to.
pub const SCHEMA: &str = "orbatlas-kernel-summary/1";

/// The files beside a platform's headers.
pub const JSON_FILE: &str = "kernel-interfaces.json";
pub const SYSCALLS_CSV: &str = "kernel-syscalls.csv";
pub const IOCTLS_CSV: &str = "kernel-ioctls.csv";

/// How a measured function reaches a syscall number, as the field it is read from names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    /// `syscalls[].nr`: a run reached the syscall instruction.
    Run,
    /// `stub_calls.calls[].nr`: a direct call to a stub, read from the code.
    StubCall,
    /// `syscall_stub.nr`: the export itself is a stub.
    Stub,
    /// `sdk_gates.arms[].syscalls[]` or `.stub_calls[]`: an arm's run.
    GateArm,
}

impl How {
    /// The word the files write it as: `run`, `stub_call`, `stub`, `gate_arm`.
    pub fn word(self) -> &'static str {
        match self {
            How::Run => "run",
            How::StubCall => "stub_call",
            How::Stub => "stub",
            How::GateArm => "gate_arm",
        }
    }
}

/// One function of a library file, by its NID, with its name where names/ declares it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FunctionRef {
    pub library: String,
    pub nid: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// A function reaching a number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reach {
    #[serde(flatten)]
    pub function: FunctionRef,
    /// Every way this function reaches the number, sorted, each once.
    pub how: Vec<How>,
}

/// One syscall number and every function that reaches it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyscallRow {
    pub nr: u64,
    /// Sorted by (library, nid).
    pub reached_by: Vec<Reach>,
}

/// One field a function stored into an ioctl's argument.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IoctlUse {
    #[serde(flatten)]
    pub function: FunctionRef,
    /// The argument position whose store was seen, and where in the structure.
    pub position: u64,
    pub offset: u64,
    pub bits: Option<u64>,
}

/// One ioctl command, decoded, and every use of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IoctlRow {
    /// `0x` and eight lowercase hex digits.
    pub command: String,
    /// `void`, `out`, `in`, `in_out` (atlas_format::schema::direction_name).
    pub direction: String,
    pub size: u32,
    /// The group byte, `0x` and two hex digits.
    pub group: String,
    /// The group as a character where it is printable ASCII (`'H'`).
    pub group_char: Option<char>,
    pub number: u32,
    /// Sorted by (library, nid, position, offset).
    pub uses: Vec<IoctlUse>,
}

/// One platform's summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    /// [`SCHEMA`].
    pub schema: String,
    /// `ps4` or `ps5`.
    pub platform: String,
    /// The firmware of the root read.
    pub firmware: String,
    /// Every library file read, sorted.
    pub libraries: Vec<String>,
    /// Sorted by nr.
    pub syscalls: Vec<SyscallRow>,
    /// Sorted by the command's value.
    pub ioctls: Vec<IoctlRow>,
}

impl Summary {
    /// The numbers it lists, and the commands.
    pub fn numbers(&self) -> BTreeSet<u64> {
        self.syscalls.iter().map(|r| r.nr).collect()
    }

    pub fn commands(&self) -> BTreeSet<String> {
        self.ioctls.iter().map(|r| r.command.clone()).collect()
    }

    /// What it lists of the function `nid` of `library`: each number it reaches with how, each
    /// command it uses.
    pub fn of_function(&self, library: &str, nid: &str) -> (Vec<(u64, Vec<How>)>, Vec<String>) {
        let is = |f: &FunctionRef| f.library == library && f.nid == nid;
        let numbers = self
            .syscalls
            .iter()
            .filter_map(|r| {
                r.reached_by
                    .iter()
                    .find(|x| is(&x.function))
                    .map(|x| (r.nr, x.how.clone()))
            })
            .collect();
        let commands = self
            .ioctls
            .iter()
            .filter(|r| r.uses.iter().any(|u| is(&u.function)))
            .map(|r| r.command.clone())
            .collect();
        (numbers, commands)
    }
}

/// A u64 of `v`, `None` where it is none.
fn number(v: &Value) -> Option<u64> {
    v.as_u64()
}

/// Every element of the array at `v`, none where it is no array.
fn each(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

/// Every `(nr, how)` one measured record names.
fn reached(record: &Value) -> Vec<(u64, How)> {
    let mut out = Vec::new();
    out.extend(
        each(&record["syscalls"])
            .filter_map(|s| number(&s["nr"]))
            .map(|n| (n, How::Run)),
    );
    out.extend(
        each(&record["stub_calls"]["calls"])
            .filter_map(|c| number(&c["nr"]))
            .map(|n| (n, How::StubCall)),
    );
    out.extend(number(&record["syscall_stub"]["nr"]).map(|n| (n, How::Stub)));
    for arm in each(&record["sdk_gates"]["arms"]) {
        out.extend(
            each(&arm["syscalls"])
                .chain(each(&arm["stub_calls"]))
                .filter_map(number)
                .map(|n| (n, How::GateArm)),
        );
    }
    out
}

/// The decoded command of `command` and its row's fields, or `None` where it does not read as a
/// command ([`atlas_format::conventions::address`], [`atlas_shared::ioccom::decode`]).
fn command_row(command: &str) -> Option<(u64, IoctlRow)> {
    let value = atlas_format::conventions::address(command)?;
    let d = atlas_shared::ioccom::decode(value)?;
    let group = d.group;
    Some((
        value,
        IoctlRow {
            command: format!("{value:#010x}"),
            direction: atlas_format::schema::direction_name(d.direction).to_string(),
            size: d.length,
            group: format!("{group:#04x}"),
            group_char: (0x21..=0x7e).contains(&group).then_some(group as char),
            number: u32::from(d.number),
            uses: Vec::new(),
        },
    ))
}

/// A use of a command as it is collected: (library, NID, position, offset, bits).
type UseKey = (String, String, u64, u64, Option<u64>);

/// The summary of `files` (each library's measured document of one platform's root, by library
/// name) of `platform` at `firmware`, each function named as `names` (NID → the name names/
/// declares) names it. Never refused: a field that does not read is left out, and nothing gives
/// empty lists.
pub fn summary(
    platform: &str,
    firmware: &str,
    files: &[(String, Value)],
    names: &BTreeMap<String, String>,
) -> Summary {
    let libraries: BTreeSet<String> = files.iter().map(|(l, _)| l.clone()).collect();
    let mut syscalls: BTreeMap<u64, BTreeMap<(String, String), BTreeSet<How>>> = BTreeMap::new();
    let mut ioctls: BTreeMap<u64, (IoctlRow, BTreeSet<UseKey>)> = BTreeMap::new();
    for (library, doc) in files {
        let Some(functions) = doc["functions"].as_object() else {
            continue;
        };
        for (nid, record) in functions {
            for (nr, how) in reached(record) {
                syscalls
                    .entry(nr)
                    .or_default()
                    .entry((library.clone(), nid.clone()))
                    .or_default()
                    .insert(how);
            }
            for field in each(&record["ioctl_fields"]["fields"]) {
                let (Some(command), Some(position), Some(offset)) = (
                    field["command"].as_str(),
                    number(&field["position"]),
                    number(&field["offset"]),
                ) else {
                    continue;
                };
                let Some((value, row)) = command_row(command) else {
                    continue;
                };
                ioctls
                    .entry(value)
                    .or_insert_with(|| (row, BTreeSet::new()))
                    .1
                    .insert((
                        library.clone(),
                        nid.clone(),
                        position,
                        offset,
                        number(&field["bits"]),
                    ));
            }
        }
    }
    let s = Summary {
        schema: SCHEMA.to_string(),
        platform: platform.to_string(),
        firmware: firmware.to_string(),
        libraries: libraries.into_iter().collect(),
        syscalls: syscalls
            .into_iter()
            .map(|(nr, by)| SyscallRow {
                nr,
                reached_by: by
                    .into_iter()
                    .map(|((library, nid), how)| Reach {
                        function: FunctionRef {
                            library,
                            nid,
                            name: None,
                        },
                        how: how.into_iter().collect(),
                    })
                    .collect(),
            })
            .collect(),
        ioctls: ioctls
            .into_values()
            .map(|(row, uses)| IoctlRow {
                uses: uses
                    .into_iter()
                    .map(|(library, nid, position, offset, bits)| IoctlUse {
                        function: FunctionRef {
                            library,
                            nid,
                            name: None,
                        },
                        position,
                        offset,
                        bits,
                    })
                    .collect(),
                ..row
            })
            .collect(),
    };
    named(s, names)
}

/// `s` with every function named as `names` (NID → name) names it, and no other name: the names
/// alone change, so a summary read once is named again after an edit of names/.
pub fn named(mut s: Summary, names: &BTreeMap<String, String>) -> Summary {
    let name = |f: &mut FunctionRef| f.name = names.get(&f.nid).cloned();
    for r in &mut s.syscalls {
        r.reached_by.iter_mut().for_each(|x| name(&mut x.function));
    }
    for r in &mut s.ioctls {
        r.uses.iter_mut().for_each(|u| name(&mut u.function));
    }
    s
}

/// Every function names/ declares, by NID: each library's names file's `function`s (and those a
/// session holds edited), its NID the name's.
pub fn names_of<'n>(
    names: impl Into<crate::names_dir::NamesDir<'n>>,
) -> Result<BTreeMap<String, String>, String> {
    let names = names.into();
    let mut out = BTreeMap::new();
    for library in crate::generate::libraries(names) {
        let doc = crate::progress::names_of(names, &library)?;
        for e in each(doc.get("functions").unwrap_or(&Value::Null)) {
            if let Some(f) = e["function"].as_str() {
                out.insert(atlas_shared::nid(f), f.to_string());
            }
        }
    }
    Ok(out)
}

/// The summary of the newest of `roots` (one platform's), its functions not yet named: every
/// library file directly in it, as the image measured it ([`crate::generate::image_for`]).
pub fn of_roots(roots: &[crate::roots::Root]) -> Result<Summary, String> {
    let newest = roots.last().ok_or("no root to read")?;
    let target = crate::platform::Target::of_dir(&newest.dir);
    let mut files = Vec::new();
    for library in crate::generate::measured_libraries(&newest.dir) {
        let doc = crate::generate::image_for(&newest.dir, &library).map_err(|e| e.0)?;
        files.push((library, doc));
    }
    Ok(summary(
        target.platform,
        &newest.firmware,
        &files,
        &BTreeMap::new(),
    ))
}

/// The three files of `s` with every function named as `names` (a platform's names/) names it, by
/// file name: what `generate` writes beside the headers, and the preview after each edit.
pub fn named_files<'n>(
    s: Summary,
    names: impl Into<crate::names_dir::NamesDir<'n>>,
) -> Result<BTreeMap<String, String>, String> {
    Ok(files(&named(s, &names_of(names)?)))
}

/// The three files of `s`, by file name.
pub fn files(s: &Summary) -> BTreeMap<String, String> {
    BTreeMap::from([
        (JSON_FILE.to_string(), render_json(s)),
        (SYSCALLS_CSV.to_string(), render_syscalls_csv(s)),
        (IOCTLS_CSV.to_string(), render_ioctls_csv(s)),
    ])
}

/// The JSON: two-space indent and a final newline.
pub fn render_json(s: &Summary) -> String {
    serde_json::to_string_pretty(s).unwrap_or_default() + "\n"
}

/// A CSV field as RFC 4180 writes it: quoted, a quote doubled, only where it holds a comma, a quote
/// or a line end.
fn field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn line(fields: &[String]) -> String {
    fields
        .iter()
        .map(|f| field(f))
        .collect::<Vec<_>>()
        .join(",")
        + "\n"
}

/// `kernel-syscalls.csv`: a header, then one row per (nr, function) in the summary's order.
pub fn render_syscalls_csv(s: &Summary) -> String {
    let mut out = String::from("platform,firmware,nr,library,nid,name,how\n");
    for r in &s.syscalls {
        for x in &r.reached_by {
            out.push_str(&line(&[
                s.platform.clone(),
                s.firmware.clone(),
                r.nr.to_string(),
                x.function.library.clone(),
                x.function.nid.clone(),
                x.function.name.clone().unwrap_or_default(),
                x.how.iter().map(|h| h.word()).collect::<Vec<_>>().join(";"),
            ]));
        }
    }
    out
}

/// `kernel-ioctls.csv`: a header, then one row per (command, use) in the summary's order.
pub fn render_ioctls_csv(s: &Summary) -> String {
    let mut out = String::from(
        "platform,firmware,command,direction,size,group,group_char,number,library,nid,name,position,offset,bits\n",
    );
    for r in &s.ioctls {
        for u in &r.uses {
            out.push_str(&line(&[
                s.platform.clone(),
                s.firmware.clone(),
                r.command.clone(),
                r.direction.clone(),
                r.size.to_string(),
                r.group.clone(),
                r.group_char.map(String::from).unwrap_or_default(),
                r.number.to_string(),
                u.function.library.clone(),
                u.function.nid.clone(),
                u.function.name.clone().unwrap_or_default(),
                u.position.to_string(),
                u.offset.to_string(),
                u.bits.map(|b| b.to_string()).unwrap_or_default(),
            ]));
        }
    }
    out
}
