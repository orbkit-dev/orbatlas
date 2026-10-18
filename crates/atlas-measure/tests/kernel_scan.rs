// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A library's kernel record (ATL-88.12, the plan's K2d; decision-26's `kernel` kind): the ingest
//! of kernel_calls.c (ATL-88.8) in both layouts writes it, its file holds it alone, it is valid and
//! the same twice, and it holds the planted stubs, stub calls and import sites. Each with its
//! control. Every value is invented.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use atlas_format::layout::Family;
use atlas_format::validate::{check_kernel, check_value};
use atlas_measure::ingest::{files, ingest, Options};
use atlas_shared::nid;
use atlas_testkit::sce::{build_kernel_calls, KERNEL_CALLS_MODULE};
use serde_json::{json, Value};

const LAYOUTS: [(&str, bool); 2] = [("ps4", false), ("ps5", true)];

fn scratch() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    std::env::temp_dir().join(format!(
        "atlas-measure-kernel-scan-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}

fn measured(module: &Path) -> Value {
    ingest(
        module,
        &Options {
            library: KERNEL_CALLS_MODULE.to_string(),
            firmware: Some("11.00".into()),
            source_path: Some("/system/common/lib/libSceKernelCalls.sprx".into()),
            ..Options::default()
        },
    )
    .expect("kernel_calls.c ingests")
}

fn built(ps5: bool) -> (PathBuf, Value) {
    let dir = scratch();
    let module = build_kernel_calls(&dir, ps5).expect("kernel_calls.c builds");
    let doc = measured(&module);
    (module, doc)
}

fn hex(v: &Value) -> u64 {
    u64::from_str_radix(v.as_str().expect("an address").trim_start_matches("0x"), 16).expect("hex")
}

#[test]
fn the_scan_is_valid_and_the_same_twice() {
    for (layout, ps5) in LAYOUTS {
        let (module, doc) = built(ps5);
        let kernel = &doc["kernel"];
        assert_eq!(check_kernel(kernel), vec![], "{layout}");
        assert_eq!(check_value(&doc, false), vec![], "{layout}");
        let again = measured(&module);
        assert_eq!(again["kernel"], *kernel, "{layout}");
        // The control: a record broken one way is refused.
        let mut broken = kernel.clone();
        broken["stubs"]["found"][0]["nr"] = json!(0x8000_0000u64);
        assert!(!check_kernel(&broken).is_empty(), "{layout}");
        let _ = std::fs::remove_dir_all(module.parent().expect("a directory"));
    }
}

#[test]
fn the_kernel_file_holds_the_record_and_nothing_else() {
    let (module, doc) = built(false);
    let files = files(&doc, Family::Library).expect("the files");
    let kernel: Value = serde_json::from_str(&files["kernel"]).expect("kernel.json is JSON");
    assert_eq!(kernel["kind"], "kernel");
    let keys: Vec<&str> = kernel
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        vec!["digest", "kernel", "kind", "library", "methods", "schema"]
    );
    // The control: no other kind's file holds it, and the files assemble back into the document.
    for (kind, text) in &files {
        if kind != "kernel" {
            assert!(!text.contains("\"kernel\""), "{kind}.json holds the record");
        }
    }
    let parsed = files
        .iter()
        .map(|(k, t)| (k.clone(), serde_json::from_str(t).expect("JSON")))
        .collect();
    let back = atlas_format::layout::assemble(&parsed, Family::Library).expect("assembles");
    assert_eq!(back["kernel"], doc["kernel"]);
    let _ = std::fs::remove_dir_all(module.parent().expect("a directory"));
}

#[test]
fn the_record_holds_the_planted_stubs_calls_and_sites() {
    for (layout, ps5) in LAYOUTS {
        let (module, doc) = built(ps5);
        let k = &doc["kernel"];
        let stubs: Vec<(Vec<String>, u64)> = k["stubs"]["found"]
            .as_array()
            .expect("found")
            .iter()
            .map(|s| {
                let nids = s["nids"]
                    .as_array()
                    .map(|n| n.iter().map(|x| x.as_str().unwrap().to_string()).collect())
                    .unwrap_or_default();
                (nids, s["nr"].as_u64().unwrap())
            })
            .collect();
        let mut sorted = stubs.clone();
        sorted.sort();
        assert_eq!(
            sorted,
            vec![(vec![], 4), (vec![nid("sceKernelCallsStub54")], 54)],
            "{layout}"
        );
        let functions = k["stub_calls"]["functions"].as_array().expect("functions");
        let call54 = functions
            .iter()
            .find(|f| f["nids"] == json!([nid("sceKernelCallsCallStub54")]))
            .unwrap_or_else(|| panic!("{layout}: sceKernelCallsCallStub54 listed"));
        assert_eq!(call54["calls"][0]["nr"], 54);
        assert_eq!(
            call54["calls"][0]["unchanged"],
            json!(["rdi", "rsi", "rdx", "rcx", "r8", "r9"])
        );
        let stub54 = k["stubs"]["found"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["nr"] == 54)
            .unwrap();
        assert_eq!(hex(&call54["calls"][0]["stub"]), hex(&stub54["address"]));
        let not_read = k["stub_calls"]["not_read"].as_array().expect("not_read");
        let reason = |name: &str| {
            not_read
                .iter()
                .find(|f| f["nids"] == json!([nid(name)]))
                .map(|f| f["reason"].clone())
        };
        assert_eq!(
            reason("sceKernelCallsStubLoop"),
            Some(json!("backward-branch"))
        );
        assert_eq!(reason("sceKernelCallsSwitch"), Some(json!("indirect-jump")));
        assert_eq!(reason("sceKernelCallsCallStub54"), None);
        let open = k["imports"]["found"]
            .as_array()
            .expect("found")
            .iter()
            .find(|u| u["nid"] == nid("open"))
            .expect("open is imported");
        assert_eq!(
            (&open["library"], &open["call"], &open["tail"]),
            (&json!("libkernel"), &json!(14), &json!(1)),
            "{layout}"
        );
        let _ = std::fs::remove_dir_all(module.parent().expect("a directory"));
    }
}

/// ATL-88 stage 2: the file of an image no library reads (`images/<image>/kernel.json`) holds the
/// record a library's ingest makes of that image, by the same code at the kernel kind's digest, in
/// both layouts. The control: an image laid out for the other platform is not read as this one's.
#[test]
fn an_images_file_holds_the_record_a_library_of_it_holds() {
    use atlas_image::sce::Platform;
    for (layout, ps5) in LAYOUTS {
        let (module, doc) = built(ps5);
        let platform = if ps5 { Platform::Ps5 } else { Platform::Ps4 };
        let atlas_measure::kernel::ImageFile::Made(text) =
            atlas_measure::kernel::image_file(&module, "the-dir", platform).expect("made")
        else {
            panic!("{layout}: not made");
        };
        let file: Value = serde_json::from_str(&text).expect("JSON");
        let back = atlas_format::image_kernel::assemble(&file).expect("reads back");
        assert_eq!(back["image"], "the-dir", "{layout}");
        assert_eq!(back["kernel"], doc["kernel"], "{layout}");
        assert_eq!(
            atlas_format::validate::check_image(&json!({
                "schema": back["schema"], "image": doc["kernel"]["image"], "kernel": back["kernel"]
            })),
            vec![],
            "{layout}"
        );
        assert_eq!(
            file["digest"],
            atlas_measure::ingest::kind_digest(Family::Library, "kernel"),
            "{layout}"
        );
        // The control.
        let other = if ps5 { Platform::Ps4 } else { Platform::Ps5 };
        let refused = atlas_measure::kernel::image_file(&module, "the-dir", other).expect("read");
        assert_eq!(
            refused,
            atlas_measure::kernel::ImageFile::OtherPlatform(platform),
            "{layout}"
        );
        // And a file that is no Sony image is said so.
        let junk = module.with_extension("junk");
        std::fs::write(&junk, b"not an image").expect("write");
        assert!(matches!(
            atlas_measure::kernel::image_file(&junk, "junk", platform),
            Ok(atlas_measure::kernel::ImageFile::NotAnImage(_))
        ));
    }
}

// --- stage 3: the calls section (ATL-88.23, the plan's K3f) -------------------------------------

/// A built module's record and the export each function start is.
struct Calls {
    module: PathBuf,
    kernel: Value,
    exports: Vec<(u64, &'static str)>,
}

fn calls(ps5: bool) -> Calls {
    let (module, doc) = built(ps5);
    let image =
        atlas_image::image::Image::read(std::fs::read(&module).expect("read")).expect("an image");
    let exports = atlas_testkit::sce::KERNEL_CALLS_EXPORTS
        .iter()
        .filter_map(|n| image.export_address(&nid(n)).map(|a| (a, *n)))
        .collect();
    Calls {
        module,
        kernel: doc["kernel"].clone(),
        exports,
    }
}

impl Calls {
    fn function_of(&self, name: &str) -> u64 {
        self.exports
            .iter()
            .find(|(_, n)| *n == name)
            .unwrap_or_else(|| panic!("{name} is exported"))
            .0
    }

    /// The sites of `callee` in the function `name`, read.
    fn sites(&self, name: &str, callee: &str) -> Vec<&Value> {
        let f = self.function_of(name);
        self.kernel["calls"]["found"]
            .as_array()
            .expect("found")
            .iter()
            .filter(|e| hex(&e["function"]) == f && e["callee"]["name"] == callee)
            .collect()
    }

    /// The one site of `callee` in `name`.
    fn site(&self, name: &str, callee: &str) -> &Value {
        let s = self.sites(name, callee);
        assert_eq!(s.len(), 1, "{name}: one site of {callee}, {s:#?}");
        s[0]
    }

    /// The sites of the function `name` not read, by reason.
    fn not_read(&self, name: &str) -> Vec<(String, String)> {
        let f = self.function_of(name);
        let size = 0x400;
        self.kernel["calls"]["not_read"]
            .as_array()
            .expect("not_read")
            .iter()
            .filter(|e| {
                let at = hex(&e["at"]);
                at >= f && at < f + size && self.owner(at) == Some(name)
            })
            .map(|e| {
                (
                    e["callee"]["name"].as_str().unwrap().to_string(),
                    e["reason"].as_str().unwrap().to_string(),
                )
            })
            .collect()
    }

    /// The export whose function holds `at`: the nearest start at or below it.
    fn owner(&self, at: u64) -> Option<&'static str> {
        self.exports
            .iter()
            .filter(|(a, _)| *a <= at)
            .max_by_key(|(a, _)| *a)
            .map(|(_, n)| *n)
    }
}

impl Drop for Calls {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.module.parent().expect("a directory"));
    }
}

