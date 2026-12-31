// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-66.6, decision-20 over synthetic modules: tiny's repository (atlas_app::tiny) with tiny.c's
//! PS5-shaped module (atlas-testkit's `build_ps5`) measured by this code into measured/ps5/ and
//! named in names/ps5/ generates a tree per platform, include/orbis and include/prospero, each with
//! its own types.h, kernel_error.h and availability.json, nothing of PS5's naming orbis/; man/orbis
//! and man/prospero; and one site whose page of a function on both platforms shows both side by
//! side. `--check` holds both trees. Each check with its control.
//!
//! ⚠ tiny's build makes its repository the working directory: this binary builds it once.

mod support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use atlas_app::commands::generate::{generate, manuals, Generate};
use atlas_app::commands::measure::{measure, Measure};
use atlas_app::commands::Io;
use atlas_app::tiny;
use atlas_generate::reader::Paths;

/// tiny's scratch, built once, its PS5 module in the store at PS5 7.00 and measured into the
/// repository's measured/ps5/, PS4's names file laid into names/ps5/.
fn scratch() -> &'static Path {
    static SCRATCH: OnceLock<atlas_testkit::temp::TempDir> = OnceLock::new();
    SCRATCH.get_or_init(|| {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let out = dir.join("build");
        let (flags, also) = tiny::flags();
        let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
        let apart = out.join("unmeasured");
        let sce = |r: Result<PathBuf, String>| r.unwrap_or_else(|e| panic!("{e}"));
        let modules = tiny::Modules {
            copy: None,
            shells: Vec::new(),
            ps5: Some(sce(support::sce_module::build_ps5(
                &out.join("ps5"),
                &flags,
            ))),
            tiny: sce(support::sce_module::build_exporting(&out, &flags, &also)),
            caller: sce(support::sce_module::build_caller(&out)),
            unmeasured: sce(support::sce_module::build_exporting_as(
                &apart,
                &[],
                &[],
                tiny::TINY_UNMEASURED,
            )),
            outer: sce(support::sce_module::build_caller_as(
                &apart,
                tiny::TINY_OUTER,
                tiny::TINY_UNMEASURED,
            )),
        };
        tiny::build(&dir, &modules, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
        let repo = dir.join(tiny::REPO);
        let image = dir.join("store/ps5/firmware/7.00/system/common/lib/libSceTiny.sprx");
        std::fs::create_dir_all(repo.join("measured/ps5")).expect("mkdir");
        let (code, err) = run(|io| {
            measure(
                &Measure {
                    image,
                    library: tiny::TINY.into(),
                    platform: Some("ps5".into()),
                    firmware: Some("7.00".into()),
                    source_path: Some("/system/common/lib/libSceTiny.sprx".into()),
                    out: Some(repo.join(format!("measured/ps5/{}", tiny::TINY))),
                    ..Measure::default()
                },
                io,
            )
        });
        assert_eq!(0, code, "{err}");
        std::fs::create_dir_all(repo.join("names/ps5")).expect("mkdir");
        // PS4's names, but for the entry of an export PS5's build does not export (tiny's flags'
        // exports are PS4's: sceTinyDeviceSize, named for ATL-78's follow-up).
        let ps4 = std::fs::read_to_string(repo.join(format!("names/{}.yaml", tiny::TINY)))
            .expect("PS4's names");
        let at = ps4
            .find(&format!("- function: \"{}\"", tiny::TINY_DEVICE))
            .expect("its entry");
        let rest = &ps4[at..];
        // To the next entry, or the end of the list, whichever comes first.
        let len = [
            rest[1..].find("\n- ").map(|i| i + 2),
            rest.find("\n\n").map(|i| i + 1),
        ]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or(rest.len());
        let ps5 = format!("{}{}", &ps4[..at], &rest[len..]);
        std::fs::write(repo.join(format!("names/ps5/{}.yaml", tiny::TINY)), ps5)
            .expect("PS5's names");
        dir
    })
}

/// `f`'s exit code and what it said on its error stream.
fn run(f: impl FnOnce(&mut Io<'_>) -> i32) -> (i32, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = f(&mut Io {
        out: &mut out,
        err: &mut err,
    });
    (code, String::from_utf8_lossy(&err).into_owned())
}

/// A copy of tiny's repository, removed when dropped.
struct Copy(atlas_testkit::temp::TempDir);

impl Copy {
    fn new(_name: &str) -> Copy {
        let to = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        copy_tree(&scratch().join(tiny::REPO), &to);
        Copy(to)
    }

