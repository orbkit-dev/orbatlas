// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A directory typed in a dialog: `~` is the home, as a shell reads it (the owner typed
//! `~/src/orbkit-dev/orbdata` and was told `<cwd>/~/src/orbkit-dev/orbdata is not a project`).
//! The control: without a home, and in a name that only starts with `~`, it is no home.

use std::path::{Path, PathBuf};

use atlas_project::locate::typed_path;

const HOME: &str = "/home/someone";
const BASE: &str = "/work/started-here";

fn typed(t: &str, home: Option<&str>) -> PathBuf {
    typed_path(t, home.map(Path::new), Path::new(BASE))
}

#[test]
fn a_tilde_is_the_home() {
    assert_eq!(
        typed("~/src/orbdata", Some(HOME)),
        PathBuf::from("/home/someone/src/orbdata")
    );
    assert_eq!(typed("~", Some(HOME)), PathBuf::from(HOME));
    assert_eq!(
        typed("  ~/data/ ", Some(HOME)),
        PathBuf::from("/home/someone/data/")
    );
}

#[test]
fn absolute_is_itself_and_relative_is_below_the_base() {
    assert_eq!(
        typed("/srv/orbdata", Some(HOME)),
        PathBuf::from("/srv/orbdata")
    );
    assert_eq!(
        typed("orbdata", Some(HOME)),
        PathBuf::from("/work/started-here/orbdata")
    );
}

#[test]
fn control_no_home_or_a_name_starting_with_a_tilde_is_no_home() {
    assert_eq!(
        typed("~/src/orbdata", None),
        PathBuf::from("/work/started-here/~/src/orbdata")
    );
    assert_eq!(
        typed("~someone/data", Some(HOME)),
        PathBuf::from("/work/started-here/~someone/data")
    );
}
