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

mod calls;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The schema the JSON names, which a consumer refers to: `/2` since stage 3's tables
/// (decision-28 point 8).
pub const SCHEMA: &str = "orbatlas-kernel-summary/2";

/// The files beside a platform's headers.
pub const JSON_FILE: &str = "kernel-interfaces.json";
pub const SYSCALLS_CSV: &str = "kernel-syscalls.csv";
pub const IOCTLS_CSV: &str = "kernel-ioctls.csv";
pub const DEVICES_CSV: &str = "kernel-devices.csv";
pub const SYSCTLS_CSV: &str = "kernel-sysctls.csv";
pub const NOT_READ_CSV: &str = "kernel-not-read.csv";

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

/// How an image reaches a syscall number, as its kernel record says (ATL-88 stage 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageHow {
    /// `kernel.stubs.found[].nr`: a function of the image is a stub.
    Stub,
    /// `kernel.stub_calls.functions[].calls[].nr`: a function calls a stub of its own image.
    StubCall,
    /// `kernel.imports.found[]` called, jumped to or called through its slot, whose NID another
    /// image exports as a stub: the number that image's stub puts in rax.
    ImportStub,
    /// An inline `syscall` (stage 3, K3h): not written yet.
    Inline,
}

impl ImageHow {
    /// The word the files write it as: `stub`, `stub_call`, `import_stub`, `inline`.
    pub fn word(self) -> &'static str {
        match self {
            ImageHow::Stub => "stub",
            ImageHow::StubCall => "stub_call",
            ImageHow::ImportStub => "import_stub",
            ImageHow::Inline => "inline",
        }
    }
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// An image reaching a number (ATL-88 stage 2): the image, how, and through which NID and which
/// exporting image where the number is another image's stub's.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ImageReach {
    /// The image's file name, as its library files name it.
    pub image: String,
    pub how: ImageHow,
    /// The NID: the stub's export (`stub`), or the import (`import_stub`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
    /// The image exporting the stub an import reaches (`import_stub`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// The NID is exported as a stub with more than one number, by one image or by two: a fact of
    /// the data, never resolved here.
    #[serde(default, skip_serializing_if = "is_false")]
    pub conflict: bool,
}

/// One syscall number and every function that reaches it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyscallRow {
    pub nr: u64,
    /// Sorted by (library, nid).
    pub reached_by: Vec<Reach>,
    /// Every image whose kernel record reaches the number, sorted, each once (ATL-88 stage 2);
    /// absent where no library file holds a kernel record.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<ImageReach>,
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
    /// The paths an fd given with the command at a site was opened from, by a watched open of the
    /// same image (ATL-88 stage 3), sorted; absent where none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub devices: Vec<String>,
    /// Every function of an image whose kernel record gives the command to ioctl at a site (ATL-88
    /// stage 3), sorted; absent where none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<SiteRef>,
}

/// A function of an image, by the image's file name, its start and its exports (ATL-88 stage 3).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SiteRef {
    pub image: String,
    /// Its start: `0x` and lowercase hex.
    pub function: String,
    /// The NIDs its exports have, sorted; absent where it is no export.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nids: Vec<String>,
    /// The name names/ declares for the first of `nids` that it names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// A path a watched open is given, or a listed string no watched call is seen to open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceRow {
    pub path: String,
    /// Whether a watched call is seen to open it.
    pub opened: bool,
    /// The functions that open it (`open`, `_open`, `openat`), sorted.
    pub via: Vec<String>,
    /// The flags given with it, `0x` hex, by value.
    pub flags: Vec<String>,
    /// How many sites open it.
    pub sites: u64,
    /// Every image that opens it or holds it as a listed string, sorted.
    pub images: Vec<String>,
    /// Every function that opens it, sorted.
    pub functions: Vec<SiteRef>,
}

/// A sysctl MIB given to `sysctl`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MibRow {
    pub mib: Vec<u64>,
    pub sites: u64,
    pub functions: Vec<SiteRef>,
}

