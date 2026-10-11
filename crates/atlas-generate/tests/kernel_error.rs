// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! orbatlas decision-17, ATL-57: include/orbis/kernel_error.h from the pinned FreeBSD 11's
//! sys/sys/errno.h. Every error number of it is a constant under the measured mask, an alias the
//! constant of its error, each on the line it cites; the header says what is measured and what is
//! not, carries errno.h's notice, and compiles for the console with each value as the mask and the
//! number. The controls: the header's values asserted wrong fail to compile; a tree without errno.h
//! gives no header.

mod support;

use std::collections::BTreeMap;

use atlas_generate::compile::compile_alone;
use atlas_generate::kernel_error;

#[test]
fn every_error_number_of_the_pinned_errno_h_is_a_constant_under_the_measured_mask() {
    let trees = &support::pinned().trees;
    let h = kernel_error::of_trees(trees).expect("the pinned errno.h");
    let errnos = trees[0].errnos().expect("read");
    assert!(errnos.list.len() > 90, "{}", errnos.list.len());
    for e in &errnos.list {
        let line = h
            .lines()
            .find(|l| l.starts_with(&format!("#define {} ", e.constant())))
            .unwrap_or_else(|| panic!("no {}", e.name));
        assert!(
            line.contains(&format!("/* 0x{:08x}, errno.h:{}: ", e.value(), e.line)),
            "{line}"
        );
    }
    let einval = h
        .lines()
        .find(|l| l.starts_with("#define ORBIS_KERNEL_ERROR_EINVAL "))
        .expect("EINVAL");
    assert!(einval.contains("ORBIS_KERNEL_ERROR(22)") && einval.contains("0x80020016"));
    assert!(h
        .lines()
        .any(|l| l.starts_with("#define ORBIS_KERNEL_ERROR_EWOULDBLOCK ")
            && l.contains("ORBIS_KERNEL_ERROR_EAGAIN ")));
    assert!(!h.contains("ORBIS_KERNEL_ERROR_ELAST") && !h.contains("ERESTART"));
    assert!(h.contains("#define ORBIS_KERNEL_ERROR(e) (0x80020000 | (e))"));
    assert!(h.contains("The mask 0x80020000 is measured: the errno-wrapper template (ABI-43)"));
    assert!(h.contains("That Sony numbers its errors as FreeBSD does is NOT measured"));
    assert!(h.contains(&format!("at {} (pins.toml)", trees[0].commit)));
    assert!(
        h.contains("The Regents of the University of California"),
        "the notice"
    );

    // Compiled for the console, each value is the mask and the number.
    let bin = support::pinned().bin.clone();
    let asserts = |value: u32| {
        let mut f = BTreeMap::new();
        f.insert(kernel_error::FILE.to_string(), h.clone());
        f.insert(
            "libX.h".to_string(),
            format!(
                "#include <orbis/{}>\n\
                 _Static_assert(ORBIS_KERNEL_ERROR_EINVAL == 0x{value:08x}u, \"EINVAL\");\n\
                 _Static_assert(ORBIS_KERNEL_ERROR_EWOULDBLOCK == ORBIS_KERNEL_ERROR_EAGAIN, \"alias\");\n",
                kernel_error::FILE
            ),
        );
        compile_alone(&bin, &f, "libX.h", None)
    };
    assert_eq!(asserts(0x8002_0016), Ok(Ok(2)));
    // Control: a value asserted wrong fails to compile.
    assert!(matches!(asserts(0x16), Ok(Err(_))));

    // Control: a tree with no errno.h gives no header, and says so.
    let empty = atlas_external::Tree {
        name: "none".into(),
        commit: "0".repeat(40),
        dir: std::env::temp_dir().join("orbatlas-no-such-tree"),
    };
    let err = kernel_error::of_trees(&[empty]).expect_err("no errno.h");
    assert!(err.contains("sys/sys/errno.h"), "{err}");
}