    fn paths(&self) -> Paths {
        Paths {
            measured: self.0.join("measured"),
            names: self.0.join("names"),
            external: self.0.join("external/ps4libdoc"),
            freebsd_man: self.0.join(atlas_external::freebsd_doc::DIR),
            include: self.0.join("include"),
        }
    }

    /// The CLI's arguments over this copy, `out` its output.
    fn command(&self, out: &str) -> Generate {
        let p = self.paths();
        Generate {
            out: Some(self.0.join(out)),
            measured: Some(p.measured),
            names: Some(p.names),
            external: Some(p.external),
            freebsd_man: Some(p.freebsd_man),
            include: Some(p.include),
            ..Generate::default()
        }
    }

    /// Without PS5's measurement and names: tiny as PS4's alone.
    fn without_ps5(&self) {
        std::fs::remove_dir_all(self.0.join("measured/ps5")).expect("measured/ps5");
        std::fs::remove_dir_all(self.0.join("names/ps5")).expect("names/ps5");
    }
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("mkdir");
    for entry in std::fs::read_dir(from).expect("a directory").flatten() {
        let path = entry.path();
        let dest = to.join(entry.file_name());
        if path.is_dir() {
            copy_tree(&path, &dest);
        } else {
            std::fs::copy(&path, &dest).expect("copied");
        }
    }
}

/// Every file under `dir`, by its `/`-separated path under it.
fn files(dir: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(at) = pending.pop() {
        for entry in std::fs::read_dir(&at).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            let rel = path
                .strip_prefix(dir)
                .expect("under")
                .to_string_lossy()
                .into_owned();
            out.insert(rel, std::fs::read_to_string(&path).expect("text"));
        }
    }
    out
}

/// Whether `text` names PS4's tree: an include of it, its path, a macro of it.
fn names_orbis(text: &str) -> bool {
    text.contains("orbis/") || text.contains("ORBIS_")
}

fn settings() -> atlas_app::settings::Settings {
    support::settings()
}

/// AC #1: one generate writes include/orbis and include/prospero, each with its headers, types.h,
/// kernel_error.h and availability.json, and nothing of prospero/ names orbis/; PS4's tree is the
/// same bytes with PS5 beside it as without. Controls: the same scan finds orbis/ in PS4's tree
/// (it can fail); without PS5's data no prospero/ is written.
#[test]
fn generate_writes_a_tree_per_platform_and_nothing_of_ps5_s_names_orbis() {
    let copy = Copy::new("trees");
    let (code, err) = run(|io| generate(&copy.command("include"), &settings(), io));
    assert_eq!(0, code, "{err}");
    let orbis = files(&copy.0.join("include/orbis"));
    let prospero = files(&copy.0.join("include/prospero"));
    let own = format!("{}.h", tiny::TINY);
    for file in [
        own.as_str(),
        "types.h",
        "kernel_error.h",
        "availability.json",
        atlas_generate::kernel_summary::JSON_FILE,
        atlas_generate::kernel_summary::SYSCALLS_CSV,
        atlas_generate::kernel_summary::IOCTLS_CSV,
    ] {
        assert!(orbis.contains_key(file), "orbis/{file}: {:?}", orbis.keys());
        assert!(
            prospero.contains_key(file),
            "prospero/{file}: {:?}",
            prospero.keys()
        );
    }
    for (name, text) in &prospero {
        assert!(!names_orbis(text), "prospero/{name} names orbis:\n{text}");
    }
    let header = &prospero[&own];
    assert!(header.contains("#include <prospero/types.h>"), "{header}");
    assert!(header.contains("libSceTiny.sprx firmware 7.00"), "{header}");
    assert!(header.contains("names/ps5/libSceTiny.yaml"), "{header}");
    assert!(header.contains("#evidence-ps5 */"), "{header}");
    let kernel = &prospero["kernel_error.h"];
    assert!(kernel.contains("decision-20"), "{kernel}");
    assert!(!kernel.contains("KERNEL_ERROR_E"), "{kernel}");
    let availability: serde_json::Value =
        serde_json::from_str(&prospero["availability.json"]).expect("JSON");
    let exports = &availability["libraries"][tiny::TINY]["exports"];
    let fw: Vec<&str> = exports
        .as_object()
        .expect("exports")
        .values()
        .filter_map(|e| e["exists_since"]["firmware"].as_str())
        .collect();
    assert!(!fw.is_empty() && fw.iter().all(|f| *f == "7.00"), "{fw:?}");
    // ATL-88: each tree's kernel summary is its own platform's, at its own firmware.
    for (tree, platform, firmware) in [(&orbis, "ps4", "11.00"), (&prospero, "ps5", "7.00")] {
        let k: serde_json::Value =
            serde_json::from_str(&tree[atlas_generate::kernel_summary::JSON_FILE]).expect("JSON");
        assert_eq!(k["schema"], atlas_generate::kernel_summary::SCHEMA);
        assert_eq!(
            (k["platform"].as_str(), k["firmware"].as_str()),
            (Some(platform), Some(firmware))
        );
        assert!(
            k["libraries"]
                .as_array()
                .is_some_and(|l| l.iter().any(|x| x == tiny::TINY)),
            "{k}"
        );
    }

    // Control: the scan finds PS4's tree in PS4's header.
    assert!(names_orbis(&orbis[&own]));
    // PS4's tree without PS5 beside it: the same bytes, and no prospero/.
    let alone = Copy::new("trees-alone");
    alone.without_ps5();
    let (code, err) = run(|io| generate(&alone.command("include"), &settings(), io));
    assert_eq!(0, code, "{err}");
    assert_eq!(files(&alone.0.join("include/orbis")), orbis);
    assert!(!alone.0.join("include/prospero").exists());
}