/// Position `p` of a site: its values without their paths, and its reasons with theirs.
fn arg(site: &Value, p: u64) -> (Vec<Value>, Vec<Value>) {
    let a = site["arguments"]
        .as_array()
        .expect("arguments")
        .iter()
        .find(|a| a["position"] == p)
        .unwrap_or_else(|| panic!("position {p} in {site:#}"));
    let values = a["values"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            let mut v = v.clone();
            v.as_object_mut().unwrap().remove("paths");
            v
        })
        .collect();
    (values, a["not_established"].as_array().unwrap().clone())
}

/// The string a position reads, alone.
fn string(site: &Value, p: u64) -> Option<String> {
    match arg(site, p).0.as_slice() {
        [v] => v["string"].as_str().map(str::to_string),
        _ => None,
    }
}

/// The one reason a position gives, on every path.
fn reason(site: &Value, p: u64) -> Option<String> {
    let (values, reasons) = arg(site, p);
    match (values.as_slice(), reasons.as_slice()) {
        ([], [r]) => r["reason"].as_str().map(str::to_string),
        _ => None,
    }
}

fn integer(site: &Value, p: u64) -> Option<(String, u64)> {
    match arg(site, p).0.as_slice() {
        [v] => Some((v["value"].as_str()?.to_string(), v["bits"].as_u64()?)),
        _ => None,
    }
}

