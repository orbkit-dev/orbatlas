// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The kernel records' stage 3 sections joined (ATL-88.26, the plan's K3j): the device paths a
//! watched call opens and the `/dev/` strings no call is seen to open, each ioctl command with the
//! paths its fd was opened from, the sysctl MIBs and names, mmap's and mprotect's protections and
//! flags, the names given to named objects, and what is not read, by reason. From the records'
//! `calls`, `syscalls` and `strings` alone: nothing measured here, nothing chosen.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::{
    command_row, each, Callee, DeviceRow, IoctlRow, MibRow, MmapRow, NamedRow, NotRead,
    NotReadSite, SiteRef, SysctlNameRow, Sysctls,
};

/// The functions that open a path, and the position of the path and of its flags. `shm_open`'s
/// name is a named object's, not a device's (decision-29 point 3).
const OPENS: &[(&str, u64, u64)] = &[("open", 0, 1), ("_open", 0, 1), ("openat", 1, 2)];

/// The functions that name an object, and the position of the name.
const NAMES: &[(&str, u64)] = &[
    ("sem_open", 0),
    ("sem_unlink", 0),
    ("shm_open", 0),
    ("shm_unlink", 0),
];

/// mmap's and mprotect's positions of the protection and of the flags.
const MAPS: &[(&str, u64, Option<u64>)] = &[("mmap", 2, Some(3)), ("mprotect", 2, None)];

/// The functions whose name is a sysctl's.
const SYSCTL_NAMES: &[&str] = &["sysctlbyname", "sysctlnametomib"];

/// What the stage 3 sections of every record give, joined.
#[derive(Debug, Default)]
pub(super) struct Joined {
    pub devices: Vec<DeviceRow>,
    /// Each ioctl command's value → its row's paths and sites.
    pub ioctls: BTreeMap<u64, (IoctlRow, BTreeSet<String>, BTreeSet<SiteRef>)>,
    pub sysctls: Option<Sysctls>,
    pub mmaps: Vec<MmapRow>,
    pub named: Vec<NamedRow>,
    pub not_read: Option<NotRead>,
    pub not_read_sites: Vec<NotReadSite>,
}

/// The argument at `position` of a site.
fn argument(site: &Value, position: u64) -> Option<&Value> {
    each(&site["arguments"]).find(|a| a["position"].as_u64() == Some(position))
}

/// The values of a position of a site.
fn values(site: &Value, position: u64) -> impl Iterator<Item = &Value> {
    argument(site, position)
        .map(|a| each(&a["values"]))
        .into_iter()
        .flatten()
}

/// The strings a position holds.
fn strings(site: &Value, position: u64) -> Vec<String> {
    values(site, position)
        .filter_map(|v| v["string"].as_str().map(str::to_string))
        .collect()
}

/// The integers a position holds, by value.
fn integers(site: &Value, position: u64) -> BTreeSet<u64> {
    values(site, position)
        .filter_map(|v| v["value"].as_str())
        .filter_map(atlas_format::conventions::address)
        .collect()
}

/// The one integer a position holds on every path, if it does.
fn single(site: &Value, position: u64) -> Option<u64> {
    let a = argument(site, position)?;
    let v: Vec<&Value> = each(&a["values"]).collect();
    match (v.as_slice(), each(&a["not_established"]).next()) {
        ([v], None) => atlas_format::conventions::address(v["value"].as_str()?),
        _ => None,
    }
}

fn hex(v: u64) -> String {
    format!("{v:#x}")
}

/// A site's function, named by its record's image and the function's start and exports.
fn site_ref(image: &str, site: &Value) -> SiteRef {
    SiteRef {
        image: image.to_string(),
        function: site["function"].as_str().unwrap_or_default().to_string(),
        nids: each(&site["nids"])
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect(),
        name: None,
    }
}

/// A row's sites as they are collected: how many, and the functions.
#[derive(Default)]
struct Sites {
    count: u64,
    functions: BTreeSet<SiteRef>,
}

impl Sites {
    fn add(&mut self, f: SiteRef) {
        self.count += 1;
        self.functions.insert(f);
    }
}

/// A device path as it is collected.
#[derive(Default)]
struct Device {
    via: BTreeSet<String>,
    flags: BTreeSet<u64>,
    sites: Sites,
    images: BTreeSet<String>,
}