/// A root holds one platform's measurements (decision-20): a PS4 measurement laid into
/// measured/ps5/ is refused, naming both, so PS4's facts never reach prospero/; and a PS5 one in
/// measured/ the same. The control is the copy as measured, which generates (the test above).
#[test]
fn a_measurement_of_the_other_platform_in_a_root_is_refused() {
    let copy = Copy::new("wrong-root");
    let five = copy.0.join(format!("measured/ps5/{}", tiny::TINY));
    let four = copy.0.join(format!("measured/ps4/{}", tiny::TINY));
    let ps5 = crate::support::ime::read_doc(&five);
    crate::support::ime::write_doc(&five, &crate::support::ime::read_doc(&four));
    let (code, err) = run(|io| generate(&copy.command("include"), &settings(), io));
    assert_eq!(1, code);
    assert!(
        err.contains("the image is PS4's, and this root holds PS5's"),
        "{err}"
    );
    crate::support::ime::write_doc(&five, &ps5);
    crate::support::ime::write_doc(&four, &ps5);
    let (code, err) = run(|io| generate(&copy.command("include"), &settings(), io));
    assert_eq!(1, code);
    assert!(
        err.contains("the image is PS5's, and this root holds PS4's"),
        "{err}"
    );
}

/// `generate --check` holds both trees: current after a generate; a changed PS5 header, a file
/// generate does not write in prospero/, and prospero/ with no PS5 data each reported. `--out`
/// naming a tree is a usage error. Controls: the same changes in orbis/ are reported too, and the
/// parent of the trees is taken.
#[test]
fn check_holds_both_trees() {
    let copy = Copy::new("check");
    let (code, err) = run(|io| generate(&copy.command("include"), &settings(), io));
    assert_eq!(0, code, "{err}");
    let check = Generate {
        check: true,
        ..copy.command("include")
    };
    let (code, err) = run(|io| generate(&check, &settings(), io));
    assert_eq!(0, code, "{err}");

    let header = copy.0.join(format!("include/prospero/{}.h", tiny::TINY));
    std::fs::write(&header, "/* edited */\n").expect("edited");
    std::fs::write(copy.0.join("include/prospero/stray.h"), "\n").expect("planted");
    let (code, err) = run(|io| generate(&check, &settings(), io));
    assert_eq!(1, code);
    assert!(
        err.contains(&format!(
            "prospero/{}.h: not what generate would write now",
            tiny::TINY
        )),
        "{err}"
    );
    assert!(
        err.contains("prospero/stray.h: generate writes no such file"),
        "{err}"
    );
    // Control: PS4's tree is held the same way.
    std::fs::write(copy.0.join("include/orbis/types.h"), "\n").expect("edited");
    let (_, err) = run(|io| generate(&check, &settings(), io));
    assert!(
        err.contains("orbis/types.h: not what generate would write now"),
        "{err}"
    );

    // atl-107.112: the common headers are held the same way, a changed one, a missing one and one
    // that generate does not write.
    let (code, err) = run(|io| generate(&copy.command("include"), &settings(), io));
    assert_eq!(0, code, "{err}");
    std::fs::remove_file(copy.0.join("include/prospero/stray.h")).expect("removed");
    let (code, err) = run(|io| generate(&check, &settings(), io));
    assert_eq!(0, code, "control: {err}");
    let common = copy.0.join(format!("include/orbabi/{}.h", tiny::TINY));
    let text = std::fs::read_to_string(&common).expect("the common header");
    let stray = copy.0.join("include/orbabi/stray.h");
    let not_now = format!("orbabi/{}.h: not what generate would write now", tiny::TINY);
    for (change, said) in [
        (
            &(|| std::fs::write(&common, text.replace("prospero/", "orbis/"))) as &dyn Fn() -> _,
            not_now.as_str(),
        ),
        (&|| std::fs::remove_file(&common), not_now.as_str()),
        (
            &|| std::fs::write(&stray, &text),
            "orbabi/stray.h: generate writes no such file",
        ),
    ] {
        change().expect("changed");
        let (code, err) = run(|io| generate(&check, &settings(), io));
        assert_eq!((1, 1), (code, err.lines().count()), "{err}");
        assert!(err.contains(said), "{err}");
        std::fs::write(&common, &text).expect("put back");
    }
    // A run over some libraries writes the platforms' headers alone: a common one needs both trees.
    let some = Generate {
        libraries: vec![tiny::TINY.into()],
        ..copy.command("some")
    };
    let (code, err) = run(|io| generate(&some, &settings(), io));
    assert_eq!(0, code, "{err}");
    assert!(copy.0.join("some/orbis").exists() && !copy.0.join("some/orbabi").exists());

    // With no PS5 data, prospero/ is stale whole.
    let (code, err) = run(|io| generate(&copy.command("include"), &settings(), io));
    assert_eq!(0, code, "{err}");
    copy.without_ps5();
    let (code, err) = run(|io| generate(&check, &settings(), io));
    assert_eq!(1, code);
    assert!(
        err.contains("prospero/types.h: generate writes no such file"),
        "{err}"
    );

    let (code, err) = run(|io| generate(&copy.command("include/orbis"), &settings(), io));
    assert_eq!(atlas_app::commands::USAGE, code);
    assert!(err.contains("is the orbis tree itself"), "{err}");
}

