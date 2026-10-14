//! ATL-84's measurement: what the code view's Call sites costs on the owner's store, each query
//! timed in a process of its own, cold (the project just opened) and warm (asked again).
//!
//! ```text
//! ORBATLAS_STORE=~/ps4-abi-store cargo run --release -p orbatlas --example call_sites_costs -- \
//!     --project <a clone of orbdata> --library libkernel --function 9UK1vLZQft4 [--decompile]
//! ```
//!
//! It opens the project as `orbatlas` does and saves nothing to it. With `--decompile`, the
//! first site of each corpus is opened as the tab opens it (its C, then its assembly), each timed;
//! a corpus caller's C is kept in `~/.cache/orbatlas-c` (ATL-84), so a second run reads it.

use std::path::PathBuf;
use std::time::Instant;

use atlas_api::*;

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1).cloned())
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e3
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let project = PathBuf::from(arg(&args, "--project").expect("--project <a clone>"));
    let library = arg(&args, "--library").expect("--library <name>");
    let nid = arg(&args, "--function").expect("--function <NID>");
    let decompile = args.iter().any(|a| a == "--decompile");
    let at_site =
        arg(&args, "--at").and_then(|a| u64::from_str_radix(a.trim_start_matches("0x"), 16).ok());

    let mut locator = atlas_app::commands::Locator::from_process();
    if let (Some(var), Ok(here)) = (locator.store_var.clone(), std::env::current_dir()) {
        locator.store_var = Some(here.join(var).into_os_string());
    }
    std::env::set_current_dir(&project).expect("the project");
    let t = Instant::now();
    let app = atlas_app::commands::project::open(
        std::path::Path::new("."),
        Some(&library),
        &locator,
        atlas_app::settings::Settings::located(),
    )
    .unwrap_or_else(|e| panic!("{e}"))
    .app;
    eprintln!("project opened: {:.0} ms", ms(t));
    let f = FunctionId {
        library: library.clone(),
        function: nid.clone(),
    };
    let rev = app.revision();
    // `--tab-first`: the tab clicked before anything of the function was asked, so its query
    // builds the index; else the function opened first, as the window opens it.
    if !args.iter().any(|a| a == "--tab-first") {
        let t = Instant::now();
        let steps = app.steps(rev, &f);
        eprintln!(
            "steps (the function opened): {:.0} ms, ok {}",
            ms(t),
            steps.is_ok()
        );
    }
    for round in ["cold", "warm"] {
        let t = Instant::now();
        let sites = app.call_sites(rev, &f);
        let took = ms(t);
        match &sites {
            Ok(s) => {
                let per: Vec<String> = s
                    .groups
                    .iter()
                    .map(|g| format!("{:?}: {}", g.source, g.sites.len()))
                    .collect();
                eprintln!(
                    "call_sites {round}: {took:.0} ms, {} sites ({})",
                    s.count(),
                    per.join(", ")
                );
            }
            Err(r) => eprintln!("call_sites {round}: {took:.0} ms, refused: {r:?}"),
        }
    }
    // What the function's steps read of its call sites for their evidence (the cross-references
    // the tab's query shares), as main measures it.
    if let Ok(steps) = app.steps(rev, &f) {
        for round in ["cold", "warm"] {
            let t = Instant::now();
            let mut n = 0;
            for step in 0..steps.steps.len() {
                let at = StepAt {
                    function: f.clone(),
                    step,
                };
                n += app.step_evidence(rev, &at).map(|e| e.len()).unwrap_or(0);
            }
            eprintln!(
                "every step's evidence {round}: {:.0} ms, {n} entries",
                ms(t)
            );
        }
    }
    if !decompile {
        return;
    }
    let Ok(sites) = app.call_sites(rev, &f) else {
        return;
    };
    for g in &sites.groups {
        let site = g
            .sites
            .iter()
            .find(|s| s.opens.is_some() && at_site.is_none_or(|a| a == s.at));
        let Some(site) = site else { continue };
        let opens = site.opens.clone().expect("opens");
        eprintln!(
            "{:?}: {} {:?} at {:#x}",
            g.source, site.image, opens, site.at
        );
        // ATL-84: the C a run before kept (`~/.cache/orbatlas-c`), read as the code view reads it
        // before its C: run twice, the second run reads what the first kept.
        let t = Instant::now();
        let kept = app.kept_c(rev, &opens);
        eprintln!("  kept C: {:.0} ms, kept {}", ms(t), kept.is_ok());
        let t = Instant::now();
        let current = app.kept_current(rev, &opens);
        eprintln!("  kept C current: {:.0} ms, {current:?}", ms(t));
        for round in ["first", "again"] {
            let t = Instant::now();
            let c = app.function_c(rev, &opens);
            let took = ms(t);
            match &c {
                Ok(c) => {
                    let call = c.lines.iter().position(|l| l.addresses.contains(&site.at));
                    eprintln!(
                        "  C {round}: {took:.0} ms, {} lines, the call on line {:?}",
                        c.lines.len(),
                        call
                    );
                }
                Err(r) => eprintln!("  C {round}: {took:.0} ms, refused: {r:?}"),
            }
        }
        let t = Instant::now();
        let l = app.listing(rev, &opens);
        eprintln!(
            "  assembly: {:.0} ms, ok {}",
            ms(t),
            l.as_ref().map(|l| l.lines.len()).unwrap_or(0)
        );
    }
}
