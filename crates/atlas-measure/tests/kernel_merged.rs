// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Decision-30 on the synthetic module of kernel facts (kernel_calls.c, both layouts): the merged
//! walk the scan reads (`sites::states_at`) gives, at every site the enumeration of at most 64
//! paths read and at every instruction of every function, the states those paths evaluate to with
//! the same path counts, and the same readings of each watched site's positions. The control: the
//! same walk with every state taken as one (the merge broken) differs wherever the paths give more
//! than one state.

mod support;

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use atlas_image::callsites;
use atlas_image::sce::{unwrap_self, SceImage};
use atlas_measure::kernel::sites::{self, Decoded};
use atlas_probe::Module;
use atlas_testkit::sce::build_kernel_calls;
use support::merged::{coarse, enumerated, grouped, image, same};

const LAYOUTS: [(&str, bool); 2] = [("ps4", false), ("ps5", true)];

fn scratch() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    std::env::temp_dir().join(format!(
        "atlas-measure-kernel-merged-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}

/// kernel_calls.c built in a layout, read as the scan reads an image.
fn built(ps5: bool) -> (Vec<u8>, Module, SceImage) {
    let dir = scratch();
    let path = build_kernel_calls(&dir, ps5).expect("kernel_calls.c builds");
    let elf = unwrap_self(std::fs::read(&path).expect("read")).expect("an ELF");
    let image = SceImage::parse(&elf).expect("an SCE image");
    let module = Module::parse_with(&elf, &image.load_spec()).expect("a module");
    let _ = std::fs::remove_dir_all(&dir);
    (elf, module, image)
}

#[test]
fn every_site_the_enumeration_reads_the_merged_walk_reads_alike() {
    for (layout, ps5) in LAYOUTS {
        let (elf, module, sce) = built(ps5);
        let mut faults = Vec::new();
        let t = image(&elf, &module, &sce, &mut faults);
        assert_eq!(faults, Vec::<String>::new(), "{layout}");
        // Every watched site and syscall instruction the enumeration reads (the two opens of
        // IoctlEither give two states).
        assert!(t.read >= 30, "{layout}: {t:?}");
        assert_eq!(t.agree, t.read, "{layout}: {t:?}");
        assert!(t.several >= 1, "{layout}: {t:?}");
        // The control differs wherever there is more than one state.
        assert_eq!(t.control_differs, t.several, "{layout}: {t:?}");
        // Seven branches, nine marks and ten are past the enumeration; the merged walk reads all but
        // the ten.
        assert_eq!((t.too_many_paths, t.recovered), (3, 2), "{layout}: {t:?}");
    }
}

#[test]
fn at_every_instruction_the_merged_walk_gives_the_enumerations_states() {
    for (layout, ps5) in LAYOUTS {
        let (elf, module, _) = built(ps5);
        let parsed = callsites::Image::parse(&elf).expect("the call sites read");
        let mut decoded = Decoded::of(&parsed);
        let (mut read, mut several, mut broken) = (0, 0, 0);
        for extent in parsed.functions() {
            let Ok(f) = decoded.get(&module, extent) else {
                continue;
            };
            for &(at, _) in &f.flow {
                let Ok(paths) = enumerated(f, at) else {
                    continue;
                };
                let want = grouped(&paths);
                let (got, n) = sites::states_at(f, at).expect("the merged walk reads it");
                assert_eq!(same(&want, &got), Ok(()), "{layout}: {at:#x}");
                assert_eq!(n, paths.len() as u64, "{layout}: {at:#x}");
                read += 1;
                if want.len() > 1 {
                    several += 1;
                    let control = coarse(f, at).expect("read");
                    if same(&want, &control).is_err() {
                        broken += 1;
                    }
                }
            }
        }
        assert!(read > 300, "{layout}: {read} instructions");
        assert!(several > 10, "{layout}: {several}");
        assert_eq!(broken, several, "{layout}");
    }
}

#[test]
fn the_comparison_sees_a_count_or_a_state_changed() {
    let (elf, module, _) = built(false);
    let parsed = callsites::Image::parse(&elf).expect("the call sites read");
    let mut decoded = Decoded::of(&parsed);
    // The last instruction of the function with two opens on two branches: two states.
    let f = parsed
        .functions()
        .into_iter()
        .filter_map(|e| decoded.get(&module, e).clone().ok())
        .find(|f| {
            let at = f.flow.last().unwrap().0;
            enumerated(f, at).is_ok_and(|p| grouped(&p).len() == 2)
        })
        .expect("a function of two states at its end");
    let at = f.flow.last().unwrap().0;
    let want = grouped(&enumerated(&f, at).unwrap());
    let (got, _) = sites::states_at(&f, at).unwrap();
    assert_eq!(same(&want, &got), Ok(()));
    // The controls: a count one more, and a state dropped.
    let mut more = got.clone();
    more[0].1 += 1;
    assert!(same(&want, &more).is_err());
    assert!(same(&want, &got[..1]).is_err());
}