/// man/orbis and man/prospero: each platform's page of a function on both, PS5's `.Os PS5`
/// including its own tree, nothing of it naming orbis/; `manuals --check` current, and a page of
/// the layout before the trees (man/man3/) reported. The control is PS4's page, `.Os PS4` over
/// orbis/.
#[test]
fn manuals_write_a_tree_per_platform() {
    let copy = Copy::new("manuals");
    let (code, err) = run(|io| manuals(&copy.command("man"), &settings(), io));
    assert_eq!(0, code, "{err}");
    let page = format!("man3/{}.3", tiny::TINY_PAGE);
    let five = std::fs::read_to_string(copy.0.join("man/prospero").join(&page)).expect("PS5's");
    let four = std::fs::read_to_string(copy.0.join("man/orbis").join(&page)).expect("PS4's");
    assert!(five.contains("\n.Os PS5\n"), "{five}");
    assert!(
        five.contains(&format!(".In prospero/{}.h\n", tiny::TINY)),
        "{five}"
    );
    assert!(
        five.starts_with(&format!(
            ".\\\" man/prospero/{page} - GENERATED by atlas-cli manuals from \
             measured/ps5/{}/ and names/ps5/{}.yaml",
            tiny::TINY,
            tiny::TINY
        )),
        "{five}"
    );
    assert!(!names_orbis(&five), "{five}");
    assert!(four.contains("\n.Os PS4\n"), "{four}");
    assert!(
        four.contains(&format!(".In orbis/{}.h\n", tiny::TINY)),
        "{four}"
    );

    let check = Generate {
        check: true,
        ..copy.command("man")
    };
    let (code, err) = run(|io| manuals(&check, &settings(), io));
    assert_eq!(0, code, "{err}");
    std::fs::create_dir_all(copy.0.join("man/man3")).expect("mkdir");
    std::fs::write(copy.0.join("man").join(&page), &four).expect("the old layout");
    let (code, err) = run(|io| manuals(&check, &settings(), io));
    assert_eq!(1, code);
    assert!(err.contains("manuals writes no such file"), "{err}");
}

