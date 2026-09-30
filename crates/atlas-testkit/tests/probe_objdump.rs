//! atlas-probe's tests find the pinned llvm-objdump without atlas-testkit (decision-2, ATL-5.3), so
//! the layout is written twice; this holds its copy to `pins`, the one bootstrap fills.

#[allow(dead_code)]
#[path = "../../atlas-probe/tests/support/objdump.rs"]
mod objdump;

use atlas_testkit::pins::{self, Cache, Pins};
use std::path::PathBuf;

fn text() -> String {
    std::fs::read_to_string(pins::workspace_root().join("pins.toml")).expect("pins.toml")
}

fn home() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("probe-objdump-home")
}

#[test]
fn atlas_probes_llvm_objdump_is_where_pins_puts_it() {
    let p = Pins::workspace().expect("reads");
    let host = pins::host().expect("a host with a pinned LLVM");
    assert_eq!(
        objdump::pinned(&text(), &home()).expect("found"),
        Cache::at(&home())
            .llvm(&p.llvm, host)
            .join("bin/llvm-objdump")
    );
    assert_eq!(
        objdump::find().expect("the pinned llvm-objdump"),
        pins::llvm_bin()
            .expect("the pinned LLVM")
            .join("llvm-objdump")
    );
}

#[test]
fn control_another_llvm_version_is_another_path() {
    let p = Pins::workspace().expect("reads");
    let host = pins::host().expect("a host with a pinned LLVM");
    let other = text().replacen(
        &format!("version = \"{}\"", p.llvm.version),
        "version = \"0.0.1\"",
        1,
    );
    assert_ne!(other, text());
    assert_ne!(
        objdump::pinned(&other, &home()).expect("found"),
        Cache::at(&home())
            .llvm(&p.llvm, host)
            .join("bin/llvm-objdump")
    );
}
