// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What each type decomp is told is, as a person reads it (ATL-23): [`atlas_choices::described`],
//! the one path the site's type pages take too (ATL-35), looked up in the facts.

use super::*;

impl Facts {
    /// What decomp is told `name` is, or, for one of decomp's own types, that it is decomp's;
    /// `None` where nothing describes it.
    pub fn described(&self, name: &str) -> Option<Described> {
        self.described.get(name).cloned().or_else(|| core(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A type the facts do not tell decomp is described by nothing; one of decomp's own is (the
    /// control).
    #[test]
    fn nothing_told_is_nothing_described() {
        assert_eq!(None, Facts::default().described("timespec"));
        assert!(Facts::default().described("int4").is_some());
    }
}