/// Every record's stage 3 sections, joined. `records` is each image's kernel record once.
pub(super) fn join<'r>(records: impl IntoIterator<Item = &'r Value>) -> Joined {
    let mut devices: BTreeMap<String, Device> = BTreeMap::new();
    let mut listed: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut ioctls: BTreeMap<u64, (IoctlRow, BTreeSet<String>, BTreeSet<SiteRef>)> =
        BTreeMap::new();
    let mut mibs: BTreeMap<Vec<u64>, Sites> = BTreeMap::new();
    let mut names: BTreeMap<String, (BTreeSet<String>, Sites)> = BTreeMap::new();
    let mut maps: BTreeMap<(String, Option<u64>, Option<u64>), Sites> = BTreeMap::new();
    let mut named: BTreeMap<(String, String, u64, String, bool), Sites> = BTreeMap::new();
    let mut not_read = NotRead::default();
    let mut not_read_sites: Vec<NotReadSite> = Vec::new();
    let mut any_section = false;
    for k in records {
        let image = k["image"].as_str().unwrap_or_default();
        any_section |= k.get("calls").is_some() || k.get("strings").is_some();
        // The paths each open of this image opens, by the open's address.
        let mut opened: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        let found: Vec<&Value> = each(&k["calls"]["found"]).collect();
        for site in &found {
            let callee = site["callee"]["name"].as_str().unwrap_or_default();
            let f = site_ref(image, site);
            if let Some((_, path, flags)) = OPENS.iter().find(|(n, ..)| *n == callee) {
                let paths = strings(site, *path);
                for p in &paths {
                    let d = devices.entry(p.clone()).or_default();
                    d.via.insert(callee.to_string());
                    d.flags.extend(integers(site, *flags));
                    d.sites.add(f.clone());
                    d.images.insert(image.to_string());
                }
                if let Some(at) = site["at"].as_str() {
                    opened.insert(at, paths);
                }
            }
            if let Some((_, position)) = NAMES.iter().find(|(n, _)| *n == callee) {
                let nid = site["callee"]["nid"].as_str().unwrap_or_default();
                for s in strings(site, *position) {
                    named
                        .entry((s, callee.to_string(), *position, nid.to_string(), false))
                        .or_default()
                        .add(f.clone());
                }
            }
            if callee == "sysctl" {
                for v in values(site, 0) {
                    let mib: Vec<u64> = each(&v["array"]).filter_map(Value::as_u64).collect();
                    if v.get("array").is_some() {
                        mibs.entry(mib).or_default().add(f.clone());
                    }
                }
            }
            if SYSCTL_NAMES.contains(&callee) {
                for s in strings(site, 0) {
                    let e = names.entry(s).or_default();
                    e.0.insert(callee.to_string());
                    e.1.add(f.clone());
                }
            }
            if let Some((_, prot, flags)) = MAPS.iter().find(|(n, ..)| *n == callee) {
                let key = (
                    callee.to_string(),
                    single(site, *prot),
                    flags.and_then(|p| single(site, p)),
                );
                maps.entry(key).or_default().add(f.clone());
            }
            // An `any` row's strings, by position.
            for a in each(&site["arguments"]).filter(|a| a["reading"] == "any") {
                let Some(position) = a["position"].as_u64() else {
                    continue;
                };
                let nid = site["callee"]["nid"].as_str().unwrap_or_default();
                for s in each(&a["values"]).filter_map(|v| v["string"].as_str()) {
                    named
                        .entry((
                            s.to_string(),
                            callee.to_string(),
                            position,
                            nid.to_string(),
                            true,
                        ))
                        .or_default()
                        .add(f.clone());
                }
            }
            for a in each(&site["arguments"]) {
                for r in each(&a["not_established"]).filter_map(|r| r["reason"].as_str()) {
                    *not_read.positions.entry(r.to_string()).or_default() += 1;
                }
            }
        }
        // ioctl: each command, and the paths its fd was opened from in this image.
        for site in found.iter().filter(|s| s["callee"]["name"] == "ioctl") {
            let paths: BTreeSet<String> = values(site, 0)
                .filter_map(|v| v["from_call"]["at"].as_str())
                .filter_map(|at| opened.get(at))
                .flatten()
                .cloned()
                .collect();
            for command in integers(site, 1) {
                let Some((value, row)) = command_row(&hex(command)) else {
                    continue;
                };
                let e = ioctls
                    .entry(value)
                    .or_insert_with(|| (row, BTreeSet::new(), BTreeSet::new()));
                e.1.extend(paths.iter().cloned());
                e.2.insert(site_ref(image, site));
            }
        }
        let sha256 = k["sha256"].as_str().unwrap_or_default();
        for (section, kind) in [("calls", "call"), ("syscalls", "inline-syscall")] {
            for e in each(&k[section]["not_read"]) {
                let Some(reason) = e["reason"].as_str() else {
                    continue;
                };
                let counts = if section == "calls" {
                    &mut not_read.calls
                } else {
                    &mut not_read.syscalls
                };
                *counts.entry(reason.to_string()).or_default() += 1;
                not_read_sites.push(not_read_site(image, sha256, kind, e));
            }
        }
        for s in each(&k["syscalls"]["found"]) {
            for r in each(&s["not_established"]).filter_map(|r| r["reason"].as_str()) {
                *not_read.numbers.entry(r.to_string()).or_default() += 1;
            }
        }
        for s in each(&k["strings"]["found"]) {
            if let Some(t) = s["text"].as_str() {
                listed
                    .entry(t.to_string())
                    .or_default()
                    .insert(image.to_string());
            }
        }
    }
    let mut rows: BTreeMap<String, DeviceRow> = devices
        .into_iter()
        .map(|(path, d)| {
            let row = DeviceRow {
                path: path.clone(),
                opened: true,
                via: d.via.into_iter().collect(),
                flags: d.flags.into_iter().map(hex).collect(),
                sites: d.sites.count,
                images: d.images.into_iter().collect(),
                functions: d.sites.functions.into_iter().collect(),
            };
            (path, row)
        })
        .collect();
    for (text, images) in listed {
        let row = rows.entry(text.clone()).or_insert_with(|| DeviceRow {
            path: text,
            opened: false,
            via: Vec::new(),
            flags: Vec::new(),
            sites: 0,
            images: Vec::new(),
            functions: Vec::new(),
        });
        let mut all: BTreeSet<String> = row.images.iter().cloned().collect();
        all.extend(images);
        row.images = all.into_iter().collect();
    }
    let sysctls = (!mibs.is_empty() || !names.is_empty()).then(|| Sysctls {
        mibs: mibs
            .into_iter()
            .map(|(mib, s)| MibRow {
                mib,
                sites: s.count,
                functions: s.functions.into_iter().collect(),
            })
            .collect(),
        names: names
            .into_iter()
            .map(|(name, (via, s))| SysctlNameRow {
                name,
                via: via.into_iter().collect(),
                sites: s.count,
                functions: s.functions.into_iter().collect(),
            })
            .collect(),
    });
    let mut named: Vec<NamedRow> = named
        .into_iter()
        .map(|((name, callee, position, nid, any), s)| NamedRow {
            name,
            callee,
            nid,
            position,
            declared: any.then_some(false),
            sites: s.count,
            functions: s.functions.into_iter().collect(),
        })
        .collect();
    named.sort_by(|a, b| (&a.callee, a.position, &a.name).cmp(&(&b.callee, b.position, &b.name)));
    Joined {
        devices: rows.into_values().collect(),
        ioctls,
        sysctls,
        mmaps: maps
            .into_iter()
            .map(|((callee, prot, flags), s)| MmapRow {
                callee,
                prot: prot.map(hex),
                flags: flags.map(hex),
                sites: s.count,
                functions: s.functions.into_iter().collect(),
            })
            .collect(),
        named,
        not_read: (any_section && !not_read.is_empty()).then_some(not_read),
        not_read_sites: sorted(not_read_sites),
    }
}