/// A sysctl name given to `sysctlbyname` or `sysctlnametomib`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SysctlNameRow {
    pub name: String,
    pub via: Vec<String>,
    pub sites: u64,
    pub functions: Vec<SiteRef>,
}

/// The sysctls the images name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sysctls {
    /// Sorted by the MIB.
    pub mibs: Vec<MibRow>,
    /// Sorted by the name.
    pub names: Vec<SysctlNameRow>,
}

/// A protection, and for mmap the flags, given to `mmap` or `mprotect`: each the one value its
/// position holds on every path of a site, absent where it holds none or several.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MmapRow {
    pub callee: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prot: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flags: Option<String>,
    pub sites: u64,
    pub functions: Vec<SiteRef>,
}

/// A name given to a function that names an object: `sem_open`, `sem_unlink`, `shm_open`,
/// `shm_unlink` at their name, and every string an `any` row's position holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamedRow {
    pub name: String,
    /// The function given it, and its NID.
    pub callee: String,
    pub nid: String,
    pub position: u64,
    /// For an `any` row: whether names/ declares the function's parameters (only positions below
    /// their count are listed then; all six where it does not, decision-28 point 7). Absent for a
    /// row of a prototype.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declared: Option<bool>,
    pub sites: u64,
    pub functions: Vec<SiteRef>,
}

/// The watched function a site calls, as its record names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Callee {
    pub name: String,
    pub nid: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library: Option<String>,
}

/// One site the stage 3 sections do not read (ATL-97): a watched call's (`calls.not_read`) or an
/// inline syscall's (`syscalls.not_read`), as its image's kernel record names it. A fact not
/// listed may be one of these sites'.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotReadSite {
    /// The image's file name and the sha256 of its bytes.
    pub image: String,
    pub sha256: String,
    /// `call` (a watched call) or `inline-syscall`.
    pub kind: String,
    /// The site's address: `0x` and lowercase hex.
    pub at: String,
    /// The start of the function holding it; absent where none does (`no-function`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub function: Option<String>,
    /// The NIDs the function's exports have, sorted; absent where it is no export.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nids: Vec<String>,
    /// The name names/ declares for the first of `nids` that it names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The watched function called; absent for an inline syscall.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub callee: Option<Callee>,
    /// Why it is not read: `no-function`, `undecodable`, `indirect-jump`, `too-many-states`,
    /// `too-many-paths`, `unreached`; with what it is about (`about`) or its `limit` where the
    /// reason has one.
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u64>,
}

/// What the stage 3 sections do not read, counted by reason.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotRead {
    /// Watched sites not read (`calls.not_read`).
    pub calls: BTreeMap<String, u64>,
    /// Positions of the sites read not established, each (site, position, reason) once.
    pub positions: BTreeMap<String, u64>,
    /// Inline syscalls not read (`syscalls.not_read`).
    pub syscalls: BTreeMap<String, u64>,
    /// Syscall numbers not established, each (syscall, reason) once.
    pub numbers: BTreeMap<String, u64>,
}

impl NotRead {
    fn is_empty(&self) -> bool {
        self.calls.is_empty()
            && self.positions.is_empty()
            && self.syscalls.is_empty()
            && self.numbers.is_empty()
    }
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
    /// How many distinct images' kernel records were read (ATL-88 stage 2); absent where no
    /// library file holds one, so stage 1's document keeps its bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub images_scanned: Option<u64>,
    /// Sorted by nr.
    pub syscalls: Vec<SyscallRow>,
    /// Sorted by the command's value.
    pub ioctls: Vec<IoctlRow>,
    /// The paths opened and the listed strings, sorted by path (ATL-88 stage 3); absent where none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub devices: Vec<DeviceRow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sysctls: Option<Sysctls>,
    /// Sorted by (callee, prot, flags).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mmaps: Vec<MmapRow>,
    /// Sorted by (callee, position, name).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub named: Vec<NamedRow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_read: Option<NotRead>,
    /// Every site counted in `not_read.calls` and `not_read.syscalls`, each once, sorted by (image,
    /// sha256, kind, address) (ATL-97); absent where none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not_read_sites: Vec<NotReadSite>,
}

