// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Which titles a caller corpus may hold (ps4-abi decision-10, -13), carried from ps4-abi's
//! tests/callsites.rs with `check_scope`, which moved here from the call-site reader (ATL-5.5). The
//! call sites themselves are atlas-image's tests.

use std::path::Path;

use atlas_measure::corpus::check_scope;

#[test]
fn sony_applications_and_ps4_retail_titles_are_read_and_ps5_titles_refused() {
    assert!(check_scope(Path::new("/x/ps4/CUSA00001/eboot.bin")).is_ok());
    assert!(check_scope(Path::new("/x/ps4/CUSA00001-patch/eboot.bin")).is_ok());
    assert!(check_scope(Path::new("/x/ps4/PPSA00001/eboot.bin")).is_err());
    assert!(check_scope(Path::new("/x/ps4/PPSA00001-app0/eboot.bin")).is_err());
    assert!(check_scope(Path::new("/x/system_ex/app/NPXS20001/eboot.bin")).is_ok());
    assert!(check_scope(Path::new("/x/system/common/lib/libkernel.sprx")).is_ok());
}