#[test]
fn open_of_a_literal_reads_the_path_and_the_flags() {
    for (layout, ps5) in LAYOUTS {
        let c = calls(ps5);
        let s = c.site("sceKernelCallsOpenLiteral", "open");
        assert_eq!(s["paths"], 1, "{layout}");
        // The function is named by its export.
        assert_eq!(
            s["nids"],
            json!([nid("sceKernelCallsOpenLiteral")]),
            "{layout}"
        );
        assert_eq!(s["class"], "call", "{layout}");
        assert_eq!(string(s, 0).as_deref(), Some("/dev/tinydev0"), "{layout}");
        assert_eq!(integer(s, 1), Some(("0x2".into(), 32)), "{layout}");
        // The control: the path passed in is the function's own argument.
        let passed = c.site("sceKernelCallsOpenPassed", "open");
        assert_eq!(reason(passed, 0).as_deref(), Some("entry"), "{layout}");
        assert_eq!(integer(passed, 1), Some(("0x2".into(), 32)), "{layout}");
    }
}

#[test]
fn a_copy_carries_the_path() {
    for (layout, ps5) in LAYOUTS {
        let c = calls(ps5);
        let s = c.site("sceKernelCallsOpenCopy", "open");
        assert_eq!(string(s, 0).as_deref(), Some("/dev/tinydev0"), "{layout}");
    }
}

#[test]
fn a_writable_path_is_writable() {
    for (layout, ps5) in LAYOUTS {
        let c = calls(ps5);
        let s = c.site("sceKernelCallsOpenWritable", "open");
        assert_eq!(reason(s, 0).as_deref(), Some("writable"), "{layout}");
        assert!(arg(s, 0).1[0]["about"].is_string(), "{layout}");
    }
}

#[test]
fn a_path_built_on_the_stack_is_stack() {
    for (layout, ps5) in LAYOUTS {
        let c = calls(ps5);
        let s = c.site("sceKernelCallsOpenStack", "open");
        assert_eq!(reason(s, 0).as_deref(), Some("stack"), "{layout}");
    }
}

#[test]
fn a_loaded_path_is_load() {
    for (layout, ps5) in LAYOUTS {
        let c = calls(ps5);
        let s = c.site("sceKernelCallsOpenLoaded", "open");
        assert_eq!(reason(s, 0).as_deref(), Some("load"), "{layout}");
    }
}

#[test]
fn an_ioctl_on_opens_fd_names_that_open() {
    for (layout, ps5) in LAYOUTS {
        let c = calls(ps5);
        let open = c.site("sceKernelCallsOpenIoctl", "open");
        let ioctl = c.site("sceKernelCallsOpenIoctl", "ioctl");
        let (fd, none) = arg(ioctl, 0);
        assert_eq!(none, Vec::<Value>::new(), "{layout}");
        assert_eq!(fd.len(), 1, "{layout}");
        assert_eq!(fd[0]["from_call"]["at"], open["at"], "{layout}");
        assert_eq!(fd[0]["from_call"]["name"], "open", "{layout}");
        assert_eq!(fd[0]["from_call"]["nid"], nid("open"), "{layout}");
        let (command, _) = arg(ioctl, 1);
        assert_eq!(command[0]["value"], "0xc0084401", "{layout}");
        assert_eq!(
            command[0]["decoded"],
            json!({"direction": "in_out", "size": 8, "group": "0x44", "number": 1}),
            "{layout}"
        );
        // The controls: an fd passed in is entry, one read from a global is load.
        let passed = c.site("sceKernelCallsIoctlPassed", "ioctl");
        assert_eq!(reason(passed, 0).as_deref(), Some("entry"), "{layout}");
        let global = c.site("sceKernelCallsIoctlGlobal", "ioctl");
        assert_eq!(reason(global, 0).as_deref(), Some("load"), "{layout}");
    }
}

#[test]
fn two_opens_on_two_branches_give_two_values_a_path_each() {
    for (layout, ps5) in LAYOUTS {
        let c = calls(ps5);
        let opens = c.sites("sceKernelCallsIoctlEither", "open");
        assert_eq!(opens.len(), 2, "{layout}");
        let ioctl = c.site("sceKernelCallsIoctlEither", "ioctl");
        assert_eq!(ioctl["paths"], 2, "{layout}");
        let a = ioctl["arguments"][0]["values"].as_array().unwrap();
        let ats: Vec<&Value> = a.iter().map(|v| &v["from_call"]["at"]).collect();
        assert_eq!(ats, vec![&opens[0]["at"], &opens[1]["at"]], "{layout}");
        assert!(a.iter().all(|v| v["paths"] == 1), "{layout}");
        let paths: Vec<Option<String>> = opens.iter().map(|o| string(o, 0)).collect();
        assert_eq!(
            paths,
            vec![Some("/dev/tinydev0".into()), Some("/dev/tinydev3".into())],
            "{layout}"
        );
    }
}

