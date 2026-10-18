// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Every import of one image with its call sites counted by class (ATL-88.11, the plan's K2c), over
//! kernel_calls.c (ATL-88.8) in both layouts: each import's sites as the module plants them. Each
//! with its control. Every value is invented.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use atlas_image::callsites;
use atlas_measure::kernel::imports::{imports, ImportUse};
use atlas_shared::nid;
use atlas_testkit::sce::{build_kernel_calls, KERNEL_CALLS_IMPORTS};

const LAYOUTS: [(&str, bool); 2] = [("ps4", false), ("ps5", true)];

fn uses(ps5: bool) -> Vec<ImportUse> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let out: PathBuf = std::env::temp_dir().join(format!(
        "atlas-measure-kernel-imports-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let path = build_kernel_calls(&out, ps5).expect("kernel_calls.c builds");
    let elf = std::fs::read(&path).expect("the module reads");
    let _ = std::fs::remove_dir_all(&out);
    imports(&callsites::Image::parse(&elf).expect("the call sites read"))
}

/// Each import from libkernel by its plain name: (call, tail, indirect, ref).
fn by_name(uses: &[ImportUse]) -> BTreeMap<&'static str, (u64, u64, u64, u64)> {
    let names: BTreeMap<String, &'static str> = KERNEL_CALLS_IMPORTS
        .iter()
        .chain(&["gKernelCallsExternal"])
        .map(|n| (nid(n), *n))
        .collect();
    uses.iter()
        .filter(|u| u.library.as_deref() == Some("libkernel"))
        .map(|u| (names[&u.nid], (u.call, u.tail, u.indirect, u.refs)))
        .collect()
}

#[test]
fn each_import_is_listed_with_its_calls() {
    for (layout, ps5) in LAYOUTS {
        let got = by_name(&uses(ps5));
        let want = BTreeMap::from([
            ("open", (14, 1, 0, 0)),
            ("ioctl", (5, 1, 1, 0)),
            ("sysctl", (4, 0, 0, 0)),
            ("sysctlbyname", (1, 2, 0, 0)),
            ("mmap", (2, 0, 0, 0)),
            ("sem_open", (2, 0, 0, 1)),
            ("snprintf", (1, 1, 0, 0)),
            ("sceKernelCreateSema", (1, 0, 0, 0)),
            ("shm_unlink", (0, 0, 0, 0)),
        ]);
        for (name, counts) in &want {
            assert_eq!(got.get(name), Some(counts), "{layout}: {name}");
        }
        // Every import is listed: the planted functions and the variable read through the GOT.
        assert_eq!(got.len(), want.len() + 1, "{layout}: {got:?}");
        assert!(got.contains_key("gKernelCallsExternal"), "{layout}");
        // The library and module are the import's own.
        assert!(uses(ps5)
            .iter()
            .filter(|u| u.library.as_deref() == Some("libkernel"))
            .all(|u| u.module.as_deref() == Some("libkernel")));
    }
}

#[test]
fn control_an_import_never_called_is_listed_with_zeros() {
    for (layout, ps5) in LAYOUTS {
        let got = by_name(&uses(ps5));
        // shm_unlink is named only by a data word: listed, never dropped, with no site.
        assert_eq!(got["shm_unlink"], (0, 0, 0, 0), "{layout}");
        // The control: an import the code calls has its sites.
        assert_ne!(got["open"], (0, 0, 0, 0), "{layout}");
    }
}

#[test]
fn imports_are_sorted() {
    for (layout, ps5) in LAYOUTS {
        let u = uses(ps5);
        let keys: Vec<(Option<String>, String)> = u
            .iter()
            .map(|u| (u.library.clone(), u.nid.clone()))
            .collect();
        assert!(keys.windows(2).all(|w| w[0] < w[1]), "{layout}: {keys:?}");
        // The PS4 layout adds module_start and module_stop of no library: first.
        if !ps5 {
            assert_eq!(keys[0].0, None, "{layout}");
        }
    }
}

#[test]
fn an_indirect_call_through_the_got_counts_as_indirect() {
    for (layout, ps5) in LAYOUTS {
        let got = by_name(&uses(ps5));
        assert_eq!(got["ioctl"].2, 1, "{layout}");
        // The control: open is called through its PLT entry alone.
        assert_eq!(got["open"].2, 0, "{layout}");
    }
}
