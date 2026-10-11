//! The desktop application: atlas-ui over atlas-app (ATL-5.11). `orbatlas [<project>]` opens the
//! data repository at `<project>` (its orbatlas.toml, docs/project-file.md), else the one
//! `project = "<path>"` names in ~/.config/orbatlas/config.toml (ATL-10), over the store
//! (`ORBATLAS_STORE`, else that file's `store`) and shows it in a window. Given none and with none
//! configured, the window opens with no project (ATL-64, board `States`): Project says so, and
//! opens or makes one through atlas-app's projects.
#![forbid(unsafe_code)]

mod preview;

use std::path::PathBuf;

use atlas_api::Atlas;

const USAGE: &str = "usage: orbatlas [<project>] [--library <name>] [--review <pr>] [--no-window]
  <project>        a data repository holding orbatlas.toml (docs/project-file.md); else
                   project = \"<path>\" in ~/.config/orbatlas/config.toml; else the window
                   opens with no project, to open or start one
  --library        the library open first; else the first names/ names
  --review         review a pull request of the project once the window is up: its number
                   (pull/<n>/head of origin), a branch or a commit, or another clone's path
  --no-window      open it, print what the window would show first, and exit
the store is $ORBATLAS_STORE, else store = \"<path>\" in ~/.config/orbatlas/config.toml";

struct Args {
    project: Option<PathBuf>,
    library: Option<String>,
    review: Option<String>,
    window: bool,
}

fn args(given: &[String]) -> Result<Args, String> {
    let mut project = None;
    let mut library = None;
    let mut review = None;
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
            "--review" => {
                if review.is_some() {
                    return Err("--review is given twice".into());
                }
                review = Some(it.next().ok_or("--review needs a pull request")?.clone());
            }
            "--no-window" => window = false,
            flag if flag.starts_with('-') => return Err(format!("orbatlas does not take {flag}")),
            path if project.is_none() => project = Some(PathBuf::from(path)),
            extra => return Err(format!("orbatlas takes one project, not also {extra}")),
        }
    }
    Ok(Args {
        project,
        library,
        review,
        window,
    })
}

/// The project given, else the configured one, else none: the window opens with no project
/// (ATL-64). With no window, none is a usage error (2) that says how to configure one; a
/// configuration that cannot be read is refused (1).
fn project(
    given: Option<PathBuf>,
    locator: &atlas_app::commands::Locator,
    window: bool,
) -> Result<Option<PathBuf>, (i32, String)> {
    if let Some(p) = given {
        return Ok(Some(p));
    }
    match locator.configured_project() {
        Ok(Some(p)) => Ok(Some(p)),
        Ok(None) if window => Ok(None),
        Ok(None) => Err((
            2,
            format!(
                "orbatlas needs a project: give one, or name it with project = \"<path>\" in {}",
                locator.config_path().map_or_else(
                    |_| "~/.config/orbatlas/config.toml".into(),
                    |p| p.display().to_string()
                )
            ),
        )),
        Err(e) => Err((1, format!("REFUSED  {e}"))),
    }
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
    let project = match project(a.project, &locator, a.window) {
        Ok(p) => p,
        Err((code, why)) => {
            eprintln!("{why}");
            if code == 2 {
                eprintln!("{USAGE}");
            }
            std::process::exit(code)
        }
    };
    // A relative ORBATLAS_STORE is the directory it was given from, not the project's.
    let given = locator.store_var.clone().filter(|v| !v.is_empty());
    let here = std::env::current_dir().unwrap_or_default();
    if let Some(var) = given {
        locator.store_var = Some(here.join(var).into_os_string());
    }
    // ATL-64: what opens another project, or makes one, from the window; each opened becomes the
    // working directory, a directory typed relative is the one orbatlas was started in's.
    let projects = || -> Box<dyn atlas_api::Projects> {
        Box::new(
            atlas_app::projects::AppProjects::new(
                locator.clone(),
                atlas_app::settings::Settings::located(),
                here.clone(),
            )
            .entering(),
        )
    };
    let browser = || -> Box<dyn atlas_ui::Previewer> { Box::new(preview::Browser::default()) };
    let Some(project) = project else {
        if let Err(e) = atlas_ui::run_with(
            Box::new(atlas_app::projects::Closed),
            Some(projects()),
            Some(browser()),
            a.library.clone(),
            a.review.clone(),
        ) {
            eprintln!("FAILED  {e}");
            std::process::exit(1)
        }
        return;
    };
    // ps4-abi ABI-136.4: the project is the working directory, so nothing shown names where it lies.
    if let Err(e) = std::env::set_current_dir(&project) {
        eprintln!("REFUSED  {}: {e}", project.display());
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
            eprintln!(
                "REFUSED  {} lists no function",
                opened.library.as_deref().unwrap_or("the project")
            );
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
    // ATL-17: Preview in browser starts the local server over the window's project.
    if let Err(e) = atlas_ui::run_with(
        Box::new(opened.app),
        Some(projects()),
        Some(browser()),
        a.library.clone(),
        a.review.clone(),
    ) {
        eprintln!("FAILED  {e}");
        std::process::exit(1)
    }
}