#[test]
fn an_ioctl_in_a_loop_is_read_without_the_back_edge() {
    for (layout, ps5) in LAYOUTS {
        let c = calls(ps5);
        let open = c.site("sceKernelCallsIoctlLoop", "open");
        let ioctl = c.site("sceKernelCallsIoctlLoop", "ioctl");
        let (fd, _) = arg(ioctl, 0);
        assert!(
            fd.iter().any(|v| v["from_call"]["at"] == open["at"]),
            "{layout}: {ioctl:#}"
        );
        assert_eq!(arg(ioctl, 1).0[0]["value"], "0xc0084405", "{layout}");
    }
}

#[test]
fn an_indirect_site_is_read_and_its_command_is_void() {
    for (layout, ps5) in LAYOUTS {
        let c = calls(ps5);
        let s = c.site("sceKernelCallsIndirect", "ioctl");
        assert_eq!(s["class"], "indirect", "{layout}");
        assert_eq!(reason(s, 0).as_deref(), Some("entry"), "{layout}");
        assert_eq!(
            arg(s, 1).0[0]["decoded"],
            json!({"direction": "void", "size": 0, "group": "0x44", "number": 6}),
            "{layout}"
        );
    }
}

#[test]
fn a_jump_table_is_not_read() {
    for (layout, ps5) in LAYOUTS {
        let c = calls(ps5);
        let mut refused = c.not_read("sceKernelCallsSwitch");
        refused.sort();
        let want: Vec<(String, String)> = ["ioctl", "mmap", "open", "sem_open", "sysctlbyname"]
            .iter()
            .map(|n| (n.to_string(), "indirect-jump".to_string()))
            .collect();
        assert_eq!(refused, want, "{layout}");
        // Every one is about the same jump, and none of them is read.
        let switch = c.function_of("sceKernelCallsSwitch");
        assert!(c.kernel["calls"]["found"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| hex(&e["function"]) != switch));
        // The control: a function with no indirect jump is read.
        assert_eq!(c.not_read("sceKernelCallsOpenIoctl"), vec![], "{layout}");
    }
}

#[test]
fn the_mib_on_the_stack_is_1_14() {
    for (layout, ps5) in LAYOUTS {
        let c = calls(ps5);
        let s = c.site("sceKernelCallsSysctlStack", "sysctl");
        assert_eq!(
            arg(s, 0).0,
            vec![json!({"array": [1, 14], "width": 32, "where": "stack"})],
            "{layout}"
        );
        assert_eq!(integer(s, 1), Some(("0x2".into(), 32)), "{layout}");
    }
}

#[test]
fn the_merged_mib_is_split_into_1_14() {
    for (layout, ps5) in LAYOUTS {
        let c = calls(ps5);
        let s = c.site("sceKernelCallsSysctlMerged", "sysctl");
        assert_eq!(
            arg(s, 0).0,
            vec![json!({"array": [1, 14], "width": 32, "where": "stack"})],
            "{layout}: {s:#}"
        );
        // The controls: the count passed in, and a MIB in a writable global.
        let count = c.site("sceKernelCallsSysctlCount", "sysctl");
        assert_eq!(
            reason(count, 0).as_deref(),
            Some("count-not-constant"),
            "{layout}"
        );
        let writable = c.site("sceKernelCallsSysctlWritable", "sysctl");
        assert_eq!(reason(writable, 0).as_deref(), Some("writable"), "{layout}");
    }
}

#[test]
fn sysctlbyname_reads_its_name_also_at_a_tail_call() {
    for (layout, ps5) in LAYOUTS {
        let c = calls(ps5);
        let call = c.site("sceKernelCallsByName", "sysctlbyname");
        assert_eq!(
            string(call, 0).as_deref(),
            Some("kern.tinyname"),
            "{layout}"
        );
        let tail = c.site("sceKernelCallsByNameTail", "sysctlbyname");
        assert_eq!(tail["class"], "tail", "{layout}");
        assert_eq!(
            string(tail, 0).as_deref(),
            Some("kern.tinytail"),
            "{layout}"
        );
    }
}

#[test]
fn mmaps_fd_of_minus_one_is_an_integer() {
    for (layout, ps5) in LAYOUTS {
        let c = calls(ps5);
        let s = c.site("sceKernelCallsMmap", "mmap");
        // D10: the fd's constant at the position's width.
        assert_eq!(integer(s, 4), Some(("0xffffffff".into(), 32)), "{layout}");
        assert_eq!(integer(s, 2), Some(("0x3".into(), 32)), "{layout}");
        assert_eq!(integer(s, 3), Some(("0x1002".into(), 32)), "{layout}");
        assert_eq!(integer(s, 1), Some(("0x4000".into(), 64)), "{layout}");
        assert_eq!(arg(s, 4).1, Vec::<Value>::new(), "{layout}");
    }
}

#[test]
fn sem_open_reads_its_name_and_flags() {
    for (layout, ps5) in LAYOUTS {
        let c = calls(ps5);
        let s = c.site("sceKernelCallsSemOpen", "sem_open");
        assert_eq!(string(s, 0).as_deref(), Some("/tinysem"), "{layout}");
        assert_eq!(integer(s, 1), Some(("0x200".into(), 32)), "{layout}");
        // The row lists two positions: the mode and value are not read.
        assert_eq!(s["arguments"].as_array().unwrap().len(), 2, "{layout}");
    }
}

