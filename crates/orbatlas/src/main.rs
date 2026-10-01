//! The desktop application: atlas-ui over atlas-app (ATL-5.11). `orbatlas <project>` opens the
//! data repository at `<project>` (its orbatlas.toml, docs/project-file.md) over the store
//! (`ORBATLAS_STORE`, else ~/.config/orbatlas/config.toml) and shows it in a window.
#![forbid(unsafe_code)]

use std::path::PathBuf;

use atlas_api::Atlas;

const USAGE: &str = "usage: orbatlas <project> [--library <name>] [--no-window]
  <project>        a data repository holding orbatlas.toml (docs/project-file.md)
  --library        the library open first; else the first names/ names
  --no-window      open it, print what the window would show first, and exit
the store is $ORBATLAS_STORE, else store = \"<path>\" in ~/.config/orbatlas/config.toml";

struct Args {
    project: PathBuf,
    library: Option<String>,
    window: bool,
}

fn args(given: &[String]) -> Result<Args, String> {
    let mut project = None;
    let mut library = None;
    let mut window = true;
    let mut it = given.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--library" => {
                if library.is_some() {
                    return Err("--library is given twice".into());
                }
                library = Some(it.next().ok_or("--library needs a name")?.clone());
            }
            "--no-window" => window = false,
            flag if flag.starts_with('-') => return Err(format!("orbatlas does not take {flag}")),
            path if project.is_none() => project = Some(PathBuf::from(path)),
            extra => return Err(format!("orbatlas takes one project, not also {extra}")),
        }
    }
    Ok(Args {
        project: project.ok_or("orbatlas needs a project")?,
        library,
        window,
    })
}

fn main() {
    let given: Vec<String> = std::env::args().skip(1).collect();
    let a = match args(&given) {
        Ok(a) => a,
        Err(why) => {
            eprintln!("{why}\n{USAGE}");
            std::process::exit(2)
        }
    };
    let mut locator = atlas_app::commands::Locator::from_process();
    // A relative ORBATLAS_STORE is the directory it was given from, not the project's.
    let given = locator.store_var.clone().filter(|v| !v.is_empty());
    if let (Some(var), Ok(here)) = (given, std::env::current_dir()) {
        locator.store_var = Some(here.join(var).into_os_string());
    }
    // ps4-abi ABI-136.4: the project is the working directory, so nothing shown names where it lies.
    if let Err(e) = std::env::set_current_dir(&a.project) {
        eprintln!("REFUSED  {}: {e}", a.project.display());
        std::process::exit(1)
    }
    let settings = atlas_app::settings::Settings::located();
    let opened = match atlas_app::commands::project::open(
        std::path::Path::new("."),
        a.library.as_deref(),
        &locator,
        settings,
    ) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("REFUSED  {e}");
            std::process::exit(1)
        }
    };
    for f in &opened.findings {
        eprintln!("note: {f}");
    }
    if !a.window {
        let app = &opened.app;
        let Some((first, row)) = app.functions().into_iter().next() else {
            eprintln!("REFUSED  {} lists no function", opened.library);
            std::process::exit(1)
        };
        match app.function_c(app.revision(), &first) {
            Ok(c) => {
                println!(
                    "{}: {} ({}), {} line(s) of C, over the store {}",
                    first.library,
                    row,
                    first.function,
                    c.lines.len(),
                    opened.store.display()
                );
                std::process::exit(0)
            }
            Err(e) => {
                eprintln!("REFUSED  the C of {}: {e}", first.function);
                std::process::exit(1)
            }
        }
    }
    if let Err(e) = atlas_ui::run(Box::new(opened.app)) {
        eprintln!("FAILED  {e}");
        std::process::exit(1)
    }
}
