//! What orbatlas refuses before it reads the store: a line it cannot read (2), and a directory that
//! is not a project (1). The control: the project made from ps4-abi's data passes that check and
//! is refused only for the store, which a home with no configuration does not name.

mod support;

use std::path::Path;
use std::process::{Command, Output};

fn orbatlas(home: &Path, args: &[&std::ffi::OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_orbatlas"))
        .args(args)
        .env("HOME", home)
        .env_remove("ORBATLAS_STORE")
        .output()
        .expect("orbatlas runs")
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn a_line_it_cannot_read_is_a_usage_error() {
    let home = support::Scratch::new("usage-home");
    std::fs::create_dir_all(&home.0).expect("a home");
    for bad in [
        &[][..],
        &["--nope".as_ref()],
        &["a".as_ref(), "b".as_ref()],
        &["a".as_ref(), "--library".as_ref()],
    ] {
        let o = orbatlas(&home.0, bad);
        assert_eq!(o.status.code(), Some(2), "{bad:?}: {}", stderr(&o));
        assert!(stderr(&o).contains("usage: orbatlas <project>"), "{bad:?}");
    }
}

#[test]
fn a_directory_that_is_not_a_project_is_refused_and_a_project_is_not() {
    let home = support::Scratch::new("open-home");
    std::fs::create_dir_all(&home.0).expect("a home");
    let o = orbatlas(&home.0, &[home.0.as_os_str(), "--no-window".as_ref()]);
    assert_eq!(o.status.code(), Some(1), "{}", stderr(&o));
    assert!(stderr(&o).contains("is not a project"), "{}", stderr(&o));
    let o = orbatlas(
        &home.0,
        &[support::project().as_os_str(), "--no-window".as_ref()],
    );
    assert_eq!(o.status.code(), Some(1), "{}", stderr(&o));
    assert!(!stderr(&o).contains("is not a project"), "{}", stderr(&o));
    assert!(stderr(&o).contains("no store configured"), "{}", stderr(&o));
}