#[test]
fn sce_kernel_create_sema_is_read_as_any() {
    for (layout, ps5) in LAYOUTS {
        let c = calls(ps5);
        let s = c.site("sceKernelCallsCreateSema", "sceKernelCreateSema");
        let readings: Vec<&Value> = s["arguments"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| &a["reading"])
            .collect();
        assert_eq!(readings, vec!["any"; 6], "{layout}");
        assert_eq!(reason(s, 0).as_deref(), Some("entry"), "{layout}");
        assert_eq!(string(s, 1).as_deref(), Some("TinySema"), "{layout}");
        assert_eq!(integer(s, 2), Some(("0x1".into(), 64)), "{layout}");
        assert_eq!(integer(s, 4), Some(("0x4".into(), 64)), "{layout}");
    }
}

#[test]
fn seven_branches_are_128_paths_in_one_state_and_ten_marks_are_too_many_states() {
    for (layout, ps5) in LAYOUTS {
        let c = calls(ps5);
        // Seven branches over a nop: 128 paths, more than the enumeration read, all one state
        // (decision-30).
        let seven = c.site("sceKernelCallsSevenBranches", "open");
        assert_eq!(seven["paths"], 128, "{layout}");
        assert_eq!(
            string(seven, 0).as_deref(),
            Some("/dev/tinydev0"),
            "{layout}"
        );
        assert_eq!(seven["arguments"][0]["values"][0]["paths"], 128, "{layout}");
        let six = c.site("sceKernelCallsSixBranches", "open");
        assert_eq!(six["paths"], 64, "{layout}");
        assert_eq!(six["arguments"][0]["values"][0]["paths"], 64, "{layout}");
        // Ten branches each over a store of its own frame byte: 1024 distinct states.
        let ten = c.function_of("sceKernelCallsTenMarks");
        let refused: Vec<&Value> = c.kernel["calls"]["not_read"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| c.owner(hex(&e["at"])) == Some("sceKernelCallsTenMarks"))
            .collect();
        assert_eq!(refused.len(), 1, "{layout}");
        assert_eq!(refused[0]["reason"], "too-many-states", "{layout}");
        assert_eq!(refused[0]["limit"], 512, "{layout}");
        assert!(hex(&refused[0]["at"]) > ten);
        // A site not read names the function holding it (ATL-97).
        assert_eq!(hex(&refused[0]["function"]), ten, "{layout}");
        // The control: nine give exactly the limit, 512 states of a path each, every one the
        // literal path.
        let nine = c.site("sceKernelCallsNineMarks", "open");
        assert_eq!(nine["paths"], 512, "{layout}");
        assert_eq!(
            string(nine, 0).as_deref(),
            Some("/dev/tinydev0"),
            "{layout}"
        );
        assert_eq!(nine["arguments"][0]["values"][0]["paths"], 512, "{layout}");
    }
}

#[test]
fn a_ref_site_is_neither_listed_nor_refused() {
    for (layout, ps5) in LAYOUTS {
        let c = calls(ps5);
        assert_eq!(
            c.sites("sceKernelCallsAddress", "sem_open").len(),
            0,
            "{layout}"
        );
        assert_eq!(c.not_read("sceKernelCallsAddress"), vec![], "{layout}");
        // The control: imports counts the ref.
        let sem = c.kernel["imports"]["found"]
            .as_array()
            .unwrap()
            .iter()
            .find(|u| u["nid"] == nid("sem_open"))
            .expect("sem_open is imported");
        assert!(sem["ref"].as_u64().unwrap() >= 1, "{layout}");
        assert_eq!(c.sites("sceKernelCallsSemOpen", "sem_open").len(), 1);
    }
}

/// Each site's arguments by the export holding it and its callee, the addresses aside.
fn by_export(c: &Calls) -> Vec<(String, String, Value, Value)> {
    let strip = |v: &Value| -> Value {
        let mut v = v.clone();
        for a in v.as_array_mut().unwrap() {
            for list in ["values", "not_established"] {
                for x in a[list].as_array_mut().unwrap() {
                    let o = x.as_object_mut().unwrap();
                    o.remove("about");
                    o.remove("address");
                    if let Some(f) = o.get_mut("from_call") {
                        f.as_object_mut().unwrap().remove("at");
                    }
                }
            }
        }
        v
    };
    let mut out: Vec<(String, String, Value, Value)> = c.kernel["calls"]["found"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                c.owner(hex(&e["function"])).unwrap_or("?").to_string(),
                e["callee"]["name"].as_str().unwrap().to_string(),
                e["paths"].clone(),
                strip(&e["arguments"]),
            )
        })
        .collect();
    out.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    out
}

#[test]
fn both_layouts_give_the_same_arguments() {
    let (ps4, ps5) = (calls(false), calls(true));
    assert_eq!(by_export(&ps4), by_export(&ps5));
    // The PS5 record says its prototypes are FreeBSD's as expected; the PS4 one does not.
    let assumes = |c: &Calls| c.kernel["calls"]["assumes"].as_str().unwrap().to_string();
    assert!(assumes(&ps5).contains("on PS5"));
    assert!(!assumes(&ps4).contains("on PS5"));
    // The control: the comparison sees a site's value.
    let mut changed = by_export(&ps4);
    changed[0].3[0]["reading"] = json!("any");
    assert_ne!(changed, by_export(&ps5));
}