impl Summary {
    /// The strings it lists that were read from console images (ATL-88 stage 3): each device path,
    /// sysctl name and named object's name, sorted, each once. The site holds them to this host's
    /// paths alone (decision-29 point 1).
    pub fn console_strings(&self) -> Vec<String> {
        let mut out: BTreeSet<String> = self.devices.iter().map(|d| d.path.clone()).collect();
        out.extend(self.named.iter().map(|r| r.name.clone()));
        if let Some(x) = &self.sysctls {
            out.extend(x.names.iter().map(|r| r.name.clone()));
        }
        out.into_iter().collect()
    }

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
            devices: Vec::new(),
            images: Vec::new(),
        },
    ))
}

/// A use of a command as it is collected: (library, NID, position, offset, bits).
type UseKey = (String, String, u64, u64, Option<u64>);

/// The summary of `files` (each library's measured document of one platform's root, by library
/// name) and `images` (the kernel record of each image of the root no library reads, its
/// `images/<image>/kernel.json`, ATL-88 stage 2) of `platform` at `firmware`, each function named
/// as `names` (NID → the name names/ declares) names it. Never refused: a field that does not read is left out, and nothing gives
/// empty lists.
pub fn summary(
    platform: &str,
    firmware: &str,
    files: &[(String, Value)],
    images: &[Value],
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
    let records = records(files, images);
    let (images_scanned, mut by_image) = image_reach(&records);
    let joined = calls::join(records.values().copied());
    for (value, (row, _, _)) in &joined.ioctls {
        ioctls
            .entry(*value)
            .or_insert_with(|| (row.clone(), BTreeSet::new()));
    }
    let mut stage_3 = joined.ioctls;
    for nr in by_image.keys() {
        syscalls.entry(*nr).or_default();
    }
    let s = Summary {
        schema: SCHEMA.to_string(),
        platform: platform.to_string(),
        firmware: firmware.to_string(),
        libraries: libraries.into_iter().collect(),
        images_scanned,
        syscalls: syscalls
            .into_iter()
            .map(|(nr, by)| SyscallRow {
                nr,
                images: by_image
                    .remove(&nr)
                    .unwrap_or_default()
                    .into_iter()
                    .collect(),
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
            .into_iter()
            .map(|(value, (row, uses))| {
                let (devices, images) = stage_3
                    .remove(&value)
                    .map(|(_, d, i)| (d.into_iter().collect(), i.into_iter().collect()))
                    .unwrap_or_default();
                (row, uses, devices, images)
            })
            .map(|(row, uses, devices, images)| IoctlRow {
                devices,
                images,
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
        devices: joined.devices,
        sysctls: joined.sysctls,
        mmaps: joined.mmaps,
        named: joined.named,
        not_read: joined.not_read,
        not_read_sites: joined.not_read_sites,
    };
    named(s, names)
}

/// The kernel records of `files` (each library's document) and of `images` (the record of each
/// image no library reads), each image once by the file name and the sha256 its record names.
fn records<'v>(
    files: &'v [(String, Value)],
    images: &'v [Value],
) -> BTreeMap<(String, String), &'v Value> {
    let mut records: BTreeMap<(String, String), &Value> = BTreeMap::new();
    // The image the record was read from, which for a library measured from another of its images
    // is that image, not the one its document names.
    let kernels = files.iter().filter_map(|(_, doc)| doc.get("kernel"));
    for kernel in kernels.chain(images) {
        let Some(name) = kernel["image"].as_str() else {
            continue;
        };
        let sha = kernel["sha256"].as_str().unwrap_or_default();
        records
            .entry((name.to_string(), sha.to_string()))
            .or_insert(kernel);
    }
    records
}

/// The kernel records `records`, each image's once: how many there are (`None` where there is
/// none), and every number each reaches, by number (section 3.3 of the plan, steps 1-4): a stub of
/// the image, a stub call in it, and an import called, jumped to or called through its slot whose
/// NID another image exports as a stub, the stub's number through that image; and (stage 3) an
/// inline syscall's. A NID exported as a stub with two numbers is listed with both, each a
/// conflict.
fn image_reach(
    records: &BTreeMap<(String, String), &Value>,
) -> (Option<u64>, BTreeMap<u64, BTreeSet<ImageReach>>) {
    if records.is_empty() {
        return (None, BTreeMap::new());
    }
    // Step 1: each NID a stub of which image, with which number.
    let mut stubbed: BTreeMap<&str, BTreeSet<(u64, &str)>> = BTreeMap::new();
    for ((image, _), k) in records {
        for s in each(&k["stubs"]["found"]) {
            let Some(nr) = number(&s["nr"]) else { continue };
            for n in each(&s["nids"]).filter_map(Value::as_str) {
                stubbed.entry(n).or_default().insert((nr, image.as_str()));
            }
        }
    }
    let conflict = |nid: &str| {
        stubbed
            .get(nid)
            .is_some_and(|s| s.iter().map(|(nr, _)| nr).collect::<BTreeSet<_>>().len() > 1)
    };
    let mut out: BTreeMap<u64, BTreeSet<ImageReach>> = BTreeMap::new();
    let mut add = |nr: u64, r: ImageReach| {
        out.entry(nr).or_default().insert(r);
    };
    for ((image, _), k) in records {
        let reach = |how, via: Option<&str>, from: Option<&str>| ImageReach {
            image: image.clone(),
            how,
            via: via.map(str::to_string),
            from: from.map(str::to_string),
            conflict: via.is_some_and(conflict),
        };
        for s in each(&k["stubs"]["found"]) {
            let Some(nr) = number(&s["nr"]) else { continue };
            let nids: Vec<&str> = each(&s["nids"]).filter_map(Value::as_str).collect();
            if nids.is_empty() {
                add(nr, reach(ImageHow::Stub, None, None));
            }
            for n in nids {
                add(nr, reach(ImageHow::Stub, Some(n), None));
            }
        }
        for f in each(&k["stub_calls"]["functions"]) {
            for c in each(&f["calls"]) {
                if let Some(nr) = number(&c["nr"]) {
                    add(nr, reach(ImageHow::StubCall, None, None));
                }
            }
        }
        for u in each(&k["imports"]["found"]) {
            let Some(nid) = u["nid"].as_str() else {
                continue;
            };
            let used: u64 = ["call", "tail", "indirect"]
                .iter()
                .filter_map(|c| number(&u[*c]))
                .sum();
            if used == 0 {
                continue;
            }
            for (nr, from) in stubbed.get(nid).into_iter().flatten() {
                add(*nr, reach(ImageHow::ImportStub, Some(nid), Some(from)));
            }
        }
        for s in each(&k["syscalls"]["found"]) {
            for v in each(&s["values"]) {
                if let Some(nr) = number(&v["nr"]) {
                    add(nr, reach(ImageHow::Inline, None, None));
                }
            }
        }
    }
    (Some(records.len() as u64), out)
}

/// `s` with every function named as `names` (NID → name) names it, and no other name: the names
/// alone change, so a summary read once is named again after an edit of names/.
pub fn named(mut s: Summary, names: &BTreeMap<String, String>) -> Summary {
    let name = |f: &mut FunctionRef| f.name = names.get(&f.nid).cloned();
    for r in &mut s.syscalls {
        r.reached_by.iter_mut().for_each(|x| name(&mut x.function));
    }
    let site = |f: &mut SiteRef| f.name = f.nids.iter().find_map(|n| names.get(n)).cloned();
    for r in &mut s.ioctls {
        r.uses.iter_mut().for_each(|u| name(&mut u.function));
        r.images.iter_mut().for_each(site);
    }
    for r in &mut s.devices {
        r.functions.iter_mut().for_each(site);
    }
    if let Some(x) = &mut s.sysctls {
        x.mibs
            .iter_mut()
            .flat_map(|r| r.functions.iter_mut())
            .for_each(site);
        x.names
            .iter_mut()
            .flat_map(|r| r.functions.iter_mut())
            .for_each(site);
    }
    for r in &mut s.mmaps {
        r.functions.iter_mut().for_each(site);
    }
    for r in &mut s.named {
        r.functions.iter_mut().for_each(site);
    }
    for r in &mut s.not_read_sites {
        r.name = r.nids.iter().find_map(|n| names.get(n)).cloned();
    }
    s
}

/// `s` with each `any` row's names cut to the positions names/ declares parameters for (`params`:
/// NID → how many the function's names entry declares), every row of a function names/ declares
/// none of marked so (decision-28 point 7). The rows of a prototype are as they are.
pub fn declared(mut s: Summary, params: &BTreeMap<String, usize>) -> Summary {
    s.named.retain_mut(|r| {
        if r.declared.is_none() {
            return true;
        }
        match params.get(&r.nid) {
            Some(n) => {
                r.declared = Some(true);
                r.position < *n as u64
            }
            None => {
                r.declared = Some(false);
                true
            }
        }
    });
    s
}

/// How many parameters names/ declares for each function that has a `params` list, by NID.
pub fn params_of<'n>(
    names: impl Into<crate::names_dir::NamesDir<'n>>,
) -> Result<BTreeMap<String, usize>, String> {
    let names = names.into();
    let mut out = BTreeMap::new();
    for library in crate::generate::libraries(names) {
        let doc = crate::progress::names_of(names, &library)?;
        for e in each(doc.get("functions").unwrap_or(&Value::Null)) {
            if let (Some(f), Some(p)) = (e["function"].as_str(), e["params"].as_array()) {
                out.insert(atlas_shared::nid(f), p.len());
            }
        }
    }
    Ok(out)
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
/// library file directly in it, as the image measured it ([`crate::generate::image_for`]), and the
/// kernel record of every image of its `images/` (ATL-88 stage 2).
pub fn of_roots(roots: &[crate::roots::Root]) -> Result<Summary, String> {
    let newest = roots.last().ok_or("no root to read")?;
    let target = crate::platform::Target::of_dir(&newest.dir);
    let mut files = Vec::new();
    for library in crate::generate::measured_libraries(&newest.dir) {
        let doc = crate::generate::image_for(&newest.dir, &library).map_err(|e| e.0)?;
        files.push((library, doc));
    }
    let mut images = Vec::new();
    for image in atlas_format::image_kernel::images(&newest.dir) {
        let mut doc = atlas_format::image_kernel::read(&atlas_format::image_kernel::dir(
            &newest.dir,
            &image,
        ))?;
        images.push(doc["kernel"].take());
    }
    Ok(summary(
        target.platform,
        &newest.firmware,
        &files,
        &images,
        &BTreeMap::new(),
    ))
}

/// The three files of `s` with every function named as `names` (a platform's names/) names it, by
/// file name: what `generate` writes beside the headers, and the preview after each edit.
pub fn named_files<'n>(
    s: Summary,
    names: impl Into<crate::names_dir::NamesDir<'n>>,
) -> Result<BTreeMap<String, String>, String> {
    let names = names.into();
    Ok(files(&declared(
        named(s, &names_of(names)?),
        &params_of(names)?,
    )))
}

/// The three files of `s`, by file name.
pub fn files(s: &Summary) -> BTreeMap<String, String> {
    BTreeMap::from([
        (JSON_FILE.to_string(), render_json(s)),
        (SYSCALLS_CSV.to_string(), render_syscalls_csv(s)),
        (IOCTLS_CSV.to_string(), render_ioctls_csv(s)),
        (DEVICES_CSV.to_string(), render_devices_csv(s)),
        (SYSCTLS_CSV.to_string(), render_sysctls_csv(s)),
        (NOT_READ_CSV.to_string(), render_not_read_csv(s)),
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

/// A function's fields of a CSV row: image, function, its NIDs joined with `;`, name.
fn site_fields(f: &SiteRef) -> [String; 4] {
    [
        f.image.clone(),
        f.function.clone(),
        f.nids.join(";"),
        f.name.clone().unwrap_or_default(),
    ]
}

/// `kernel-devices.csv`: a header, then one row per (path, function) in the summary's order, and
/// for a path no function opens, one per image that holds it.
pub fn render_devices_csv(s: &Summary) -> String {
    let mut out =
        String::from("platform,firmware,path,opened,via,flags,sites,image,function,nid,name\n");
    for r in &s.devices {
        let head = [
            s.platform.clone(),
            s.firmware.clone(),
            r.path.clone(),
            r.opened.to_string(),
            r.via.join(";"),
            r.flags.join(";"),
            r.sites.to_string(),
        ];
        if r.functions.is_empty() {
            for image in &r.images {
                let mut row = head.to_vec();
                row.extend([image.clone(), String::new(), String::new(), String::new()]);
                out.push_str(&line(&row));
            }
        }
        for f in &r.functions {
            let mut row = head.to_vec();
            row.extend(site_fields(f));
            out.push_str(&line(&row));
        }
    }
    out
}

/// `kernel-sysctls.csv`: a header, then one row per (MIB, function) and per (name, function), the
/// MIBs first, in the summary's order. A MIB is written with its entries joined by `.`.
pub fn render_sysctls_csv(s: &Summary) -> String {
    let mut out = String::from("platform,firmware,kind,sysctl,via,sites,image,function,nid,name\n");
    let Some(x) = &s.sysctls else {
        return out;
    };
    let mib = |m: &[u64]| m.iter().map(u64::to_string).collect::<Vec<_>>().join(".");
    let rows = x
        .mibs
        .iter()
        .map(|r| {
            (
                "mib",
                mib(&r.mib),
                "sysctl".to_string(),
                r.sites,
                &r.functions,
            )
        })
        .chain(x.names.iter().map(|r| {
            (
                "name",
                r.name.clone(),
                r.via.join(";"),
                r.sites,
                &r.functions,
            )
        }));
    for (kind, sysctl, via, sites, functions) in rows {
        for f in functions {
            let mut row = vec![
                s.platform.clone(),
                s.firmware.clone(),
                kind.to_string(),
                sysctl.clone(),
                via.clone(),
                sites.to_string(),
            ];
            row.extend(site_fields(f));
            out.push_str(&line(&row));
        }
    }
    out
}

/// `kernel-not-read.csv` (ATL-97): a header, then one row per site not read, in the summary's
/// order. `callee` is the watched function's name, or `inline syscall`.
pub fn render_not_read_csv(s: &Summary) -> String {
    let mut out = String::from(
        "platform,firmware,image,sha256,kind,at,function,nid,name,callee,callee_nid,callee_library,reason,about,limit\n",
    );
    for r in &s.not_read_sites {
        let (callee, nid, library) = match &r.callee {
            Some(c) => (
                c.name.clone(),
                c.nid.clone(),
                c.library.clone().unwrap_or_default(),
            ),
            None => ("inline syscall".to_string(), String::new(), String::new()),
        };
        out.push_str(&line(&[
            s.platform.clone(),
            s.firmware.clone(),
            r.image.clone(),
            r.sha256.clone(),
            r.kind.clone(),
            r.at.clone(),
            r.function.clone().unwrap_or_default(),
            r.nids.join(";"),
            r.name.clone().unwrap_or_default(),
            callee,
            nid,
            library,
            r.reason.clone(),
            r.about.clone().unwrap_or_default(),
            r.limit.map(|l| l.to_string()).unwrap_or_default(),
        ]));
    }
    out
}