/// A `not_read` entry of `image`'s record (its `sha256`) as the summary lists it (ATL-97).
fn not_read_site(image: &str, sha256: &str, kind: &str, e: &Value) -> NotReadSite {
    let text = |key: &str| e[key].as_str().map(str::to_string);
    NotReadSite {
        image: image.to_string(),
        sha256: sha256.to_string(),
        kind: kind.to_string(),
        at: text("at").unwrap_or_default(),
        function: text("function"),
        nids: each(&e["nids"])
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect(),
        name: None,
        callee: e.get("callee").map(|c| Callee {
            name: c["name"].as_str().unwrap_or_default().to_string(),
            nid: c["nid"].as_str().unwrap_or_default().to_string(),
            library: c["library"].as_str().map(str::to_string),
        }),
        reason: text("reason").unwrap_or_default(),
        about: text("about"),
        limit: e["limit"].as_u64(),
    }
}

/// `sites` sorted by (image, sha256, kind, address), the address by its value.
fn sorted(mut sites: Vec<NotReadSite>) -> Vec<NotReadSite> {
    let address = |s: &NotReadSite| atlas_format::conventions::address(&s.at);
    sites.sort_by(|a, b| {
        (&a.image, &a.sha256, &a.kind, address(a)).cmp(&(&b.image, &b.sha256, &b.kind, address(b)))
    });
    sites
}