#[test]
fn the_calls_section_is_valid_and_the_same_twice() {
    for (layout, ps5) in LAYOUTS {
        let c = calls(ps5);
        let faults: Vec<_> = check_kernel(&c.kernel)
            .into_iter()
            .filter(|f| f.at.starts_with("kernel.calls"))
            .collect();
        assert_eq!(faults, vec![], "{layout}");
        let again = measured(&c.module);
        assert_eq!(again["kernel"]["calls"], c.kernel["calls"], "{layout}");
        // The control: a changed byte of the literal path changes the record.
        let mut bytes = std::fs::read(&c.module).expect("read");
        let at = bytes
            .windows(13)
            .position(|w| w == b"/dev/tinydev0")
            .expect("the literal");
        bytes[at + 12] = b'9';
        let other = c.module.with_file_name("changed.prx");
        std::fs::write(&other, &bytes).expect("write");
        let changed = measured(&other);
        assert_ne!(changed["kernel"]["calls"], c.kernel["calls"], "{layout}");
        assert!(changed.to_string().contains("/dev/tinydev9"), "{layout}");
    }
}

// --- stage 3: inline syscalls (ATL-88.24, the plan's K3h) ----------------------------------------

/// The syscalls of the function `name`: found, and not read.
fn syscalls_of<'c>(c: &'c Calls, name: &str) -> (Vec<&'c Value>, Vec<&'c Value>) {
    let f = c.function_of(name);
    let found = c.kernel["syscalls"]["found"]
        .as_array()
        .expect("found")
        .iter()
        .filter(|e| hex(&e["function"]) == f)
        .collect();
    let not = c.kernel["syscalls"]["not_read"]
        .as_array()
        .expect("not_read")
        .iter()
        .filter(|e| c.owner(hex(&e["at"])) == Some(name))
        .collect();
    (found, not)
}

#[test]
fn an_inline_syscall_of_20_is_found() {
    for (layout, ps5) in LAYOUTS {
        let c = calls(ps5);
        let (found, not) = syscalls_of(&c, "sceKernelCallsInline20");
        assert_eq!(not, Vec::<&Value>::new(), "{layout}");
        assert_eq!(found.len(), 1, "{layout}");
        assert_eq!(found[0]["paths"], 1, "{layout}");
        assert_eq!(
            found[0]["values"],
            json!([{"nr": 20, "paths": 1}]),
            "{layout}"
        );
        // The control: a number loaded from memory is load, about the mov.
        let (load, _) = syscalls_of(&c, "sceKernelCallsInlineLoad");
        assert_eq!(load[0]["values"], json!([]), "{layout}");
        assert_eq!(load[0]["not_established"][0]["reason"], "load", "{layout}");
        assert_eq!(
            hex(&load[0]["not_established"][0]["about"]),
            c.function_of("sceKernelCallsInlineLoad"),
            "{layout}"
        );
    }
}

#[test]
fn a_stubs_own_syscall_is_not_listed() {
    for (layout, ps5) in LAYOUTS {
        let c = calls(ps5);
        let (found, not) = syscalls_of(&c, "sceKernelCallsStub54");
        assert_eq!((found.len(), not.len()), (0, 0), "{layout}");
        // The control: the same shape at a start that is no stub is listed, rax a constant at or
        // above 0x80000000: not a number (decision-28 point 6).
        let (found, _) = syscalls_of(&c, "sceKernelCallsNotAStub");
        assert_eq!(found.len(), 1, "{layout}");
        assert_eq!(found[0]["values"], json!([]), "{layout}");
        assert_eq!(
            found[0]["not_established"][0]["reason"], "not-a-number",
            "{layout}"
        );
        // No syscall of the image is listed at a stub's own address + 10.
        let stubs: Vec<u64> = c.kernel["stubs"]["found"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| hex(&s["address"]) + 10)
            .collect();
        assert!(c.kernel["syscalls"]["found"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| !stubs.contains(&hex(&e["at"]))));
    }
}

/// `test edi, edi; je 1f; mov eax, <a>; jmp 2f; 1: mov eax, <b>; 2: syscall; ret` at 0x1000.
fn two_branches(a: u8, b: u8) -> atlas_probe::Module {
    let code = vec![
        0x85, 0xff, 0x74, 0x07, 0xb8, a, 0, 0, 0, 0xeb, 0x05, 0xb8, b, 0, 0, 0, 0x0f, 0x05, 0xc3,
    ];
    atlas_probe::Module {
        segments: vec![atlas_probe::Segment {
            vaddr: 0x1000,
            memsz: code.len() as u64,
            data: code,
            executable: true,
            writable: false,
        }],
        relocations: vec![],
    }
}

fn inline(module: &atlas_probe::Module) -> (Vec<Value>, Vec<Value>) {
    use atlas_measure::kernel::{sites, stubs::Start};
    let starts = [Start {
        address: 0x1000,
        size: Some(0x13),
        nids: vec![],
    }];
    sites::syscalls(
        module,
        &starts,
        &std::collections::BTreeSet::new(),
        &mut sites::Decoded::default(),
    )
}

#[test]
fn an_inline_syscall_after_a_branch_has_a_value_per_path() {
    let (found, not) = inline(&two_branches(4, 20));
    assert_eq!(not, Vec::<Value>::new());
    assert_eq!(
        found,
        vec![json!({"at": "0x1010", "function": "0x1000", "paths": 2,
                    "values": [{"nr": 4, "paths": 1}, {"nr": 20, "paths": 1}],
                    "not_established": []})]
    );
    // The control: the same number on both branches is one value of two paths.
    let (found, _) = inline(&two_branches(20, 20));
    assert_eq!(found[0]["values"], json!([{"nr": 20, "paths": 2}]));
}

