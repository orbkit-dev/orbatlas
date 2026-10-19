// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The two identity images (identity_a.c and identity_b.c, ATL-100.1) built and read, with the
//! address of every function each defines, exported or not. Every value is invented.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use atlas_measure::identity::{self, ImageCode};
use atlas_testkit::sce::{build_identity, functions, IdentitySide, Opt};

/// The layouts every case is held on: PS4's and PS5's.
pub const LAYOUTS: [(&str, bool); 2] = [("ps4", false), ("ps5", true)];

/// One image built and read: its code and its functions by name.
pub struct Built {
    pub code: ImageCode,
    pub functions: BTreeMap<String, u64>,
}

impl Built {
    /// The address of the function `name` defines.
    pub fn at(&self, name: &str) -> u64 {
        *self
            .functions
            .get(name)
            .unwrap_or_else(|| panic!("{} defines no {name}", self.code.name))
    }

    /// The body of the function `name`.
    pub fn body(&self, name: &str) -> &identity::Body {
        let at = self.at(name);
        self.code
            .bodies
            .get(&at)
            .unwrap_or_else(|| panic!("{name} at {at:#x} has no body: {:?}", self.code.not_read))
    }
}

/// `side` built in the layout `ps5` names, read under the name `name`.
pub fn built(side: IdentitySide, ps5: bool, name: &str) -> Built {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let out: PathBuf = std::env::temp_dir().join(format!(
        "atlas-measure-identity-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let path = build_identity(&out, side, ps5, Opt::O1).expect("the identity image builds");
    let stem = match side {
        IdentitySide::A => "identity_a",
        IdentitySide::B => "identity_b",
    };
    let functions = functions(&out.join(format!("{stem}.so"))).expect("the .so reads");
    let raw = std::fs::read(&path).expect("the module reads");
    let _ = std::fs::remove_dir_all(&out);
    Built {
        code: identity::read(name, raw).expect("the image reads"),
        functions,
    }
}

/// Both images in one layout: a and b.
pub fn pair(ps5: bool) -> (Built, Built) {
    (
        built(IdentitySide::A, ps5, "identity_a.sprx"),
        built(IdentitySide::B, ps5, "identity_b.sprx"),
    )
}
