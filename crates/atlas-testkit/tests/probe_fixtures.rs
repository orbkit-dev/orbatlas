//! atlas-probe's tests build their ELF images without atlas-testkit (decision-2, ATL-5.3), so the
//! builder is written twice: `atlas_testkit::{elf, imports}` for every crate above atlas-probe, and
//! atlas-probe's `tests/support/{elf,imports}.rs`. This holds the two equal by what they build
//! (ATL-5.5), on every input either offers.

// At the root, as `elf` and `imports`: atlas-probe's imports.rs reaches its builder as `super::elf`.
#[allow(dead_code)]
#[path = "../../atlas-probe/tests/support/elf.rs"]
mod elf;
#[allow(dead_code)]
#[path = "../../atlas-probe/tests/support/imports.rs"]
mod imports;

// atlas-testkit's, as `k_elf` and `k_imports`.
use atlas_testkit::{elf as k_elf, imports as k_imports};

const LAYOUT: k_imports::Layout = k_imports::Layout {
    slots: 0x6abc_0001,
    table: 0x6abc_0002,
    rela: 0x6abc_0003,
    relasz: 0x6abc_0004,
};

fn probe_layout(l: &k_imports::Layout) -> imports::Layout {
    imports::Layout {
        slots: l.slots,
        table: l.table,
        rela: l.rela,
        relasz: l.relasz,
    }
}

fn segments() -> (Vec<k_elf::Seg>, Vec<elf::Seg>) {
    let ours = vec![
        k_elf::Seg::text(0x40_1000, vec![0x31, 0xc0, 0xc3]),
        k_elf::Seg {
            extra: 0x20,
            ..k_elf::Seg::data(0x40_2000, vec![1, 2, 3, 4], 1)
        },
        k_elf::Seg::data(0x40_3000, vec![0; 16], 2),
    ];
    let theirs = ours
        .iter()
        .map(|s| elf::Seg {
            vaddr: s.vaddr,
            data: s.data.clone(),
            extra: s.extra,
            exec: s.exec,
            write: s.write,
            p_type: s.p_type,
        })
        .collect();
    (ours, theirs)
}

#[test]
fn the_two_elf_builders_build_the_same_bytes() {
    let (ours, theirs) = segments();
    for sections in [false, true] {
        assert_eq!(
            k_elf::build(&ours, sections),
            elf::build(&theirs, sections),
            "sections: {sections}"
        );
    }
}

#[test]
fn the_two_import_fixtures_build_the_same_bytes() {
    assert_eq!(k_imports::code(), imports::code());
    assert_eq!(k_imports::standard(), imports::standard());
    assert_eq!(
        k_imports::vendor(&LAYOUT),
        imports::vendor(&probe_layout(&LAYOUT))
    );
    assert_eq!(
        (
            k_imports::TEXT,
            k_imports::DATA,
            k_imports::IMPORT_SLOT,
            k_imports::LOCAL_SLOT,
            k_imports::SYMBOL
        ),
        (
            imports::TEXT,
            imports::DATA,
            imports::IMPORT_SLOT,
            imports::LOCAL_SLOT,
            imports::SYMBOL
        )
    );
}

/// The controls: the comparisons see one changed byte, one changed segment type and another
/// layout, so equal bytes above are not two builders that ignore their input.
#[test]
fn control_a_changed_input_builds_other_bytes() {
    let (ours, mut theirs) = segments();
    theirs[0].data[0] ^= 1;
    assert_ne!(k_elf::build(&ours, false), elf::build(&theirs, false));
    let (ours, mut theirs) = segments();
    theirs[2].p_type = 3;
    assert_ne!(k_elf::build(&ours, false), elf::build(&theirs, false));
    let other = k_imports::Layout {
        relasz: LAYOUT.relasz + 1,
        ..LAYOUT
    };
    assert_ne!(
        k_imports::vendor(&other),
        imports::vendor(&probe_layout(&LAYOUT))
    );
}