/// A PS5 page names no PS4 dump as its source (decision-20: ps4libdoc's dumps are PS4's): its
/// HISTORY says nothing of ps4libdoc, and only an entry taken from PS4 (`from: "ps4"`) says it is
/// PS4's and what PS4's dumps list. The control is PS4's page of the same function, which names
/// ps4libdoc's dumps, and the PS5 page once its entry is taken from PS4.
#[test]
fn a_ps5_page_names_ps4_s_dumps_only_where_its_entry_is_taken_from_ps4() {
    let copy = Copy::new("history");
    let page = format!("man3/{}.3", tiny::TINY_PAGE);
    let read = |tree: &str| {
        std::fs::read_to_string(copy.0.join("man").join(tree).join(&page)).expect("a page")
    };
    let (code, err) = run(|io| manuals(&copy.command("man"), &settings(), io));
    assert_eq!(0, code, "{err}");
    let (four, five) = (read("orbis"), read("prospero"));
    assert!(four.contains("ps4libdoc"), "{four}");
    assert!(!five.contains("ps4libdoc"), "{five}");
    assert!(!five.contains("taken from PS4"), "{five}");

    let names = copy.0.join(format!("names/ps5/{}.yaml", tiny::TINY));
    let text = std::fs::read_to_string(&names).expect("PS5's names");
    let entry = format!("- function: \"{}\"\n", tiny::TINY_PAGE);
    assert!(text.contains(&entry), "{text}");
    std::fs::write(
        &names,
        text.replacen(&entry, &format!("{entry}  from: \"ps4\"\n"), 1),
    )
    .expect("taken from PS4");
    let (code, err) = run(|io| manuals(&copy.command("man"), &settings(), io));
    assert_eq!(0, code, "{err}");
    let taken = read("prospero");
    assert!(
        taken.contains("The entry is taken from PS4's. On PS4, ps4libdoc"),
        "{taken}"
    );
    assert!(
        taken.contains("The entry is taken from PS4's (from: \"ps4\")"),
        "{taken}"
    );
}

/// AC #1, the site: one page for a function on both platforms, a section of each side by side, each
/// with its own evidence, header and manual page; the front page lists each platform's libraries.
/// The control: the site of PS4 alone has no section, and its page is the page of PS4's site.
#[test]
fn the_site_shows_a_function_on_both_platforms_side_by_side() {
    let copy = Copy::new("site");
    let (code, err) = run(|io| generate(&copy.command("include"), &settings(), io));
    assert_eq!(0, code, "{err}");
    let pinned = settings().pinned();
    let site = atlas_generate::outputs::site(&copy.paths(), &pinned, &[])
        .unwrap_or_else(|e| panic!("{e}"));
    let url = atlas_generate::reader::function_url(tiny::TINY, tiny::TINY_PAGE);
    let page = String::from_utf8(site[&url].clone()).expect("HTML");
    for want in [
        "<div class=\"platforms side-by-side\">",
        "<section class=\"platform\" id=\"ps4\">",
        "<section class=\"platform\" id=\"ps5\">",
        "id=\"evidence\"",
        "id=\"evidence-ps5\"",
        "include/orbis/libSceTiny.h",
        "include/prospero/libSceTiny.h",
        "man/prospero/man3/",
    ] {
        assert!(page.contains(want), "{want} not in {url}:\n{page}");
    }
    assert_eq!(page.matches("<h1>").count(), 1, "{page}");
    assert!(site.contains_key(&format!("include/prospero/{}.h", tiny::TINY)));
    assert!(site.contains_key(&format!("man/prospero/man3/{}.3", tiny::TINY_PAGE)));
    let index = String::from_utf8(site[atlas_generate::reader::INDEX].clone()).expect("HTML");
    assert!(index.contains("PS4's and PS5's"), "{index}");
    assert!(
        index.contains("<h2 class=\"platform\">PS5 · firmware 7.00</h2>"),
        "{index}"
    );

    // Control: PS4 alone.
    let alone = Copy::new("site-alone");
    alone.without_ps5();
    let (code, err) = run(|io| generate(&alone.command("include"), &settings(), io));
    assert_eq!(0, code, "{err}");
    let four = atlas_generate::outputs::site(&alone.paths(), &pinned, &[])
        .unwrap_or_else(|e| panic!("{e}"));
    let only = String::from_utf8(four[&url].clone()).expect("HTML");
    assert!(!only.contains("class=\"platform"), "{only}");
    let one =
        atlas_generate::reader::site(&alone.paths().on(atlas_generate::platform::ORBIS), &pinned)
            .expect("PS4's site");
    let rendered = atlas_generate::site::page(&one, &pinned.mandoc, &url)
        .expect("a page")
        .expect("rendered");
    assert_eq!(rendered, four[&url]);
}
