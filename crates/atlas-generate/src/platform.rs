// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The platform a tree is generated for (decision-20): PS4's headers in `include/orbis/` and its
//! pages in `man/orbis/`, PS5's in `include/prospero/` and `man/prospero/`, each tree with its own
//! `types.h`, `kernel_error.h` and `availability.json`, and nothing of one including the other.
//!
//! ⚠ What a tree is for is read from its measurement: a measured file names its platform
//! (`image.platform`, absent for PS4's), and a root lies at `measured/` (PS4) or `measured/<p>/`.
//! Nothing here is inherited from the other platform without a measurement or a person's choice.

use std::path::{Path, PathBuf};

use serde_json::Value;

/// One platform's tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Target {
    /// The platform as the store, measured/ and names/ name it: `ps4`, `ps5`.
    pub platform: &'static str,
    /// Its tree under include/ and man/, as `#include` names it: `orbis`, `prospero`.
    pub tree: &'static str,
    /// The prefix of its macros and include guards: `ORBIS`, `PROSPERO`.
    pub prefix: &'static str,
    /// What a manual page's `.Os` and the site call it: `PS4`, `PS5`.
    pub os: &'static str,
    /// Whether Sony's kernel errors are written as FreeBSD's error numbers (decision-17): PS4's
    /// base is FreeBSD 11, pinned. decision-20: PS5 carries no kernel error map until its dump
    /// shows its base.
    pub kernel_errors: bool,
}

/// PS4: include/orbis, man/orbis.
pub const ORBIS: Target = Target {
    platform: "ps4",
    tree: "orbis",
    prefix: "ORBIS",
    os: "PS4",
    kernel_errors: true,
};

/// PS5: include/prospero, man/prospero (decision-20).
pub const PROSPERO: Target = Target {
    platform: "ps5",
    tree: "prospero",
    prefix: "PROSPERO",
    os: "PS5",
    kernel_errors: false,
};

/// Every platform's tree, PS4's first: the order the outputs and the site take them in.
pub const TARGETS: &[Target] = &[ORBIS, PROSPERO];

/// What a PS5 tree says where PS4's names Sony's kernel errors (decision-20).
pub const NO_KERNEL_ERRORS: &str =
    "PS5 has no kernel error map: the FreeBSD base of its kernel is \
     not established, so Sony's kernel errors are not written as FreeBSD's error numbers \
     (decision-20).";

impl Target {
    /// The tree of `platform` (`ps4`, `ps5`).
    pub fn of_platform(platform: &str) -> Option<Target> {
        TARGETS.iter().copied().find(|t| t.platform == platform)
    }

    /// The tree a measurement is of: the platform its image names, PS4 where it names none.
    pub fn of(measured: &Value) -> Target {
        measured["image"]["platform"]
            .as_str()
            .and_then(Target::of_platform)
            .unwrap_or(ORBIS)
    }

    /// The tree of a root of measured/ or names/ by where it lies: `<dir>/<p>/` (and its
    /// `firmware/<fw>/`) is platform `<p>`'s, any other PS4's (ps4-abi decision-29 §1).
    pub fn of_dir(dir: &Path) -> Target {
        let last = |p: &Path| {
            p.file_name()
                .and_then(|n| n.to_str())
                .and_then(Target::of_platform)
        };
        if let Some(t) = last(dir) {
            return t;
        }
        let firmware = dir.parent().filter(|p| p.ends_with("firmware"));
        firmware
            .and_then(Path::parent)
            .and_then(last)
            .unwrap_or(ORBIS)
    }

    /// Whether this is PS4's, the reference platform, whose trees sit at the top of measured/ and
    /// names/.
    pub fn is_reference(self) -> bool {
        self.platform == atlas_format::conventions::DEFAULT_PLATFORM
    }

    /// This platform's root of measured/ `dir`: `dir/<platform>`, PS4's like any other's
    /// (decision-26).
    pub fn measured_under(self, dir: &Path) -> PathBuf {
        dir.join(self.platform)
    }

    /// This platform's directory of a data tree whose PS4 directory is `dir` (names/, the console's
    /// runs): `dir` itself for PS4, `dir/<platform>` for another.
    pub fn under(self, dir: &Path) -> PathBuf {
        if self.is_reference() {
            dir.to_path_buf()
        } else {
            dir.join(self.platform)
        }
    }

    /// `file` of this tree, as `#include` names it: `orbis/libkernel.h`.
    pub fn header(self, file: &str) -> String {
        format!("{}/{file}", self.tree)
    }

    /// The id of this platform's evidence on a function's page: PS4's `evidence`, which every
    /// header linked before PS5 was generated, another's `evidence-<platform>`.
    pub fn evidence_id(self) -> String {
        if self.is_reference() {
            crate::reader::EVIDENCE.to_string()
        } else {
            format!("{}-{}", crate::reader::EVIDENCE, self.platform)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tree is read from where a root lies and from what its image names; the controls, a
    /// directory named for no platform and an image naming none, are PS4's.
    #[test]
    fn a_tree_is_the_platform_its_root_or_its_image_names() {
        assert_eq!(Target::of_dir(Path::new("d/measured/ps5")), PROSPERO);
        assert_eq!(
            Target::of_dir(Path::new("d/measured/ps5/firmware/7.00")),
            PROSPERO
        );
        assert_eq!(Target::of_dir(Path::new("d/names/ps5")), PROSPERO);
        assert_eq!(Target::of_dir(Path::new("d/measured")), ORBIS);
        assert_eq!(Target::of_dir(Path::new("d/measured/firmware/9.00")), ORBIS);
        assert_eq!(Target::of_dir(Path::new("d/ps5x")), ORBIS);
        let ps5 = serde_json::json!({"image": {"platform": "ps5"}});
        assert_eq!(Target::of(&ps5), PROSPERO);
        assert_eq!(Target::of(&serde_json::json!({"image": {}})), ORBIS);
        assert_eq!(PROSPERO.under(Path::new("m")), Path::new("m/ps5"));
        assert_eq!(ORBIS.under(Path::new("m")), Path::new("m"));
        assert_eq!(ORBIS.evidence_id(), "evidence");
        assert_eq!(PROSPERO.evidence_id(), "evidence-ps5");
    }
}