// --- stage 3: strings with a listed prefix (ATL-88.25, the plan's K3i) ---------------------------

/// The listed strings by text: their refs' kinds, and the refs' addresses.
fn strings(c: &Calls) -> Vec<(String, Vec<String>, Vec<u64>)> {
    c.kernel["strings"]["found"]
        .as_array()
        .expect("found")
        .iter()
        .map(|e| {
            let refs = e["refs"].as_array().unwrap();
            (
                e["text"].as_str().unwrap().to_string(),
                refs.iter()
                    .map(|r| r["kind"].as_str().unwrap().to_string())
                    .collect(),
                refs.iter().map(|r| hex(&r["at"])).collect(),
            )
        })
        .collect()
}

#[test]
fn every_dev_string_is_listed_with_its_refs() {
    for (layout, ps5) in LAYOUTS {
        let c = calls(ps5);
        assert_eq!(
            c.kernel["strings"]["prefixes"],
            json!(["/dev/"]),
            "{layout}"
        );
        let found = strings(&c);
        let texts: Vec<&str> = found.iter().map(|f| f.0.as_str()).collect();
        let mut sorted = texts.clone();
        sorted.sort();
        assert_eq!(
            sorted,
            vec![
                "/dev/tinydev%d",
                "/dev/tinydev0",
                "/dev/tinydev1",
                "/dev/tinydev3"
            ],
            "{layout}"
        );
        let refs = |t: &str| found.iter().find(|f| f.0 == t).unwrap().clone();
        // "/dev/tinydev0": a lea in every function that opens it.
        let dev0 = refs("/dev/tinydev0");
        assert!(
            dev0.1.len() >= 5 && dev0.1.iter().all(|k| k == "code"),
            "{layout}"
        );
        for name in [
            "sceKernelCallsOpenLiteral",
            "sceKernelCallsOpenCopy",
            "sceKernelCallsOpenIoctl",
        ] {
            assert!(
                dev0.2.iter().any(|a| c.owner(*a) == Some(name)),
                "{layout}: {name}"
            );
        }
        assert_eq!(refs("/dev/tinydev3").1, vec!["code"], "{layout}");
        assert_eq!(refs("/dev/tinydev%d").1, vec!["code"], "{layout}");
        // Each ref of "/dev/tinydev3" is where the open of it is read.
        let either = c.sites("sceKernelCallsIoctlEither", "open");
        assert!(either
            .iter()
            .any(|o| string(o, 0).as_deref() == Some("/dev/tinydev3")));
    }
}

#[test]
fn a_string_named_only_by_a_data_word_has_a_data_ref() {
    for (layout, ps5) in LAYOUTS {
        let c = calls(ps5);
        let found = strings(&c);
        let dev1 = found
            .iter()
            .find(|f| f.0 == "/dev/tinydev1")
            .expect("listed");
        assert_eq!(dev1.1, vec!["data"], "{layout}");
        // The control: no call reads it.
        assert!(
            !c.kernel["calls"].to_string().contains("/dev/tinydev1"),
            "{layout}"
        );
    }
}

#[test]
fn a_writable_dev_string_is_not_listed() {
    for (layout, ps5) in LAYOUTS {
        let c = calls(ps5);
        assert!(
            strings(&c).iter().all(|f| f.0 != "/dev/tinydev2"),
            "{layout}"
        );
        // The control: its open is read, writable.
        let s = c.site("sceKernelCallsOpenWritable", "open");
        assert_eq!(reason(s, 0).as_deref(), Some("writable"), "{layout}");
    }
}

#[test]
fn a_prefix_not_listed_lists_nothing() {
    use atlas_measure::kernel::sites::{string_candidates, strings_found};
    let c = calls(false);
    let elf = std::fs::read(&c.module).expect("read");
    let image = atlas_image::sce::SceImage::parse(&elf).expect("an image");
    let module = atlas_probe::Module::parse_with(&elf, &image.load_spec()).expect("a module");
    let nothing = string_candidates(&module, &["/nothing/"]);
    assert_eq!(
        strings_found(&nothing, &[], &module.relocations),
        Vec::<Value>::new()
    );
    // The control: the listed prefix finds the strings the record holds, with their data refs.
    let dev = string_candidates(&module, &["/dev/"]);
    let data_only = strings_found(&dev, &[], &module.relocations);
    let texts: Vec<&str> = data_only
        .iter()
        .map(|e| e["text"].as_str().unwrap())
        .collect();
    assert_eq!(texts.len(), 4, "{texts:?} {dev:?}");
    assert!(texts.contains(&"/dev/tinydev1"));
}

/// A module of chosen bytes: `"y/dev/x"`, `"/dev/z"` and, after a byte of other data, `"/dev/w"`
/// in a read-only segment at 0x8000.
fn merged() -> atlas_probe::Module {
    let data = b"y/dev/x\0/dev/z\0\x01/dev/w\0".to_vec();
    atlas_probe::Module {
        segments: vec![atlas_probe::Segment {
            vaddr: 0x8000,
            memsz: data.len() as u64,
            data,
            executable: false,
            writable: false,
        }],
        relocations: vec![],
    }
}

