//! What orbatlas refuses before it reads the store: a line it cannot read (2), no project to show
//! with no window (2), and a directory that is not a project (1). The control: the project made
//! from the reference at its HEAD passes that check and is refused only for the store, which a
//! home with no configuration does not name. And which project it opens: the one given, else the
//! configuration's `project` (ATL-10).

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
    // ATL-64: no argument at all opens the window with no project, so it is not among them.
    for bad in [
        &["--nope".as_ref()][..],
        &["a".as_ref(), "b".as_ref()],
        &["a".as_ref(), "--library".as_ref()],
    ] {
        let o = orbatlas(&home.0, bad);
        assert_eq!(o.status.code(), Some(2), "{bad:?}: {}", stderr(&o));
        assert!(
            stderr(&o).contains("usage: orbatlas [<project>]"),
            "{bad:?}"
        );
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

fn configure(home: &Path, text: &str) {
    let config = home.join(".config/orbatlas/config.toml");
    std::fs::create_dir_all(config.parent().expect("a parent")).expect("mkdir");
    std::fs::write(config, text).expect("written");
}

fn toml_path(p: &Path) -> String {
    p.to_str().expect("UTF-8").replace('\\', "\\\\")
}

#[test]
fn with_no_project_given_the_configured_one_is_opened_and_a_given_one_wins() {
    let home = support::Scratch::new("configured-home");
    std::fs::create_dir_all(&home.0).expect("a home");
    let no_window: &std::ffi::OsStr = "--no-window".as_ref();
    // Neither: a usage error that says how to name one.
    let o = orbatlas(&home.0, &[no_window]);
    assert_eq!(o.status.code(), Some(2), "{}", stderr(&o));
    assert!(
        stderr(&o).contains("project = \"<path>\" in")
            && stderr(&o).contains(".config/orbatlas/config.toml"),
        "{}",
        stderr(&o)
    );
    // Configured: the project is opened, and refused only for the store. Control: were the lookup
    // gone, this would be the usage error above.
    configure(
        &home.0,
        &format!("project = \"{}\"\n", toml_path(support::project())),
    );
    let o = orbatlas(&home.0, &[no_window]);
    assert_eq!(o.status.code(), Some(1), "{}", stderr(&o));
    assert!(!stderr(&o).contains("usage:"), "{}", stderr(&o));
    assert!(stderr(&o).contains("no store configured"), "{}", stderr(&o));
    // The configured path is the one read: a directory that is not a project is refused as one.
    let empty = home.0.join("empty");
    std::fs::create_dir_all(&empty).expect("a directory");
    configure(&home.0, &format!("project = \"{}\"\n", toml_path(&empty)));
    let o = orbatlas(&home.0, &[no_window]);
    assert_eq!(o.status.code(), Some(1), "{}", stderr(&o));
    assert!(stderr(&o).contains("is not a project"), "{}", stderr(&o));
    // A given project wins over that configuration.
    let o = orbatlas(&home.0, &[support::project().as_os_str(), no_window]);
    assert_eq!(o.status.code(), Some(1), "{}", stderr(&o));
    assert!(!stderr(&o).contains("is not a project"), "{}", stderr(&o));
    assert!(stderr(&o).contains("no store configured"), "{}", stderr(&o));
    // An empty string is unset; a value that is not a string is refused, not ignored.
    configure(&home.0, "project = \"\"\n");
    let o = orbatlas(&home.0, &[no_window]);
    assert_eq!(o.status.code(), Some(2), "{}", stderr(&o));
    configure(&home.0, "project = 7\n");
    let o = orbatlas(&home.0, &[no_window]);
    assert_eq!(o.status.code(), Some(1), "{}", stderr(&o));
    assert!(
        stderr(&o).contains("project is not a string"),
        "{}",
        stderr(&o)
    );
}