#[test]
fn a_tail_merged_string_is_listed_only_where_something_refers_to_it() {
    use atlas_image::callsites::{Class, Direct};
    use atlas_measure::kernel::sites::{string_candidates, strings_found};
    let m = merged();
    let candidates = string_candidates(&m, &["/dev/"]);
    // Nothing refers to "/dev/x" (inside "y/dev/x"): only "/dev/z" and "/dev/w", where a string
    // starts (after a NUL, or after a byte that is no text).
    assert_eq!(
        strings_found(&candidates, &[], &m.relocations),
        vec![
            json!({"address": "0x8008", "text": "/dev/z", "refs": []}),
            json!({"address": "0x8010", "text": "/dev/w", "refs": []})
        ]
    );
    // A lea of it lists it (decision-28 point 11), with that ref.
    let lea = Direct {
        at: 0x1004,
        class: Class::Ref,
        target: 0x8001,
        function: Some((0x1000, 0x1010)),
    };
    let found = strings_found(&candidates, std::slice::from_ref(&lea), &m.relocations);
    assert_eq!(
        found[0],
        json!({"address": "0x8001", "text": "/dev/x", "refs": [{"at": "0x1004", "kind": "code"}]})
    );
    // The control: a call of the address is no reference to a string.
    let call = Direct {
        class: Class::Call,
        ..lea
    };
    assert_eq!(strings_found(&candidates, &[call], &m.relocations).len(), 2);
}

#[test]
fn the_record_is_valid_and_the_same_twice() {
    for (layout, ps5) in LAYOUTS {
        let c = calls(ps5);
        assert_eq!(check_kernel(&c.kernel), vec![], "{layout}");
        let again = measured(&c.module);
        assert_eq!(again["kernel"], c.kernel, "{layout}");
        // The control: a record with one value broken is refused.
        let mut broken = c.kernel.clone();
        broken["strings"]["found"][0]["refs"][0]["kind"] = json!("lea");
        assert!(!check_kernel(&broken).is_empty(), "{layout}");
    }
}

/// decision-29 point 2: `mov eax, 20; syscall; jmp [rip+slot]` at 0x1000, the slot at 0x2000; and
/// the same with `jmp rax` for the jump.
fn tail_through(slot_jump: bool) -> atlas_probe::Module {
    let mut code = vec![0xb8, 20, 0, 0, 0, 0x0f, 0x05];
    if slot_jump {
        code.extend([0xff, 0x25, 0xf3, 0x0f, 0, 0]);
    } else {
        code.extend([0xff, 0xe0]);
    }
    atlas_probe::Module {
        segments: vec![atlas_probe::Segment {
            vaddr: 0x1000,
            memsz: code.len() as u64,
            data: code,
            executable: true,
            writable: false,
        }],
        relocations: vec![],
    }
}

#[test]
fn a_tail_call_through_an_import_slot_leaves_the_function() {
    use atlas_measure::kernel::{sites, stubs::Start};
    let read = |m: &atlas_probe::Module, slots: &[u64]| {
        let size = m.segments[0].data.len() as u64;
        let starts = [Start {
            address: 0x1000,
            size: Some(size),
            nids: vec![],
        }];
        sites::syscalls(
            m,
            &starts,
            &std::collections::BTreeSet::new(),
            &mut sites::Decoded::new(slots.iter().copied().collect()),
        )
    };
    let (found, not) = read(&tail_through(true), &[0x2000]);
    assert_eq!(not, Vec::<Value>::new());
    assert_eq!(found[0]["values"], json!([{"nr": 20, "paths": 1}]));
    // The controls: through a slot no import has, or through a register, it is an indirect jump.
    let (found, not) = read(&tail_through(true), &[0x3000]);
    assert!(found.is_empty());
    assert_eq!(not[0]["reason"], "indirect-jump");
    let (_, not) = read(&tail_through(false), &[0x2000]);
    assert_eq!(not[0]["reason"], "indirect-jump");
}

/// ATL-98: `mov eax, 20; <trap>; syscall; ret` at 0x1000, `trap` the bytes of an interrupt.
fn behind(trap: &[u8]) -> atlas_probe::Module {
    let mut code = vec![0xb8, 20, 0, 0, 0];
    code.extend(trap);
    code.extend([0x0f, 0x05, 0xc3]);
    atlas_probe::Module {
        segments: vec![atlas_probe::Segment {
            vaddr: 0x1000,
            memsz: code.len() as u64,
            data: code,
            executable: true,
            writable: false,
        }],
        relocations: vec![],
    }
}

#[test]
fn a_site_behind_an_int_n_is_read_and_one_behind_int3_is_unreached() {
    use atlas_measure::kernel::{sites, stubs::Start};
    let read = |m: &atlas_probe::Module| {
        let starts = [Start {
            address: 0x1000,
            size: Some(m.segments[0].data.len() as u64),
            nids: vec![],
        }];
        sites::syscalls(
            m,
            &starts,
            &std::collections::BTreeSet::new(),
            &mut sites::Decoded::default(),
        )
    };
    for n in [0x41, 0x45] {
        let (found, not) = read(&behind(&[0xcd, n]));
        assert_eq!(not, Vec::<Value>::new(), "int {n:#x}");
        assert_eq!(found[0]["at"], "0x1007", "int {n:#x}");
        assert_eq!(
            found[0]["values"],
            json!([{"nr": 20, "paths": 1}]),
            "int {n:#x}"
        );
    }
    // The control: behind int3, or int 3, no path reaches the syscall.
    for trap in [&[0xcc][..], &[0xcd, 0x03]] {
        let (found, not) = read(&behind(trap));
        assert!(found.is_empty(), "{trap:02x?}");
        assert_eq!(not[0]["reason"], "unreached", "{trap:02x?}");
    }
}
